//! Finds the title image, waits for VODKA to bind its xapu imports, and swaps
//! the title's `XApuEnqueueCommand` slot for [`enqueue`], which reads radio
//! packets and calls the original. Only memory of the running title changes.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_PROTECTION_FLAGS, PAGE_READWRITE, VirtualProtect, VirtualQuery,
};

use crate::apu::{self, CommandId, Process};
use crate::radio::Streams;

/// Build 1.0.2.1 (`b99f876b`): PE `TimeDateStamp` and `SizeOfImage`.
const BUILD_STAMP: u32 = 0x6af7_83d4;
const BUILD_SIZE: u32 = 0x0b06_d000;

type Enqueue = unsafe extern "system" fn(usize, *const CommandId, *mut u32) -> i32;
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static CONNECTIONS: Mutex<Option<HashMap<usize, Arc<Streams>>>> = Mutex::new(None);
const STREAMS: usize = 1024;

/// What the title exe on disk says: build and the import slot RVA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    pub stamp: u32,
    pub size: u32,
    pub slot: u32,
}

/// Parses a PE file for its stamp, image size and the IAT slot of
/// `xapu.dll!XApuEnqueueCommand`.
pub fn parse_title(f: &[u8]) -> Option<Title> {
    let u16a = |o: usize| f.get(o..o + 2).map(|b| u16::from_le_bytes(b.try_into().unwrap()));
    let u32a = |o: usize| f.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let u64a = |o: usize| f.get(o..o + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
    let pe = u32a(0x3C)? as usize;
    if f.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let stamp = u32a(pe + 8)?;
    let (nsec, optsz) = (u16a(pe + 6)? as usize, u16a(pe + 20)? as usize);
    let opt = pe + 24;
    let size = u32a(opt + 56)?;
    let secs: Vec<(u32, u32, u32)> = (0..nsec)
        .filter_map(|i| {
            let s = opt + optsz + 40 * i;
            Some((u32a(s + 12)?, u32a(s + 8)?.max(u32a(s + 16)?), u32a(s + 20)?))
        })
        .collect();
    let off = |rva: u32| {
        secs.iter()
            .find(|(va, len, _)| rva >= *va && rva < va + len)
            .map(|(va, _, raw)| (raw + rva - va) as usize)
    };
    let cstr = |rva: u32| -> Option<&[u8]> {
        let o = off(rva)?;
        let end = f.get(o..)?.iter().position(|&c| c == 0)?;
        Some(&f[o..o + end])
    };
    let dir = u32a(opt + 0x78)?;
    for d in 0..4096u32 {
        let desc = off(dir + d * 20)?;
        let (olt, name, first) = (u32a(desc)?, u32a(desc + 12)?, u32a(desc + 16)?);
        if name == 0 {
            break;
        }
        if !cstr(name)?.eq_ignore_ascii_case(b"xapu.dll") {
            continue;
        }
        let table = if olt != 0 { olt } else { first };
        for i in 0..8192u32 {
            let e = u64a(off(table + i * 8)?)?;
            if e == 0 {
                break;
            }
            if e >> 63 == 0 && cstr((e as u32 & 0x7FFF_FFFF) + 2)? == b"XApuEnqueueCommand" {
                return Some(Title { stamp, size, slot: first + i * 8 });
            }
        }
    }
    None
}

/// The title exe VODKA runs: the argument after `run` on its command line.
fn title_path() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("RADIO_SUBS_TITLE") {
        return Some(p.into());
    }
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == "run").and_then(|i| args.get(i + 1)).map(Into::into)
}

