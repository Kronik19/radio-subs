//! Single configuration bridge for radio-subs.
//!
//! Every settings surface (the in-game F-key menu, the VISE ui_kit page and
//! vise-apps' Mod settings switches) reads and writes the same `config.ini` and
//! `estilo.ini` keys through this module. The files stay the source of truth:
//! `poll()` re-reads them and publishes changes in hot (no restart needed),
//! `set_key()` validates and updates only the chosen key (preserving comments,
//! BOM and line endings), and `snapshot_json()` exposes the same keys to the
//! VISE bridge.
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::Mutex;

use crate::json_lite;
use crate::menu::{self, Anchor, Channel, Settings, YieldMode, upsert};
use crate::menu_modes::{self, Choice, Conflict, MenuEnv};

pub(crate) const CONFIG_FILE: &str = "config.ini";
pub(crate) const STYLE_FILE: &str = "estilo.ini";

/// Keys owned by the mod in `config.ini`, in canonical order.
pub(crate) const CONFIG_KEYS: [&str; 13] = [
    "idioma",
    "menu_tecla",
    "menu_mando",
    "anclar_juego",
    "nombre_hablante",
    "subtitulos_podcast",
    "subtitulos_policia",
    "ceder_nativos_podcast",
    "ceder_nativos_policia",
    "duracion_minima_ms",
    "menus",
    "menu_aviso",
    "menu_aviso_extras",
];

/// Keys owned by the mod in `estilo.ini`, in canonical order.
pub(crate) const STYLE_KEYS: [&str; 17] = [
    "menu_tamano_pct",
    "menu_fondo_alfa",
    "menu_posicion",
    "contorno_pct",
    "sombra_pct",
    "podcast_tamano",
    "podcast_fondo_alfa",
    "podcast_pos_x",
    "podcast_pos_y",
    "podcast_contorno_pct",
    "podcast_sombra_pct",
    "policia_tamano",
    "policia_fondo_alfa",
    "policia_pos_x",
    "policia_pos_y",
    "policia_contorno_pct",
    "policia_sombra_pct",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetError {
    UnknownKey,
    InvalidValue,
    Io,
}

impl SetError {
    pub fn code(self) -> i32 {
        match self {
            Self::UnknownKey => 1,
            Self::InvalidValue => 2,
            Self::Io => 3,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnknownKey => "unknown_key",
            Self::InvalidValue => "invalid_value",
            Self::Io => "io_error",
        }
    }
}

// ------------------------------------------------------------------ menus

/// Stored `menus=` selection. `auto` enables the F4 menu and each VISE way
/// whose files are installed; explicit tokens enable only those ways.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Menus {
    pub auto: bool,
    pub f4: bool,
    pub vise_kit: bool,
    pub vise_apps: bool,
}

impl Default for Menus {
    /// Missing `menus=` key: automatic mode.
    fn default() -> Self {
        Self::auto_mode()
    }
}

impl Menus {
    pub const fn auto_mode() -> Self {
        Self { auto: true, f4: false, vise_kit: false, vise_apps: false }
    }
    pub const fn all() -> Self {
        Self { auto: false, f4: true, vise_kit: true, vise_apps: true }
    }
    pub const fn none() -> Self {
        Self { auto: false, f4: false, vise_kit: false, vise_apps: false }
    }
    fn from_bits(bits: u8) -> Self {
        Self {
            auto: false,
            f4: bits & 1 != 0,
            vise_kit: bits & 2 != 0,
            vise_apps: bits & 4 != 0,
        }
    }
    pub fn bits(self) -> u8 {
        u8::from(self.f4) | u8::from(self.vise_kit) << 1 | u8::from(self.vise_apps) << 2
    }
    pub fn encode(self) -> String {
        let mut out = Vec::new();
        if self.auto {
            out.push("auto");
        }
        if self.f4 {
            out.push("f4");
        }
        if self.vise_kit {
            out.push("vise_kit");
        }
        if self.vise_apps {
            out.push("vise_apps");
        }
        out.join(",")
    }
    fn token(token: &str, m: &mut Self) -> bool {
        match token.trim().to_ascii_lowercase().as_str() {
            "auto" => {
                m.auto = true;
                true
            }
            "f4" => {
                m.f4 = true;
                true
            }
            "vise_kit" => {
                m.vise_kit = true;
                true
            }
            "vise_apps" => {
                m.vise_apps = true;
                true
            }
            _ => false,
        }
    }
    /// Strict parse used when writing the key: unknown tokens are rejected.
    pub fn parse_strict(value: &str) -> Result<Self, SetError> {
        let mut m = Self::none();
        let mut any = false;
        for token in value.split([',', ';', ' ']).map(str::trim).filter(|t| !t.is_empty()) {
            any = true;
            if !Self::token(token, &mut m) {
                return Err(SetError::InvalidValue);
            }
        }
        let _ = any;
        Ok(m)
    }
    /// Lenient parse for the file: missing key = auto; unknown tokens are
    /// ignored, and a non-empty value with no known token falls back to auto
    /// so a typo never silently disables every menu way.
    pub fn from_config(text: &str) -> Self {
        let mut found = false;
        let mut value = None;
        for (k, v) in entries(text) {
            if k == "menus" {
                found = true;
                value = Some(v.to_owned());
            }
        }
        if !found {
            return Self::auto_mode();
        }
        let value = value.unwrap_or_default();
        if value.trim().is_empty() {
            return Self::none();
        }
        let mut m = Self::none();
        let mut known = false;
        for token in value.split([',', ';', ' ']).map(str::trim).filter(|t| !t.is_empty()) {
            known |= Self::token(token, &mut m);
        }
        if known {
            m
        } else {
            Self::auto_mode()
        }
    }
}

static MENUS: AtomicU8 = AtomicU8::new(1);

fn publish_menus(m: Menus) {
    MENUS.store(m.bits(), Relaxed);
}

pub(crate) fn menus() -> Menus {
    Menus::from_bits(MENUS.load(Relaxed))
}

fn entries(input: &str) -> impl Iterator<Item = (&str, &str)> {
    input
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with([';', '#', '[']) {
                return None;
            }
            line.split_once('=').map(|(k, v)| (k.trim(), v.trim()))
        })
}

