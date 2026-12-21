//! The local player's radio as the title sees it, read from the radio manager
//! of retail build 1.0.2.1 (`b99f876b`).
//!
//! The manager is the global pointer at `0x14ab5cdf8` (RVA `0x0ab5_cdf8`):
//! - `+0xF98` current vehicle: compared with a vehicle's `+0xB0` at
//!   `0x1402610aa` and with an entity at `0x14094eae3`;
//! - `+0xF90` emitter: compared at `0x1408f7003`;
//! - `+0x840` station count: loop bound at `0x140d8cf71`.
//!
//! - `+0xF60` tuned station object and `+0x1000` "radio on" byte: found live
//!   on this build (manager diffed once a second in game): the
//!   pointer changed exactly when the player picked AfroBank FM, Back Country
//!   Radio and an On Demand podcast, and the byte went 1 -> 0 when the player
//!   switched the radio off. Both sit 8 bytes below the PS5 offsets that
//!   Radio 305 documents for the same version (`docs/gta6-radio-re.md`,
//!   GPL-3.0; facts only, no code), as `+0xF90`/`+0xF98` do not.

use std::sync::atomic::{AtomicUsize, Ordering};

const RADIO_MGR: usize = 0x0ab5_cdf8;
const MGR_TUNED: u64 = 0xF60;
const MGR_EMITTER: u64 = 0xF90;
const MGR_VEHICLE: u64 = 0xF98;
const MGR_ON: u64 = 0x1000;
const MGR_COUNT: u64 = 0x840;
const STATION_SOUND_ID: u64 = 0x8;
const STATION_ASSET: u64 = 0x368;
const ASSET_HASH: u64 = 0x8;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// Records the image base when it is build 1.0.2.1; any other build reads nothing.
pub fn install(base: usize) {
    BASE.store(base, Ordering::Release);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct State {
    pub manager: bool,
    pub stations: u32,
    pub tuned: u64,
    pub sound_id: Option<u16>,
    pub hash: Option<u32>,
    pub on: u8,
    pub vehicle: u64,
    pub emitter: u64,
}

fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 7) == 0
}

/// A snapshot of the manager; `None` before install or on another build.
pub fn state() -> Option<State> {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return None;
    }
    // SAFETY: `.data` global of build 1.0.2.1; every pointer is range-checked
    // before it is followed, like `vehicle::seat`.
    unsafe {
        let mgr = ((base + RADIO_MGR) as *const u64).read_unaligned();
        if !ptr_ok(mgr) {
            return Some(State::default());
        }
        let rd64 = |p: u64| (p as *const u64).read_unaligned();
        let tuned = rd64(mgr + MGR_TUNED);
        let (sound_id, hash) = if ptr_ok(tuned) {
            let id = ((tuned + STATION_SOUND_ID) as *const u16).read_unaligned();
            let asset = rd64(tuned + STATION_ASSET);
            let hash = ptr_ok(asset).then(|| ((asset + ASSET_HASH) as *const u32).read_unaligned());
            (Some(id), hash)
        } else {
            (None, None)
        };
        Some(State {
            manager: true,
            stations: ((mgr + MGR_COUNT) as *const u32).read_unaligned(),
            tuned,
            sound_id,
            hash,
            on: ((mgr + MGR_ON) as *const u8).read_unaligned(),
            vehicle: rd64(mgr + MGR_VEHICLE),
            emitter: rd64(mgr + MGR_EMITTER),
        })
    }
}

/// Bytes of the manager read by [`snapshot`]: up to the PS5 "on" byte.
pub const SNAPSHOT_WORDS: usize = 0x1010 / 4;

/// The manager's first `0x1010` bytes as `u32` words (diagnostic diffing).
pub fn snapshot() -> Option<Vec<u32>> {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return None;
    }
    // SAFETY: as in `state`; the object reaches at least `+0x1008` (PS5 layout,
    // and `+0xF98` is read by the title itself on this build).
    unsafe {
        let mgr = ((base + RADIO_MGR) as *const u64).read_unaligned();
        if !ptr_ok(mgr) {
            return None;
        }
        Some((0..SNAPSHOT_WORDS).map(|i| ((mgr + 4 * i as u64) as *const u32).read_unaligned()).collect())
    }
}

/// Manager byte `+0xFF9`: 1 while the pause menu is open (observed in game:
/// `+0xFF8` went 0x1000000 -> 0x1000100 on each pause and back on resume,
/// while the seat read None).
const MGR_PAUSED: u64 = 0xFF9;

pub fn paused() -> bool {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return false;
    }
    // SAFETY: as in `state`.
    unsafe {
        let mgr = ((base + RADIO_MGR) as *const u64).read_unaligned();
        ptr_ok(mgr) && ((mgr + MGR_PAUSED) as *const u8).read_volatile() != 0
    }
}

/// The title's subtitle UI queue: global `[0x14ab83dc8]` (getter `0x1422d3360`).
/// Its three slots keep a line id at `+0x3C`/`+0x54`/`+0x6C`, non-zero while a
/// native subtitle is on screen (observed in game: 9 call lines, ids 2..10,
/// one slot at a time, matching the live-line counter of the logic manager).
const SUBS_QUEUE: usize = 0x0ab8_3dc8;
const SUBS_SLOT_IDS: [u64; 3] = [0x3C, 0x54, 0x6C];

