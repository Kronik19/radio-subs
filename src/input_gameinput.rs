//! VODKA's Xbox GameInput HLE. Filter the shared reading's accessors rather
//! than its factory: by the time the ASI discovers the bound IAT, the title
//! may already hold the singleton. This also covers historical readings and
//! callbacks without replacing COM objects or changing their lifetimes.
use std::ffi::c_void;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::imports::{Image, executable, read, read_bytes};
use super::{count_block, filtering, patch_slot};

// Xbox IGameInputReading table as implemented by VODKA's gameinput.rs.
const LEN: usize = 25;
const KEY_COUNT: usize = 0x70 / 8;
const KEY_STATE: usize = 0x78 / 8;
const PAD_STATE: usize = 0xb0 / 8;
const UNSUPPORTED: [usize; 15] = [7, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 23, 24];
static COUNT: AtomicUsize = AtomicUsize::new(0);
static KEYS: AtomicUsize = AtomicUsize::new(0);
static PAD: AtomicUsize = AtomicUsize::new(0);

type This = *const c_void;
type CountFn = unsafe extern "system" fn(This) -> u32;
type KeysFn = unsafe extern "system" fn(This, u32, *mut c_void) -> u32;
type PadFn = unsafe extern "system" fn(This, *mut u8) -> bool;

unsafe extern "system" fn key_count(this: This) -> u32 {
    if filtering() {
        count_block();
        return 0;
    }
    let orig: CountFn = unsafe { std::mem::transmute(COUNT.load(Ordering::Acquire)) };
    unsafe { orig(this) }
}

unsafe extern "system" fn key_state(this: This, count: u32, out: *mut c_void) -> u32 {
    if filtering() {
        count_block();
        return 0;
    }
    let orig: KeysFn = unsafe { std::mem::transmute(KEYS.load(Ordering::Acquire)) };
    unsafe { orig(this, count, out) }
}

unsafe extern "system" fn pad_state(this: This, out: *mut u8) -> bool {
    let orig: PadFn = unsafe { std::mem::transmute(PAD.load(Ordering::Acquire)) };
    let ok = unsafe { orig(this, out) };
    let blocked = filtering();
    if ok && blocked {
        count_block();
    }
    unsafe { neutral_pad(ok, blocked, out) };
    ok
}

unsafe fn neutral_pad(ok: bool, blocked: bool, out: *mut u8) {
    if ok && blocked && !out.is_null() {
        // VODKA PadState: u32 buttons + 6 f32s; zero is neutral for all.
        unsafe { out.write_bytes(0, 28) };
    }
}

fn is_zero_stub(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x31, 0xc0, 0xc3]) || bytes.starts_with(&[0x33, 0xc0, 0xc3])
}

fn find_reading_table(
    rdata: &[u8],
    code: Range<usize>,
    zero_stub: impl Fn(usize) -> bool,
) -> Result<usize, &'static str> {
    let entry = |at: usize, i: usize| {
        usize::from_le_bytes(rdata[at + i * 8..at + i * 8 + 8].try_into().unwrap())
    };
    let mut found = None;
    if rdata.len() >= LEN * 8 {
        for at in (0..=rdata.len() - LEN * 8).step_by(8) {
            let stub = entry(at, UNSUPPORTED[0]);
            if !code.contains(&stub) || !UNSUPPORTED.iter().all(|&i| entry(at, i) == stub) {
                continue;
            }
            // Every implemented method must be a distinct function in .text.
            if !(0..LEN).filter(|i| !UNSUPPORTED.contains(i)).all(|i| {
                let p = entry(at, i);
                p != stub && code.contains(&p) && (0..i).all(|j| entry(at, j) != p)
            }) || !zero_stub(stub) {
                continue;
            }
            if found.replace(at).is_some() {
                return Err("ambigua");
            }
        }
    }
    found.ok_or("no encontrada")
}

pub(super) fn install(host: &Image, factory: usize) -> Result<(), &'static str> {
    let text = host.section(b".text\0").ok_or("sin .text")?;
    if !text.contains(&factory) || !executable(factory) {
        return Err("GameInputCreate no enlazado a código de vodka.exe");
    }
    let rdata = host.section(b".rdata\0").ok_or("sin .rdata")?;
    let bytes = read_bytes(rdata.start, rdata.len()).ok_or(".rdata ilegible")?;
    let at = find_reading_table(&bytes, text, |p| read::<3>(p).is_some_and(|code| is_zero_stub(&code)))?;
    let mut hooked = 0;
    for (index, orig, replacement, name) in [
        (KEY_COUNT, &COUNT, key_count as *const () as usize, "GetKeyCount"),
        (KEY_STATE, &KEYS, key_state as *const () as usize, "GetKeyState"),
        (PAD_STATE, &PAD, pad_state as *const () as usize, "GetGamepadState"),
    ] {
        let address = rdata.start + at + index * 8;
        let offset = at + index * 8;
        let original = usize::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap());
        if !executable(original) {
            continue;
        }
        orig.store(original, Ordering::Release);
        if patch_slot(address, original, replacement) {
            hooked += 1;
            tracing::info!(method = name, slot = format_args!("{address:#x}"), "radio-subs: GameInput IGameInputReading enganchado");
        }
    }
    if hooked == 3 { Ok(()) } else { Err("accesores incompletos") }
}

#[cfg(test)]
#[path = "input_gameinput/tests.rs"]
mod tests;
