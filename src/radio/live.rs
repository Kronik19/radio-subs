//! The loader and display loop live off the APU threads.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};

use crate::{menu, overlay};

use crate::radio_player::dump::{self, Probe};
use crate::apu::Process;

use super::{
    Cue, Duration, IDLE, Index, Instant, PACKET_MS, Stream, Sync, debug_enabled, is_radio_opus,
    latest,
};

static INDEX: OnceLock<Index> = OnceLock::new();
static CONNECTIONS: Mutex<Vec<Weak<Streams>>> = Mutex::new(Vec::new());
static HEALTH: LazyLock<Mutex<Health>> = LazyLock::new(Mutex::default);
static FIRST_SYNC: OnceLock<u32> = OnceLock::new();
static NO_SYNC: AtomicBool = AtomicBool::new(false);
const WATCHDOG_MINUTES: u64 = 2;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum HealthEvent {
    FirstSync(u32),
    NoSync,
}

#[derive(Default)]
pub(super) struct Health {
    activity: Option<(Instant, Instant)>,
    synced: bool,
    warned: bool,
}

impl Health {
    pub(super) fn observe(
        &mut self,
        radio: bool,
        bank: Option<u32>,
        now: Instant,
    ) -> Option<HealthEvent> {
        if !radio || self.synced {
            return None;
        }
        if let Some(bank) = bank {
            self.synced = true;
            return Some(HealthEvent::FirstSync(bank));
        }
        if self.warned {
            return None;
        }
        let (start, last) = self.activity.unwrap_or((now, now));
        let now = now.max(last); // Packets may arrive from different APU threads.
        let start = if now.duration_since(last) > IDLE {
            now
        } else {
            start
        };
        self.activity = Some((start, now));
        if now.duration_since(start) >= Duration::from_secs(WATCHDOG_MINUTES * 60) {
            self.warned = true;
            return Some(HealthEvent::NoSync);
        }
        None
    }
}

pub(crate) fn start() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let override_path = std::env::var_os("LARP_RADIO_SUBS");
        let exe = override_path
            .is_none()
            .then(crate::module_path)
            .flatten();
        let source = match Source::find(override_path.as_deref(), exe.as_deref()) {
            Ok(source) => source,
            Err(error) => {
                tracing::warn!("radio-subs: {error}");
                return false;
            }
        };
        let probe = Probe::open();
        match std::thread::Builder::new()
            .name("larp-radio-subs".into())
            .spawn(move || display(source, probe))
        {
            Ok(_) => true,
            Err(error) => {
                tracing::warn!("radio-subs: no se pudo iniciar el hilo de subtítulos: {error}");
                false
            }
        }
    })
}

/// Stream indices are local to an APU connection, not global. All slots
/// are allocated at connection time, and the worker only keeps weak refs.
pub(crate) struct Streams(Box<[Mutex<Stream>]>, Option<ProbeConnection>);

/// Diagnostic capture: every XApuConnect memory block seen.
static RING: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

struct ProbeConnection {
    tx: std::sync::mpsc::SyncSender<dump::Packet>,
    id: u64,
    memory: usize,
    len: usize,
}

impl Streams {
    pub(crate) fn connect(count: usize, memory: usize, len: usize) -> Option<Arc<Self>> {
        if !start() {
            return None;
        }
        let probe = dump::sender().map(|tx| {
            static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            ProbeConnection { tx, id: NEXT_ID.fetch_add(1, Relaxed), memory, len }
        });
        let streams = Arc::new(Self((0..count).map(|_| Mutex::default()).collect(), probe));
        RING.lock().unwrap_or_else(|e| e.into_inner()).push((memory, len));
        CONNECTIONS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Arc::downgrade(&streams));
        Some(streams)
    }

    pub(crate) fn packet(&self, command: &Process, packet: &[u8]) {
        if let Some(index) = INDEX.get() {
            let stream = command.id.stream as usize;
            let mut slot = self.0[stream].lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let trace = debug_enabled();
            let before = if trace || self.1.is_some() { slot.0 } else { None };
            slot.receive(index, packet, now);
            if let Some(probe) = &self.1 && is_radio_opus(packet) {
                let mut prefix = [0; 16];
                let n = packet.len().min(prefix.len());
                prefix[..n].copy_from_slice(&packet[..n]);
                let input = packet.as_ptr() as usize;
                let input_offset = input.checked_sub(probe.memory)
                    .filter(|&offset| offset <= probe.len.saturating_sub(packet.len()) && packet.len() <= probe.len)
                    .map_or(u64::MAX, |offset| offset as u64);
                let acquired = slot.0.is_some_and(|s| before.is_none_or(|b| b.bank != s.bank || b.packet + 1 != s.packet));
                dump::submit(&probe.tx, dump::Packet {
                    at: now, connection: probe.id, stream: command.id.stream, context: command.id.context,
                    sequence: command.id.sequence, first_frame: command.first_frame,
                    input: input as u64, input_offset, len: packet.len() as u32,
                    bank: slot.0.map_or(0, |s| s.bank), index: slot.0.map_or(u32::MAX, |s| s.packet), acquired,
                    key: (prefix, if packet.len() == 320 { dump::fnv1a64(packet) } else { 0 }),
                });
            }
            if trace {
                let previous = before.map(|sync| sync.bank);
                let current = slot.0.map(|sync| sync.bank);
                if current != previous {
                    let context = command.id.context;
                    tracing::info!(connection = ?std::ptr::from_ref(self), stream, context,
                        ?previous, ?current, "radio source correlation");
                }
            }
            if FIRST_SYNC.get().is_none() && is_radio_opus(packet) {
                let bank = slot.0.map(|sync| sync.bank);
                drop(slot);
                let mut health = HEALTH.lock().unwrap_or_else(|e| e.into_inner());
                match health.observe(true, bank, now) {
                    Some(HealthEvent::FirstSync(bank)) => {
                        let _ = FIRST_SYNC.set(bank);
                    }
                    Some(HealthEvent::NoSync) => NO_SYNC.store(true, Relaxed),
                    None => {}
                }
            }
        }
    }

    pub(crate) fn reset(&self, stream: usize) {
        self.0[stream]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reset();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Source {
    pub path: PathBuf,
    pub hashes: Option<PathBuf>,
    pub language: Option<String>,
    /// `ceder_nativos` (default on): hide ours while a native subtitle shows.
    pub yield_native: bool,
}

fn file_error(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.file_name().unwrap_or_default().display()))
}

