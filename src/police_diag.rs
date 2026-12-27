//! XApu police radio recognition and subtitles.
//!
//! The worker recognises police radio clips from consecutive packet fingerprints
//! and, when the `policía` toggle is on, resolves each clip's text and drives
//! the secondary subtitle line. Clips from large banks (below `UNIT_BANK_MIN`)
//! are labelled `CENTRALITA`; unit replies (bank >= `UNIT_BANK_MIN`) are
//! labelled `POLICÍA`. With `RADIO_SUBS_POLICE_DIAG=1` it additionally logs
//! the same XApu telemetry it always did; the subtitle path is independent of
//! that variable.
mod display;
mod index;
mod text;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::apu::{CommandId, Process};
use crate::{menu, overlay};
use display::{Action, PoliceDisplay};
use index::{Candidate, Hit, Index, Match};
use text::TextIndex;

const INTERVAL: Duration = Duration::from_secs(5);
const MAX_PAIR_GAP: Duration = Duration::from_secs(2);
const QUEUE_SIZE: usize = 8192;
const MAX_STREAM_KEYS: usize = 16_384;
const IDLE_POLL: Duration = Duration::from_millis(250);
const SHOWN_POLL: Duration = Duration::from_millis(50);
const PACKET_MS: u32 = 20;
/// Catalog packet position of slots 0..3 (see generar_huellas.py).
const SLOT_PACKET: [u32; 4] = [0, 1, 12, 13];
/// A hash appearing on more clips than this is shared silence/static, not a vote.
const MAX_SHARED_CLIPS: usize = 4;
const MAX_VOTE_ENTRIES: usize = 16;
const AMBIGUOUS_LOG_INTERVAL: Duration = Duration::from_secs(60);
const HIT_SAMPLE_LIMIT: usize = 8;
const UNIT_HIT_SAMPLE_LIMIT: usize = 8;
/// Catalog banks below this index hold centralita clips; from here on, unit
/// replies (the `police_radio` short banks 512..=1040). Diagnostic only.
const UNIT_BANK_MIN: u32 = 512;
static SENDER: OnceLock<SyncSender<Event>> = OnceLock::new();
static DROPPED: AtomicU64 = AtomicU64::new(0);

type Stream = (usize, u32); // XApu connection and per-connection stream.
type Labels = HashMap<(u64, u32), String>;

#[derive(Clone, Copy)]
struct Packet {
    hash: u64,
    epoch: u64,
    at: SystemTime,
    toc: u8,
    context: u64,
    sequence: u32,
    first_frame: u32,
    frame_count: u32,
}

enum Event {
    Packet(Stream, Packet),
    Reset(Stream),
}

fn diag_enabled() -> bool {
    std::env::var_os("RADIO_SUBS_POLICE_DIAG").is_some_and(|v| v == "1")
}

/// Diagnostic split used to tell whether unit replies reach XApu at all.
fn is_unit_bank(bank: u32) -> bool {
    bank >= UNIT_BANK_MIN
}

/// Speaker label for a clip from its catalog bank: large banks are the
/// centralita and the small unit banks are officers on the street/helicopter.
fn speaker_for_bank(bank: u32) -> &'static str {
    if is_unit_bank(bank) { "POLICÍA" } else { "CENTRALITA" }
}

pub(crate) fn start() -> bool {
    let diag = diag_enabled();
    let police = menu::POLICE.load(Relaxed);
    if !diag && !police {
        return false;
    }
    let Some(dir) =
        crate::module_path().and_then(|path| path.parent().map(|dir| dir.join("radio-subs")))
    else {
        return false;
    };
    let path = dir.join("policia-huellas.bin");
    let index = match Index::read(&path) {
        Ok(i) => Some(i),
        Err(err) => {
            tracing::warn!(%err, path = %path.display(), "police_diag: index unavailable; TOC telemetry only");
            None
        }
    };
    let labels = labels(&dir.join("policia-textos.tsv"));
    let (tx, rx) = mpsc::sync_channel(QUEUE_SIZE);
    let index_stats = index.as_ref().map(Index::stats);
    let texts_path = dir.join("policia-textos.bin");
    match std::thread::Builder::new()
        .name("radio-subs-police".into())
        .spawn(move || worker(rx, index, labels, texts_path, diag, police))
    {
        Ok(_) => {
            let _ = SENDER.set(tx);
            tracing::info!(
                ?index_stats,
                queue_size = QUEUE_SIZE,
                "police_diag: enabled (banks, clips, fingerprints)"
            );
            true
        }
        Err(err) => {
            tracing::warn!(%err, "police_diag: worker not started");
            false
        }
    }
}

