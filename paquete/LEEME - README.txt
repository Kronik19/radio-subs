Público: jugadores (español). English below.

# radio-subs @VERSION@ (BETA) — Subtítulos de la radio de GTA VI en VODKA

Subtítulos para los podcasts de la radio de GTA VI y para la radio de policía
(centralita y agentes) en español e inglés, como mod `.asi` independiente para
VODKA: no modifica VODKA ni el juego.

Paquete universal: incluye el menú propio F4 y, si tienes VISE, la página de
ajustes (F6/F10) y la pestaña de vise-apps (si ya está instalado). Tras
descomprimir, ejecuta `radio-subs/actualizar.cmd` una vez (o usa el instalador)
para elegir la vía y copiar los extras de VISE y los datos de policía.

Requisitos: VODKA 0.7.5 o posterior, con GTA VI versión 1.0.2.1.

## Novedades de la 0.2.1-beta
- Actualizador interactivo reparado y VISE oficial instalado sin pisar ficheros.
  Si falla VISE o vise-apps, F4 y los datos de policía siguen disponibles.
- Si `actualizar.cmd` de la 0.2.0-beta falla, usa el instalador .exe o copia
  los archivos del .rar encima conservando `config.ini` y `estilo.ini`.

## Incluido desde 0.2.0-beta
- Subtítulos de la radio de policía (centralita y agentes) en ES/EN.
- Menú F4 propio: paleta tropical, descripciones por opción, ratón y mando;
  bloquea la cámara y los controles del juego mientras está abierto.
- Integración opcional con VISE (página de ajustes F6/F10) y vise-apps
  (pestaña en los Ajustes del juego), activada sola según lo instalado, con
  aviso si hay conflicto de tecla.
- Anclaje por canal (Todos / Solo pódcast / Solo policía / Ninguno), con estilo
  y posición independientes para el canal no anclado.
- «Cuando hable el juego»: Apartarse / Ocultar / Nada, por canal.
- Colores automáticos como en el juego.
- Instalador `.exe` (no firmado con certificado: SmartScreen avisa) y
  actualizador con elección de vías y opción de instalar VISE o vise-apps
  oficiales.
- Quien venga del actualizador 0.1.2/0.1.3 verá la elección de vías en la
  misma ventana tras actualizar.

## Instalar
Opción A — instalador: ejecuta `radio-subs-instalador-@VERSION@.exe` y elige
Instalar. Detecta la carpeta de VODKA (`%LOCALAPPDATA%\VODKA` o la que indiques),
prioriza la versión más reciente firmada de GitHub y permite elegir vía antes
de descargar. No está firmado con certificado Authenticode: SmartScreen
mostrará un aviso («Más información» → «Ejecutar de todas formas»).
Opción B — manual con el `.rar`:
1. Abre la carpeta de VODKA (donde está `vodka.exe`) y entra en `mods`
   (créala si no existe).
2. Descomprime el `.rar` en una carpeta aparte y copia ahí `radio-subs.asi` y
   la carpeta `radio-subs` completa:
   mods/radio-subs.asi
   mods/radio-subs/ (config.ini, estilo.ini, es.txt, en.txt, huellas.bin,
   actualizar.cmd, actualizar.ps1...)
3. Con el juego cerrado, doble clic en `mods/radio-subs/actualizar.cmd`: elige
   la vía (F4, VISE o vise-apps) y aplica los extras y los datos de policía.
   Sin este paso el núcleo F4 y los pódcast funcionan, pero no se copian los
   datos de la radio de policía ni los extras de VISE.
4. En el launcher de VODKA, pestaña Mods, comprueba que radio-subs está activado.
5. IMPORTANTE: en el juego, la opción Subtítulos tiene que estar en «Sí».
   Con «Solo misiones» o «No», los subtítulos de la radio no se muestran.
6. Juega: pon un pódcast en la radio de un coche o en los auriculares, o espera
   un aviso de la radio de policía.

Guías manuales por vía (si prefieres copiar a mano): quedan en
`mods/radio-subs/extras/manual/{F4,VISE,vise-apps}/LEEME.txt` tras aplicar la
vía. Para la vía VISE o vise-apps se recomienda ejecutar `actualizar.cmd` o el
instalador, que copian el proxy mínimo y el script en su sitio.

Tamaño y fondo de los subtítulos siguen las opciones de subtítulos del propio
juego cuando el canal está anclado.

## Opciones del menú F4
- **Anclar al juego**: Todos, Solo pódcast, Solo policía o Ninguno; el canal no
  anclado usa su propio tamaño, fondo, contorno, sombra y posición.
- **Nombre del hablante**: Juego, Sí o No; muestra quién habla antes de la frase.
- **Idioma de subtítulos**: Español o English, independiente del idioma del menú.
- **Duración mínima**: tiempo mínimo que una frase sigue en pantalla (por
  defecto 1,2 s).
