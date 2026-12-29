Público: jugadores y desarrolladores (ES + EN). Guía para personas y guía para agentes.

# radio-subs 0.2.2-beta

![radio-subs: subtítulos de podcasts y radio de policía para GTA VI](docs/imagenes/portada.jpg)

Subtítulos para los podcasts de la radio de GTA VI y para la radio de policía
(centralita y agentes) en español e inglés, como mod `.asi` independiente para
VODKA: no modifica VODKA ni el juego y sigue funcionando tras actualizar VODKA.

| Radio de policía / Police radio | Menú F4 / F4 menu |
| --- | --- |
| ![Subtítulos de la radio de policía](docs/imagenes/policia.jpg) | ![Menú F4 de radio-subs](docs/imagenes/menu-f4.jpg) |

*Ilustraciones, no capturas del juego; el menú sí es el del mod. / Artwork, not in-game screenshots; the menu is the mod's own.*

**¿Buscas más cobertura?** Recomendamos [Subtitles Plus](https://github.com/nemojinn/subtitles-plus), de nemojinn: además de los pódcast, cubre el resto de la radio (programas, DJs, noticias y anuncios), la TV, los vídeos del móvil y las conversaciones de la calle. Ofrece inglés, español y ruso; por ahora, las conversaciones de la calle solo están en inglés. Requiere VISE 0.9.10 o posterior.

**Cuándo elegir radio-subs:** no necesita VISE y permite ajustar por separado el tamaño, fondo, contorno, sombra y posición de los subtítulos de pódcast y de policía. **Usa uno u otro, no ambos:** los pódcast pueden mostrar dos juegos de subtítulos (informado por nemojinn vía aVIary). Si cambias a Subtitles Plus, quita primero `mods/radio-subs.asi`.

## Características

- Subtítulos sincronizados de **podcasts**, incluidas las llamadas de oyentes,
  en la radio del coche y en los auriculares a pie.
- Subtítulos de la **radio de policía**: centralita y respuestas de agentes,
  en español e inglés.
- **Menú propio F4**: paleta tropical, descripciones por opción, ratón y mando;
  mientras está abierto bloquea la cámara y los controles del juego.
- **Integración opcional con VISE** (página de ajustes con aspecto del juego,
  F6/F10) y con **vise-apps** (pestaña en los Ajustes del juego). Se activa
  automáticamente según lo que tengas instalado y avisa si otro mod usa F4.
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

## Controles

- **Menú F4, teclado:** con el juego enfocado, F4 abre o cierra (salvo que hayas cambiado `menu_tecla`; F3 de versiones antiguas se convierte en F4). ↑/↓ seleccionan una fila; Tab avanza. ←/→ cambia su valor. Intro ejecuta la acción, alterna un interruptor o avanza un selector; no cambia un deslizador. Esc vuelve del modo Mover o cierra el menú. También puedes activar **Cerrar menú**.
- **Ratón:** no abre el menú. Con el botón izquierdo pulsa filas, opciones o flechas del selector; haz clic o arrastra sobre un deslizador y suelta para guardar. Activa **Mover subtítulo** y arrastra la muestra; también puedes arrastrar directamente la muestra del canal independiente. Pulsa el panel de instrucciones para salir de Mover.
- **Mando XInput:** mantén Atrás/Back (View en mandos Xbox modernos) + RB durante 0,6 s para abrir o cerrar; suelta ambos antes de repetir. Cruceta ↑/↓ selecciona y ←/→ cambia; A equivale a Intro y B a Esc. `menu_mando=1` habilita este mando por defecto. En **Mover subtítulo** las cuatro flechas o la cruceta mueven la muestra; Intro/A o Esc/B vuelven al menú y conservan la posición.
- **Aviso de inicio:** aparece automáticamente; ↑/↓ o cruceta ↑/↓ seleccionan; Intro/A confirma. Esc/B o cerrar la ventana (Alt+F4) elige la última opción segura. No se puede pulsar una opción con el ratón ni con su número.
- **VISE con ui_kit:** F6 o LB + cruceta izquierda abre/cierra el acceso directo; F10 o LB + RB abre el menú compartido Mods. Selecciona **Subtítulos de radio**. Flechas o cruceta (también stick izquierdo cuando está disponible) navegan y cambian; Intro/A confirma; Retroceso/B vuelve o cierra; Q/E o LB/RB cambian de pestaña; F/Y pide confirmación para restaurar ajustes en esa página. No hay un control de ratón propio de radio-subs para esa página. Con **vise-apps**, entra en Ajustes del juego → Mod settings y usa los controles que indique ese menú.

## Opciones del menú F4

Los ajustes se guardan al cambiarlos (o al soltar después de arrastrar). Las seis filas de aspecto y posición aparecen por separado para cada canal **sin anclar**.

| Opción | Valores o acción | Valor inicial |
| --- | --- | --- |
| Anclar al juego | Todos / Solo pódcast / Solo policía / Ninguno; los canales anclados siguen el tamaño y fondo del juego | Todos |
| Nombre del hablante | Juego / Sí / No | Juego |
| Idioma de subtítulos | Español / English | Español |
| Duración mínima | 0–3,0 s, pasos de 0,1 s | 1,2 s |
| Subtítulos de pódcast | Sí / No | Sí |
| Subtítulos de policía | Sí / No | Sí |
| Cuando hable el juego (pódcast y policía, por separado) | Apartarse si se solapa con el subtítulo del juego / Ocultar / Nada | Apartarse en ambos |
| Tamaño (por canal) | 0,5–10 % de la altura de la ventana; saltos de 0,1 puntos | 2,8 % (heredado) |
| Fondo (por canal) | Alfa 0–255; las flechas cambian de 5 en 5 | 0, transparente (heredado) |
| Contorno (por canal) | 0–100 %, de 1 en 1 | 13 % (heredado) |
| Sombra (por canal) | 0–100 %, de 1 en 1 | 10 % (heredado) |
| Mover subtítulo (por canal) | Cambia la posición de la muestra; el INI guarda coordenadas relativas 0–1 | Automática, sin posición manual |
| Restablecer posición (por canal) | Quita la posición manual del canal; vuelve a Automática | Acción, sin valor |
| Idioma del menú | Automático (idioma de interfaz de Windows) / Español / English | Automático |
| Cerrar menú | Cierra el panel | Acción, sin valor |

VISE ofrece las opciones equivalentes donde se aplican y, además, tamaño y fondo base (0,5–10 % y 0–255, por defecto 2,8 % y 0), contorno y sombra base (0–100 %, por defecto 13 % y 10 %), restaurar posición base (Automática), restaurar ajustes con confirmación, información y versión (solo lectura). Usa F4 para arrastrar o mover la muestra.

## Aviso de inicio y compatibilidad

- Si otro mod usa F4, puedes pasar radio-subs a F5 (opción inicial) o F6, desactivar la vía F4, o conservarla (Esc/B/cerrar). Si F6 ya abre VISE, elige F5 o cambia `menu_tecla`. Si falta una vía VISE seleccionada, puedes quitarla (opción inicial) o dejarla inactiva hasta instalar lo que falta. Al responder un conflicto se guarda `menu_aviso=1`.
- Si el actualizador antiguo dejó VISE sin los extras, el aviso ofrece **Entendido** y recomienda volver a ejecutar `actualizar.cmd`; confirmar, Esc/B o cerrar guarda `menu_aviso_extras=1`. Son dos avisos independientes: puedes ver el segundo después de responder el primero. Si reaparece el mismo, comprueba que `mods/radio-subs/config.ini` sea escribible. Para volver a habilitar un aviso deliberadamente, borra su clave o ponla a `0` con el juego cerrado; solo se mostrará si sigue la causa.

## Instalación

Requisitos: Windows 10/11 de 64 bits, VODKA 0.7.5 o posterior, GTA VI 1.0.2.1.
La opción **Subtítulos** del juego debe estar en **Sí** (con «Solo misiones» o
«No» no se muestran los subtítulos de la radio). VISE 0.6+ y vise-apps 0.2.0
son opcionales.

**Instalador (recomendado).** Descarga y ejecuta
`radio-subs-instalador-0.2.2-beta.exe`. Elige Instalar; detecta la carpeta de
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

**Manual por vía.** Descarga `radio-subs-0.2.2-beta.rar`, descomprímelo en una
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

**ZIP de copiar y pegar.** Extrae `radio-subs-0.2.2-beta.zip` en una carpeta aparte y copia `radio-subs.asi` y `radio-subs/` en `mods/`. Incluye los datos de policía ya separados. Para VISE, sigue `opcional-VISE-optional/LEEME.txt`; si ya existe un `ui_kit`, conserva el de VISE. Este ZIP no incluye actualizador.

Desinstalar: borra `mods\radio-subs.asi` y `mods\radio-subs\` (incluida
`extras`); si usaste VISE, borra también `plugins\radio-subs-vise.asi` y
`scripts\radio_subs_settings.luau`. No deja nada más.

Idioma: `radio-subs\config.ini` (`idioma=es` o `en`). Para traducir a otro
idioma, copia `en.txt` como `translate.txt` y traduce la última columna. Estilo
y colores por hablante: `radio-subs\estilo.ini`; el tamaño y el fondo siguen las
opciones de subtítulos del juego cuando el canal está anclado.

## Seguridad y hashes

| Archivo / Asset | Bytes | SHA-256 | VirusTotal |
| --- | ---: | --- | --- |
| `radio-subs-0.2.2-beta.rar` | 99,394,345 | `ab754c3449a328a28738f654e52d3ca3cd3ea21ec39bfd6d27bde788ea30a17e` | [buscar](https://www.virustotal.com/gui/file/ab754c3449a328a28738f654e52d3ca3cd3ea21ec39bfd6d27bde788ea30a17e) |
| `radio-subs-0.2.2-beta.zip` | 99,398,133 | `fede80eb115c5201b22129c8de79f2be761a8b019edc4c0bb30dbfee21a087de` | [buscar](https://www.virustotal.com/gui/file/fede80eb115c5201b22129c8de79f2be761a8b019edc4c0bb30dbfee21a087de) |
| `radio-subs-instalador-0.2.2-beta.exe` | 401,920 | `ffebf8254ec136b84e07f1d143277f6a3f1485ac1e4368ccdf3879606ac28130` | [buscar](https://www.virustotal.com/gui/file/ffebf8254ec136b84e07f1d143277f6a3f1485ac1e4368ccdf3879606ac28130) |
| `radio-subs.asi` (dentro del `.rar`) | 90,676,559 | `cc8b33ddc4a85fe67458a2028154cf10df4b2dbc2f969eaf4aee000b08752265` | [buscar](https://www.virustotal.com/gui/file/cc8b33ddc4a85fe67458a2028154cf10df4b2dbc2f969eaf4aee000b08752265) |

El instalador no está firmado con certificado Authenticode (SmartScreen avisa);
las releases y el actualizador sí van firmados (RSA-3072). El código está en
este repositorio y se puede compilar. Un motor heurístico (Cynet) marcó una
entrega anterior del `.asi` por su análisis automático: falso positivo, ya
reportado. Como cualquier mod `.asi`, se engancha a funciones del juego, aquí
para leer el audio de la radio; el mod no tiene red, descargas ni nada
persistente.

**English.** The installer is not Authenticode-signed (SmartScreen warns);
releases and the updater are signed (RSA-3072). The code is in this repository
and can be compiled. One heuristic engine (Cynet) flagged an earlier `.asi`
build through its automatic analysis: a false positive, already reported. Like
any `.asi` mod, it hooks game functions, here to read the radio audio; the mod
has no networking, downloads or anything persistent.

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
- **English.** VISE (letilav0) and vise-apps (bagelshootingvertigo) are optional
  dependencies. The `scripts/lib/ui_kit*` files in the extras come from VISE
  under the MIT licence, Copyright (c) 2026 letilav0; the full notice is in
  `vise/LICENSE-VISE.txt` and `radio-subs/extras/manual/VISE/LEEME.txt`. Part of
  the code derives from VODKA (GPL-3.0). Licensed GPL-3.0-or-later. Unofficial
  mod, not affiliated with Rockstar Games or Take-Two. The texts in `datos/`
  transcribe game dialogue and belong to their owners.

---

# radio-subs 0.2.2-beta — English

Subtitles for GTA VI radio podcasts and for the police radio (dispatcher and
officers) in Spanish and English, as a standalone `.asi` mod for VODKA: it
changes neither VODKA nor the game and keeps working after VODKA updates.

**Want wider coverage?** We recommend [Subtitles Plus](https://github.com/nemojinn/subtitles-plus) by nemojinn: besides podcasts, it covers the rest of the radio (talk shows, DJs, news, and ads), TV, phone videos, and street talk. It offers English, Spanish, and Russian; street talk is English-only for now. It requires VISE 0.9.10 or later.

**When to choose radio-subs:** it does not need VISE and lets you set the size, background, outline, shadow, and position separately for podcast and police subtitles. **Use one or the other, not both:** podcasts can show two sets of subtitles (reported by nemojinn via aVIary). If switching to Subtitles Plus, remove `mods/radio-subs.asi` first.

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

## Controls

- **F4 menu, keyboard:** with the game focused, F4 opens or closes it (unless you changed `menu_tecla`; the old F3 default migrates to F4). ↑/↓ selects a row; Tab moves down. ←/→ changes the value. Enter runs an action, flips a switch, or advances a selector; it does not change sliders. Esc leaves Move mode or closes the menu. You can also activate **Close menu**.
- **Mouse:** it cannot open the menu. Left-click rows, options or selector arrows; click or drag a slider and release to save. Activate **Move subtitle** and drag the sample; you can also drag the unanchored channel's sample directly. Click the instruction panel to leave Move mode.
- **XInput gamepad:** hold Back (View on modern Xbox controllers) + RB for 0.6 s to open or close; release both before repeating. D-pad ↑/↓ selects and ←/→ changes; A is Enter and B is Esc. `menu_mando=1` enables this gamepad by default. In **Move subtitle**, all four arrows or D-pad directions move the sample; Enter/A or Esc/B returns to the menu and keeps the position.
- **First-run notice:** opens automatically; ↑/↓ or D-pad ↑/↓ selects; Enter/A confirms. Esc/B or closing the window (Alt+F4) picks the last, safe option. Clicking an option or pressing its number does not select it.
- **VISE with ui_kit:** F6 or LB + D-pad left opens/closes the shortcut; F10 or LB + RB opens the shared Mods menu. Select **Radio subtitles**. Arrow keys or D-pad (also the left stick when available) navigate and adjust; Enter/A confirms; Backspace/B goes back or closes; Q/E or LB/RB switches tabs; F/Y asks before restoring settings on that page. radio-subs provides no mouse controls for this page. With **vise-apps**, open the game's Settings → Mod settings and use the controls shown there.

## F4 menu options

Changes save as you make them (or on release after dragging). The six appearance and position rows are shown separately for each **unanchored** channel.

| Option | Values or action | Initial value |
| --- | --- | --- |
| Anchor to the game | All / Podcast only / Police only / None; anchored channels use the game's size and background | All |
| Speaker name | Game / On / Off | Game |
| Subtitle language | Español / English | Español |
| Minimum duration | 0–3.0 s in 0.1 s steps | 1.2 s |
| Podcast subtitles | On / Off | On |
| Police subtitles | On / Off | On |
| When the game speaks (podcast and police, separately) | Move aside if overlapping the game's caption / Hide / Nothing | Move aside for both |
| Size (per channel) | 0.5–10% of window height in 0.1-point steps | 2.8% (inherited) |
| Background (per channel) | Alpha 0–255; arrow keys adjust by 5 | 0, transparent (inherited) |
| Outline (per channel) | 0–100% in 1-point steps | 13% (inherited) |
| Shadow (per channel) | 0–100% in 1-point steps | 10% (inherited) |
| Move subtitle (per channel) | Repositions the sample; the INI stores relative coordinates from 0 to 1 | Automatic, no manual position |
| Reset position (per channel) | Clears the channel's manual position; returns to Automatic | Action, no value |
| Menu language | Automatic (Windows UI language) / Español / English | Automatic |
| Close menu | Closes the panel | Action, no value |

VISE provides the equivalent options where applicable, plus base size and background (0.5–10% and 0–255; defaults 2.8% and 0), base outline and shadow (0–100%; defaults 13% and 10%), reset base position (Automatic), restore settings with confirmation, information, and version (read-only). Use F4 to drag or move the sample.

## First-run notice and compatibility

- If another mod uses F4, you can move radio-subs to F5 (initial selection) or F6, turn off the F4 route, or keep it (Esc/B/close). If F6 already opens VISE, choose F5 or change `menu_tecla`. If a selected VISE route is missing, turn it off (initial selection) or leave it inactive until you install the missing files. Answering a conflict saves `menu_aviso=1`.
- If an old updater left VISE without the extras, the notice offers **Got it** and suggests running `actualizar.cmd` again; confirming, Esc/B or closing saves `menu_aviso_extras=1`. These notices are independent: you may see the second after answering the first. If the same notice returns, check that `mods/radio-subs/config.ini` is writable. To deliberately re-enable a notice, remove its key or set it to `0` with the game closed; it will only appear if its trigger is still present.

## Installation

Requires Windows 10/11 64-bit, VODKA 0.7.5 or later, GTA VI 1.0.2.1. The game's
**Subtitles** option must be **On** (with "Missions only" or "Off" radio
captions are hidden). VISE 0.6+ and vise-apps 0.2.0 are optional.

**Installer (recommended).** Download and run
`radio-subs-instalador-0.2.2-beta.exe`. Choose Install; it finds the VODKA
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

**Manual per route.** Download `radio-subs-0.2.2-beta.rar`, extract it to a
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

**Copy-and-paste ZIP.** Extract `radio-subs-0.2.2-beta.zip` to a separate folder and copy `radio-subs.asi` and `radio-subs/` into `mods/`. The police data is already unpacked. For VISE, see `opcional-VISE-optional/LEEME.txt`; keep VISE’s own `ui_kit` if present. This ZIP does not include the updater.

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

Build (Windows MSVC, offline): `cargo build --release --offline` for the mod
(set `RUSTFLAGS` with `--remap-path-prefix` and `-C link-arg=/PDBALTPATH:%_PDB%`
before packaging, so no local paths end up in the DLL; it logs
`radio-subs.asi <version> cargado desde ...`), `cargo build --release --offline`
in `instalador/` and `vise-proxy/`. Run tests: `cargo test
--release --offline` (153 tests), `cargo test --release --offline` in `instalador/` (12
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
