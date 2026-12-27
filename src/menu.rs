//! Platform-independent settings, positioning and menu state.
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering::Relaxed};

pub(crate) const DEFAULT_MINIMUM: u16 = 1200;
pub(crate) static PODCASTS: AtomicBool = AtomicBool::new(true);
pub(crate) static POLICE: AtomicBool = AtomicBool::new(true);
/// What a subtitle type does while the game shows its own subtitle.
/// Stored as `u8` so the overlay reads the current choice without a lock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum YieldMode {
    /// Move the block aside only if it would cover the native subtitle zone.
    #[default]
    Move = 0,
    /// Hide ours while the native subtitle is up.
    Hide = 1,
    /// Ignore native subtitles entirely.
    Nothing = 2,
}

impl YieldMode {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Hide,
            2 => Self::Nothing,
            _ => Self::Move,
        }
    }

    /// Parse the config values: `apartar`, `1` (hide), `0` (nothing).
    /// Keeps the old boolean spellings for compatibility.
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().to_lowercase();
        if value == "apartar" || value == "apartarse" {
            return Some(Self::Move);
        }
        match flag(&value) {
            Some(true) => Some(Self::Hide),
            Some(false) => Some(Self::Nothing),
            None => None,
        }
    }

    /// Write the canonical value understood by the config parser.
    pub fn encoded(self) -> &'static str {
        match self {
            Self::Move => "apartar",
            Self::Hide => "1",
            Self::Nothing => "0",
        }
    }

    pub fn cycle(self, direction: i32) -> Self {
        let order = [Self::Move, Self::Hide, Self::Nothing];
        let i = order.iter().position(|m| *m == self).unwrap_or(0) as i32;
        order[(i + direction.signum()).rem_euclid(order.len() as i32) as usize]
    }

    pub fn load(cell: &AtomicU8) -> Self {
        Self::from_u8(cell.load(Relaxed))
    }
}

/// Which subtitle channels follow the game's own size/background (and stack
/// together like before). `anclar_juego=todos|podcast|policia|ninguno`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Anchor {
    #[default]
    Todos = 0,
    Podcast = 1,
    Policia = 2,
    Ninguno = 3,
}

