//! Instalador/actualizador de radio-subs: consola ES/EN, sin dependencias de
//! runtime (solo Windows: WinHTTP, tar.exe de System32 y ffis del sistema).
use std::ffi::c_void;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use radio_subs_instalador as lib;

const REPO: &str = "Kronik19/radio-subs";
const MAX_PKG: usize = 100 * 1024 * 1024;
const MAX_SIG: usize = 4 * 1024;
const MAX_API: usize = 2 * 1024 * 1024;
const VISE_URL: &str = "https://github.com/letilav0/VISE/releases";
const VISE_APPS_URL: &str = "https://github.com/bagelshootingvertigo/vise-apps/releases/tag/v0.2.0";
const VISE_APPS_SHA: &str = "239d4912ddb58b279d3cd79aacb10146695461269cea0147137e20a062eb92c0";

// ---------------------------------------------------------------- Win32 ffi

type Hinternet = *mut c_void;

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Hinternet;
    fn WinHttpConnect(session: Hinternet, host: *const u16, port: u16, reserved: u32) -> Hinternet;
    fn WinHttpOpenRequest(
        connect: Hinternet,
        verb: *const u16,
        path: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept: *const *const u16,
        flags: u32,
    ) -> Hinternet;
    fn WinHttpSendRequest(
        request: Hinternet,
        headers: *const u16,
        headers_len: u32,
        optional: *const c_void,
        optional_len: u32,
        total_len: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Hinternet, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: Hinternet,
        info: u32,
        name: *const u16,
        buffer: *mut c_void,
        len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpQueryDataAvailable(request: Hinternet, bytes: *mut u32) -> i32;
    fn WinHttpReadData(request: Hinternet, buffer: *mut c_void, to_read: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(handle: Hinternet) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
    fn SetConsoleOutputCP(cp: u32) -> i32;
    fn SetConsoleCP(cp: u32) -> i32;
    fn GetLocalTime(st: *mut SystemTime) -> ();
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
    fn Process32FirstW(snap: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snap: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    fn CloseHandle(h: *mut c_void) -> i32;
}

#[repr(C)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
}

#[repr(C)]
struct ProcessEntry32W {
    size: u32,
    usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    pri: i32,
    flags: u32,
    exe: [u16; 260],
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn game_running() -> bool {
    unsafe {
        let snap = CreateToolhelp32Snapshot(0x2, 0);
        if snap.is_null() || snap as isize == -1 {
            return false;
        }
        let mut e = ProcessEntry32W {
            size: std::mem::size_of::<ProcessEntry32W>() as u32,
            usage: 0,
            pid: 0,
            heap: 0,
            module: 0,
            threads: 0,
            parent: 0,
            pri: 0,
            flags: 0,
            exe: [0; 260],
        };
        let mut found = false;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let len = e.exe.iter().position(|&c| c == 0).unwrap_or(e.exe.len());
            let name = String::from_utf16_lossy(&e.exe[..len]).to_ascii_lowercase();
            if name == "vodka.exe" || name == "game_scarlett_master.exe" {
                found = true;
                break;
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
        found
    }
}

fn http_get(url: &str, max: usize) -> Result<(u16, Vec<u8>), String> {
    if !url.starts_with("https://") {
        return Err("solo HTTPS / HTTPS only".into());
    }
    let rest = &url[8..];
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if host.is_empty() || host.contains('@') {
        return Err("URL no valida / invalid URL".into());
    }
    unsafe {
        let session = WinHttpOpen(
            wide("radio-subs-instalador").as_ptr(),
            0,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if session.is_null() {
            return Err("WinHTTP no disponible".into());
        }
        let connect = WinHttpConnect(session, wide(host).as_ptr(), 443, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err("no se pudo conectar / connect failed".into());
        }
        let req = WinHttpOpenRequest(
            connect,
            wide("GET").as_ptr(),
            wide(path).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0x0080_0000, // WINHTTP_FLAG_SECURE
        );
        let mut result: Result<(u16, Vec<u8>), String> = Err("WinHTTP request failed".into());
        if !req.is_null() {
            let headers = wide("Accept: application/vnd.github+json\r\nUser-Agent: radio-subs-instalador\r\n");
            let ok = WinHttpSendRequest(
                req,
                headers.as_ptr(),
                u32::MAX,
                std::ptr::null(),
                0,
                0,
                0,
            ) != 0
                && WinHttpReceiveResponse(req, std::ptr::null_mut()) != 0;
            if ok {
                let mut status: u32 = 0;
                let mut len = 4u32;
                WinHttpQueryHeaders(
                    req,
                    0x2000_0013, // STATUS_CODE | NUMBER
                    std::ptr::null(),
                    &mut status as *mut u32 as *mut c_void,
                    &mut len,
                    std::ptr::null_mut(),
                );
                let mut body = Vec::new();
                let mut too_big = false;
                loop {
                    let mut avail = 0u32;
                    if WinHttpQueryDataAvailable(req, &mut avail) == 0 || avail == 0 {
                        break;
                    }
                    let mut chunk = vec![0u8; avail as usize];
                    let mut got = 0u32;
                    if WinHttpReadData(
                        req,
                        chunk.as_mut_ptr() as *mut c_void,
                        avail,
                        &mut got,
                    ) == 0
                    {
                        break;
                    }
                    if got == 0 {
                        break;
                    }
                    body.extend_from_slice(&chunk[..got as usize]);
                    if body.len() > max {
                        too_big = true;
                        break;
                    }
                }
                result = if too_big {
                    Err("descarga demasiado grande / download too large".into())
                } else {
                    Ok((status as u16, body))
                };
            }
            WinHttpCloseHandle(req);
        }
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
        result
    }
}

fn http_ok(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let (status, body) = http_get(url, max)?;
    if status != 200 {
        return Err(format!("HTTP {status} en {url}"));
    }
    Ok(body)
}

// ---------------------------------------------------------------- utilidades

struct Log {
    es: bool,
}
impl Log {
    fn p(&self, es: &str, en: &str) {
        println!("{}", if self.es { es } else { en });
    }
}

fn ask(prompt: &str) -> String {
    print!("{prompt}");
    let _ = io::stdout().flush();
    let mut s = String::new();
    if io::stdin().read_line(&mut s).is_err() {
        return String::new();
    }
    s.trim().to_string()
}

fn yes(s: &str) -> bool {
    let l = s.trim().to_lowercase();
    l.starts_with('s') || l.starts_with('y')
}

fn now_id() -> String {
    unsafe {
        let mut st = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            ms: 0,
        };
        GetLocalTime(&mut st);
        format!(
            "{:04}{:02}{:02}{:02}{:02}{:02}{}",
            st.year, st.month, st.day, st.hour, st.minute, st.second, std::process::id() % 1000
        )
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("radio-subs-{tag}-{}", now_id()));
    let _ = fs::remove_dir_all(&d);
    let _ = fs::create_dir_all(&d);
    d
}

fn find_vodka() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let p = PathBuf::from(base).join("VODKA");
    p.is_dir().then_some(p)
}

fn is_reparse(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .map(|m| {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                m.file_attributes() & 0x400 != 0
            }
            #[cfg(not(windows))]
            {
                let _ = m;
                false
            }
        })
        .unwrap_or(false)
}

fn hardlink_count_bad(p: &Path) -> bool {
    let out = Command::new("fsutil")
        .args(["hardlink", "list"])
        .arg(p)
        .output();
    match out {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            text.lines().filter(|l| !l.trim().is_empty()).count() != 1
        }
        _ => true,
    }
}

