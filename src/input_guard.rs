//! Blocks game mouse/keyboard/pad input while the F4 menu is open.
//!
//! GameInput reading hooks cover VODKA's virtual keyboard and pad; Win32
//! import chaining and a window subclass cover direct host input and native
//! Raw Input mouselook. The guard owns cursor/clip restoration.
#[cfg(test)]
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::Memory::{PAGE_READWRITE, PAGE_PROTECTION_FLAGS, VirtualProtect};
use windows::Win32::UI::Input::{
    GetRegisteredRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RID_INPUT,
    RAW_INPUT_DATA_COMMAND_FLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

#[path = "input_gameinput.rs"]
mod gameinput;
#[path = "input_imports.rs"]
mod imports;

type RawDataFn = unsafe extern "system" fn(
    HRAWINPUT,
    RAW_INPUT_DATA_COMMAND_FLAGS,
    *mut c_void,
    *mut u32,
    u32,
) -> u32;
type RawBufferFn = unsafe extern "system" fn(*mut RAWINPUT, *mut u32, u32) -> u32;
type CursorPosFn = unsafe extern "system" fn(*mut POINT) -> BOOL;
type AsyncKeyFn = unsafe extern "system" fn(i32) -> i16;
type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

/// Matches `XINPUT_GAMEPAD`/`XINPUT_STATE` (12 and 16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct XInputGamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct XInputState {
    packet: u32,
    gamepad: XInputGamepad,
}
const _: () = assert!(size_of::<XInputState>() == 16);
const ERROR_SUCCESS: u32 = 0;
const ERROR_DEVICE_NOT_CONNECTED: u32 = 1167;

/// True while the menu holds the input guard. Read from hook callbacks on the
/// game thread, written by the overlay thread.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Cursor position frozen for `GetCursorPos` calls from the game while open.
static FROZEN_CURSOR: AtomicI64 = AtomicI64::new(0);
// Keep each chain link installed until its HWND dies. Replacing the WNDPROC
// on each close races in-flight messages and can break another mod's link.
static WINDOW_PROCS: std::sync::Mutex<std::collections::BTreeMap<usize, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
static TARGET_HWND: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

const ROUTES: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static ORIG_RAW_DATA: [AtomicUsize; 4] = ROUTES;
static ORIG_RAW_BUFFER: [AtomicUsize; 4] = ROUTES;
static ORIG_CURSOR_POS: [AtomicUsize; 4] = ROUTES;
static ORIG_ASYNC_KEY: [AtomicUsize; 4] = ROUTES;
static ORIG_KEY_STATE: [AtomicUsize; 4] = ROUTES;
static ORIG_XINPUT_GET_STATE: [AtomicUsize; 4] = ROUTES;
static ORIG_CLIP: [AtomicUsize; 4] = ROUTES;
static ORIG_SET_CURSOR: [AtomicUsize; 4] = ROUTES;
static DISCARDED: [AtomicUsize; 4] = ROUTES;

thread_local! {
    static BYPASS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn menu_input<T>(read: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) { BYPASS.set(self.0); }
    }
    let _reset = Reset(BYPASS.replace(true));
    read()
}

fn filtering() -> bool {
    ACTIVE.load(Ordering::Acquire) && !BYPASS.try_with(|b| b.get()).unwrap_or(false)
}

fn count_block() {
    DISCARDED[0].fetch_add(1, Ordering::Relaxed);
}

fn count_win32() {
    DISCARDED[1].fetch_add(1, Ordering::Relaxed);
}

fn pack_point(x: i32, y: i32) -> i64 {
    ((x as u32 as u64) << 32 | (y as u32 as u64)) as i64
}
fn unpack_point(packed: i64) -> [i32; 2] {
    [(packed >> 32) as u32 as i32, packed as u32 as i32]
}

