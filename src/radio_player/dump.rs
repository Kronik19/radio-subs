//! Opt-in diagnostic capture, used to replay real sessions in tests.
use super::{BASE, MGR_ON, MGR_PAUSED, MGR_TUNED, RADIO_MGR, ptr_ok};
use std::collections::{HashMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::time::{Duration, Instant};

const PRE: Duration = Duration::from_secs(2);
const POST: Duration = Duration::from_secs(3);
const SLOW: Duration = Duration::from_millis(250);
const PACKET_IDLE: Duration = Duration::from_millis(1500);
const RING_CAP: usize = 101;
const QUEUE_CAP: usize = 512;
const UNKNOWN: u64 = u64::MAX;

#[derive(Clone, Copy)]
pub(crate) struct Packet {
    pub at: Instant,
    pub connection: u64,
    pub stream: u32,
    pub context: u64,
    pub sequence: u32,
    pub first_frame: u32,
    pub input: u64,
    pub input_offset: u64,
    pub len: u32,
    pub bank: u32,
    pub index: u32,
    pub acquired: bool,
    pub key: ([u8; 16], u64),
}

static SEND: std::sync::OnceLock<SyncSender<Packet>> = std::sync::OnceLock::new();
static DROPPED: AtomicU32 = AtomicU32::new(0);

pub(crate) fn sender() -> Option<SyncSender<Packet>> {
    SEND.get().cloned()
}

pub(crate) fn submit(sender: &SyncSender<Packet>, packet: Packet) {
    if matches!(sender.try_send(packet), Err(TrySendError::Full(_))) {
        DROPPED.fetch_add(1, Relaxed);
    }
}

#[derive(Clone, Copy)]
struct Source {
    bank: u32,
    index: u32,
    absolute: u64,
    relative: u64,
}

type Archive = HashMap<([u8; 16], u64), Option<Source>>;

// Verified uncompressed Xbox 1.0.2.1 audio.rpf ranges, including the first
// non-audio page. No stride assumption across non-audio/missing pages.
const BANKS: [(u32, u64, usize, u32); 2] = [
    (1242, 0x1d6f0c0c0, 5591, 33285),
    (1248, 0x1dafac0c0, 4434, 26390),
];

fn archive(path: &std::path::Path) -> io::Result<Archive> {
    let mut file = File::open(path)?;
    let mut map = Archive::new();
    for (bank, base, pages, expected) in BANKS {
        let mut bytes = vec![0; pages * 0x800];
        file.seek(SeekFrom::Start(base))?;
        file.read_exact(&mut bytes)?;
        index_bank(&mut map, &bytes, bank, base, expected)?;
    }
    Ok(map)
}

fn index_bank(
    map: &mut Archive,
    bytes: &[u8],
    bank: u32,
    base: u64,
    expected: u32,
) -> io::Result<()> {
    let mut index = 0;
    for (page, data) in bytes.chunks_exact(0x800).enumerate() {
        for (slot, frame) in data.chunks_exact(322).enumerate() {
            if !frame.starts_with(&[0x40, 0x01, 0xfc]) {
                break;
            }
            let payload = &frame[2..];
            let key = (payload[..16].try_into().unwrap(), fnv1a64(payload));
            let relative = (page * 0x800 + slot * 322 + 2) as u64;
            map.entry(key)
                .and_modify(|source| *source = None) // Cannot disambiguate identical packets.
                .or_insert(Some(Source {
                    bank,
                    index,
                    absolute: base + relative,
                    relative,
                }));
            index += 1;
        }
    }
    if index != expected {
        return Err(io::Error::other(format!(
            "AWC banco {bank}: {index} paquetes; se esperaban {expected}"
        )));
    }
    Ok(())
}

pub(crate) fn fnv1a64(packet: &[u8]) -> u64 {
    packet.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

fn read(at: u64, len: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0; len];
    let mut got = 0;
    // SAFETY: reads into our buffer; invalid or partially readable ranges fail.
    let ok = unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory(
            -1isize as _,
            at as *const _,
            buf.as_mut_ptr().cast(),
            len,
            &mut got,
        )
    };
    (ok != 0 && got == len).then_some(buf)
}