fn target_ok(p: &Path, es: bool) -> Result<(), String> {
    if !p.exists() && fs::symlink_metadata(p).is_err() {
        return Ok(());
    }
    let meta = fs::symlink_metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
    if meta.is_dir() || is_reparse(p) || hardlink_count_bad(p) {
        return Err(format!(
            "{}: {}",
            if es { "destino no valido" } else { "invalid target" },
            p.display()
        ));
    }
    Ok(())
}

fn copy_file(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(src, dst).map(|_| ()).map_err(|e| format!("{}: {e}", dst.display()))
}

struct PlanItem {
    src: PathBuf,
    dst: PathBuf,
    new: PathBuf,
    bak: PathBuf,
    moved: bool,
    placed: bool,
}

/// All-or-nothing install with backup-aside and rollback (same rules as the PS updater).
fn apply_plan(pairs: Vec<(PathBuf, PathBuf)>, es: bool) -> Result<(), String> {
    let id = format!("{:08x}", now_id().bytes().fold(0u32, |a, b| a.wrapping_mul(31) ^ u32::from(b)));
    for (_, dst) in &pairs {
        target_ok(dst, es)?;
    }
    let mut plan: Vec<PlanItem> = pairs
        .into_iter()
        .map(|(src, dst)| {
            let n = PathBuf::from(format!("{}.rs-new-{id}", dst.display()));
            let b = PathBuf::from(format!("{}.rs-bak-{id}", dst.display()));
            PlanItem { src, dst, new: n, bak: b, moved: false, placed: false }
        })
        .collect();
    let result = (|| -> Result<(), String> {
        for it in &plan {
            fs::copy(&it.src, &it.new).map_err(|e| format!("{}: {e}", it.new.display()))?;
        }
        for it in &mut plan {
            if it.dst.exists() {
                fs::rename(&it.dst, &it.bak).map_err(|e| format!("{}: {e}", it.bak.display()))?;
                it.moved = true;
            }
            fs::rename(&it.new, &it.dst).map_err(|e| format!("{}: {e}", it.dst.display()))?;
            it.placed = true;
        }
        Ok(())
    })();
    if let Err(err) = result {
        let mut bad = Vec::new();
        for it in plan.iter().rev() {
            if it.placed {
                if fs::remove_file(&it.dst).is_err() {
                    bad.push(it.dst.display().to_string());
                }
            }
            if it.moved && fs::rename(&it.bak, &it.dst).is_err() {
                bad.push(it.dst.display().to_string());
            }
            let _ = fs::remove_file(&it.new);
        }
        return Err(if bad.is_empty() {
            format!(
                "{}: {err}",
                if es { "error al instalar; restaurado" } else { "install failed; rolled back" }
            )
        } else {
            format!(
                "{}: {err} ({})",
                if es { "error al instalar y no se pudo restaurar" } else { "install failed, partial restore" },
                bad.join(", ")
            )
        });
    }
    for it in &plan {
        if it.moved {
            let _ = fs::remove_file(&it.bak);
        }
    }
    Ok(())
}

