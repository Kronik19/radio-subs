//! Small independent GDI window for the one-time conflict prompt and the
//! old-updater notice. Keyboard (arrows/Enter/Esc) and XInput (dpad/A/B).
use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, s, w};

use crate::menu_modes::{Notice, PromptChoice};

#[repr(C)]
#[derive(Default)]
struct XState {
    packet: u32,
    buttons: u16,
    triggers: [u8; 2],
    sticks: [i16; 4],
}
type XGet = unsafe extern "system" fn(u32, *mut XState) -> u32;

struct Pad {
    get: Option<XGet>,
    previous: u16,
    next: Instant,
}

impl Pad {
    fn new() -> Self {
        let mut system = [0u16; 260];
        let len = unsafe { GetSystemDirectoryW(Some(&mut system)) } as usize;
        let get = ["\\xinput1_4.dll", "\\xinput9_1_0.dll"]
            .into_iter()
            .find_map(|name| unsafe {
                if len == 0 || len >= system.len() {
                    return None;
                }
                let path: Vec<u16> = system[..len]
                    .iter()
                    .copied()
                    .chain(name.encode_utf16())
                    .chain([0])
                    .collect();
                let module =
                    LoadLibraryExW(PCWSTR(path.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                        .ok()?;
                GetProcAddress(module, s!("XInputGetState"))
                    .map(|entry| std::mem::transmute::<_, XGet>(entry))
            });
        Self { get, previous: 0, next: Instant::now() }
    }
    fn poll(&mut self) -> u16 {
        let Some(get) = self.get else { return 0 };
        let now = Instant::now();
        if now < self.next {
            return 0;
        }
        self.next = now + Duration::from_millis(20);
        let state = (0..4).find_map(|slot| {
            let mut s = XState::default();
            (unsafe { get(slot, &mut s) } == 0).then_some(s.buttons)
        });
        let cur = state.unwrap_or(0);
        let edge = cur & !std::mem::replace(&mut self.previous, cur);
        edge
    }
}

enum Shown {
    Notice(Notice, Vec<PromptChoice>),
}

pub(crate) enum Answer {
    Conflict(crate::menu_modes::Choice),
    Hint,
}

pub(crate) struct Prompt {
    hwnd: HWND,
    selected: usize,
    shown: Option<Shown>,
    keys: [bool; 4],
    pad: Pad,
    pub answer: Option<Answer>,
}

const W: i32 = 720;
const H: i32 = 360;
const C_BG: COLORREF = COLORREF(0x00241C14);
const C_EDGE: COLORREF = COLORREF(0x00C8A040);
const C_TXT: COLORREF = COLORREF(0x00F2F2F2);
const C_MUTED: COLORREF = COLORREF(0x00B0B8C0);
const C_SEL: COLORREF = COLORREF(0x00304A38);
const C_ACCENT: COLORREF = COLORREF(0x0078D090);

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => {
            // SAFETY: we own the window and its user data.
            let ptr = unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } as *const Prompt;
            let mut ps = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(h, &mut ps) };
            if !ptr.is_null() {
                let p = unsafe { &*ptr };
                unsafe { p.paint(dc) };
            }
            unsafe {
                let _ = EndPaint(h, &ps);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        _ => unsafe { DefWindowProcW(h, m, wp, lp) },
    }
}

