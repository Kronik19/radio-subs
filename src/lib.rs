//! radio-subs: subtitles for the GTA VI radio podcasts, as a standalone
//! `.asi` for VODKA's Mods tab. Nothing in VODKA is modified: the mod swaps
//! the title's own import slot for `xapu.dll!XApuEnqueueCommand` (found in the
//! title exe on disk) for a pass-through that reads each radio packet, and it
//! draws on a click-through window over the game.

#![allow(clippy::missing_safety_doc)]

mod apu;
mod hook;
mod overlay;
mod radio;
mod radio_player;
mod vehicle;

use std::path::PathBuf;
use std::sync::OnceLock;

static MODULE: OnceLock<PathBuf> = OnceLock::new();

/// This `.asi`'s own path; `radio-subs\` sits beside it.
pub(crate) fn module_path() -> Option<PathBuf> {
    MODULE.get().cloned()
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
    let dir = path.parent().map(|d| d.join("radio-subs")).unwrap_or_default();
    init_log(&dir);
    tracing::info!("radio-subs.asi {} cargado desde {}", env!("CARGO_PKG_VERSION"), path.file_name().unwrap_or_default().display());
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
        let _ = MODULE.set(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
        // No work under the loader lock: a thread that starts after it.
        let _ = std::thread::Builder::new().name("radio-subs".into()).spawn(main_thread);
    }
    1
}
