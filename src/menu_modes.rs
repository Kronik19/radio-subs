//! Detection of installed VISE/companion mods and the first-run conflict prompt model.
//!
//! `menus=auto` (the default) enables the F4 menu always and the VISE ways only
//! when the files they need are actually installed. Nothing is enabled for a
//! variant that was not installed. Detection only reads file names under the
//! VODKA folder (never the game, never VODKA's process).
use std::path::Path;

use crate::settings_bridge::{Menus, SetError};

/// What was found next to the mod (`<root>/mods/radio-subs/` -> root).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MenuEnv {
    /// VISE itself: `vise.ini`, `vise_core.dll` or `plugins/vise-luau.asi`.
    pub vise: bool,
    /// VISE ui_kit bundle: `scripts/lib/ui_kit.luau` (atlas optional).
    pub ui_kit: bool,
    /// Our VISE bridge plugin: minimal proxy `plugins/radio-subs-vise.asi`
    /// (legacy full copy `plugins/radio-subs.asi` also accepted).
    pub bridge: bool,
    /// Our ui_kit page script: `scripts/radio_subs_settings.luau`.
    pub script: bool,
    /// Third-party vise-apps plugin: `plugins/vise-mod-settings.asi`.
    pub vise_apps_plugin: bool,
    /// Other installed mods known to grab F4 (vise-menu, Kerosene, ViceX, VIper).
    pub f4_owners: Vec<String>,
}