impl Source {
    pub(super) fn find(
        override_path: Option<&std::ffi::OsStr>,
        exe: Option<&Path>,
    ) -> io::Result<Self> {
        if let Some(path) = override_path {
            if path.is_empty() {
                return Err(io::Error::other("desactivado por LARP_RADIO_SUBS vacío"));
            }
            return Ok(Self {
                path: path.into(),
                hashes: None,
                language: None,
                yield_native: true,
            });
        }
        let parent = exe
            .and_then(Path::parent)
            .ok_or_else(|| io::Error::other("no se pudo localizar la carpeta de vodka.exe"))?;
        let dir = parent.join("radio-subs");
        match dir.metadata() {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(io::Error::other(format!(
                    "{} no es una carpeta",
                    dir.file_name().unwrap_or_default().display()
                )));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(io::Error::new(
                    e.kind(),
                    format!("carpeta no encontrada: {}", dir.file_name().unwrap_or_default().display()),
                ));
            }
            Err(e) => return Err(file_error(&dir, e)),
        }
        let config_path = dir.join("config.ini");
        let mut language = None;
        let mut yield_native = None;
        match File::open(&config_path) {
            Ok(config) => {
                for (i, line) in BufReader::new(config).lines().enumerate() {
                    let invalid = |why: &str| super::invalid_line(Some(&config_path), i + 1, why);
                    let line = line.map_err(|e| invalid(&e.to_string()))?;
                    let line = line.trim_start_matches('\u{feff}').trim();
                    if line.is_empty()
                        || line.starts_with([';', '#'])
                        || (line.starts_with('[') && line.ends_with(']'))
                    {
                        continue;
                    }
                    let (key, value) = line
                        .split_once('=')
                        .ok_or_else(|| invalid("se esperaba idioma=<código>"))?;
                    let value = value.trim();
                    if key.trim() == "ceder_nativos" {
                        if yield_native.is_some() {
                            return Err(invalid("ceder_nativos duplicado"));
                        }
                        yield_native = Some(match value.to_ascii_lowercase().as_str() {
                            "1" | "si" | "sí" | "on" | "true" | "apartar" | "apartarse" => true,
                            "0" | "no" | "off" | "false" => false,
                            _ => return Err(invalid("ceder_nativos debe ser 1 o 0")),
                        });
                        continue;
                    }
                    if key.trim() != "idioma" { continue; }
                    if language.is_some() { return Err(invalid("idioma duplicado")); }
                    if value.is_empty()
                        || value.len() > 32
                        || !value
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                    {
                        return Err(invalid("código de idioma inválido"));
                    }
                    language = Some(value.to_owned());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(file_error(&config_path, e)),
        }
        let language = language.unwrap_or_else(|| "es".into());
        let hashes = dir.join("huellas.txt");
        let hashes = match hashes.metadata() {
            Ok(_) => Some(hashes),
            Err(e) if e.kind() == io::ErrorKind::NotFound && dir.join("huellas.bin").exists() => Some(hashes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(file_error(&hashes, e)),
        };
        Ok(Self {
            path: dir.join(format!("{language}.txt")),
            hashes,
            language: Some(language),
            yield_native: yield_native.unwrap_or(true),
        })
    }

    pub(super) fn load(&self) -> io::Result<Index> {
        let open = |p: &Path| {
            File::open(p)
                .map(|file| BufReader::with_capacity(256 * 1024, file))
                .map_err(|e| file_error(p, e))
        };
        let cues = open(&self.path)?;
        // Packed fingerprints load in one read; a bad one falls back to text.
        if let Some(text) = &self.hashes {
            let bin = text.with_extension("bin");
            if let Ok(bytes) = std::fs::read(&bin) {
                match Index::read_split_binary_checked(&bytes, cues, Some((&bin, &self.path))) {
                    Ok(index) => return Ok(index),
                    // A bad cue file is the cue file's fault: report it as is.
                    Err(e) if e.kind() != io::ErrorKind::InvalidInput => return Err(e),
                    Err(e) if text.exists() => tracing::warn!("radio-subs: {e}; uso huellas.txt"),
                    Err(e) => return Err(e),
                }
                return Index::read_split_checked(open(text)?, open(&self.path)?, Some((text, &self.path)));
            }
        }
        if let Some(path) = &self.hashes {
            Index::read_split_checked(open(path)?, cues, Some((path, &self.path)))
        } else {
            Index::read_checked(cues, Some(&self.path))
        }
    }
}

const MOD_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The user's own translation, if present, replaces the official files.
const USER_FILE: &str = "translate.txt";
const NOTICE: Duration = Duration::from_secs(4);

fn display(source: Source, mut probe: Option<Probe>) {
    let user = source.path.with_file_name(USER_FILE);
    let mut failed = None;
    let (source, loaded) = if user.exists() {
        let custom = Source { path: user.clone(), language: Some(USER_FILE.into()), ..source.clone() };
        match custom.load() {
            Ok(data) => (custom, Ok(data)),
            Err(e) => {
                // Bad translation: say where, keep the official one.
                tracing::warn!("radio-subs: {e}; uso el idioma oficial");
                failed = Some(e.to_string().rsplit(USER_FILE).next().unwrap_or_default().trim_start_matches(':').trim().to_owned());
                let data = source.load();
                (source, data)
            }
        }
    } else {
        let data = source.load();
        (source, data)
    };
    let path = &source.path;
    match loaded {
        Ok(data) if !data.hashes.is_empty() => {
            let cues: usize = data.banks.values().map(|bank| bank.cues.len()).sum();
            if cues == 0 {
                tracing::warn!(
                    "radio-subs: {}: no hay cues para los bancos cargados",
                    path.file_name().unwrap_or_default().display()
                );
                return;
            }
            let vodka = "(mod .asi)";
            let lang = source
                .language
                .as_deref()
                .unwrap_or("no declarado (índice monolítico)");
            tracing::info!(
                "radio-subs: activo v{MOD_VERSION} sobre VODKA {vodka}, idioma {lang}, {} bancos, {cues} cues, {} huellas",
                data.banks.len(),
                data.hashes.len()
            );
            if let Some(probe) = &mut probe {
                probe.load_archive();
            }
            let named = data.banks.values().filter(|b| !b.cues.is_empty()).count();
            tracing::info!("radio-subs: {named} bancos con texto en {}", path.file_name().unwrap_or_default().display());
            let notice = match &failed {
                Some(e) => format!("Subtítulos de radio: error en {USER_FILE}, línea {e}. Uso {lang}"),
                None => format!("Subtítulos de radio: {lang}, {cues} frases"),
            };
            let _ = INDEX.set(data);
            overlay::show_at_bottom("", &notice);
            std::thread::sleep(NOTICE);
            overlay::hide_bottom();
        }
        Ok(_) => {
            let hashes = source.hashes.as_deref().unwrap_or(path);
            tracing::warn!("radio-subs: {}: no hay huellas válidas", hashes.file_name().unwrap_or_default().display());
            return;
        }
        Err(error) => {
            tracing::warn!("radio-subs: {error}");
            return;
        }
    }
    let index = INDEX.get().expect("subtitle worker published its index");
    let mut language_seen = 0;
    let mut translated = None;
    let mut podcasts_seen = menu::PODCASTS.load(Relaxed);
    let mut caption = Display::default();
    let mut was_paused = false;
    let mut native = NativeYield::default();
    let mut prefs_seen = None;
    let mut raw_seen = String::new();
    let yield_native = source.yield_native;
    let yield_podcast_mode = menu::YieldMode::load(&menu::YIELD_PODCAST);
    let yield_police_mode = menu::YieldMode::load(&menu::YIELD_POLICE);
    tracing::info!(
        yield_podcast = ?yield_podcast_mode,
        yield_police = ?yield_police_mode,
        legacy = yield_native,
        "radio-subs: cesión ante subtítulos nativos"
    );
    let mut sync_logged = false;
    let mut player_seen = None;
    let mut gate = PlayerGate::default();
    let mut player_words: Option<Vec<u32>> = None;
    let mut player_diff_at = Instant::now();
    loop {
        if NO_SYNC.swap(false, Relaxed) {
            tracing::warn!(
                "radio-subs: {WATCHDOG_MINUTES} minutos con paquetes Opus de radio sin sincronizar; comprueba las huellas, el formato y el hook"
            );
        }
        // A fingerprint lock is diagnostic only; PlayerGate decides what is shown.
        if !sync_logged && let Some(bank) = FIRST_SYNC.get() {
            tracing::info!("radio-subs: primera sincronización banco {bank}");
            sync_logged = true;
        }
        let now = Instant::now();
        if debug_enabled() {
            log_player_radio(&mut player_seen, now);
            diff_player_radio(&mut player_words, &mut player_diff_at, now);
        }
        // PlayerGate already mutes without a seat and must observe that edge.
        if !player_gate_enabled()
            && vehicle_gate_enabled()
            && matches!(crate::vehicle::seat(), crate::vehicle::Seat::None)
        {
            if caption.shown.is_some() {
                overlay::hide_bottom();
            }
            caption = Display::default();
            capture(&mut probe, now, None);
            sleep_tick(now, probe.is_some());
            continue;
        }
        let mut all: Vec<Sync> = Vec::new();
        CONNECTIONS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|weak| {
                let Some(streams) = weak.upgrade() else {
                    return false;
                };
                all.extend(
                    streams
                        .0
                        .iter()
                        .filter_map(|s| s.lock().unwrap_or_else(|e| e.into_inner()).0),
                );
                true
            });
        // Hidden while the pause menu is up; the caption comes back on resume.
        let paused = crate::radio_player::paused();
        if paused != was_paused {
            was_paused = paused;
            tracing::info!(paused, "radio-subs: pausa");
            if paused {
                gate.pause(now);
                overlay::hide_bottom();
            } else {
                caption.forget_shown();
                gate.resume(now);
            }
        }
        if paused {
            capture(&mut probe, now, None);
            sleep_tick(now, probe.is_some());
            continue;
        }
        let requested = menu::LANGUAGE_REQUEST.load(std::sync::atomic::Ordering::Acquire);
        if language_seen != requested {
            language_seen = requested;
            if source.hashes.is_some() && source.language.as_deref() != Some(USER_FILE) {
                let code = if requested == 2 { "en" } else { "es" };
                if source.language.as_deref() == Some(code) {
                    translated = None;
                    caption.forget_shown();
                    overlay::hide_bottom();
                } else {
                    let path = source.path.with_file_name(format!("{code}.txt"));
                    match load_language(index, &path) {
                        Ok(cues) => {
                            translated = Some(cues);
                            caption.forget_shown();
                            overlay::hide_bottom();
                        }
                        Err(e) => {
                            menu::LANGUAGE_ERROR.store(true, Relaxed);
                            tracing::warn!(%e, "radio-subs: conservo el idioma de subtítulos anterior");
                        }
                    }
                }
            }
        }
        let podcasts = menu::PODCASTS.load(Relaxed);
        if podcasts_seen != podcasts {
            podcasts_seen = podcasts;
            if podcasts { caption.forget_shown(); } else { overlay::hide_bottom(); }
        }
        let (active, muted) = if player_gate_enabled() {
            let radio = crate::radio_player::player();
            let seated = !matches!(crate::vehicle::seat(), crate::vehicle::Seat::None);
            gate.set_headphones(!seated && crate::vehicle::on_foot() && crate::radio_player::no_vehicle());
            let muted = audible_station(radio, seated || gate.headphones).is_none();
            (gate.pick_for_display(radio, seated, &all, now, &mut caption), muted)
        } else {
            (latest(all.into_iter(), now), false)
        };
        capture(&mut probe, now, active);
        caption.minimum = Some(Duration::from_millis(u64::from(menu::MINIMUM.load(Relaxed))));
        let transition = if muted {
            caption.mute()
        } else {
            caption.update(translated.as_ref().unwrap_or(index), active, now)
        };
        // Diagnostic until confirmed live: log the game's subtitle options on change.
        let prefs = crate::radio_player::subtitle_prefs();
        // Diagnostic: the whole options block, logged whenever any byte moves
        // (the subtitle size option is somewhere in it).
        let raw = crate::radio_player::subtitle_prefs_raw();
        if raw != raw_seen {
            tracing::info!(%raw, "radio-subs: bloque de opciones");
            raw_seen = raw;
        }
        if prefs != prefs_seen {
            prefs_seen = prefs;
            tracing::info!(?prefs, "radio-subs: opciones de subtítulos del juego");
            overlay::set_subtitle_names(prefs.is_none_or(|p| p.speaker != 0));
            overlay::set_subtitle_background(prefs.map_or(255, |p| p.background.clamp(0, 2) as u8));
            overlay::set_subtitle_size(prefs.filter(|p| (1..=3).contains(&p.size)).map_or(0, |p| p.size as u8));
            // Redraw the current cue with the new box/speaker.
            caption.forget_shown();
        }
        // The game's options rule ours: only with Subtitles = Yes (2), and
        // the speaker prefix follows its speaker-name option. Unknown prefs
        // (other build) keep the mod's defaults.
        let game_off = prefs.is_some_and(|p| p.subtitles != 2);
        let speaker_on = prefs.map_or(true, |p| p.speaker != 0);
        let native_active = crate::radio_player::native_subtitle();
        // Publish the raw signal to the police overlay: only this loop reads
        // the title's native subtitle queue and subtitle options.
        super::publish_native_state(native_active, game_off);
        let yield_mode = menu::YieldMode::load(&menu::YIELD_PODCAST);
        let native_now = super::yields_to_native(
            yield_mode == menu::YieldMode::Hide,
            native_active,
            game_off,
        );
        match native.step(native_now) {
            NativeEdge::Started => {
                tracing::info!(game_off, "radio-subs: subtítulo nativo u opciones del juego, cedemos");
                if caption.shown.is_some() {
                    overlay::hide_bottom();
                }
            }
            NativeEdge::Ended => {
                tracing::info!("radio-subs: fin del subtítulo nativo");
                // The current cue comes back like after a pause.
                caption.forget_shown();
            }
            NativeEdge::None => {}
        }
        if let Some((line, reason, packet)) = transition {
            if native_now || !podcasts {
                // Ours waits; the state machine keeps tracking the radio.
            } else if let Some(cue) = line {
                overlay::show(&cue.speaker, &cue.text, speaker_on);
            } else {
                overlay::hide_bottom();
            }
            // Ordinary cue changes respect MIN_VISIBLE; muting is immediate.
            if debug_enabled() {
                let event = if line.is_some() { "show" } else { "hide" };
                tracing::info!(
                    event,
                    reason,
                    bank = packet.bank,
                    packet = packet.packet,
                    packet_age_ms = now.saturating_duration_since(packet.last).as_millis() as u64,
                    "radio subtitles"
                );
            }
        }
        // Clear stale captions even if the APU receives no more commands.
        sleep_tick(now, probe.is_some());
    }
}

/// Same bank/timing metadata as the APU index, without copying its fingerprint table.
fn load_language(index: &Index, path: &Path) -> io::Result<Index> {
    let file = File::open(path).map_err(|e| file_error(path, e))?;
    let mut cues = Index::default();
    cues.banks.extend(index.banks.iter().map(|(&id, bank)| (id, super::Bank { packets: bank.packets, ..Default::default() })));
    let cues = cues.read_cues(BufReader::new(file), Some(path))?;
    if cues.banks.values().all(|bank| bank.cues.is_empty()) {
        return Err(io::Error::other(format!("{}: sin subtítulos válidos", path.display())));
    }
    Ok(cues)
}

fn capture(probe: &mut Option<Probe>, now: Instant, active: Option<Sync>) {
    if let Some(writer) = probe {
        let (bank, packet) = active.map_or((0, 0), |s| (s.bank, s.packet));
        if let Err(error) = writer.sample(now, bank, packet) {
            tracing::warn!(%error, "radio dump: captura desactivada");
            *probe = None;
        }
    }
}

fn sleep_tick(now: Instant, probing: bool) {
    let mut delay = Duration::from_millis(PACKET_MS);
    if probing {
        delay = delay.saturating_sub(now.elapsed());
    }
    std::thread::sleep(delay);
}

/// Diagnostic only: logs the title's player radio state on every change, with
/// the seat and the banks decoded right now, to learn which fields tell the
/// player's own radio apart from background and world radios.
fn log_player_radio(seen: &mut Option<crate::radio_player::State>, now: Instant) {
    let Some(state) = crate::radio_player::state() else {
        return;
    };
    if *seen == Some(state) {
        return;
    }
    *seen = Some(state);
    let mut banks: Vec<u32> = Vec::new();
    for weak in CONNECTIONS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        if let Some(streams) = weak.upgrade() {
            for s in streams.0.iter() {
                if let Some(sync) = s.lock().unwrap_or_else(|e| e.into_inner()).0
                    && now.saturating_duration_since(sync.last) <= IDLE
                {
                    banks.push(sync.bank);
                }
            }
        }
    }
    banks.sort_unstable();
    tracing::info!(
        manager = state.manager,
        stations = state.stations,
        tuned = format_args!("{:#x}", state.tuned),
        sound_id = ?state.sound_id,
        hash = ?state.hash.map(|h| format!("{h:#010x}")),
        on = state.on,
        vehicle = format_args!("{:#x}", state.vehicle),
        emitter = format_args!("{:#x}", state.emitter),
        seat = ?crate::vehicle::seat(),
        ?banks,
        "radio del jugador"
    );
}