/// Messages the game must not see while the menu is open.
pub(crate) fn should_block_message(message: u32) -> bool {
    matches!(
        message,
        WM_INPUT
            | WM_MOUSEMOVE
            | WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_LBUTTONDBLCLK
            | WM_RBUTTONDOWN
            | WM_RBUTTONUP
            | WM_RBUTTONDBLCLK
            | WM_MBUTTONDOWN
            | WM_MBUTTONUP
            | WM_MBUTTONDBLCLK
            | WM_XBUTTONDOWN
            | WM_XBUTTONUP
            | WM_XBUTTONDBLCLK
            | WM_MOUSEWHEEL
            | WM_MOUSEHWHEEL
            | WM_NCMOUSEMOVE
            | WM_NCLBUTTONDOWN
            | WM_NCLBUTTONUP
            | WM_NCLBUTTONDBLCLK
            | WM_NCRBUTTONDOWN
            | WM_NCRBUTTONUP
            | WM_NCRBUTTONDBLCLK
            | WM_NCMBUTTONDOWN
            | WM_NCMBUTTONUP
            | WM_NCMBUTTONDBLCLK
            | WM_NCXBUTTONDOWN
            | WM_NCXBUTTONUP
            | WM_NCXBUTTONDBLCLK
            | WM_KEYDOWN
            | WM_KEYUP
            | WM_SYSKEYDOWN
            | WM_SYSKEYUP
            | WM_CHAR
            | WM_SYSCHAR
            | WM_DEADCHAR
            | WM_SYSDEADCHAR
            | WM_UNICHAR
    )
}

unsafe extern "system" fn input_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let hwnd_value = hwnd.0 as usize;
    if ACTIVE.load(Ordering::Acquire)
        && TARGET_HWND.iter().any(|target| target.load(Ordering::Relaxed) == hwnd_value)
        && should_block_message(message)
    {
        if message == WM_INPUT {
            DISCARDED[3].fetch_add(1, Ordering::Relaxed);
            // Win32 must clean up foreground RIM_INPUT packets.
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        }
        DISCARDED[2].fetch_add(1, Ordering::Relaxed);
        return LRESULT(0);
    }
    let prev = {
        let mut procs = WINDOW_PROCS.lock().unwrap_or_else(|e| e.into_inner());
        if message == WM_NCDESTROY { procs.remove(&hwnd_value) } else { procs.get(&hwnd_value).copied() }
    };
    if let Some(prev) = prev {
        let prev: WNDPROC = unsafe { std::mem::transmute(prev) };
        unsafe { CallWindowProcW(prev, hwnd, message, wparam, lparam) }
    } else {
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }
}

unsafe extern "system" fn hook_raw_data<const N: usize>(
    handle: HRAWINPUT,
    command: RAW_INPUT_DATA_COMMAND_FLAGS,
    data: *mut c_void,
    size: *mut u32,
    header: u32,
) -> u32 {
    let orig = ORIG_RAW_DATA[N].load(Ordering::Acquire);
    if orig == 0 {
        return 0;
    }
    let orig: RawDataFn = unsafe { std::mem::transmute(orig) };
    if filtering() {
        count_win32();
        // Consume the packet into the caller's buffer but report no data.
        if !size.is_null() && !data.is_null() && command == RID_INPUT {
            let _ = unsafe { orig(handle, command, data, size, header) };
        }
        return 0;
    }
    unsafe { orig(handle, command, data, size, header) }
}

unsafe extern "system" fn hook_raw_buffer<const N: usize>(
    data: *mut RAWINPUT,
    size: *mut u32,
    header: u32,
) -> u32 {
    let orig = ORIG_RAW_BUFFER[N].load(Ordering::Acquire);
    if orig == 0 {
        return 0;
    }
    let orig: RawBufferFn = unsafe { std::mem::transmute(orig) };
    if filtering() {
        count_win32();
        if !data.is_null() && !size.is_null() {
            let _ = unsafe { orig(data, size, header) };
        }
        return 0;
    }
    unsafe { orig(data, size, header) }
}