impl Prompt {
    pub fn new() -> Option<Self> {
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: w!("radio-subs-aviso"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                w!("radio-subs-aviso"),
                w!("radio-subs"),
                WS_POPUP | WS_BORDER,
                0,
                0,
                W,
                H,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .ok()?;
            let mut prompt = Self {
                hwnd,
                selected: 0,
                shown: None,
                keys: [false; 4],
                pad: Pad::new(),
                answer: None,
            };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut prompt as *mut Prompt as isize);
            Some(prompt)
        }
    }

    unsafe fn paint(&self, dc: HDC) {
        let mut bg = unsafe { CreateSolidBrush(C_BG) };
        let mut rect = RECT::default();
        unsafe {
            GetClientRect(self.hwnd, &mut rect);
            FillRect(dc, &rect, bg);
            let _ = DeleteObject(bg.into());
        }
        let Some(shown) = &self.shown else { return };
        let (notice, options) = match shown {
            Shown::Notice(n, o) => (n, o),
        };
        let english = crate::settings_bridge::current().menu_english();
        let text = |s: &str, y: i32, color: COLORREF, font: HFONT, dc: HDC| {
            let wide: Vec<u16> = s.encode_utf16().collect();
            let mut r = RECT { left: 28, top: y, right: W - 28, bottom: H - 10 };
            unsafe {
                let old = SelectObject(dc, font.into());
                SetTextColor(dc, color);
                SetBkMode(dc, TRANSPARENT);
                DrawTextW(dc, &mut wide.clone(), &mut r, DT_LEFT | DT_WORDBREAK);
                let _ = SelectObject(dc, old);
            }
        };
        unsafe {
            let font_title = CreateFontW(32, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, FONT_OUTPUT_PRECISION(0), FONT_CLIP_PRECISION(0), FONT_QUALITY(0), 0, w!("Segoe UI"));
            let font_body = CreateFontW(20, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, FONT_OUTPUT_PRECISION(0), FONT_CLIP_PRECISION(0), FONT_QUALITY(0), 0, w!("Segoe UI"));
            let font_opt = CreateFontW(22, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, FONT_OUTPUT_PRECISION(0), FONT_CLIP_PRECISION(0), FONT_QUALITY(0), 0, w!("Segoe UI"));
            text("RADIO-SUBS", 16, C_ACCENT, font_body, dc);
            text(Notice::title(english), 40, C_TXT, font_title, dc);
            let body = notice.body(english);
            let mut lines = 0;
            // Rough wrap estimate for the fixed width (about 70 chars at 20px).
            let mut y = 92;
            let width = (W - 56) / 10;
            text(&body, y, C_TXT, font_body, dc);
            lines = (body.chars().count() as i32 / (width.max(1) + 1)).max(0) + 1;
            y += lines * 26 + 12;
            for (i, opt) in options.iter().enumerate() {
                let label = if english { opt.label_en } else { opt.label_es };
                let row = RECT { left: 20, top: y, right: W - 20, bottom: y + 38 };
                if i == self.selected {
                    let mut br = CreateSolidBrush(C_SEL);
                    FillRect(dc, &row, br);
                    let _ = DeleteObject(br.into());
                    let mut bar = RECT { left: 22, top: y + 4, right: 26, bottom: y + 34 };
                    let mut ab = CreateSolidBrush(C_ACCENT);
                    FillRect(dc, &bar, ab);
                    let _ = DeleteObject(ab.into());
                }
                let prefix = if i == self.selected { "> " } else { "  " };
                let line = format!("{prefix}{}  {label}", i + 1);
                let mut r = RECT { left: 34, top: y + 7, right: W - 24, bottom: y + 40 };
                let wide: Vec<u16> = line.encode_utf16().collect();
                let old = SelectObject(dc, font_opt.into());
                SetTextColor(dc, if i == self.selected { C_TXT } else { C_MUTED });
                SetBkMode(dc, TRANSPARENT);
                DrawTextW(dc, &mut wide.clone(), &mut r, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                let _ = SelectObject(dc, old);
                y += 42;
            }
            let _ = DeleteObject(font_title.into());
            let _ = DeleteObject(font_body.into());
            let _ = DeleteObject(font_opt.into());
        }
    }

    fn key_edge(&mut self) -> Option<(i32, i32, i32, i32)> {
        let keys = unsafe {
            [
                GetAsyncKeyState(0x26) < 0,
                GetAsyncKeyState(0x28) < 0,
                GetAsyncKeyState(0x0D) < 0,
                GetAsyncKeyState(0x1B) < 0,
            ]
        };
        let mut out = [0i32; 4];
        for i in 0..4 {
            if keys[i] && !self.keys[i] {
                out[i] = 1;
            }
        }
        self.keys = keys;
        Some((out[0], out[1], out[2], out[3]))
    }

    /// Drives the prompt from the overlay loop. Returns true while the notice
    /// is currently on screen.
    pub fn frame(&mut self, request: Option<Notice>, game: RECT) -> bool {
        let english = crate::settings_bridge::current().menu_english();
        let _ = english;
        if self.shown.is_none() {
            if let Some(notice) = request {
                let options = notice.options();
                self.selected = 0;
                self.shown = Some(Shown::Notice(notice, options));
                self.answer = None;
                let x = game.left + (game.right - game.left - W) / 2;
                let y = game.top + (game.bottom - game.top - H) / 2;
                unsafe {
                    let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x.max(0), y.max(0), W, H, SWP_SHOWWINDOW);
                    let _ = SetForegroundWindow(self.hwnd);
                }
            } else {
                return false;
            }
        }
        let Some(shown) = &self.shown else { return false };
        let (_, options) = match shown {
            Shown::Notice(n, o) => (n, o),
        };
        let count = options.len();
        let options_choices: Vec<crate::menu_modes::Choice> =
            options.iter().map(|o| o.choice).collect();
        let is_hint = matches!(shown, Shown::Notice(Notice::ExtrasHint, _));
        let mut changed = false;
        let mut confirm = false;
        let mut back = false;
        if unsafe { GetForegroundWindow() } == self.hwnd {
            if let Some((up, down, enter, esc)) = self.key_edge() {
                if up != 0 && count > 0 {
                    self.selected = (self.selected + count - 1) % count;
                    changed = true;
                }
                if down != 0 && count > 0 {
                    self.selected = (self.selected + 1) % count;
                    changed = true;
                }
                if enter != 0 {
                    confirm = true;
                }
                if esc != 0 {
                    back = true;
                }
            }
            let edge = self.pad.poll();
            if edge & 0x0001 != 0 && count > 0 {
                self.selected = (self.selected + count - 1) % count;
                changed = true;
            }
            if edge & 0x0002 != 0 && count > 0 {
                self.selected = (self.selected + 1) % count;
                changed = true;
            }
            if edge & 0x1000 != 0 {
                confirm = true;
            }
            if edge & 0x2000 != 0 {
                back = true;
            }
        }
        if changed {
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, true);
            }
        }
        if confirm || back {
            let choice = if back || is_hint {
                if back {
                    // Esc/B picks Keep (the last option of each conflict list
                    // is the safe "keep/leave off" answer).
                    options_choices.last().copied().unwrap_or(crate::menu_modes::Choice::Keep)
                } else {
                    options_choices[self.selected]
                }
            } else {
                options_choices[self.selected]
            };
            self.answer = Some(if is_hint { Answer::Hint } else { Answer::Conflict(choice) });
            self.hide();
        }
        true
    }

    pub fn is_visible(&self) -> bool {
        self.shown.is_some()
    }

    pub fn hide(&mut self) {
        self.shown = None;
        self.selected = 0;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
}

impl Drop for Prompt {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_variants_distinguish_hint_from_conflict() {
        let a = Answer::Conflict(crate::menu_modes::Choice::Keep);
        assert!(matches!(a, Answer::Conflict(_)));
        let b = Answer::Hint;
        assert!(matches!(b, Answer::Hint));
    }
}