fn flag(value: &str) -> Option<bool> {
    match value.to_lowercase().as_str() {
        "1" | "true" | "on" | "si" | "sí" => Some(true),
        "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

// ------------------------------------------------------------------ validation

fn float_text(v: f32, decimals: usize) -> String {
    let mut s = format!("{v:.decimals$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".into();
    }
    s
}

fn parse_f32(value: &str, low: f32, high: f32) -> Option<f32> {
    value
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && (low..=high).contains(v))
}

/// Validates a value for a managed key and returns the canonical text written
/// to the INI file. The canonical spellings stay compatible with
/// `Settings::read` (e.g. `apartar`/`1`/`0`).
pub(crate) fn normalize(key: &str, value: &str) -> Result<String, SetError> {
    let trimmed = value.trim();
    let lower = trimmed.to_ascii_lowercase();
    let bool_text = |v: &str| {
        flag(v)
            .map(|b| if b { "1" } else { "0" }.to_owned())
            .ok_or(SetError::InvalidValue)
    };
    match key {
        "idioma" => match lower.as_str() {
            "es" | "en" => Ok(lower),
            _ => Err(SetError::InvalidValue),
        },
        "menu_tecla" => {
            let n = trimmed
                .strip_prefix(['F', 'f'])
                .and_then(|n| n.parse::<i32>().ok())
                .filter(|n| (1..=12).contains(n))
                .ok_or(SetError::InvalidValue)?;
            Ok(format!("F{n}"))
        }
        "anclar_juego" => Anchor::parse(trimmed)
            .map(|a| a.encoded().to_owned())
            .ok_or(SetError::InvalidValue),
        "menu_mando" | "subtitulos_podcast" | "subtitulos_policia"
        | "colores_manuales" => bool_text(trimmed),
        "nombre_hablante" => match lower.as_str() {
            "juego" | "game" | "auto" => Ok("juego".into()),
            _ => flag(trimmed)
                .map(|b| if b { "si" } else { "no" }.to_owned())
                .ok_or(SetError::InvalidValue),
        },
        "ceder_nativos_podcast" | "ceder_nativos_policia" => match lower.as_str() {
            "apartar" | "apartarse" | "move" => Ok("apartar".into()),
            "ocultar" | "hide" | "1" | "true" | "on" | "si" | "sí" => Ok("1".into()),
            "nada" | "nothing" | "0" | "false" | "off" | "no" => Ok("0".into()),
            _ => Err(SetError::InvalidValue),
        },
        "duracion_minima_ms" => {
            let n = trimmed.parse::<i64>().ok().filter(|n| (0..=3000).contains(n)).ok_or(SetError::InvalidValue)?;
            Ok(n.to_string())
        }
        "menu_tamano_pct" => {
            let v = parse_f32(trimmed, 0.5, 10.0).ok_or(SetError::InvalidValue)?;
            Ok(float_text(v, 2))
        }
        "menu_fondo_alfa" => {
            let n = trimmed.parse::<u16>().ok().filter(|n| *n <= 255).ok_or(SetError::InvalidValue)?;
            Ok(n.to_string())
        }
        "contorno_pct" | "sombra_pct" => {
            let v = parse_f32(trimmed, 0.0, 1.0).ok_or(SetError::InvalidValue)?;
            Ok(float_text(v, 2))
        }
        "podcast_tamano" | "policia_tamano" => {
            let v = parse_f32(trimmed, 0.5, 10.0).ok_or(SetError::InvalidValue)?;
            Ok(float_text(v, 2))
        }
        "podcast_fondo_alfa" | "policia_fondo_alfa" => {
            let n = trimmed.parse::<u16>().ok().filter(|n| *n <= 255).ok_or(SetError::InvalidValue)?;
            Ok(n.to_string())
        }
        "podcast_contorno_pct" | "podcast_sombra_pct" | "policia_contorno_pct"
        | "policia_sombra_pct" => {
            let v = parse_f32(trimmed, 0.0, 1.0).ok_or(SetError::InvalidValue)?;
            Ok(float_text(v, 2))
        }
        "podcast_pos_x" | "podcast_pos_y" | "policia_pos_x" | "policia_pos_y" => {
            if lower == "auto" {
                return Ok("auto".into());
            }
            let v = parse_f32(trimmed, 0.0, 1.0).ok_or(SetError::InvalidValue)?;
            Ok(format!("{v:.6}"))
        }
        "menu_posicion" => {
            if lower == "auto" {
                return Ok("auto".into());
            }
            let (x, y) = trimmed.split_once(',').ok_or(SetError::InvalidValue)?;
            let x = parse_f32(x, 0.0, 1.0).ok_or(SetError::InvalidValue)?;
            let y = parse_f32(y, 0.0, 1.0).ok_or(SetError::InvalidValue)?;
            Ok(format!("{x:.6},{y:.6}"))
        }
        "menus" => Ok(Menus::parse_strict(trimmed)?.encode()),
        "menu_aviso" | "menu_aviso_extras" => bool_text(trimmed),
        _ => Err(SetError::UnknownKey),
    }
}

fn key_file(key: &str) -> Option<&'static str> {
    if CONFIG_KEYS.contains(&key) {
        Some(CONFIG_FILE)
    } else if STYLE_KEYS.contains(&key) {
        Some(STYLE_FILE)
    } else {
        None
    }
}

// ------------------------------------------------------------------ file helpers

fn read_ini(path: &Path) -> io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

static TEMP: AtomicU64 = AtomicU64::new(0);

fn write_ini(path: &Path, text: &str) -> io::Result<()> {
    // Same-directory rename replaces the file atomically on Windows.
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file.ini");
    let tmp = path.with_file_name(format!(
        "{name}.{}.{}.tmp",
        std::process::id(),
        TEMP.fetch_add(1, Relaxed)
    ));
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
}

/// Removes every `key=...` line for the given keys, preserving comments, BOM
/// and the original line endings.
pub(crate) fn remove_keys(input: &str, keys: &[&str]) -> String {
    let body = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut out = String::with_capacity(input.len());
    if body.len() != input.len() {
        out.push('\u{feff}');
    }
    for line in body.split_inclusive('\n') {
        let drop = entries(line).next().is_some_and(|(k, _)| keys.contains(&k));
        if !drop {
            out.push_str(line);
        }
    }
    out
}

// ------------------------------------------------------------------ style defaults

/// Base values from `estilo.ini` used when the menu override keys are unset.
struct StyleBase {
    size: f32,
    opacity: u8,
    outline: f32,
    shadow: f32,
}

fn style_base(style: &str) -> StyleBase {
    let mut base = StyleBase { size: 2.8, opacity: 0, outline: 0.13, shadow: 0.1 };
    let mut background = false;
    let mut background_alpha = 72u8;
    for (k, v) in entries(style) {
        let pct = |low, high| parse_f32(v, low, high);
        match k {
            "tamano" => {
                base.size = match v.to_ascii_lowercase().as_str() {
                    "small" => 2.8,
                    "medium" => 3.4,
                    "large" => 4.2,
                    _ => base.size,
                }
            }
            "tamano_pct" => base.size = pct(0.5, 10.0).unwrap_or(base.size),
            "caja" => background = matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "si" | "on"),
            "caja_alfa" => background_alpha = v.parse().unwrap_or(background_alpha),
            "contorno_pct" => base.outline = pct(0.0, 1.0).unwrap_or(base.outline),
            "sombra_pct" => base.shadow = pct(0.0, 1.0).unwrap_or(base.shadow),
            _ => {}
        }
    }
    base.opacity = if background { background_alpha } else { 0 };
    base
}

// ------------------------------------------------------------------ Bridge

fn root_of(dir: &Path) -> PathBuf {
    dir.parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dir.to_path_buf())
}

pub(crate) struct Bridge {
    dir: PathBuf,
    root: PathBuf,
    env: MenuEnv,
    settings: Settings,
    /// Stored selection from `menus=` (may be `auto`).
    selection: Menus,
    /// Effective routes after resolving `auto` against the installed files.
    menus: Menus,
    config: String,
    style: String,
    last_english: bool,
    generation: u64,
}