/// Diagnostic only: once a second, logs every manager word that changed, with
/// the banks decoded right now, to find the fields that follow the player.
fn diff_player_radio(prev: &mut Option<Vec<u32>>, at: &mut Instant, now: Instant) {
    if now.saturating_duration_since(*at) < Duration::from_secs(1) {
        return;
    }
    *at = now;
    let Some(words) = crate::radio_player::snapshot() else {
        return;
    };
    if let Some(old) = prev.as_ref() {
        let changed: Vec<String> = old
            .iter()
            .zip(&words)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| format!("{:#x}:{a:#x}>{b:#x}", 4 * i))
            .collect();
        if !changed.is_empty() {
            let mut banks: Vec<u32> = Vec::new();
            for weak in CONNECTIONS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
                if let Some(streams) = weak.upgrade() {
                    for s in streams.0.iter() {
                        if let Some(sync) = s.lock().unwrap_or_else(|e| e.into_inner()).0
                            && now.saturating_duration_since(sync.last) <= IDLE
                        {
                            banks.push(sync.bank);
                        }
                    }
                }
            }
            banks.sort_unstable();
            tracing::info!(seat = ?crate::vehicle::seat(), ?banks, n = changed.len(), diff = %changed.join(" "), "radio diff");
        }
    }
    *prev = Some(words);
}