impl MenuEnv {
    pub fn vise_kit_ready(&self) -> bool {
        self.vise && self.ui_kit && self.bridge && self.script
    }
    pub fn vise_apps_ready(&self) -> bool {
        self.vise && self.vise_apps_plugin && self.bridge
    }
    pub fn vise_installed(&self) -> bool {
        self.vise
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Route {
    F4,
    ViseKit,
    ViseApps,
}

impl Route {
    pub fn token(self) -> &'static str {
        match self {
            Self::F4 => "f4",
            Self::ViseKit => "vise_kit",
            Self::ViseApps => "vise_apps",
        }
    }
    pub fn name_en(self) -> &'static str {
        match self {
            Self::F4 => "F4 menu",
            Self::ViseKit => "VISE settings page",
            Self::ViseApps => "vise-apps Mod settings tab",
        }
    }
    pub fn name_es(self) -> &'static str {
        match self {
            Self::F4 => "menú F4",
            Self::ViseKit => "página de ajustes de VISE",
            Self::ViseApps => "pestaña Mod settings de vise-apps",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Conflict {
    /// The configured F4 menu key is used by another installed mod.
    KeyCollision { owners: Vec<String> },
    /// The user explicitly asked for a VISE route whose files are not installed.
    MissingRoute { route: Route },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    SetKey(u8),
    DisableRoute(Route),
    Keep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PromptChoice {
    pub label_es: &'static str,
    pub label_en: &'static str,
    pub choice: Choice,
}

/// Files under `mods/` and `plugins/` that are known to use F4 for their own menu.
const F4_MODS: [(&str, &str); 4] = [
    ("vise-menu.asi", "VISE (vise-menu.asi)"),
    ("kerosene", "Kerosene"),
    ("vicex", "ViceX"),
    ("viper", "VIper"),
];

fn name_has(name: &str, needle: &str) -> bool {
    name.to_ascii_lowercase().contains(needle)
}

/// Scans `mods/` and `plugins/` (depth 3) for files/folders of known F4 mods.
fn scan_f4_owners(root: &Path) -> Vec<String> {
    let mut owners: Vec<String> = Vec::new();
    for dir in ["mods", "plugins"] {
        let base = root.join(dir);
        scan_dir(&base, 0, &mut owners);
    }
    owners.sort();
    owners.dedup();
    owners
}

fn scan_dir(dir: &Path, depth: usize, owners: &mut Vec<String>) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        // Never match our own files (`radio-subs.asi`, `radio-subs/`).
        if lower.contains("radio-subs") || lower.contains("radio_subs") {
            continue;
        }
        for (needle, label) in F4_MODS {
            if name_has(&lower, needle) && !owners.iter().any(|o| o == label) {
                owners.push(label.to_owned());
            }
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        // Only descend into plain folders (skip reparse points).
        if is_dir && !entry.path().is_symlink() && depth < 3 {
            scan_dir(&entry.path(), depth + 1, owners);
        }
    }
}

/// Detects installed components from the VODKA root folder.
pub(crate) fn detect(root: &Path) -> MenuEnv {
    let exists = |rel: &str| root.join(rel).is_file();
    let vise = exists("vise.ini") || exists("vise_core.dll") || exists("plugins/vise-luau.asi");
    let ui_kit = exists("scripts/lib/ui_kit.luau");
    let bridge = exists("plugins/radio-subs-vise.asi") || exists("plugins/radio-subs.asi");
    let script = exists("scripts/radio_subs_settings.luau");
    let vise_apps_plugin = exists("plugins/vise-mod-settings.asi");
    let f4_owners = scan_f4_owners(root);
    MenuEnv { vise, ui_kit, bridge, script, vise_apps_plugin, f4_owners }
}

/// Expands a stored `menus=` selection to the routes actually enabled now.
pub(crate) fn resolve(selection: Menus, env: &MenuEnv) -> Menus {
    Menus {
        auto: false,
        f4: selection.f4 || selection.auto,
        vise_kit: selection.vise_kit || (selection.auto && env.vise_kit_ready()),
        vise_apps: selection.vise_apps || (selection.auto && env.vise_apps_ready()),
    }
}

/// Conflicts worth asking about once. Auto mode never asks for missing optional
/// components: it simply does not enable them.
pub(crate) fn conflicts(
    selection: Menus,
    effective: Menus,
    env: &MenuEnv,
    menu_key_is_f4: bool,
) -> Vec<Conflict> {
    let mut out = Vec::new();
    if effective.f4 && menu_key_is_f4 && !env.f4_owners.is_empty() {
        out.push(Conflict::KeyCollision { owners: env.f4_owners.clone() });
    }
    if !selection.auto || selection.vise_kit {
        if selection.vise_kit && !env.vise_kit_ready() {
            out.push(Conflict::MissingRoute { route: Route::ViseKit });
        }
    }
    if selection.vise_apps && !env.vise_apps_ready() {
        out.push(Conflict::MissingRoute { route: Route::ViseApps });
    }
    out
}

/// Available answers for a conflict. First item is the default (recommended).
pub(crate) fn options(conflict: &Conflict) -> Vec<PromptChoice> {
    match conflict {
        Conflict::KeyCollision { .. } => vec![
            PromptChoice {
                label_es: "Cambiar el menú de radio-subs a F5",
                label_en: "Move the radio-subs menu to F5",
                choice: Choice::SetKey(5),
            },
            PromptChoice {
                label_es: "Cambiar el menú de radio-subs a F6",
                label_en: "Move the radio-subs menu to F6",
                choice: Choice::SetKey(6),
            },
            PromptChoice {
                label_es: "Desactivar el menú F4 (dejar solo las vías de VISE)",
                label_en: "Turn off the F4 menu (keep only the VISE routes)",
                choice: Choice::DisableRoute(Route::F4),
            },
            PromptChoice {
                label_es: "Mantener F4 igualmente (no volver a preguntar)",
                label_en: "Keep F4 anyway (do not ask again)",
                choice: Choice::Keep,
            },
        ],
        Conflict::MissingRoute { route } => vec![
            PromptChoice {
                label_es: "Desactivar esa vía (usar solo lo instalado)",
                label_en: "Turn off that route (use only what is installed)",
                choice: Choice::DisableRoute(*route),
            },
            PromptChoice {
                label_es: "Mantenerla desactivada hasta instalar lo que falta",
                label_en: "Leave it off until the missing files are installed",
                choice: Choice::Keep,
            },
        ],
    }
}

/// Applies one prompt answer to `config.ini` through the settings bridge and
/// marks the prompt as answered (`menu_aviso=1`) so it is not shown again.
pub(crate) fn answer_with(
    choice: Choice,
    effective: Menus,
    mut set: impl FnMut(&str, &str) -> Result<(), SetError>,
) -> Result<(), SetError> {
    match choice {
        Choice::SetKey(n) => {
            set("menu_tecla", &format!("F{n}"))?;
        }
        Choice::DisableRoute(route) => {
            let mut next = effective;
            next.auto = false;
            match route {
                Route::F4 => next.f4 = false,
                Route::ViseKit => next.vise_kit = false,
                Route::ViseApps => next.vise_apps = false,
            }
            set("menus", &next.encode())?;
        }
        Choice::Keep => {}
    }
    set("menu_aviso", "1")
}

pub(crate) fn answer(choice: Choice, effective: Menus) -> Result<(), SetError> {
    answer_with(choice, effective, crate::settings_bridge::set_key)
}

/// Prompt model shared by the notice and conflict dialogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Notice {
    Conflict(Conflict),
    ExtrasHint,
}

impl Notice {
    pub fn title(english: bool) -> &'static str {
        if english { "radio-subs" } else { "radio-subs" }
    }
    pub fn body(&self, english: bool) -> String {
        match self {
            Self::Conflict(Conflict::KeyCollision { owners }) => {
                let who = owners.join(", ");
                if english {
                    format!("The F4 key is already used by another installed mod ({who}). What do you want to do?")
                } else {
                    format!("La tecla F4 ya la usa otro mod instalado ({who}). ¿Qué quieres hacer?")
                }
            }
            Self::Conflict(Conflict::MissingRoute { route }) => {
                let name = if english { route.name_en() } else { route.name_es() };
                if english {
                    format!("The selected route \"{name}\" is not available: its files are not installed. VISE needs VISE 0.6+ and its ui_kit; vise-apps needs vise-mod-settings.asi.")
                } else {
                    format!("La vía seleccionada «{name}» no está disponible: faltan sus ficheros. VISE necesita VISE 0.6+ y su ui_kit; vise-apps necesita vise-mod-settings.asi.")
                }
            }
            Self::ExtrasHint => {
                if english {
                    "New: you can choose how to configure the mod. Run actualizar.cmd again to choose.".into()
                } else {
                    "Nuevo: puedes elegir cómo configurar el mod. Ejecuta actualizar.cmd de nuevo para escoger.".into()
                }
            }
        }
    }
    pub fn options(&self) -> Vec<PromptChoice> {
        match self {
            Self::Conflict(c) => options(c),
            Self::ExtrasHint => vec![PromptChoice {
                label_es: "Entendido (no volver a mostrar)",
                label_en: "Got it (do not show again)",
                choice: Choice::Keep,
            }],
        }
    }
}