impl Anchor {
    /// New selector values plus legacy booleans: 1/si -> todos, 0/no -> ninguno.
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().to_lowercase();
        match value.as_str() {
            "todos" | "todo" | "all" | "both" | "ambos" => Some(Self::Todos),
            "podcast" | "solo_podcast" | "solo podcast" | "podcast_solo" => Some(Self::Podcast),
            "policia" | "policía" | "policia_solo" | "solo_policia" | "solo policía" => {
                Some(Self::Policia)
            }
            "ninguno" | "ningun" | "ningún" | "none" => Some(Self::Ninguno),
            _ => flag(&value).map(|on| if on { Self::Todos } else { Self::Ninguno }),
        }
    }

    pub fn encoded(self) -> &'static str {
        match self {
            Self::Todos => "todos",
            Self::Podcast => "podcast",
            Self::Policia => "policia",
            Self::Ninguno => "ninguno",
        }
    }

    pub fn podcast_anchored(self) -> bool {
        matches!(self, Self::Todos | Self::Podcast)
    }

    pub fn police_anchored(self) -> bool {
        matches!(self, Self::Todos | Self::Policia)
    }

    pub fn anchored(self, channel: Channel) -> bool {
        match channel {
            Channel::Podcast => self.podcast_anchored(),
            Channel::Police => self.police_anchored(),
        }
    }

    pub fn cycle(self, direction: i32) -> Self {
        let order = [Self::Todos, Self::Podcast, Self::Policia, Self::Ninguno];
        let i = order.iter().position(|a| *a == self).unwrap_or(0) as i32;
        order[(i + direction.signum()).rem_euclid(order.len() as i32) as usize]
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// Change only one channel's anchor bit (used by the vise-apps switches).
    pub fn with_podcast(self, on: bool) -> Self {
        match (on, self.police_anchored()) {
            (true, true) => Self::Todos,
            (true, false) => Self::Podcast,
            (false, true) => Self::Policia,
            (false, false) => Self::Ninguno,
        }
    }

    pub fn with_police(self, on: bool) -> Self {
        match (self.podcast_anchored(), on) {
            (true, true) => Self::Todos,
            (false, true) => Self::Policia,
            (true, false) => Self::Podcast,
            (false, false) => Self::Ninguno,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Channel {
    Podcast,
    Police,
}

/// Per-channel manual appearance overrides (`podcast_*` / `policia_*`).
/// `None` inherits the legacy manual values (`menu_*`, `contorno_pct`,
/// `sombra_pct`) so old installations keep their current look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ChannelStyle {
    pub size: Option<f32>,
    pub opacity: Option<u8>,
    pub outline: Option<f32>,
    pub shadow: Option<f32>,
    pub position: Option<[f32; 2]>,
    /// The channel has explicit `*_pos_x/y` keys (even if both are `auto`).
    pub position_set: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct ChannelParse {
    style: ChannelStyle,
    x: Option<f32>,
    y: Option<f32>,
    x_seen: bool,
    y_seen: bool,
    auto: bool,
}

impl ChannelParse {
    fn apply(&mut self, key: &str, value: &str, prefix: &str) -> bool {
        let Some(rest) = key.strip_prefix(prefix) else { return false };
        match rest {
            "tamano" => self.style.size = ranged(value, 0.5, 10.0),
            "fondo_alfa" => self.style.opacity = value.parse().ok(),
            "contorno_pct" => self.style.outline = ranged(value, 0.0, 1.0),
            "sombra_pct" => self.style.shadow = ranged(value, 0.0, 1.0),
            "pos_x" => {
                self.x_seen = true;
                if value.trim().eq_ignore_ascii_case("auto") {
                    self.auto = true;
                } else {
                    self.x = ranged(value, 0.0, 1.0);
                }
            }
            "pos_y" => {
                self.y_seen = true;
                if value.trim().eq_ignore_ascii_case("auto") {
                    self.auto = true;
                } else {
                    self.y = ranged(value, 0.0, 1.0);
                }
            }
            _ => return false,
        }
        true
    }

    fn finish(mut self) -> ChannelStyle {
        self.style.position_set = self.x_seen || self.y_seen;
        self.style.position = if !self.auto {
            match (self.x, self.y) {
                (Some(x), Some(y)) => Some([x, y]),
                _ => None,
            }
        } else {
            None
        };
        self.style
    }
}

/// Language of the menu texts, independent from the subtitle language
/// (`idioma=es|en`, kept in `Settings::english`).
/// `Auto` follows the game/Windows UI language; `Spanish` and `English`
/// pin the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum MenuLanguage {
    #[default]
    Auto = 0,
    Spanish = 1,
    English = 2,
}

impl MenuLanguage {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" | "automatico" | "automático" | "sistema" | "system" => Some(Self::Auto),
            "es" | "spa" | "espanol" | "español" | "spanish" => Some(Self::Spanish),
            "en" | "eng" | "english" | "ingles" | "inglés" => Some(Self::English),
            _ => None,
        }
    }

    pub fn encoded(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Spanish => "es",
            Self::English => "en",
        }
    }

    pub fn cycle(self, direction: i32) -> Self {
        let order = [Self::Auto, Self::Spanish, Self::English];
        let i = order.iter().position(|m| *m == self).unwrap_or(0) as i32;
        order[(i + direction.signum()).rem_euclid(order.len() as i32) as usize]
    }

    /// Whether the interface should be drawn in English.
    /// `Auto` follows the detected UI language (currently Windows UI
    /// language: Spanish -> ES, anything else -> EN; the game prefs block
    /// read by the mod has no verified language field).
    pub fn english(self, ui_english: bool) -> bool {
        match self {
            Self::Auto => ui_english,
            Self::Spanish => false,
            Self::English => true,
        }
    }
}

/// Windows UI language as a fallback for the game language. Primary language
/// id 0x0A (Spanish) gives the Spanish interface; any other UI language falls
/// back to English. Read once and cached; the menu never blocks on it.
pub(crate) fn langid_menu_english(langid: u16) -> bool {
    langid & 0x03ff != 0x0a
}

pub(crate) fn ui_is_english() -> bool {
    static CACHE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHE.get_or_init(|| {
        let langid = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        langid_menu_english(langid)
    })
}