fn validate_extract(out: &Path, tag: &str, es: bool) -> Result<(), String> {
    let mut real: Vec<String> = Vec::new();
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>, es: bool) -> Result<(), String> {
        for e in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            let p = e.path();
            let meta = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if is_reparse(&p) {
                return Err(format!("enlace en el paquete: {rel}"));
            }
            if meta.is_dir() != (rel == "radio-subs") {
                return Err(if es {
                    format!("tipo inesperado en el paquete: {rel}")
                } else {
                    format!("unexpected package type: {rel}")
                });
            }
            if !meta.is_dir() && hardlink_count_bad(&p) {
                return Err(format!("enlace duro en el paquete: {rel}"));
            }
            out.push(rel);
            if meta.is_dir() {
                walk(root, &p, out, es)?;
            }
        }
        Ok(())
    }
    walk(out, out, &mut real, es)?;
    real.sort();
    if real != lib::expected_inventory() {
        return Err(if es {
            "contenido del paquete inesperado".into()
        } else {
            "unexpected package content".into()
        });
    }
    let ver = fs::read_to_string(out.join("radio-subs").join("version.txt"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if ver != tag {
        return Err(if es {
            "version.txt no coincide con la release".into()
        } else {
            "version.txt does not match the release".into()
        });
    }
    Ok(())
}

fn extract_archive(pkg: &Path, dest: &Path) -> Result<(), String> {
    let status = Command::new(r"C:\Windows\System32\tar.exe")
        .args(["-xf", pkg.to_str().unwrap_or(""), "-C", dest.to_str().unwrap_or("")])
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("no se pudo descomprimir / could not extract".into());
    }
    Ok(())
}

fn install_core(pkg: &Path, tag: &str, root: &Path, es: bool) -> Result<(), String> {
    if game_running() {
        return Err(if es {
            "Cierra el juego antes de instalar / Close the game first.".into()
        } else {
            "Close the game before installing.".into()
        });
    }
    let work = temp_dir("x");
    let out = work.join("x");
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let r = (|| -> Result<(), String> {
        extract_archive(pkg, &out)?;
        validate_extract(&out, tag, es)?;
        let mods = root.join("mods");
        fs::create_dir_all(&mods).map_err(|e| e.to_string())?;
        let here = mods.join("radio-subs");
        fs::create_dir_all(&here).map_err(|e| e.to_string())?;
        let mut pairs: Vec<(PathBuf, PathBuf)> = Vec::new();
        pairs.push((out.join("radio-subs.asi"), mods.join("radio-subs.asi")));
        pairs.push((
            out.join("LEEME - README.txt"),
            here.join("LEEME - README.txt"),
        ));
        for f in lib::PACKAGE_FILES {
            if f == "version.txt" {
                continue;
            }
            let dst = here.join(f);
            if (f == "config.ini" || f == "estilo.ini") && dst.exists() {
                target_ok(&dst, es)?;
                continue;
            }
            pairs.push((out.join("radio-subs").join(f), dst));
        }
        pairs.push((
            out.join("radio-subs").join("version.txt"),
            here.join("version.txt"),
        ));
        apply_plan(pairs, es)?;
        // Extract extras + menus from the installed core.
        let installed_asi = mods.join("radio-subs.asi");
        let bytes = fs::read(&installed_asi).map_err(|e| e.to_string())?;
        let extras_dir = here.join("extras");
        lib::extract_extras(&bytes, &extras_dir)?;
        Ok(())
    })();
    let _ = fs::remove_dir_all(&work);
    r
}