/// `listening`: seated in a vehicle, or on foot with the headphones radio.
fn audible_station(radio: Option<(u64, bool)>, listening: bool) -> Option<u64> {
    // Missing player state is not evidence that a world stream is ours.
    let (tuned, on) = radio?;
    (listening && on && tuned != 0).then_some(tuned)
}

struct SeatDrop {
    station: u64,
    previous: Sync,
    muted_at: Instant,
    reseated_at: Option<Instant>,
}

/// Follows only podcasts started by the player's own radio, while it is on
/// and the player sits in a vehicle. Other synchronized streams are diagnostic.
#[derive(Default)]
pub(super) struct PlayerGate {
    station: Option<u64>,
    anchor: Option<Instant>,
    locked: Option<u32>,
    /// Bank last followed per station, to resume it after leaving the car
    /// or switching off without retuning.
    remembered: Option<(u64, u32)>,
    /// Whether the previous poll had the player seated: getting in turns the
    /// car's radio on at once while it is still silent (observed in game), so
    /// that tune is not the player's.
    seated: bool,
    first_seen: std::collections::HashMap<u32, (Instant, Instant)>,
    /// A podcast was followed on this station; keep waiting for the next one
    /// on the same tuned pointer even if it takes longer than expected.
    on_demand: bool,
    /// Audio comes back a few seconds after the pause menu closes; until then
    /// a missing followed bank has not ended (observed in game: an advert on
    /// bank 1435 was followed right after a resume).
    resumed_at: Option<Instant>,
    // The title can report no seat a poll before the pause byte rises. Keep
    // the previous accepted position separately from Display's mute reset.
    last_playing: Option<(u64, Sync)>,
    paused_playing: Option<(u64, Sync)>,
    // The title can also lose the seat without ever raising the pause byte.
    seat_drop: Option<SeatDrop>,
    /// On foot and the radio manager has no vehicle: the radio, if on, is the
    /// headphones. Putting them on is a tune by the player (unlike getting in).
    pub(super) headphones: bool,
    /// The seat rose at this time and the car's own radio has not come on yet
    /// (observed in game: `Seated` 61 ms before the automatic `on=1`).
    pending_got_in: Option<Instant>,
    /// Last radio the player listened through; switching car <-> headphones
    /// forgets what the other one was following.
    last_source: Option<Fuente>,
    observed: bool,
    resume_cue: bool,
    last_packet: std::collections::HashMap<u32, u32>,
    /// Just switched from the car to the headphones.
    from_car: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fuente {
    Car,
    Headphones,
}

/// How long after sitting down the first tune still counts as the car's own.
/// Observed in game: automatic on 61-65 ms after the seat; a player turning the
/// radio on took 1.6 s and was wrongly treated as automatic with 2 s.
const GOT_IN_WINDOW: Duration = Duration::from_millis(500);
/// ~1 s of packets: a bank back below this after being past it restarted.
const RESTART_PACKETS: u32 = 50;

/// A bank first seen this long before the anchor still counts (fingerprints
/// land on 1 packet in 10, and the poll is 1 frame late at most).
const JOIN_SLACK: Duration = Duration::from_millis(JOIN_SLACK_MS);
const ANCHOR_BEFORE: Duration = Duration::from_millis(2500);

impl PlayerGate {
    pub(super) fn pick(
        &mut self,
        radio: Option<(u64, bool)>,
        seated: bool,
        all: &[Sync],
        now: Instant,
    ) -> Option<Sync> {
        let fresh: Vec<Sync> = all
            .iter()
            .copied()
            .filter(|s| is_podcast(s.bank) && now.saturating_duration_since(s.last) <= IDLE)
            .collect();
        for s in &fresh {
            // The decoder starting the bank again from (near) the beginning is a
            // new playback, e.g. the same podcast picked on the headphones right
            // after the car's stopped (observed in game: 1242 stayed "first seen"
            // in the car and was only recovered 15 s later).
            let restarted = self
                .last_packet
                .get(&s.bank)
                .is_some_and(|&p| s.packet + RESTART_PACKETS < p && s.packet < RESTART_PACKETS);
            self.last_packet.insert(s.bank, s.packet);
            self.first_seen
                .entry(s.bank)
                .and_modify(|e| {
                    if restarted {
                        e.0 = now;
                    }
                    e.1 = now;
                })
                .or_insert((now, now));
        }
        self.first_seen.retain(|_, e| now.saturating_duration_since(e.1) <= IDLE * 2);
        let seen = &self.first_seen;
        self.last_packet.retain(|bank, _| seen.contains_key(bank));
        // The very first poll is not "getting in": the game may load seated.
        if seated && !self.seated && self.observed {
            self.pending_got_in = Some(now);
        } else if !seated {
            self.pending_got_in = None;
        }
        self.observed = true;
        self.seated = seated;
        let source = if seated {
            Some(Fuente::Car)
        } else if self.headphones {
            Some(Fuente::Headphones)
        } else {
            None
        };
        if let Some(src) = source
            && self.last_source.is_some_and(|last| last != src)
        {
            // Car -> headphones is the player's choice: the same station keeps
            // its podcast (it never stopped decoding, so no new bank would
            // appear near the anchor). Headphones -> car may be the car's own
            // automatic tune: nothing carries over.
            let keep = src == Fuente::Headphones;
            self.from_car = keep;
            if keep && let (Some(station), Some(bank)) = (self.station, self.locked) {
                self.remembered = Some((station, bank));
            } else if !keep {
                self.remembered = None;
            }
            self.station = None;
            self.locked = None;
            self.seat_drop = None;
        }
        if source.is_some() {
            self.last_source = source;
        }
        let Some(tuned) = audible_station(radio, source.is_some()) else {
            if let (Some(station), Some(bank)) = (self.station, self.locked) {
                self.remembered = Some((station, bank));
            }
            self.station = None;
            self.locked = None;
            if self.pending_got_in.is_some_and(|t| now.saturating_duration_since(t) > GOT_IN_WINDOW) {
                self.pending_got_in = None;
            }
            return None;
        };
        // The first tune right after sitting down is the car's, not the player's.
        let got_in = self
            .pending_got_in
            .take()
            .is_some_and(|t| now.saturating_duration_since(t) <= GOT_IN_WINDOW);
        if self.station != Some(tuned) {
            self.station = Some(tuned);
            self.anchor = (!got_in).then_some(now);
            self.locked = self
                .remembered
                .filter(|(station, _)| *station == tuned)
                .map(|(_, bank)| bank);
            self.on_demand = self.locked.is_some();
            // Back on a remembered podcast: show the sentence under way at once
            // instead of skipping its tail like a fresh tune-in.
            // (the player may pass through other stations first)
            self.resume_cue = self.locked.is_some() && self.from_car;
            if self.locked.is_some() {
                self.from_car = false;
            }
        }
        if let Some(bank) = self.locked {
            if let Some(s) = fresh.iter().filter(|s| s.bank == bank).max_by_key(|s| s.last) {
                return Some(*s);
            }
            // Fast-forward resets the decoder: the locked bank vanishes for a
            // few ticks and comes back further on. Dropping the lock there
            // stranded it, since its first_seen is older than any new anchor.
            if self.in_resume_grace(now)
                || self.seat_drop.as_ref().is_some_and(|drop| drop.previous.bank == bank)
                || self.first_seen.get(&bank).is_some_and(|e| {
                    // ...unless another podcast started since: that is a
                    // podcast change, follow it at once.
                    now.saturating_duration_since(e.1) <= IDLE
                        && !fresh.iter().any(|s| s.bank != bank && self.first_seen[&s.bank].0 + JOIN_SLACK >= e.1)
                })
            {
                return None;
            }
            // A new podcast on the same "on demand" station keeps the tuned
            // pointer. Anchor the search to when the previous podcast ended.
            self.locked = None;
            self.anchor = Some(self.first_seen.get(&bank).map_or(now, |e| e.1.min(now)));
        }
        let anchor = self.anchor?;
        if let Some(s) = self.podcast_near(&fresh, anchor) {
            tracing::info!(bank = s.bank, "radio-subs: sigo el banco de la radio del jugador");
            self.locked = Some(s.bank);
            self.on_demand = true;
            return Some(s);
        }
        if now.saturating_duration_since(anchor) > PODCAST_AFTER {
            // Fast retuning can leave the anchor on the wrong side of the
            // podcast that is actually playing (captions stayed gone
            // until the radio was switched off and on). Once the tune window
            // has passed, a single podcast still decoding is the player's.
            let mut podcasts = fresh.iter().filter(|s| now.saturating_duration_since(s.last) <= IDLE);
            if let (Some(only), None) = (podcasts.next(), podcasts.next()) {
                tracing::info!(bank = only.bank, "radio-subs: recupero el único podcast que suena");
                self.locked = Some(only.bank);
                self.on_demand = true;
                return Some(*only);
            }
            self.anchor = Some(now);
        }
        None
    }