unsafe extern "system" fn hook_cursor_pos<const N: usize>(point: *mut POINT) -> BOOL {
    let orig = ORIG_CURSOR_POS[N].load(Ordering::Acquire);
    if filtering() {
        count_win32();
        if !point.is_null() {
            let [x, y] = unpack_point(FROZEN_CURSOR.load(Ordering::Acquire));
            unsafe {
                (*point).x = x;
                (*point).y = y;
            }
        }
        return BOOL(1);
    }
    if orig == 0 {
        return BOOL(0);
    }
    let orig: CursorPosFn = unsafe { std::mem::transmute(orig) };
    unsafe { orig(point) }
}

unsafe extern "system" fn hook_async_key<const N: usize>(vk: i32) -> i16 {
    if filtering() {
        count_win32();
        return 0;
    }
    let orig = ORIG_ASYNC_KEY[N].load(Ordering::Acquire);
    if orig == 0 {
        return 0;
    }
    let orig: AsyncKeyFn = unsafe { std::mem::transmute(orig) };
    unsafe { orig(vk) }
}

unsafe extern "system" fn hook_key_state<const N: usize>(vk: i32) -> i16 {
    if filtering() {
        count_win32();
        return 0;
    }
    let orig = ORIG_KEY_STATE[N].load(Ordering::Acquire);
    if orig == 0 {
        return 0;
    }
    let orig: AsyncKeyFn = unsafe { std::mem::transmute(orig) };
    unsafe { orig(vk) }
}

unsafe extern "system" fn hook_xinput_get_state<const N: usize>(slot: u32, state: *mut XInputState) -> u32 {
    let orig = ORIG_XINPUT_GET_STATE[N].load(Ordering::Acquire);
    if orig == 0 {
        return ERROR_DEVICE_NOT_CONNECTED;
    }
    let orig: XInputGetStateFn = unsafe { std::mem::transmute(orig) };
    let status = unsafe { orig(slot, state) };
    if status == ERROR_SUCCESS && !state.is_null() && filtering() {
        count_win32();
        unsafe { (*state).gamepad = XInputGamepad::default() };
    }
    status
}

unsafe extern "system" fn hook_clip<const N: usize>(rect: *const RECT) -> BOOL {
    if filtering() && !rect.is_null() {
        count_win32();
        return BOOL(1);
    }
    let orig: unsafe extern "system" fn(*const RECT) -> BOOL =
        unsafe { std::mem::transmute(ORIG_CLIP[N].load(Ordering::Acquire)) };
    unsafe { orig(rect) }
}

unsafe extern "system" fn hook_set_cursor<const N: usize>(x: i32, y: i32) -> BOOL {
    if filtering() {
        count_win32();
        return BOOL(1);
    }
    let orig: unsafe extern "system" fn(i32, i32) -> BOOL =
        unsafe { std::mem::transmute(ORIG_SET_CURSOR[N].load(Ordering::Acquire)) };
    unsafe { orig(x, y) }
}

// ---- Window import table of the game executable ---------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HookKind {
    RawData,
    RawBuffer,
    CursorPos,
    AsyncKey,
    KeyState,
    XInput,
    Clip,
    SetCursor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DllKind {
    User32,
    XInput,
}

fn classify(dll: DllKind, function: &str) -> Option<HookKind> {
    match (dll, function) {
        (DllKind::User32, "GetRawInputData") => Some(HookKind::RawData),
        (DllKind::User32, "GetRawInputBuffer") => Some(HookKind::RawBuffer),
        (DllKind::User32, "GetCursorPos") => Some(HookKind::CursorPos),
        (DllKind::User32, "GetAsyncKeyState") => Some(HookKind::AsyncKey),
        (DllKind::User32, "GetKeyState") => Some(HookKind::KeyState),
        (DllKind::XInput, "XInputGetState" | "#100") => Some(HookKind::XInput),
        (DllKind::User32, "ClipCursor") => Some(HookKind::Clip),
        (DllKind::User32, "SetCursorPos") => Some(HookKind::SetCursor),
        _ => None,
    }
}

