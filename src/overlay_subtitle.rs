//! Radio captions use a proportional antialiased font, not the debug grid.
use super::Picture;
use crate::menu::{Settings, rgb};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};
use windows::{
    Win32::{
        Foundation::{COLORREF, SIZE},
        Graphics::Gdi::*,
    },
    core::PCWSTR,
};

#[derive(Clone)]
pub(crate) struct Text {
    pub speaker: String,
    pub body: String,
    pub game_names: bool,
}

struct Style {
    font: Option<PathBuf>,
    size: f32,
    weight: i32,
    bottom: f32,
    width: f32,
    text: [u8; 3],
    speaker: [u8; 3],
    palette: Vec<[u8; 3]>,
    outline: f32,
    shadow: f32,
    shadow_alpha: u8,
    background: bool,
    background_alpha: u8,
    box_transparent: u8,
    box_solid: u8,
    lines: usize,
}

impl Default for Style {
    fn default() -> Self {
        // Small and baseline from the supplied 1080p reference; speaker color is provisional.
        Self {
            font: None,
            size: 2.8,
            weight: 400,
            bottom: 9.0,
            width: 75.0,
            text: [255; 3],
            speaker: [242, 193, 78],
            palette: Vec::new(),
            outline: 0.13,
            shadow: 0.1,
            shadow_alpha: 165,
            background: false,
            background_alpha: 72,
            box_transparent: 110,
            box_solid: 235,
            lines: 2,
        }
    }
}

impl Style {
    fn read(path: &Path) -> Self {
        let mut style = Self::default();
        let input = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return style,
            Err(e) => {
                tracing::warn!(%e, path = %path.file_name().unwrap_or_default().display(), "radio subtitles: could not read style");
                return style;
            }
        };
        for (key, value) in input
            .trim_start_matches('\u{feff}')
            .lines()
            .filter_map(|s| s.split_once('='))
            .map(|(k, v)| (k.trim(), v.trim()))
        {
            let percent = |min, max| {
                value
                    .parse::<f32>()
                    .ok()
                    .filter(|v| (min..=max).contains(v))
            };
            match key {
                "fuente" if !value.is_empty() => style.font = Some(path.with_file_name(value)),
                "tamano" => {
                    style.size = match value.to_ascii_lowercase().as_str() {
                        "small" => 2.8,
                        "medium" => 3.4,
                        "large" => 4.2,
                        _ => style.size,
                    }
                }
                "peso" => {
                    style.weight = value
                        .parse()
                        .ok()
                        .filter(|w| (100..=900).contains(w))
                        .unwrap_or(style.weight)
                }
                "tamano_pct" => style.size = percent(0.5, 10.0).unwrap_or(style.size),
                "margen_inferior_pct" => style.bottom = percent(0.0, 40.0).unwrap_or(style.bottom),
                "ancho_max_pct" => style.width = percent(10.0, 100.0).unwrap_or(style.width),
                "color_texto" => style.text = rgb(value).unwrap_or(style.text),
                "color_hablante" => {
                    style.speaker = rgb(value).unwrap_or(style.speaker)
                }
                "colores_hablantes" => {
                    style.palette = value.split(',').filter_map(rgb).collect()
                }
                "contorno_pct" => style.outline = percent(0.0, 1.0).unwrap_or(style.outline),
                "sombra_pct" => style.shadow = percent(0.0, 1.0).unwrap_or(style.shadow),
                "sombra_alfa" => style.shadow_alpha = value.parse().unwrap_or(style.shadow_alpha),
                "caja" => style.background = matches!(value, "1" | "true" | "si" | "on"),
                "caja_alfa" => {
                    style.background_alpha = value.parse().unwrap_or(style.background_alpha)
                }
                "caja_transparente_alfa" => style.box_transparent = value.parse().unwrap_or(style.box_transparent),
                "caja_solida_alfa" => style.box_solid = value.parse().unwrap_or(style.box_solid),
                "max_lineas" => {
                    style.lines = value
                        .parse::<usize>()
                        .ok()
                        .filter(|n| (1..=4).contains(n))
                        .unwrap_or(style.lines)
                }
                _ => {}
            }
        }
        style
    }
}

