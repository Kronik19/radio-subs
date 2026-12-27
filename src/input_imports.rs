//! Inspect imports in mapped PE32+ images, including the manually mapped title.
use std::mem::size_of;
use std::ops::Range;

use windows::Win32::Foundation::{CloseHandle, HMODULE};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GetModuleHandleExW};
use windows::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
use windows::core::PCWSTR;
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::{HookKind, classify, dll_kind, install_iat, gameinput};

fn copy(at: usize, out: &mut [u8]) -> bool {
    // The title is manually mapped; SizeOfImage alone does not establish that
    // a page is readable. ReadProcessMemory fails safely on inaccessible RVAs.
    unsafe { ReadProcessMemory(GetCurrentProcess(), at as _, out.as_mut_ptr().cast(), out.len(), std::ptr::null_mut()) != 0 }
}

pub(super) fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    copy(at, &mut bytes).then_some(bytes)
}

pub(super) fn read_bytes(at: usize, len: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0; len];
    copy(at, &mut bytes).then_some(bytes)
}

pub(super) fn executable(at: usize) -> bool {
    let mut info = MEMORY_BASIC_INFORMATION::default();
    let n = unsafe { VirtualQuery(Some(at as _), &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    n != 0 && info.State == MEM_COMMIT && matches!(info.Protect.0 & 0x1ff, 0x10 | 0x20 | 0x40 | 0x80)
}

pub(super) struct Image {
    base: usize,
    size: usize,
    header: Vec<u8>,
    opt: usize,
    opt_size: usize,
    sections: usize,
}

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

impl Image {
    fn open(base: usize) -> Option<Self> {
        let header = read_bytes(base, 0x1000)?;
        let pe = u32_at(&header, 0x3c)?;
        if !header.starts_with(b"MZ") || header.get(pe..pe + 4)? != b"PE\0\0" {
            return None;
        }
        let opt = pe + 24;
        let opt_size = u16_at(&header, pe + 20)?;
        let sections = u16_at(&header, pe + 6)?;
        let size = u32_at(&header, opt + 56)?;
        if opt_size < 112 || u16_at(&header, opt)? != 0x20b || !(0x1000..=0x4000_0000).contains(&size) {
            return None;
        }
        Some(Self { base, size, header, opt, opt_size, sections })
    }

    fn address(&self, rva: usize, len: usize) -> Option<usize> {
        (rva.checked_add(len)? <= self.size).then(|| self.base + rva)
    }

    fn at<const N: usize>(&self, rva: usize) -> Option<[u8; N]> {
        read(self.address(rva, N)?)
    }

    pub(super) fn section(&self, name: &[u8]) -> Option<Range<usize>> {
        for i in 0..self.sections {
            let at = self.opt + self.opt_size + 40 * i;
            if self.header.get(at..at + 8)?.starts_with(name) {
                let size = u32_at(&self.header, at + 8)?;
                let rva = u32_at(&self.header, at + 12)?;
                let start = self.address(rva, size)?;
                return Some(start..start + size);
            }
        }
        None
    }

    fn name(&self, rva: usize) -> Option<String> {
        if rva == 0 || rva >= self.size {
            return None;
        }
        // Read to (at most) the end of the page, then continue if necessary.
        let mut bytes = Vec::new();
        let mut rva = rva;
        while bytes.len() < 256 && rva < self.size {
            let len = (0x1000 - rva % 0x1000).min(self.size - rva).min(256 - bytes.len());
            let data = read_bytes(self.address(rva, len)?, len)?;
            if let Some(end) = data.iter().position(|&b| b == 0) {
                bytes.extend_from_slice(&data[..end]);
                return String::from_utf8(bytes).ok();
            }
            bytes.extend_from_slice(&data);
            rva += len;
        }
        None
    }

    fn visit(&self, delay: bool, mut dll: impl FnMut(&str, usize, usize)) {
        let index = if delay { 13 } else { 1 };
        let field = 112 + index * 8;
        if self.opt_size < field + 8 || u32_at(&self.header, self.opt + 108).unwrap_or(0) <= index {
            return;
        }
        let Some(start) = u32_at(&self.header, self.opt + field).filter(|&n| n != 0) else { return };
        let stride = if delay { 32 } else { 20 };
        // Some loaders report no usable directory size. The zero descriptor
        // terminates the list, with both a hard cap and per-read RVA bounds.
        for i in 0..1024 {
            let at = start + i * stride;
            let fields = if delay {
                self.at::<32>(at).and_then(|b| (u32_at(&b, 0)? == 1).then(|| {
                    (u32_at(&b, 4).unwrap(), u32_at(&b, 16).unwrap(), u32_at(&b, 12).unwrap())
                }))
            } else {
                self.at::<20>(at).map(|b| (u32_at(&b, 12).unwrap(), u32_at(&b, 0).unwrap(), u32_at(&b, 16).unwrap()))
            };
            let Some((name, lookup, iat)) = fields else { break };
            if name == 0 { break }
            if let Some(name) = self.name(name) {
                dll(&name, lookup, iat);
            }
        }
    }
}

fn input_dll(dll: &str) -> bool {
    dll_kind(dll).is_some() || dll.starts_with("dinput") || dll.starts_with("gameinput")
        || dll.starts_with("sdl") || dll == "hid.dll" || dll.contains("ntuser")
}

fn input_function(dll: &str, name: &str) -> bool {
    dll_kind(dll) == Some(super::DllKind::XInput) || dll.starts_with("gameinput") || dll.starts_with("dinput")
        || ["Input", "Cursor", "Key", "Mouse", "Gamepad", "Joystick", "HidD_"].iter().any(|needle| name.contains(needle))
}

fn scan(image: &Image, module: &str, full: bool, patch: bool) -> (usize, Option<usize>) {
    let mut imported = Vec::new();
    let mut input = Vec::new();
    let mut patched = Vec::new();
    let mut factory = None;
    for delay in [false, true] {
        image.visit(delay, |dll, lookup, iat| {
            if full { imported.push(if delay { format!("{dll} (delay)") } else { dll.to_owned() }); }
            let lower = dll.to_ascii_lowercase();
            if !input_dll(&lower) || iat == 0 { return }
            if lookup == 0 {
                input.push(format!("{dll}: sin tabla de nombres"));
                return;
            }
            for i in 0..8192 {
                let Some(thunk) = image.at::<8>(lookup + i * 8).map(u64::from_le_bytes) else { break };
                if thunk == 0 { break }
                let name = if thunk >> 63 != 0 {
                    format!("#{}", thunk as u16)
                } else if let Ok(rva) = u32::try_from(thunk) {
                    let Some(name) = image.name(rva as usize + 2) else { continue };
                    name
                } else { continue };
                if input_function(&lower, &name) || name.starts_with('#') {
                    input.push(format!("{dll}!{name}{}", if delay { " (delay)" } else { "" }));
                }
                let kind = dll_kind(&lower).and_then(|d| classify(d, &name));
                let is_factory = full && lower == "gameinput.dll" && (name == "#1" || name == "GameInputCreate");
                if !is_factory && !(patch && kind.is_some()) { continue }
                let slot_rva = iat + i * 8;
                let Some(slot) = image.address(slot_rva, 8) else { continue };
                let Some(target) = image.at::<8>(slot_rva).map(usize::from_le_bytes) else { continue };
                if !executable(target) || (image.base..image.base + image.size).contains(&target) { continue }
                if is_factory {
                    factory = Some(target);
                    tracing::info!(module, import = %format_args!("{dll}!{name}"), slot = format_args!("{slot:#x}"), target = format_args!("{target:#x}"), "radio-subs: GameInputCreate enlazado");
                }
                if let Some(kind) = kind.filter(|_| patch) {
                    // Do not suppress the cursor APIs outside the runner/title.
                    if !full && matches!(kind, HookKind::Clip | HookKind::SetCursor) { continue }
                    if install_iat(kind, slot, target) {
                        patched.push(format!("{dll}!{name}@{slot:#x}"));
                    } else {
                        tracing::warn!(module, dll, function = %name, "radio-subs: no se pudo encadenar la ranura de entrada");
                    }
                }
            }
        });
    }
    if full || !input.is_empty() {
        tracing::info!(module, base = format_args!("{:#x}", image.base), patched = %patched.join(", "), dlls = %imported.join(", "), input = %input.join(", "), "radio-subs: importaciones de entrada");
    }
    (patched.len(), factory)
}

pub(super) fn install(title: usize) {
    let (mut total, factory) = Image::open(title).map(|image| scan(&image, "game_scarlett_master.exe", true, true)).unwrap_or_else(|| {
        tracing::warn!(base = format_args!("{title:#x}"), "radio-subs: PE del juego ilegible");
        (0, None)
    });
    let mut gameinput = Err("GameInputCreate del juego no encontrado");
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0) }) else {
        tracing::warn!("radio-subs: no se pudo enumerar módulos de entrada");
        return;
    };
    let own = crate::module_path();
    let windows_prefix = std::env::var("SystemRoot").ok().map(|root| format!("{}\\", root.to_ascii_lowercase()));
    let own_code = install as *const () as usize;
    let mut entry = MODULEENTRY32W { dwSize: size_of::<MODULEENTRY32W>() as u32, ..Default::default() };
    let mut next = unsafe { Module32FirstW(snapshot, &mut entry) };
    while next.is_ok() {
        let base = entry.modBaseAddr as usize;
        let from_wide = |s: &[u16]| String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())]);
        let name = from_wide(&entry.szModule);
        let path = from_wide(&entry.szExePath);
        let system = windows_prefix.as_ref().is_none_or(|root| path.to_ascii_lowercase().starts_with(root));
        let ours = (base..base.saturating_add(entry.modBaseSize as usize)).contains(&own_code)
            || own.as_ref().is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case(&path));
        let host = name.eq_ignore_ascii_case("vodka.exe");
        // Hold one loader reference during inspection in case another thread
        // unloads a DLL while we're walking the snapshot.
        let mut module = HMODULE::default();
        if base != title && !ours && unsafe { GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, PCWSTR(base as _), &mut module) }.is_ok() {
            if let Some(image) = Image::open(base) {
                total += scan(&image, &name, host, !system).0;
                if host && let Some(factory) = factory {
                    gameinput = gameinput::install(&image, factory);
                }
            }
            let _ = unsafe { windows::Win32::Foundation::FreeLibrary(module) };
        }
        next = unsafe { Module32NextW(snapshot, &mut entry) };
    }
    let _ = unsafe { CloseHandle(snapshot) };
    tracing::info!(iat = total, gameinput = ?gameinput, "radio-subs: cobertura de entrada instalada");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gameinput_ordinal_is_read_from_the_bound_title_base() {
        unsafe extern "system" fn factory(_: *mut usize) -> i32 { 0 }
        let address = factory as *const () as usize;
        let mut bytes = vec![0u8; 0x1000];
        let pe = 0x80;
        let opt = pe + 24;
        bytes[..2].copy_from_slice(b"MZ");
        bytes[pe..pe + 4].copy_from_slice(b"PE\0\0");
        bytes[pe + 20..pe + 22].copy_from_slice(&240u16.to_le_bytes());
        bytes[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        for (off, value) in [(0x3c, pe as u32), (opt + 56, 0x1000), (opt + 108, 16),
            (opt + 120, 0x300), (0x300, 0x400), (0x30c, 0x500), (0x310, 0x600)] {
            bytes[off..off + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes[0x400..0x408].copy_from_slice(&(1u64 << 63 | 1).to_le_bytes());
        bytes[0x500..0x50e].copy_from_slice(b"GameInput.dll\0");
        bytes[0x600..0x608].copy_from_slice(&address.to_le_bytes());
        let image = Image::open(bytes.as_ptr() as usize).unwrap();
        assert_eq!(scan(&image, "game_scarlett_master.exe", true, false), (0, Some(address)));
        assert_eq!(scan(&image, "game_scarlett_master.exe", false, false), (0, None));
    }
}
