# Instalación, variantes y actualización de radio-subs

Público: jugadores y colaboradores (ES arriba; English below).

## 1. Qué es «todo en uno»

El mod tiene **una sola variante universal** con tres formas de ajustes que se pueden combinar:

| Vía | Cómo se usa en el juego | Qué necesita |
| --- | --- | --- |
| **F4** | Menú propio superpuesto (paleta tropical, descripciones, ratón y mando; bloquea cámara y controles del juego mientras está abierto). | Nada más. |
| **VISE** | Página de ajustes con aspecto del juego: **F10** (o LB+RB) → pestaña Mods → *Subtítulos de radio*; **F6** (o LB+cruceta izquierda) → pantalla tipo pausa. | VISE 0.6 o posterior con su `ui_kit` (`scripts/lib/ui_kit*`). |
| **vise-apps** | Pestaña dentro de los **Ajustes del juego** → *Mod settings / Ajustes de mods* → *Subtítulos de radio* (interruptores). | VISE 0.6+ y **vise-apps 0.2.0** (`plugins/vise-mod-settings.asi`). |

- El `.rar` de release contiene **siempre el núcleo**: `radio-subs.asi` y `radio-subs/` (configuración, textos, huellas, actualizador). Es un único paquete firmado compatible con el actualizador antiguo 0.1.2/0.1.3: mismo inventario exacto (`LEEME - README.txt`, `radio-subs.asi`, la carpeta `radio-subs/` y sus 8 ficheros).
- Los **extras** viajan dentro del propio `radio-subs.asi` (un `tar.gz` pegado al final del PE, con footer `[longitud u64 LE][RADIOSUBSXTRAS01]`): los datos de la radio de policía (`data/policia-textos.bin` y `data/policia-huellas.bin`, que se copian siempre a `mods/radio-subs/`), las guías manuales (`manual/{F4,VISE,vise-apps}/LEEME.txt`) y las utilidades de VISE. El actualizador nuevo o el instalador los extrae a `mods/radio-subs/extras/` y, **solo** si detecta VISE en la carpeta de VODKA (`vise_core.dll` o `plugins/vise-luau.asi`), copia el proxy mínimo `proxy/radio-subs-vise.asi` a `plugins/radio-subs-vise.asi`, `scripts/radio_subs_settings.luau` a `scripts/`, y las librerías `ui_kit*` solo si faltan: nunca se pisan las que ya traiga VISE. Al actualizar retira el `plugins/radio-subs.asi` viejo **solo si es el nuestro** (su PE exporta `radio_subs_settings_version`), renombrándolo a `radio-subs.asi.antes-proxy` con rollback.
- **vise-apps no se instala nunca solo** (es de otro autor). Si `plugins/vise-mod-settings.asi` ya está, el puente lo usa; si el usuario lo pide en el instalador/actualizador, se ofrece instalarlo desde su release oficial (ver §4).
- Las librerías `scripts/lib/ui_kit*` son de VISE, licencia MIT (Copyright (c) 2026 letilav0); el aviso completo va en `extras/manual/VISE/LEEME.txt` y en `vise/LICENSE-VISE.txt` del repo.
- El `.asi` principal ya **no se duplica**: en `plugins/radio-subs-vise.asi` va un proxy mínimo sin dependencias (crate `vise-proxy/`, < 50 KB) que exporta la ABI de VISE y reenvía con `GetModuleHandleW` (sin cargar nunca la DLL) a `radio_subs_vise_init` / `radio_subs_vise_shutdown` del mod de `mods/radio-subs.asi`; reintenta en ticks/eventos si VODKA aún no lo ha cargado y se desactiva sin errores si falta o la versión no coincide. El papel doble antiguo (copia completa en `plugins/radio-subs.asi`) queda como respaldo documentado y el actualizador lo migra a `.antes-proxy` solo si es nuestro.

## 2. Runtime: `menus=auto` y avisos