    /// The podcast bank that started earliest within the tune window.
    fn podcast_near(&self, fresh: &[Sync], anchor: Instant) -> Option<Sync> {
        fresh
            .iter()
            .filter(|s| {
                let first = self.first_seen[&s.bank].0;
                first + ANCHOR_BEFORE >= anchor && first <= anchor + PODCAST_AFTER
            })
            .min_by_key(|s| self.first_seen[&s.bank].0)
            .copied()
    }

    pub(super) fn pick_for_display(
        &mut self,
        radio: Option<(u64, bool)>,
        seated: bool,
        all: &[Sync],
        now: Instant,
        caption: &mut Display,
    ) -> Option<Sync> {
        if self.headphones {
            // A seat drop is a car-only glitch (the manager keeps its vehicle).
            self.seat_drop = None;
        }
        self.track_seat_drop(radio, seated, now);
        let active = self.pick(radio, seated, all, now);
        if self.paused_playing.is_some_and(|(station, _)| {
            !self.in_resume_grace(now) || self.station.is_some_and(|tuned| tuned != station)
        }) {
            self.paused_playing = None;
        }
        let (station, packet) = self.station.zip(active)?;
        if std::mem::take(&mut self.resume_cue) && self.locked == Some(packet.bank) {
            caption.last = Some(packet);
            caption.joined = None;
        }
        if self.paused_playing.is_some_and(|(_, previous)| {
            packet.bank == previous.bank && self.resumed_at.is_some_and(|t| packet.last < t)
        }) || self.seat_drop.as_ref().is_some_and(|drop| {
            packet.bank == drop.previous.bank
                && (packet.last < drop.muted_at || packet.last <= drop.previous.last)
        }) {
            // A short interruption can leave an old packet inside IDLE. Wait
            // for decoder traffic instead of restoring the subtitle ahead of audio.
            return None;
        }
        let paused = self.paused_playing.take().map(|(_, packet)| packet);
        let dropped = self.seat_drop.take().map(|drop| drop.previous);
        if let Some(previous) = paused.or(dropped).filter(|&prev| continues_from(prev, packet)) {
            caption.last = Some(previous);
            caption.joined = None;
        }
        self.last_playing = Some((station, packet));
        Some(packet)
    }