/// Returns the notice to display, if any: conflicts first, then the extras hint.
pub(crate) fn pending_notice(
    conflicts: &[Conflict],
    extras_notice: bool,
) -> Option<Notice> {
    conflicts
        .first()
        .cloned()
        .map(Notice::Conflict)
        .or_else(|| extras_notice.then_some(Notice::ExtrasHint))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct Root(std::path::PathBuf);
    impl Root {
        fn new() -> Self {
            let base = std::env::var_os("TMPDIR")
                .or_else(|| std::env::var_os("TEMP"))
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let d = base.join(format!(
                "radio-subs-modes-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("mods/radio-subs")).unwrap();
            std::fs::create_dir_all(d.join("plugins")).unwrap();
            std::fs::create_dir_all(d.join("scripts/lib")).unwrap();
            Self(d)
        }
        fn touch(&self, rel: &str) {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn detects_nothing_on_a_plain_install_and_auto_only_enables_f4() {
        let r = Root::new();
        let env = detect(&r.0);
        assert!(!env.vise && !env.ui_kit && !env.vise_kit_ready() && !env.vise_apps_ready());
        let sel = Menus::auto_mode();
        let eff = resolve(sel, &env);
        assert_eq!((eff.f4, eff.vise_kit, eff.vise_apps), (true, false, false));
        assert!(conflicts(sel, eff, &env, true).is_empty());
    }

    #[test]
    fn auto_enables_vise_kit_only_when_every_file_is_installed() {
        let r = Root::new();
        r.touch("vise_core.dll");
        r.touch("scripts/lib/ui_kit.luau");
        // No bridge plugin copy / no page script yet: not ready.
        let env = detect(&r.0);
        assert!(env.vise && env.ui_kit);
        assert!(!env.vise_kit_ready());
        assert!(!resolve(Menus::auto_mode(), &env).vise_kit);
        r.touch("plugins/radio-subs.asi");
        r.touch("scripts/radio_subs_settings.luau");
        let env = detect(&r.0);
        assert!(env.vise_kit_ready());
        let eff = resolve(Menus::auto_mode(), &env);
        assert!(eff.f4 && eff.vise_kit && !eff.vise_apps);
        // Explicit menus=f4 (no auto) never enables VISE even if installed.
        let explicit = Menus::parse_strict("f4").unwrap();
        let eff = resolve(explicit, &env);
        assert!(eff.f4 && !eff.vise_kit && !eff.vise_apps);
        // The minimal proxy is enough, without duplicating the main DLL.
        let rp = Root::new();
        rp.touch("vise_core.dll");
        rp.touch("scripts/lib/ui_kit.luau");
        rp.touch("plugins/radio-subs-vise.asi");
        rp.touch("scripts/radio_subs_settings.luau");
        let envp = detect(&rp.0);
        assert!(envp.bridge && envp.vise_kit_ready());
        // Legacy full copy keeps working too.
        let rl = Root::new();
        rl.touch("vise_core.dll");
        rl.touch("scripts/lib/ui_kit.luau");
        rl.touch("plugins/radio-subs.asi");
        rl.touch("scripts/radio_subs_settings.luau");
        assert!(detect(&rl.0).vise_kit_ready());
    }

    #[test]
    fn auto_enables_vise_apps_only_when_the_plugin_and_bridge_exist() {
        let r = Root::new();
        r.touch("vise.ini");
        r.touch("plugins/vise-mod-settings.asi");
        // Bridge copy missing: route cannot work, so auto leaves it off.
        let env = detect(&r.0);
        assert!(!env.vise_apps_ready());
        assert!(!resolve(Menus::auto_mode(), &env).vise_apps);
        r.touch("plugins/radio-subs.asi");
        let env = detect(&r.0);
        assert!(env.vise_apps_ready());
        let eff = resolve(Menus::auto_mode(), &env);
        assert!(eff.f4 && eff.vise_apps && !eff.vise_kit);
        // Proxy path enables it too (the normal install layout).
        let rp = Root::new();
        rp.touch("vise.ini");
        rp.touch("plugins/vise-mod-settings.asi");
        rp.touch("plugins/radio-subs-vise.asi");
        assert!(detect(&rp.0).vise_apps_ready());
        // Without VISE the plugin file alone is not enough.
        let r2 = Root::new();
        r2.touch("plugins/vise-mod-settings.asi");
        r2.touch("plugins/radio-subs.asi");
        assert!(!resolve(Menus::auto_mode(), &detect(&r2.0)).vise_apps);
    }

    #[test]
    fn detects_f4_owners_from_mods_and_plugins_but_not_itself() {
        let r = Root::new();
        r.touch("mods/radio-subs.asi");
        r.touch("plugins/radio-subs.asi");
        r.touch("scripts/radio_subs_settings.luau");
        assert!(detect(&r.0).f4_owners.is_empty());
        r.touch("plugins/vise-menu.asi");
        let owners = detect(&r.0).f4_owners;
        assert!(owners.iter().any(|o| o.contains("vise-menu.asi")), "{owners:?}");
        let r2 = Root::new();
        r2.touch("mods/Kerosene/Kerosene.asi");
        assert!(detect(&r2.0).f4_owners.iter().any(|o| o == "Kerosene"));
        let r3 = Root::new();
        r3.touch("mods/vicex.asi");
        r3.touch("plugins/VIper.asi");
        let owners = detect(&r3.0).f4_owners;
        assert!(owners.iter().any(|o| o == "ViceX") && owners.iter().any(|o| o == "VIper"), "{owners:?}");
    }

    #[test]
    fn key_collision_only_triggers_with_f4_menu_enabled_and_key_on_f4() {
        let r = Root::new();
        r.touch("plugins/vise-menu.asi");
        let env = detect(&r.0);
        let sel = Menus::auto_mode();
        let eff = resolve(sel, &env);
        let c = conflicts(sel, eff, &env, true);
        assert!(matches!(&c[..], [Conflict::KeyCollision { owners }] if owners.len() == 1));
        // Custom key avoids the conflict.
        assert!(conflicts(sel, eff, &env, false).is_empty());
        // Disabling the F4 route avoids the key collision.
        let only_vise = Menus::parse_strict("vise_kit").unwrap();
        let eff = resolve(only_vise, &env);
        assert!(!conflicts(only_vise, eff, &env, true)
            .iter()
            .any(|c| matches!(c, Conflict::KeyCollision { .. })));
    }

    #[test]
    fn explicit_missing_route_is_a_conflict_but_auto_simply_disables_it() {
        let r = Root::new();
        let env = detect(&r.0);
        let auto_sel = Menus::auto_mode();
        assert!(conflicts(auto_sel, resolve(auto_sel, &env), &env, true).is_empty());
        let explicit = Menus::parse_strict("f4,vise_kit,vise_apps").unwrap();
        let eff = resolve(explicit, &env);
        let c = conflicts(explicit, eff, &env, true);
        assert_eq!(
            c,
            vec![
                Conflict::MissingRoute { route: Route::ViseKit },
                Conflict::MissingRoute { route: Route::ViseApps },
            ]
        );
        // With vise-apps plugin but no VISE, the explicit route is still missing.
        let r2 = Root::new();
        r2.touch("plugins/vise-mod-settings.asi");
        r2.touch("plugins/radio-subs.asi");
        let env = detect(&r2.0);
        assert_eq!(
            conflicts(explicit, resolve(explicit, &env), &env, true),
            vec![
                Conflict::MissingRoute { route: Route::ViseKit },
                Conflict::MissingRoute { route: Route::ViseApps },
            ]
        );
    }

    #[test]
    fn options_are_bilingual_and_cover_every_choice() {
        let c = Conflict::KeyCollision { owners: vec!["VISE (vise-menu.asi)".into()] };
        let opts = options(&c);
        assert_eq!(opts.len(), 4);
        assert!(matches!(opts[0].choice, Choice::SetKey(5)));
        assert!(matches!(opts[1].choice, Choice::SetKey(6)));
        assert!(matches!(opts[2].choice, Choice::DisableRoute(Route::F4)));
        assert!(matches!(opts[3].choice, Choice::Keep));
        assert!(opts.iter().all(|o| !o.label_es.is_empty() && !o.label_en.is_empty()));
        let miss = options(&Conflict::MissingRoute { route: Route::ViseKit });
        assert_eq!(miss.len(), 2);
        assert!(matches!(miss[0].choice, Choice::DisableRoute(Route::ViseKit)));
        assert!(matches!(miss[1].choice, Choice::Keep));
    }
}