Claves nuevas en `mods/radio-subs/config.ini` (las gestiona el mismo puente que el resto):

- `menus=auto` (valor por defecto si falta la clave): activa el menú F4 y **cada vía de VISE solo si sus ficheros están instalados**:
  - `vise_kit`: VISE + `scripts/lib/ui_kit.luau` + `plugins/radio-subs-vise.asi` (o el respaldo `plugins/radio-subs.asi`) + `scripts/radio_subs_settings.luau`.
  - `vise_apps`: VISE + `plugins/vise-mod-settings.asi` + `plugins/radio-subs-vise.asi` (o el respaldo `plugins/radio-subs.asi`).
- Valores explícitos: `menus=f4`, `menus=f4,vise_kit`, `menus=f4,vise_apps`, `menus=f4,vise_kit,vise_apps` (también `;` o espacios; vacío = ninguna). `menus=auto` combinado con tokens explícitos suma ambos. Los tokens desconocidos se ignoran; si no queda ninguno conocido se cae a `auto`.
- `menu_aviso=1`: el aviso de conflicto ya se respondió (no se vuelve a preguntar).
- `menu_aviso_extras=1`: el aviso de «ejecuta actualizar.cmd otra vez» ya se descartó.

Aviso de conflicto (una vez, ventana propia GDI sobre el juego, ES/EN según idioma del menú, teclado ↑↓/Intro/Esc y mando cruceta/A/B):

- **Tecla F4 ocupada** por otro mod instalado detectado por ficheros en `mods/` y `plugins/` (profundidad 3): `vise-menu.asi` (VISE), cualquier fichero/carpeta con `kerosene`, `vicex` o `viper`. Opciones: cambiar radio-subs a F5, a F6, desactivar la vía F4 (deja solo VISE) o mantener F4 y no volver a preguntar.
- **Vía explícita no disponible**: si `menus=` pide `vise_kit`/`vise_apps` sin sus ficheros, ofrece desactivar esa vía o dejarla apagada hasta instalar lo que falta.
- **Aviso tras actualizador viejo**: si hay VISE pero faltan `plugins/radio-subs-vise.asi` (o el respaldo) o `scripts/radio_subs_settings.luau`, muestra una vez «Nuevo: puedes elegir cómo configurar el mod. Ejecuta actualizar.cmd de nuevo para escoger.» y lo guarda al descartarlo. El aviso de conflicto tiene prioridad sobre este.

## 3. Actualizador (`mods/radio-subs/actualizar.cmd`)

- **Antes de descargar nada** muestra la elección de vías con descripción breve (ES/EN según idioma de Windows), integración en el juego y requisitos, con la recomendada marcada:
  1. Automático (recomendada) → `menus=auto`.
  2. Solo F4 → `menus=f4`.
  3. F4 + página VISE (F6/F10) → `menus=f4,vise_kit`.
  4. F4 + pestaña Ajustes (vise-apps) → `menus=f4,vise_apps`.
  5. Todas → `menus=f4,vise_kit,vise_apps`.