fn apply_variant(root: &Path, variant: lib::Variant, _es: bool) -> Result<(), String> {
    let mods = root.join("mods");
    let here = mods.join("radio-subs");
    let cfg = here.join("config.ini");
    let asi = mods.join("radio-subs.asi");
    let bytes = fs::read(&asi).map_err(|e| e.to_string())?;
    let extras = here.join("extras");
    let files = lib::extract_extras(&bytes, &extras)?;
    // Datos de policia incluidos en el payload: siempre al mod, con o sin VISE.
    for name in ["policia-textos.bin", "policia-huellas.bin"] {
        let src = extras.join("data").join(name);
        if src.is_file() {
            copy_file(&src, &here.join(name))?;
        }
    }
    // No dejar una segunda copia de los datos de policia en extras\.
    let _ = fs::remove_dir_all(extras.join("data"));
    lib::write_menus(&cfg, variant.menus_value()).map_err(|e| e.to_string())?;
    let env = lib::detect_env(root);
    let enabled_vise = env.vise && (variant == lib::Variant::Auto || variant.menus_value().contains("vise_"));
    if env.vise && !files.is_empty() {
        // Minimal proxy plugin (the main DLL stays only in mods/).
        let proxy_src = extras.join("proxy/radio-subs-vise.asi");
        if !proxy_src.is_file() {
            return Err("no se pudo instalar el proxy de VISE (falta en extras)".into());
        }
        copy_file(&proxy_src, &root.join("plugins/radio-subs-vise.asi"))?;
        copy_file(
            &extras.join("scripts/radio_subs_settings.luau"),
            &root.join("scripts/radio_subs_settings.luau"),
        )?;
        let libdst = root.join("scripts/lib");
        if let Ok(rd) = fs::read_dir(extras.join("scripts/lib")) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with("ui_kit") && !root.join("scripts/lib").join(&name).exists() {
                    fs::create_dir_all(&libdst).map_err(|e| e.to_string())?;
                    copy_file(&e.path(), &libdst.join(&name))?;
                }
            }
        }
        let env2 = lib::detect_env(root);
        if enabled_vise && !(env2.bridge && env2.script) {
            return Err("no se pudieron copiar los extras de VISE".into());
        }
    }
    lib::migrate_old_plugin(root).map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------- releases

struct Release {
    tag: String,
    pkg_name: String,
    pkg_url: String,
    sig_url: String,
}

fn find_release(es: bool) -> Result<Release, String> {
    let mut best: Option<(lib::Version, Release)> = None;
    for page in 1..=10 {
        let url = format!(
            "https://api.github.com/repos/{REPO}/releases?per_page=100&page={page}"
        );
        let body = http_ok(&url, MAX_API)?;
        let text = String::from_utf8_lossy(&body);
        let json = lib::parse_json(&text)
            .ok_or_else(|| if es { "respuesta de GitHub no valida" } else { "invalid GitHub response" })?;
        let arr = json.as_arr().ok_or("GitHub releases no es lista")?;
        let mut count = 0;
        for r in arr {
            count += 1;
            if r.get("draft").and_then(lib::Json::as_bool) != Some(false) {
                continue;
            }
            let Some(tag) = r.get("tag_name").and_then(lib::Json::as_str) else { continue };
            let Some(ver) = lib::parse_version(tag) else { continue };
            if best.as_ref().is_some_and(|(bv, _)| *bv >= ver) {
                continue;
            }
            let name = format!("radio-subs-{}.rar", &tag[1..]);
            let Some(assets) = r.get("assets").and_then(lib::Json::as_arr) else { continue };
            let names: Vec<String> = assets
                .iter()
                .filter_map(|a| a.get("name").and_then(lib::Json::as_str).map(str::to_string))
                .collect();
            if names.iter().filter(|n| **n == name).count() != 1
                || names.iter().filter(|n| **n == format!("{name}.sig")).count() != 1
            {
                continue;
            }
            let base = format!("https://github.com/{REPO}/releases/download/{tag}/");
            best = Some((
                ver,
                Release {
                    tag: tag.to_string(),
                    pkg_name: name.clone(),
                    pkg_url: format!("{base}{name}"),
                    sig_url: format!("{base}{name}.sig"),
                },
            ));
        }
        if count < 100 {
            break;
        }
    }
    best.map(|(_, r)| r).ok_or_else(|| {
        if es {
            "no hay release firmada publicada".into()
        } else {
            "no signed release found".into()
        }
    })
}

