//! Small independent GDI window for the one-time conflict prompt and the
//! old-updater notice. Keyboard (arrows/Enter/Esc) and XInput (dpad/A/B).
use std::cell::{Cell, RefCell};
use std::rc::Rc;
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
    Notice(Notice, Vec<PromptChoice>, bool),
}

pub(crate) enum Answer {
    Conflict(crate::menu_modes::Choice),
    Hint,
}

// Separate allocation: synchronous window messages may arrive while `frame`
// or `hide` holds &mut Prompt. The WndProc never borrows Prompt itself.
#[derive(Default)]
struct WindowState {
    selected: Cell<usize>,
    shown: RefCell<Option<Shown>>,
    close_requested: Cell<bool>,
}

pub(crate) struct Prompt {
    hwnd: HWND,
    state: Rc<WindowState>,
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
    // Owned by Prompt, accessed on the window thread only. Drop clears it
    // before DestroyWindow, and it is null during CreateWindowExW.
    let ptr = unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } as *const WindowState;
    let state = unsafe { ptr.as_ref() };
    match m {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(h, &mut ps) };
            if let Some(state) = state {
                unsafe { state.paint(h, dc) };
            }
            unsafe {
                let _ = EndPaint(h, &ps);
            }
            LRESULT(0)
        }
        WM_CLOSE if state.is_some() => {
            // Keep the HWND alive; frame treats closing exactly like Esc.
            if let Some(state) = state {
                state.close_requested.set(true);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        _ => unsafe { DefWindowProcW(h, m, wp, lp) },
    }
}

impl Prompt {
    pub fn new() -> Option<Box<Self>> {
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
            let prompt = Box::new(Self {
                hwnd,
                state: Rc::new(WindowState::default()),
                keys: [false; 4],
                pad: Pad::new(),
                answer: None,
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&prompt.state) as isize);
            Some(prompt)
        }
    }

}

impl WindowState {
    unsafe fn paint(&self, hwnd: HWND, dc: HDC) {
        let bg = unsafe { CreateSolidBrush(C_BG) };
        let mut rect = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rect);
            FillRect(dc, &rect, bg);
            let _ = DeleteObject(bg.into());
        }
        let shown = self.shown.borrow();
        let Some(Shown::Notice(notice, options, english)) = shown.as_ref() else { return };
        let english = *english;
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
                if i == self.selected.get() {
                    let mut br = CreateSolidBrush(C_SEL);
                    FillRect(dc, &row, br);
                    let _ = DeleteObject(br.into());
                    let mut bar = RECT { left: 22, top: y + 4, right: 26, bottom: y + 34 };
                    let mut ab = CreateSolidBrush(C_ACCENT);
                    FillRect(dc, &bar, ab);
                    let _ = DeleteObject(ab.into());
                }
                let prefix = if i == self.selected.get() { "> " } else { "  " };
                let line = format!("{prefix}{}  {label}", i + 1);
                let mut r = RECT { left: 34, top: y + 7, right: W - 24, bottom: y + 40 };
                let wide: Vec<u16> = line.encode_utf16().collect();
                let old = SelectObject(dc, font_opt.into());
                SetTextColor(dc, if i == self.selected.get() { C_TXT } else { C_MUTED });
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

}

impl Prompt {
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
        if !self.is_visible() {
            if let Some(notice) = request {
                let options = notice.options();
                let english = crate::settings_bridge::current().menu_english();
                self.state.selected.set(0);
                self.state.close_requested.set(false);
                self.state.shown.replace(Some(Shown::Notice(notice, options, english)));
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
        let mut keys = (0, 0, 0, 0);
        let mut pad = 0;
        if unsafe { GetForegroundWindow() } == self.hwnd {
            keys = self.key_edge().unwrap_or_default();
            pad = self.pad.poll();
        }
        self.apply_input(keys, pad);
        true
    }

    fn apply_input(&mut self, (up, down, enter, esc): (i32, i32, i32, i32), pad: u16) {
        let (changed, answer) = {
            let shown = self.state.shown.borrow();
            let Some(Shown::Notice(notice, options, _)) = shown.as_ref() else { return };
            let count = options.len();
            let mut selected = self.state.selected.get();
            let previous = selected;
            for (move_up, move_down) in [(up != 0, down != 0), (pad & 1 != 0, pad & 2 != 0)] {
                if move_up {
                    selected = (selected + count - 1) % count;
                }
                if move_down {
                    selected = (selected + 1) % count;
                }
            }
            self.state.selected.set(selected);
            let back = self.state.close_requested.replace(false) || esc != 0 || pad & 0x2000 != 0;
            let answer = (back || enter != 0 || pad & 0x1000 != 0).then(|| {
                if matches!(notice, Notice::ExtrasHint) {
                    Answer::Hint
                } else {
                    // Esc/B/Close chooses the safe last option.
                    Answer::Conflict(options[if back { count - 1 } else { selected }].choice)
                }
            });
            (selected != previous, answer)
        };
        if changed {
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, true);
            }
        }
        if let Some(answer) = answer {
            self.answer = Some(answer);
            self.hide();
        }
    }

    pub fn window(&self) -> HWND {
        self.hwnd
    }

    pub fn is_visible(&self) -> bool {
        self.state.shown.borrow().is_some()
    }

    pub fn hide(&mut self) {
        self.state.shown.replace(None);
        self.state.selected.set(0);
        self.state.close_requested.set(false);
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
}