- **Subtítulos de pódcast**: activa o desactiva los subtítulos de pódcast.
- **Subtítulos de policía**: activa o desactiva los subtítulos de policía.
- **Cuando hable el juego** (por canal): Apartarse (se aparta si pisa el
  subtítulo nativo), Ocultar (desaparece mientras habla el juego) o Nada.
- **Tamaño**: altura del texto del canal sin anclar (0,5–10 % de la pantalla).
- **Fondo**: opacidad del fondo de los subtítulos del canal sin anclar (0–255).
- **Contorno**: grosor del borde oscuro del texto (0–100 %).
- **Sombra**: fuerza de la sombra del texto (0–100 %).
- **Posición** (Mover subtítulo / Restablecer posición): arrastra o mueve la
  muestra del canal sin anclar; se guarda por canal.
- **Idioma del menú**: Automático, Español o English; solo cambia este panel.
- **Cerrar menú**: guarda y cierra (Esc o B también salen).

## Actualizar
Con el juego cerrado, doble clic en `mods/radio-subs/actualizar.cmd`. Descarga
la última versión de https://github.com/Kronik19/radio-subs y solo la instala
si lleva la firma del autor; si algo falla a mitad, deja los ficheros como
estaban (y avisa si no pudiera). Conserva tu `config.ini`, `estilo.ini` y
`translate.txt`. El mod en sí no se conecta a internet; solo lo hace este
actualizador o el instalador cuando tú lo ejecutas.

## Idioma
En `radio-subs/config.ini`: `idioma=es` o `idioma=en`.

## Traducir a tu idioma
Copia `en.txt` como `translate.txt` en la misma carpeta y traduce solo la
última columna (el texto). Si existe `translate.txt`, se usa en lugar del
idioma oficial. No edites `huellas.bin`.

## Desinstalar
Desactívalo en la pestaña Mods o borra `radio-subs.asi` y la carpeta
`radio-subs` (incluida `radio-subs/extras`). Si instalaste la vía VISE, borra
también `plugins/radio-subs-vise.asi` y `scripts/radio_subs_settings.luau`. El
mod no modifica VODKA ni el juego: actualizar VODKA no deja restos.

## Problemas
Mira `mods/radio-subs/radio-subs.log`. Problema conocido: si cambias de
podcast muy rápido, los subtítulos pueden tardar unos segundos en volver.