fn local_version(root: &Path) -> Option<String> {
    let p = root.join("mods/radio-subs/version.txt");
    let v = fs::read_to_string(p).ok()?.trim().to_string();
    lib::parse_version(&v).map(|_| v)
}

fn download_verify_install(rel: &Release, root: &Path, variant: lib::Variant, es: bool, log: &Log) -> Result<(), String> {
    let work = temp_dir("dl");
    let r = (|| -> Result<(), String> {
        log.p(
            &format!("Descargando firma y {}...", rel.pkg_name),
            &format!("Downloading signature and {}...", rel.pkg_name),
        );
        let sig_bytes = http_ok(&rel.sig_url, MAX_SIG)?;
        let sig = String::from_utf8_lossy(&sig_bytes).trim().to_string();
        if lib::base64_decode(&sig).map(|b| b.len()) != Some(384) {
            return Err(if es { "firma .sig invalida" } else { "invalid .sig" }.into());
        }
        let pkg_bytes = http_ok(&rel.pkg_url, MAX_PKG)?;
        let hash = lib::hex(&lib::sha256(&pkg_bytes));
        if !lib::verify_package_signature(
            lib::PROD_MOD,
            lib::PROD_EXP,
            &rel.tag,
            &rel.pkg_name,
            &hash,
            &sig,
        ) {
            return Err(if es {
                "FIRMA INCORRECTA: no se instala nada.".into()
            } else {
                "BAD SIGNATURE: nothing installed.".into()
            });
        }
        log.p("Firma del autor correcta. SHA-256:", "Author signature verified. SHA-256:");
        println!("  {hash}");
        let pkg = work.join(&rel.pkg_name);
        fs::write(&pkg, &pkg_bytes).map_err(|e| e.to_string())?;
        install_core(&pkg, &rel.tag, root, es)?;
        apply_variant(root, variant, es)?;
        Ok(())
    })();
    let _ = fs::remove_dir_all(&work);
    r
}

// ---------------------------------------------------------------- dependencias oficiales

fn extract_to_temp(zip: &[u8], tag: &str) -> Result<PathBuf, String> {
    let work = temp_dir(tag);
    let z = work.join("dep.zip");
    fs::write(&z, zip).map_err(|e| e.to_string())?;
    let out = work.join("x");
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    extract_archive(&z, &out)?;
    Ok(out)
}

fn copy_dep_files(plan: Vec<(PathBuf, PathBuf)>, es: bool) -> Result<usize, String> {
    let n = plan.len();
    for (_, dst) in &plan {
        target_ok(dst, es)?;
    }
    apply_plan(plan, es)?;
    Ok(n)
}

