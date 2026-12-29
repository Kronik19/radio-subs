Público: jugadores (español). English below.

# radio-subs @VERSION@ (BETA) — Subtítulos de la radio de GTA VI en VODKA

Subtítulos para los podcasts de la radio de GTA VI y para la radio de policía
(centralita y agentes) en español e inglés, como mod `.asi` independiente para
VODKA: no modifica VODKA ni el juego.

**¿Buscas más cobertura?** Recomendamos [Subtitles Plus](https://github.com/nemojinn/subtitles-plus), de nemojinn: además de los pódcast, cubre el resto de la radio (programas, DJs, noticias y anuncios), la TV, los vídeos del móvil y las conversaciones de la calle. Ofrece inglés, español y ruso; por ahora, las conversaciones de la calle solo están en inglés. Requiere VISE 0.9.10 o posterior.

**Cuándo elegir radio-subs:** no necesita VISE y permite ajustar por separado el tamaño, fondo, contorno, sombra y posición de los subtítulos de pódcast y de policía. **Usa uno u otro, no ambos:** los pódcast pueden mostrar dos juegos de subtítulos (informado por nemojinn vía aVIary). Si cambias a Subtitles Plus, quita primero `mods/radio-subs.asi`.

Paquete universal: incluye el menú propio F4 y, si tienes VISE, la página de
ajustes (F6/F10) y la pestaña de vise-apps (si ya está instalado). Tras
descomprimir, ejecuta `radio-subs/actualizar.cmd` una vez (o usa el instalador)
para elegir la vía y copiar los extras de VISE y los datos de policía.

Requisitos: VODKA 0.7.5 o posterior, con GTA VI versión 1.0.2.1.

## Novedades de la 0.2.2-beta
- Corrige un cierre al iniciar el juego si aparecía el aviso inicial por un
  conflicto de tecla con otro mod o porque faltaban extras de VISE (issue #1).

## Incluido desde 0.2.1-beta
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

**ZIP de copiar y pegar:** extrae en una carpeta aparte y copia `radio-subs.asi` y `radio-subs/` en `mods/`. Incluye los datos de policía ya separados. Para VISE, sigue `opcional-VISE-optional/LEEME.txt`; si ya existe un `ui_kit`, conserva el de VISE. Este ZIP no incluye actualizador.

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

**Want wider coverage?** We recommend [Subtitles Plus](https://github.com/nemojinn/subtitles-plus) by nemojinn: besides podcasts, it covers the rest of the radio (talk shows, DJs, news, and ads), TV, phone videos, and street talk. It offers English, Spanish, and Russian; street talk is English-only for now. It requires VISE 0.9.10 or later.

**When to choose radio-subs:** it does not need VISE and lets you set the size, background, outline, shadow, and position separately for podcast and police subtitles. **Use one or the other, not both:** podcasts can show two sets of subtitles (reported by nemojinn via aVIary). If switching to Subtitles Plus, remove `mods/radio-subs.asi` first.

Universal package: includes the F4 overlay menu and, when VISE is installed,
the settings page (F6/F10) and the vise-apps tab (if present). After extracting,
run `radio-subs/actualizar.cmd` once (or use the installer) to choose the route
and copy the VISE extras and the police data.

Requires VODKA 0.7.5 or later, GTA VI build 1.0.2.1.

## What is new in 0.2.2-beta
- Fixes a crash at game startup when the first-run notice appeared because
  another mod used the same menu key or VISE extras were missing (issue #1).

## Included since 0.2.1-beta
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

**Copy-and-paste ZIP:** extract to a separate folder and copy `radio-subs.asi` and `radio-subs/` into `mods/`. The police data is already unpacked. For VISE, see `opcional-VISE-optional/LEEME.txt`; keep VISE’s own `ui_kit` if present. This ZIP does not include the updater.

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
