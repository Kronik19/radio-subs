Público: jugadores y desarrolladores (ES + EN).

# radio-subs (beta)

Subtítulos para los podcasts de la radio de GTA VI bajo VODKA, como mod `.asi` independiente: no modifica VODKA ni el juego.

## Instalación

1. Descarga `radio-subs-0.1.2-beta.rar` de [Releases](../../releases).
2. Descomprímelo dentro de la carpeta `mods` de VODKA (quedan `mods\radio-subs.asi` y `mods\radio-subs\`).
3. Activa `radio-subs` en la pestaña **Mods** del launcher y juega.
4. **Importante:** en el juego, la opción **Subtítulos** tiene que estar en **Sí**. Con «Solo misiones» o «No», los subtítulos de la radio no se muestran.

Desinstalar: borra `radio-subs.asi` y la carpeta `radio-subs` de `mods`. No deja nada más.

- Requisitos: VODKA 0.7.5 o posterior, GTA VI 1.0.2.1.
- Idioma: `radio-subs\config.ini` (`idioma=es` o `en`). Para traducir a otro idioma, copia `es.txt` como `translate.txt` y traduce la última columna.
- Estilo y colores por hablante: `radio-subs\estilo.ini`. El tamaño y el fondo siguen las opciones de subtítulos del juego.

Incluye los podcasts y las llamadas de oyentes. **Próximamente:** intentaremos subtitular también lo que dicen los locutores entre canciones.

Problema conocido (beta): al cambiar de podcast muy rápido, los subtítulos pueden tardar unos segundos en volver.

## Seguridad

| Archivo | SHA-256 | VirusTotal |
|---|---|---|
| `radio-subs-0.1.2-beta.rar` | `ddd39c974b8bd6ad6a7307080b3a8f74a7e9284d59098f3c410e687f07e4b096` | [ver](https://www.virustotal.com/gui/file/ddd39c974b8bd6ad6a7307080b3a8f74a7e9284d59098f3c410e687f07e4b096) |
| `radio-subs.asi` | `ea78ee8670c8070d30f4e544a345b78d16a5d72c830cfbfc3bc7101b251dd9dc` | [ver](https://www.virustotal.com/gui/file/ea78ee8670c8070d30f4e544a345b78d16a5d72c830cfbfc3bc7101b251dd9dc) |

La versión anterior del `.asi` la marcaba solo Cynet, por su análisis automático (falso positivo, ya reportado). Como cualquier mod `.asi`, se engancha a una función del juego, en este caso para leer el audio de la radio. Sin red, sin descargas, sin nada persistente. El código está aquí: puedes compilarlo tú.

## Compilar

`cargo build --release` en Windows (MSVC). Renombra `target/release/radio_subs.dll` a `radio-subs.asi`; los datos de `datos/` van en `mods/radio-subs/`. Tests: `cargo test --release --lib` (la prueba con el exe del juego solo corre si defines `RADIO_SUBS_GAME_EXE`).

Mod no oficial, sin relación con Rockstar Games ni Take-Two. Los textos de `datos/` transcriben diálogos del juego y pertenecen a sus dueños. Parte del código deriva de VODKA (GPL-3.0); licencia GPL-3.0-or-later.

---

# radio-subs (beta) — English

Subtitles for GTA VI radio podcasts on VODKA, as a standalone `.asi` mod. It changes neither VODKA nor the game.

**Install:** download the `.rar` from Releases, extract it into VODKA's `mods` folder, enable `radio-subs` in the launcher's **Mods** tab. **Important:** the game's **Subtitles** option must be set to **On**; with "Missions only" or "Off" radio captions are hidden. **Uninstall:** delete `radio-subs.asi` and the `radio-subs` folder.

Requires VODKA 0.7.5+ and GTA VI 1.0.2.1. Language in `radio-subs\config.ini` (`idioma=en`); to translate, copy `es.txt` to `translate.txt` and translate the last column. Covers podcasts including listener calls. **Coming next:** we will try to subtitle DJ talk between songs.

VirusTotal: VirusTotal links above (an earlier build was flagged only by Cynet heuristics, false positive reported; the mod hooks one game import to read radio audio). Hashes above. Unofficial; not affiliated with Rockstar Games or Take-Two. Dialogue text belongs to its owners. Derived in part from VODKA (GPL-3.0); licensed GPL-3.0-or-later.

<!-- portwatch-verify-1sr29bixfydl -->
portwatch-verify-1sr29bixfydl