impl Bridge {
    pub fn open(dir: PathBuf) -> Self {
        Self::open_with_root(dir, None)
    }
    fn open_with_root(dir: PathBuf, root: Option<PathBuf>) -> Self {
        let root = root.unwrap_or_else(|| root_of(&dir));
        let config = read_ini(&dir.join(CONFIG_FILE)).unwrap_or_default();
        let style = read_ini(&dir.join(STYLE_FILE)).unwrap_or_default();
        let settings = Settings::read(&config, &style);
        let selection = Menus::from_config(&config);
        let env = menu_modes::detect(&root);
        let menus = menu_modes::resolve(selection, &env);
        Self {
            dir,
            root,
            env,
            settings,
            selection,
            menus,
            config,
            style,
            last_english: settings.english,
            generation: 0,
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }
    #[cfg(test)]
    pub fn menus(&self) -> Menus {
        self.menus
    }
    #[cfg(test)]
    pub fn selection(&self) -> Menus {
        self.selection
    }
    #[cfg(test)]
    pub fn environment(&self) -> &MenuEnv {
        &self.env
    }
    #[cfg(test)]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    fn publish(&self) {
        self.settings.publish();
        publish_menus(self.menus);
    }

    fn reflow(&mut self) {
        self.env = menu_modes::detect(&self.root);
        self.menus = menu_modes::resolve(self.selection, &self.env);
    }

    fn config_flag(&self, key: &str) -> bool {
        entries(&self.config)
            .find(|(k, _)| *k == key)
            .and_then(|(_, v)| flag(v))
            .unwrap_or(false)
    }

    /// Unanswered conflicts (first-run prompt) for the current selection.
    pub fn pending_conflicts(&self) -> Vec<Conflict> {
        if self.config_flag("menu_aviso") {
            return Vec::new();
        }
        let key_f4 = self.settings.key == 0x73;
        menu_modes::conflicts(self.selection, self.menus, &self.env, key_f4)
    }

    /// Old-updater update left VISE present but our VISE extras missing: show
    /// the one-time "run actualizar.cmd again" notice.
    pub fn extras_notice_pending(&self) -> bool {
        self.env.vise_installed()
            && !(self.env.bridge && self.env.script)
            && !self.config_flag("menu_aviso_extras")
    }

    pub fn environment_info(&self) -> &MenuEnv {
        &self.env
    }

    fn request_language_if_changed(&mut self) {
        if self.settings.english != self.last_english {
            self.last_english = self.settings.english;
            menu::LANGUAGE_ERROR.store(false, Relaxed);
            menu::LANGUAGE_REQUEST.store(if self.settings.english { 2 } else { 1 }, Relaxed);
        }
    }

    fn reload_from_disk(&mut self) -> bool {
        let config = read_ini(&self.dir.join(CONFIG_FILE)).unwrap_or_default();
        let style = read_ini(&self.dir.join(STYLE_FILE)).unwrap_or_default();
        if config == self.config && style == self.style {
            return false;
        }
        self.config = config;
        self.style = style;
        self.settings = Settings::read(&self.config, &self.style);
        self.selection = Menus::from_config(&self.config);
        self.reflow();
        self.generation = self.generation.wrapping_add(1);
        self.request_language_if_changed();
        self.publish();
        true
    }

    /// Re-reads both INI files; true when anything changed.
    pub fn poll(&mut self) -> bool {
        self.reload_from_disk()
    }

    /// Validates and writes one key atomically, then reloads/publishes.
    pub fn set_key(&mut self, key: &str, value: &str) -> Result<(), SetError> {
        let file = key_file(key).ok_or(SetError::UnknownKey)?;
        let canonical = normalize(key, value)?;
        let path = self.dir.join(file);
        let old = read_ini(&path).map_err(|_| SetError::Io)?;
        let new = upsert(&old, key, &canonical);
        if new != old {
            write_ini(&path, &new).map_err(|_| SetError::Io)?;
            if file == CONFIG_FILE {
                self.config = new;
            } else {
                self.style = new;
            }
            self.settings = Settings::read(&self.config, &self.style);
            self.selection = Menus::from_config(&self.config);
            self.reflow();
            self.generation = self.generation.wrapping_add(1);
            self.request_language_if_changed();
            self.publish();
        }
        Ok(())
    }

    /// Removes the given managed keys (or all managed keys when `keys` is
    /// `None`) so they fall back to the mod's defaults. Comments and unrelated
    /// keys stay untouched.
    pub fn reset(&mut self, keys: Option<&[String]>) -> Result<(), SetError> {
        let mut changed = false;
        for file in [CONFIG_FILE, STYLE_FILE] {
            let owned = if file == CONFIG_FILE { &CONFIG_KEYS[..] } else { &STYLE_KEYS[..] };
            let targets: Vec<&str> = match keys {
                None => owned.to_vec(),
                Some(list) => list
                    .iter()
                    .map(String::as_str)
                    .filter(|k| owned.contains(k))
                    .collect(),
            };
            if targets.is_empty() {
                continue;
            }
            let path = self.dir.join(file);
            let old = read_ini(&path).map_err(|_| SetError::Io)?;
            let new = remove_keys(&old, &targets);
            if new != old {
                write_ini(&path, &new).map_err(|_| SetError::Io)?;
                if file == CONFIG_FILE {
                    self.config = new;
                } else {
                    self.style = new;
                }
                changed = true;
            }
        }
        if changed {
            self.settings = Settings::read(&self.config, &self.style);
            self.selection = Menus::from_config(&self.config);
            self.reflow();
            self.generation = self.generation.wrapping_add(1);
            self.request_language_if_changed();
            self.publish();
        }
        Ok(())
    }

    /// Applies a prompt answer (`SetKey`, `DisableRoute` or `Keep`) and marks
    /// the conflict prompt answered so it is not shown again.
    pub fn answer_prompt(&mut self, choice: Choice, lang: &str) -> Result<(), SetError> {
        let _ = lang;
        let effective = self.menus;
        menu_modes::answer_with(choice, effective, |key, value| self.set_key(key, value))
    }

    /// Dismisses the "run actualizar.cmd again" notice for good.
    pub fn dismiss_extras_notice(&mut self) -> Result<(), SetError> {
        self.set_key("menu_aviso_extras", "1")
    }

