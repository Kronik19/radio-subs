use super::*;

fn release_asset<'a>(release: &'a lib::Json, name: &str) -> Result<&'a lib::Json, String> {
    let mut matching = release.get("assets").and_then(lib::Json::as_arr).ok_or("sin assets / no assets")?
        .iter().filter(|a| a.get("name").and_then(lib::Json::as_str) == Some(name));
    let asset = matching.next().ok_or("falta el paquete oficial / official package missing")?;
    if matching.next().is_some() { return Err("asset duplicado / duplicate asset".into()); }
    Ok(asset)
}

pub(super) fn vise_asset(release: &lib::Json) -> Result<(String, &str), String> {
    if ["draft", "prerelease"].iter().any(|k| release.get(k).and_then(lib::Json::as_bool) != Some(false)) {
        return Err("VISE: release no estable / release not stable".into());
    }
    let v = release.get("tag_name").and_then(lib::Json::as_str).and_then(|s| s.strip_prefix('v'))
        .ok_or("version VISE no valida / invalid VISE version")?;
    if v.split('.').count() != 3 || v.split('.').any(|n| n.is_empty() || n.len() > 9 || !n.bytes().all(|b| b.is_ascii_digit())) {
        return Err("version VISE no valida / invalid VISE version".into());
    }
    let name = format!("VISE-Runner-Bundle-{v}-windows-x64.zip");
    let hash = release_asset(release, &name)?.get("digest").and_then(lib::Json::as_str)
        .and_then(|s| s.strip_prefix("sha256:")).filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("VISE sin SHA-256 oficial / no official SHA-256")?;
    Ok((name, hash))
}

fn dep_component(s: &str) -> bool {
    !s.is_empty() && !s.ends_with('.') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) && {
        let stem = s.split('.').next().unwrap().to_ascii_uppercase();
        !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") &&
            !((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit())
    }
}

const VISE_REQUIRED: &[&str] = &["xinput1_4.dll", "vise_core.dll", "ViceHook.dll", "vise.ini",
    "vise-bundle.json", "profiles/1.0.2.1.json", "plugins/vise-luau.asi", "scripts/lib/ui_kit.luau"];

pub(super) fn dependency_plan(names: &[String], bundle: Option<&str>) -> Result<Vec<(String, String)>, String> {
    let mut seen = std::collections::BTreeMap::new();
    let mut plan = Vec::new();
    for name in names {
        let dir = name.ends_with('/');
        let path = name.strip_suffix('/').unwrap_or(name);
        if path.len() > 220 || !path.split('/').all(dep_component) || seen.insert(path.to_ascii_lowercase(), dir).is_some() {
            return Err(format!("ruta no valida o duplicada / invalid or duplicate path: {name}"));
        }
        if let Some(base) = bundle {
            if dir && path == base { continue; }
            let rel = path.strip_prefix(base).and_then(|s| s.strip_prefix('/')).ok_or("raiz ZIP inesperada / unexpected ZIP root")?;
            if !dir && (matches!(rel, "xinput1_4.dll" | "vise_core.dll" | "ViceHook.dll" | "vise.ini" | "vise-bundle.json" | "mods/README.txt" | "mods/stream/README.txt") ||
                ["profiles/", "plugins/", "scripts/", "tools/", "licenses/"].iter().any(|prefix| rel.starts_with(prefix))) {
                plan.push((path.into(), rel.into()));
            }
        } else if !dir && path.rsplit('/').next() == Some("vise-mod-settings.asi") {
            plan.push((path.into(), "plugins/vise-mod-settings.asi".into()));
        }
    }
    for path in seen.keys() {
        let mut cur = path.as_str();
        while let Some((parent, _)) = cur.rsplit_once('/') {
            if seen.get(parent) == Some(&false) { return Err("ruta ZIP conflictiva / conflicting ZIP path".into()); }
            cur = parent;
        }
    }
    if bundle.is_some() && VISE_REQUIRED.iter().any(|r| !plan.iter().any(|(_, d)| d == r)) || bundle.is_none() && plan.len() != 1 {
        return Err("contenido oficial incompleto o inesperado / incomplete or unexpected official payload".into());
    }
    Ok(plan)
}