fn install_vise_official(root: &Path, es: bool, log: &Log) -> Result<usize, String> {
    let body = http_ok(
        "https://api.github.com/repos/letilav0/VISE/releases/latest",
        MAX_API,
    )?;
    let j = lib::parse_json(&String::from_utf8_lossy(&body)).ok_or("JSON VISE invalido")?;
    if j.get("draft").and_then(lib::Json::as_bool) == Some(true)
        || j.get("prerelease").and_then(lib::Json::as_bool) == Some(true)
    {
        return Err(if es {
            "la ultima release de VISE no es estable".into()
        } else {
            "latest VISE release is not stable".into()
        });
    }
    let assets = j.get("assets").and_then(lib::Json::as_arr).ok_or("sin assets")?;
    let asset = assets
        .iter()
        .find(|a| {
            a.get("name")
                .and_then(lib::Json::as_str)
                .is_some_and(|n| n.ends_with(".zip"))
        })
        .ok_or("VISE no publica zip")?;
    let url = asset.get("browser_download_url").and_then(lib::Json::as_str).unwrap_or("");
    if !url.starts_with("https://github.com/letilav0/VISE/releases/download/") {
        return Err("URL de VISE no oficial".into());
    }
    log.p(&format!("Descargando VISE: {url}"), &format!("Downloading VISE: {url}"));
    let zip = http_ok(url, MAX_PKG)?;
    let hash = lib::hex(&lib::sha256(&zip));
    let digest = asset.get("digest").and_then(lib::Json::as_str).unwrap_or("");
    if let Some(expected) = digest.strip_prefix("sha256:") {
        if !hash.eq_ignore_ascii_case(expected) {
            return Err(format!("SHA-256 de VISE no coincide: {hash}"));
        }
    } else {
        log.p(
            &format!("El autor no publica SHA-256. Hash calculado: {hash}"),
            &format!("Author publishes no SHA-256. Computed hash: {hash}"),
        );
        let r = ask(if es { "Continuar? S/N: " } else { "Continue? Y/N: " });
        if !yes(&r) {
            return Err(if es { "cancelado" } else { "cancelled" }.into());
        }
    }
    let out = extract_to_temp(&zip, "visedep")?;
    let mut plan = Vec::new();
    fn collect(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
        for e in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            let p = e.path();
            let meta = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            if meta.file_type().is_symlink() || is_reparse(&p) {
                return Err("enlace en dependencia".into());
            }
            if meta.is_dir() {
                collect(&p, files)?;
            } else {
                files.push(p);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    collect(&out, &mut files)?;
    for f in files {
        let name = f.file_name().unwrap().to_string_lossy().to_ascii_lowercase();
        let dst = if name == "vise_core.dll" {
            Some(root.join("vise_core.dll"))
        } else if name == "vise-luau.asi" {
            Some(root.join("plugins/vise-luau.asi"))
        } else if name == "ui_kit_atlas.png" || (name.starts_with("ui_kit") && (name.ends_with(".luau") || name.ends_with(".png"))) {
            Some(root.join("scripts/lib").join(f.file_name().unwrap()))
        } else if name == "vise.ini" && !root.join("vise.ini").exists() {
            Some(root.join("vise.ini"))
        } else {
            None
        };
        if let Some(dst) = dst {
            plan.push((f, dst));
        }
    }
    if !plan.iter().any(|(_, d)| d.file_name().is_some_and(|n| n == "vise_core.dll")) {
        return Err("el zip de VISE no trae vise_core.dll".into());
    }
    let n = copy_dep_files(plan, es)?;
    let _ = fs::remove_dir_all(out.parent().unwrap());
    Ok(n)
}

fn install_vise_apps_official(root: &Path, es: bool, log: &Log) -> Result<usize, String> {
    let body = http_ok(
        "https://api.github.com/repos/bagelshootingvertigo/vise-apps/releases/tags/v0.2.0",
        MAX_API,
    )?;
    let j = lib::parse_json(&String::from_utf8_lossy(&body)).ok_or("JSON vise-apps invalido")?;
    let assets = j.get("assets").and_then(lib::Json::as_arr).ok_or("sin assets")?;
    let asset = assets
        .iter()
        .find(|a| a.get("name").and_then(lib::Json::as_str).is_some_and(|n| n.ends_with(".zip")))
        .ok_or("vise-apps 0.2.0 no publica zip")?;
    let url = asset.get("browser_download_url").and_then(lib::Json::as_str).unwrap_or("");
    if !url.starts_with("https://github.com/bagelshootingvertigo/vise-apps/") {
        return Err("URL de vise-apps no oficial".into());
    }
    log.p(&format!("Descargando vise-apps: {url}"), &format!("Downloading vise-apps: {url}"));
    let zip = http_ok(url, MAX_PKG)?;
    let hash = lib::hex(&lib::sha256(&zip));
    if hash != VISE_APPS_SHA {
        return Err(format!("SHA-256 de vise-apps no coincide: {hash}"));
    }
    let out = extract_to_temp(&zip, "vappsdep")?;
    fn find(dir: &Path, name: &str, out: &mut Option<PathBuf>) -> Result<(), String> {
        for e in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            let p = e.path();
            let meta = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            if meta.file_type().is_symlink() || is_reparse(&p) {
                return Err("enlace en dependencia".into());
            }
            if meta.is_dir() {
                find(&p, name, out)?;
            } else if p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name)) {
                *out = Some(p);
            }
        }
        Ok(())
    }
    let mut found = None;
    find(&out, "vise-mod-settings.asi", &mut found)?;
    let src = found.ok_or("el zip no trae vise-mod-settings.asi")?;
    let n = copy_dep_files(vec![(src, root.join("plugins/vise-mod-settings.asi"))], es)?;
    let _ = fs::remove_dir_all(out.parent().unwrap());
    Ok(n)
}