static STYLE: OnceLock<Style> = OnceLock::new();

/// The game's subtitle background option (0 none, 1 transparent, 2 solid);
/// 255 = unknown, the style file decides.
static GAME_BOX: AtomicU8 = AtomicU8::new(255);

/// The game's subtitle size (1 small, 2 medium, 3 large); 0 = unknown.
static GAME_SIZE: AtomicU8 = AtomicU8::new(0);
static GAME_NAMES: AtomicBool = AtomicBool::new(true);

pub(crate) fn set_game_size(value: u8) -> bool { GAME_SIZE.swap(value, Relaxed) != value }
pub(crate) fn set_game_background(value: u8) -> bool { GAME_BOX.swap(value, Relaxed) != value }
pub(crate) fn set_game_names(value: bool) -> bool { GAME_NAMES.swap(value, Relaxed) != value }
pub(crate) fn game_names() -> bool { GAME_NAMES.load(Relaxed) }
pub(crate) fn game_size() -> u8 { GAME_SIZE.load(Relaxed) }
pub(crate) fn game_background() -> u8 { GAME_BOX.load(Relaxed) }

pub(crate) fn style_values() -> [f32; 4] {
    let st = STYLE.get_or_init(Style::default);
    [st.size, if st.background { st.background_alpha.into() } else { 0.0 }, st.outline, st.shadow]
}

pub(crate) fn configure(path: &Path) {
    STYLE.get_or_init(|| Style::read(path));
}

fn be16(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}

/// The `name` table also lets us verify GDI selected the intended face,
/// rather than silently substituting by family or a localized alias.
fn sfnt_names(bytes: &[u8]) -> Option<&[u8]> {
    if !matches!(bytes.get(..4)?, b"\x00\x01\x00\x00" | b"OTTO" | b"true") {
        return None;
    }
    let records = bytes.get(12..12 + 16 * be16(bytes, 4)?)?;
    let rec = records.chunks_exact(16).find(|r| &r[..4] == b"name")?;
    let offset = u32::from_be_bytes(rec[8..12].try_into().ok()?) as usize;
    let length = u32::from_be_bytes(rec[12..16].try_into().ok()?) as usize;
    bytes.get(offset..offset.checked_add(length)?)
}

fn font_names(names: &[u8]) -> Option<Vec<String>> {
    let base = be16(names, 4)?;
    let mut ranked: Vec<_> = names
        .get(6..6 + 12 * be16(names, 2)?)?
        .chunks_exact(12)
        .filter_map(|r| {
            if be16(r, 0)? != 3 || !matches!(be16(r, 2)?, 1 | 10) {
                return None;
            }
            let id = be16(r, 6)?;
            if !matches!(id, 1 | 4) {
                return None;
            }
            let at = base + be16(r, 10)?;
            let raw = names.get(at..at + be16(r, 8)?)?;
            if raw.len() % 2 != 0 {
                return None;
            }
            let units: Vec<_> = raw
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect();
            if units.is_empty() || units.len() >= 32 || units.contains(&0) {
                return None;
            }
            let rank = (id == 4, be16(r, 4)? == 0x409);
            Some((rank, String::from_utf16(&units).ok()?))
        })
        .collect();
    ranked.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let mut result = Vec::new();
    for (_, name) in ranked {
        if !result.contains(&name) {
            result.push(name);
        }
    }
    (!result.is_empty()).then_some(result)
}

struct PrivateFace {
    names: Vec<String>,
    name_table: Vec<u8>,
}

