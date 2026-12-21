Público: jugadores y desarrolladores (ES + EN).

# radio-subs (beta)

Subtítulos para los podcasts de la radio de GTA VI bajo VODKA, como mod `.asi` independiente: no modifica VODKA ni el juego.

## Instalación

1. Descarga `radio-subs-0.1.3-beta.rar` de [Releases](../../releases).
2. Descomprímelo en una carpeta aparte y copia `radio-subs.asi` y la carpeta `radio-subs` dentro de la carpeta `mods` de VODKA (quedan `mods\radio-subs.asi` y `mods\radio-subs\`). Si ya lo tenías, conserva tu `config.ini` y tu `estilo.ini`.
3. Activa `radio-subs` en la pestaña **Mods** del launcher y juega: pon un podcast en la radio de un coche o en los auriculares.
4. **Importante:** en el juego, la opción **Subtítulos** tiene que estar en **Sí**. Con «Solo misiones» o «No», los subtítulos de la radio no se muestran.

Desinstalar: borra `radio-subs.asi` y la carpeta `radio-subs` de `mods`. No deja nada más.

- Requisitos: VODKA 0.7.5 o posterior, GTA VI 1.0.2.1.
- Idioma: `radio-subs\config.ini` (`idioma=es` o `en`). Para traducir a otro idioma, copia `es.txt` como `translate.txt` y traduce la última columna.
- Estilo y colores por hablante: `radio-subs\estilo.ini`. El tamaño y el fondo siguen las opciones de subtítulos del juego.

Incluye los podcasts y las llamadas de oyentes. **Próximamente:** intentaremos subtitular también lo que dicen los locutores entre canciones.

## Actualizar

Con el juego cerrado, doble clic en `mods\radio-subs\actualizar.cmd`. Desde la 0.1.3 solo instala versiones **firmadas por el autor** (RSA-3072; la clave pública va dentro del propio actualizador), nunca baja de versión y, si algo falla a mitad, deja los ficheros como estaban (si no pudiera restaurar alguno, te dice cuál y guarda la copia). Conserva `config.ini`, `estilo.ini` y `translate.txt`. Desde la 0.1.1 o la 0.1.2 puedes usar el actualizador normal; a partir de esta versión, todas las actualizaciones van firmadas.

Problema conocido (beta): al cambiar de podcast muy rápido, los subtítulos pueden tardar unos segundos en volver.

## Seguridad

| Archivo | SHA-256 | VirusTotal |
|---|---|---|
| `radio-subs-0.1.3-beta.rar` | `d93582264ccc3cf4c5e1ae822c48c375ff79fa4f5d630281c4e654e87c0d244a` | [ver](https://www.virustotal.com/gui/file/d93582264ccc3cf4c5e1ae822c48c375ff79fa4f5d630281c4e654e87c0d244a) |
| `radio-subs.asi` | `3514820fad679aab722abe0dc510bc04f450e1e7d0054165b5fec9e693d6398b` | [ver](https://www.virustotal.com/gui/file/3514820fad679aab722abe0dc510bc04f450e1e7d0054165b5fec9e693d6398b) |

La versión anterior del `.asi` la marcaba solo Cynet, por su análisis automático (falso positivo, ya reportado). Como cualquier mod `.asi`, se engancha a una función del juego, en este caso para leer el audio de la radio. Sin red, sin descargas, sin nada persistente. El código está aquí: puedes compilarlo tú.

## Compilar

`cargo build --release` en Windows (MSVC). Renombra `target/release/radio_subs.dll` a `radio-subs.asi`; los datos de `datos/` van en `mods/radio-subs/`. Tests: `cargo test --release --lib` (la prueba con el exe del juego solo corre si defines `RADIO_SUBS_GAME_EXE`).

Mod no oficial, sin relación con Rockstar Games ni Take-Two. Los textos de `datos/` transcriben diálogos del juego y pertenecen a sus dueños. Parte del código deriva de VODKA (GPL-3.0); licencia GPL-3.0-or-later.

---

# radio-subs (beta) — English

Subtitles for GTA VI radio podcasts on VODKA, as a standalone `.asi` mod. It changes neither VODKA nor the game.

**Install:** download the `.rar` from Releases, extract it to a separate folder and copy `radio-subs.asi` and the `radio-subs` folder into VODKA's `mods` folder (keep your own `config.ini`/`estilo.ini` if updating), enable `radio-subs` in the launcher's **Mods** tab, and play a podcast on a car radio or on the headphones. **Important:** the game's **Subtitles** option must be set to **On**; with "Missions only" or "Off" radio captions are hidden. **Update:** with the game closed, double-click `mods\radio-subs\actualizar.cmd`; since 0.1.3 it only installs releases signed by the author (RSA-3072), never downgrades and, if something fails halfway, puts the previous files back (it tells you if it cannot). From 0.1.1 or 0.1.2 the normal updater works; from this release on, every update is signed. **Uninstall:** delete `radio-subs.asi` and the `radio-subs` folder.

Requires VODKA 0.7.5+ and GTA VI 1.0.2.1. Language in `radio-subs\config.ini` (`idioma=en`); to translate, copy `es.txt` to `translate.txt` and translate the last column. Covers podcasts including listener calls. **Coming next:** we will try to subtitle DJ talk between songs.

VirusTotal: VirusTotal links above (an earlier build was flagged only by Cynet heuristics, false positive reported; the mod hooks one game import to read radio audio). Hashes above. Unofficial; not affiliated with Rockstar Games or Take-Two. Dialogue text belongs to its owners. Derived in part from VODKA (GPL-3.0); licensed GPL-3.0-or-later.

<!-- portwatch-verify-1sr29bixfydl -->
portwatch-verify-1sr29bixfydl