fn offer_dependencies(root: &Path, variant: lib::Variant, es: bool, log: &Log, allow_prompt: bool) {
    if !allow_prompt {
        return;
    }
    let needs_vise = matches!(variant, lib::Variant::Vise | lib::Variant::ViseApps | lib::Variant::Todo);
    let needs_apps = matches!(variant, lib::Variant::ViseApps | lib::Variant::Todo);
    if !needs_vise && !needs_apps {
        return;
    }
    let mut env = lib::detect_env(root);
    if !env.vise {
        log.p(
            "Falta VISE (oficial). Puedes instalarlo ahora desde su release oficial o abrir su pagina.",
            "VISE is missing (official). You can install it now from its official release or open its page.",
        );
        let r = ask(if es {
            "Instalar VISE automaticamente (S) / abrir pagina oficial (A) / omitir (N): "
        } else {
            "Install VISE automatically (Y) / open official page (O) / skip (N): "
        });
        if yes(&r) {
            match install_vise_official(root, es, log) {
                Ok(n) => log.p(&format!("VISE instalado ({n} ficheros)."), &format!("VISE installed ({n} files).")),
                Err(e) => log.p(&format!("No se pudo instalar VISE: {e}"), &format!("Could not install VISE: {e}")),
            }
        } else if r.eq_ignore_ascii_case("a") || r.eq_ignore_ascii_case("o") {
            let _ = Command::new("cmd").args(["/c", "start", "", VISE_URL]).spawn();
        }
        env = lib::detect_env(root);
        if !env.vise && !(needs_apps && !env.vise_apps) {
            return;
        }
    }
    if needs_apps && !env.vise_apps {
        log.p(
            "Falta vise-apps 0.2.0 (oficial). Puedes instalarlo ahora (SHA-256 verificado) o abrir su pagina.",
            "vise-apps 0.2.0 is missing (official). You can install it now (SHA-256 verified) or open its page.",
        );
        let r = ask(if es {
            "Instalar vise-apps automaticamente (S) / abrir pagina oficial (A) / omitir (N): "
        } else {
            "Install vise-apps automatically (Y) / open official page (O) / skip (N): "
        });
        if yes(&r) {
            match install_vise_apps_official(root, es, log) {
                Ok(n) => log.p(&format!("vise-apps instalado ({n} ficheros)."), &format!("vise-apps installed ({n} files).")),
                Err(e) => log.p(&format!("No se pudo instalar vise-apps: {e}"), &format!("Could not install vise-apps: {e}")),
            }
        } else if r.eq_ignore_ascii_case("a") || r.eq_ignore_ascii_case("o") {
            let _ = Command::new("cmd").args(["/c", "start", "", VISE_APPS_URL]).spawn();
        }
    }
}

// ---------------------------------------------------------------- main

fn main() {
    unsafe {
        SetConsoleOutputCP(65001);
        SetConsoleCP(65001);
        let lang = GetUserDefaultUILanguage();
        let es = lang & 0x3ff == 0x0a;
        if let Err(e) = run(es) {
            eprintln!("\nError: {e}");
            std::process::exit(1);
        }
    }
}