    fn track_seat_drop(&mut self, radio: Option<(u64, bool)>, seated: bool, now: Instant) {
        if !seated && self.seated && !self.headphones && self.paused_playing.is_none()
            && let Some((station, previous)) = self.last_playing
            && radio == Some((station, true))
            && self.station == Some(station)
            && self.locked == Some(previous.bank)
        {
            self.seat_drop = Some(SeatDrop { station, previous, muted_at: now, reseated_at: None });
        }
        if let Some(drop) = &mut self.seat_drop {
            // The wall-clock gap while unseated can be arbitrarily long. Only
            // bound the wait for the same bank once the player is seated again.
            if radio != Some((drop.station, true))
                || (seated && now.saturating_duration_since(*drop.reseated_at.get_or_insert(now)) >= RESUME_GRACE)
            {
                self.seat_drop = None;
            }
        }
    }

    pub(super) fn set_headphones(&mut self, on: bool) {
        self.headphones = on;
    }

    pub(super) fn pause(&mut self, now: Instant) {
        self.seat_drop = None;
        self.paused_playing = self.last_playing.take().filter(|(_, s)| {
            now.saturating_duration_since(s.last) <= IDLE
        });
    }

    /// The pause menu closed.
    pub(super) fn resume(&mut self, now: Instant) {
        self.resumed_at = Some(now);
    }