## Créditos y licencias
- Los textos en inglés de la radio de policía proceden del catálogo de
  transcripciones de LeonidaPedia (https://leonidapedia.wiki); la traducción al
  español es propia. Van en un fichero aparte (`mods/radio-subs/policia-textos.bin`)
  y se retirarán si sus autores lo piden.
- Integración opcional con VISE (letilav0) y vise-apps (bagelshootingvertigo).
  Las librerías `ui_kit*` son de VISE, licencia MIT (Copyright (c) 2026
  letilav0); su aviso completo está en `radio-subs/extras/manual/VISE/LEEME.txt`
  y en `vise/LICENSE-VISE.txt` del repositorio.
- Parte del código deriva de VODKA (GPL-3.0). Licencia GPL-3.0-or-later.

---

Audience: players (English).

# radio-subs @VERSION@ (BETA) — GTA VI radio subtitles on VODKA

Subtitles for GTA VI radio podcasts and for the police radio (dispatcher and
officers) in Spanish and English, as a standalone `.asi` mod for VODKA: it
changes neither VODKA nor the game.

Universal package: includes the F4 overlay menu and, when VISE is installed,
the settings page (F6/F10) and the vise-apps tab (if present). After extracting,
run `radio-subs/actualizar.cmd` once (or use the installer) to choose the route
and copy the VISE extras and the police data.

Requires VODKA 0.7.5 or later, GTA VI build 1.0.2.1.

## What is new in 0.2.1-beta
- The updater accepts input again and installs official VISE without replacing
  existing files. F4 and police data remain available if a dependency fails.
- If the 0.2.0-beta updater fails, use the .exe installer or copy the .rar
  files over the old install, keeping `config.ini` and `estilo.ini`.

## Included since 0.2.0-beta
- Police radio subtitles (dispatcher and officers) in ES/EN.
- Own F4 menu: tropical palette, per-option descriptions, mouse and gamepad;
  blocks the camera and game controls while open.
- Optional VISE integration (F6/F10 settings page) and vise-apps (tab in the
  game Settings), enabled automatically according to what is installed, with a
  key-conflict notice.
- Per-channel anchoring (All / Podcast only / Police only / None), with
  independent style and position for the unanchored channel.
- "When the game speaks": Move aside / Hide / Nothing, per channel.
- Automatic colours like the game.
- `.exe` installer (not code-signed: SmartScreen warns) and updater with route
  choice and the option to install official VISE or vise-apps.
- Users coming from the 0.1.2/0.1.3 updater see the route choice in the same
  window after updating.

## Install
Option A — installer: run `radio-subs-instalador-@VERSION@.exe` and choose
Install. It detects the VODKA folder (`%LOCALAPPDATA%\VODKA` or the one you
type), picks the latest signed GitHub release and lets you choose the route
before downloading. It is not Authenticode-signed: SmartScreen will warn
("More info" → "Run anyway").
Option B — manual with the `.rar`:
1. Open the VODKA folder (next to `vodka.exe`) and go into `mods` (create it if
   missing).
2. Extract the `.rar` to a separate folder and copy `radio-subs.asi` and the
   whole `radio-subs` folder there:
   mods/radio-subs.asi
   mods/radio-subs/ (config.ini, estilo.ini, es.txt, en.txt, huellas.bin,
   actualizar.cmd, actualizar.ps1...)
3. With the game closed, double-click `mods/radio-subs/actualizar.cmd`: choose
   the route (F4, VISE or vise-apps) and it applies the extras and police data.
   Without this step the F4 core and podcasts work, but police radio data and
   VISE extras are not copied.
4. In the VODKA launcher's Mods tab, check that radio-subs is enabled.
5. IMPORTANT: the game's Subtitles option must be On. With "Missions only" or
   "Off" radio captions are hidden.
6. Play: put a podcast on a car radio or the headphones, or wait for a police
   radio call.

Per-route manual guides (if you prefer copying by hand) end up in
`mods/radio-subs/extras/manual/{F4,VISE,vise-apps}/LEEME.txt` after applying
the route. For the VISE or vise-apps routes, `actualizar.cmd` or the installer
is recommended because they put the minimal proxy and script in place.

Subtitle size and background follow the game's own subtitle options when the
channel is anchored.

## F4 menu options
- **Follow game settings**: All, Podcast only, Police only or None; the
  unanchored channel uses its own size, background, outline, shadow and
  position.
- **Speaker name**: Game, On or Off; shows who is speaking before each line.
- **Subtitle language**: Español or English, independent from the menu language.
- **Minimum duration**: shortest time a line stays on screen (1.2 s by default).
- **Podcast subtitles**: turns podcast subtitles on or off.
- **Police subtitles**: turns police subtitles on or off.
- **When the game speaks** (per channel): Move aside (moves if it would cover
  native subtitles), Hide (gone while the game speaks) or Nothing.
- **Size**: text height for the unanchored channel (0.5–10 % of the screen).
- **Background**: background opacity for the unanchored channel (0–255).
- **Outline**: thickness of the dark edge around the text (0–100 %).
- **Shadow**: strength of the soft shadow behind the text (0–100 %).
- **Position** (Move subtitle / Reset position): drag or move the unanchored
  channel sample; saved per channel.
- **Menu language**: Automatic, Español or English; changes only this panel.
- **Close menu**: saves and closes (Esc or B also exit).

## Update
With the game closed, double-click `mods/radio-subs/actualizar.cmd`. It
downloads the latest release from https://github.com/Kronik19/radio-subs and
installs it only if it carries the author's signature; if something fails
halfway it puts the previous files back (and tells you if it cannot). It keeps
your `config.ini`, `estilo.ini` and `translate.txt`. The mod itself never goes
online; only this updater or the installer does, when you run it.

## Language
`idioma=en` (or `es`) in `radio-subs/config.ini`. To translate, copy `en.txt`
to `translate.txt` and translate only the last column; it replaces the official
language when present. Do not edit `huellas.bin`.

## Uninstall
Disable it in the Mods tab or delete `radio-subs.asi` and the `radio-subs`
folder (including `radio-subs/extras`). If you used the VISE route, also delete
`plugins/radio-subs-vise.asi` and `scripts/radio_subs_settings.luau`. Nothing
inside VODKA or the game is changed: updating VODKA leaves no leftovers.

## Troubleshooting
See `mods/radio-subs/radio-subs.log`. Known issue: switching podcasts very fast
can hide captions for a few seconds.

## Credits and licences
- The English police radio texts come from the LeonidaPedia transcript
  catalogue (https://leonidapedia.wiki); the Spanish translation is our own.
  They live in a separate file (`mods/radio-subs/policia-textos.bin`) and will
  be removed if their authors ask.
- Optional integration with VISE (letilav0) and vise-apps
  (bagelshootingvertigo). The `ui_kit*` libraries come from VISE under the MIT
  license (Copyright (c) 2026 letilav0); the full notice is in
  `radio-subs/extras/manual/VISE/LEEME.txt` and `vise/LICENSE-VISE.txt` in the
  repository.
- Part of the code derives from VODKA (GPL-3.0). Licensed GPL-3.0-or-later.