fn archive_list(zip: &Path, verbose: bool) -> Result<String, String> {
    let output = Command::new(system_tar()).arg(if verbose { "-tvf" } else { "-tf" }).arg(zip)
        .output().map_err(|e| e.to_string())?;
    if !output.status.success() { return Err("no se pudo leer ZIP / could not list ZIP".into()); }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn dir_plain(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_dir() || is_reparse(path) { return Err(format!("carpeta no valida / invalid directory: {}", path.display())); }
    Ok(())
}

fn install_dep_zip(zip: &[u8], root: &Path, bundle: Option<&str>, es: bool) -> Result<usize, String> {
    let work = std::env::temp_dir().join(format!("radio-subs-dep-{}-{}", now_id(), std::process::id()));
    fs::create_dir(&work).map_err(|e| e.to_string())?;
    let result = (|| {
        let z = work.join("dep.zip");
        fs::write(&z, zip).map_err(|e| e.to_string())?;
        let names: Vec<_> = archive_list(&z, false)?.lines().map(str::to_string).collect();
        let verbose = archive_list(&z, true)?;
        if verbose.lines().count() != names.len() || verbose.lines().zip(&names).any(|(line, name)| {
            !line.starts_with(if name.ends_with('/') { 'd' } else { '-' }) || !line.ends_with(&format!(" {name}"))
        }) { return Err("tipo de entrada ZIP no valido / invalid ZIP entry type".into()); }
        let mut plan = dependency_plan(&names, bundle)?;
        let out = work.join("x");
        fs::create_dir(&out).map_err(|e| e.to_string())?;
        extract_archive(&z, &out)?;
        if bundle.is_some() {
            fs::write(out.join("ViceHook-default.ini"), b"[keys]\r\nreload_key=145\r\n").map_err(|e| e.to_string())?;
            plan.push(("ViceHook-default.ini".into(), "ViceHook.ini".into()));
            plan.sort_by_key(|(_, destination)| destination == "xinput1_4.dll");
        }
        apply_dep_plan(&out, root, &work, plan, bundle.is_some(), es)
    })();
    let _ = fs::remove_dir_all(&work);
    result
}

// Snapshot any existing targets but never replace them. Only new paths need rollback.
fn apply_dep_plan(out: &Path, root: &Path, work: &Path, plan: Vec<(String, String)>, vise: bool, es: bool) -> Result<usize, String> {
    let root = std::path::absolute(root).map_err(|e| e.to_string())?;
    for ancestor in root.ancestors() { dir_plain(ancestor)?; }
    let mut pending = Vec::new();
    for (from, rel) in plan {
        let src = out.join(from);
        for p in src.parent().unwrap().ancestors().take_while(|p| *p != out) { dir_plain(p)?; }
        let meta = fs::symlink_metadata(&src).map_err(|e| e.to_string())?;
        if !meta.is_file() || is_reparse(&src) || hardlink_count_bad(&src) { return Err("archivo ZIP no regular / non-regular ZIP file".into()); }
        let dest = root.join(&rel);
        for p in dest.parent().unwrap().ancestors().take_while(|p| *p != root) {
            match fs::symlink_metadata(p) {
                Ok(_) => dir_plain(p)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(e.to_string()),
            }
        }
        match fs::symlink_metadata(&dest) {
            Ok(m) => {
                target_ok(&dest, es)?;
                if !m.is_file() { return Err("destino no regular / non-regular target".into()); }
                if vise && matches!(rel.as_str(), "xinput1_4.dll" | "vise_core.dll" | "ViceHook.dll" | "plugins/vise-luau.asi") &&
                    fs::read(&src).map_err(|e| e.to_string())? != fs::read(&dest).map_err(|e| e.to_string())? {
                    return Err(format!("archivo existente incompatible, conservado / incompatible existing file preserved: {rel}"));
                }
                copy_file(&dest, &work.join("backup").join(&rel))?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => pending.push((src, dest)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let mut made_dirs = Vec::new();
    let mut placed = Vec::new();
    let result = (|| {
        if game_running() { return Err("cierra el juego / close the game".into()); }
        for (src, dest) in &pending {
            let mut parents: Vec<_> = dest.parent().unwrap().ancestors().take_while(|p| *p != root).collect();
            parents.reverse();
            for parent in parents {
                match fs::create_dir(parent) {
                    Ok(()) => made_dirs.push(parent),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => dir_plain(parent)?,
                    Err(e) => return Err(e.to_string()),
                }
            }
            let mut input = fs::File::open(src).map_err(|e| e.to_string())?;
            let mut output = fs::OpenOptions::new().write(true).create_new(true).open(dest).map_err(|e| e.to_string())?;
            placed.push(dest);
            io::copy(&mut input, &mut output).and_then(|_| output.sync_all()).map_err(|e| e.to_string())?;
        }
        Ok(placed.len())
    })();
    if result.is_err() {
        let mut failed = false;
        for p in placed.into_iter().rev() { failed |= fs::remove_file(p).is_err(); }
        for p in made_dirs.into_iter().rev() { failed |= fs::remove_dir(p).is_err(); }
        if failed { return result.map_err(|e| format!("{e}; limpieza parcial / partial rollback")); }
    }
    result
}

pub(super) fn install_vise_official(root: &Path, es: bool, log: &Log) -> Result<usize, String> {
    let body = http_ok("https://api.github.com/repos/letilav0/VISE/releases/latest", MAX_API)?;
    let j = lib::parse_json(&String::from_utf8_lossy(&body)).ok_or("JSON VISE invalido")?;
    let (name, hash) = vise_asset(&j)?;
    let tag = j.get("tag_name").and_then(lib::Json::as_str).unwrap();
    let url = format!("{VISE_URL}/download/{tag}/{name}");
    log.p(&format!("Descargando VISE: {name}"), &format!("Downloading VISE: {name}"));
    let zip = http_ok(&url, MAX_PKG)?;
    if !lib::hex(&lib::sha256(&zip)).eq_ignore_ascii_case(hash) {
        return Err("SHA-256 de VISE no coincide / SHA-256 mismatch".into());
    }
    install_dep_zip(&zip, root, name.strip_suffix(".zip"), es)
}

pub(super) fn install_vise_apps_official(root: &Path, es: bool, log: &Log) -> Result<usize, String> {
    let body = http_ok("https://api.github.com/repos/bagelshootingvertigo/vise-apps/releases/tags/v0.2.0", MAX_API)?;
    let j = lib::parse_json(&String::from_utf8_lossy(&body)).ok_or("JSON vise-apps invalido")?;
    let name = "vise-apps-0.2.0.zip";
    release_asset(&j, name)?;
    log.p(&format!("Descargando {name}"), &format!("Downloading {name}"));
    let zip = http_ok(&format!("https://github.com/bagelshootingvertigo/vise-apps/releases/download/v0.2.0/{name}"), MAX_PKG)?;
    if lib::hex(&lib::sha256(&zip)) != VISE_APPS_SHA { return Err("SHA-256 de vise-apps no coincide / SHA-256 mismatch".into()); }
    install_dep_zip(&zip, root, None, es)
}