fn labels(path: &Path) -> Labels {
    const MAX_TEXTS: u64 = 256 * 1024;
    let Ok(file) = std::fs::File::open(path) else {
        return Labels::new();
    };
    let mut raw = String::new();
    if file.take(MAX_TEXTS + 1).read_to_string(&mut raw).is_err() || raw.len() as u64 > MAX_TEXTS {
        tracing::warn!("police_diag: optional text file invalid or too large");
        return Labels::new();
    }
    raw.lines()
        .filter_map(|line| {
            let mut cols = line.splitn(3, '\t');
            let off = u64::from_str_radix(cols.next()?.strip_prefix("0x")?, 16).ok()?;
            let ordinal = cols.next()?.parse().ok()?;
            Some(((off, ordinal), cols.next()?.to_owned()))
        })
        .collect()
}

fn load_texts(path: &Path) -> Option<TextIndex> {
    match TextIndex::read(path) {
        Ok(texts) => {
            let (banks, entries) = texts.stats();
            tracing::info!(banks, entries, path = %path.display(), "police_diag: textos de centralita cargados");
            Some(texts)
        }
        Err(err) => {
            tracing::warn!(%err, path = %path.display(), "police_diag: sin textos de centralita; no hay subtítulos de policía");
            None
        }
    }
}

fn offer(event: Event) {
    if let Some(tx) = SENDER.get()
        && let Err(TrySendError::Full(_)) = tx.try_send(event)
    {
        DROPPED.fetch_add(1, Relaxed);
    }
}

/// The producer hashes the borrowed XApu payload in place, queues only a fixed-size
/// record, and never waits or allocates. The worker never dereferences XApu buffers.
pub(crate) fn packet(handle: usize, cmd: &Process, payload: &[u8]) {
    let at = SystemTime::now();
    let id = cmd.id;
    let hash = crate::radio::fnv1a64(payload);
    offer(Event::Packet(
        (handle, id.stream),
        Packet {
            hash,
            epoch: DROPPED.load(Relaxed),
            at,
            toc: payload[0],
            context: id.context,
            sequence: id.sequence,
            first_frame: cmd.first_frame,
            frame_count: cmd.frame_count,
        },
    ));
}

pub(crate) fn reset(handle: usize, id: CommandId) {
    offer(Event::Reset((handle, id.stream)));
}

#[derive(Clone, Copy)]
struct VoteEntry {
    bank: u32,
    ordinal: u32,
    mask: u8,
    votes: u8,
    last_slot: u8,
    last_at: SystemTime,
    published: bool,
}

impl VoteEntry {
    fn new(bank: u32, ordinal: u32, slot: u8, at: SystemTime) -> Self {
        Self {
            bank,
            ordinal,
            mask: 1 << slot,
            votes: 1,
            last_slot: slot,
            last_at: at,
            published: false,
        }
    }

    fn ready(&self) -> bool {
        // Two adjacent sampled slots (0→1 or 2→3), or three coherent hits.
        let adjacent = (self.mask & 0b0011) == 0b0011 || (self.mask & 0b1100) == 0b1100;
        self.votes >= 2 && (adjacent || self.votes >= 3)
    }
}

#[derive(Default)]
struct Track {
    previous: Option<Packet>,
    packets: u64,
    start: Option<(u32, u32, u64)>,
    votes: Vec<VoteEntry>,
    prev_shared: bool,
}

impl Track {
    fn advance(&mut self, packet: &Packet) -> Option<u64> {
        self.packets += 1;
        let prev = self.previous.replace(*packet);
        if let Some(prev) = prev
            && prev.epoch == packet.epoch
            && packet
                .at
                .duration_since(prev.at)
                .is_ok_and(|d| d <= MAX_PAIR_GAP)
        {
            Some(prev.hash)
        } else {
            self.start = None;
            None
        }
    }