fn query(at: usize) -> Option<MEMORY_BASIC_INFORMATION> {
    let mut info = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: a query into our own process.
    let n = unsafe { VirtualQuery(Some(at as *const _), &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    (n != 0).then_some(info)
}

fn readable(at: usize) -> bool {
    query(at).is_some_and(|i| i.State == MEM_COMMIT && i.Protect.0 & 0xFF != 0x01 && i.Protect.0 & 0x100 == 0)
}

/// Every committed region starting with a PE header of the title's stamp and
/// size: the running image, but also plain file views of the same exe.
fn candidates(title: &Title) -> Vec<usize> {
    let mut found = Vec::new();
    let mut at = 0x1_0000usize;
    while at < 0x7FFF_FFFF_0000 {
        let Some(info) = query(at) else { break };
        let start = info.BaseAddress as usize;
        let next = start + info.RegionSize.max(0x1000);
        if info.State == MEM_COMMIT && info.RegionSize >= 0x1000 && readable(start) {
            // SAFETY: committed, readable, non-guard page.
            let head = unsafe { std::slice::from_raw_parts(start as *const u8, 0x400) };
            if head.starts_with(b"MZ") {
                let pe = u32::from_le_bytes(head[0x3C..0x40].try_into().unwrap()) as usize;
                if pe + 0x58 < head.len()
                    && &head[pe..pe + 4] == b"PE\0\0"
                    && u32::from_le_bytes(head[pe + 8..pe + 12].try_into().unwrap()) == title.stamp
                    && u32::from_le_bytes(head[pe + 80..pe + 84].try_into().unwrap()) == title.size
                {
                    found.push(start);
                }
            }
        }
        at = next;
    }
    found
}

/// The bound slot value of a candidate, if it points outside the image into
/// executable memory (VODKA's `XApuEnqueueCommand`).
fn bound(title: &Title, base: usize) -> Option<usize> {
    let slot = base + title.slot as usize;
    if !readable(slot) {
        return None;
    }
    // SAFETY: committed, readable page.
    let v = unsafe { (slot as *const usize).read_volatile() };
    let exec = |p: u32| p & 0xF0 != 0;
    (v != 0 && !(base..base + title.size as usize).contains(&v)
        && query(v).is_some_and(|i| i.State == MEM_COMMIT && exec(i.Protect.0)))
    .then_some(v)
}

pub fn run() {
    let Some(path) = title_path() else {
        tracing::warn!("radio-subs: no veo la ruta del juego en la línea de órdenes; desactivado");
        return;
    };
    let title = std::fs::read(&path).ok().as_deref().and_then(parse_title);
    let Some(title) = title else {
        tracing::warn!("radio-subs: {} no importa XApuEnqueueCommand; desactivado", path.file_name().unwrap_or_default().display());
        return;
    };
    tracing::info!(?title, "radio-subs: juego {}", path.file_name().unwrap_or_default().display());
    if (title.stamp, title.size) != (BUILD_STAMP, BUILD_SIZE) {
        tracing::warn!("radio-subs: build del juego no soportada (solo 1.0.2.1); desactivado");
        return;
    }
    let started = Instant::now();
    let mut last_log = Instant::now() - Duration::from_secs(60);
    let (base, original) = loop {
        let found = candidates(&title);
        if let Some(hit) = found.iter().find_map(|&b| bound(&title, b).map(|v| (b, v))) {
            break hit;
        }
        if last_log.elapsed() > Duration::from_secs(15) {
            last_log = Instant::now();
            let state: Vec<String> = found
                .iter()
                .map(|&b| {
                    let slot = b + title.slot as usize;
                    let v = if readable(slot) {
                        // SAFETY: committed, readable page.
                        format!("{:#x}", unsafe { (slot as *const usize).read_volatile() })
                    } else {
                        "sin memoria".into()
                    };
                    format!("{b:#x} slot={v}")
                })
                .collect();
            tracing::info!("radio-subs: esperando el enlace de XApu; copias del juego: {state:?}");
        }
        if started.elapsed() > Duration::from_secs(900) {
            tracing::warn!("radio-subs: XApuEnqueueCommand nunca se enlazó; desactivado");
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let slot = base + title.slot as usize;
    tracing::info!("radio-subs: juego en {base:#x}, slot juego+{:#x} = {original:#x}", title.slot);
    crate::radio_player::install(base);
    crate::vehicle::install(base);
    crate::input_guard::install(base);
    let menu = crate::module_path().and_then(|path| path.parent().map(|p| p.join("radio-subs")))
        .map(crate::overlay::prepare);
    let podcasts = crate::radio::start();
    let police = crate::police_diag::start();
    if !podcasts && !police {
        tracing::warn!("radio-subs: sin datos de subtítulos; no engancho nada");
        return;
    }
    // Select the specialised pass-through once, not on the audio thread.
    let replacement: Enqueue = if police { enqueue::<true> } else { enqueue::<false> };
    ORIGINAL.store(original, Ordering::Release);
    *CONNECTIONS.lock().unwrap_or_else(|e| e.into_inner()) = Some(HashMap::new());
    let mut old = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: one aligned pointer-sized slot of the title's IAT.
    unsafe {
        if VirtualProtect(slot as *const _, 8, PAGE_READWRITE, &mut old).is_err() {
            tracing::warn!("radio-subs: no pude desproteger el slot; desactivado");
            return;
        }
        let swapped = std::sync::atomic::AtomicUsize::from_ptr(slot as *mut usize)
            .compare_exchange(original, replacement as usize, Ordering::AcqRel, Ordering::Acquire);
        let _ = VirtualProtect(slot as *const _, 8, old, &mut old);
        match swapped {
            Ok(_) => tracing::info!("radio-subs: enganchado ({original:#x} -> paso intermedio)"),
            Err(now) => tracing::warn!("radio-subs: el slot cambió a {now:#x} mientras enganchaba; desactivado"),
        }
    }
    if (podcasts || police) && let Some((store, settings)) = menu {
        crate::overlay::run(store, settings);
    }
}

fn streams(handle: usize) -> Option<Arc<Streams>> {
    let mut map = CONNECTIONS.lock().unwrap_or_else(|e| e.into_inner());
    let map = map.as_mut()?;
    if let Some(s) = map.get(&handle) {
        return Some(Arc::clone(s));
    }
    let s = Streams::connect(STREAMS, 0, 0)?;
    map.insert(handle, Arc::clone(&s));
    Some(s)
}

/// The pass-through: reads the command, never changes it, always forwards.
unsafe extern "system" fn enqueue<const POLICE: bool>(handle: usize, command: *const CommandId, total: *mut u32) -> i32 {
    if handle != 0 && !command.is_null() {
        let _ = std::panic::catch_unwind(|| {
            // SAFETY: every command starts with an id; the title owns the memory.
            let id = unsafe { command.read_unaligned() };
            let stream = id.stream as usize;
            if !POLICE && stream >= STREAMS {
                return;
            }
            match id.kind {
                apu::PROCESS => {
                    // SAFETY: a process command is this struct.
                    let cmd = unsafe { command.cast::<Process>().read_unaligned() };
                    let (input, len) = (cmd.input, cmd.input_length as usize);
                    if !input.is_null() && (1..=0x1_0000).contains(&len) {
                        if POLICE {
                            // SAFETY: the title's packet, live until the command completes.
                            crate::police_diag::packet(handle, &cmd, unsafe { std::slice::from_raw_parts(input, len) });
                        }
                        if stream < STREAMS && let Some(s) = streams(handle) {
                            // SAFETY: the title's packet, live until the command completes.
                            let packet = unsafe { std::slice::from_raw_parts(input, len) };
                            s.packet(&cmd, packet);
                        }
                    } else if POLICE {
                        crate::police_diag::reset(handle, id);
                    }
                }
                apu::ACTIVATE | apu::DEACTIVATE | apu::RESET => {
                    if POLICE {
                        crate::police_diag::reset(handle, id);
                    }
                    if stream < STREAMS && let Some(s) = streams(handle) {
                        s.reset(stream);
                    }
                }
                _ => {}
            }
        });
    }
    // SAFETY: the bound target we replaced, with the same arguments.
    unsafe { std::mem::transmute::<usize, Enqueue>(ORIGINAL.load(Ordering::Acquire))(handle, command, total) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn title_slot_from_disk() {
        // Set RADIO_SUBS_GAME_EXE to the 1.0.2.1 game_scarlett_master.exe to run it.
        let Some(path) = std::env::var_os("RADIO_SUBS_GAME_EXE") else { return };
        let Ok(f) = std::fs::read(path) else { return };
        let t = super::parse_title(&f).expect("xapu import");
        assert_eq!((t.stamp, t.size, t.slot), (super::BUILD_STAMP, super::BUILD_SIZE, 0x0679_4158));
    }
}
