//! Draws the caption on a click-through, topmost layered window placed over
//! the game window's client area. The caption raster is VODKA's own
//! (`subtitle.rs`, GDI), so it looks the same as the built-in prototype.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, SIZE, WPARAM, LRESULT, COLORREF};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

#[path = "overlay_subtitle.rs"]
mod subtitle;

pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<[u8; 3]>,
    alpha: Option<Vec<u8>>,
}

fn parse_hex_rgb(value: &str) -> Option<[u8; 3]> {
    let hex = value.trim().strip_prefix('#').unwrap_or(value.trim());
    if hex.len() != 6 {
        return None;
    }
    Some([
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ])
}

static NUMBER: AtomicU64 = AtomicU64::new(0);
static TEXT: Mutex<Option<subtitle::Text>> = Mutex::new(None);

pub fn configure_subtitles(path: &std::path::Path) {
    subtitle::configure(path);
}
pub fn set_subtitle_size(value: u8) {
    subtitle::set_game_size(value);
}
pub fn set_subtitle_background(value: u8) {
    subtitle::set_game_background(value);
}
pub fn show_at_bottom(speaker: &str, body: &str) {
    *TEXT.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(subtitle::Text { speaker: speaker.to_owned(), body: body.to_owned() });
    NUMBER.fetch_add(1, Ordering::AcqRel);
}
pub fn hide_bottom() {
    let mut t = TEXT.lock().unwrap_or_else(|e| e.into_inner());
    if t.take().is_some() {
        NUMBER.fetch_add(1, Ordering::AcqRel);
    }
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_NCHITTEST {
        return LRESULT(-1); // HTTRANSPARENT
    }
    // SAFETY: default handling of our own window.
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// The game's main window: the largest visible top-level window of this
/// process that is not ours.
fn game_window(ours: HWND) -> Option<HWND> {
    struct Find {
        ours: HWND,
        best: Option<(i64, HWND)>,
    }
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        // SAFETY: `lp` is our `Find`.
        let find = unsafe { &mut *(lp.0 as *mut Find) };
        let mut pid = 0;
        // SAFETY: plain window queries.
        unsafe {
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == GetCurrentProcessId() && h != find.ours && IsWindowVisible(h).as_bool() {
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
    let mut find = Find { ours, best: None };
    // SAFETY: the callback only touches `find` during the call.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut find as *mut Find as isize));
    }
    find.best.map(|(_, h)| h)
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut [u8; 4],
    size: (i32, i32),
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: objects we created.
        unsafe {
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn surface(picture: &Picture) -> Option<Surface> {
    let (w, h) = (picture.width as i32, picture.height as i32);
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
    // SAFETY: a fresh memory DC and a top-down 32-bit DIB section.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        SelectObject(dc, bitmap.into());
        let bits = bits.cast::<[u8; 4]>();
        let alpha = picture.alpha.as_deref();
        for (i, [r, g, b]) in picture.pixels.iter().enumerate() {
            let a = alpha.map_or(255, |a| a[i]);
            // Premultiplied BGRA, as the raster already scales colour by coverage.
            bits.add(i).write([*b, *g, *r, a]);
        }
        Some(Surface { dc, bitmap, bits, size: (w, h) })
    }
}

/// Window thread: follows the game window and the current caption.
pub fn run() {
    // SAFETY: plain Win32 window setup on this thread.
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("radio-subs-overlay"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let Ok(ours) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("radio-subs-overlay"),
            w!("radio-subs"),
            WS_POPUP,
            0, 0, 1, 1,
            None, None, Some(instance.into()), None,
        ) else {
            tracing::warn!("radio-subs: no pude crear la ventana de subtítulos");
            return;
        };
        tracing::info!("radio-subs: ventana de subtítulos lista");
        let mut drawn = u64::MAX;
        let mut placed: Option<(RECT, bool)> = None;
        let mut current: Option<(Surface, u32)> = None;
        let mut game: Option<HWND> = None;
        let mut tick = 0u32;
        loop {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            tick = tick.wrapping_add(1);
            if game.is_none_or(|g| !IsWindow(Some(g)).as_bool()) || tick % 40 == 0 {
                game = game_window(ours);
            }
            let Some(g) = game else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            let mut client = RECT::default();
            let _ = GetClientRect(g, &mut client);
            let mut origin = POINT::default();
            let _ = ClientToScreen(g, &mut origin);
            let rect = RECT {
                left: origin.x,
                top: origin.y,
                right: origin.x + client.right,
                bottom: origin.y + client.bottom,
            };
            let fg = GetForegroundWindow();
            let visible = fg == g && !IsIconic(g).as_bool();
            let number = NUMBER.load(Ordering::Acquire);
            let size_changed = placed.is_none_or(|(r, _)| r != rect);
            if number != drawn || size_changed {
                drawn = number;
                let text = TEXT.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let (w, h) = ((rect.right - rect.left).max(0) as u32, (rect.bottom - rect.top).max(0) as u32);
                current = text
                    .and_then(|t| subtitle::raster(&t, [w, h]))
                    .filter(|(p, inset)| p.width <= w && p.height + inset <= h)
                    .and_then(|(p, inset)| surface(&p).map(|s| (s, inset)));
                match &current {
                    Some((s, inset)) => {
                        let pos = POINT {
                            x: rect.left + (rect.right - rect.left - s.size.0) / 2,
                            y: rect.bottom - *inset as i32 - s.size.1,
                        };
                        let size = SIZE { cx: s.size.0, cy: s.size.1 };
                        let src = POINT::default();
                        let blend = BLENDFUNCTION {
                            BlendOp: AC_SRC_OVER as u8,
                            BlendFlags: 0,
                            SourceConstantAlpha: 255,
                            AlphaFormat: AC_SRC_ALPHA as u8,
                        };
                        let _ = UpdateLayeredWindow(
                            ours, None, Some(&pos), Some(&size), Some(s.dc), Some(&src),
                            COLORREF(0), Some(&blend), ULW_ALPHA,
                        );
                    }
                    None => {}
                }
                // Keep whether the window is shown: resetting it here meant a
                // cleared caption never hid the window.
                placed = Some((rect, placed.is_some_and(|(_, shown)| shown)));
            }
            let show = visible && current.is_some();
            if placed.is_some_and(|(_, shown)| shown != show) {
                let _ = ShowWindow(ours, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
                if show {
                    let _ = SetWindowPos(ours, Some(HWND_TOPMOST), 0, 0, 0, 0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                placed = placed.map(|(r, _)| (r, show));
            }
            let _ = current.as_ref().map(|(s, _)| s.bits);
            std::thread::sleep(Duration::from_millis(16));
        }
    }
}