fn run(es: bool) -> Result<(), String> {
    let log = Log { es };
    log.p(
        "radio-subs - instalador / actualizador (no firmado con certificado; SmartScreen avisara)",
        "radio-subs - installer / updater (not code-signed; SmartScreen will warn)",
    );
    let args: Vec<String> = std::env::args().collect();
    let arg_val = |flag: &str| -> Option<String> {
        args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned())
    };
    let arg_root = arg_val("--root").map(PathBuf::from);
    let arg_variant = arg_val("--variant");
    let arg_action = arg_val("--accion").or_else(|| arg_val("--action"));
    let auto_yes = args.iter().any(|a| a == "--si" || a == "--yes");
    let root = if let Some(r) = arg_root {
        r
    } else {
        log.p("Carpeta de VODKA (la que contiene vodka.exe):", "VODKA folder (the one with vodka.exe):");
        let default = find_vodka();
        if let Some(d) = &default {
            println!("  [{}] {}", if es { "por defecto" } else { "default" }, d.display());
        }
        let hint = if es {
            "Pulsa Intro para la carpeta por defecto o escribe otra ruta: "
        } else {
            "Press Enter for the default folder or type another path: "
        };
        let typed = ask(hint);
        let p = if typed.is_empty() {
            default.ok_or_else(|| {
                if es {
                    "no se encontro %LOCALAPPDATA%\\VODKA; indica la carpeta".to_string()
                } else {
                    "no %LOCALAPPDATA%\\VODKA found; please type the folder".to_string()
                }
            })?
        } else {
            PathBuf::from(typed.trim_matches('"'))
        };
        if !p.is_dir() {
            return Err(if es {
                format!("la carpeta no existe: {}", p.display())
            } else {
                format!("folder does not exist: {}", p.display())
            });
        }
        p
    };
    if !root.is_dir() {
        return Err(if es { "carpeta de VODKA no valida".into() } else { "invalid VODKA folder".into() });
    }
    println!();
    log.p(&format!("Carpeta de VODKA: {}", root.display()), &format!("VODKA folder: {}", root.display()));
    let env = lib::detect_env(&root);
    println!(
        "VISE={}  ui_kit={}  puente={}  script={}  vise-apps={}",
        env.vise, env.ui_kit, env.bridge, env.script, env.vise_apps
    );
    if env.vise && !env.bridge {
        log.p(
            "Nota: VODKA >=0.7 tambien puede gestionar VISE desde su pestana Mods -> VISE.",
            "Note: VODKA >=0.7 can also manage VISE from its Mods -> VISE tab.",
        );
    }
    let has_mod = root.join("mods/radio-subs/version.txt").is_file();
    let action = if let Some(a) = arg_action {
        if a.starts_with("inst") { "instalar".to_string() } else { "actualizar".to_string() }
    } else {
        log.p("¿Que quieres hacer?", "What do you want to do?");
        log.p("  1) Instalar", "  1) Install");
        log.p("  2) Actualizar", "  2) Update");
        let r = ask(if es { "Opcion [1]: " } else { "Choice [1]: " });
        if r.trim() == "2" { "actualizar".to_string() } else { "instalar".to_string() }
    };
    if action == "actualizar" && !has_mod {
        log.p(
            "No hay una instalacion de radio-subs; usa Instalar.",
            "No radio-subs installation found; use Install.",
        );
    }
    let cfg_path = root.join("mods/radio-subs/config.ini");
    let cfg = fs::read_to_string(&cfg_path).ok();
    let recomm = lib::recommend(&env, cfg.as_deref());
    println!();
    log.p(
        "Elige como quieres configurar radio-subs (antes de descargar nada):",
        "Choose how to configure radio-subs (before downloading anything):",
    );
    for (i, v) in lib::VARIANTS.iter().enumerate() {
        let mark = if *v == recomm {
            if es { " [recomendada / recommended]" } else { " [recommended]" }
        } else {
            ""
        };
        println!("  {}) {}{}", i + 1, lib::describe(*v, es), mark);
    }
    let interactive = arg_variant.is_none() && !auto_yes;
    let variant = if let Some(id) = arg_variant.as_deref() {
        lib::VARIANTS
            .iter()
            .copied()
            .find(|v| v.id() == id)
            .ok_or("unknown --variant")?
    } else {
        let rec_n = lib::VARIANTS.iter().position(|v| *v == recomm).unwrap_or(0) + 1;
        loop {
            let r = ask(&format!(
                "{} [{}-5] ({} = {rec_n}): ",
                if es { "Opcion" } else { "Choice" },
                lib::VARIANTS.len(),
                if es { "Intro" } else { "Enter" }
            ));
            if r.trim().is_empty() {
                break recomm;
            }
            if let Ok(n) = r.trim().parse::<usize>()
                && n >= 1 && n <= lib::VARIANTS.len()
            {
                break lib::VARIANTS[n - 1];
            }
        }
    };
    offer_dependencies(&root, variant, es, &log, interactive);

    let local = local_version(&root);
    let rel = find_release(es)?;
    log.p(&format!("Ultima version publicada: {}", rel.tag), &format!("Latest published version: {}", rel.tag));
    let latest_ver = lib::parse_version(&rel.tag).ok_or("tag invalido")?;
    let need_download = match &local {
        Some(l) => match lib::parse_version(l) {
            Some(lv) => latest_ver > lv,
            None => true,
        },
        None => true,
    };
    if !need_download && local.is_some() {
        log.p(
            "Ya tienes la ultima version: se aplican la via y los extras sin descargar.",
            "Already up to date: route and extras are applied without downloading.",
        );
        apply_variant(&root, variant, es)?;
    } else {
        download_verify_install(&rel, &root, variant, es, &log)?;
        log.p(&format!("Instalado / actualizado a {}.", rel.tag), &format!("Installed / updated to {}.", rel.tag));
    }
    log.p(
        "Recuerda: en el juego, Ajustes > Subtitulos debe estar en Si.",
        "Remember: in game, Settings > Subtitles must be On.",
    );
    Ok(())
}