fn private_face(style: &Style) -> Option<&'static PrivateFace> {
    static FACE: OnceLock<Option<PrivateFace>> = OnceLock::new();
    FACE.get_or_init(|| {
        let path = std::env::var_os("LARP_RADIO_SUBS_FONT").filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| style.font.clone())?;
        let load = || {
            let bytes = std::fs::read(&path).ok()?;
            let name_table = sfnt_names(&bytes)?.to_vec();
            let names = font_names(&name_table)?;
            let mut count = 0u32;
            // GDI copies the bytes and keeps the private font registered for this process.
            let handle = unsafe { AddFontMemResourceEx(bytes.as_ptr().cast(), u32::try_from(bytes.len()).ok()?, None, &mut count) };
            (!handle.is_invalid() && count > 0).then_some(PrivateFace { names, name_table })
        };
        let face = load();
        if let Some(face) = &face {
            tracing::info!(face = %face.names[0], path = %path.file_name().unwrap_or_default().display(), "radio subtitles: private font registered");
        } else {
            tracing::warn!(path = %path.file_name().unwrap_or_default().display(), "radio subtitles: could not load TTF/OTF; using Segoe UI");
        }
        face
    }).as_ref()
}

struct Dc {
    dc: HDC,
    font: HFONT,
    bitmap: HBITMAP,
}

impl Drop for Dc {
    fn drop(&mut self) {
        // Delete the DC before the objects selected into it.
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.font.into());
            if !self.bitmap.is_invalid() {
                let _ = DeleteObject(self.bitmap.into());
            }
        }
    }
}

fn lines(
    s: &[u16],
    max: usize,
    width: i32,
    measure: impl Fn(&[u16]) -> i32,
) -> Vec<(usize, usize, bool)> {
    let mut result = Vec::new();
    let mut from = 0;
    while from < s.len() && result.len() < max {
        let mut to = from;
        let mut word = from;
        let last = result.len() + 1 == max;
        let ellipsis = measure(&[0x2026]);
        let mut ellipsis_end = from;
        while to < s.len() {
            let next = to
                + if (0xd800..=0xdbff).contains(&s[to]) && to + 1 < s.len() {
                    2
                } else {
                    1
                };
            if s[to] == b' ' as u16 {
                word = to;
            }
            let measured = measure(&s[from..next]);
            if measured > width {
                break;
            }
            if measured + ellipsis <= width {
                ellipsis_end = next;
            }
            to = next;
        }
        if to == s.len() {
            result.push((from, to, false));
            break;
        }
        if last {
            result.push((from, ellipsis_end, true));
            break;
        }
        if word > from {
            to = word;
        }
        if to == from {
            result.push((from, from, true));
            break;
        }
        result.push((from, to, false));
        from = to;
        while s.get(from) == Some(&(b' ' as u16)) {
            from += 1;
        }
    }
    result
}

/// Recent speakers and their palette slot: each new voice takes a colour no
/// recent voice is using, so the people in one conversation never share one,
/// and a returning voice keeps its colour.
static VOICES: std::sync::Mutex<Vec<(String, usize, u64)>> = std::sync::Mutex::new(Vec::new());
static VOICE_CLOCK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn speaker_color(st: &Style, speaker: &str) -> [u8; 3] {
    let n = st.palette.len();
    if n == 0 || speaker.trim().is_empty() {
        return st.speaker;
    }
    let key = speaker.trim().to_lowercase();
    let now = VOICE_CLOCK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut voices = VOICES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = voices.iter_mut().find(|v| v.0 == key) {
        v.2 = now;
        return st.palette[v.1 % n];
    }
    let slot = if voices.len() < n {
        (0..n).find(|i| !voices.iter().any(|v| v.1 == *i)).unwrap_or(0)
    } else {
        let (oldest, _) = voices.iter().enumerate().min_by_key(|(_, v)| v.2).unwrap();
        voices.remove(oldest).1
    };
    voices.push((key, slot, now));
    st.palette[slot % n]
}