impl Drop for Prompt {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_escape_and_close_choose_the_expected_answers() {
        use crate::menu_modes::{Choice, Conflict};
        let mut prompt = Prompt::new().unwrap();
        let show = |p: &Prompt, n: Notice| {
            let options = n.options();
            p.state.shown.replace(Some(Shown::Notice(n, options, false)));
        };
        let conflict = Notice::Conflict(Conflict::KeyCollision { owners: vec!["VISE".into()] });
        show(&prompt, conflict.clone());
        prompt.apply_input((0, 1, 0, 0), 0);
        prompt.apply_input((0, 0, 1, 0), 0);
        assert!(matches!(prompt.answer.take(), Some(Answer::Conflict(Choice::SetKey(6)))));
        assert!(!prompt.is_visible());

        for close in [false, true] {
            show(&prompt, conflict.clone());
            if close {
                unsafe { SendMessageW(prompt.hwnd, WM_CLOSE, None, None); }
                assert!(unsafe { IsWindow(Some(prompt.hwnd)) }.as_bool());
            }
            prompt.apply_input((0, 0, 0, i32::from(!close)), 0);
            assert!(matches!(prompt.answer.take(), Some(Answer::Conflict(Choice::Keep))));
            assert!(!prompt.is_visible());
        }
        show(&prompt, Notice::ExtrasHint);
        unsafe { SendMessageW(prompt.hwnd, WM_CLOSE, None, None); }
        prompt.apply_input((0, 0, 0, 0), 0);
        assert!(matches!(prompt.answer.take(), Some(Answer::Hint)));
        assert!(!prompt.is_visible());
        let hwnd = prompt.hwnd;
        drop(prompt);
        assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
    }

    #[test]
    fn answer_variants_distinguish_hint_from_conflict() {
        let a = Answer::Conflict(crate::menu_modes::Choice::Keep);
        assert!(matches!(a, Answer::Conflict(_)));
        let b = Answer::Hint;
        assert!(matches!(b, Answer::Hint));
    }

    /// Issue #1: the window kept a pointer to a stack slot that `new` had
    /// already returned from, so the first WM_PAINT with a notice crashed.
    #[test]
    fn window_points_at_the_live_prompt_and_paints_it() {
        let prompts: Vec<_> = (0..3).map(|_| Prompt::new().expect("prompt window")).collect();
        for prompt in prompts {
            let live = Rc::as_ptr(&prompt.state);
            let stored = unsafe { GetWindowLongPtrW(prompt.hwnd, GWLP_USERDATA) } as *const WindowState;
            assert_eq!(stored, live, "window data must follow the state");
            let notice = Notice::ExtrasHint;
            let options = notice.options();
            prompt.state.shown.replace(Some(Shown::Notice(notice, options, false)));
            unsafe {
                let _ = ShowWindow(prompt.hwnd, SW_SHOWNOACTIVATE);
                let _ = InvalidateRect(Some(prompt.hwnd), None, true);
                assert!(UpdateWindow(prompt.hwnd).as_bool());
                let dc = GetDC(Some(prompt.hwnd));
                let pixel = GetPixel(dc, 5, 5);
                ReleaseDC(Some(prompt.hwnd), dc);
                assert_eq!(pixel, C_BG, "the notice background must be painted");
            }
        }
    }
}
