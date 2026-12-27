//! Minimal VISE plugin proxy (`plugins\radio-subs-vise.asi`).
//!
//! VISE only loads native plugins from `plugins\`; VODKA only loads mods from
//! `mods\`. Instead of duplicating the whole mod binary in `plugins\`, this
//! tiny `no_std` proxy exports the VISE ABI 1.3 entry points and forwards them
//! to the main module (`..\mods\radio-subs.asi`) through `GetModuleHandleW` +
//! its `radio_subs_vise_init` / `radio_subs_vise_shutdown` exports.
//!
//! The proxy never calls `LoadLibrary` on the main `.asi` (that would run
//! `DllMain` a second time); if VODKA has not loaded it yet, the proxy retries
//! from VISE ticks/events until it appears. A missing file, a different
//! `radio_subs_settings_version` or missing entry points deactivate it
//! silently. The dual-role fallback (a full `radio-subs.asi` copied into
//! `plugins\`) remains supported by the main mod for old manual installs.
#![cfg_attr(not(test), no_std)]
#![allow(clippy::missing_safety_doc)]

use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

// ------------------------------------------------------------------ VISE ABI 1.3

#[repr(C)]
#[derive(Clone, Copy)]
struct ViseStrView {
    data: *const u8,
    len: usize,
}