fn pair<const N: usize>(kind: HookKind) -> (&'static AtomicUsize, usize) {
    let (slot, hook) = match kind {
        HookKind::RawData => (&ORIG_RAW_DATA, hook_raw_data::<N> as *const ()),
        HookKind::RawBuffer => (&ORIG_RAW_BUFFER, hook_raw_buffer::<N> as *const ()),
        HookKind::CursorPos => (&ORIG_CURSOR_POS, hook_cursor_pos::<N> as *const ()),
        HookKind::AsyncKey => (&ORIG_ASYNC_KEY, hook_async_key::<N> as *const ()),
        HookKind::KeyState => (&ORIG_KEY_STATE, hook_key_state::<N> as *const ()),
        HookKind::XInput => (&ORIG_XINPUT_GET_STATE, hook_xinput_get_state::<N> as *const ()),
        HookKind::Clip => (&ORIG_CLIP, hook_clip::<N> as *const ()),
        HookKind::SetCursor => (&ORIG_SET_CURSOR, hook_set_cursor::<N> as *const ()),
    };
    (&slot[N], hook as usize)
}

fn install_iat(kind: HookKind, address: usize, original: usize) -> bool {
    // Distinct original targets keep their own forwarder (e.g. VISE proxy
    // and a second XInput version). Never chain a slot to itself.
    let routes = [pair::<0>(kind), pair::<1>(kind), pair::<2>(kind), pair::<3>(kind)];
    if routes.iter().any(|&(_, hook)| hook == original) {
        return true;
    }
    for (slot, hook) in routes {
        let saved = slot.load(Ordering::Acquire);
        if saved == original || (saved == 0 && slot.compare_exchange(0, original, Ordering::AcqRel, Ordering::Acquire).is_ok()) {
            return patch_slot(address, original, hook);
        }
    }
    false
}

fn dll_kind(name: &str) -> Option<DllKind> {
    let lower = name.to_ascii_lowercase();
    if matches!(lower.as_str(), "user32.dll" | "user32") || lower.contains("ntuser") {
        Some(DllKind::User32)
    } else if lower.starts_with("xinput") && lower.ends_with(".dll") {
        Some(DllKind::XInput)
    } else {
        None
    }
}

fn patch_slot(address: usize, expected: usize, replacement: usize) -> bool {
    if !address.is_multiple_of(align_of::<AtomicUsize>()) {
        return false;
    }
    let pointer = address as *const c_void;
    let mut old = PAGE_PROTECTION_FLAGS(0);
    if unsafe { VirtualProtect(pointer, size_of::<usize>(), PAGE_READWRITE, &mut old) }.is_err() {
        return false;
    }
    // An aligned pointer update cannot tear while the game reads the table.
    let result = unsafe { AtomicUsize::from_ptr(address as _) }
        .compare_exchange(expected, replacement, Ordering::AcqRel, Ordering::Acquire);
    let mut ignored = PAGE_PROTECTION_FLAGS(0);
    if let Err(error) = unsafe { VirtualProtect(pointer, size_of::<usize>(), old, &mut ignored) } {
        tracing::warn!(%error, slot = format_args!("{address:#x}"), "radio-subs: protección de ranura no restaurada");
    }
    result.is_ok()
}

pub(crate) fn install(base: usize) {
    imports::install(base);
}

// ---- Guard with exact restoration -----------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ClipState {
    #[default]
    Released,
    Rect([i32; 4]),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Undo {
    /// How many ShowCursor(TRUE) steps brought this thread's cursor to visible.
    pub cursor_steps: u32,
    /// Clip rectangle found before releasing ClipCursor.
    pub clip: ClipState,
    /// Cursor position before letting it move freely.
    pub cursor_pos: Option<[i32; 2]>,
}

pub(crate) trait Backend {
    fn enter(&mut self, game: HWND) -> Undo;
    fn leave(&mut self, undo: Undo);
}

#[derive(Default)]
pub(crate) struct Real;