pub(crate) static YIELD_PODCAST: AtomicU8 = AtomicU8::new(YieldMode::Move as u8);
pub(crate) static YIELD_POLICE: AtomicU8 = AtomicU8::new(YieldMode::Move as u8);
pub(crate) static ENGLISH: AtomicBool = AtomicBool::new(false);
pub(crate) static MINIMUM: AtomicU16 = AtomicU16::new(DEFAULT_MINIMUM);
pub(crate) static LANGUAGE_REQUEST: AtomicU8 = AtomicU8::new(0);
pub(crate) static LANGUAGE_ERROR: AtomicBool = AtomicBool::new(false);

pub(crate) const COLOR_KEYS: [&str; 5] = [
    "color_locutor",
    "color_oyente",
    "color_senadora",
    "color_sienna",
    "color_centralita",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Settings {
    pub english: bool,
    /// Interface language only; `english` is the subtitle language.
    pub menu_language: MenuLanguage,
    pub key: i32,
    pub pad: bool,
    pub anchor: Anchor,
    pub names: Option<bool>,
    pub podcasts: bool,
    pub police: bool,
    pub yield_podcast: YieldMode,
    pub yield_police: YieldMode,
    pub minimum: u16,
    /// Legacy manual values (still the fallback for both channels).
    pub size: Option<f32>,
    pub opacity: Option<u8>,
    pub position: Option<[f32; 2]>,
    /// Hidden opt-in: use the old per-role colours from `color_*` keys.
    pub manual_colors: bool,
    pub colors: [Option<[u8; 3]>; 5],
    pub outline: Option<f32>,
    pub shadow: Option<f32>,
    /// New per-channel overrides.
    pub podcast: ChannelStyle,
    pub police_style: ChannelStyle,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            english: false,
            menu_language: MenuLanguage::Auto,
            key: 0x73,
            pad: true,
            anchor: Anchor::Todos,
            names: None,
            podcasts: true,
            police: true,
            yield_podcast: YieldMode::Move,
            yield_police: YieldMode::Move,
            minimum: DEFAULT_MINIMUM,
            size: None,
            opacity: None,
            position: None,
            manual_colors: false,
            colors: [None; 5],
            outline: None,
            shadow: None,
            podcast: ChannelStyle::default(),
            police_style: ChannelStyle::default(),
        }
    }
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

fn ranged(value: &str, low: f32, high: f32) -> Option<f32> {
    value.parse().ok().filter(|v| (low..=high).contains(v))
}