    fn in_resume_grace(&self, now: Instant) -> bool {
        self.resumed_at.is_some_and(|t| now.saturating_duration_since(t) < RESUME_GRACE)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NativeEdge {
    None,
    Started,
    Ended,
}

/// Edges of "a native subtitle is on screen", polled once per tick.
#[derive(Debug, Default)]
pub(super) struct NativeYield {
    on: bool,
}

impl NativeYield {
    pub(super) fn step(&mut self, native: bool) -> NativeEdge {
        let was = std::mem::replace(&mut self.on, native);
        match (was, native) {
            (false, true) => NativeEdge::Started,
            (true, false) => NativeEdge::Ended,
            _ => NativeEdge::None,
        }
    }
}

/// Podcast episodes ("on demand"). TODO: read the kind from the catalog.
pub(super) fn is_podcast(bank: u32) -> bool {
    (1233..=1252).contains(&bank)
}

const RESUME_GRACE: Duration = Duration::from_secs(4);

/// Podcasts load slower than station streams after being picked.
const PODCAST_AFTER: Duration = Duration::from_secs(15);

fn player_gate_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    // On by default; `LARP_RADIO_SUBS_PLAYER=0` shows every radio as before.
    *ON.get_or_init(|| std::env::var_os("LARP_RADIO_SUBS_PLAYER").is_none_or(|v| v != "0"))
}

fn vehicle_gate_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_RADIO_SUBS_VEHICLE_ONLY").is_some_and(|v| v == "1"))
}

const MIN_VISIBLE: Duration = Duration::from_millis(menu::DEFAULT_MINIMUM as u64);
const BRIDGE: Duration = Duration::from_millis(1000);
const BANK_SWITCH: Duration = Duration::from_millis(250);

/// A cue that started at most this long before tuning in is still shown.
const JOIN_SLACK_MS: u64 = 400;
/// Back on the same bank within this much of where it stopped = a pause.
const RESUME_SLACK_MS: u64 = 1500;

fn continues_from(previous: Sync, packet: Sync) -> bool {
    previous.bank == packet.bank
        && packet.packet.checked_sub(previous.packet).is_some_and(|delta| {
            u64::from(delta) * PACKET_MS <= RESUME_SLACK_MS
        })
}

#[derive(Default)]
pub(super) struct Display {
    minimum: Option<Duration>,
    shown: Option<((u32, usize), Instant)>,
    last: Option<Sync>,
    gap_since: Option<Instant>,
    pending_bank: Option<(u32, Instant)>,
    /// Bank and position (ms) where captions (re)started: a cue already
    /// under way there is skipped, so tuning in does not open on the tail of
    /// the previous sentence.
    joined: Option<(u32, u64)>,
}

impl Display {
    /// The overlay was hidden from outside (pause menu): show again on resume.
    pub(super) fn forget_shown(&mut self) {
        self.shown = None;
    }

