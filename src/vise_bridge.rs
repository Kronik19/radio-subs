//! VISE bridge (plugin role) + stable C exports for the settings bridge.
//!
//! The same `.asi` copied to VISE's `plugins\` folder is loaded by VISE as a
//! native plugin: it exports `vise_plugin_init` / `vise_plugin_shutdown` and
//! talks on VISE's event bus (ABI 1.3, VISE 0.6.0+):
//!
//! - `radio-subs:hello`  (script -> plugin)       ask for the current state
//! - `radio-subs:state`  (plugin -> script)       snapshot JSON (values, menus, lang)
//! - `radio-subs:set`    (script -> plugin)       `{key, value}` writes one INI key
//! - `radio-subs:set-result` (plugin -> script)   `{ok, key, error?}`
//! - `radio-subs:reset`  (script -> plugin)       `{}` or `{keys = {...}}`
//! - `radio-subs:reset-result`
//! - `vise-mod-settings:ask` / `:set` (vise-apps) and `:offer` / `:gone` (this mod)
//!
//! All paths end in `settings_bridge`; the files stay the single source of
//! truth and the main mod applies every write in hot.

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::Mutex;

use crate::json_lite::{self, Json};
use crate::settings_bridge::{self, Menus, SetError};

// ------------------------------------------------------------------ VISE ABI 1.3 prefix

#[repr(C)]
#[derive(Clone, Copy)]
struct ViseStrView {
    data: *const u8,
    len: usize,
}