    fn yield_value(mode: YieldMode) -> &'static str {
        match mode {
            YieldMode::Move => "apartar",
            YieldMode::Hide => "ocultar",
            YieldMode::Nothing => "nada",
        }
    }

    pub fn snapshot_json(&self, lang: &str) -> String {
        let s = self.settings;
        let base = style_base(&self.style);
        let size = s.size.unwrap_or(base.size);
        let opacity = s.opacity.unwrap_or(base.opacity);
        let outline = s.outline.unwrap_or(base.outline);
        let shadow = s.shadow.unwrap_or(base.shadow);
        let names = match s.names {
            Some(true) => "si",
            Some(false) => "no",
            None => "juego",
        };
        let position = match s.position {
            Some([x, y]) => format!("{x:.6},{y:.6}"),
            None => "auto".into(),
        };
        let axis = |pos: Option<[f32; 2]>, i: usize| match pos {
            Some(p) => float_text(p[i], 6),
            None => "\"auto\"".into(),
        };
        let p_pos = s.channel_position(Channel::Podcast);
        let l_pos = s.channel_position(Channel::Police);
        let p_size = s.channel_size(Channel::Podcast).unwrap_or(base.size);
        let p_opacity = s.channel_opacity(Channel::Podcast).unwrap_or(base.opacity);
        let p_outline = s.channel_outline(Channel::Podcast).unwrap_or(base.outline);
        let p_shadow = s.channel_shadow(Channel::Podcast).unwrap_or(base.shadow);
        let l_size = s.channel_size(Channel::Police).unwrap_or(base.size);
        let l_opacity = s.channel_opacity(Channel::Police).unwrap_or(base.opacity);
        let l_outline = s.channel_outline(Channel::Police).unwrap_or(base.outline);
        let l_shadow = s.channel_shadow(Channel::Police).unwrap_or(base.shadow);
        let key = { (s.key - 0x6f).clamp(0, 12) };
        let key = if (1..=12).contains(&key) { format!("F{key}") } else { "F4".into() };
        let b = |v: bool| if v { "true" } else { "false" }.to_owned();
        let menus_text = if self.selection.auto {
            "auto".to_owned()
        } else {
            self.selection.encode()
        };
        format!(
            concat!(
                "{{\"ok\":true,\"version\":1,\"lang\":{},\"menus\":{{\"f4\":{},\"vise_kit\":{},\"vise_apps\":{},\"auto\":{}}},",
                "\"values\":{{\"idioma\":{},\"menu_tecla\":{},\"menu_mando\":{},\"anclar_juego\":{},",
                "\"nombre_hablante\":{},\"subtitulos_podcast\":{},\"subtitulos_policia\":{},",
                "\"ceder_nativos_podcast\":{},\"ceder_nativos_policia\":{},",
                "\"duracion_minima_ms\":{},\"menus\":{},",
                "\"menu_tamano_pct\":{},\"menu_fondo_alfa\":{},\"menu_posicion\":{},\"contorno_pct\":{},\"sombra_pct\":{},",
                "\"podcast_tamano\":{},\"podcast_fondo_alfa\":{},\"podcast_pos_x\":{},\"podcast_pos_y\":{},",
                "\"podcast_contorno_pct\":{},\"podcast_sombra_pct\":{},",
                "\"policia_tamano\":{},\"policia_fondo_alfa\":{},\"policia_pos_x\":{},\"policia_pos_y\":{},",
                "\"policia_contorno_pct\":{},\"policia_sombra_pct\":{}}}}}"
            ),
            json_lite::quote(lang),
            b(self.menus.f4),
            b(self.menus.vise_kit),
            b(self.menus.vise_apps),
            b(self.selection.auto),
            json_lite::quote(if s.english { "en" } else { "es" }),
            json_lite::quote(&key),
            b(s.pad),
            json_lite::quote(s.anchor.encoded()),
            json_lite::quote(names),
            b(s.podcasts),
            b(s.police),
            json_lite::quote(Self::yield_value(s.yield_podcast)),
            json_lite::quote(Self::yield_value(s.yield_police)),
            s.minimum,
            json_lite::quote(&menus_text),
            float_text(size, 2),
            opacity,
            json_lite::quote(&position),
            float_text(outline, 2),
            float_text(shadow, 2),
            float_text(p_size, 2),
            p_opacity,
            axis(p_pos, 0),
            axis(p_pos, 1),
            float_text(p_outline, 2),
            float_text(p_shadow, 2),
            float_text(l_size, 2),
            l_opacity,
            axis(l_pos, 0),
            axis(l_pos, 1),
            float_text(l_outline, 2),
            float_text(l_shadow, 2),
        )
    }

    #[cfg(test)]
    pub fn parse_snapshot(&self, lang: &str) -> crate::json_lite::Json {
        json_lite::parse(&self.snapshot_json(lang)).expect("snapshot is valid JSON")
    }
}

// ------------------------------------------------------------------ global bridge

static GLOBAL: Mutex<Option<Bridge>> = Mutex::new(None);

/// Initializes the process-wide bridge from the mod's data directory.
pub(crate) fn init(dir: PathBuf) -> Settings {
    let bridge = Bridge::open(dir);
    bridge.publish();
    let settings = bridge.settings();
    *GLOBAL.lock().unwrap_or_else(|e| e.into_inner()) = Some(bridge);
    settings
}