pub(crate) fn rgb(value: &str) -> Option<[u8; 3]> {
    let value = value.trim();
    let value = value.strip_prefix('#').unwrap_or(value);
    if value.len() != 6 || !value.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(value, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

impl Settings {
    pub fn read(config: &str, style: &str) -> Self {
        let mut s = Self::default();
        let (mut legacy_yield, mut yield_podcast, mut yield_police) = (None, None, None);
        let mut config_colors = [None; 5];
        let mut podcast_parse = ChannelParse::default();
        let mut police_parse = ChannelParse::default();
        for (k, v) in entries(config) {
            match k {
                "idioma" => s.english = v.eq_ignore_ascii_case("en"),
                "menu_idioma" => {
                    if let Some(mode) = MenuLanguage::parse(v) {
                        s.menu_language = mode;
                    }
                }
                "menu_tecla" => {
                    let n = v
                        .strip_prefix(['F', 'f'])
                        .and_then(|n| n.parse::<i32>().ok());
                    if let Some(n) = n.filter(|n| (1..=12).contains(n)) {
                        // The old default F3 (0x72) migrates to the new
                        // default F4; any other custom key is respected.
                        let n = if n == 3 { 4 } else { n };
                        s.key = 0x6f + n;
                    }
                }
                "menu_mando" => s.pad = flag(v).unwrap_or(s.pad),
                "anclar_juego" => {
                    if let Some(mode) = Anchor::parse(v) {
                        s.anchor = mode;
                    }
                }
                "nombre_hablante" => s.names = flag(v),
                "subtitulos_podcast" => s.podcasts = flag(v).unwrap_or(s.podcasts),
                "subtitulos_policia" => s.police = flag(v).unwrap_or(s.police),
                "ceder_nativos" => {
                    if let Some(mode) = YieldMode::parse(v) {
                        legacy_yield = Some(mode);
                    }
                }
                "ceder_nativos_podcast" => {
                    if let Some(mode) = YieldMode::parse(v) {
                        yield_podcast = Some(mode);
                    }
                }
                "ceder_nativos_policia" => {
                    if let Some(mode) = YieldMode::parse(v) {
                        yield_police = Some(mode);
                    }
                }
                "duracion_minima_ms" => {
                    s.minimum = v.parse().ok().filter(|n| *n <= 3000).unwrap_or(s.minimum)
                }
                "colores_manuales" => s.manual_colors = flag(v).unwrap_or(s.manual_colors),
                _ => {
                    if podcast_parse.apply(k, v, "podcast_") {
                    } else if police_parse.apply(k, v, "policia_") {
                    } else if let Some(i) = COLOR_KEYS.iter().position(|&key| key == k) {
                        config_colors[i] = rgb(v);
                    }
                }
            }
        }
        // The old key seeds both options; the specific keys win regardless of
        // their order in the file. Missing options now default to `apartar`.
        s.yield_podcast = yield_podcast.or(legacy_yield).unwrap_or(YieldMode::Move);
        s.yield_police = yield_police.or(legacy_yield).unwrap_or(YieldMode::Move);
        let mut style_colors = [None; 5];
        for (k, v) in entries(style) {
            match k {
                "menu_tamano_pct" => s.size = ranged(v, 0.5, 10.0),
                "menu_fondo_alfa" => s.opacity = v.parse().ok(),
                "menu_posicion" => {
                    s.position = v.split_once(',').and_then(|(x, y)| {
                        Some([ranged(x.trim(), 0.0, 1.0)?, ranged(y.trim(), 0.0, 1.0)?])
                    })
                }
                "contorno_pct" => s.outline = ranged(v, 0.0, 1.0),
                "sombra_pct" => s.shadow = ranged(v, 0.0, 1.0),
                _ => {
                    if podcast_parse.apply(k, v, "podcast_") {
                    } else if police_parse.apply(k, v, "policia_") {
                    } else if let Some(i) = COLOR_KEYS.iter().position(|&key| key == k) {
                        style_colors[i] = rgb(v);
                    }
                }
            }
        }
        s.podcast = podcast_parse.finish();
        s.police_style = police_parse.finish();
        // Old per-role colour keys are ignored (and never fail the read)
        // unless the hidden opt-in is enabled.
        if s.manual_colors {
            for i in 0..5 {
                s.colors[i] = style_colors[i].or(config_colors[i]);
            }
        }
        s
    }

    pub fn own_appearance(self, size: f32, alpha: u8) -> (f32, u8) {
        (self.size.unwrap_or(size), self.opacity.unwrap_or(alpha))
    }

    pub fn channel_style(self, channel: Channel) -> ChannelStyle {
        match channel {
            Channel::Podcast => self.podcast,
            Channel::Police => self.police_style,
        }
    }

    pub fn channel_style_mut(&mut self, channel: Channel) -> &mut ChannelStyle {
        match channel {
            Channel::Podcast => &mut self.podcast,
            Channel::Police => &mut self.police_style,
        }
    }

    pub fn channel_size(self, channel: Channel) -> Option<f32> {
        self.channel_style(channel).size.or(self.size)
    }

    pub fn channel_opacity(self, channel: Channel) -> Option<u8> {
        self.channel_style(channel).opacity.or(self.opacity)
    }

    pub fn channel_outline(self, channel: Channel) -> Option<f32> {
        self.channel_style(channel).outline.or(self.outline)
    }

    pub fn channel_shadow(self, channel: Channel) -> Option<f32> {
        self.channel_style(channel).shadow.or(self.shadow)
    }

    pub fn channel_position(self, channel: Channel) -> Option<[f32; 2]> {
        let cs = self.channel_style(channel);
        if cs.position_set { cs.position } else { self.position }
    }

    /// Per-channel appearance: anchored channels use the game's size and
    /// background; independent channels use their own values (inheriting the
    /// legacy manual keys when the new channel keys are absent).
    pub fn appearance_for(
        self,
        channel: Channel,
        game_size: u8,
        game_box: u8,
        size: f32,
        alpha: u8,
        game_alpha: [u8; 2],
    ) -> (f32, u8) {
        let size = self.channel_size(channel).unwrap_or(size);
        let alpha = self.channel_opacity(channel).unwrap_or(alpha);
        if !self.anchor.anchored(channel) {
            return (size, alpha);
        }
        (
            match game_size {
                1 => 2.8,
                2 => 3.4,
                3 => 4.2,
                _ => size,
            },
            match game_box {
                0 => 0,
                1 => game_alpha[0],
                2 => game_alpha[1],
                _ => alpha,
            },
        )
    }

    /// Backwards-compatible helper (podcast channel).
    pub fn appearance(
        self,
        game_size: u8,
        game_box: u8,
        size: f32,
        alpha: u8,
        game_alpha: [u8; 2],
    ) -> (f32, u8) {
        self.appearance_for(Channel::Podcast, game_size, game_box, size, alpha, game_alpha)
    }

    /// First unanchored channel (or podcast while both are anchored); used
    /// for the F4 preview sample and its draggable position.
    pub fn preview_channel(self) -> Channel {
        if !self.anchor.podcast_anchored() {
            Channel::Podcast
        } else if !self.anchor.police_anchored() {
            Channel::Police
        } else {
            Channel::Podcast
        }
    }

    pub fn name_visible(self, game: bool) -> bool {
        self.names.unwrap_or(game)
    }

    /// Interface language in effect (`Auto` follows the Windows UI language
    /// until a reliable game language field is found).
    pub fn menu_english(self) -> bool {
        self.menu_language.english(ui_is_english())
    }

    pub fn publish(self) {
        PODCASTS.store(self.podcasts, Relaxed);
        POLICE.store(self.police, Relaxed);
        YIELD_PODCAST.store(self.yield_podcast as u8, Relaxed);
        YIELD_POLICE.store(self.yield_police as u8, Relaxed);
        ENGLISH.store(self.english, Relaxed);
        MINIMUM.store(self.minimum, Relaxed);
    }

    fn position_pair(position: Option<[f32; 2]>) -> (String, String) {
        match position {
            Some([x, y]) => (format!("{x:.6}"), format!("{y:.6}")),
            None => ("auto".to_owned(), "auto".to_owned()),
        }
    }

    fn encoded_values(self, row: Row) -> Vec<(bool, &'static str, String)> {
        let flag = |v| if v { "1" } else { "0" };
        let config = |k, v: String| vec![(false, k, v)];
        let style = |k, v: String| vec![(true, k, v)];
        let (pos_x, pos_y) = Self::position_pair(self.position_for_channel(row));
        match row {
            Row::Anchor => config("anclar_juego", self.anchor.encoded().into()),
            Row::Names => config("nombre_hablante", self.names.map_or("juego", flag).into()),
            Row::Podcasts => config("subtitulos_podcast", flag(self.podcasts).into()),
            Row::YieldPodcast => config(
                "ceder_nativos_podcast",
                self.yield_podcast.encoded().into(),
            ),
            Row::Police => config("subtitulos_policia", flag(self.police).into()),
            Row::YieldPolice => config(
                "ceder_nativos_policia",
                self.yield_police.encoded().into(),
            ),
            Row::Language => config("idioma", if self.english { "en" } else { "es" }.into()),
            Row::MenuLanguage => config("menu_idioma", self.menu_language.encoded().into()),
            Row::Minimum => config("duracion_minima_ms", self.minimum.to_string()),
            Row::PodcastSize => match self.podcast.size {
                Some(v) => style("podcast_tamano", format!("{v:.1}")),
                None => vec![],
            },
            Row::PodcastOpacity => match self.podcast.opacity {
                Some(v) => style("podcast_fondo_alfa", v.to_string()),
                None => vec![],
            },
            Row::PodcastOutline => match self.podcast.outline {
                Some(v) => style("podcast_contorno_pct", format!("{v:.2}")),
                None => vec![],
            },
            Row::PodcastShadow => match self.podcast.shadow {
                Some(v) => style("podcast_sombra_pct", format!("{v:.2}")),
                None => vec![],
            },
            Row::PodcastMove => vec![
                (true, "podcast_pos_x", pos_x),
                (true, "podcast_pos_y", pos_y),
            ],
            Row::PodcastReset => vec![
                (true, "podcast_pos_x", "auto".into()),
                (true, "podcast_pos_y", "auto".into()),
            ],
            Row::PoliceSize => match self.police_style.size {
                Some(v) => style("policia_tamano", format!("{v:.1}")),
                None => vec![],
            },
            Row::PoliceOpacity => match self.police_style.opacity {
                Some(v) => style("policia_fondo_alfa", v.to_string()),
                None => vec![],
            },
            Row::PoliceOutline => match self.police_style.outline {
                Some(v) => style("policia_contorno_pct", format!("{v:.2}")),
                None => vec![],
            },
            Row::PoliceShadow => match self.police_style.shadow {
                Some(v) => style("policia_sombra_pct", format!("{v:.2}")),
                None => vec![],
            },
            Row::PoliceMove => vec![
                (true, "policia_pos_x", pos_x),
                (true, "policia_pos_y", pos_y),
            ],
            Row::PoliceReset => vec![
                (true, "policia_pos_x", "auto".into()),
                (true, "policia_pos_y", "auto".into()),
            ],
            Row::Close => vec![],
        }
    }

    fn position_for_channel(self, row: Row) -> Option<[f32; 2]> {
        match row.channel() {
            Some(channel) => self.channel_position(channel),
            None => None,
        }
    }

    #[cfg(test)]
    fn encoded(self, row: Row) -> Option<(bool, &'static str, String)> {
        self.encoded_values(row).into_iter().next()
    }
}

/// Change only the selected key, preserving unrelated options, sections and author comments.
pub(crate) fn upsert(input: &str, key: &str, value: &str) -> String {
    let body = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut out = String::with_capacity(input.len() + key.len() + value.len() + 4);
    if body.len() != input.len() {
        out.push('\u{feff}');
    }
    let mut found = false;
    for line in body.split_inclusive('\n') {
        if entries(line).next().is_some_and(|(k, _)| k == key) {
            out.push_str(key);
            out.push('=');
            out.push_str(value);
            out.push_str(&line[line.trim_end_matches(['\r', '\n']).len()..]);
            found = true;
        } else {
            out.push_str(line);
        }
    }
    if !found {
        let eol = if body.contains("\r\n") { "\r\n" } else { "\n" };
        if !body.is_empty() && !body.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(key);
        out.push('=');
        out.push_str(value);
        out.push_str(eol);
    }
    out
}

fn read_ini(path: &Path) -> io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

/// Same-directory rename replaces the file atomically on Windows. Do not truncate the INI.
fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let tmp = path.with_extension(format!("ini.{}.tmp", std::process::id()));
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
}

const LEGACY_KEY_BACKUP: &str = "config.ini.antes-f4";

/// Whether the config file still carries the old default `menu_tecla=F3`.
fn has_legacy_default_key(config: &str) -> bool {
    entries(config).any(|(k, v)| {
        k == "menu_tecla" && v.trim().strip_prefix(['F', 'f']) == Some("3")
    })
}

/// Persist the F3→F4 migration once, keeping an untouched copy.
fn migrate_legacy_key(dir: &Path, config: &str) {
    if !has_legacy_default_key(config) {
        return;
    }
    let path = dir.join("config.ini");
    let backup = dir.join(LEGACY_KEY_BACKUP);
    let updated = upsert(config, "menu_tecla", "F4");
    let result = (|| -> io::Result<()> {
        if !backup.exists() {
            std::fs::write(&backup, config)?;
        }
        if updated != config {
            write_atomic(&path, &updated)?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => tracing::info!(
            "radio-subs: menu_tecla F3 migrada a F4 (copia en {LEGACY_KEY_BACKUP})"
        ),
        Err(e) => tracing::warn!(%e, "radio-subs: no pude migrar menu_tecla F3 a F4"),
    }
}

pub(crate) struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn open(dir: PathBuf) -> (Self, Settings) {
        let read = |name| {
            read_ini(&dir.join(name)).unwrap_or_else(|e| {
                tracing::warn!(%name, %e, "radio-subs: no pude leer opciones");
                String::new()
            })
        };
        let config = read("config.ini");
        let settings = Settings::read(&config, &read("estilo.ini"));
        settings.publish();
        migrate_legacy_key(&dir, &config);
        (Self { dir }, settings)
    }

    pub fn save(&self, settings: Settings, row: Row) -> io::Result<()> {
        for (style, key, value) in settings.encoded_values(row) {
            let path = self
                .dir
                .join(if style { "estilo.ini" } else { "config.ini" });
            let old = read_ini(&path)?;
            let new = upsert(&old, key, &value);
            if new != old {
                write_atomic(&path, &new)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn fraction(point: [i32; 2], client: [i32; 2]) -> [f32; 2] {
    std::array::from_fn(|i| (point[i] as f32 / client[i].max(1) as f32).clamp(0.0, 1.0))
}

pub(crate) fn place(
    position: Option<[f32; 2]>,
    client: [i32; 2],
    caption: [i32; 2],
    inset: i32,
) -> [i32; 2] {
    let space = |i: usize| (client[i] - caption[i]).max(0);
    position.map_or_else(
        || [space(0) / 2, (space(1) - inset).max(0)],
        |p| {
            std::array::from_fn(|i| {
                ((p[i] * client[i] as f32).round() as i32 - caption[i] / 2).clamp(0, space(i))
            })
        },
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Row {
    #[default]
    Anchor,
    Names,
    Language,
    Minimum,
    Podcasts,
    YieldPodcast,
    PodcastSize,
    PodcastOpacity,
    PodcastOutline,
    PodcastShadow,
    PodcastMove,
    PodcastReset,
    Police,
    YieldPolice,
    PoliceSize,
    PoliceOpacity,
    PoliceOutline,
    PoliceShadow,
    PoliceMove,
    PoliceReset,
    MenuLanguage,
    Close,
}

/// Visual and keyboard order: grouped by sections.
pub(crate) const ROWS: [Row; 22] = [
    Row::Anchor,
    Row::Names,
    Row::Language,
    Row::Minimum,
    Row::Podcasts,
    Row::YieldPodcast,
    Row::PodcastSize,
    Row::PodcastOpacity,
    Row::PodcastOutline,
    Row::PodcastShadow,
    Row::PodcastMove,
    Row::PodcastReset,
    Row::Police,
    Row::YieldPolice,
    Row::PoliceSize,
    Row::PoliceOpacity,
    Row::PoliceOutline,
    Row::PoliceShadow,
    Row::PoliceMove,
    Row::PoliceReset,
    Row::MenuLanguage,
    Row::Close,
];

impl Row {
    pub fn channel(self) -> Option<Channel> {
        match self {
            Row::PodcastSize
            | Row::PodcastOpacity
            | Row::PodcastOutline
            | Row::PodcastShadow
            | Row::PodcastMove
            | Row::PodcastReset => Some(Channel::Podcast),
            Row::PoliceSize
            | Row::PoliceOpacity
            | Row::PoliceOutline
            | Row::PoliceShadow
            | Row::PoliceMove
            | Row::PoliceReset => Some(Channel::Police),
            _ => None,
        }
    }

    /// Per-channel own rows only appear while that channel is unanchored.
    pub fn visible(self, anchor: Anchor) -> bool {
        match self.channel() {
            Some(channel) => !anchor.anchored(channel),
            None => true,
        }
    }

    pub fn enabled(self, anchor: Anchor) -> bool {
        self.visible(anchor)
    }

    pub fn is_move(self) -> bool {
        matches!(self, Row::PodcastMove | Row::PoliceMove)
    }
}

pub(crate) fn visible_rows(anchor: Anchor) -> Vec<Row> {
    ROWS.into_iter().filter(|row| row.visible(anchor)).collect()
}

#[derive(Default)]
pub(crate) struct Nav {
    pub row: Row,
    pub moving: bool,
}

impl Nav {
    pub fn step(&mut self, step: i32, anchor: Anchor) {
        let order = visible_rows(anchor);
        if order.is_empty() {
            return;
        }
        if step == 0 {
            if !self.row.visible(anchor) {
                self.row = order[0];
            }
            return;
        }
        let at = order.iter().position(|r| *r == self.row);
        let next = match at {
            Some(i) => (i as i32 + step.signum()).rem_euclid(order.len() as i32) as usize,
            None if step > 0 => 0,
            None => order.len() - 1,
        };
        self.row = order[next];
    }
    pub fn activate(&mut self) -> bool {
        match self.row {
            Row::Close => true,
            row if row.is_move() => {
                self.moving = true;
                false
            }
            _ => false,
        }
    }
    pub fn back(&mut self) -> bool {
        !std::mem::take(&mut self.moving)
    }
}

#[derive(Default)]
pub(crate) struct Chord {
    since: Option<u64>,
    latched: bool,
}

impl Chord {
    pub fn sample(&mut self, both: bool, released: bool, now_ms: u64) -> bool {
        if !both {
            self.since = None;
            if released {
                self.latched = false;
            }
            return false;
        }
        let since = *self.since.get_or_insert(now_ms);
        if self.latched || now_ms.saturating_sub(since) < 600 {
            return false;
        }
        self.latched = true;
        true
    }
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