/// A native subtitle (call, cutscene, mission dialogue) is visible right now.
/// `false` before install, on another build or before the queue exists.
pub fn native_subtitle() -> bool {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return false;
    }
    // SAFETY: `.bss` global of build 1.0.2.1, range-checked like the manager.
    unsafe {
        let queue = ((base + SUBS_QUEUE) as *const u64).read_unaligned();
        ptr_ok(queue)
            && SUBS_SLOT_IDS
                .iter()
                .any(|off| ((queue + off) as *const u32).read_volatile() != 0)
    }
}

/// Subtitle options of the game menu. `0x14035f150` does
/// `q = [[0x14aad3ce0]+8]; prefs = q->vtable[+0x48]()`, and that virtual
/// (`0x145073a10`, vtable `0x146194cc0`) is `lea rax, [rcx+0x848]`.
/// `0x145917cd0` reads `+0x360` subtitles (0 = off), `+0x364` background,
/// `+0x368` closed captions and byte `+0x370` speaker name.
const PREFS_ROOT: usize = 0x0aad_3ce0;
const PREFS_VTABLE: usize = 0x0619_4cc0;
const PREFS_IN_Q: u64 = 0x848;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubtitlePrefs {
    pub subtitles: i32,
    pub background: i32,
    pub captions: i32,
    pub speaker: u8,
    /// 1 small, 2 medium, 3 large (`+0x2F8`).
    pub size: i32,
}

/// `None` before install, on another build or if the object is not the
/// expected one (vtable check): callers then keep the mod's own defaults.
pub fn subtitle_prefs() -> Option<SubtitlePrefs> {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return None;
    }
    // SAFETY: globals of build 1.0.2.1; pointers range-checked and the
    // object identified by its vtable before any field is read.
    unsafe {
        let rd64 = |p: u64| (p as *const u64).read_unaligned();
        let p = rd64((base + PREFS_ROOT) as u64);
        if !ptr_ok(p) {
            return None;
        }
        let q = rd64(p + 8);
        if !ptr_ok(q) || rd64(q) != (base + PREFS_VTABLE) as u64 {
            return None;
        }
        let o = q + PREFS_IN_Q;
        let rd32 = |off: u64| ((o + off) as *const i32).read_volatile();
        Some(SubtitlePrefs {
            subtitles: rd32(0x360),
            background: rd32(0x364),
            captions: rd32(0x368),
            speaker: ((o + 0x370) as *const u8).read_volatile(),
            size: rd32(0x2F8),
        })
    }
}

/// Hex of prefs `+0x200..+0x400` for finding more options (size); "" if unreadable.
pub fn subtitle_prefs_raw() -> String {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 || subtitle_prefs().is_none() {
        return String::new();
    }
    // SAFETY: same object subtitle_prefs() just validated by vtable.
    unsafe {
        let rd64 = |p: u64| (p as *const u64).read_unaligned();
        let o = rd64(rd64((base + PREFS_ROOT) as u64) + 8) + PREFS_IN_Q + 0x200;
        (0..0x200).map(|i| format!("{:02x}", ((o + i) as *const u8).read_volatile())).collect()
    }
}

/// The player's radio: `(tuned station object, radio on)`. `None` before
/// install, on another build, or before the manager exists.
pub fn player() -> Option<(u64, bool)> {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return None;
    }
    // SAFETY: as in `state`.
    unsafe {
        let mgr = ((base + RADIO_MGR) as *const u64).read_unaligned();
        if !ptr_ok(mgr) {
            return None;
        }
        let tuned = ((mgr + MGR_TUNED) as *const u64).read_unaligned();
        let on = ((mgr + MGR_ON) as *const u8).read_unaligned() != 0;
        Some((tuned, on))
    }
}

/// The manager has no vehicle nor emitter: the radio, if on, plays through the
/// player's headphones on foot (observed in game: headphones on set `on=1` and
/// a tuned station with `vehicle=0 emitter=0`; taking them off cleared both;
/// leaving a car cleared the station while `vehicle` was still set).
pub fn no_vehicle() -> bool {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return false;
    }
    // SAFETY: as in `state`.
    unsafe {
        let mgr = ((base + RADIO_MGR) as *const u64).read_unaligned();
        // Only the emitter: after leaving a car `+0xF98` keeps the old vehicle
        // while the headphones play (observed in game 21-dic, emitter=0).
        ptr_ok(mgr) && ((mgr + MGR_EMITTER) as *const u64).read_unaligned() == 0
    }
}

/// Diagnostic capture, off unless `RADIO_SUBS_DUMP=<file>` is set,: appends raw memory of the radio
/// manager, the tuned station object and the objects it points to, next to
/// the bank/packet the APU is really decoding, to find the playback position
/// in the title's own memory (step 1 of the standalone .dll plan).
#[path = "radio_player/dump.rs"]
pub mod dump;