    fn should_log(&mut self, bank: u32, ordinal: u32, anchor: bool) -> bool {
        if anchor {
            self.start != self.packets.checked_sub(12).map(|pos| (bank, ordinal, pos))
                || self.start.is_none()
        } else {
            self.start = Some((bank, ordinal, self.packets));
            true
        }
    }

    fn clear_votes(&mut self) {
        self.votes.clear();
        self.prev_shared = false;
    }

    fn prune_votes(&mut self, now: SystemTime) {
        self.votes.retain(|v| {
            now.duration_since(v.last_at)
                .is_ok_and(|d| d <= MAX_PAIR_GAP)
        });
    }

    /// Record the indexed hits of one packet. A hit whose hash maps to several
    /// slots of the same clip cannot order them, so that clip is skipped.
    fn feed(&mut self, hits: &[Hit], shared: bool, now: SystemTime) {
        if shared {
            return;
        }
        for (i, hit) in hits.iter().enumerate() {
            let slot = hit.slot.min(3);
            let ambiguous_slot = hits.iter().enumerate().any(|(j, other)| {
                j != i
                    && other.bank == hit.bank
                    && other.ordinal == hit.ordinal
                    && other.slot.min(3) != slot
            });
            if ambiguous_slot {
                continue;
            }
            if let Some(e) = self
                .votes
                .iter_mut()
                .find(|e| e.bank == hit.bank && e.ordinal == hit.ordinal)
            {
                if slot == e.last_slot {
                    e.last_at = now;
                } else if slot > e.last_slot {
                    e.mask |= 1 << slot;
                    e.votes = e.votes.saturating_add(1);
                    e.last_slot = slot;
                    e.last_at = now;
                } else {
                    *e = VoteEntry::new(hit.bank, hit.ordinal, slot, now);
                }
            } else {
                if self.votes.len() >= MAX_VOTE_ENTRIES {
                    let oldest = self
                        .votes
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, e)| e.last_at)
                        .map(|(i, _)| i);
                    if let Some(i) = oldest {
                        self.votes.swap_remove(i);
                    }
                }
                self.votes
                    .push(VoteEntry::new(hit.bank, hit.ordinal, slot, now));
            }
        }
    }

    /// Mark the coherent candidates touched by this packet as accepted.
    fn take_accepted(&mut self, hits: &[Hit]) -> Vec<(u32, u32, u8)> {
        let mut out = Vec::new();
        for hit in hits {
            if let Some(e) = self
                .votes
                .iter_mut()
                .find(|e| e.bank == hit.bank && e.ordinal == hit.ordinal)
                && !e.published
                && e.ready()
            {
                e.published = true;
                if !out
                    .iter()
                    .any(|&(b, o, _)| b == e.bank && o == e.ordinal)
                {
                    out.push((e.bank, e.ordinal, e.last_slot));
                }
            }
        }
        out
    }

    fn mark_published(&mut self, bank: u32, ordinal: u32, now: SystemTime) {
        if let Some(e) = self
            .votes
            .iter_mut()
            .find(|e| e.bank == bank && e.ordinal == ordinal)
        {
            e.published = true;
            e.last_at = now;
        }
    }
}

fn is_shared(hits: &[Hit]) -> bool {
    if hits.len() > MAX_SHARED_CLIPS * 2 {
        return true;
    }
    let mut clips = 0;
    for (i, hit) in hits.iter().enumerate() {
        if !hits[..i]
            .iter()
            .any(|p| p.bank == hit.bank && p.ordinal == hit.ordinal)
        {
            clips += 1;
            if clips > MAX_SHARED_CLIPS {
                return true;
            }
        }
    }
    false
}

fn remaining_ms(dur_ms: u32, slot: u8) -> u32 {
    let packet = SLOT_PACKET.get(usize::from(slot)).copied().unwrap_or(0);
    dur_ms.saturating_sub(packet * PACKET_MS)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Pair,
    Vote,
}