pub(crate) fn is_initialized() -> bool {
    GLOBAL.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Re-reads the INI files and publishes changes; true when anything changed.
pub(crate) fn poll() -> bool {
    let mut guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_mut().is_some_and(Bridge::poll)
}

pub(crate) fn current() -> Settings {
    let guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map_or_else(Settings::default, Bridge::settings)
}

#[cfg(test)]
pub(crate) fn generation() -> u64 {
    let guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map_or(0, Bridge::generation)
}

pub(crate) fn snapshot_json(lang: &str) -> String {
    let guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    match guard.as_ref() {
        Some(b) => b.snapshot_json(lang),
        None => format!(
            "{{\"ok\":false,\"version\":1,\"lang\":{},\"menus\":{{\"f4\":true,\"vise_kit\":false,\"vise_apps\":false,\"auto\":true}},\"values\":{{}}}}",
            json_lite::quote(lang)
        ),
    }
}

pub(crate) fn set_key(key: &str, value: &str) -> Result<(), SetError> {
    let mut guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .as_mut()
        .ok_or(SetError::Io)?
        .set_key(key, value)
}

/// Unanswered conflicts for the overlay prompt.
pub(crate) fn pending_conflicts() -> Vec<Conflict> {
    let guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map(|b| b.pending_conflicts()).unwrap_or_default()
}

pub(crate) fn extras_notice_pending() -> bool {
    let guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().is_some_and(Bridge::extras_notice_pending)
}

/// Applies one answer to the current conflict prompt.
pub(crate) fn answer_prompt(choice: Choice, english: bool) -> Result<(), SetError> {
    let mut guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .as_mut()
        .ok_or(SetError::Io)?
        .answer_prompt(choice, if english { "en" } else { "es" })
}

pub(crate) fn dismiss_extras_notice() -> Result<(), SetError> {
    let mut guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .as_mut()
        .ok_or(SetError::Io)?
        .dismiss_extras_notice()
}

/// Effective menus for the current process (resolved from `menus=auto`).
pub(crate) fn effective_menus() -> Menus {
    menus()
}

/// Environment detection snapshot (tests/diagnostics).
pub(crate) fn environment_info() -> MenuEnv {
    let guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map(|b| b.environment_info().clone()).unwrap_or_default()
}

pub(crate) fn reset(keys: Option<&[String]>) -> Result<(), SetError> {
    let mut guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .as_mut()
        .ok_or(SetError::Io)?
        .reset(keys)
}

/// JSON snapshot for the C exports (language from the subtitle choice).
pub(crate) fn snapshot_json_export() -> String {
    let guard = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    match guard.as_ref() {
        Some(b) => b.snapshot_json(if b.settings().english { "en" } else { "es" }),
        None => {
            let lang = if crate::menu::ui_is_english() { "en" } else { "es" };
            format!(
                "{{\"ok\":false,\"version\":1,\"lang\":{},\"menus\":{{\"f4\":true,\"vise_kit\":false,\"vise_apps\":false,\"auto\":true}},\"values\":{{}}}}",
                json_lite::quote(lang)
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json_lite::Json;
    use std::sync::Arc;

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        crate::TEST_GLOBAL_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }
    static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let base = std::env::var_os("TMPDIR")
                .or_else(|| std::env::var_os("TEMP"))
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let dir = base.join(format!(
                "radio-subs-bridge-{tag}-{}-{}",
                std::process::id(),
                DIR_COUNTER.fetch_add(1, Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write(dir: &Path, name: &str, text: &str) {
        std::fs::write(dir.join(name), text).unwrap();
    }

    #[test]
    fn reads_defaults_and_writes_one_key_preserving_the_rest() {
        let _guard = lock();
        let tmp = TempDir::new("rw");
        write(
            &tmp.0,
            CONFIG_FILE,
            "\u{feff}; comentario\r\nidioma=es\r\nanclar_juego=1\r\n",
        );
        write(&tmp.0, STYLE_FILE, "; estilo\nmenu_tamano_pct=3.4\nfuente=mia.ttf\n");
        let mut b = Bridge::open(tmp.0.clone());
        assert!(!b.settings().english);
        // Missing `menus=` defaults to auto: with no VISE installed, only F4.
        assert_eq!(b.menus(), Menus { auto: false, f4: true, vise_kit: false, vise_apps: false });
        assert_eq!(b.selection(), Menus::auto_mode());
        b.set_key("idioma", "en").unwrap();
        b.set_key("subtitulos_podcast", "0").unwrap();
        b.set_key("ceder_nativos_podcast", "ocultar").unwrap();
        b.set_key("nombre_hablante", "si").unwrap();
        b.set_key("menu_tamano_pct", "4.5").unwrap();
        b.set_key("menu_fondo_alfa", "200").unwrap();
        b.set_key("menu_posicion", "0.25,0.75").unwrap();
        let config = std::fs::read_to_string(tmp.0.join(CONFIG_FILE)).unwrap();
        assert!(config.starts_with('\u{feff}'));
        assert!(config.contains("; comentario\r\n"));
        assert!(config.contains("idioma=en\r\n"));
        assert!(config.contains("subtitulos_podcast=0\r\n"));
        assert!(config.contains("ceder_nativos_podcast=1\r\n"));
        assert!(config.contains("nombre_hablante=si\r\n"));
        let style = std::fs::read_to_string(tmp.0.join(STYLE_FILE)).unwrap();
        assert!(style.contains("fuente=mia.ttf\n"));
        assert!(style.contains("menu_tamano_pct=4.5\n"));
        assert!(style.contains("menu_fondo_alfa=200\n"));
        assert!(style.contains("menu_posicion=0.250000,0.750000\n"));
        let s = b.settings();
        assert!(s.english && !s.podcasts && s.yield_podcast == YieldMode::Hide);
        assert_eq!(s.names, Some(true));
        assert_eq!(s.size, Some(4.5));
        assert_eq!(s.opacity, Some(200));
        assert_eq!(s.position, Some([0.25, 0.75]));
    }

    #[test]
    fn rejects_invalid_values_without_touching_files() {
        let _guard = lock();
        let tmp = TempDir::new("invalid");
        let original = "idioma=es\nmenu_tamano_pct=2.8\n";
        write(&tmp.0, CONFIG_FILE, original);
        write(&tmp.0, STYLE_FILE, "menu_tamano_pct=2.8\n");
        let mut b = Bridge::open(tmp.0.clone());
        let cases = [
            ("no_existe", "1"),
            ("idioma", "fr"),
            ("menu_tecla", "F13"),
            ("menu_tecla", "Escape"),
            ("menu_mando", "quizá"),
            ("nombre_hablante", "quizá"),
            ("ceder_nativos_podcast", "nope"),
            ("duracion_minima_ms", "-1"),
            ("duracion_minima_ms", "3001"),
            ("menu_tamano_pct", "0.4"),
            ("menu_tamano_pct", "10.1"),
            ("menu_tamano_pct", "NaN"),
            ("menu_fondo_alfa", "256"),
            ("menu_fondo_alfa", "-1"),
            ("contorno_pct", "1.1"),
            ("sombra_pct", "inf"),
            ("menu_posicion", "0.5"),
            ("menu_posicion", "0.5,1.5"),
            ("menus", "foo"),
        ];
        for (key, value) in cases {
            let err = b.set_key(key, value).unwrap_err();
            assert!(
                matches!(err, SetError::InvalidValue | SetError::UnknownKey),
                "{key}={value}: {err:?}"
            );
        }
        assert_eq!(std::fs::read_to_string(tmp.0.join(CONFIG_FILE)).unwrap(), original);
        assert_eq!(
            std::fs::read_to_string(tmp.0.join(STYLE_FILE)).unwrap(),
            "menu_tamano_pct=2.8\n"
        );
    }

    #[test]
    fn hot_reload_detects_external_edits_and_requests_language() {
        let _guard = crate::TEST_GLOBAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = TempDir::new("hot");
        write(&tmp.0, CONFIG_FILE, "idioma=es\nsubtitulos_podcast=1\n");
        write(&tmp.0, STYLE_FILE, "");
        let mut b = Bridge::open(tmp.0.clone());
        assert!(!b.poll());
        assert_eq!(b.generation(), 0);
        // Simulate the F-key menu (or another program) editing the file.
        write(&tmp.0, CONFIG_FILE, "idioma=en\nsubtitulos_podcast=0\n");
        menu::LANGUAGE_REQUEST.store(0, Relaxed);
        assert!(b.poll());
        assert!(b.settings().english);
        assert!(!b.settings().podcasts);
        assert_eq!(b.generation(), 1);
        assert_eq!(menu::LANGUAGE_REQUEST.load(Relaxed), 2);
        assert!(!b.poll());
        write(&tmp.0, STYLE_FILE, "menu_fondo_alfa=10\n");
        assert!(b.poll());
        assert_eq!(b.settings().opacity, Some(10));
        assert_eq!(menu::LANGUAGE_REQUEST.load(Relaxed), 2);
        // Setting the same value does not bump the generation.
        b.set_key("idioma", "en").unwrap();
        assert_eq!(b.generation(), 2);
    }

    #[test]
    fn concurrent_writers_keep_both_ini_files_valid() {
        let _guard = lock();
        let tmp = TempDir::new("concurrent");
        write(&tmp.0, CONFIG_FILE, "idioma=es\n");
        write(&tmp.0, STYLE_FILE, "menu_tamano_pct=2.8\n");
        let bridge = Arc::new(Mutex::new(Bridge::open(tmp.0.clone())));
        let mut threads = Vec::new();
        for i in 0..8 {
            let bridge = Arc::clone(&bridge);
            threads.push(std::thread::spawn(move || {
                for n in 0..40 {
                    let value: String = match (i + n) % 4 {
                        0 => (if n % 2 == 0 { "1" } else { "0" }).into(),
                        1 => format!("{}", 100 * ((i + n) % 30)),
                        2 => format!("{}", (i * 17 + n) % 256),
                        _ => ["f4", "f4,vise_kit", "vise_kit,vise_apps", ""][n % 4].into(),
                    };
                    let key = match (i + n) % 4 {
                        0 => "subtitulos_podcast",
                        1 => "duracion_minima_ms",
                        2 => "menu_fondo_alfa",
                        _ => "menus",
                    };
                    bridge.lock().unwrap().set_key(key, &value).unwrap();
                }
            }));
        }
        for t in threads {
            t.join().unwrap();
        }
        let config = std::fs::read_to_string(tmp.0.join(CONFIG_FILE)).unwrap();
        let style = std::fs::read_to_string(tmp.0.join(STYLE_FILE)).unwrap();
        assert!(config.contains("idioma=es"));
        assert!(style.contains("menu_tamano_pct=2.8"));
        // Every line is intact: no interleaved/torn writes.
        for line in config.lines().chain(style.lines()).filter(|l| !l.trim().is_empty()) {
            assert!(line.contains('='), "torn line: {line:?}");
        }
        // Every line is intact: no interleaved/torn writes.
        let reopened = Bridge::open(tmp.0.clone());
        assert!(!reopened.settings().english);
        let leftovers: Vec<_> = std::fs::read_dir(&tmp.0)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn menus_key_parse_defaults_combinations_and_invalid() {
        let _guard = lock();
        assert_eq!(Menus::from_config(""), Menus::auto_mode());
        assert_eq!(Menus::from_config("idioma=es\n"), Menus::auto_mode());
        assert_eq!(Menus::from_config("menus=f4\n"), Menus { f4: true, ..Menus::none() });
        assert_eq!(Menus::from_config("menus=vise_kit\n"), Menus { vise_kit: true, ..Menus::none() });
        assert_eq!(Menus::from_config("menus=f4,vise_apps\n"), Menus { f4: true, vise_apps: true, ..Menus::none() });
        assert_eq!(Menus::from_config("menus=f4, vise_kit ;ise\n"), Menus { f4: true, vise_kit: true, ..Menus::none() });
        assert_eq!(Menus::from_config("menus=\n"), Menus::none());
        assert_eq!(Menus::from_config("menus=desconocido\n"), Menus::auto_mode());
        assert_eq!(Menus::from_config("menus=auto\n"), Menus::auto_mode());
        assert_eq!(Menus::encode(Menus::parse_strict("vise_apps,f4").unwrap()), "f4,vise_apps");
        assert_eq!(Menus::encode(Menus::parse_strict("auto").unwrap()), "auto");
        assert_eq!(Menus::parse_strict(""), Ok(Menus::none()));
        assert_eq!(Menus::parse_strict("f4,bogus"), Err(SetError::InvalidValue));
    }

    #[test]
    fn menus_key_roundtrip_and_generation() {
        let _guard = lock();
        let tmp = TempDir::new("menus");
        write(&tmp.0, CONFIG_FILE, "menus=f4,vise_kit\n");
        let mut b = Bridge::open(tmp.0.clone());
        assert_eq!(b.menus(), Menus { auto: false, f4: true, vise_kit: true, vise_apps: false });
        b.set_key("menus", "vise_apps").unwrap();
        assert_eq!(b.menus(), Menus { auto: false, f4: false, vise_kit: false, vise_apps: true });
        assert!(std::fs::read_to_string(tmp.0.join(CONFIG_FILE)).unwrap().contains("menus=vise_apps\n"));
        assert!(b.set_key("menus", "f4,otro").is_err());
        b.set_key("menus", "").unwrap();
        assert_eq!(b.menus(), Menus::none());
        b.reset(Some(&["menus".to_owned()])).unwrap();
        // Reset to the missing-key default = auto -> F4 with no VISE installed.
        assert_eq!(b.menus(), Menus { auto: false, f4: true, vise_kit: false, vise_apps: false });
        assert_eq!(b.selection(), Menus::auto_mode());
        assert!(!std::fs::read_to_string(tmp.0.join(CONFIG_FILE)).unwrap().contains("menus="));
    }

    #[test]
    fn reset_removes_owned_keys_and_keeps_comments_and_legacy() {
        let _guard = lock();
        let tmp = TempDir::new("reset");
        write(
            &tmp.0,
            CONFIG_FILE,
            "; cabecera\nidioma=en\nceder_nativos=0\nsubtitulos_podcast=0\nmenus=f4\notro=1\n",
        );
        write(&tmp.0, STYLE_FILE, "; nota\nmenu_tamano_pct=5\nfuente=x.ttf\ncontorno_pct=0.5\n");
        let mut b = Bridge::open(tmp.0.clone());
        b.reset(None).unwrap();
        let config = std::fs::read_to_string(tmp.0.join(CONFIG_FILE)).unwrap();
        let style = std::fs::read_to_string(tmp.0.join(STYLE_FILE)).unwrap();
        assert_eq!(config, "; cabecera\nceder_nativos=0\notro=1\n");
        assert_eq!(style, "; nota\nfuente=x.ttf\n");
        assert_eq!(b.menus(), Menus { auto: false, f4: true, vise_kit: false, vise_apps: false });
        assert_eq!(b.selection(), Menus::auto_mode());
        assert!(b.settings().podcasts);
        assert_eq!(b.settings().size, None);
        // A partial reset only touches the listed keys.
        b.set_key("idioma", "en").unwrap();
        b.set_key("subtitulos_podcast", "0").unwrap();
        b.reset(Some(&["idioma".to_owned()])).unwrap();
        let config = std::fs::read_to_string(tmp.0.join(CONFIG_FILE)).unwrap();
        assert!(!config.contains("idioma="));
        assert!(config.contains("subtitulos_podcast=0\n"));
    }

    #[test]
    fn anchor_and_per_channel_style_keys_normalize_and_snapshot() {
        let _guard = lock();
        let tmp = TempDir::new("channel-style");
        write(&tmp.0, CONFIG_FILE, "idioma=es\n");
        write(&tmp.0, STYLE_FILE, "menu_tamano_pct=2.8\n");
        let mut b = Bridge::open(tmp.0.clone());
        // Anchor accepts canonical names and legacy booleans.
        for (input, expected) in [
            ("todos", "todos"),
            ("podcast", "podcast"),
            ("policia", "policia"),
            ("ninguno", "ninguno"),
            ("1", "todos"),
            ("si", "todos"),
            ("0", "ninguno"),
            ("no", "ninguno"),
        ] {
            b.set_key("anclar_juego", input).unwrap();
            assert_eq!(b.settings().anchor.encoded(), expected, "{input}");
        }
        assert!(b.set_key("anclar_juego", "klingon").is_err());
        // Per-channel style keys are validated and written to estilo.ini.
        b.set_key("anclar_juego", "ninguno").unwrap();
        b.set_key("podcast_tamano", "3.5").unwrap();
        b.set_key("podcast_fondo_alfa", "90").unwrap();
        b.set_key("podcast_contorno_pct", "0.15").unwrap();
        b.set_key("podcast_sombra_pct", "0.05").unwrap();
        b.set_key("podcast_pos_x", "0.25").unwrap();
        b.set_key("podcast_pos_y", "0.75").unwrap();
        b.set_key("policia_tamano", "6").unwrap();
        b.set_key("policia_fondo_alfa", "200").unwrap();
        b.set_key("policia_pos_x", "auto").unwrap();
        b.set_key("policia_pos_y", "auto").unwrap();
        let style = std::fs::read_to_string(tmp.0.join(STYLE_FILE)).unwrap();
        assert!(style.contains("podcast_tamano=3.5\n"), "{style}");
        assert!(style.contains("podcast_fondo_alfa=90\n"), "{style}");
        assert!(style.contains("podcast_contorno_pct=0.15\n"), "{style}");
        assert!(style.contains("podcast_sombra_pct=0.05\n"), "{style}");
        assert!(style.contains("podcast_pos_x=0.250000\n"), "{style}");
        assert!(style.contains("policia_tamano=6\n"), "{style}");
        assert!(style.contains("policia_pos_x=auto\n"), "{style}");
        let s = b.settings();
        assert_eq!(s.channel_size(Channel::Podcast), Some(3.5));
        assert_eq!(s.channel_opacity(Channel::Podcast), Some(90));
        assert_eq!(s.channel_outline(Channel::Podcast), Some(0.15));
        assert_eq!(s.channel_shadow(Channel::Podcast), Some(0.05));
        assert_eq!(s.channel_position(Channel::Podcast), Some([0.25, 0.75]));
        assert_eq!(s.channel_size(Channel::Police), Some(6.0));
        assert_eq!(s.channel_position(Channel::Police), None);
        assert_eq!(s.preview_channel(), Channel::Podcast);
        let snap = b.parse_snapshot("es");
        let v = snap.get("values").unwrap();
        assert_eq!(v.get("anclar_juego").and_then(Json::as_str), Some("ninguno"));
        assert_eq!(v.get("podcast_tamano").and_then(Json::as_f64), Some(3.5));
        assert_eq!(v.get("podcast_fondo_alfa").and_then(Json::as_f64), Some(90.0));
        assert_eq!(v.get("podcast_pos_x").and_then(Json::as_f64), Some(0.25));
        assert_eq!(v.get("podcast_pos_y").and_then(Json::as_f64), Some(0.75));
        assert_eq!(v.get("policia_tamano").and_then(Json::as_f64), Some(6.0));
        assert_eq!(v.get("policia_pos_x").and_then(Json::as_str), Some("auto"));
        // Invalid channel values are rejected without touching the files.
        for (key, value) in [
            ("podcast_tamano", "0.4"),
            ("podcast_tamano", "10.1"),
            ("podcast_fondo_alfa", "256"),
            ("podcast_contorno_pct", "1.1"),
            ("podcast_sombra_pct", "-0.1"),
            ("podcast_pos_x", "1.5"),
            ("policia_pos_y", "nope"),
            ("policia_tamano", "NaN"),
        ] {
            assert!(
                matches!(b.set_key(key, value), Err(SetError::InvalidValue)),
                "{key}={value}"
            );
        }
        assert_eq!(std::fs::read_to_string(tmp.0.join(STYLE_FILE)).unwrap(), style);
        // Resetting managed style keys removes channel keys too.
        b.reset(None).unwrap();
        let style = std::fs::read_to_string(tmp.0.join(STYLE_FILE)).unwrap();
        assert!(!style.contains("podcast_"));
        assert!(!style.contains("policia_"));
    }

    #[test]
    fn snapshot_json_has_the_same_keys_and_valid_types() {
        let _guard = lock();
        let tmp = TempDir::new("snapshot");
        write(
            &tmp.0,
            CONFIG_FILE,
            "idioma=es\nnombre_hablante=juego\nsubtitulos_podcast=1\nceder_nativos_podcast=apartar\n",
        );
        write(&tmp.0, STYLE_FILE, "tamano=Medium\ncaja=1\ncaja_alfa=110\n");
        let b = Bridge::open(tmp.0.clone());
        let snap = b.parse_snapshot("es");
        assert_eq!(snap.get("ok").and_then(Json::as_bool), Some(true));
        assert_eq!(snap.get("lang").and_then(Json::as_str), Some("es"));
        assert_eq!(
            snap.get("menus").and_then(|m| m.get("f4")).and_then(Json::as_bool),
            Some(true)
        );
        assert_eq!(
            snap.get("menus").and_then(|m| m.get("auto")).and_then(Json::as_bool),
            Some(true)
        );
        let v = snap.get("values").unwrap();
        assert_eq!(v.get("idioma").and_then(Json::as_str), Some("es"));
        assert_eq!(v.get("nombre_hablante").and_then(Json::as_str), Some("juego"));
        assert_eq!(v.get("subtitulos_podcast").and_then(Json::as_bool), Some(true));
        assert_eq!(v.get("ceder_nativos_podcast").and_then(Json::as_str), Some("apartar"));
        assert_eq!(v.get("menu_tamano_pct").and_then(Json::as_f64), Some(3.4));
        assert_eq!(v.get("menu_fondo_alfa").and_then(Json::as_f64), Some(110.0));
        assert_eq!(v.get("duracion_minima_ms").and_then(Json::as_f64), Some(1200.0));
    }

    #[test]
    fn global_bridge_exports_and_set_errors_are_consistent() {
        let _guard = lock();
        let tmp = TempDir::new("global");
        write(&tmp.0, CONFIG_FILE, "idioma=es\n");
        write(&tmp.0, STYLE_FILE, "");
        let settings = init(tmp.0.clone());
        assert!(!settings.english);
        assert_eq!(generation(), 0);
        assert_eq!(set_key("subtitulos_policia", "0"), Ok(()));
        assert_eq!(generation(), 1);
        assert!(!current().police);
        assert_eq!(set_key("idioma", "xx"), Err(SetError::InvalidValue));
        assert_eq!(set_key("nope", "1"), Err(SetError::UnknownKey));
        let snap = json_lite::parse(&snapshot_json_export()).unwrap();
        assert_eq!(snap.get("ok").and_then(Json::as_bool), Some(true));
        assert_eq!(
            snap.get("values").and_then(|v| v.get("subtitulos_policia")).and_then(Json::as_bool),
            Some(false)
        );
        // External edit is picked up by poll and applies in hot.
        write(&tmp.0, CONFIG_FILE, "idioma=en\n");
        assert!(poll());
        assert!(current().english);
        assert_eq!(generation(), 2);
        assert_eq!(menu::LANGUAGE_REQUEST.load(Relaxed), 2);
        reset(None).unwrap();
        assert!(current().police);
        assert_eq!(current().english, false);
    }

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, b"x").unwrap();
    }

    /// Creates a fake VODKA root with `mods/radio-subs` and returns that dir.
    fn fake_root(tag: &str) -> (TempDir, PathBuf) {
        let tmp = TempDir::new(tag);
        let dir = tmp.0.join("mods").join("radio-subs");
        std::fs::create_dir_all(&dir).unwrap();
        (tmp, dir)
    }

    #[test]
    fn auto_menus_follow_installed_files_and_resolve_in_hot() {
        let _guard = lock();
        let (tmp, dir) = fake_root("auto");
        write(&dir, CONFIG_FILE, "idioma=es\n");
        write(&dir, STYLE_FILE, "");
        // Nothing installed: only F4.
        let b = Bridge::open(dir.clone());
        assert_eq!(b.menus(), Menus { auto: false, f4: true, vise_kit: false, vise_apps: false });
        assert!(b.pending_conflicts().is_empty());
        // Install VISE + ui_kit + bridge + script: auto turns vise_kit on.
        touch(&tmp.0.join("vise.ini"));
        touch(&tmp.0.join("scripts/lib/ui_kit.luau"));
        touch(&tmp.0.join("plugins/radio-subs.asi"));
        touch(&tmp.0.join("scripts/radio_subs_settings.luau"));
        let mut b = Bridge::open(dir.clone());
        assert_eq!(b.menus(), Menus { auto: false, f4: true, vise_kit: true, vise_apps: false });
        // Add vise-apps plugin: auto turns it on too.
        touch(&tmp.0.join("plugins/vise-mod-settings.asi"));
        let mut b2 = Bridge::open(dir.clone());
        assert_eq!(b2.menus(), Menus { auto: false, f4: true, vise_kit: true, vise_apps: true });
        // Explicit menus=f4 ignores installed VISE routes.
        b.set_key("menus", "f4").unwrap();
        assert_eq!(b.menus(), Menus { auto: false, f4: true, vise_kit: false, vise_apps: false });
        assert_eq!(b.selection(), Menus { auto: false, f4: true, vise_kit: false, vise_apps: false });
        // Editing config back to auto is picked up by poll and re-resolved.
        write(&dir, CONFIG_FILE, "idioma=es\nmenus=auto\n");
        assert!(b.poll());
        assert_eq!(b.selection(), Menus::auto_mode());
        assert_eq!(b.menus(), Menus { auto: false, f4: true, vise_kit: true, vise_apps: true });
        let _ = b2;
    }

    #[test]
    fn auto_menus_accept_the_minimal_proxy_bridge() {
        let _guard = lock();
        let (tmp, dir) = fake_root("auto-proxy");
        write(&dir, CONFIG_FILE, "idioma=es\n");
        write(&dir, STYLE_FILE, "");
        touch(&tmp.0.join("vise.ini"));
        touch(&tmp.0.join("scripts/lib/ui_kit.luau"));
        touch(&tmp.0.join("plugins/radio-subs-vise.asi"));
        touch(&tmp.0.join("scripts/radio_subs_settings.luau"));
        touch(&tmp.0.join("plugins/vise-mod-settings.asi"));
        let b = Bridge::open(dir.clone());
        assert!(b.environment().bridge);
        assert_eq!(b.menus(), Menus { auto: false, f4: true, vise_kit: true, vise_apps: true });
        // Proxy + script also suppress the old-updater extras notice.
        assert!(!b.extras_notice_pending());
    }

    #[test]
    fn conflict_prompt_is_shown_once_and_choice_is_saved() {
        let _guard = lock();
        let (tmp, dir) = fake_root("prompt");
        write(&dir, CONFIG_FILE, "idioma=es\n");
        write(&dir, STYLE_FILE, "");
        touch(&tmp.0.join("plugins/vise-menu.asi"));
        let mut b = Bridge::open(dir.clone());
        let conflicts = b.pending_conflicts();
        assert!(matches!(
            &conflicts[..],
            [crate::menu_modes::Conflict::KeyCollision { owners }] if owners.iter().any(|o| o.contains("vise-menu"))
        ));
        // Choose F5: key saved and prompt marked answered.
        b.answer_prompt(Choice::SetKey(5), "es").unwrap();
        let config = std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap();
        assert!(config.contains("menu_tecla=F5"), "{config}");
        assert!(config.contains("menu_aviso=1"), "{config}");
        assert_eq!(b.settings().key, 0x74);
        assert_eq!(b.generation(), 2);
        assert!(b.pending_conflicts().is_empty());
        // Reopen: no prompt even though vise-menu.asi is still present (F5 now).
        let b = Bridge::open(dir.clone());
        assert!(b.pending_conflicts().is_empty());
        // Another key collision prompt: DisableRoute(F4) writes explicit menus without f4.
        write(&dir, CONFIG_FILE, "idioma=es\nmenu_tecla=F4\n");
        let mut b = Bridge::open(dir.clone());
        assert!(!b.pending_conflicts().is_empty());
        b.answer_prompt(Choice::DisableRoute(crate::menu_modes::Route::F4), "es").unwrap();
        let config = std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap();
        assert!(config.contains("menus="), "{config}");
        assert!(!config.contains("f4"), "{config}");
        assert!(config.contains("menu_aviso=1"), "{config}");
        assert!(!b.menus().f4);
        assert!(b.pending_conflicts().is_empty());
        // Keep dismisses without changing the route, and does not ask again.
        write(&dir, CONFIG_FILE, "idioma=es\n");
        let mut b = Bridge::open(dir.clone());
        assert!(!b.pending_conflicts().is_empty());
        b.answer_prompt(Choice::Keep, "es").unwrap();
        assert!(b.menus().f4);
        assert!(b.pending_conflicts().is_empty());
        assert!(std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap().contains("menu_aviso=1"));
    }

    #[test]
    fn extras_notice_appears_once_when_vise_present_but_bridge_and_script_missing() {
        let _guard = lock();
        let (tmp, dir) = fake_root("hint");
        write(&dir, CONFIG_FILE, "idioma=es\nmenus=auto\n");
        write(&dir, STYLE_FILE, "");
        // Old 0.1.3 updater left VISE in place but copied only the core files.
        touch(&tmp.0.join("vise_core.dll"));
        let mut b = Bridge::open(dir.clone());
        assert!(b.extras_notice_pending());
        b.dismiss_extras_notice().unwrap();
        assert!(!b.extras_notice_pending());
        assert!(std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap().contains("menu_aviso_extras=1"));
        assert!(!Bridge::open(dir.clone()).extras_notice_pending());
        // With the VISE extras installed the notice is never shown.
        touch(&tmp.0.join("plugins/radio-subs.asi"));
        touch(&tmp.0.join("scripts/radio_subs_settings.luau"));
        let b = Bridge::open(dir.clone());
        assert!(!b.extras_notice_pending());
        // Without VISE the notice is never shown either.
        let (_tmp2, dir2) = fake_root("hint2");
        write(&dir2, CONFIG_FILE, "idioma=es\n");
        write(&dir2, STYLE_FILE, "");
        let b = Bridge::open(dir2);
        assert!(!b.extras_notice_pending());
    }
}
