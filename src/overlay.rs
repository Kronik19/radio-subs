//! A single layered Win32/GDI window: click-through captions or an interactive menu.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

use crate::menu::{self, Channel, Settings, Store, YieldMode};
#[path = "overlay_subtitle.rs"]
mod subtitle;
#[path = "overlay_menu.rs"]
mod ui;

pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<[u8; 3]>,
    alpha: Option<Vec<u8>>,
}

static NUMBER: AtomicU64 = AtomicU64::new(0);
static APPEARANCE: AtomicU64 = AtomicU64::new(0);
static TEXT: Mutex<Option<subtitle::Text>> = Mutex::new(None);
/// Police lines, newest first (index 0 = most recent). Stacked by the renderer.
static POLICE: Mutex<Vec<subtitle::Text>> = Mutex::new(Vec::new());

pub fn prepare(dir: std::path::PathBuf) -> (Store, Settings) {
    if !crate::settings_bridge::is_initialized() {
        crate::settings_bridge::init(dir.clone());
    }
    let legacy = std::env::var_os("LARP_RADIO_SUBS")
        .filter(|p| !p.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| dir.join("es.txt"));
    subtitle::configure(&legacy.with_file_name("estilo.ini"));
    Store::open(dir)
}
pub fn set_subtitle_names(value: bool) {
    if subtitle::set_game_names(value) {
        APPEARANCE.fetch_add(1, Ordering::Release);
    }
}
pub fn set_subtitle_size(value: u8) {
    if subtitle::set_game_size(value) {
        APPEARANCE.fetch_add(1, Ordering::Release);
    }
}
pub fn set_subtitle_background(value: u8) {
    if subtitle::set_game_background(value) {
        APPEARANCE.fetch_add(1, Ordering::Release);
    }
}
pub fn show_at_bottom(speaker: &str, body: &str) {
    show(speaker, body, true);
}
pub fn show(speaker: &str, body: &str, game_names: bool) {
    *TEXT.lock().unwrap_or_else(|e| e.into_inner()) = Some(subtitle::Text {
        speaker: speaker.to_owned(),
        body: body.to_owned(),
        game_names,
    });
    NUMBER.fetch_add(1, Ordering::Release);
}
pub fn hide_bottom() {
    if TEXT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .is_some()
    {
        NUMBER.fetch_add(1, Ordering::Release);
    }
}

/// Replaces the whole police stack (newest first). Empty clears it.
pub fn set_secondary(lines: Vec<(&'static str, String)>) {
    let names = subtitle::game_names();
    let texts: Vec<subtitle::Text> = lines
        .into_iter()
        .map(|(speaker, body)| subtitle::Text {
            speaker: speaker.to_owned(),
            body,
            game_names: names,
        })
        .collect();
    *POLICE.lock().unwrap_or_else(|e| e.into_inner()) = texts;
    NUMBER.fetch_add(1, Ordering::Release);
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_NCHITTEST {
        return LRESULT(if ui::active() { 1 } else { -1 });
    } // HTCLIENT / HTTRANSPARENT
    if ui::active() && ui::message(m, wp, lp) {
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// The game's main window: the largest visible top-level window of this process that is not ours.
fn game_window(ours: HWND, prompt: Option<HWND>) -> Option<HWND> {
    struct Find {
        ours: HWND,
        prompt: Option<HWND>,
        best: Option<(i64, HWND)>,
    }
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        // SAFETY: EnumWindows runs the callback synchronously with a pointer to our Find.
        let find = unsafe { &mut *(lp.0 as *mut Find) };
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == GetCurrentProcessId()
                && h != find.ours
                && Some(h) != find.prompt
                && IsWindowVisible(h).as_bool()
            {
                let mut r = RECT::default();
                if GetClientRect(h, &mut r).is_ok() {
                    let area = i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
                    if area > 0 && find.best.is_none_or(|(a, _)| area > a) {
                        find.best = Some((area, h));
                    }
                }
            }
        }
        BOOL(1)
    }
    let mut find = Find { ours, prompt, best: None };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut find as *mut Find as isize));
    }
    find.best.map(|(_, h)| h)
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut [u8; 4],
    size: [i32; 2],
}

/// `round(c * PANEL_ALPHA / 255)` per channel, precomputed for the panel pass.
static PANEL_PREMUL: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0usize;
    while i < 256 {
        table[i] = ((i * ui::PANEL_ALPHA as usize + 127) / 255) as u8;
        i += 1;
    }
    table
};

