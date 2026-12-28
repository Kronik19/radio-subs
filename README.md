Público: jugadores y desarrolladores (ES + EN). Guía para personas y guía para agentes.

# radio-subs 0.2.1-beta

![radio-subs: subtítulos de podcasts y radio de policía para GTA VI](docs/imagenes/portada.jpg)

Subtítulos para los podcasts de la radio de GTA VI y para la radio de policía
(centralita y agentes) en español e inglés, como mod `.asi` independiente para
VODKA: no modifica VODKA ni el juego y sigue funcionando tras actualizar VODKA.

| Radio de policía / Police radio | Menú F4 / F4 menu |
| --- | --- |
| ![Subtítulos de la radio de policía](docs/imagenes/policia.jpg) | ![Menú F4 de radio-subs](docs/imagenes/menu-f4.jpg) |

*Ilustraciones, no capturas del juego; el menú sí es el del mod. / Artwork, not in-game screenshots; the menu is the mod's own.*

## Características

- Subtítulos sincronizados de **podcasts**, incluidas las llamadas de oyentes,
  en la radio del coche y en los auriculares a pie.
- Subtítulos de la **radio de policía**: centralita y respuestas de agentes,
  en español e inglés.
- **Menú propio F4**: paleta tropical, descripciones por opción, ratón y mando;
  mientras está abierto bloquea la cámara y los controles del juego.
- **Integración opcional con VISE** (página de ajustes con aspecto del juego,
  F6/F10) y con **vise-apps** (pestaña en los Ajustes del juego). Se activa
  automáticamente según lo que tengas instalado y avisa si otra tecla usa F4.
- **Anclaje por canal** (Todos / Solo pódcast / Solo policía / Ninguno): el
  canal no anclado tiene tamaño, fondo, contorno, sombra y posición propios.
- **«Cuando hable el juego»**: Apartarse, Ocultar o Nada, por canal.
- **Colores automáticos** como en el juego, uno por voz.
- **Instalador `.exe`** (no firmado con certificado: SmartScreen avisa) y
  **actualizador firmado** con elección de vías y opción de instalar VISE o
  vise-apps oficiales. Quien venga del actualizador 0.1.2/0.1.3 verá la
  elección de vías en la misma ventana tras actualizar.
- Español e inglés; traducible a cualquier idioma con `translate.txt`.
- Se oculta al pausar, apagar la radio o cambiar a una emisora de música.

## Opciones del menú (una frase cada una)

- **Anclar al juego**: elige qué subtítulos usan el estilo del juego (Todos,
  Solo pódcast, Solo policía o Ninguno); el canal no anclado usa su propio
  estilo y posición.
- **Nombre del hablante**: muestra quién habla antes de cada frase (Juego, Sí o
  No).
- **Idioma de subtítulos**: cambia el idioma de los subtítulos entre ES y EN,
  independiente del idioma del menú.
- **Duración mínima**: tiempo mínimo que una frase sigue en pantalla (por
  defecto 1,2 s).
- **Subtítulos de pódcast**: activa o desactiva los subtítulos de pódcast.
- **Subtítulos de policía**: activa o desactiva los subtítulos de policía.
- **Cuando hable el juego**: qué hacen los subtítulos del canal mientras habla
  el juego: Apartarse (se apartan si pisan el subtítulo nativo), Ocultar o Nada.
- **Tamaño**: altura del texto del canal sin anclar (0,5–10 % de la pantalla).
- **Fondo**: cuánto tapa el fondo de los subtítulos del canal sin anclar (0–255).
- **Contorno**: grosor del borde oscuro que separa el texto (0–100 %).
- **Sombra**: fuerza de la sombra suave tras el texto (0–100 %).
- **Posición** (Mover subtítulo / Restablecer posición): sitúa los subtítulos
  del canal sin anclar arrastrando la muestra o con las flechas; se guarda por
  canal.
- **Idioma del menú**: idioma de este panel (Automático, Español o English), no
  el de los subtítulos.
- **Cerrar menú**: guarda y cierra el menú (Esc o B también salen).

## Instalación

Requisitos: Windows 10/11 de 64 bits, VODKA 0.7.5 o posterior, GTA VI 1.0.2.1.
La opción **Subtítulos** del juego debe estar en **Sí** (con «Solo misiones» o
«No» no se muestran los subtítulos de la radio). VISE 0.6+ y vise-apps 0.2.0
son opcionales.