impl Backend for Real {
    fn enter(&mut self, game: HWND) -> Undo {
        let mut point = POINT::default();
        let cursor_pos = unsafe { GetCursorPos(&mut point) }.ok().map(|_| [point.x, point.y]);
        if let Some([x, y]) = cursor_pos {
            FROZEN_CURSOR.store(pack_point(x, y), Ordering::Release);
        }
        let raw = raw_mouse_window();
        let mut subclassed = 0;
        for (i, hwnd) in [Some(game), raw.filter(|&h| h != game)].into_iter().enumerate() {
            let hooked = hwnd.is_some_and(|hwnd| install_subclass(hwnd, i == 1 || raw == Some(hwnd)));
            TARGET_HWND[i].store(hwnd.filter(|_| hooked).map_or(0, |h| h.0 as usize), Ordering::Relaxed);
            subclassed += usize::from(hooked);
        }
        for count in &DISCARDED { count.store(0, Ordering::Relaxed); }
        ACTIVE.store(true, Ordering::Release);
        let cursor_steps = unsafe { show_cursor_steps() };
        let (clip, clip_released) = unsafe { release_clip() };
        tracing::info!(hwnd = format_args!("{:#x}", game.0 as usize), raw_hwnd = format_args!("{:#x}", raw.map_or(0, |h| h.0 as usize)), subclassed, clip_released, "radio-subs: guard de entrada adquirido");
        Undo { cursor_steps, clip, cursor_pos }
    }

    fn leave(&mut self, undo: Undo) {
        ACTIVE.store(false, Ordering::Release);
        let cursor_restored = undo.cursor_pos.is_none_or(|[x, y]| unsafe { SetCursorPos(x, y) }.is_ok());
        let clip_restored = unsafe { restore_clip(undo.clip) };
        unsafe { hide_cursor_steps(undo.cursor_steps) };
        let [gameinput, win32, messages, raw] = DISCARDED.each_ref().map(|count| count.swap(0, Ordering::Relaxed));
        tracing::info!(discarded = gameinput + win32 + messages + raw, gameinput, win32, messages, raw, cursor_restored, clip_restored, "radio-subs: guard de entrada liberado");
    }
}

fn raw_mouse_window() -> Option<HWND> {
    let cb = size_of::<RAWINPUTDEVICE>() as u32;
    let mut count = 0;
    if unsafe { GetRegisteredRawInputDevices(None, &mut count, cb) } == u32::MAX || !(1..=256).contains(&count) {
        return None;
    }
    let mut devices = vec![RAWINPUTDEVICE::default(); count as usize];
    let got = unsafe { GetRegisteredRawInputDevices(Some(devices.as_mut_ptr()), &mut count, cb) };
    devices.get(..got as usize)?.iter()
        .find(|dev| dev.usUsagePage == 1 && dev.usUsage == 2 && !dev.hwndTarget.0.is_null())
        .map(|dev| dev.hwndTarget)
}

fn install_subclass(hwnd: HWND, raw: bool) -> bool {
    let mut pid = 0;
    let mut class = [0u16; 128];
    let thread = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    let n = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
    let mut procs = WINDOW_PROCS.lock().unwrap_or_else(|e| e.into_inner());
    let mut installed = false;
    if thread != 0 && pid == std::process::id() {
        installed = procs.contains_key(&(hwnd.0 as usize));
        if !installed {
            // A callback on the window thread waits on WINDOW_PROCS until
            // the returned original is recorded. Do not call it under lock.
            let previous = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, input_wndproc as *const () as isize) };
            if previous != 0 {
                procs.insert(hwnd.0 as usize, previous as usize);
                installed = true;
            }
        }
    }
    drop(procs);
    tracing::info!(hwnd = format_args!("{:#x}", hwnd.0 as usize), class = %String::from_utf16_lossy(&class[..n]), pid, thread, raw, installed, "radio-subs: ventana de entrada");
    installed
}

unsafe fn show_cursor_steps() -> u32 {
    let mut steps = 0u32;
    while steps < 32 {
        let count = unsafe { ShowCursor(true) };
        steps += 1;
        if count >= 0 {
            break;
        }
    }
    steps
}

