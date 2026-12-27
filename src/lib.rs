//! radio-subs: subtitles for the GTA VI radio podcasts, as a standalone
//! `.asi` for VODKA's Mods tab. Nothing in VODKA is modified: the mod swaps
//! the title's own import slot for `xapu.dll!XApuEnqueueCommand` (found in the
//! title exe on disk) for a pass-through that reads each radio packet, and it
//! draws on a click-through window over the game.
//!
//! The same binary also carries the VISE bridge: copied into VISE's `plugins`
//! folder it exports `vise_plugin_init` and speaks VISE's event bus, so the
//! VISE ui_kit page and vise-apps' Mod settings tab read and write the same
//! `radio-subs\config.ini` / `estilo.ini` keys as the in-game menu.

#![allow(clippy::missing_safety_doc)]

mod apu;
mod hook;
mod input_guard;
mod json_lite;
mod menu;
mod menu_modes;
mod menu_prompt;
mod overlay;
mod police_diag;
mod radio;
mod radio_player;
mod settings_bridge;
mod vehicle;
mod vise_bridge;

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

static MODULE: OnceLock<PathBuf> = OnceLock::new();
static CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();
static PLUGIN_ROLE: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
pub(crate) static TEST_GLOBAL_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// This `.asi`'s own path; `radio-subs\` sits beside it.
pub(crate) fn module_path() -> Option<PathBuf> {
    MODULE.get().cloned()
}

/// `radio-subs\` folder with `config.ini` and `estilo.ini` (main mod) or the
/// `mods\radio-subs\` folder next to `plugins\` (VISE bridge copy).
pub(crate) fn config_dir() -> Option<PathBuf> {
    CONFIG_DIR.get().cloned()
}

pub(crate) fn is_plugin_role() -> bool {
    PLUGIN_ROLE.load(Ordering::Relaxed)
}

fn init_log(dir: &std::path::Path) {
    let Ok(file) = std::fs::File::create(dir.join("radio-subs.log")) else { return };
    let _ = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(std::sync::Mutex::new(file))
        .with_max_level(tracing::Level::INFO)
        .try_init();
}

fn main_thread() {
    let Some(path) = module_path() else { return };
    let dir = config_dir().unwrap_or_else(|| path.parent().map(|d| d.join("radio-subs")).unwrap_or_default());
    init_log(&dir);
    tracing::info!("radio-subs.asi {} cargado desde {}", env!("CARGO_PKG_VERSION"), path.file_name().unwrap_or_default().display());
    settings_bridge::init(dir.clone());
    let result = std::panic::catch_unwind(hook::run);
    if result.is_err() {
        tracing::error!("radio-subs: fallo interno; el mod se desactiva y el juego sigue");
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "system" fn DllMain(module: windows::Win32::Foundation::HMODULE, reason: u32, _: *mut core::ffi::c_void) -> i32 {
    const PROCESS_ATTACH: u32 = 1;
    if reason == PROCESS_ATTACH {
        let mut buf = [0u16; 1024];
        // SAFETY: our own module handle and a stack buffer.
        let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(Some(module), &mut buf) } as usize;
        let path = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
        let _ = MODULE.set(path.clone());
        let beside = path.parent().map(|d| d.join("radio-subs")).unwrap_or_default();
        if beside.is_dir() {
            // Loaded by VODKA's native mods loader (`mods\radio-subs.asi`).
            let _ = CONFIG_DIR.set(beside);
            // No work under the loader lock: a thread that starts after it.
            let _ = std::thread::Builder::new().name("radio-subs".into()).spawn(main_thread);
        } else {
            // Loaded by VISE from `plugins\`: act only as a VISE plugin. Its
            // data stays in `mods\radio-subs\` next to the `plugins` folder.
            let dir = path
                .parent()
                .and_then(|plugins| plugins.parent())
                .map(|root| root.join("mods").join("radio-subs"))
                .unwrap_or_default();
            let _ = CONFIG_DIR.set(dir);
            PLUGIN_ROLE.store(true, Ordering::Relaxed);
        }
    }
    1
}