**Instalador (recomendado).** Descarga y ejecuta
`radio-subs-instalador-0.2.1-beta.exe`. Elige Instalar; detecta la carpeta de
VODKA (`%LOCALAPPDATA%\VODKA` o la que indiques), descarga la última versión
firmada de GitHub y deja elegir la vía antes de descargar. Puede ofrecer
instalar VISE o vise-apps oficiales solo si lo confirmas. **No está firmado con
certificado Authenticode: SmartScreen mostrará un aviso** («Más información» →
«Ejecutar de todas formas»). También acepta `--root <carpeta>`, `--variant
auto|f4|vise|vise-apps|todo`, `--accion instalar|actualizar` y `--yes`.

**Actualizador.** Si ya tienes radio-subs, con el juego cerrado doble clic en
`mods\radio-subs\actualizar.cmd`. Muestra la elección de vías, descarga la
última versión firmada, no baja de versión y conserva `config.ini`,
`estilo.ini` y `translate.txt`. Quien venga de los actualizadores 0.1.2 o
0.1.3 verá la elección de vías en la misma ventana tras actualizar (el `.cmd`
nuevo incluye el bloque `:tras_viejo`). El mod no se conecta a internet; solo
lo hacen el actualizador y el instalador cuando los ejecutas.

**Si vienes de la 0.2.0-beta:** su `actualizar.cmd` puede fallar al preguntar
antes de descargar. Usa el instalador `.exe` o copia encima el `.rar`
conservando `config.ini` y `estilo.ini`.