/// Speaker names are stored upper-case (they key colours and roles); the game
/// shows them capitalised per word ("Lugareño", "Policía"), so match that on
/// screen. Each word and each hyphenated part starts with a capital.
pub(crate) fn display_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut start = true;
    for c in name.chars() {
        if c.is_alphabetic() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
        } else {
            out.push(c);
            start = c.is_whitespace() || c == '-';
        }
    }
    out
}

fn speaker_role(speaker: &str) -> Option<usize> {
    let speaker = speaker.trim();
    ["LOCUTOR", "OYENTE", "SENADORA", "SIENNA", "CENTRALITA"].iter()
        .position(|role| speaker.eq_ignore_ascii_case(role))
        .or_else(|| speaker.eq_ignore_ascii_case("POLICÍA").then_some(4))
        .or_else(|| speaker.eq_ignore_ascii_case("POLICIA").then_some(4))
}

pub(crate) fn raster_with(text: &Text, size: [u32; 2], settings: Settings, preview: bool) -> Option<(Picture, u32)> {
    raster_channel(text, size, settings, preview, crate::menu::Channel::Podcast)
}

pub(crate) fn raster_channel(
    text: &Text,
    [width, height]: [u32; 2],
    settings: Settings,
    preview: bool,
    channel: crate::menu::Channel,
) -> Option<(Picture, u32)> {
    let st = STYLE.get_or_init(Style::default);
    let show_name = settings.name_visible(text.game_names);
    let speaker = if show_name { text.speaker.as_str() } else { "" };
    let role = speaker_role(speaker);
    // Manual per-role colours are an opt-in config switch (hidden from the
    // menu); by default every voice takes colours from the palette like the
    // game, including Centralita.
    let manual = role
        .filter(|_| settings.manual_colors)
        .and_then(|i| settings.colors[i]);
    let voice = manual.unwrap_or_else(|| {
        if preview {
            // Preview must not consume or reorder the rolling palette of live voices.
            role.and_then(|i| st.palette.get(i)).copied().unwrap_or(st.speaker)
        } else {
            speaker_color(st, speaker)
        }
    });
    let legacy_alpha = if st.background { st.background_alpha } else { 0 };
    let (size, box_alpha) = settings.appearance_for(channel, GAME_SIZE.load(Relaxed), GAME_BOX.load(Relaxed), st.size, legacy_alpha,
        [st.box_transparent, st.box_solid]);
    let pixels = |pct: f32| (height as f32 * pct / 100.0).round() as i32;
    let px = pixels(size).clamp(8, 320);
    let baseline_margin = pixels(st.bottom) as u32;
    let stroke = pixels(settings.channel_outline(channel).unwrap_or(st.outline)).clamp(0, 8);
    let shadow = pixels(settings.channel_shadow(channel).unwrap_or(st.shadow)).clamp(0, 24);
    let pad = (stroke + shadow + 2).max(px / 5);
    let max_width = ((width as f32 * st.width / 100.0).round() as i32 - 2 * pad).min(8192);
    if max_width < px || baseline_margin >= height {
        return None;
    }
    let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let speaker = display_name(&normalize(speaker));
    let prefix = if speaker.is_empty() {
        String::new()
    } else {
        format!("{speaker}:")
    };
    let sep = if prefix.is_empty() { "" } else { " " };
    let caption: Vec<u16> = format!("{prefix}{sep}{}", normalize(&text.body))
        .encode_utf16()
        .take(2048)
        .collect();
    let split = prefix.encode_utf16().count().min(caption.len());
    if caption.is_empty() {
        return None;
    }
    // All GDI resources below belong to this call. No game window DC is used.
    unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return None;
        }
        let mut dc = Dc {
            dc: hdc,
            font: HFONT::default(),
            bitmap: HBITMAP::default(),
        };
        let font = |name: &str, weight: i32, px: i32| {
            let name: Vec<_> = name.encode_utf16().chain([0]).collect();
            CreateFontW(
                -px,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_OUTLINE_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                PCWSTR(name.as_ptr()),
            )
        };
        let mut selected = (
            if st.weight == 600 {
                "Segoe UI Semibold"
            } else {
                "Segoe UI"
            },
            st.weight,
        );
        if let Some(private) = private_face(st) {
            for name in &private.names {
                let candidate = font(name, 0, px);
                if candidate.is_invalid() {
                    continue;
                }
                let prev = SelectObject(hdc, candidate.into());
                let table = u32::from_le_bytes(*b"name");
                let size = GetFontData(hdc, table, 0, None, 0);
                let matches = size as usize == private.name_table.len() && {
                    let mut actual = vec![0u8; size as usize];
                    GetFontData(hdc, table, 0, Some(actual.as_mut_ptr().cast()), size) == size
                        && actual == private.name_table
                };
                let _ = SelectObject(hdc, prev);
                let _ = DeleteObject(candidate.into());
                if matches {
                    selected = (name, 0);
                    break;
                }
            }
            if selected.1 != 0 {
                static REJECTED: OnceLock<()> = OnceLock::new();
                REJECTED.get_or_init(|| {
                    tracing::warn!(
                        "radio subtitles: GDI did not select the supplied face; using Segoe UI"
                    )
                });
            }
        }
        dc.font = font(selected.0, selected.1, 100);
        if dc.font.is_invalid() {
            return None;
        }
        let previous = SelectObject(hdc, dc.font.into());
        let mut transform = MAT2::default();
        transform.eM11.value = 1;
        transform.eM22.value = 1;
        let ink = |c| {
            let mut m = GLYPHMETRICS::default();
            (GetGlyphOutlineW(hdc, c, GGO_METRICS, &mut m, 0, None, &transform) != GDI_ERROR as u32)
                .then_some(m)
        };
        // Calibrate the configured visible line height against a capital and
        // a descender; the GDI em size itself is not the glyphs' ink height.
        let em = match (ink(u32::from(b'H')), ink(u32::from(b'g'))) {
            (Some(up), Some(down)) => {
                let visible = (up.gmptGlyphOrigin.y - down.gmptGlyphOrigin.y
                    + down.gmBlackBoxY as i32)
                    .max(1);
                (px * 100 / visible).clamp(8, 320)
            }
            _ => px,
        };
        let _ = SelectObject(hdc, previous);
        let _ = DeleteObject(dc.font.into());
        dc.font = font(selected.0, selected.1, em);
        if dc.font.is_invalid() {
            return None;
        }
        let _ = SelectObject(hdc, dc.font.into());
        let mut metrics = TEXTMETRICW::default();
        if !GetTextMetricsW(hdc, &mut metrics).as_bool() {
            return None;
        }
        let measure = |s: &[u16]| {
            let mut size = SIZE::default();
            if !s.is_empty() {
                let _ = GetTextExtentPoint32W(hdc, s, &mut size);
            }
            size.cx
        };
        let rows = lines(&caption, st.lines, max_width, measure);
        let batches: Vec<_> = rows
            .into_iter()
            .map(|(a, b, dots)| {
                let m = split.clamp(a, b);
                let accent = &caption[a..m];
                let body = &caption[m..b];
                let advance = measure(accent);
                let w = advance + measure(body) + if dots { measure(&[0x2026]) } else { 0 };
                (accent, body, dots, advance, w)
            })
            .collect();
        let step = (metrics.tmHeight + metrics.tmExternalLeading).max(1);
        let w = batches.iter().map(|row| row.4).max()?.max(1) + pad * 2;
        let h = batches.len() as i32 * step + pad * 2;
        let below_baseline = pad + step - metrics.tmAscent;
        let inset = baseline_margin.saturating_sub(below_baseline as u32);
        if w as u32 > width || h as u32 > height || (settings.position.is_none() && h as u32 + inset > height) {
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
        let mut buf = std::ptr::null_mut();
        dc.bitmap = CreateDIBSection(Some(hdc), &info, DIB_RGB_COLORS, &mut buf, None, 0).ok()?;
        if buf.is_null() {
            return None;
        }
        let len = (w * h) as usize;
        buf.cast::<u32>().write_bytes(0, len);
        let _ = SelectObject(hdc, dc.bitmap.into());
        let _ = SetBkMode(hdc, TRANSPARENT);
        for (i, (accent, body, dots, advance, total)) in batches.into_iter().enumerate() {
            let x = (w - total) / 2;
            let y = pad + i as i32 * step;
            let _ = SetTextColor(hdc, COLORREF(0x00ff00));
            if !accent.is_empty() {
                let _ = TextOutW(hdc, x, y, accent);
            }
            let _ = SetTextColor(hdc, COLORREF(0xffffff));
            if !body.is_empty() {
                let _ = TextOutW(hdc, x + advance, y, body);
            }
            if dots {
                let _ = TextOutW(hdc, x + advance + measure(body), y, &[0x2026]);
            }
        }
        let _ = GdiFlush();
        let mask = std::slice::from_raw_parts(buf.cast::<[u8; 4]>(), len);
        let mut pixels = Vec::with_capacity(len);
        let mut alpha = Vec::with_capacity(len);
        let cov = |x: i32, y: i32| {
            if (0..w).contains(&x) && (0..h).contains(&y) {
                mask[(y * w + x) as usize][1]
            } else {
                0
            }
        };
        for y in 0..h {
            for x in 0..w {
                let [_, g, r, _] = mask[(y * w + x) as usize];
                let mul = |a: u8, b: u8| ((u16::from(a) * u16::from(b) + 127) / 255) as u8;
                let mut black = box_alpha;
                if shadow != 0 {
                    black = black.max(mul(st.shadow_alpha, cov(x - shadow, y - shadow)));
                }
                for dy in -stroke..=stroke {
                    for dx in -stroke..=stroke {
                        if dx * dx + dy * dy <= stroke * stroke && (dx != 0 || dy != 0) {
                            black = black.max(cov(x + dx, y + dy));
                        }
                    }
                }
                pixels.push(std::array::from_fn(|i| {
                    mul(r, st.text[i]).saturating_add(mul(g.saturating_sub(r), voice[i]))
                }));
                alpha.push(g.saturating_add(mul(255 - g, black)));
            }
        }
        Some((
            Picture {
                width: w as u32,
                height: h as u32,
                pixels,
                alpha: Some(alpha),
            },
            inset,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaker_names_are_capitalised_like_the_game() {
        assert_eq!(display_name("CENTRALITA"), "Centralita");
        assert_eq!(display_name("LUGAREÑO"), "Lugareño");
        assert_eq!(display_name("POLICÍA"), "Policía");
        assert_eq!(display_name("ÁMBER"), "Ámber");
        assert_eq!(display_name("LOCUTORA INVITADA"), "Locutora Invitada");
        assert_eq!(display_name("JEAN-LUC"), "Jean-Luc");
        assert_eq!(display_name(""), "");
    }

    #[test]
    fn proportional_wrap_counts_the_name_and_caps_lines() {
        let text: Vec<_> = "AMBER: one two three four".encode_utf16().collect();
        let rows = lines(&text, 2, 10, |units| units.len() as i32);
        assert_eq!(
            String::from_utf16(&text[rows[0].0..rows[0].1]).unwrap(),
            "AMBER: one"
        );
        assert!(rows[1].2);
    }

    #[test]
    fn gdi_draws_antialiased_white_and_accent_with_transparent_background() {
        let (p, _) = raster_with(
            &Text {
                speaker: "ÁMBER".into(),
                body: "¿Qué tal, señor?".into(),
                game_names: true,
            },
            [1920, 1080], Settings::default(), false,
        )
        .unwrap();
        let alpha = p.alpha.unwrap();
        assert!(alpha.contains(&0));
        assert!(alpha.iter().any(|&a| (1..255).contains(&a)));
        assert!(p.pixels.contains(&[255, 255, 255]));
        assert!(p.pixels.contains(&[242, 193, 78]));
    }
}