impl ViseStrView {
    fn from_str(s: &str) -> Self {
        Self { data: s.as_ptr(), len: s.len() }
    }
    /// Borrowed UTF-8 view; valid only for the duration of the callback.
    unsafe fn as_str(self) -> String {
        if self.data.is_null() || self.len == 0 {
            return String::new();
        }
        // SAFETY: the host promises a valid UTF-8 view for the call.
        let bytes = unsafe { std::slice::from_raw_parts(self.data, self.len) };
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ViseHandle {
    id: u32,
    generation: u32,
}

#[repr(C)]
struct ViseNativeCtxV1 {
    size: u32,
    arg_count: u32,
    return_count: u32,
    flags: u32,
    args: [u64; 32],
    returns: [u64; 4],
}

type TickFn = Option<unsafe extern "C" fn(*mut c_void, f64)>;
type EventFn = Option<unsafe extern "C" fn(*mut c_void, ViseStrView, ViseStrView)>;

/// Exact layout of `vise_host_api_v1` up to ABI 1.3 (`emit_event`).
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
    invoke_native: Option<unsafe extern "C" fn(*mut c_void, u64, *mut ViseNativeCtxV1) -> i32>,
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
const VISE_ERR_ABI_MISMATCH: i32 = 2;
const VISE_ERR_INVALID_ARG: i32 = 1;
const VISE_EVENT_EMIT_DEFERRED: u32 = 1;
const PLUGIN_NAME: &str = "radio-subs";
const PLUGIN_VERSION: &str = env!("CARGO_PKG_VERSION");
const PLUGIN_AUTHOR: &str = "radio-subs";
const LANGUAGE_NATIVE: u64 = 0x397C_A033_246E_825A; // LOCALIZATION::GET_CURRENT_LANGUAGE

const EV_HELLO: &str = "radio-subs:hello";
const EV_STATE: &str = "radio-subs:state";
const EV_SET: &str = "radio-subs:set";
const EV_SET_RESULT: &str = "radio-subs:set-result";
const EV_RESET: &str = "radio-subs:reset";
const EV_RESET_RESULT: &str = "radio-subs:reset-result";
const EV_ASK: &str = "vise-mod-settings:ask";
const EV_OFFER: &str = "vise-mod-settings:offer";
const EV_GONE: &str = "vise-mod-settings:gone";
const EV_MOD_SET: &str = "vise-mod-settings:set";
const MOD_ID: &str = "radio-subs";

struct Plugin {
    host: *const ViseHostApiV1,
    subs: [ViseHandle; 5],
    tick: ViseHandle,
    active: bool,
    pending_state: bool,
    pending_offer: bool,
    offered: bool,
    last_state: String,
    last_offer: String,
    last_menus: Menus,
    lang: String,
    last_lang_raw: i64,
    lang_wait: f64,
    poll_wait: f64,
}

impl Plugin {
    fn safe_host(&self) -> Option<&ViseHostApiV1> {
        if self.host.is_null() {
            None
        } else {
            // SAFETY: the host table stays alive for the plugin's session.
            Some(unsafe { &*self.host })
        }
    }

    fn emit(&self, name: &str, payload: &str) {
        let Some(host) = self.safe_host() else { return };
        let Some(emit) = host.emit_event else { return };
        // SAFETY: the views live for the duration of the call.
        unsafe {
            (emit)(
                host.ctx,
                ViseStrView::from_str(name),
                ViseStrView::from_str(payload),
                VISE_EVENT_EMIT_DEFERRED,
            );
        }
    }

    fn log(&self, level: i32, message: &str) {
        let Some(host) = self.safe_host() else { return };
        let Some(log) = host.log else { return };
        // SAFETY: the view lives for the duration of the call.
        unsafe { (log)(host.ctx, level, ViseStrView::from_str(message)) };
    }

    fn query_language(&mut self) {
        let Some(host) = self.safe_host() else { return };
        let Some(invoke) = host.invoke_native else { return };
        let mut ctx = ViseNativeCtxV1 {
            size: std::mem::size_of::<ViseNativeCtxV1>() as u32,
            arg_count: 0,
            return_count: 0,
            flags: 0,
            args: [0; 32],
            returns: [0; 4],
        };
        // SAFETY: size-tagged context; the host fills return_count/returns.
        let status = unsafe { (invoke)(host.ctx, LANGUAGE_NATIVE, &mut ctx) };
        if status != VISE_OK || ctx.return_count < 1 {
            return;
        }
        let raw = (ctx.returns[0] & 0xFFFF_FFFF) as u32;
        let raw = i64::from(raw as i32);
        if raw != self.last_lang_raw {
            self.last_lang_raw = raw;
            let lang = if is_spanish(raw) { "es" } else { "en" };
            if lang != self.lang {
                self.lang = lang.into();
            }
        }
    }

    fn offer_json(&self, lang: &str) -> String {
        let s = settings_bridge::current();
        let es = lang == "es";
        let title = if es { "Subtítulos de radio" } else { "Radio subtitles" };
        let rows = [
            ("subtitulos_podcast", if es { "Subtítulos de pódcast" } else { "Podcast subtitles" }, s.podcasts),
            ("subtitulos_policia", if es { "Subtítulos de policía" } else { "Police subtitles" }, s.police),
            (
                "anclar_podcast",
                if es { "Anclar pódcast" } else { "Anchor podcast" },
                s.anchor.podcast_anchored(),
            ),
            (
                "anclar_policia",
                if es { "Anclar policía" } else { "Anchor police" },
                s.anchor.police_anchored(),
            ),
            (
                "nombre_hablante",
                if es { "Mostrar nombre del hablante" } else { "Show speaker name" },
                s.names.unwrap_or(false),
            ),
        ];
        let rows = rows
            .iter()
            .map(|(key, label, on)| {
                format!(
                    "{{\"key\":{},\"label\":{},\"on\":{}}}",
                    json_lite::quote(key),
                    json_lite::quote(label),
                    if *on { "true" } else { "false" }
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"id\":{},\"title\":{},\"rows\":[{}]}}",
            json_lite::quote(MOD_ID),
            json_lite::quote(title),
            rows
        )
    }
}

fn joaat(s: &str) -> u32 {
    let mut h = 0u32;
    for b in s.bytes() {
        let c = b.to_ascii_lowercase();
        h = h.wrapping_add(u32::from(c));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h = h.wrapping_add(h << 15);
    h
}

fn is_spanish(raw: i64) -> bool {
    matches!(raw, 4 | 11)
        || [raw as u32, (raw >> 32) as u32]
            .iter()
            .any(|&h| h == joaat("es") || h == joaat("es-mx") || h == joaat("mx"))
}

static PLUGIN: Mutex<Option<Plugin>> = Mutex::new(None);
// SAFETY: the raw host pointer is only dereferenced from VISE callbacks and
// under this mutex; the host table outlives the plugin session.
unsafe impl Send for Plugin {}

fn lock_plugin() -> std::sync::MutexGuard<'static, Option<Plugin>> {
    PLUGIN.lock().unwrap_or_else(|e| e.into_inner())
}

unsafe extern "C" fn on_event(_user: *mut c_void, _name: ViseStrView, payload: ViseStrView) {
    // SAFETY: the host passes borrowed UTF-8 views valid for this callback.
    let (name, payload) = unsafe { (_name.as_str(), payload.as_str()) };
    let mut guard = lock_plugin();
    let Some(p) = guard.as_mut() else { return };
    if !p.active {
        return;
    }
    match name.as_str() {
        EV_HELLO => {
            p.pending_state = true;
        }
        EV_SET => {
            let (key, value) = parse_set_payload(&payload);
            let (ok, error) = match (key.as_deref(), value) {
                (Some(key), Some(value)) => match settings_bridge::set_key(key, &value) {
                    Ok(()) => (true, String::new()),
                    Err(e) => (false, e.as_str().to_owned()),
                },
                _ => (false, SetError::InvalidValue.as_str().to_owned()),
            };
            let key = key.unwrap_or_default();
            p.emit(
                EV_SET_RESULT,
                &format!(
                    "{{\"ok\":{},\"key\":{}{}}}",
                    if ok { "true" } else { "false" },
                    json_lite::quote(&key),
                    if ok { String::new() } else { format!(",\"error\":{}", json_lite::quote(&error)) }
                ),
            );
            p.pending_state = true;
            p.pending_offer = true;
        }
        EV_RESET => {
            let keys = parse_reset_keys(&payload);
            let (ok, error) = match settings_bridge::reset(keys.as_deref()) {
                Ok(()) => (true, String::new()),
                Err(e) => (false, e.as_str().to_owned()),
            };
            p.emit(
                EV_RESET_RESULT,
                &format!(
                    "{{\"ok\":{}{}}}",
                    if ok { "true" } else { "false" },
                    if ok { String::new() } else { format!(",\"error\":{}", json_lite::quote(&error)) }
                ),
            );
            p.pending_state = true;
            p.pending_offer = true;
        }
        EV_ASK => {
            p.pending_offer = true;
        }
        EV_MOD_SET => {
            let json = json_lite::parse(&payload);
            let id = json.as_ref().and_then(|j| j.get("id")).and_then(Json::as_str).unwrap_or("");
            if id != MOD_ID {
                return;
            }
            if !settings_bridge::menus().vise_apps {
                return;
            }
            let key = json.as_ref().and_then(|j| j.get("key")).and_then(Json::as_str).unwrap_or("");
            let on = json.as_ref().and_then(|j| j.get("on")).and_then(Json::as_bool).unwrap_or(false);
            let (config_key, value) = match key {
                "anclar_podcast" => (
                    "anclar_juego",
                    settings_bridge::current()
                        .anchor
                        .with_podcast(on)
                        .encoded()
                        .to_owned(),
                ),
                "anclar_policia" => (
                    "anclar_juego",
                    settings_bridge::current()
                        .anchor
                        .with_police(on)
                        .encoded()
                        .to_owned(),
                ),
                "subtitulos_podcast" | "subtitulos_policia" => {
                    (key, if on { "1" } else { "0" }.to_owned())
                }
                "nombre_hablante" => ("nombre_hablante", if on { "si" } else { "no" }.to_owned()),
                _ => return,
            };
            match settings_bridge::set_key(config_key, &value) {
                Ok(()) => {
                    p.log(2, &format!("{key}: {}", if on { "on" } else { "off" }));
                }
                Err(e) => {
                    p.log(3, &format!("no pude guardar {key}: {}", e.as_str()));
                }
            }
            p.pending_offer = true;
            p.pending_state = true;
        }
        _ => {}
    }
}

/// Returns (key, value) from a `radio-subs:set` payload; bool/number values
/// are converted to the text accepted by the INI keys.
fn parse_set_payload(payload: &str) -> (Option<String>, Option<String>) {
    let Some(j) = json_lite::parse(payload) else { return (None, None) };
    let key = j.get("key").and_then(Json::as_str).map(str::to_owned);
    let value = match j.get("value") {
        Some(Json::Str(s)) => Some(s.clone()),
        Some(Json::Bool(b)) => Some(if *b { "1" } else { "0" }.into()),
        Some(Json::Num(n)) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                Some(format!("{:.0}", n))
            } else {
                Some(format!("{n}"))
            }
        }
        _ => None,
    };
    (key, value)
}

fn parse_reset_keys(payload: &str) -> Option<Vec<String>> {
    let j = json_lite::parse(payload)?;
    let arr = j.get("keys")?.as_arr()?;
    Some(arr.iter().filter_map(Json::as_str).map(str::to_owned).collect())
}

unsafe extern "C" fn on_tick(_user: *mut c_void, dt: f64) {
    let mut guard = lock_plugin();
    let Some(p) = guard.as_mut() else { return };
    if !p.active {
        return;
    }
    // Game language drives ES/EN labels (vise-apps rows and the kit page).
    p.lang_wait -= dt;
    if p.lang_wait <= 0.0 {
        p.lang_wait = 5.0;
        p.query_language();
    }
    // Pick up external edits (F-key menu, hand-edited INI) in hot.
    p.poll_wait -= dt;
    if p.poll_wait <= 0.0 {
        p.poll_wait = 0.25;
        if settings_bridge::poll() {
            p.pending_state = true;
            p.pending_offer = true;
        }
    }
    let menus = settings_bridge::menus();
    let menus_changed = menus != p.last_menus;
    if menus_changed {
        p.last_menus = menus;
        p.pending_state = true;
        p.pending_offer = true;
    }
    let snapshot = settings_bridge::snapshot_json(&p.lang);
    if p.pending_state || snapshot != p.last_state {
        p.pending_state = false;
        p.last_state = snapshot.clone();
        p.emit(EV_STATE, &snapshot);
    }
    if menus.vise_apps {
        let offer = p.offer_json(&p.lang);
        if p.pending_offer || offer != p.last_offer || !p.offered {
            p.pending_offer = false;
            p.last_offer = offer.clone();
            p.offered = true;
            p.emit(EV_OFFER, &offer);
        }
    } else if p.offered || menus_changed {
        p.offered = false;
        p.last_offer.clear();
        p.emit(EV_GONE, &format!("{{\"id\":{}}}", json_lite::quote(MOD_ID)));
    }
}

fn subscribe(
    host: &ViseHostApiV1,
    name: &str,
    out: &mut ViseHandle,
) {
    let Some(sub) = host.subscribe_event else { return };
    // SAFETY: views are valid for the call; the callback stays reachable for
    // the life of this module.
    unsafe {
        (sub)(
            host.ctx,
            ViseStrView::from_str(name),
            Some(on_event),
            std::ptr::null_mut(),
            out,
        );
    }
}

fn plugin_init(host: *const ViseHostApiV1, info: *mut VisePluginInfoV1, main_role: bool) -> i32 {
    if host.is_null() || info.is_null() {
        return VISE_ERR_INVALID_ARG;
    }
    let h = unsafe { &*host };
    if h.abi_major != 1 || h.abi_minor < 3 || (h.size as usize) < std::mem::size_of::<ViseHostApiV1>() {
        return VISE_ERR_ABI_MISMATCH;
    }
    unsafe {
        info.write(VisePluginInfoV1 {
            size: std::mem::size_of::<VisePluginInfoV1>() as u32,
            abi_major: 1,
            abi_minor: 3,
            name: ViseStrView::from_str(PLUGIN_NAME),
            version: ViseStrView::from_str(PLUGIN_VERSION),
            author: ViseStrView::from_str(PLUGIN_AUTHOR),
        });
    }
    if !main_role && !crate::is_plugin_role() {
        // Loaded as the native mod from `mods\`, not by VISE.
        return VISE_OK;
    }
    if lock_plugin().as_ref().is_some_and(|p| p.active && p.host == host) {
        return VISE_OK;
    }
    let dir = crate::config_dir().unwrap_or_default();
    settings_bridge::init(dir);
    let mut events_ok = 0;
    if let Some(query) = h.query_capability {
        // SAFETY: borrowed name view for the call.
        unsafe {
            (query)(h.ctx, ViseStrView::from_str("events"), &mut events_ok);
        }
    }
    let mut p = Plugin {
        host,
        subs: [ViseHandle::default(); 5],
        tick: ViseHandle::default(),
        active: true,
        pending_state: true,
        pending_offer: true,
        offered: false,
        last_state: String::new(),
        last_offer: String::new(),
        last_menus: Menus::all(),
        lang: "en".into(),
        last_lang_raw: i64::MIN,
        lang_wait: 0.0,
        poll_wait: 0.0,
    };
    if events_ok != 0 {
        for (i, name) in [EV_HELLO, EV_SET, EV_RESET, EV_ASK, EV_MOD_SET].iter().enumerate() {
            subscribe(h, name, &mut p.subs[i]);
        }
        if let Some(reg) = h.register_tick {
            // SAFETY: size-less tick registration; callback stays reachable.
            unsafe {
                (reg)(h.ctx, Some(on_tick), std::ptr::null_mut(), &mut p.tick);
            }
        }
        // Emit the first state right away; the tick also does it.
        p.log(2, "radio-subs: puente VISE (ui_kit y vise-apps) activo");
    } else {
        p.log(3, "radio-subs: esta version de VISE no tiene bus de eventos (necesita 0.6.0+); puente desactivado");
        p.active = false;
    }
    *lock_plugin() = Some(p);
    VISE_OK
}

#[allow(private_interfaces)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vise_plugin_init(host: *const ViseHostApiV1, info: *mut VisePluginInfoV1) -> i32 {
    plugin_init(host, info, false)
}

/// Entry point used by `plugins\radio-subs-vise.asi`: the main mod is loaded
/// from `mods\radio-subs.asi`, so it acts as the VISE plugin on request.
#[allow(private_interfaces)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn radio_subs_vise_init(
    host: *const ViseHostApiV1,
    info: *mut VisePluginInfoV1,
) -> i32 {
    plugin_init(host, info, true)
}