- **Recomendación**: si `config.ini` ya tiene una elección explícita compatible con los mods detectados, se conserva; si no, VISE+vise-apps → *Todas*; VISE → *VISE*; solo vise-apps → *vise-apps*; nada → *Solo F4*.
- **Sin versión nueva**: sigue ofreciendo la elección y aplica extras desde el payload del `radio-subs.asi` instalado, sin descargar.
- **Con versión nueva**: descarga solo el paquete universal y su `.sig`, verifica RSA-3072 con la clave pública embebida (formato `radio-subs\n<tag>\n<name>\n<sha256>\n`), extrae, comprueba inventario exacto y tipos, instala todo o nada con rollback y conserva `config.ini`, `estilo.ini` y `translate.txt`. Después extrae extras a `mods/radio-subs/extras/` (los datos de policía van directamente a `mods/radio-subs/`), escribe `menus=` y copia extras a VISE si está: proxy a `plugins/radio-subs-vise.asi`, script a `scripts/` y `ui_kit*` solo si faltan. Por último migra el `plugins/radio-subs.asi` viejo nuestro a `.antes-proxy` (y no toca uno ajeno).
- **Dependencias oficiales** (solo con confirmación explícita; por defecto no):
  - VISE: `VISE-Runner-Bundle-<versión>-windows-x64.zip` de la última release estable de [VISE](https://github.com/letilav0/VISE/releases). El SHA-256 oficial es obligatorio. Se quita la carpeta envolvente y se copian las DLL, perfiles, plugins, scripts y herramientas del bundle sin ejecutar su instalador ni activar Kerosene. Se conservan los ficheros existentes; si hay una DLL de carga incompatible se cancela solo la dependencia. Si falta alguna vía elegida, el actualizador avisa, activa solo las disponibles y conserva F4 y los datos de policía.
  - vise-apps 0.2.0: `https://github.com/bagelshootingvertigo/vise-apps/releases/tag/v0.2.0`, zip con SHA-256 fijo `239d4912ddb58b279d3cd79aacb10146695461269cea0147137e20a062eb92c0`; solo se copia `vise-mod-settings.asi` a `plugins/`.
  - También se indica que VODKA ≥0.7 puede gestionar VISE desde su pestaña Mods → VISE.
- **Modo no interactivo (tests)**: `actualizar.ps1 -Modo auto|f4|vise|vise-apps|todo|preguntar|tras_actualizar`. `tras_actualizar` salta la red y aplica elección+extras.
- **Compatibilidad con actualizadores viejos 0.1.2/0.1.3**: el paquete conserva el inventario antiguo exacto (solo `LEEME - README.txt`, `radio-subs.asi`, `radio-subs/` y sus 8 ficheros), así que el viejo lo acepta y copia el núcleo + el `actualizar.ps1`/`actualizar.cmd` nuevos; el proxy y los datos de policía viajan dentro del `tar.gz` de extras, no cambian el inventario. El `actualizar.cmd` nuevo empieza por `@goto inicio`, tiene 160 líneas de relleno formadas solo por `:` y, tras el bloque, `@call :tras_viejo & exit /b`. Cuando el `.cmd` viejo (188 o 231 bytes) se sustituye mientras cmd.exe lo ejecuta y reanuda con cualquier desplazamiento dentro del relleno, cae en `:tras_viejo`, que llama al ps1 nuevo con `-Modo tras_actualizar`: misma ventana, sin descargar nada, elige vía y copia extras. No se reescribe el `.cmd` mientras se ejecuta. Pruebas reales con `cmd.exe`: bytes reales de 0.1.2/0.1.3 y desplazamientos ±1..±40.

## 4. Instalador `radio-subs-instalador-<versión>.exe`

- Rust, un solo `.exe` estático (sin runtime adicional), consola con menú ES/EN (idioma de Windows). **No está firmado con certificado Authenticode: SmartScreen mostrará un aviso.**
- Menú: Instalar / Actualizar; carpeta de VODKA (`%LOCALAPPDATA%\VODKA` o la que escribas), detecta mods, muestra descripciones y recomendación, permite elegir vía antes de descargar. Acepta argumentos no interactivos: `--root <carpeta>`, `--variant auto|f4|vise|vise-apps|todo`, `--accion instalar|actualizar`, `--yes`.
- Busca la última release firmada de `Kronik19/radio-subs` (recorre páginas, mayor SemVer estricto, sin borradores), descarga `.rar` y `.sig` por HTTPS, **verifica la firma RSA-3072 con la misma clave pública y formato que `actualizar.ps1`** antes de tocar nada, sin bajar de versión, con inventario exacto, todo-o-nada con rollback, `config.ini`/`estilo.ini` conservados y comprobación de que el juego no está abierto. Si ya tienes la última versión, aplica vía/extras sin descargar. Copia los datos de policía y el proxy del extras, y migra el `plugins/radio-subs.asi` viejo nuestro a `.antes-proxy` con rollback.
- Si la vía elegida necesita VISE o vise-apps y faltan, ofrece (S/N) instalarlos desde el release oficial con verificación SHA-256 y confirmación, o abrir su página oficial. No descarga nada sin confirmación.
- Tests unitarios Rust: detección de VISE/mods, recomendación, escritura de `menus=`, parseo JSON/SemVer, SHA-256/base64, verificación de firma con la clave de **PRUEBA** (`RADIO_SUBS_TEST_KEY`) y un fixture firmado por esa clave, ruta de extras del proxy y de los datos de policía, y parser PE de exportaciones; nunca se leen claves privadas. Sin Internet en tests.

## 5. Empaquetado reproducible (`tools/empaquetar.py`)

```
python tools/empaquetar.py --asi <radio_subs.dll compilada> \
    --policia-textos <policia-textos.bin> --policia-huellas <policia-huellas.bin> \
    --version 0.2.1-beta --out <carpeta_salida> \
    [--proxy <radio_subs_vise_proxy.dll>] [--rar "C:/Program Files/WinRAR/Rar.exe"]
```

- Compila antes con `build-standalone` (o `cargo build --release --offline` en MSVC) y `--remap-path-prefix` para no dejar rutas locales. El proxy se compila aparte: `cargo build --release --manifest-path vise-proxy/Cargo.toml`.
- Genera el `tar.gz` determinista de extras (`proxy/radio-subs-vise.asi`, `vise/radio_subs_settings.luau`, `vise/ui_kit/ui_kit*`, `vise/manual/*/LEEME.txt`, `data/policia-textos.bin`, `data/policia-huellas.bin`), lo pega a `radio-subs.asi`, monta el inventario exacto antiguo y crea `radio-subs-<versión>.rar` con WinRAR. `--proxy` es opcional si el DLL está en la ruta de Cargo (`target/release/radio_subs_vise_proxy.dll`).
- El paquete debe quedar por debajo de 100 MB para que lo acepte el actualizador viejo (límite de descarga).
- Firmar después con el script de firma que está fuera del repo (`firmar.ps1 -Paquete <rar> -Tag v<versión>`; un `.sig` por paquete, mismo formato de mensaje; **el signer no necesita cambios**). Publicar el `.rar` y su `.sig`; el SHA-256 del `.rar` va en las notas de la release.

## 6. Rutas y pruebas

- Salida de ejemplo: `<carpeta_salida>/radio-subs-<versión>.rar` y `radio-subs-instalador-<versión>.exe` (más `target-instalador/release/radio-subs-instalador.exe`).
- Rust del mod: `cargo test --release --lib --offline` (incluye `menu_modes`, `settings_bridge`, puente VISE y anclaje por canal; 151 tests).
- Proxy: `cargo test --release --manifest-path vise-proxy/Cargo.toml --offline` (lógica pura del proxy: presente/ausente/tardío/otra versión y ambos órdenes; 6 tests).
- PowerShell: `test-actualizador.ps1` (recomendación, menú ES/EN, viejo 0.1.3 y 0.1.2, `:tras_viejo` real con `cmd.exe` y ±1..±40, extras, proxy y migración de `plugins/radio-subs.asi` viejo nuestro frente a un fichero ajeno, ui_kit sin pisar, dependencias simuladas). Sin red.
- Instalador: `cd instalador && cargo test --release --offline` (12 tests, incluida la selección del ZIP y el plan de copia).
- Guion Luau: `python vise/tests/run_tests.py` con `luau` en `PATH` o en `LUAU`.

### Limitaciones conocidas

- El instalador es de consola (no GUI Win32): la lógica y las reglas de seguridad son las mismas.
- Si cambia el empaquetado oficial de VISE o no hay SHA-256, se omite esa dependencia y se conserva F4. Se puede instalar VISE manualmente desde su release o desde Mods → VISE en VODKA. Si vienes de radio-subs 0.2.0-beta y su `actualizar.cmd` falla antes de descargar, usa el `.exe` o copia el `.rar` encima conservando `config.ini` y `estilo.ini`.
- El actualizador viejo no puede copiar los extras de VISE ni los datos de policía: se aplica el flujo de dos pasos (aviso en el juego + ejecutar `actualizar.cmd` otra vez, o el `:tras_viejo` automático en la misma ventana si se ejecutó con el `.cmd` viejo real).

---

# English

## 1. What “all in one” is

One **universal variant** with three combinable settings surfaces: **F4** overlay menu (tropical palette, descriptions, mouse and gamepad; blocks camera and game controls while open; nothing else needed); **VISE** page (F10 Mods tab / F6 pause-look; needs VISE 0.6+ with its `ui_kit`); **vise-apps** tab inside the game Settings (needs VISE 0.6+ and vise-apps 0.2.0). The signed `.rar` always contains the core (`radio-subs.asi` + `radio-subs/`) and keeps the exact legacy inventory (`LEEME - README.txt`, `radio-subs.asi`, the `radio-subs/` folder and its 8 files). The extras travel as a deterministic `tar.gz` appended to `radio-subs.asi` (footer length + `RADIOSUBSXTRAS01`): police radio data (`data/policia-textos.bin`, `data/policia-huellas.bin`, always copied to `mods/radio-subs/`), manual guides and the VISE helpers. The new updater or installer extracts them to `mods/radio-subs/extras/` and, only when VISE is detected (`vise_core.dll` or `plugins/vise-luau.asi`), copies the minimal proxy `proxy/radio-subs-vise.asi` to `plugins/radio-subs-vise.asi`, `scripts/radio_subs_settings.luau` to `scripts/`, and `ui_kit*` files only when missing. On update, an old `plugins/radio-subs.asi` is renamed to `radio-subs.asi.antes-proxy` **only if it is ours** (its PE exports `radio_subs_settings_version`), with rollback. vise-apps is never bundled; it is only used if already installed, or offered from its official release on explicit confirmation. The `scripts/lib/ui_kit*` files come from VISE under the MIT license (Copyright (c) 2026 letilav0); the full notice is in `extras/manual/VISE/LEEME.txt` and `vise/LICENSE-VISE.txt`. The main `.asi` is no longer duplicated: `plugins/radio-subs-vise.asi` is a dependency-free minimal proxy (`vise-proxy/`, < 50 KB) forwarding via `GetModuleHandleW` (never loading the DLL) to `radio_subs_vise_init` / `radio_subs_vise_shutdown` in `mods/radio-subs.asi`; it retries on later ticks/events and deactivates silently if missing or version-mismatched.

## 2. Runtime

`menus=auto` (default when the key is missing) enables F4 plus each VISE route only when its files are installed. Explicit values `f4`, `vise_kit`, `vise_apps` work as before. `menu_aviso=1` records an answered conflict prompt; `menu_aviso_extras=1` records the dismissed old-updater notice. First-run prompt (GDI window over the game, ES/EN, keyboard and gamepad): F4 taken by `vise-menu.asi`/Kerosene/ViceX/VIper → move to F5/F6, disable F4 route or keep; explicit missing route → disable it or leave it off. If VISE is present without the proxy/bridge or script, a one-time notice asks to run `actualizar.cmd` again.

## 3. Updater

Shows the route choice (recommended marked, integration and requirements) **before downloading anything**, recommends the installed compatible route or the one matching detected mods, applies it to `menus=`. With no new version it still offers the choice and applies extras from the installed payload without downloading. With a new version it downloads only the universal package + `.sig`, verifies RSA-3072 with the embedded key and the same message format, exact inventory, all-or-nothing with rollback, keeps config/style; then applies route/extras (police data to `mods/radio-subs/`, proxy to `plugins/radio-subs-vise.asi`, script, `ui_kit*` only if missing, and migrates our old `plugins/radio-subs.asi` to `.antes-proxy`). Official VISE (latest stable) and vise-apps 0.2.0 (SHA-256 `239d4912…`) can be installed only after explicit confirmation, with hash check and backup/rollback; VODKA ≥0.7's Mods → VISE tab is mentioned. Non-interactive `-Modo` values: `auto|f4|vise|vise-apps|todo|preguntar|tras_actualizar`. Old updaters 0.1.2/0.1.3 accept the package (same inventory; proxy and police data ride inside the extras tar.gz) and copy the new updater; the new `actualizar.cmd` uses inert `:` padding and `:tras_viejo`, so cmd.exe resuming at any offset (tested ±1..±40 around 188/231 bytes) runs the new updater in `tras_actualizar` mode in the same window without downloading again.

## 4. Installer

`radio-subs-instalador-<version>.exe`: standalone Rust console menu ES/EN, not Authenticode-signed (SmartScreen warns). Install/Update, VODKA folder from `%LOCALAPPDATA%\VODKA` or user input, detection, recommendation, route choice before download; accepts non-interactive `--root <folder>`, `--variant auto|f4|vise|vise-apps|todo`, `--accion instalar|actualizar`, `--yes`. Downloads latest signed `Kronik19/radio-subs` release over HTTPS, verifies RSA-3072 with the same public key/message as `actualizar.ps1`, no downgrade, exact inventory, all-or-nothing rollback, keeps INI files, refuses while the game runs; if up to date applies route/extras offline. Copies police data and the extras proxy, and migrates our old `plugins/radio-subs.asi` to `.antes-proxy` with rollback. Offers installing official VISE/vise-apps or opening their pages, never without confirmation. Unit tests cover detection, recommendation, menus writing, JSON/SemVer, hashing, signature verification with the **TEST** public key (`RADIO_SUBS_TEST_KEY`; fixture signed with that key; private keys are never read), proxy and police data extras paths and the PE export parser. No Internet in tests.

## 5. Packaging

`python tools/empaquetar.py --asi <dll> --policia-textos <policia-textos.bin> --policia-huellas <policia-huellas.bin> --version 0.2.1-beta --out <dir> [--proxy <dll>]` builds the deterministic extras payload (`proxy/radio-subs-vise.asi`, VISE `ui_kit`, manual guides and both police data files), appends it to the DLL, stages the exact legacy inventory and creates the `.rar`. Build the proxy with `cargo build --release --manifest-path vise-proxy/Cargo.toml`. The package must stay under 100 MB for the old updater's download cap. Sign with the external signing script (`firmar.ps1 -Paquete <rar> -Tag v<version>`, unchanged; one `.sig` per package); publish `.rar` + `.sig` and the `.rar` SHA-256 in release notes.

## 6. Tests

Mod tests via `cargo test --release --lib --offline` (151 tests), proxy tests via `cargo test --release --manifest-path vise-proxy/Cargo.toml --offline` (6 tests), PowerShell `test-actualizador.ps1`, installer `cd instalador && cargo test --release --offline` (12 tests), Luau page `python vise/tests/run_tests.py` with `luau` on `PATH` or in `LUAU`. The installer and updater require the official SHA-256 for the Windows x64 VISE Runner Bundle. Missing or incompatible dependencies are skipped and F4 remains available. The old updater cannot copy VISE extras or police data: use the in-game notice and run `actualizar.cmd` again, or the automatic `:tras_viejo` path. If the 0.2.0-beta updater fails before downloading, use the `.exe` or copy the `.rar` contents over the install, keeping `config.ini` and `estilo.ini`.