unsafe fn hide_cursor_steps(steps: u32) {
    for _ in 0..steps {
        unsafe {
            let _ = ShowCursor(false);
        }
    }
}

unsafe fn release_clip() -> (ClipState, bool) {
    let mut rect = RECT::default();
    let mut state = ClipState::Released;
    if unsafe { GetClipCursor(&mut rect) }.is_ok() && rect.right > rect.left && rect.bottom > rect.top {
        let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        let pw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let ph = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let current = [rect.left, rect.top, rect.right, rect.bottom];
        let virtual_screen = [vx, vy, vx + vw, vy + vh];
        let primary_screen = [0, 0, pw, ph];
        if current != virtual_screen && current != primary_screen {
            state = ClipState::Rect(current);
        }
    }
    (state, unsafe { ClipCursor(None) }.is_ok())
}

unsafe fn restore_clip(state: ClipState) -> bool {
    match state {
        ClipState::Released => {
            unsafe { ClipCursor(None) }.is_ok()
        }
        ClipState::Rect([left, top, right, bottom]) => {
            let rect = RECT {
                left,
                top,
                right,
                bottom,
            };
            unsafe { ClipCursor(Some(&rect)) }.is_ok()
        }
    }
}

/// RAII guard: `acquire` when the menu opens, `release` or drop when it
/// closes. Every exit path (normal close, force close, lost game window or a
/// panic unwinding the overlay thread) restores the same `Undo`.
pub(crate) struct InputGuard<B: Backend = Real> {
    backend: B,
    undo: Option<Undo>,
}

impl Default for InputGuard<Real> {
    fn default() -> Self {
        Self {
            backend: Real,
            undo: None,
        }
    }
}

impl<B: Backend> InputGuard<B> {
    #[cfg(test)]
    pub(crate) fn new(backend: B) -> Self {
        Self {
            backend,
            undo: None,
        }
    }
    pub(crate) fn acquire(&mut self, game: HWND) {
        if self.undo.is_some() {
            return;
        }
        self.undo = Some(self.backend.enter(game));
    }
    pub(crate) fn release(&mut self) {
        if let Some(undo) = self.undo.take() {
            self.backend.leave(undo);
        }
    }
    #[cfg(test)]
    pub(crate) fn is_active(&self) -> bool {
        self.undo.is_some()
    }
}

impl<B: Backend> Drop for InputGuard<B> {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[derive(Default)]
    struct Log {
        enters: usize,
        leaves: Vec<Undo>,
    }
    struct Mock {
        log: Rc<RefCell<Log>>,
        undo: Undo,
    }
    impl Backend for Mock {
        fn enter(&mut self, _game: HWND) -> Undo {
            self.log.borrow_mut().enters += 1;
            self.undo
        }
        fn leave(&mut self, undo: Undo) {
            self.log.borrow_mut().leaves.push(undo);
        }
    }
    fn mock(undo: Undo) -> (Rc<RefCell<Log>>, Mock) {
        let log = Rc::new(RefCell::new(Log::default()));
        (
            Rc::clone(&log),
            Mock {
                log,
                undo,
            },
        )
    }
    fn sample_undo() -> Undo {
        Undo {
            cursor_steps: 2,
            clip: ClipState::Rect([10, 20, 300, 400]),
            cursor_pos: Some([50, 60]),
        }
    }

    #[test]
    fn guard_acquires_once_and_restores_exactly_once() {
        let undo = sample_undo();
        let (log, mock) = mock(undo);
        let mut guard = InputGuard::new(mock);
        assert!(!guard.is_active());
        guard.acquire(HWND::default());
        guard.acquire(HWND::default());
        assert_eq!(log.borrow().enters, 1);
        assert!(guard.is_active());
        guard.release();
        guard.release();
        assert_eq!(log.borrow().leaves, vec![undo]);
        assert!(!guard.is_active());
        drop(guard);
        assert_eq!(log.borrow().leaves.len(), 1, "drop after release is a no-op");
    }