/// Forwards VISE plugin shutdown from the proxy to the main mod.
#[allow(private_interfaces)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn radio_subs_vise_shutdown(host: *const ViseHostApiV1) {
    unsafe { vise_plugin_shutdown(host) };
}

#[allow(private_interfaces)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vise_plugin_shutdown(host: *const ViseHostApiV1) {
    let mut guard = lock_plugin();
    let Some(p) = guard.as_mut() else { return };
    if p.host != host {
        return;
    }
    p.active = false;
    let Some(h) = p.safe_host() else { return };
    if let Some(unsub) = h.unsubscribe_event {
        for handle in p.subs {
            if handle.id != 0 {
                // SAFETY: handle belongs to this plugin; stale returns NOT_FOUND.
                unsafe {
                    (unsub)(h.ctx, handle);
                }
            }
        }
    }
    if let Some(unreg) = h.unregister_tick
        && p.tick.id != 0
    {
        // SAFETY: handle belongs to this plugin.
        unsafe {
            (unreg)(h.ctx, p.tick);
        }
    }
    p.host = std::ptr::null();
    *guard = None;
}

// ------------------------------------------------------------------ C exports

thread_local! {
    static EXPORT_BUF: RefCell<Option<CString>> = const { RefCell::new(None) };
}

#[unsafe(no_mangle)]
pub extern "C" fn radio_subs_settings_version() -> u32 {
    1
}