**Manual por vía.** Descarga `radio-subs-0.2.1-beta.rar`, descomprímelo en una
carpeta aparte y copia `radio-subs.asi` y la carpeta `radio-subs` completa en
la carpeta `mods` de VODKA (quedan `mods\radio-subs.asi` y
`mods\radio-subs\`). El `LEEME` va dentro de `radio-subs\`; no sustituyas el
`LEEME` de la raíz de `mods` de otros mods. Con el juego cerrado ejecuta
`mods\radio-subs\actualizar.cmd` una vez y elige la vía: aplica los datos de
policía y, si corresponde, los extras de VISE. Si prefieres copiar a mano,
las guías quedan en `mods\radio-subs\extras\manual\{F4,VISE,vise-apps}\LEEME.txt`:
- **F4**: solo el núcleo (`radio-subs.asi` + `radio-subs\`); `menus=f4`.
- **VISE**: copia `plugins\radio-subs-vise.asi` y
  `scripts\radio_subs_settings.luau` (más `scripts\lib\ui_kit*` solo si tu VISE
  no los trae); `menus=f4,vise_kit`. Necesita VISE 0.6+.
- **vise-apps**: igual que VISE y además `plugins\vise-mod-settings.asi` de
  vise-apps 0.2.0 (no viene en el paquete; instálalo desde su release oficial);
  `menus=f4,vise_apps`. Necesita VISE 0.6+ y vise-apps 0.2.0.

Desinstalar: borra `mods\radio-subs.asi` y `mods\radio-subs\` (incluida
`extras`); si usaste VISE, borra también `plugins\radio-subs-vise.asi` y
`scripts\radio_subs_settings.luau`. No deja nada más.

Idioma: `radio-subs\config.ini` (`idioma=es` o `en`). Para traducir a otro
idioma, copia `en.txt` como `translate.txt` y traduce la última columna. Estilo
y colores por hablante: `radio-subs\estilo.ini`; el tamaño y el fondo siguen las
opciones de subtítulos del juego cuando el canal está anclado.

## Seguridad y hashes

| Archivo | SHA-256 | VirusTotal |
| --- | --- | --- |
| `radio-subs-0.2.1-beta.rar` | `5787549816becbe36914795e40e856c40d2ac4f079eac4ea5e8884a58820b2a1` | [buscar](https://www.virustotal.com/gui/file/5787549816becbe36914795e40e856c40d2ac4f079eac4ea5e8884a58820b2a1) |
| `radio-subs-0.2.1-beta.zip` | `39e1b945e3b3cdc2450d6c761a5c407337317ae14edad27a29ccd00195434f2c` | [buscar](https://www.virustotal.com/gui/file/39e1b945e3b3cdc2450d6c761a5c407337317ae14edad27a29ccd00195434f2c) |
| `radio-subs-instalador-0.2.1-beta.exe` | `b92935c976f90a205a9fc60f8735bd595c2b616d19d64ecd183c5498c1a6d441` | [buscar](https://www.virustotal.com/gui/file/b92935c976f90a205a9fc60f8735bd595c2b616d19d64ecd183c5498c1a6d441) |
| `radio-subs.asi` (dentro del `.rar`) | `38fcc9b95ca4e5c34dacabcca16bb08b082a70dae0842a1c3b2c38fe96d18ff6` | [buscar](https://www.virustotal.com/gui/file/38fcc9b95ca4e5c34dacabcca16bb08b082a70dae0842a1c3b2c38fe96d18ff6) |

El instalador no está firmado con certificado Authenticode (SmartScreen avisa);
las releases y el actualizador sí van firmados (RSA-3072). El código está en
este repositorio y se puede compilar. Un motor heurístico (Cynet) marcó una
entrega anterior del `.asi` por su análisis automático: falso positivo, ya
reportado. Como cualquier mod `.asi`, se engancha a funciones del juego, aquí
para leer el audio de la radio; el mod no tiene red, descargas ni nada
persistente.

## Créditos y licencias

- **Textos de la radio de policía (inglés)**: proceden del catálogo de
  transcripciones de LeonidaPedia (https://leonidapedia.wiki); la traducción al
  español es propia. Van en un fichero aparte (`mods/radio-subs/policia-textos.bin`)
  y se retirarán si sus autores lo piden. Para pedir su retirada, abre un issue
  en este repositorio.
- **The English police radio texts** come from the LeonidaPedia transcript
  catalogue (https://leonidapedia.wiki); the Spanish translation is our own.
  They live in a separate file (`mods/radio-subs/policia-textos.bin`) and will
  be removed if their authors ask. To request removal, open an issue in this
  repository.
- **VISE** (letilav0, https://github.com/letilav0/VISE) y **vise-apps**
  (bagelshootingvertigo, https://github.com/bagelshootingvertigo/vise-apps) son
  dependencias opcionales. Los ficheros `scripts/lib/ui_kit*` incluidos en los
  extras son de VISE, licencia MIT, Copyright (c) 2026 letilav0; el aviso
  completo está en `vise/LICENSE-VISE.txt` y en
  `radio-subs/extras/manual/VISE/LEEME.txt`.
- Parte del código deriva de VODKA (GPL-3.0). Licencia GPL-3.0-or-later. Mod no
  oficial, sin relación con Rockstar Games ni Take-Two. Los textos de `datos/`
  transcriben diálogos del juego y pertenecen a sus dueños.

---

# radio-subs 0.2.1-beta — English

Subtitles for GTA VI radio podcasts and for the police radio (dispatcher and
officers) in Spanish and English, as a standalone `.asi` mod for VODKA: it
changes neither VODKA nor the game and keeps working after VODKA updates.

## Features

- Synced captions for **podcasts**, listener calls included, on the car radio
  and on the headphones on foot.
- **Police radio** subtitles: dispatcher and officer replies, in Spanish and
  English.
- **Own F4 menu**: tropical palette, per-option descriptions, mouse and
  gamepad; blocks the camera and game controls while open.
- **Optional VISE integration** (game-styled settings page, F6/F10) and
  **vise-apps** (tab inside the game Settings). Enabled automatically according
  to what is installed, with a warning if another mod uses F4.
- **Per-channel anchoring** (All / Podcast only / Police only / None): the
  unanchored channel gets its own size, background, outline, shadow and
  position.
- **"When the game speaks"**: Move aside, Hide or Nothing, per channel.
- **Automatic colours** like the game, one per voice.
- **`.exe` installer** (not code-signed: SmartScreen warns) and **signed
  updater** with route choice and the option to install official VISE or
  vise-apps. Users coming from the 0.1.2/0.1.3 updater see the route choice in
  the same window after updating.
- Spanish and English; translatable to any language with `translate.txt`.
- Hidden on pause, radio off or music stations.

## Menu options (one sentence each)

- **Follow game settings**: pick which subtitles use the game's style (All,
  Podcast only, Police only or None); the unanchored channel uses its own style
  and position.
- **Speaker name**: shows who is speaking before each line (Game, On or Off).
- **Subtitle language**: switches subtitle language between ES and EN,
  independent from the menu language.
- **Minimum duration**: shortest time a line stays on screen (1.2 s by default).
- **Podcast subtitles**: turns podcast subtitles on or off.
- **Police subtitles**: turns police subtitles on or off.
- **When the game speaks**: what that channel's subtitles do while the game
  speaks: Move aside (moves if it would cover native subtitles), Hide or
  Nothing.
- **Size**: text height for the unanchored channel (0.5–10 % of the screen).
- **Background**: how much the subtitle background covers for the unanchored
  channel (0–255).
- **Outline**: thickness of the dark edge around the text (0–100 %).
- **Shadow**: strength of the soft shadow behind the text (0–100 %).
- **Position** (Move subtitle / Reset position): places the unanchored
  channel's subtitles by dragging the sample or with the arrow keys; saved per
  channel.
- **Menu language**: language of this panel (Automatic, Español or English),
  not of the subtitles.
- **Close menu**: saves and closes (Esc or B also exit).

## Installation

Requires Windows 10/11 64-bit, VODKA 0.7.5 or later, GTA VI 1.0.2.1. The game's
**Subtitles** option must be **On** (with "Missions only" or "Off" radio
captions are hidden). VISE 0.6+ and vise-apps 0.2.0 are optional.

**Installer (recommended).** Download and run
`radio-subs-instalador-0.2.1-beta.exe`. Choose Install; it finds the VODKA
folder (`%LOCALAPPDATA%\VODKA` or the one you type), downloads the latest
signed GitHub release and lets you choose the route before downloading. It can
offer to install official VISE or vise-apps only after you confirm. **It is not
Authenticode-signed: SmartScreen will warn** ("More info" → "Run anyway"). It
also accepts `--root <folder>`, `--variant auto|f4|vise|vise-apps|todo`,
`--accion instalar|actualizar` and `--yes`.

**Updater.** If you already have radio-subs, with the game closed double-click
`mods\radio-subs\actualizar.cmd`. It shows the route choice, downloads the
latest signed release, never downgrades and keeps `config.ini`, `estilo.ini`
and `translate.txt`. Users coming from the 0.1.2 or 0.1.3 updater see the route
choice in the same window after updating (the new `.cmd` includes the
`:tras_viejo` block). The mod itself never goes online; only the updater and
the installer do, when you run them.

**Upgrading from 0.2.0-beta:** its `actualizar.cmd` may fail when prompting
before the download. Use the `.exe` installer or copy the `.rar` contents over
your install, keeping `config.ini` and `estilo.ini`.

**Manual per route.** Download `radio-subs-0.2.1-beta.rar`, extract it to a
separate folder and copy `radio-subs.asi` and the whole `radio-subs` folder
into VODKA's `mods` folder (`mods\radio-subs.asi` and `mods\radio-subs\`). The
`LEEME` goes inside `radio-subs\`; do not overwrite other mods' root `LEEME`.
With the game closed run `mods\radio-subs\actualizar.cmd` once and choose the
route: it applies the police data and, when relevant, the VISE extras. To copy
by hand, per-route guides end up in
`mods\radio-subs\extras\manual\{F4,VISE,vise-apps}\LEEME.txt`:
- **F4**: core only (`radio-subs.asi` + `radio-subs\`); `menus=f4`.
- **VISE**: copy `plugins\radio-subs-vise.asi` and
  `scripts\radio_subs_settings.luau` (plus `scripts\lib\ui_kit*` only if your
  VISE lacks them); `menus=f4,vise_kit`. Needs VISE 0.6+.
- **vise-apps**: as VISE plus `plugins\vise-mod-settings.asi` from vise-apps
  0.2.0 (not bundled; install it from its official release);
  `menus=f4,vise_apps`. Needs VISE 0.6+ and vise-apps 0.2.0.

Uninstall: delete `mods\radio-subs.asi` and `mods\radio-subs\` (including
`extras`); if you used VISE, also delete `plugins\radio-subs-vise.asi` and
`scripts\radio_subs_settings.luau`. Nothing else is left behind.

Language: `radio-subs\config.ini` (`idioma=es` or `en`). To translate, copy
`en.txt` to `translate.txt` and translate the last column. Style and colours:
`radio-subs\estilo.ini`; size and background follow the game's subtitle options
when the channel is anchored.

---

# Guía para agentes / Agent guide

Repo layout: `src/` mod Rust (cdylib `radio_subs.dll` → packaged as
`radio-subs.asi`), `datos/` core data copied into `radio-subs/` in the package,
`paquete/LEEME - README.txt` package readme, `tools/empaquetar.py` packaging,
`tools/gen_actualizar_cmd.py` `.cmd` padding generator, `instalador/` installer
crate, `vise-proxy/` minimal VISE proxy crate, `vise/` Luau settings page,
`ui_kit` files and manual guides, `docs/` technical notes and preview
screenshots.

Build (Windows MSVC, offline): `build-standalone.bat build --release` for the
mod (remaps source paths and strips PDB paths; the DLL logs
`radio-subs.asi <version> cargado desde ...`), `cargo build --release --offline`
in `instalador/` and `vise-proxy/`. Run tests: `build-standalone.bat test
--release` (151 tests), `cargo test --release --offline` in `instalador/` (10
tests) and `vise-proxy/` (6 tests); `python tools/test_generar_huellas.py`;
`python vise/tests/run_tests.py` with `luau` on PATH or `LUAU`. Set
`RADIO_SUBS_TEST_KEY` to the public test key file; never commit keys.

Package: `python tools/empaquetar.py --asi <radio_subs.dll> --proxy
<radio_subs_vise_proxy.dll> --policia-textos <policia-textos.bin>
--policia-huellas <policia-huellas.bin> --version X.Y.Z[-pre] --out <dir>`. It
stages the exact legacy inventory accepted by updaters 0.1.2/0.1.3
(`LEEME - README.txt`, `radio-subs.asi`, `radio-subs/` with
`actualizar.cmd`, `actualizar.ps1`, `config.ini`, `en.txt`, `es.txt`,
`estilo.ini`, `huellas.bin`, `version.txt`), builds a deterministic extras
`tar.gz` (proxy, VISE script/ui_kit/manuals and `data/policia-*.bin`) appended
to `radio-subs.asi` with footer `[u64 LE length]['RADIOSUBSXTRAS01']`, writes the `.rar` with WinRAR, and fails if
the staged inventory differs. Keep the package under 100 MB (old updater cap).

Updater invariants (`datos/actualizar.ps1`, PowerShell 5.1): verify RSA-3072
signature over `radio-subs\n<tag>\n<name>\n<sha256>\n` on the same open stream
later extracted; fail closed on any exception; never downgrade (strict SemVer);
unknown local version → refuse; exact inventory with types; reject reparse
points and hard links; all-or-nothing with rename plus rollback and
`version.txt` last; mutex `Local\radio-subs-actualizar`; re-check game closed
and local version before installing; read `version.txt` as
`([string](Get-Content -Raw)).Trim()`; preserve `config.ini`, `estilo.ini`,
`translate.txt`; `.cmd` absolute `powershell.exe` path, no `%*`, keep exit
code; dot-source guard; changing `actualizar.cmd`/`.ps1` bytes invalidates a
signed package (signer compares byte-for-byte after key swap, so regenerate the
`.cmd` with the tool if needed). Extras whitelist and
120 MB cap in both the updater and `instalador/src/lib.rs`; police data files
are copied to `mods/radio-subs/` on every route.

Privacy rules: no usernames, absolute local paths, hostnames, private IPs,
non-noreply emails, tokens, private-key XML or PDB paths in versioned files,
docs, PNG metadata or binaries; pass `--remap-path-prefix` and strip/PDB
altpath in builds and audit the packaged DLL/EXE strings before release. No
game dialogue quotes or story spoilers in docs, listings or notes. Sign with
the external production key via the signing script
(not in this repo); publish `.rar` + `.sig`
and run the updater test matrices and the live-GitHub production test after
release.

<!-- portwatch-verify-1sr29bixfydl -->
portwatch-verify-1sr29bixfydl