    /// An explicit mute is not a packet gap: even a fresh cue must go away.
    pub(super) fn mute(&mut self) -> Option<(Option<&'static Cue>, &'static str, Sync)> {
        let old = std::mem::take(self);
        old.shown.zip(old.last).map(|(_, packet)| (None, "player_muted", packet))
    }

    /// A transition only. `None` outside the tuple leaves the overlay unchanged.
    pub(super) fn update<'a>(
        &mut self,
        index: &'a Index,
        active: Option<Sync>,
        now: Instant,
    ) -> Option<(Option<&'a Cue>, &'static str, Sync)> {
        if let Some(packet) = active {
            if self.shown.is_some()
                && let Some(last) = self.last
                && last.bank != packet.bank
                && now.saturating_duration_since(last.last) <= IDLE
            {
                let (_, since) = *self.pending_bank.insert(match self.pending_bank {
                    Some(pending) if pending.0 == packet.bank => pending,
                    _ => (packet.bank, now),
                });
                if now.saturating_duration_since(since) < BANK_SWITCH {
                    return None;
                }
            }
            self.pending_bank = None;
            // Only after silence (radio switched on, back in the car): a live
            // bank switch keeps its sentence.
            // Resuming where it stopped (game paused) is not tuning in.
            let resumed = self.last.is_some_and(|last| continues_from(last, packet));
            let joining = !resumed
                && self.last.is_none_or(|l| now.saturating_duration_since(l.last) > IDLE);
            if joining {
                self.joined = Some((packet.bank, u64::from(packet.packet) * PACKET_MS));
            }
            self.last = Some(packet);
        } else {
            self.pending_bank = None;
            if self.last.is_some_and(|l| now.saturating_duration_since(l.last) > IDLE) {
                self.joined = None;
            }
        }
        let packet = self.last?;
        let (candidate, reason) = if let Some(active) = active {
            let at = u64::from(active.packet) * PACKET_MS;
            let tail = |start: u64| {
                self.joined
                    .is_some_and(|(bank, from)| bank == active.bank && start + JOIN_SLACK_MS < from)
            };
            if let Some((i, cue)) = index.cue(active.bank, at).filter(|(_, c)| !tail(c.start)) {
                self.gap_since = None;
                (Some(((active.bank, i), cue)), "cue")
            } else {
                let gap_since = *self.gap_since.get_or_insert(now);
                if let Some(((bank, i), _)) = self.shown
                    && bank == active.bank
                    && now.saturating_duration_since(gap_since) < BRIDGE
                    && let Some(cues) = index.banks.get(&bank).map(|b| &b.cues)
                    && let (Some(old), Some(next)) = (cues.get(i), cues.get(i + 1))
                    && old.end < at
                    && at < next.start
                    && next.start.saturating_sub(old.end) < BRIDGE.as_millis() as u64
                {
                    return None;
                }
                (None, "outside_cue")
            }
        } else {
            if now.saturating_duration_since(packet.last) <= IDLE {
                return None;
            }
            (None, "packet_timeout")
        };
        if self.shown.map(|(id, _)| id) == candidate.map(|(id, _)| id)
            || (candidate.is_none()
                && self.shown.is_some_and(|(_, since)| {
                    now.saturating_duration_since(since) < self.minimum.unwrap_or(MIN_VISIBLE)
                }))
        {
            return None;
        }
        self.shown = candidate.map(|(id, _)| (id, now));
        Some((candidate.map(|(_, cue)| cue), reason, packet))
    }
}