    #[test]
    fn dropping_an_active_guard_restores_everything() {
        let undo = sample_undo();
        let (log, mock) = mock(undo);
        {
            let mut guard = InputGuard::new(mock);
            guard.acquire(HWND::default());
            assert!(guard.is_active());
        }
        assert_eq!(log.borrow().enters, 1);
        assert_eq!(log.borrow().leaves, vec![undo]);
    }

    #[test]
    fn drop_restores_an_initially_unclipped_cursor() {
        let undo = Undo {
            cursor_steps: 3,
            clip: ClipState::Released,
            cursor_pos: Some([7, 8]),
        };
        let (log, mock) = mock(undo);
        let mut guard = InputGuard::new(mock);
        guard.acquire(HWND::default());
        assert!(guard.is_active());
        drop(guard);
        assert_eq!(log.borrow().enters, 1);
        assert_eq!(log.borrow().leaves, vec![undo]);
    }

    #[test]
    fn blocked_messages_cover_raw_mouse_and_keyboard_only() {
        for blocked in [
            WM_INPUT,
            WM_MOUSEMOVE,
            WM_LBUTTONDOWN,
            WM_LBUTTONUP,
            WM_RBUTTONDOWN,
            WM_MOUSEWHEEL,
            WM_MOUSEHWHEEL,
            WM_XBUTTONDOWN,
            WM_NCMOUSEMOVE,
            WM_KEYDOWN,
            WM_KEYUP,
            WM_SYSKEYDOWN,
            WM_CHAR,
            WM_UNICHAR,
        ] {
            assert!(should_block_message(blocked), "{blocked:#x} should block");
        }
        for allowed in [
            WM_PAINT,
            WM_SIZE,
            WM_MOVE,
            WM_NCHITTEST,
            WM_ACTIVATE,
            WM_ACTIVATEAPP,
            WM_CLOSE,
            WM_DESTROY,
            WM_TIMER,
            WM_SETCURSOR,
            WM_KILLFOCUS,
            WM_SETFOCUS,
            WM_ERASEBKGND,
        ] {
            assert!(!should_block_message(allowed), "{allowed:#x} must pass");
        }
    }

    #[test]
    fn iat_targets_match_only_input_apis() {
        assert_eq!(
            classify(DllKind::User32, "GetRawInputData"),
            Some(HookKind::RawData)
        );
        assert_eq!(
            classify(DllKind::User32, "GetRawInputBuffer"),
            Some(HookKind::RawBuffer)
        );
        assert_eq!(
            classify(DllKind::User32, "GetCursorPos"),
            Some(HookKind::CursorPos)
        );
        assert_eq!(
            classify(DllKind::User32, "GetAsyncKeyState"),
            Some(HookKind::AsyncKey)
        );
        assert_eq!(
            classify(DllKind::User32, "GetKeyState"),
            Some(HookKind::KeyState)
        );
        assert_eq!(
            classify(DllKind::XInput, "XInputGetState"),
            Some(HookKind::XInput)
        );
        assert_eq!(classify(DllKind::User32, "GetRawInputDeviceList"), None);
        assert_eq!(classify(DllKind::User32, "GetRawInputDeviceInfoW"), None);
        assert_eq!(classify(DllKind::User32, "CreateWindowExW"), None);
        assert_eq!(classify(DllKind::XInput, "XInputSetState"), None);
        assert_eq!(dll_kind("USER32.DLL"), Some(DllKind::User32));
        assert_eq!(dll_kind("user32"), Some(DllKind::User32));
        assert_eq!(dll_kind("xinput1_4.dll"), Some(DllKind::XInput));
        assert_eq!(dll_kind("xinput9_1_0.dll"), Some(DllKind::XInput));
        assert_eq!(dll_kind("xinput1_4"), None);
        assert_eq!(dll_kind("vise_core.dll"), None);
    }

    #[test]
    fn cursor_pack_roundtrips_negative_coordinates() {
        for point in [[0, 0], [1920, 1080], [-1920, -300], [-1, 7]] {
            assert_eq!(unpack_point(pack_point(point[0], point[1])), point);
        }
    }
}