#[derive(Debug, PartialEq, Eq)]
enum Recognized {
    Unique {
        bank: u32,
        ordinal: u32,
        anchor: bool,
        slot: u8,
        origin: Origin,
        boundary: bool,
    },
    Ambiguous {
        candidates: Vec<Candidate>,
        anchor: bool,
        slot: u8,
        origin: Origin,
    },
}

struct Feed {
    contiguous: bool,
    hits: Vec<Hit>,
    shared: bool,
    recognized: Option<Recognized>,
}

#[derive(Default)]
struct ClipMatcher {
    tracks: HashMap<Stream, Track>,
}

impl ClipMatcher {
    fn observe(&mut self, stream: Stream, p: Packet, index: &Index) -> Option<Feed> {
        if self.tracks.len() == MAX_STREAM_KEYS && !self.tracks.contains_key(&stream) {
            return None;
        }
        let hits = index.hits(p.hash);
        let shared = is_shared(&hits);
        let track = self.tracks.entry(stream).or_default();
        track.prune_votes(p.at);
        let Some(prev_hash) = track.advance(&p) else {
            track.clear_votes();
            track.feed(&hits, shared, p.at);
            track.prev_shared = shared;
            return Some(Feed {
                contiguous: false,
                hits,
                shared,
                recognized: None,
            });
        };
        let prev_shared = track.prev_shared;
        track.feed(&hits, shared, p.at);
        track.prev_shared = shared;
        let mut recognized = None;
        // Shared silence hashes cannot identify a clip on TOC 0xf8 streams.
        let skip_shared = p.toc == 0xf8 && (shared || prev_shared);
        if !skip_shared {
            match index.pair(prev_hash, p.hash) {
                Match::Unique {
                    bank,
                    ordinal,
                    anchor,
                } => {
                    let slot = if anchor { 3 } else { 1 };
                    let boundary = track.should_log(bank, ordinal, anchor);
                    track.mark_published(bank, ordinal, p.at);
                    recognized = Some(Recognized::Unique {
                        bank,
                        ordinal,
                        anchor,
                        slot,
                        origin: Origin::Pair,
                        boundary,
                    });
                }
                Match::Ambiguous => {
                    let candidates = index.candidates(prev_hash, p.hash);
                    let anchor = candidates.first().is_some_and(|c| c.anchor);
                    let slot = if anchor { 3 } else { 1 };
                    for c in &candidates {
                        track.mark_published(c.bank, c.ordinal, p.at);
                    }
                    recognized = Some(Recognized::Ambiguous {
                        candidates,
                        anchor,
                        slot,
                        origin: Origin::Pair,
                    });
                }
                Match::None => {
                    if p.toc == 0xf8 && !shared && !prev_shared {
                        let accepted = track.take_accepted(&hits);
                        if accepted.len() == 1 {
                            let (bank, ordinal, slot) = accepted[0];
                            let anchor = slot >= 2;
                            let boundary = track.should_log(bank, ordinal, anchor);
                            recognized = Some(Recognized::Unique {
                                bank,
                                ordinal,
                                anchor,
                                slot,
                                origin: Origin::Vote,
                                boundary,
                            });
                        } else if accepted.len() > 1 {
                            let slot = accepted[0].2;
                            let anchor = slot >= 2;
                            let candidates = accepted
                                .into_iter()
                                .map(|(bank, ordinal, slot)| Candidate {
                                    bank,
                                    ordinal,
                                    anchor: slot >= 2,
                                })
                                .collect();
                            recognized = Some(Recognized::Ambiguous {
                                candidates,
                                anchor,
                                slot,
                                origin: Origin::Vote,
                            });
                        }
                    }
                }
            }
        }
        Some(Feed {
            contiguous: true,
            hits,
            shared,
            recognized,
        })
    }

    fn boundary(&mut self, stream: Stream, bank: u32, ordinal: u32, anchor: bool) -> bool {
        self.tracks
            .get_mut(&stream)
            .is_some_and(|t| t.should_log(bank, ordinal, anchor))
    }

    fn release(&mut self, stream: Stream) {
        self.tracks.remove(&stream);
    }

    fn prune_dead(&mut self, wall: SystemTime) {
        self.tracks.retain(|_, t| {
            t.previous
                .is_some_and(|p| wall.duration_since(p.at).is_ok_and(|d| d <= MAX_PAIR_GAP))
        });
    }
}