impl ViseStrView {
    const fn from_bytes(bytes: &'static [u8]) -> Self {
        Self { data: bytes.as_ptr(), len: bytes.len() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ViseHandle {
    id: u32,
    generation: u32,
}

type TickFn = Option<unsafe extern "C" fn(*mut c_void, f64)>;
type EventFn = Option<unsafe extern "C" fn(*mut c_void, ViseStrView, ViseStrView)>;

#[repr(C)]
struct ViseHostApiV1 {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    ctx: *mut c_void,
    log: Option<unsafe extern "C" fn(*mut c_void, i32, ViseStrView)>,
    register_tick: Option<unsafe extern "C" fn(*mut c_void, TickFn, *mut c_void, *mut ViseHandle) -> i32>,
    unregister_tick: Option<unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32>,
    query_capability: Option<unsafe extern "C" fn(*mut c_void, ViseStrView, *mut i32) -> i32>,
    register_ui: *const c_void,
    unregister_ui: *const c_void,
    invoke_native: *const c_void,
    invoke_interface: *const c_void,
    resolve_native_name: *const c_void,
    is_menu_open: *const c_void,
    target_image: *const c_void,
    subscribe_event: Option<
        unsafe extern "C" fn(*mut c_void, ViseStrView, EventFn, *mut c_void, *mut ViseHandle) -> i32,
    >,
    unsubscribe_event: Option<unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32>,
    emit_event: Option<unsafe extern "C" fn(*mut c_void, ViseStrView, ViseStrView, u32) -> i32>,
}

#[repr(C)]
struct VisePluginInfoV1 {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    name: ViseStrView,
    version: ViseStrView,
    author: ViseStrView,
}

const VISE_OK: i32 = 0;
const VISE_ERR_INVALID_ARG: i32 = 1;
const VISE_ERR_ABI_MISMATCH: i32 = 2;
const PLUGIN_NAME: &[u8] = b"radio-subs";
const PLUGIN_VERSION: &[u8] = env!("CARGO_PKG_VERSION").as_bytes();
const PLUGIN_AUTHOR: &[u8] = b"radio-subs";
const REQUIRED_SETTINGS_VERSION: u32 = 1;
const HELLO_EVENT: &[u8] = b"radio-subs:hello";

type InitFn = unsafe extern "C" fn(*const ViseHostApiV1, *mut VisePluginInfoV1) -> i32;
type ShutdownFn = unsafe extern "C" fn(*const ViseHostApiV1);

// ------------------------------------------------------------------ pure decision logic

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Resolution {
    /// Main module is loaded, compatible and has the new entry points.
    Forward,
    /// The file exists but VODKA has not loaded it into this process yet.
    Wait,
    /// Missing file, incompatible settings version or missing entry points.
    Deactivate,
}

/// Environment probes, separated so tests can simulate every order without
/// loading a DLL or touching VISE.
pub(crate) trait Probe {
    fn path_exists(&self, path: &[u16]) -> bool;
    fn loaded_module(&self, path: &[u16]) -> Option<usize>;
    fn settings_version(&self, module: usize) -> Option<u32>;
    fn has_entrypoints(&self, module: usize) -> bool;
}

/// Resolves one attempt. A full path is always supplied: `GetModuleHandleW`
/// is only a lookup and never loads the module.
pub(crate) fn check<P: Probe + ?Sized>(probe: &P, path: Option<&[u16]>) -> Resolution {
    let Some(path) = path else { return Resolution::Deactivate };
    if !probe.path_exists(path) {
        return Resolution::Deactivate;
    }
    let Some(module) = probe.loaded_module(path) else { return Resolution::Wait };
    match probe.settings_version(module) {
        Some(version) if version == REQUIRED_SETTINGS_VERSION => {
            if probe.has_entrypoints(module) {
                Resolution::Forward
            } else {
                Resolution::Deactivate
            }
        }
        _ => Resolution::Deactivate,
    }
}

/// Builds `..\mods\radio-subs.asi` from the proxy path (UTF-16, NUL-terminated
/// or not). Returns the length without the terminator.
pub(crate) fn main_module_path(proxy: &[u16], out: &mut [u16]) -> Option<usize> {
    let sep = |c: u16| c == b'\\' as u16 || c == b'/' as u16;
    let end = proxy.iter().position(|&c| c == 0).unwrap_or(proxy.len());
    let proxy = &proxy[..end];
    let file_sep = proxy.iter().rposition(|&c| sep(c))?;
    let root_sep = proxy[..file_sep].iter().rposition(|&c| sep(c))?;
    let root = &proxy[..root_sep];
    let tail: [u16; 21] = [
        b'\\' as u16, b'm' as u16, b'o' as u16, b'd' as u16, b's' as u16,
        b'\\' as u16, b'r' as u16, b'a' as u16, b'd' as u16, b'i' as u16,
        b'o' as u16, b'-' as u16, b's' as u16, b'u' as u16, b'b' as u16,
        b's' as u16, b'.' as u16, b'a' as u16, b's' as u16, b'i' as u16,
        0,
    ];
    let len = root.len() + 20;
    if len + 1 > out.len() || root.is_empty() {
        return None;
    }
    out[..root.len()].copy_from_slice(root);
    out[root.len()..len].copy_from_slice(&tail[..20]);
    out[len] = 0;
    Some(len)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Pending,
    Forwarded,
    Deactivated,
}

/// Small pure state machine used by both the real callbacks and the tests.
#[derive(Default)]
pub(crate) struct RetryState {
    phase: Phase,
}

impl RetryState {
    /// Returns true when the caller must invoke the main module init now.
    pub(crate) fn observe<P: Probe + ?Sized>(&mut self, probe: &P, path: Option<&[u16]>) -> bool {
        if self.phase != Phase::Pending {
            return false;
        }
        match check(probe, path) {
            Resolution::Forward => {
                self.phase = Phase::Forwarded;
                true
            }
            Resolution::Wait => false,
            Resolution::Deactivate => {
                self.phase = Phase::Deactivated;
                false
            }
        }
    }
    pub(crate) fn phase(&self) -> Phase {
        self.phase
    }
    pub(crate) fn is_pending(&self) -> bool {
        self.phase == Phase::Pending
    }
    fn reset_pending(&mut self) {
        self.phase = Phase::Pending;
    }
    fn set(&mut self, phase: Phase) {
        self.phase = phase;
    }
}

// ------------------------------------------------------------------ Windows FFI

static OUR_MODULE: AtomicUsize = AtomicUsize::new(0);

#[cfg(windows)]
mod sys {
    use core::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        pub fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        pub fn GetModuleFileNameW(module: *mut c_void, filename: *mut u16, size: u32) -> u32;
        pub fn GetFileAttributesW(name: *const u16) -> u32;
        #[allow(dead_code)]
        pub fn ExitProcess(code: u32) -> !;
    }
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    #[cfg(windows)]
    unsafe {
        sys::ExitProcess(101)
    }
    #[cfg(not(windows))]
    loop {}
}

#[cfg(windows)]
fn module_file_path() -> Option<([u16; 1024], usize)> {
    let raw = OUR_MODULE.load(Ordering::Relaxed);
    if raw == 0 {
        return None;
    }
    let mut buf = [0u16; 1024];
    // SAFETY: our HMODULE and a valid stack buffer.
    let n = unsafe { sys::GetModuleFileNameW(raw as *mut c_void, buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 || n as usize >= buf.len() {
        return None;
    }
    Some((buf, n as usize))
}

#[cfg(windows)]
const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;

#[cfg(windows)]
struct WindowsProbe;

#[cfg(windows)]
impl Probe for WindowsProbe {
    fn path_exists(&self, path: &[u16]) -> bool {
        // SAFETY: path is NUL-terminated in the state buffer.
        let attrs = unsafe { sys::GetFileAttributesW(path.as_ptr()) };
        attrs != INVALID_FILE_ATTRIBUTES
    }
    fn loaded_module(&self, path: &[u16]) -> Option<usize> {
        // SAFETY: GetModuleHandleW only looks up already loaded modules.
        let handle = unsafe { sys::GetModuleHandleW(path.as_ptr()) };
        if handle.is_null() { None } else { Some(handle as usize) }
    }
    fn settings_version(&self, module: usize) -> Option<u32> {
        let address = export(module, b"radio_subs_settings_version\0")?;
        // SAFETY: expected C export returning u32; called only if present.
        let f: unsafe extern "C" fn() -> u32 = unsafe { core::mem::transmute(address) };
        Some(unsafe { f() })
    }
    fn has_entrypoints(&self, module: usize) -> bool {
        export(module, b"radio_subs_vise_init\0").is_some()
            && export(module, b"radio_subs_vise_shutdown\0").is_some()
    }
}

#[cfg(windows)]
fn export(module: usize, name: &'static [u8]) -> Option<*mut c_void> {
    // SAFETY: module handle from GetModuleHandleW; name is NUL-terminated.
    let address = unsafe { sys::GetProcAddress(module as *mut c_void, name.as_ptr()) };
    (!address.is_null()).then_some(address)
}

#[derive(Clone, Copy)]
struct Target {
    init: InitFn,
    shutdown: ShutdownFn,
}

#[cfg(windows)]
fn target_for(module: usize) -> Option<Target> {
    let init = export(module, b"radio_subs_vise_init\0")?;
    let shutdown = export(module, b"radio_subs_vise_shutdown\0")?;
    // SAFETY: exports validated by name and required ABI prefix.
    Some(unsafe {
        Target {
            init: core::mem::transmute(init),
            shutdown: core::mem::transmute(shutdown),
        }
    })
}

// ------------------------------------------------------------------ spin lock + proxy state

struct SpinLock<T> {
    locked: AtomicBool,
    data: UnsafeCell<T>,
}
// SAFETY: access to data is serialised by the atomic flag.
unsafe impl<T: Send> Sync for SpinLock<T> {}

impl<T> SpinLock<T> {
    const fn new(data: T) -> Self {
        Self { locked: AtomicBool::new(false), data: UnsafeCell::new(data) }
    }
    fn with<R>(&self, callback: impl FnOnce(&mut T) -> R) -> R {
        while self
            .locked
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        // SAFETY: exclusive access while locked.
        let result = callback(unsafe { &mut *self.data.get() });
        self.locked.store(false, Ordering::Release);
        result
    }
}

struct ProxyState {
    host: *const ViseHostApiV1,
    path: [u16; 1024],
    path_len: usize,
    retry: RetryState,
    tick: ViseHandle,
    event: ViseHandle,
    tick_registered: bool,
    event_registered: bool,
    target: Option<Target>,
}

// SAFETY: host is a VISE-owned table kept alive for the plugin session and
// only dereferenced under the spin lock.
unsafe impl Send for ProxyState {}

static PROXY: SpinLock<Option<ProxyState>> = SpinLock::new(None);

fn empty_info() -> VisePluginInfoV1 {
    VisePluginInfoV1 {
        size: core::mem::size_of::<VisePluginInfoV1>() as u32,
        abi_major: 1,
        abi_minor: 3,
        name: ViseStrView::from_bytes(PLUGIN_NAME),
        version: ViseStrView::from_bytes(PLUGIN_VERSION),
        author: ViseStrView::from_bytes(PLUGIN_AUTHOR),
    }
}

fn fill_info(info: *mut VisePluginInfoV1) {
    if !info.is_null() {
        // SAFETY: caller supplied writable plugin info storage.
        unsafe { info.write(empty_info()) };
    }
}

fn cleanup_callbacks(state: &mut ProxyState) {
    if state.host.is_null() {
        return;
    }
    // SAFETY: host table lives for the plugin session.
    let h = unsafe { &*state.host };
    if state.tick_registered && let Some(unreg) = h.unregister_tick {
        // SAFETY: handle belongs to this proxy.
        unsafe { (unreg)(h.ctx, state.tick) };
    }
    if state.event_registered && let Some(unsub) = h.unsubscribe_event {
        // SAFETY: handle belongs to this proxy.
        unsafe { (unsub)(h.ctx, state.event) };
    }
    state.tick_registered = false;
    state.event_registered = false;
}

#[cfg(windows)]
fn advance(state: &mut ProxyState) {
    if !state.retry.is_pending() {
        return;
    }
    if state.path_len == 0 {
        state.retry.set(Phase::Deactivated);
        cleanup_callbacks(state);
        return;
    }
    let probe = WindowsProbe;
    let path_slice = &state.path[..=state.path_len];
    if !state.retry.observe(&probe, Some(path_slice)) {
        if !state.retry.is_pending() {
            cleanup_callbacks(state);
        }
        return;
    }
    let Some(module) = probe.loaded_module(path_slice) else {
        // It disappeared between the two lookups: keep waiting silently.
        state.retry.reset_pending();
        return;
    };
    let Some(target) = target_for(module) else {
        state.retry.set(Phase::Deactivated);
        cleanup_callbacks(state);
        return;
    };
    let mut info = empty_info();
    // SAFETY: host/info valid for the call; main module was loaded by VODKA.
    let status = unsafe { (target.init)(state.host, &mut info) };
    if status == VISE_OK {
        state.target = Some(target);
    } else {
        state.retry.set(Phase::Deactivated);
    }
    cleanup_callbacks(state);
}

#[cfg(not(windows))]
fn advance(state: &mut ProxyState) {
    state.retry.set(Phase::Deactivated);
    cleanup_callbacks(state);
}

unsafe extern "C" fn on_tick(_user: *mut c_void, _dt: f64) {
    PROXY.with(|slot| {
        if let Some(state) = slot.as_mut() {
            advance(state);
        }
    });
}

unsafe extern "C" fn on_event(_user: *mut c_void, _name: ViseStrView, _payload: ViseStrView) {
    PROXY.with(|slot| {
        if let Some(state) = slot.as_mut() {
            advance(state);
        }
    });
}

#[cfg(windows)]
fn register_retries(state: &mut ProxyState) {
    if state.host.is_null() {
        return;
    }
    // SAFETY: host lives for the session; callbacks remain reachable.
    let h = unsafe { &*state.host };
    if let Some(reg) = h.register_tick {
        let mut handle = ViseHandle::default();
        let status = unsafe { (reg)(h.ctx, Some(on_tick), core::ptr::null_mut(), &mut handle) };
        if status == VISE_OK {
            state.tick = handle;
            state.tick_registered = true;
        }
    }
    if let Some(sub) = h.subscribe_event {
        let mut handle = ViseHandle::default();
        let status = unsafe {
            (sub)(
                h.ctx,
                ViseStrView::from_bytes(HELLO_EVENT),
                Some(on_event),
                core::ptr::null_mut(),
                &mut handle,
            )
        };
        if status == VISE_OK {
            state.event = handle;
            state.event_registered = true;
        }
    }
}

#[cfg(not(windows))]
fn register_retries(_state: &mut ProxyState) {}

// ------------------------------------------------------------------ C exports

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(module: *mut c_void, reason: u32, _: *mut c_void) -> i32 {
    const PROCESS_ATTACH: u32 = 1;
    if reason == PROCESS_ATTACH {
        OUR_MODULE.store(module as usize, Ordering::Relaxed);
    }
    1
}

#[allow(private_interfaces)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vise_plugin_init(
    host: *const ViseHostApiV1,
    info: *mut VisePluginInfoV1,
) -> i32 {
    if host.is_null() || info.is_null() {
        return VISE_ERR_INVALID_ARG;
    }
    // SAFETY: VISE supplies a valid host table during init.
    let h = unsafe { &*host };
    if h.abi_major != 1
        || h.abi_minor < 3
        || (h.size as usize) < core::mem::size_of::<ViseHostApiV1>()
    {
        return VISE_ERR_ABI_MISMATCH;
    }
    fill_info(info);
    if PROXY.with(|slot| slot.is_some()) {
        return VISE_OK;
    }
    let mut state = ProxyState {
        host,
        path: [0u16; 1024],
        path_len: 0,
        retry: RetryState::default(),
        tick: ViseHandle::default(),
        event: ViseHandle::default(),
        tick_registered: false,
        event_registered: false,
        target: None,
    };
    #[cfg(windows)]
    if let Some((proxy_path, proxy_len)) = module_file_path() {
        if let Some(len) = main_module_path(&proxy_path[..proxy_len], &mut state.path) {
            state.path_len = len;
        }
    }
    advance(&mut state);
    if state.retry.is_pending() {
        register_retries(&mut state);
    }
    PROXY.with(|slot| *slot = Some(state));
    VISE_OK
}

#[allow(private_interfaces)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vise_plugin_shutdown(host: *const ViseHostApiV1) {
    PROXY.with(|slot| {
        let Some(state) = slot.as_mut() else { return };
        if state.host != host {
            return;
        }
        if let Some(target) = state.target.take() {
            // SAFETY: main module loaded by VODKA; host matches its init call.
            unsafe { (target.shutdown)(host) };
        }
        cleanup_callbacks(state);
        *slot = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    struct FakeProbe {
        exists: bool,
        module: Option<usize>,
        version: Option<u32>,
        entrypoints: bool,
    }
    impl FakeProbe {
        fn ready() -> Self {
            Self { exists: true, module: Some(0x1000), version: Some(1), entrypoints: true }
        }
    }
    impl Probe for FakeProbe {
        fn path_exists(&self, _path: &[u16]) -> bool {
            self.exists
        }
        fn loaded_module(&self, _path: &[u16]) -> Option<usize> {
            self.module
        }
        fn settings_version(&self, _module: usize) -> Option<u32> {
            self.version
        }
        fn has_entrypoints(&self, _module: usize) -> bool {
            self.entrypoints
        }
    }

    #[test]
    fn resolves_present_absent_late_and_wrong_version() {
        let path = wide(r"C:\VODKA\mods\radio-subs.asi");
        assert_eq!(check(&FakeProbe::ready(), Some(&path)), Resolution::Forward);
        let absent = FakeProbe { exists: false, ..FakeProbe::ready() };
        assert_eq!(check(&absent, Some(&path)), Resolution::Deactivate);
        let late = FakeProbe { module: None, ..FakeProbe::ready() };
        assert_eq!(check(&late, Some(&path)), Resolution::Wait);
        let other = FakeProbe { version: Some(2), ..FakeProbe::ready() };
        assert_eq!(check(&other, Some(&path)), Resolution::Deactivate);
        let no_version = FakeProbe { version: None, ..FakeProbe::ready() };
        assert_eq!(check(&no_version, Some(&path)), Resolution::Deactivate);
        let no_exports = FakeProbe { entrypoints: false, ..FakeProbe::ready() };
        assert_eq!(check(&no_exports, Some(&path)), Resolution::Deactivate);
        assert_eq!(check(&FakeProbe::ready(), None), Resolution::Deactivate);
    }

    #[test]
    fn locates_main_module_beside_the_plugins_folder() {
        let mut out = [0u16; 256];
        let proxy = wide(r"C:\VODKA\plugins\radio-subs-vise.asi");
        let len = main_module_path(&proxy, &mut out).unwrap();
        assert_eq!(String::from_utf16(&out[..len]).unwrap(), r"C:\VODKA\mods\radio-subs.asi");
        let proxy = wide(r"C:/VODKA/plugins/radio-subs-vise.asi");
        let len = main_module_path(&proxy, &mut out).unwrap();
        assert_eq!(String::from_utf16(&out[..len]).unwrap(), r"C:/VODKA\mods\radio-subs.asi");
        assert_eq!(main_module_path(&wide("radio-subs-vise.asi"), &mut out), None);
        assert_eq!(main_module_path(&wide(r"plugins\radio-subs-vise.asi"), &mut out), None);
        let mut tiny = [0u16; 8];
        assert_eq!(main_module_path(&proxy, &mut tiny), None);
    }

    #[test]
    fn retries_until_module_loads_when_vise_initialises_first() {
        let path = wide(r"C:\VODKA\mods\radio-subs.asi");
        let mut state = RetryState::default();
        // VISE loads first: main module not loaded yet -> keep pending.
        let mut probe = FakeProbe { module: None, ..FakeProbe::ready() };
        assert!(!state.observe(&probe, Some(&path)));
        assert!(state.is_pending(), "late module must stay pending");
        assert!(!state.observe(&probe, Some(&path)));
        assert!(state.is_pending());
        // VODKA loads mods: next VISE tick/event finds it and forwards once.
        probe.module = Some(0x2000);
        assert!(state.observe(&probe, Some(&path)));
        assert_eq!(state.phase(), Phase::Forwarded);
        // Subsequent ticks never forward twice.
        assert!(!state.observe(&probe, Some(&path)));
    }

    #[test]
    fn forwards_immediately_when_main_module_loads_before_vise() {
        let path = wide(r"C:\VODKA\mods\radio-subs.asi");
        let mut state = RetryState::default();
        let probe = FakeProbe::ready();
        assert!(state.observe(&probe, Some(&path)));
        assert_eq!(state.phase(), Phase::Forwarded);
        assert!(!state.observe(&probe, Some(&path)));
    }

    #[test]
    fn deactivates_silently_on_missing_file_or_wrong_version() {
        let path = wide(r"C:\VODKA\mods\radio-subs.asi");
        for probe in [
            FakeProbe { exists: false, ..FakeProbe::ready() },
            FakeProbe { version: Some(9), ..FakeProbe::ready() },
            FakeProbe { version: None, ..FakeProbe::ready() },
            FakeProbe { entrypoints: false, ..FakeProbe::ready() },
        ] {
            let mut state = RetryState::default();
            assert!(!state.observe(&probe, Some(&path)));
            assert_eq!(state.phase(), Phase::Deactivated);
            // Never retried/fwd once deactivated, even if a module appears later.
            let mut later = FakeProbe::ready();
            if probe.version == Some(9) {
                later.version = Some(9);
            }
            assert!(!state.observe(&later, Some(&path)));
        }
    }

    #[test]
    fn proxy_abi_constants_match_the_main_bridge() {
        assert_eq!(PLUGIN_NAME, b"radio-subs");
        assert_eq!(PLUGIN_AUTHOR, b"radio-subs");
        assert_eq!(REQUIRED_SETTINGS_VERSION, 1);
        assert_eq!(core::mem::size_of::<VisePluginInfoV1>(), 56);
    }
}