/// Signed distance from a point to a rounded rectangle (negative inside).
fn rounded_sdf(x: f32, y: f32, rect: RECT, radius: f32) -> f32 {
    let half_w = (rect.right - rect.left) as f32 / 2.0;
    let half_h = (rect.bottom - rect.top) as f32 / 2.0;
    let cx = rect.left as f32 + half_w;
    let cy = rect.top as f32 + half_h;
    let r = radius.min(half_w).min(half_h).max(0.0);
    let qx = (x - cx).abs() - (half_w - r);
    let qy = (y - cy).abs() - (half_h - r);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    outside + qx.max(qy).min(0.0) - r
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

impl Surface {
    fn new([w, h]: [i32; 2]) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(dc);
                return None;
            };
            SelectObject(dc, bitmap.into());
            Some(Self {
                dc,
                bitmap,
                bits: bits.cast(),
                size: [w, h],
            })
        }
    }
    fn pixels(&mut self) -> &mut [[u8; 4]] {
        // SAFETY: the DIB owns width*height pixels and is exposed only between GDI batches.
        unsafe {
            std::slice::from_raw_parts_mut(self.bits, self.size[0] as usize * self.size[1] as usize)
        }
    }
    fn caption(picture: &Picture) -> Option<Self> {
        let mut surface = Self::new([picture.width as i32, picture.height as i32])?;
        let alpha = picture.alpha.as_deref();
        for (i, (pixel, &[r, g, b])) in surface.pixels().iter_mut().zip(&picture.pixels).enumerate()
        {
            *pixel = [b, g, r, alpha.map_or(255, |a| a[i])]; // Premultiplied BGRA.
        }
        Some(surface)
    }
    fn show(&self, window: HWND, [x, y]: [i32; 2]) -> bool {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            UpdateLayeredWindow(
                window,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE {
                    cx: self.size[0],
                    cy: self.size[1],
                }),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .is_ok()
        }
    }
    fn dim(&mut self) {
        self.pixels().fill([11, 8, 6, 48]);
    }
    fn blend(&mut self, picture: &Picture, [x, y]: [i32; 2]) {
        let stride = self.size[0] as usize;
        let alpha = picture.alpha.as_deref();
        for (row, pixels) in picture
            .pixels
            .chunks_exact(picture.width as usize)
            .enumerate()
        {
            let first = (y as usize + row) * stride + x as usize;
            let count = pixels.len();
            for (col, (dst, &[r, g, b])) in self.pixels()[first..first + count]
                .iter_mut()
                .zip(pixels)
                .enumerate()
            {
                let a = alpha.map_or(255, |a| a[row * count + col]);
                let channels = [b, g, r, a];
                for i in 0..4 {
                    dst[i] = channels[i].saturating_add(
                        ((u16::from(dst[i]) * u16::from(255 - a) + 127) / 255) as u8,
                    );
                }
            }
        }
    }
    /// Finalise the menu panel: opaque rounded body with anti-aliased edges
    /// and a soft translucent shadow. GDI painted the flat rectangle; this
    /// pass masks the corners and composites the shadow over the dimmed scene.
    fn finish_panel(&mut self, panel: RECT, radius: i32, shadow: i32) {
        unsafe {
            let _ = GdiFlush();
        }
        let [w, h] = self.size;
        if w <= 0 || h <= 0 || panel.right <= panel.left || panel.bottom <= panel.top {
            return;
        }
        let radius = radius.max(0) as f32;
        let shadow = shadow.max(0) as f32;
        let (left, top, right, bottom) = (panel.left, panel.top, panel.right, panel.bottom);
        let rc = radius.ceil() as i32;
        // Straight body: premultiply by the panel alpha so the dimmed scene shows
        // through slightly, like the game's pause panel (0.96).
        for y in top.max(0)..bottom.min(h) {
            let central_y = y >= top + rc && y < bottom - rc;
            let xs = if central_y { left } else { left + rc }.clamp(0, w);
            let xe = if central_y { right } else { right - rc }.clamp(0, w);
            if xe > xs {
                let base = y as usize * w as usize;
                for pixel in &mut self.pixels()[base + xs as usize..base + xe as usize] {
                    pixel[0] = PANEL_PREMUL[pixel[0] as usize];
                    pixel[1] = PANEL_PREMUL[pixel[1] as usize];
                    pixel[2] = PANEL_PREMUL[pixel[2] as usize];
                    pixel[3] = ui::PANEL_ALPHA;
                }
            }
        }
        // Rounded corners, AA edge and shadow band.
        let margin = shadow.ceil() as i32 + 2 + rc;
        let ox0 = (left - margin).max(0);
        let ox1 = (right + margin).min(w);
        let oy0 = (top - margin).max(0);
        let oy1 = (bottom + margin).min(h);
        let core_l = left + rc;
        let core_r = right - rc;
        let core_t = top + rc;
        let core_b = bottom - rc;
        let dim = [11u8, 8, 6, 48]; // same BGRA as Surface::dim
        let shadow_color = [3u8, 5, 9];
        for y in oy0..oy1 {
            let row = y as usize * w as usize;
            let py = y as f32 + 0.5;
            let in_core_y = y >= core_t && y < core_b;
            for x in ox0..ox1 {
                let in_panel = x >= left && x < right && y >= top && y < bottom;
                let in_core_x = x >= core_l && x < core_r;
                if in_panel && (in_core_y || in_core_x) {
                    continue; // already opaque from the straight-body pass
                }
                let sdf = rounded_sdf(x as f32 + 0.5, py, panel, radius);
                let pixel = &mut self.pixels()[row + x as usize];
                if sdf <= 0.5 {
                    if in_panel {
                        let cov = (0.5 - sdf).clamp(0.0, 1.0);
                        let a = f32::from(ui::PANEL_ALPHA);
                        if cov >= 0.999 {
                            for i in 0..3 {
                                pixel[i] = (pixel[i] as f32 * a / 255.0).round() as u8;
                            }
                            pixel[3] = ui::PANEL_ALPHA;
                        } else {
                            for i in 0..3 {
                                let src = pixel[i] as f32 * a / 255.0;
                                pixel[i] =
                                    (src * cov + dim[i] as f32 * (1.0 - cov)).round() as u8;
                            }
                            pixel[3] = (a * cov + dim[3] as f32 * (1.0 - cov)).round() as u8;
                        }
                    }
                } else if shadow > 0.0 && sdf < shadow {
                    let t = (sdf / shadow).clamp(0.0, 1.0);
                    let fall = 1.0 - t;
                    let sh = 0.55 * fall * fall;
                    // Inside the panel's bounding box but outside its rounded corner,
                    // the shadow always sits over the dimmed backdrop (ignores GDI
                    // paint that reached the square corner); outside it, keep the
                    // caption pixels already blended there.
                    let in_bounds = x >= left && x < right && y >= top && y < bottom;
                    let base = if in_bounds { dim } else { *pixel };
                    for i in 0..3 {
                        pixel[i] = (base[i] as f32 * (1.0 - sh)
                            + shadow_color[i] as f32 * sh)
                            .round()
                            .clamp(0.0, 255.0) as u8;
                    }
                    let base_a = base[3] as f32;
                    pixel[3] = (base_a + (255.0 - base_a) * sh * 0.65)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// Composites a stack of caption lines (top -> bottom), each centered
/// horizontally, with a small gap between them.
fn stack_all(lines: &[(Picture, u32)]) -> Picture {
    let gap = 2u32;
    let width = lines.iter().map(|(p, _)| p.width).max().unwrap_or(1);
    let height: u32 = lines
        .iter()
        .map(|(p, _)| p.height)
        .sum::<u32>()
        + gap * (lines.len().saturating_sub(1) as u32);
    let mut pixels = vec![[0u8; 3]; (width * height) as usize];
    let mut alpha = vec![0u8; (width * height) as usize];
    let mut y = 0u32;
    for (src, _) in lines {
        let x0 = (width - src.width) / 2;
        for row in 0..src.height {
            let dst = ((y + row) * width + x0) as usize;
            let count = src.width as usize;
            let from = (row * src.width) as usize;
            pixels[dst..dst + count].copy_from_slice(&src.pixels[from..from + count]);
            match &src.alpha {
                Some(a) => alpha[dst..dst + count].copy_from_slice(&a[from..from + count]),
                None => alpha[dst..dst + count].fill(255),
            }
        }
        y += src.height + gap;
    }
    Picture {
        width,
        height,
        pixels,
        alpha: Some(alpha),
    }
}

/// Additional lines stack above the anchor when it sits in the bottom half of
/// the screen (or at the default bottom position); below it in the top half.
fn grows_up(position: Option<[f32; 2]>) -> bool {
    position.map_or(true, |[_, y]| y >= 0.5)
}

/// Positions a stacked caption block so the anchor line stays pinned at the
/// player's chosen spot: the anchor's centre lands on `position` (or its
/// baseline on the default bottom margin), and the block is clamped on screen.
#[allow(clippy::too_many_arguments)]
fn place_stack(
    position: Option<[f32; 2]>,
    client: [i32; 2],
    block: [i32; 2],
    anchor: [i32; 2],
    anchor_y: i32,
    inset: i32,
) -> [i32; 2] {
    match position {
        None => {
            let x = ((client[0] - block[0]).max(0)) / 2;
            let y = (client[1] - block[1] - inset).max(0);
            [x, y]
        }
        Some([px, py]) => {
            let cx = (px * client[0] as f32).round() as i32;
            let cy = (py * client[1] as f32).round() as i32;
            let x = (cx - block[0] / 2).clamp(0, (client[0] - block[0]).max(0));
            let y = (cy - anchor_y - anchor[1] / 2).clamp(0, (client[1] - block[1]).max(0));
            [x, y]
        }
    }
}

/// Estimated geometry of the game's native subtitle zone (bottom-centre).
/// The title draws its own subtitles; the mod does not read their layout, so
/// this rectangle is an estimate from SubtitlePrefs:
/// - native size (1 small, 2 medium, 3 large; 0/unknown = medium) uses the
///   same 2.8 / 3.4 / 4.2 % of client height as the mod's own size mapping,
/// - `NATIVE_ZONE_LINES` lines with `NATIVE_ZONE_LINE_SPACING` leading,
/// - extra height when the native background box (`NATIVE_ZONE_BOX_PCT`) or
///   speaker name (`NATIVE_ZONE_SPEAKER_PCT`) is on,
/// - a margin around the zone (`NATIVE_ZONE_MARGIN_PCT`),
/// - the zone sits above `NATIVE_ZONE_BOTTOM_PCT` of bottom margin and spans
///   `NATIVE_ZONE_WIDTH_PCT` of the width, horizontally centred.
pub(crate) const NATIVE_ZONE_LINES: f32 = 2.0;
pub(crate) const NATIVE_ZONE_LINE_SPACING: f32 = 1.25;
pub(crate) const NATIVE_ZONE_BOX_PCT: f32 = 1.2;
pub(crate) const NATIVE_ZONE_SPEAKER_PCT: f32 = 0.8;
pub(crate) const NATIVE_ZONE_MARGIN_PCT: f32 = 1.5;
pub(crate) const NATIVE_ZONE_BOTTOM_PCT: f32 = 9.0;
pub(crate) const NATIVE_ZONE_WIDTH_PCT: f32 = 85.0;
/// Native size option to percentage of client height (index 0 = unknown).
pub(crate) const NATIVE_ZONE_SIZE_PCT: [f32; 4] = [3.4, 2.8, 3.4, 4.2];
/// How long the block takes to move aside and to return (milliseconds).
pub(crate) const NATIVE_SHIFT_MS: u64 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeZone {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub(crate) fn estimate_native_zone(
    client: [i32; 2],
    size: u8,
    background: u8,
    speaker: bool,
) -> NativeZone {
    let [width, height] = [client[0].max(0), client[1].max(0)];
    let size_pct = NATIVE_ZONE_SIZE_PCT[usize::from(size.min(3))];
    let mut pct = size_pct * NATIVE_ZONE_LINES * NATIVE_ZONE_LINE_SPACING + NATIVE_ZONE_MARGIN_PCT;
    if background != 0 {
        pct += NATIVE_ZONE_BOX_PCT;
    }
    if speaker {
        pct += NATIVE_ZONE_SPEAKER_PCT;
    }
    let zone_h = ((height as f32 * pct / 100.0).round() as i32).clamp(0, height);
    let bottom = ((height as f32 * (100.0 - NATIVE_ZONE_BOTTOM_PCT) / 100.0).round() as i32)
        .clamp(0, height);
    let top = (bottom - zone_h).max(0);
    let zone_w = ((width as f32 * NATIVE_ZONE_WIDTH_PCT / 100.0).round() as i32).clamp(0, width);
    let left = (width - zone_w) / 2;
    NativeZone {
        left,
        top,
        right: left + zone_w,
        bottom,
    }
}

/// Whether the mod's block (position + size) overlaps the native zone.
pub(crate) fn overlaps_zone(block: [i32; 2], size: [i32; 2], zone: NativeZone) -> bool {
    let right = block[0] + size[0];
    let bottom = block[1] + size[1];
    block[0] < zone.right && right > zone.left && block[1] < zone.bottom && bottom > zone.top
}

/// Position for the block while a native subtitle is active: unchanged when
/// it does not overlap the zone; otherwise just above it (or just below it
/// when the block belongs to the upper half of the screen), clamped on screen.
pub(crate) fn aside_target(
    base: [i32; 2],
    size: [i32; 2],
    client: [i32; 2],
    zone: NativeZone,
    active: bool,
) -> [i32; 2] {
    if !active || !overlaps_zone(base, size, zone) {
        return base;
    }
    let upper = base[1] + size[1] / 2 < client[1] / 2;
    let y = if upper {
        zone.bottom
    } else {
        zone.top - size[1]
    };
    let max_y = (client[1] - size[1]).max(0);
    [base[0], y.clamp(0, max_y)]
}

/// Smooth (linear) offset animation for moving the block aside and back.
#[derive(Default)]
pub(crate) struct CaptionShift {
    from: f32,
    to: f32,
    since: Option<Instant>,
}

impl CaptionShift {
    pub fn busy(&self) -> bool {
        self.since.is_some()
    }

    fn value(&self, now: Instant) -> f32 {
        let Some(since) = self.since else {
            return self.to;
        };
        let elapsed = now.saturating_duration_since(since).as_secs_f32() * 1000.0;
        let t = (elapsed / NATIVE_SHIFT_MS as f32).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * t
    }

    /// Start a new transition from the current visual offset when the target
    /// changes, so reversing mid-flight does not jump.
    pub fn retarget(&mut self, to: f32, now: Instant) {
        if self.to == to && (self.since.is_some() || self.from == to) {
            return;
        }
        let current = self.value(now);
        self.from = current;
        self.to = to;
        if (self.to - self.from).abs() < 0.5 {
            self.from = self.to;
            self.since = None;
        } else {
            self.since = Some(now);
        }
    }

    pub fn sample(&mut self, now: Instant) -> f32 {
        let value = self.value(now);
        if self.since.is_some_and(|since| {
            now.saturating_duration_since(since) >= Duration::from_millis(NATIVE_SHIFT_MS)
        }) {
            self.from = self.to;
            self.since = None;
            return self.to;
        }
        value
    }
}

/// Rasters and shows the current captions. When both channels are anchored
/// they share the legacy single stack (podcast / newest police as the anchor
/// line, others stacked away from the nearest edge). An independent channel
/// uses its own size/background/outline/shadow and its own position, and does
/// not stack with the anchored channel. While a native subtitle is up, each
/// block whose channel is set to move aside is displaced with a short smooth
/// transition and later returns.
#[allow(clippy::too_many_arguments)]
fn draw_caption(
    ours: HWND,
    origin: POINT,
    size: [i32; 2],
    settings: Settings,
    podcast: Option<subtitle::Text>,
    police: Vec<subtitle::Text>,
    native: bool,
    shift_podcast: &mut CaptionShift,
    shift_police: &mut CaptionShift,
    now: Instant,
) -> bool {
    let wh = [size[0].max(0) as u32, size[1].max(0) as u32];
    let podcast_pic =
        podcast.and_then(|t| subtitle::raster_channel(&t, wh, settings, false, Channel::Podcast));
    let mut police_pics: Vec<(Picture, u32)> = police
        .iter()
        .take(3)
        .filter_map(|t| subtitle::raster_channel(&t, wh, settings, false, Channel::Police))
        .collect();
    let zone = estimate_native_zone(
        size,
        subtitle::game_size(),
        subtitle::game_background(),
        subtitle::game_names(),
    );
    let layers = layout_layers(
        settings,
        size,
        podcast_pic,
        police_pics,
        native,
        zone,
        now,
        shift_podcast,
        shift_police,
    );
    present_layers(ours, origin, layers)
}

/// Computes the on-screen layers for the current caption pictures: one stacked
/// group when both channels are anchored (legacy behaviour), or independent
/// layers per channel using each channel's own size/position when not anchored.
#[allow(clippy::too_many_arguments)]
fn layout_layers(
    settings: Settings,
    size: [i32; 2],
    podcast_pic: Option<(Picture, u32)>,
    police_pics: Vec<(Picture, u32)>,
    native: bool,
    zone: NativeZone,
    now: Instant,
    shift_podcast: &mut CaptionShift,
    shift_police: &mut CaptionShift,
) -> Vec<(Picture, [i32; 2])> {
    if podcast_pic.is_none() && police_pics.is_empty() {
        *shift_podcast = CaptionShift::default();
        *shift_police = CaptionShift::default();
        return Vec::new();
    }
    let podcast_anchored = settings.anchor.podcast_anchored();
    let police_anchored = settings.anchor.police_anchored();
    let podcast_present = podcast_pic.is_some();
    let police_present = !police_pics.is_empty();
    let mut layers: Vec<(Picture, [i32; 2])> = Vec::new();
    let mut add = |pictures: Vec<(Picture, u32)>,
                   position: Option<[f32; 2]>,
                   channel: Channel,
                   shift: &mut CaptionShift| {
        let Some((picture, block, [x, y])) = compose_group(pictures, position, size) else {
            *shift = CaptionShift::default();
            return;
        };
        let moving = match channel {
            Channel::Podcast => settings.yield_podcast == YieldMode::Move,
            Channel::Police => settings.yield_police == YieldMode::Move,
        };
        let target = aside_target([x, y], block, size, zone, native && moving);
        shift.retarget((target[1] - y) as f32, now);
        let offset = shift.sample(now).round() as i32;
        layers.push((picture, [x, y + offset]));
    };

    if podcast_anchored && police_anchored {
        // Anchored channels keep the exact previous stacked layout.
        let mut pictures = Vec::new();
        if let Some(p) = podcast_pic {
            pictures.push(p);
        }
        pictures.extend(police_pics);
        let moving = (podcast_present && settings.yield_podcast == YieldMode::Move)
            || (settings.yield_police == YieldMode::Move && police_present);
        if let Some((picture, block, [x, y])) = compose_group(pictures, settings.position, size) {
            let target = aside_target([x, y], block, size, zone, native && moving);
            shift_podcast.retarget((target[1] - y) as f32, now);
            let offset = shift_podcast.sample(now).round() as i32;
            layers.push((picture, [x, y + offset]));
        }
        *shift_police = CaptionShift::default();
    } else {
        if let Some(p) = podcast_pic {
            let position = if podcast_anchored {
                settings.position
            } else {
                settings.channel_position(Channel::Podcast)
            };
            add(vec![p], position, Channel::Podcast, shift_podcast);
        } else {
            *shift_podcast = CaptionShift::default();
        }
        if police_present {
            let position = if police_anchored {
                settings.position
            } else {
                settings.channel_position(Channel::Police)
            };
            add(police_pics, position, Channel::Police, shift_police);
        } else {
            *shift_police = CaptionShift::default();
        }
    }
    layers
}

/// One channel group: anchor line first, the rest stacked away from the
/// nearest edge (`place_stack`), anchored on the chosen position.
fn compose_group(
    mut pictures: Vec<(Picture, u32)>,
    position: Option<[f32; 2]>,
    client: [i32; 2],
) -> Option<(Picture, [i32; 2], [i32; 2])> {
    let anchor = pictures.remove(0);
    let anchor_h = anchor.0.height;
    let anchor_w = anchor.0.width;
    let anchor_inset = anchor.1 as i32;
    let grow_up = grows_up(position);
    let mut order: Vec<(Picture, u32)> = Vec::new();
    if grow_up {
        for line in pictures.into_iter().rev() {
            order.push(line);
        }
        order.push(anchor);
    } else {
        order.push(anchor);
        order.extend(pictures);
    }
    let picture = stack_all(&order);
    let anchor_y = if grow_up { picture.height - anchor_h } else { 0 };
    let block = [picture.width as i32, picture.height as i32];
    let [x, y] = place_stack(
        position,
        client,
        [picture.width as i32, picture.height as i32],
        [anchor_w as i32, anchor_h as i32],
        anchor_y as i32,
        anchor_inset,
    );
    Some((picture, block, [x, y]))
}

/// Blends one or more independently placed caption layers into a single
/// layered-window bitmap (the union rectangle) and shows it.
fn present_layers(ours: HWND, origin: POINT, layers: Vec<(Picture, [i32; 2])>) -> bool {
    match layers.as_slice() {
        [] => false,
        [(picture, [x, y])] => {
            let Some(surface) = Surface::caption(picture) else {
                return false;
            };
            surface.show(ours, [origin.x + *x, origin.y + *y])
        }
        _ => {
            let min_x = layers.iter().map(|(_, p)| p[0]).min().unwrap_or(0);
            let min_y = layers.iter().map(|(_, p)| p[1]).min().unwrap_or(0);
            let max_x = layers
                .iter()
                .map(|(pic, p)| p[0] + pic.width as i32)
                .max()
                .unwrap_or(min_x);
            let max_y = layers
                .iter()
                .map(|(pic, p)| p[1] + pic.height as i32)
                .max()
                .unwrap_or(min_y);
            let Some(mut surface) = Surface::new([(max_x - min_x).max(1), (max_y - min_y).max(1)]) else {
                return false;
            };
            surface.pixels().fill([0; 4]);
            for (picture, [x, y]) in &layers {
                surface.blend(picture, [x - min_x, y - min_y]);
            }
            surface.show(ours, [origin.x + min_x, origin.y + min_y])
        }
    }
}

const CLOSED: WINDOW_EX_STYLE = WINDOW_EX_STYLE(
    WS_EX_LAYERED.0
        | WS_EX_TRANSPARENT.0
        | WS_EX_TOPMOST.0
        | WS_EX_TOOLWINDOW.0
        | WS_EX_NOACTIVATE.0,
);
const OPEN: WINDOW_EX_STYLE =
    WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0);

fn interaction(window: HWND, open: bool) {
    ui::set_active(open);
    unsafe {
        SetWindowLongPtrW(
            window,
            GWL_EXSTYLE,
            if open { OPEN.0 } else { CLOSED.0 } as isize,
        );
        let _ = SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

#[derive(Default)]
struct Preview {
    key: Option<(Settings, [i32; 2], u64)>,
    picture: Option<(Picture, u32)>,
}

impl Preview {
    fn refresh(&mut self, mut settings: Settings, size: [i32; 2], appearance: u64) {
        // Moving an unchanged caption must not rerasterize its text or outline.
        settings.position = None;
        settings.podcast.position = None;
        settings.police_style.position = None;
        let key = (settings, size, appearance);
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        let channel = settings.preview_channel();
        let text = subtitle::Text {
            // Localized speaker label: "Locutor" in Spanish, "Speaker" in English.
            speaker: ui::preview_speaker(settings.menu_english()).into(),
            body: ui::label(settings.menu_english(), 27).into(),
            game_names: subtitle::game_names(),
        };
        self.picture =
            subtitle::raster_channel(&text, size.map(|v| v as u32), settings, true, channel);
    }
    fn place(&self, settings: Settings, size: [i32; 2]) -> Option<([i32; 2], [i32; 2])> {
        let channel = settings.preview_channel();
        self.picture.as_ref().map(|(p, inset)| {
            let caption = [p.width as i32, p.height as i32];
            (
                menu::place(settings.channel_position(channel), size, caption, *inset as i32),
                caption,
            )
        })
    }
}

// Opt-in output from a real GDI raster, without starting or focusing the game.
#[cfg(test)]
#[test]
fn menu_composites_at_1440p_and_restores_hit_testing() {
    let size = [2560, 1440];
    let mut surface = Surface::new(size).unwrap();
    let mut ui = ui::Ui::default();
    let mut settings = Settings {
        anchor: menu::Anchor::Podcast,
        ..Default::default()
    };
    if std::env::var_os("RADIO_SUBS_MENU_PREVIEW_LANG").is_some_and(|v| v == "en") {
        settings.menu_language = menu::MenuLanguage::English;
    }
    if let Some(pos) = std::env::var_os("RADIO_SUBS_MENU_PREVIEW_POS") {
        if let Some((x, y)) = pos
            .to_string_lossy()
            .split_once(',')
            .and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?)))
        {
            settings.position = Some([x, y]);
        }
    }
    let mut sample = Preview::default();
    sample.refresh(settings, size, 0);
    surface.dim();
    let ((pos, _), (caption, _)) = sample
        .place(settings, size)
        .zip(sample.picture.as_ref())
        .unwrap();
    surface.blend(caption, pos);
    let layout = ui::Layout::new(size, 144);
    let panel = ui.paint(surface.dc, layout, settings, subtitle::style_values());
    surface.finish_panel(panel, layout.corner_radius(), layout.shadow_radius());
    assert!(panel.right < size[0] && panel.bottom < size[1]);
    // Outside the panel (and its shadow) the dimmed backdrop is untouched.
    assert_eq!(surface.pixels()[0], [11, 8, 6, 48]);
    // Inside the top gold hairline the colour is premultiplied trim gold at panel alpha (BGR).
    let radius = layout.corner_radius();
    let i = ((panel.top + 1) * size[0] + panel.left + radius + 12) as usize;
    let premul = |c: u8| ((u32::from(c) * u32::from(ui::PANEL_ALPHA) + 127) / 255) as u8;
    let [tr, tg, tb] = ui::palette_color(ui::C_TRIM);
    let trim = [
        premul(tb),
        premul(tg),
        premul(tr),
        ui::PANEL_ALPHA,
    ];
    assert_eq!(surface.pixels()[i], trim);
    // The panel body is translucent and cool dark (premultiplied petrol base).
    let body_x = panel.left + layout.px(8);
    let body_y = panel.top + layout.px(500);
    let body = surface.pixels()[(body_y * size[0] + body_x) as usize];
    let [br, bg, bb] = ui::palette_color(ui::C_PANEL);
    assert_eq!(
        body,
        [
            premul(bb),
            premul(bg),
            premul(br),
            ui::PANEL_ALPHA
        ],
        "panel body pixel"
    );
    // The rounded corner is anti-aliased (partially transparent) rather than square.
    let corner = surface.pixels()[(panel.top * size[0] + panel.left) as usize];
    assert!(corner[3] > 48 && corner[3] < 255, "corner alpha {}", corner[3]);
    // The soft shadow adds translucent darkness just outside the panel edge.
    let shadow = surface.pixels()[((panel.top + panel.bottom) / 2 * size[0] + panel.left - 2) as usize];
    assert!(shadow[3] > 48, "shadow alpha {}", shadow[3]);
    let caption_start = (pos[1] * size[0] + pos[0]) as usize;
    assert!(
        surface.pixels()[caption_start..]
            .iter()
            .any(|pixel| pixel[3] > 48)
    );
    unsafe {
        let hit = || wndproc(HWND::default(), WM_NCHITTEST, WPARAM(0), LPARAM(0)).0;
        assert_eq!(hit(), -1);
        ui::set_active(true);
        assert_eq!(hit(), 1);
        ui::set_active(false);
        assert_eq!(hit(), -1);
    }
    if let Some(output) = std::env::var_os("RADIO_SUBS_MENU_PREVIEW") {
        let mut ppm = format!("P6\n{} {}\n255\n", size[0], size[1]).into_bytes();
        for &[b, g, r, a] in surface.pixels().iter() {
            ppm.extend(
                [r, g, b].map(|c| c.saturating_add(((u16::from(255 - a) * 55) / 255) as u8)),
            );
        }
        std::fs::write(output, ppm).unwrap();
    }
}

#[cfg(test)]
#[test]
fn menu_repaint_reuses_gdi_objects_and_measures_full_redraw() {
    let size = [2560, 1440];
    let mut surface = Surface::new(size).unwrap();
    let mut ui = ui::Ui::default();
    let settings = Settings {
        anchor: menu::Anchor::Ninguno,
        ..Default::default()
    };
    let layout = ui::Layout::new(size, 144);
    let limits = subtitle::style_values();
    let base = ui::gdi_live();
    let panel = ui.paint(surface.dc, layout, settings, limits);
    surface.finish_panel(panel, layout.corner_radius(), layout.shadow_radius());
    let after_first = ui::gdi_live();
    assert!(after_first > base, "first paint creates the reusable GDI objects");
    let frames = 8u32;
    let mut total = Duration::ZERO;
    let mut slowest = Duration::ZERO;
    for _ in 0..frames {
        let started = Instant::now();
        surface.dim();
        let panel = ui.paint(surface.dc, layout, settings, limits);
        surface.finish_panel(panel, layout.corner_radius(), layout.shadow_radius());
        let elapsed = started.elapsed();
        total += elapsed;
        slowest = slowest.max(elapsed);
        assert_eq!(
            ui::gdi_live(),
            after_first,
            "repaints must reuse fonts, brushes and pens"
        );
    }
    let average = total / frames;
    println!(
        "menu full redraw 2560x1440 dpi 144 (dim + GDI panel + AA corners + shadow): avg {:.2} ms, worst {:.2} ms",
        average.as_secs_f64() * 1000.0,
        slowest.as_secs_f64() * 1000.0
    );
    assert!(average < Duration::from_millis(100), "redraw too slow: {average:?}");
    drop(ui);
    assert_eq!(ui::gdi_live(), base, "closing the menu releases every GDI object");
}

#[cfg(test)]
#[test]
fn stack_grows_away_from_the_nearest_edge_and_pins_the_anchor() {
    // Default (bottom) and the bottom half grow upward; the top half downward.
    assert!(grows_up(None));
    assert!(grows_up(Some([0.5, 0.9])));
    assert!(grows_up(Some([0.5, 0.5])));
    assert!(!grows_up(Some([0.5, 0.1])));

    let client = [1000, 1000];
    // Two stacked lines: block 400x84, anchor line 400x40.
    let block = [400, 84];
    let anchor = [400, 40];
    // Bottom half, anchor at the bottom of the block (anchor_y = 44).
    assert_eq!(
        place_stack(Some([0.5, 0.8]), client, block, anchor, 44, 0),
        [300, 736]
    );
    // Top half, anchor at the top of the block (anchor_y = 0).
    assert_eq!(
        place_stack(Some([0.5, 0.2]), client, block, anchor, 0, 0),
        [300, 180]
    );
    // Centre: half counts as the bottom half, so the stack grows up.
    assert_eq!(
        place_stack(Some([0.5, 0.5]), client, block, anchor, 44, 0),
        [300, 436]
    );
    // Near the bottom edge the block clamps and never leaves the screen.
    let [x, y] = place_stack(Some([0.5, 1.0]), client, [400, 300], anchor, 260, 0);
    assert_eq!([x, y], [300, 700]);
    assert!(y >= 0 && y + 300 <= client[1]);
    // Default position pins the anchor baseline to the bottom margin.
    assert_eq!(place_stack(None, client, block, anchor, 44, 9), [300, 907]);
}

#[test]
fn independent_channels_use_their_own_size_and_position() {
    let size = [1920, 1080];
    let zone = NativeZone {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let now = Instant::now();
    let pic = |width: u32, height: u32| {
        (
            Picture {
                width,
                height,
                pixels: vec![[0; 3]; (width * height) as usize],
                alpha: None,
            },
            0u32,
        )
    };
    // Podcast anchored, police independent: each uses its own position/size.
    let settings = Settings {
        anchor: menu::Anchor::Podcast,
        position: Some([0.5, 0.9]),
        police_style: menu::ChannelStyle {
            size: Some(6.0),
            position: Some([0.2, 0.3]),
            position_set: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut sp = CaptionShift::default();
    let mut sl = CaptionShift::default();
    let layers = layout_layers(
        settings,
        size,
        Some(pic(400, 40)),
        vec![pic(600, 80)],
        false,
        zone,
        now,
        &mut sp,
        &mut sl,
    );
    assert_eq!(layers.len(), 2);
    assert_eq!([layers[0].0.width, layers[0].0.height], [400, 40]);
    assert_eq!([layers[1].0.width, layers[1].0.height], [600, 80]);
    assert_eq!(layers[0].1, menu::place(Some([0.5, 0.9]), size, [400, 40], 0));
    assert_eq!(layers[1].1, menu::place(Some([0.2, 0.3]), size, [600, 80], 0));
    assert_ne!(layers[0].1, layers[1].1);

    // Both unanchored: each channel keeps its own position and raster size.
    let settings = Settings {
        anchor: menu::Anchor::Ninguno,
        podcast: menu::ChannelStyle {
            size: Some(2.0),
            position: Some([0.25, 0.2]),
            position_set: true,
            ..Default::default()
        },
        police_style: menu::ChannelStyle {
            size: Some(6.0),
            position: Some([0.75, 0.8]),
            position_set: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let raster = |text: &str, channel: Channel| {
        let text = subtitle::Text {
            speaker: "LOCUTOR".into(),
            body: text.into(),
            game_names: true,
        };
        subtitle::raster_channel(&text, [size[0] as u32, size[1] as u32], settings, false, channel)
            .unwrap()
    };
    let podcast = raster("Hola desde el pódcast", Channel::Podcast);
    let police = raster("Alto, policía", Channel::Police);
    assert!(
        podcast.0.height < police.0.height,
        "channel sizes must be rasterized independently: {} vs {}",
        podcast.0.height,
        police.0.height
    );
    let mut sp = CaptionShift::default();
    let mut sl = CaptionShift::default();
    let layers = layout_layers(
        settings,
        size,
        Some(podcast),
        vec![police],
        false,
        zone,
        now,
        &mut sp,
        &mut sl,
    );
    assert_eq!(layers.len(), 2);
    assert!(
        layers[0].1[1] < layers[1].1[1],
        "independent positions must be respected: {:?} vs {:?}",
        layers[0].1,
        layers[1].1
    );
}

#[test]
fn anchored_channels_stack_together_like_before() {
    let size = [1920, 1080];
    let zone = NativeZone {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let now = Instant::now();
    let pic = |width: u32, height: u32| {
        (
            Picture {
                width,
                height,
                pixels: vec![[0; 3]; (width * height) as usize],
                alpha: None,
            },
            0u32,
        )
    };
    let settings = Settings {
        anchor: menu::Anchor::Todos,
        position: Some([0.5, 0.9]),
        ..Default::default()
    };
    let mut sp = CaptionShift::default();
    let mut sl = CaptionShift::default();
    let layers = layout_layers(
        settings,
        size,
        Some(pic(400, 40)),
        vec![pic(400, 60)],
        false,
        zone,
        now,
        &mut sp,
        &mut sl,
    );
    assert_eq!(layers.len(), 1, "anchored channels share one stacked layer");
    assert_eq!([layers[0].0.width, layers[0].0.height], [400, 102]);
    assert_eq!(
        layers[0].1,
        place_stack(Some([0.5, 0.9]), size, [400, 102], [400, 40], 62, 0)
    );

    // Podcast alone still uses the legacy stack.
    let layers = layout_layers(
        settings,
        size,
        Some(pic(400, 40)),
        vec![],
        false,
        zone,
        now,
        &mut sp,
        &mut sl,
    );
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].1, menu::place(Some([0.5, 0.9]), size, [400, 40], 0));

    // Police unanchored: its own group is separate from the anchored podcast.
    let settings = Settings {
        anchor: menu::Anchor::Podcast,
        position: Some([0.5, 0.9]),
        police_style: menu::ChannelStyle {
            position: Some([0.5, 0.2]),
            position_set: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let layers = layout_layers(
        settings,
        size,
        Some(pic(400, 40)),
        vec![pic(400, 60), pic(400, 30)],
        false,
        zone,
        now,
        &mut sp,
        &mut sl,
    );
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0].0.height, 40, "anchored podcast stays unstacked");
    assert_eq!(layers[1].0.height, 92, "unanchored police stacks its own lines");
}

#[test]
fn native_zone_estimate_grows_with_size_background_and_speaker() {
    let client = [1920, 1080];
    let small = estimate_native_zone(client, 1, 0, false);
    let medium = estimate_native_zone(client, 2, 0, false);
    let large = estimate_native_zone(client, 3, 0, false);
    let unknown = estimate_native_zone(client, 0, 0, false);
    assert_eq!(unknown, medium);
    assert_eq!(small.bottom, 983);
    assert!(small.top > medium.top && medium.top > large.top);
    assert_eq!(small.left, 144);
    assert_eq!(small.right, 1776);
    let boxed = estimate_native_zone(client, 2, 2, true);
    let named = estimate_native_zone(client, 2, 0, true);
    assert!(boxed.top < named.top && named.top < medium.top);
}

#[test]
fn aside_moves_only_overlapping_blocks_and_stays_on_screen() {
    let client = [1000, 1000];
    let zone = NativeZone { left: 100, top: 800, right: 900, bottom: 910 };
    let block = [400, 84];
    let bottom = [300, 907];
    // Bottom block overlaps the zone: it moves just above it.
    assert_eq!(aside_target(bottom, block, client, zone, true), [300, 716]);
    // Inactive or non-overlapping (centre/top) blocks stay put.
    assert_eq!(aside_target(bottom, block, client, zone, false), bottom);
    assert_eq!(aside_target([300, 436], block, client, zone, true), [300, 436]);
    assert_eq!(aside_target([300, 180], block, client, zone, true), [300, 180]);
    // Upper-half block that overlaps moves just below the zone, clamped on screen.
    let upper_zone = NativeZone { left: 100, top: 550, right: 900, bottom: 800 };
    assert_eq!(
        aside_target([300, 300], [400, 300], client, upper_zone, true),
        [300, 700]
    );
    // An oversized block still never leaves the screen.
    for base in [[300, 0], [300, 50], [300, 900]] {
        let p = aside_target(base, [400, 950], client, zone, true);
        assert!(p[1] >= 0 && p[1] + 950 <= client[1], "{p:?}");
    }
}

#[test]
fn shift_animates_aside_and_returns_to_place_over_120ms() {
    let t0 = Instant::now();
    let mut shift = CaptionShift::default();
    assert!(!shift.busy());
    shift.retarget(100.0, t0);
    assert!(shift.busy());
    assert_eq!(shift.sample(t0), 0.0);
    let mid = t0 + Duration::from_millis(60);
    assert!((shift.sample(mid) - 50.0).abs() < 1.0);
    let end = t0 + Duration::from_millis(120);
    assert_eq!(shift.sample(end), 100.0);
    assert!(!shift.busy());
    // Native subtitle gone: back to the original spot with the same transition.
    shift.retarget(0.0, end);
    assert!(shift.busy());
    assert_eq!(shift.sample(end), 100.0);
    assert!((shift.sample(end + Duration::from_millis(60)) - 50.0).abs() < 1.0);
    assert_eq!(shift.sample(end + Duration::from_millis(120)), 0.0);
    assert!(!shift.busy());
    // A target change mid-flight starts from the current visual offset.
    shift.retarget(80.0, end);
    let mid = end + Duration::from_millis(60);
    let current = shift.sample(mid);
    shift.retarget(0.0, mid);
    assert!((shift.value(mid) - current).abs() < 0.01);
    assert_eq!(shift.sample(mid + Duration::from_millis(120)), 0.0);
}

pub fn run(store: Store, mut settings: Settings) {
    if crate::settings_bridge::is_initialized() {
        settings = crate::settings_bridge::current();
    }
    // SAFETY: the overlay thread owns all Win32/GDI handles below.
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("radio-subs-overlay"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let Ok(ours) = CreateWindowExW(
            CLOSED,
            w!("radio-subs-overlay"),
            w!("radio-subs"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            tracing::warn!("radio-subs: no pude crear la ventana de subtítulos");
            return;
        };
        tracing::info!("radio-subs: ventana de subtítulos lista");
        let mut game: Option<HWND> = None;
        let mut tick = 0u32;
        let mut shown = false;
        let mut drawn = None;
        let mut caption_ready = false;
        let mut menu: Option<ui::Ui> = None;
        let mut input_guard = crate::input_guard::InputGuard::default();
        let mut panel = None::<Surface>;
        let mut preview = Preview::default();
        let mut shift_podcast = CaptionShift::default();
        let mut shift_police = CaptionShift::default();
        let mut prior = None;
        let mut key_down = false;
        let mut unfocused_ticks: u32 = 0;
        let mut pad = settings.pad.then(ui::Pad::new);
        let mut last_poll = Instant::now() - Duration::from_millis(500);
        let mut prompt = crate::menu_prompt::Prompt::new();
        loop {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            tick = tick.wrapping_add(1);
            // Re-read config.ini / estilo.ini periodically and apply changes
            // in hot, including edits made by VISE or by hand while playing.
            let mut force_close = false;
            if last_poll.elapsed() >= Duration::from_millis(200) {
                last_poll = Instant::now();
                if crate::settings_bridge::poll() {
                    settings = crate::settings_bridge::current();
                    drawn = None;
                    preview = Preview::default();
                }
                if !crate::settings_bridge::menus().f4 && menu.is_some() {
                    force_close = true;
                }
            }
            if game.is_none_or(|g| !IsWindow(Some(g)).as_bool()) || tick % 40 == 0 {
                game = game_window(ours, prompt.as_deref().map(crate::menu_prompt::Prompt::window));
            }
            let Some(g) = game else {
                if let Some(p) = prompt.as_mut().filter(|p| p.is_visible()) {
                    p.hide();
                }
                // The game window vanished while the menu was open: never leave
                // input suppressed behind a hidden/closed window.
                if menu.take().is_some() {
                    input_guard.release();
                    interaction(ours, false);
                    panel = None;
                    preview = Preview::default();
                    drawn = None;
                }
                if shown {
                    let _ = ShowWindow(ours, SW_HIDE);
                    shown = false;
                }
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            let mut client = RECT::default();
            let _ = GetClientRect(g, &mut client);
            let size = [client.right.max(0), client.bottom.max(0)];
            let mut origin = POINT::default();
            let _ = ClientToScreen(g, &mut origin);
            let foreground = GetForegroundWindow();
            let game_visible =
                foreground == g && !IsIconic(g).as_bool() && size[0] > 0 && size[1] > 0;
            let menu_focused =
                foreground == ours && !IsIconic(g).as_bool() && size[0] > 0 && size[1] > 0;
            let can_input = game_visible || menu.is_some() && menu_focused;
            // First-run conflict prompt / old-updater notice (keyboard + gamepad).
            if let Some(p) = prompt.as_mut()
                && menu.is_none()
                && (game_visible || p.is_visible())
            {
                let conflicts = crate::settings_bridge::pending_conflicts();
                let hint = crate::settings_bridge::extras_notice_pending();
                let notice = crate::menu_modes::pending_notice(&conflicts, hint);
                if notice.is_some() || p.is_visible() {
                    let request = if game_visible { notice } else { None };
                    let mut grect = RECT::default();
                    let _ = GetWindowRect(g, &mut grect);
                    if p.frame(request, grect)
                        && let Some(answer) = p.answer.take()
                    {
                        match answer {
                            crate::menu_prompt::Answer::Hint => {
                                let _ = crate::settings_bridge::dismiss_extras_notice();
                            }
                            crate::menu_prompt::Answer::Conflict(choice) => {
                                let _ = crate::settings_bridge::answer_prompt(
                                    choice,
                                    settings.menu_english(),
                                );
                            }
                        }
                        settings = crate::settings_bridge::current();
                        drawn = None;
                    }
                }
            }
            let can_input = can_input && !prompt.as_ref().is_some_and(|p| p.is_visible());
            // Track the key even while focus moves between the game and the
            // menu: gating the read itself made a held F3 look "released"
            // during the hand-over and reopened the menu right after closing.
            let fresh_key = crate::input_guard::menu_input(|| GetAsyncKeyState(settings.key) < 0);
            let previous_key = std::mem::replace(&mut key_down, fresh_key);
            let f4_enabled = crate::settings_bridge::menus().f4;
            let keyboard_toggle = f4_enabled && can_input && fresh_key && !previous_key;
            let mut pad_inputs = [None; 6];
            let mut next = 0;
            let pad_toggle = f4_enabled
                && can_input
                && pad.as_mut().is_some_and(|p| {
                    p.poll(Instant::now(), menu.is_some(), |input| {
                        pad_inputs[next] = Some(input);
                        next += 1;
                    })
                });
            let toggle = keyboard_toggle || pad_toggle;
            let opening = toggle && menu.is_none() && game_visible;
            if opening {
                menu = Some(ui::Ui::default());
                interaction(ours, true);
                input_guard.acquire(g);
                prior = None;
            }
            let appearance = APPEARANCE.load(Ordering::Acquire);
            let mut close = force_close;
            if let Some(editor) = &mut menu {
                let dpi = GetDpiForWindow(g);
                let layout = ui::Layout::new(size, dpi);
                let limits = subtitle::style_values();
                preview.refresh(settings, size, appearance);
                let frame = ui::Frame {
                    window: ours,
                    client: size,
                    layout,
                    sample: preview.place(settings, size),
                    limits,
                    store: &store,
                };
                // Focus takes a few ticks to reach the menu after opening:
                // only a sustained loss of focus closes it.
                if menu_focused || opening {
                    unfocused_ticks = 0;
                } else {
                    unfocused_ticks = unfocused_ticks.saturating_add(1);
                }
                close = close || (!opening && (toggle || unfocused_ticks > 10));
                if !close {
                    ui::drain(|event| {
                        if !close {
                            close = editor.event(event, &mut settings, &frame);
                        }
                    });
                    for event in pad_inputs.into_iter().flatten() {
                        if !close {
                            close = editor.event(event, &mut settings, &frame);
                        }
                    }
                }
                if !close {
                    let error = menu::LANGUAGE_ERROR.load(Ordering::Relaxed);
                    let stamp = (origin.x, origin.y, size, dpi, appearance, error);
                    if editor.dirty || prior != Some(stamp) {
                        if panel.as_ref().is_none_or(|s| s.size != size) {
                            editor.reset_paint();
                            panel = Surface::new(size);
                        }
                        if let Some(surface) = &mut panel {
                            surface.dim();
                            preview.refresh(settings, size, appearance);
                            if let Some(((p, _), (pos, _))) =
                                preview.picture.as_ref().zip(preview.place(settings, size))
                            {
                                surface.blend(p, pos);
                            }
                            let opaque = editor.paint(surface.dc, layout, settings, limits);
                            surface.finish_panel(
                                opaque,
                                layout.corner_radius(),
                                layout.shadow_radius(),
                            );
                            close = !surface.show(ours, [origin.x, origin.y]);
                            prior = Some(stamp);
                            editor.dirty = false;
                        } else {
                            close = true;
                        }
                    }
                    if opening && !close {
                        let _ = ShowWindow(ours, SW_SHOWNOACTIVATE);
                        shown = true;
                        // Give this window UI focus without attaching input queues.
                        if SetForegroundWindow(ours).as_bool() && GetForegroundWindow() == ours {
                            let _ = ClipCursor(None);
                        } else {
                            close = true;
                        }
                    }
                }
                if close {
                    editor.finish_gesture(&frame, settings);
                }
            }
            if close {
                let restore_game = GetForegroundWindow() == ours;
                input_guard.release();
                interaction(ours, false);
                if restore_game {
                    let _ = SetForegroundWindow(g);
                }
                let _ = ShowWindow(ours, SW_HIDE);
                shown = false;
                menu = None;
                panel = None;
                preview = Preview::default();
                drawn = None;
            }
            if menu.is_none() {
                let serial = NUMBER.load(Ordering::Acquire);
                let native =
                    crate::radio::native_subtitle_active() && !crate::radio::game_subtitles_off();
                let stamp = (serial, appearance, size, origin.x, origin.y, native);
                if drawn != Some(stamp) || shift_podcast.busy() || shift_police.busy() {
                    drawn = Some(stamp);
                    let primary = TEXT.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let police = POLICE.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let now = Instant::now();
                    caption_ready = draw_caption(
                        ours,
                        origin,
                        size,
                        settings,
                        primary,
                        police,
                        native,
                        &mut shift_podcast,
                        &mut shift_police,
                        now,
                    );
                }
                let visible = GetForegroundWindow() == g && !IsIconic(g).as_bool();
                let show = visible && caption_ready;
                if show != shown {
                    let _ = ShowWindow(ours, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
                    shown = show;
                }
            }
            std::thread::sleep(Duration::from_millis(16));
        }
    }
}
