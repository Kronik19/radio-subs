# Changelog / Registro de cambios

## 0.2.2-beta — 2026-12-29

- ES: Corrige un cierre al iniciar el juego si aparecía el aviso inicial por un
  conflicto de tecla con otro mod o porque faltaban extras de VISE ([#1](https://github.com/Kronik19/radio-subs/issues/1)).
- EN: Fixes a crash at game startup when the first-run notice appeared because
  another mod used the same menu key or VISE extras were missing ([#1](https://github.com/Kronik19/radio-subs/issues/1)).

## 0.2.1-beta — 2026-12-27

- **ES:** `actualizar.cmd` vuelve a admitir respuestas. El actualizador y el instalador seleccionan y verifican el Runner Bundle oficial de VISE y conservan los archivos existentes. Si VISE o vise-apps no se pueden instalar, el mod conserva F4 y los datos de policía.
- **EN:** `actualizar.cmd` accepts input again. Both installers select and verify the official VISE Runner Bundle without overwriting existing files. If VISE or vise-apps cannot be installed, F4 and the police radio data remain available.

## 0.2.0-beta — 2026-12-27

### Español

- **Subtítulos de la radio de policía** (centralita y agentes) en ES/EN.
- **Menú propio F4**: paleta tropical, descripción por opción, ratón y mando;
  bloquea cámara y controles del juego mientras está abierto.
- **Integración opcional con VISE** (página de ajustes F6/F10) y **vise-apps**
  (pestaña en Ajustes del juego); se activa según lo instalado y avisa si hay
  conflicto de tecla.
- **Anclaje por canal** (Todos / Solo pódcast / Solo policía / Ninguno) con
  estilo y posición independientes para el canal no anclado.
- **«Cuando hable el juego»**: Apartarse / Ocultar / Nada, por canal.
- **Colores automáticos** como en el juego.
- **Instalador `.exe`** (no firmado con certificado: SmartScreen avisa) y
  actualizador con elección de vías y opción de instalar VISE o vise-apps
  oficiales. Quien venga del actualizador 0.1.2/0.1.3 verá la elección en la
  misma ventana tras actualizar.
- Datos de policía empaquetados en el payload de extras de `radio-subs.asi`
  (el `.rar` mantiene el inventario exacto que aceptan los actualizadores
  0.1.2/0.1.3).
- Créditos de los textos en inglés de la radio de policía a LeonidaPedia
  (traducción al español propia), en fichero aparte y retirables si lo piden;
  aviso de licencia MIT de las librerías `ui_kit` de VISE.

### English

- **Police radio subtitles** (dispatcher and officers) in ES/EN.
- **Own F4 menu**: tropical palette, per-option description, mouse and gamepad;
  blocks camera and game controls while open.
- **Optional VISE integration** (F6/F10 settings page) and **vise-apps** (tab
  in the game Settings); enabled according to what is installed, with a
  key-conflict warning.
- **Per-channel anchoring** (All / Podcast only / Police only / None) with
  independent style and position for the unanchored channel.
- **"When the game speaks"**: Move aside / Hide / Nothing, per channel.
- **Automatic colours** like the game.
- **`.exe` installer** (not code-signed: SmartScreen warns) and updater with
  route choice and the option to install official VISE or vise-apps. Users
  coming from the 0.1.2/0.1.3 updater see the choice in the same window after
  updating.
- Police data packaged in the extras payload of `radio-subs.asi` (the `.rar`
  keeps the exact inventory accepted by updaters 0.1.2/0.1.3).
- Credits for the English police radio texts to LeonidaPedia (Spanish
  translation our own), in a separate file removable on request; MIT notice for
  VISE `ui_kit` libraries.

## 0.1.3-beta — 2026-12-21

- Podcast subtitles including listener calls; car radio and headphones.
- Signed updater (RSA-3072), all-or-nothing install, no downgrades, keeps
  configuration; Spanish and English with `translate.txt` fallback.
- Spanish version: subtítulos de podcasts con llamadas, radio del coche y
  auriculares; actualizador firmado RSA-3072, todo o nada, sin bajar de
  versión y conservando la configuración; español e inglés con `translate.txt`.