/// Resolve an ambiguous fingerprint from the candidate clips: only when every
/// candidate has a non-empty text in the chosen language and all agree is it
/// safe to show something; the first candidate provides the identity/duration.
fn agreed_text<'a>(
    candidates: &[Candidate],
    mut text: impl FnMut(&Candidate) -> Option<&'a str>,
) -> Option<(&'a str, Candidate)> {
    let mut chosen: Option<(&'a str, Candidate)> = None;
    if candidates.is_empty() {
        return None;
    }
    for candidate in candidates {
        let Some(found) = text(candidate) else {
            return None;
        };
        match chosen {
            None => chosen = Some((found, *candidate)),
            Some((previous, _)) if previous == found => {}
            Some(_) => return None,
        }
    }
    chosen
}

fn publish_clip(
    display: &mut PoliceDisplay,
    stream: Stream,
    texts: &TextIndex,
    bank: u32,
    ordinal: u32,
    slot: u8,
    text: &str,
) {
    let min_ms = u32::from(menu::MINIMUM.load(Relaxed));
    let dur_ms = texts.lookup(bank, ordinal).map_or(0, |e| e.dur_ms);
    // Show from the matched packet on: subtract the packets already played
    // (slot 0/1/2/3 = packet 0/1/12/13, 20 ms each). display.adds the 400 ms margin.
    let remaining = remaining_ms(dur_ms, slot);
    let native = crate::radio::yields_to_native(
        menu::YieldMode::load(&menu::YIELD_POLICE) == menu::YieldMode::Hide,
        crate::radio::native_subtitle_active(),
        crate::radio::game_subtitles_off(),
    );
    match display.clip(
        stream,
        speaker_for_bank(bank),
        Some(text),
        remaining,
        min_ms,
        Instant::now(),
        native,
    ) {
        Action::Publish(lines) => overlay::set_secondary(lines),
        Action::Clear => overlay::set_secondary(Vec::new()),
        Action::None => {}
    }
}

fn worker(
    rx: Receiver<Event>,
    index: Option<Index>,
    labels: Labels,
    texts_path: PathBuf,
    diag: bool,
    police_on: bool,
) {
    let mut matcher = ClipMatcher::default();
    let mut channels: HashMap<Stream, u8> = HashMap::new();
    let mut tocs = [0u64; 256];
    let mut deadline = Instant::now() + INTERVAL;
    let mut total_dropped = 0;
    let (mut matches, mut ambiguous, mut capped, mut hits) = (0u64, 0u64, 0u64, 0u64);
    let mut hit_slots = [0u64; 4];
    let mut shared_hits = 0u64;
    let mut vote_matches = 0u64;
    let mut hit_samples = 0usize;
    let mut unit_hits = 0u64;
    let mut unit_hit_samples = 0usize;
    let mut last_ambiguous_log: Option<(Instant, Vec<(u32, u32)>)> = None;
    let mut texts = police_on.then(|| load_texts(&texts_path)).flatten();
    let mut wanted_seen = police_on;
    let mut display = PoliceDisplay::default();
    let mut english = menu::ENGLISH.load(Relaxed);
    loop {
        let now = Instant::now();
        if diag && now >= deadline {
            let mono_streams = channels.values().filter(|&&c| c & 1 != 0).count();
            let stereo_streams = channels.values().filter(|&&c| c & 2 != 0).count();
            let mixed_streams = channels.values().filter(|&&c| c == 3).count();
            let seen = tocs
                .iter()
                .enumerate()
                .filter(|&(_, &n)| n != 0)
                .map(|(toc, n)| format!("{toc:02x}:{n}"))
                .collect::<Vec<_>>()
                .join(",");
            let slots = format!(
                "0:{},1:{},2:{},3:{}",
                hit_slots[0], hit_slots[1], hit_slots[2], hit_slots[3]
            );
            let dropped = DROPPED.load(Relaxed);
            tracing::info!(tocs = %seen, mono_streams, stereo_streams, mixed_streams, matches, ambiguous,
                hits, unit_hits, hit_slots = %slots, shared_hits, vote_matches,
                dropped = dropped - total_dropped, capped, "police_diag: XApu 5s");
            total_dropped = dropped;
            (matches, ambiguous, capped, hits) = (0, 0, 0, 0);
            unit_hits = 0;
            hit_slots = [0; 4];
            shared_hits = 0;
            vote_matches = 0;
            hit_samples = 0;
            unit_hit_samples = 0;
            tocs.fill(0);
            channels.clear();
            matcher.prune_dead(SystemTime::now());
            deadline = now + INTERVAL;
        }
        // Police subtitle housekeeping (toggle, language, pause, expiry).
        let wanted = menu::POLICE.load(Relaxed);
        let wanted_english = menu::ENGLISH.load(Relaxed);
        if wanted_english != english {
            english = wanted_english;
            display = PoliceDisplay::default();
            overlay::set_secondary(Vec::new());
        }
        if wanted && !wanted_seen {
            wanted_seen = true;
            if texts.is_none() {
                texts = load_texts(&texts_path);
            }
        } else if !wanted {
            wanted_seen = false;
        }
        let paused = crate::radio_player::paused();
        let native = crate::radio::yields_to_native(
            menu::YieldMode::load(&menu::YIELD_POLICE) == menu::YieldMode::Hide,
            crate::radio::native_subtitle_active(),
            crate::radio::game_subtitles_off(),
        );
        match display.tick(now, wanted, paused, native) {
            Action::Publish(lines) => overlay::set_secondary(lines),
            Action::Clear => overlay::set_secondary(Vec::new()),
            Action::None => {}
        }
        let poll = if display.tracking() { SHOWN_POLL } else { IDLE_POLL };
        let wait = if diag {
            deadline.saturating_duration_since(now).min(poll)
        } else {
            poll
        };
        match rx.recv_timeout(wait) {
            Ok(Event::Packet(stream, p)) => {
                tocs[p.toc as usize] += 1;
                if channels.len() < MAX_STREAM_KEYS || channels.contains_key(&stream) {
                    *channels.entry(stream).or_default() |= if p.toc & 4 == 0 { 1 } else { 2 };
                } else {
                    capped += 1;
                }
                let Some(index) = &index else { continue };
                let Some(feed) = matcher.observe(stream, p, index) else {
                    capped += 1;
                    continue;
                };
                if diag && !feed.hits.is_empty() {
                    hits += 1;
                    if feed.shared {
                        shared_hits += 1;
                    }
                    for hit in &feed.hits {
                        hit_slots[usize::from(hit.slot).min(3)] += 1;
                    }
                    if let Some(unit_hit) = feed.hits.iter().find(|hit| is_unit_bank(hit.bank)) {
                        unit_hits += 1;
                        if unit_hit_samples < UNIT_HIT_SAMPLE_LIMIT {
                            unit_hit_samples += 1;
                            tracing::info!(
                                bank = unit_hit.bank,
                                ordinal = unit_hit.ordinal,
                                slot = unit_hit.slot,
                                rows = feed.hits.len(),
                                shared = feed.shared,
                                toc = format_args!("{:#x}", p.toc),
                                packets = p.sequence,
                                "police_diag: XApu unit hit"
                            );
                        }
                    }
                    if hit_samples < HIT_SAMPLE_LIMIT {
                        hit_samples += 1;
                        let hit = feed.hits[0];
                        let matched = match &feed.recognized {
                            None => "none",
                            Some(Recognized::Unique { origin, .. }) => match origin {
                                Origin::Pair => "unique_pair",
                                Origin::Vote => "unique_vote",
                            },
                            Some(Recognized::Ambiguous { origin, .. }) => match origin {
                                Origin::Pair => "ambiguous_pair",
                                Origin::Vote => "ambiguous_vote",
                            },
                        };
                        tracing::info!(
                            bank = hit.bank,
                            ordinal = hit.ordinal,
                            slot = hit.slot,
                            rows = feed.hits.len(),
                            shared = feed.shared,
                            toc = format_args!("{:#x}", p.toc),
                            packets = p.sequence,
                            matched,
                            "police_diag: XApu hit"
                        );
                    }
                }
                if !feed.contiguous {
                    display.release(stream);
                    continue;
                }
                // Any contiguous packet of this stream means its clip is still
                // playing: keep the line up (plus the reading margin after the
                // last packet) even when the catalog duration was short.
                display.touch(stream, Instant::now());
                let Some(recognized) = feed.recognized else {
                    continue;
                };
                match recognized {
                    Recognized::Unique {
                        bank,
                        ordinal,
                        anchor,
                        slot,
                        origin,
                        boundary,
                    } => {
                        if !boundary {
                            continue;
                        }
                        if diag {
                            matches += 1;
                            if origin == Origin::Vote {
                                vote_matches += 1;
                            }
                            let offset = index.offset(bank);
                            let text_en = labels.get(&(offset, ordinal));
                            let radio = crate::radio_player::state();
                            let seat = crate::vehicle::seat();
                            let packet_unix_ms = p
                                .at
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_millis() as u64;
                            let snapshot_lag_ms = SystemTime::now()
                                .duration_since(p.at)
                                .unwrap_or_default()
                                .as_millis() as u64;
                            tracing::info!(
                                packet_unix_ms,
                                snapshot_lag_ms,
                                bank,
                                awc = format_args!("{offset:#x}"),
                                ordinal,
                                handle = format_args!("{:#x}", stream.0),
                                stream = stream.1,
                                context = format_args!("{:#x}", p.context),
                                sequence = p.sequence,
                                first_frame = p.first_frame,
                                frame_count = p.frame_count,
                                anchor,
                                slot,
                                matched_by = match origin {
                                    Origin::Pair => "pair",
                                    Origin::Vote => "vote",
                                },
                                ?radio,
                                ?seat,
                                ?text_en,
                                "police_diag: XApu clip"
                            );
                        }
                        if wanted
                            && let Some(texts) = &texts
                            && let Some(entry) = texts.lookup(bank, ordinal)
                            && let Some(text) = entry.text(english)
                        {
                            publish_clip(&mut display, stream, texts, bank, ordinal, slot, text);
                        }
                    }
                    Recognized::Ambiguous {
                        candidates,
                        anchor,
                        slot,
                        origin,
                    } => {
                        ambiguous += 1;
                        if !diag && !wanted {
                            continue;
                        }
                        if diag {
                            let mut key: Vec<(u32, u32)> =
                                candidates.iter().map(|c| (c.bank, c.ordinal)).collect();
                            key.sort_unstable();
                            key.dedup();
                            let log_now = match &last_ambiguous_log {
                                Some((at, last_key))
                                    if *last_key == key
                                        && now.duration_since(*at) < AMBIGUOUS_LOG_INTERVAL =>
                                {
                                    false
                                }
                                _ => true,
                            };
                            if log_now {
                                let banks: Vec<u32> =
                                    candidates.iter().map(|c| c.bank).collect();
                                let ordinals: Vec<u32> =
                                    candidates.iter().map(|c| c.ordinal).collect();
                                tracing::info!(
                                    candidates = candidates.len(),
                                    ?banks,
                                    ?ordinals,
                                    anchor,
                                    slot,
                                    matched_by = match origin {
                                        Origin::Pair => "pair",
                                        Origin::Vote => "vote",
                                    },
                                    handle = format_args!("{:#x}", stream.0),
                                    stream = stream.1,
                                    toc = format_args!("{:#x}", p.toc),
                                    "police_diag: XApu ambiguous"
                                );
                                last_ambiguous_log = Some((now, key));
                            }
                        }
                        if wanted
                            && let Some(texts) = &texts
                            && let Some((text, candidate)) = agreed_text(&candidates, |c| {
                                texts.lookup(c.bank, c.ordinal).and_then(|e| e.text(english))
                            })
                        {
                            let boundary = matcher.boundary(
                                stream,
                                candidate.bank,
                                candidate.ordinal,
                                candidate.anchor,
                            );
                            if boundary {
                                publish_clip(
                                    &mut display,
                                    stream,
                                    texts,
                                    candidate.bank,
                                    candidate.ordinal,
                                    slot,
                                    text,
                                );
                            }
                        }
                    }
                }
            }
            Ok(Event::Reset(stream)) => {
                display.release(stream);
                matcher.release(stream);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