/// Snapshot JSON of every managed key (same keys as the INI files). The
/// returned pointer is valid on this thread until the next call.
#[unsafe(no_mangle)]
pub extern "C" fn radio_subs_settings_state_json() -> *const c_char {
    let text = settings_bridge::snapshot_json_export();
    let c = CString::new(text).unwrap_or_default();
    EXPORT_BUF.with(|cell| {
        *cell.borrow_mut() = Some(c);
        cell.borrow().as_ref().map_or(std::ptr::null(), |s| s.as_ptr())
    })
}

/// Writes one key. Returns 0 on success, or `SetError::code()` (1 unknown
/// key, 2 invalid value, 3 I/O).
#[unsafe(no_mangle)]
pub extern "C" fn radio_subs_settings_set(key: *const c_char, value: *const c_char) -> i32 {
    if key.is_null() || value.is_null() {
        return SetError::InvalidValue.code();
    }
    // SAFETY: C string pointers supplied by the caller.
    let (key, value) = unsafe { (CStr::from_ptr(key), CStr::from_ptr(value)) };
    let (Ok(key), Ok(value)) = (key.to_str(), value.to_str()) else {
        return SetError::InvalidValue.code();
    };
    match settings_bridge::set_key(key, value) {
        Ok(()) => 0,
        Err(e) => e.code(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn radio_subs_settings_reset() -> i32 {
    match settings_bridge::reset(None) {
        Ok(()) => 0,
        Err(e) => e.code(),
    }
}

/// Forces a re-read of the INI files. Returns 1 when something changed.
#[unsafe(no_mangle)]
pub extern "C" fn radio_subs_settings_poll() -> i32 {
    i32::from(settings_bridge::poll())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    static EVENTS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    static SUBS: Mutex<Vec<(String, usize)>> = Mutex::new(Vec::new());
    static TICK: AtomicUsize = AtomicUsize::new(0);
    static UNSUBS: AtomicUsize = AtomicUsize::new(0);
    static UNREG: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn mock_log(_ctx: *mut c_void, _level: i32, msg: ViseStrView) {
        // SAFETY: borrowed view supplied by the host.
        let m = unsafe { msg.as_str() };
        EVENTS.lock().unwrap().push(("log".into(), m));
    }
    unsafe extern "C" fn mock_query(_ctx: *mut c_void, name: ViseStrView, out: *mut i32) -> i32 {
        // SAFETY: borrowed view + valid out pointer.
        let n = unsafe { name.as_str() };
        unsafe { *out = i32::from(n == "events") };
        VISE_OK
    }
    unsafe extern "C" fn mock_invoke(_ctx: *mut c_void, hash: u64, ctx: *mut ViseNativeCtxV1) -> i32 {
        if hash != LANGUAGE_NATIVE || ctx.is_null() {
            return 1;
        }
        // SAFETY: host-owned context.
        unsafe {
            (*ctx).return_count = 1;
            (*ctx).returns[0] = 4; // Spanish
        }
        VISE_OK
    }
    unsafe extern "C" fn mock_register_tick(
        _ctx: *mut c_void,
        tick: TickFn,
        _user: *mut c_void,
        out: *mut ViseHandle,
    ) -> i32 {
        TICK.store(tick.map_or(0, |f| f as usize), Relaxed);
        unsafe { *out = ViseHandle { id: 1, generation: 1 } };
        VISE_OK
    }
    unsafe extern "C" fn mock_unregister_tick(_ctx: *mut c_void, _h: ViseHandle) -> i32 {
        UNREG.fetch_add(1, Relaxed);
        VISE_OK
    }
    unsafe extern "C" fn mock_subscribe(
        _ctx: *mut c_void,
        name: ViseStrView,
        fn_: EventFn,
        _user: *mut c_void,
        out: *mut ViseHandle,
    ) -> i32 {
        // SAFETY: borrowed view; out pointer valid.
        let n = unsafe { name.as_str() };
        let mut subs = SUBS.lock().unwrap();
        let id = subs.len() as u32 + 10;
        subs.push((n, fn_.map_or(0, |f| f as usize)));
        unsafe { *out = ViseHandle { id, generation: 1 } };
        VISE_OK
    }
    unsafe extern "C" fn mock_unsubscribe(_ctx: *mut c_void, _h: ViseHandle) -> i32 {
        UNSUBS.fetch_add(1, Relaxed);
        VISE_OK
    }
    unsafe extern "C" fn mock_emit(
        _ctx: *mut c_void,
        name: ViseStrView,
        payload: ViseStrView,
        _flags: u32,
    ) -> i32 {
        // SAFETY: borrowed views.
        let (n, p) = unsafe { (name.as_str(), payload.as_str()) };
        EVENTS.lock().unwrap().push((n, p));
        VISE_OK
    }

    fn take_events() -> Vec<(String, String)> {
        std::mem::take(&mut *EVENTS.lock().unwrap())
    }

    fn event_callback(name: &str) -> usize {
        SUBS.lock()
            .unwrap()
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, f)| *f)
            .expect("subscribed event")
    }

    fn fire(name: &str, payload: &str) {
        let ptr = event_callback(name);
        assert_ne!(ptr, 0);
        // SAFETY: pointer recorded from the mock host's EventFn.
        let f: unsafe extern "C" fn(*mut c_void, ViseStrView, ViseStrView) =
            unsafe { std::mem::transmute(ptr) };
        unsafe {
            f(
                std::ptr::null_mut(),
                ViseStrView::from_str(name),
                ViseStrView::from_str(payload),
            );
        }
    }

    fn tick(dt: f64) {
        let ptr = TICK.load(Relaxed);
        assert_ne!(ptr, 0);
        // SAFETY: pointer recorded from the mock host's TickFn.
        let f: unsafe extern "C" fn(*mut c_void, f64) = unsafe { std::mem::transmute(ptr) };
        unsafe { f(std::ptr::null_mut(), dt) };
    }

    #[test]
    fn plugin_broker_roundtrip_with_mock_vise_host() {
        let _guard = crate::TEST_GLOBAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = std::env::var_os("TMPDIR")
            .or_else(|| std::env::var_os("TEMP"))
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("radio-subs-vise-plugin-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.ini"),
            "idioma=es\nsubtitulos_podcast=1\nsubtitulos_policia=1\nmenus=f4,vise_kit,vise_apps\n",
        )
        .unwrap();
        std::fs::write(dir.join("estilo.ini"), "").unwrap();
        crate::CONFIG_DIR.set(dir.clone()).unwrap();
        crate::PLUGIN_ROLE.store(true, Relaxed);

        let host = ViseHostApiV1 {
            size: std::mem::size_of::<ViseHostApiV1>() as u32,
            abi_major: 1,
            abi_minor: 8,
            ctx: std::ptr::null_mut(),
            log: Some(mock_log),
            register_tick: Some(mock_register_tick),
            unregister_tick: Some(mock_unregister_tick),
            query_capability: Some(mock_query),
            register_ui: std::ptr::null(),
            unregister_ui: std::ptr::null(),
            invoke_native: Some(mock_invoke),
            invoke_interface: std::ptr::null(),
            resolve_native_name: std::ptr::null(),
            is_menu_open: std::ptr::null(),
            target_image: std::ptr::null(),
            subscribe_event: Some(mock_subscribe),
            unsubscribe_event: Some(mock_unsubscribe),
            emit_event: Some(mock_emit),
        };
        let mut info = VisePluginInfoV1 {
            size: 0,
            abi_major: 0,
            abi_minor: 0,
            name: ViseStrView { data: std::ptr::null(), len: 0 },
            version: ViseStrView { data: std::ptr::null(), len: 0 },
            author: ViseStrView { data: std::ptr::null(), len: 0 },
        };
        // SAFETY: valid host/info pointers for the call.
        let status = unsafe { vise_plugin_init(&host, &mut info) };
        assert_eq!(status, VISE_OK);
        assert_eq!((info.abi_major, info.abi_minor), (1, 3));
        assert_eq!(unsafe { info.name.as_str() }, "radio-subs");
        let names: Vec<String> = SUBS.lock().unwrap().iter().map(|(n, _)| n.clone()).collect();
        assert_eq!(names, vec![EV_HELLO, EV_SET, EV_RESET, EV_ASK, EV_MOD_SET]);

        // First tick: language is queried (Spanish), state and offer are sent.
        take_events();
        tick(0.3);
        let events = take_events();
        let state = events.iter().find(|(n, _)| n == EV_STATE).expect("state emitted").1.clone();
        let json = json_lite::parse(&state).expect("state is JSON");
        assert_eq!(json.get("lang").and_then(Json::as_str), Some("es"));
        assert_eq!(
            json.get("values").and_then(|v| v.get("subtitulos_podcast")).and_then(Json::as_bool),
            Some(true)
        );
        let offer = events.iter().find(|(n, _)| n == EV_OFFER).expect("offer emitted").1.clone();
        let offer = json_lite::parse(&offer).expect("offer is JSON");
        assert_eq!(offer.get("id").and_then(Json::as_str), Some(MOD_ID));
        assert_eq!(offer.get("rows").and_then(Json::as_arr).map(<[Json]>::len), Some(5));
        assert_eq!(offer.get("title").and_then(Json::as_str), Some("Subtítulos de radio"));
        let rows = offer.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!(rows[2].get("key").and_then(Json::as_str), Some("anclar_podcast"));
        assert_eq!(rows[2].get("label").and_then(Json::as_str), Some("Anclar pódcast"));
        assert_eq!(rows[2].get("on").and_then(Json::as_bool), Some(true));
        assert_eq!(rows[3].get("key").and_then(Json::as_str), Some("anclar_policia"));
        assert_eq!(rows[3].get("label").and_then(Json::as_str), Some("Anclar policía"));
        assert_eq!(rows[3].get("on").and_then(Json::as_bool), Some(true));

        // Script asks for state again.
        take_events();
        fire(EV_HELLO, "{}");
        tick(0.01);
        assert!(take_events().iter().any(|(n, _)| n == EV_STATE));

        // Script writes a key over the event bus.
        take_events();
        fire(EV_SET, r#"{"key":"subtitulos_podcast","value":false}"#);
        let events = take_events();
        let result = events.iter().find(|(n, _)| n == EV_SET_RESULT).expect("set-result").1.clone();
        let result = json_lite::parse(&result).unwrap();
        assert_eq!(result.get("ok").and_then(Json::as_bool), Some(true));
        assert!(!settings_bridge::current().podcasts);
        let config = std::fs::read_to_string(dir.join("config.ini")).unwrap();
        assert!(config.contains("subtitulos_podcast=0\n"), "{config}");
        tick(0.01);
        let events = take_events();
        assert!(events.iter().any(|(n, _)| n == EV_OFFER));
        assert!(events.iter().any(|(n, _)| n == EV_STATE));

        // Invalid value is rejected without touching the file.
        take_events();
        fire(EV_SET, r#"{"key":"idioma","value":"fr"}"#);
        let events = take_events();
        let result = events.iter().find(|(n, _)| n == EV_SET_RESULT).unwrap().1.clone();
        let result = json_lite::parse(&result).unwrap();
        assert_eq!(result.get("ok").and_then(Json::as_bool), Some(false));
        assert_eq!(result.get("error").and_then(Json::as_str), Some("invalid_value"));
        assert_eq!(
            std::fs::read_to_string(dir.join("config.ini")).unwrap(),
            config
        );

        // vise-apps asks, then switches a row off.
        take_events();
        fire(EV_ASK, "{}");
        tick(0.01);
        assert!(take_events().iter().any(|(n, _)| n == EV_OFFER));
        fire(EV_MOD_SET, r#"{"id":"radio-subs","key":"subtitulos_policia","on":false}"#);
        assert!(!settings_bridge::current().police);
        assert!(std::fs::read_to_string(dir.join("config.ini")).unwrap().contains("subtitulos_policia=0\n"));
        tick(0.01);
        let events = take_events();
        let offer = events.iter().find(|(n, _)| n == EV_OFFER).unwrap().1.clone();
        let offer = json_lite::parse(&offer).unwrap();
        let row = offer.get("rows").and_then(Json::as_arr).unwrap()[1].clone();
        assert_eq!(row.get("on").and_then(Json::as_bool), Some(false));

        // vise-apps anchor switches rewrite `anclar_juego` (Todos/Podcast/Policia/Ninguno).
        fire(EV_MOD_SET, r#"{"id":"radio-subs","key":"anclar_podcast","on":false}"#);
        assert_eq!(settings_bridge::current().anchor, crate::menu::Anchor::Policia);
        assert!(std::fs::read_to_string(dir.join("config.ini")).unwrap().contains("anclar_juego=policia\n"));
        fire(EV_MOD_SET, r#"{"id":"radio-subs","key":"anclar_policia","on":false}"#);
        assert_eq!(settings_bridge::current().anchor, crate::menu::Anchor::Ninguno);
        assert!(std::fs::read_to_string(dir.join("config.ini")).unwrap().contains("anclar_juego=ninguno\n"));
        fire(EV_MOD_SET, r#"{"id":"radio-subs","key":"anclar_podcast","on":true}"#);
        assert_eq!(settings_bridge::current().anchor, crate::menu::Anchor::Podcast);
        fire(EV_MOD_SET, r#"{"id":"radio-subs","key":"anclar_policia","on":true}"#);
        assert_eq!(settings_bridge::current().anchor, crate::menu::Anchor::Todos);
        assert!(std::fs::read_to_string(dir.join("config.ini")).unwrap().contains("anclar_juego=todos\n"));
        tick(0.01);
        let events = take_events();
        let offer = events.iter().find(|(n, _)| n == EV_OFFER).unwrap().1.clone();
        let offer = json_lite::parse(&offer).unwrap();
        let rows = offer.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!(rows[2].get("on").and_then(Json::as_bool), Some(true));
        assert_eq!(rows[3].get("on").and_then(Json::as_bool), Some(true));

        // Reset removes the listed key.
        fire(EV_RESET, r#"{"keys":["subtitulos_podcast"]}"#);
        assert!(settings_bridge::current().podcasts);
        assert!(!std::fs::read_to_string(dir.join("config.ini")).unwrap().contains("subtitulos_podcast="));

        // External edit disables vise-apps: state reflects it and `gone` is sent.
        std::fs::write(
            dir.join("config.ini"),
            "idioma=es\nmenus=f4,vise_kit\n",
        )
        .unwrap();
        take_events();
        tick(0.3);
        let events = take_events();
        assert!(events.iter().any(|(n, _)| n == EV_GONE));
        let state = events.iter().find(|(n, _)| n == EV_STATE).unwrap().1.clone();
        let json = json_lite::parse(&state).unwrap();
        assert_eq!(
            json.get("menus").and_then(|m| m.get("vise_apps")).and_then(Json::as_bool),
            Some(false)
        );

        // Shutdown unsubscribes everything and unregisters the tick.
        take_events();
        unsafe { vise_plugin_shutdown(&host) };
        assert_eq!(UNSUBS.load(Relaxed), 5);
        assert_eq!(UNREG.load(Relaxed), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