fn word(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

fn block(out: &mut Vec<u8>, tag: u8, at: u64, data: &[u8]) {
    out.push(tag);
    out.extend_from_slice(&at.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
}

#[derive(Clone, Copy, Default)]
struct State {
    manager: u64,
    station: u64,
    track: Option<u64>,
    on: bool,
    paused: bool,
}

fn roots(out: &mut Vec<u8>) -> State {
    let mut state = State::default();
    let base = BASE.load(std::sync::atomic::Ordering::Acquire);
    if base == 0 {
        return state;
    }
    let Some(mgr) = read((base + RADIO_MGR) as u64, 8)
        .map(|p| word(&p, 0))
        .filter(|&p| ptr_ok(p))
    else {
        return state;
    };
    let Some(m) = root(out, mgr, 1, 9, 0x1100) else {
        return state;
    };
    state.manager = mgr;
    state.station = word(&m, MGR_TUNED as usize);
    state.on = m[MGR_ON as usize] != 0;
    state.paused = m[MGR_PAUSED as usize] != 0;
    if ptr_ok(state.station) {
        state.track = root(out, state.station, 2, 10, 0x1000)
            .map(|s| word(&s, 0x20))
            .or_else(|| read(state.station + 0x20, 8).map(|q| word(&q, 0)));
    } else if state.station == 0 {
        state.track = Some(0);
    }
    state
}

fn root(out: &mut Vec<u8>, at: u64, tag: u8, tail_tag: u8, head: usize) -> Option<Vec<u8>> {
    let bytes = read(at, 0x2000).or_else(|| read(at, head))?;
    block(out, tag, at, &bytes[..head]);
    if bytes.len() > head {
        block(out, tail_tag, at, &bytes[head..]);
    }
    Some(bytes)
}

// T6 is keyed by the parent address. Every emitted edge describes a readable
// node, a failed read, a duplicate, or a candidate omitted by the read budget.
fn edge(
    out: &mut Vec<u8>,
    parent: u64,
    target: u64,
    slot: usize,
    depth: u8,
    status: u8,
    size: usize,
) {
    let mut data = [0; 20];
    data[..8].copy_from_slice(&target.to_le_bytes());
    data[8..12].copy_from_slice(&(slot as u32).to_le_bytes());
    data[12..16].copy_from_slice(&(size as u32).to_le_bytes());
    data[16] = depth;
    data[17] = status;
    block(out, 6, parent, &data);
}

fn graph(out: &mut Vec<u8>, state: State, outgoing: u64) -> bool {
    let mut seen = HashMap::from([(state.manager, 0), (state.station, 0)]);
    let mut level = Vec::new();
    let mut flags = false;
    for (tag, p) in [(4, state.track.unwrap_or(0)), (11, outgoing)] {
        if !ptr_ok(p) || seen.contains_key(&p) {
            continue;
        }
        if let Some(t) = read(p, 0x800) {
            block(out, tag, p, &t);
            seen.insert(p, t.len());
            level.push((p, t));
        }
    }
    if let Some(p) = state.track.filter(|_| ptr_ok(state.station)) {
        let size = seen.get(&p).copied().unwrap_or(0);
        edge(out, state.station, p, 0x20, 0, u8::from(size == 0), size);
    }
    for depth in 1..=3 {
        let mut next = Vec::new();
        let mut attempts = 0;
        let mut edges = 0;
        // Round-robin by slot so one parent cannot consume the entire level.
        // At the first level, explicitly prioritize the known +0x2F8 slot.
        let slots = (depth == 1)
            .then_some(0x2f8)
            .into_iter()
            .chain((0..0x800).step_by(8).filter(|&s| depth != 1 || s != 0x2f8));
        'slots: for slot in slots {
            for (p, bytes) in &level {
                if slot + 8 > bytes.len() {
                    continue;
                }
                let q = word(bytes, slot);
                let canonical = (0x1_0000..1u64 << 47).contains(&q);
                if !canonical || (!ptr_ok(q) && (depth != 1 || slot != 0x2f8)) {
                    continue;
                }
                if edges == 128 {
                    flags = true;
                    break 'slots;
                }
                edges += 1;
                if let Some(&size) = seen.get(&q) {
                    edge(out, *p, q, slot, depth, 2, size);
                    continue;
                }
                if attempts == 32 {
                    flags = true;
                    edge(out, *p, q, slot, depth, 3, 0);
                    continue;
                }
                attempts += 1;
                let bytes =
                    if depth < 3 { read(q, 0x800) } else { None }.or_else(|| read(q, 0x400));
                let size = bytes.as_ref().map_or(0, Vec::len);
                seen.insert(q, size);
                edge(out, *p, q, slot, depth, u8::from(size == 0), size);
                if let Some(bytes) = bytes {
                    if depth == 1 {
                        block(out, 5, q, &bytes[..0x400]);
                        if bytes.len() > 0x400 {
                            block(out, 7, q + 0x400, &bytes[0x400..]);
                        }
                    } else {
                        block(out, 7, q, &bytes);
                    }
                    next.push((q, bytes));
                }
            }
        }
        level = next;
    }
    flags
}

struct Sample {
    at: Instant,
    bytes: Vec<u8>,
    sparse: bool,
}

pub(crate) struct Probe {
    file: File,
    rx: Receiver<Packet>,
    archive: Archive,
    t0: Instant,
    ring: VecDeque<Sample>,
    sparse_at: Option<Instant>,
    hot_until: Option<Instant>,
    previous: Option<State>,
    outgoing: Option<(u64, Instant)>,
    bank: u32,
    streams: HashMap<(u64, u32), (u32, Instant)>,
}

impl Probe {
    pub(crate) fn open() -> Option<Self> {
        let path = std::env::var_os("RADIO_SUBS_DUMP")?;
        let file = match OpenOptions::new().create_new(true).write(true).open(&path) {
            Ok(file) => file,
            Err(error) => {
                tracing::warn!(?path, %error, "radio dump: se necesita un archivo nuevo");
                return None;
            }
        };
        let (tx, rx) = mpsc::sync_channel(QUEUE_CAP);
        SEND.set(tx).ok()?;
        Some(Self {
            file,
            rx,
            archive: Archive::new(),
            t0: Instant::now(),
            ring: VecDeque::with_capacity(RING_CAP),
            sparse_at: None,
            hot_until: None,
            previous: None,
            outgoing: None,
            bank: 0,
            streams: HashMap::new(),
        })
    }

    pub(crate) fn load_archive(&mut self) {
        let path = std::env::var_os("RADIO_SUBS_DUMP_AUDIO_RPF")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("LARP_GAME_DIR")
                    .map(|dir| std::path::PathBuf::from(dir).join("audio.rpf"))
            });
        let Some(path) = path else {
            tracing::warn!(
                "radio dump: falta RADIO_SUBS_DUMP_AUDIO_RPF o LARP_GAME_DIR; sin offsets AWC"
            );
            return;
        };
        match archive(&path) {
            Ok(index) => self.archive = index,
            Err(error) => tracing::warn!(?path, %error, "radio dump: sin offsets AWC"),
        }
    }

    fn ticks(&self, at: Instant) -> u64 {
        at.saturating_duration_since(self.t0).as_nanos() as u64
    }

    pub(crate) fn sample(&mut self, now: Instant, bank: u32, index: u32) -> io::Result<()> {
        let mut bytes = b"RSD1".to_vec();
        let ticks = self.ticks(now);
        bytes.extend_from_slice(&(ticks / 1_000_000).to_le_bytes());
        bytes.extend_from_slice(&bank.to_le_bytes());
        bytes.extend_from_slice(&index.to_le_bytes());
        bytes.push(0);
        let state = roots(&mut bytes);
        bytes[20] = u8::from(state.paused);
        let mut events = 0u32;
        if state.manager != 0 {
            if let Some(prev) = self.previous {
                if state.station != prev.station
                    || state.track.is_some_and(|track| prev.track != Some(track))
                {
                    events |= 1;
                    if let Some(p) = prev.track.filter(|&p| ptr_ok(p) && Some(p) != state.track) {
                        self.outgoing = Some((p, now));
                    }
                }
                if state.paused != prev.paused {
                    events |= 8;
                }
                if state.on != prev.on {
                    events |= 16;
                }
            }
            self.previous = Some(State {
                track: state.track.or(self.previous.and_then(|s| s.track)),
                ..state
            });
        }
        if self.bank != bank {
            events |= 2;
            self.bank = bank;
        }
        let outgoing = self
            .outgoing
            .filter(|&(p, at)| Some(p) != state.track && now.saturating_duration_since(at) <= POST)
            .map_or(0, |(p, _)| p);
        self.streams
            .retain(|_, (_, at)| now.saturating_duration_since(*at) <= PACKET_IDLE);
        // Bound each poll even when producers are faster than the consumer.
        for _ in 0..QUEUE_CAP {
            let Ok(p) = self.rx.try_recv() else { break };
            let src = (p.len == 320)
                .then(|| self.archive.get(&p.key).copied().flatten())
                .flatten();
            let observed_bank = src.map_or(p.bank, |s| s.bank);
            let first = observed_bank != 0
                && self
                    .streams
                    .insert((p.connection, p.stream), (observed_bank, p.at))
                    .is_none_or(|(bank, at)| {
                        bank != observed_bank || p.at.saturating_duration_since(at) > PACKET_IDLE
                    });
            if first || p.acquired {
                events |= 4;
            }
            if observed_bank != 0 || p.acquired {
                self.packet_block(&mut bytes, p, src, first);
            }
        }
        if graph(&mut bytes, state, outgoing) {
            events |= 32;
        }
        let mut meta = Vec::with_capacity(36);
        meta.extend_from_slice(&ticks.to_le_bytes());
        meta.extend_from_slice(&1_000_000_000u64.to_le_bytes());
        meta.extend_from_slice(&events.to_le_bytes());
        meta.extend_from_slice(&DROPPED.swap(0, Relaxed).to_le_bytes());
        meta.extend_from_slice(&state.track.unwrap_or(UNKNOWN).to_le_bytes());
        block(&mut bytes, 8, state.station, &meta);
        bytes.extend_from_slice(b"END!");

        let trigger = events & 31 != 0;
        if trigger {
            self.hot_until = Some(now + POST);
        }
        while self
            .ring
            .front()
            .is_some_and(|s| now.saturating_duration_since(s.at) > PRE)
            || self.ring.len() == RING_CAP
        {
            let old = self.ring.pop_front().unwrap();
            if old.sparse {
                self.file.write_all(&old.bytes)?;
            }
        }
        if self.hot_until.is_some_and(|until| now <= until) {
            for sample in self.ring.drain(..) {
                self.file.write_all(&sample.bytes)?;
            }
            return self.file.write_all(&bytes);
        }
        let sparse = self
            .sparse_at
            .is_none_or(|at| now.saturating_duration_since(at) >= SLOW);
        if sparse {
            self.sparse_at = Some(now);
        }
        self.ring.push_back(Sample {
            at: now,
            bytes,
            sparse,
        });
        Ok(())
    }

    fn packet_block(&self, out: &mut Vec<u8>, p: Packet, src: Option<Source>, first: bool) {
        let mut data = Vec::with_capacity(97);
        data.extend_from_slice(&self.ticks(p.at).to_le_bytes());
        data.extend_from_slice(&p.connection.to_le_bytes());
        data.extend_from_slice(&p.context.to_le_bytes());
        for field in [
            p.stream,
            p.sequence,
            p.first_frame,
            p.len,
            p.bank,
            p.index,
            src.map_or(0, |s| s.bank),
            src.map_or(u32::MAX, |s| s.index),
        ] {
            data.extend_from_slice(&field.to_le_bytes());
        }
        for field in [
            p.input_offset,
            src.map_or(UNKNOWN, |s| s.absolute),
            src.map_or(UNKNOWN, |s| s.relative),
        ] {
            data.extend_from_slice(&field.to_le_bytes());
        }
        data.extend_from_slice(&p.key.0);
        data.push(u8::from(first) | (u8::from(p.acquired) << 1));
        block(out, 12, p.input, &data);
    }
}

#[cfg(test)]
#[path = "dump_tests.rs"]
mod tests;
