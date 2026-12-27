# Ajustes de radio-subs en VISE (vise-apps y ui_kit)

Este documento cubre las dos vías de ajustes dentro del juego, alternativas o
complementarias al menú propio del mod (tecla `menu_tecla`, F4 en la build
`menu-overlay`):

- **(A) [vise-apps](https://github.com/bagelshootingvertigo/vise-apps)
  `vise-mod-settings.asi` (0.2.0):** sección **Subtítulos de radio** en la
  pestaña **Mod settings / Ajustes de mods** de los Ajustes del propio juego.
- **(B) [VISE](https://github.com/letilav0/VISE) `ui_kit`:** página **Subtítulos
  de radio** con pestañas, interruptores, selectores y deslizadores, más una
  entrada con aspecto de menú de pausa.

Las dos vías, el menú F4 y el fichero `config.ini` pasan por el mismo puente
(`src/settings_bridge.rs`): mismas claves, misma validación y recarga en
caliente. La fuente de verdad siguen siendo `mods/radio-subs/config.ini` y
`mods/radio-subs/estilo.ini`.

## Cómo se registra cada sistema (y qué opciones admite)

### (A) vise-apps 0.2.0 — pestaña «Mod settings»

- Es un **plugin de VISE** (`plugins/vise-mod-settings.asi`) que añade una
  pestaña a los Ajustes nativos del juego (build 1.0.2.1) con **filas de
  interruptor Sí/No** (el widget de interruptor del propio juego).
- **No hay API C, ni fichero JSON/INI de mods, ni Luau obligatorio.** El mod
  habla con el plugin por el **bus de eventos de VISE** (ABI 1.3):
  - mod → plugin: `vise-mod-settings:offer` con
    `{ id, title, rows = { { key, label, on }, ... } }`
  - plugin → mod: `vise-mod-settings:set` con `{ id, key, on }` (el jugador
    cambió el interruptor; el mod guarda y vuelve a ofrecer)
  - mod → plugin: `vise-mod-settings:gone` `{ id }` al descargarse
  - plugin → mod: `vise-mod-settings:ask` `{}` al arrancar
- **Solo admite interruptores booleanos** (`on = true/false`) y etiquetas de
  texto; no hay deslizadores, selectores de 3 valores ni posiciones.
  Requiere **VISE 0.6.0 o posterior** (bus de eventos) y título 1.0.2.1.
- Lo ofrece **nuestro plugin puente** (`plugins/radio-subs-vise.asi`, el proxy
  mínimo que reenvía al `.asi` principal de `mods/`), no hace falta el script
  Luau para esta vía. Filas ofrecidas (mismas claves que `config.ini`):
  - `subtitulos_podcast` — Subtítulos de pódcast
  - `subtitulos_policia` — Subtítulos de policía
  - `anclar_podcast` / `anclar_policia` — Anclar pódcast / Anclar policía
    (interruptores que ajustan `anclar_juego` entre `todos`, `podcast`,
    `policia` y `ninguno`)
  - `nombre_hablante` — Mostrar nombre del hablante (Sí → `si`, No → `no`;
    `juego` se muestra como No y no se puede volver a `juego` desde aquí:
    limitación de un interruptor de dos estados en un ajuste de tres).
- Las etiquetas y el título se envían en **ES/EN** según el idioma del juego
  (`LOCALIZATION::GET_CURRENT_LANGUAGE`); se vuelve a ofrecer al cambiarlo.
- No caben: `ceder_nativos_podcast` / `ceder_nativos_policia`
  (Apartarse/Ocultar/Nada), `idioma`, los tamaños/fondos/contornos/sombras por
  canal, `duracion_minima_ms`, `menu_posicion`, `menu_tecla`, `menu_mando` ni
  `menus`. Esas siguen en el menú F4 y en la página ui_kit.

### (B) VISE `ui_kit` (Luau) — página «Subtítulos de radio»

- `scripts/lib/ui_kit*.luau` + `ui_kit_atlas.png` son el kit de interfaz de
  VISE (introducido en VISE 0.4.0; el ejemplo de ajustes usa `UI.page` con
  pestañas). No es un sistema de registro de mods en C: es una librería Luau.
- La página se crea con `UI.page({ title, tabs = { { name, rows } } })`:
  - `UI.toggle(label, on, fn, { id, desc })` — interruptores.
  - `UI.choice(label, opciones, índice, fn, { id, desc })` — selectores.
  - `UI.slider(label, { min, max, step, value, id, desc }, fn)` — deslizadores.
  - `UI.action(label, fn, { desc, detail })` — acciones y ayuda.
  - `on_key = function(page, action) ... end` con `hints = { {"extra", ...} }`
    — Y/F abre «Restablecer ajustes» (llama a `UI.confirm`).
  - `UI.register(nombre, pantalla, { desc })` — entrada en la página **Mods**
    compartida por todos los scripts del kit (**F10** o LB+RB en VISE 0.7.x).
  - `UI.pause({ rows = { UI.submenu(...) } })` — pantalla con el aspecto del
    menú de pausa (logo VI y filas con iconos). El script la abre con una tecla
    propia (**F6** o LB + D-pad izquierda; `PAD_KEY`/`PAD_BUTTONS` en el
    script) y su fila abre la página.
- **Un script Luau de VISE no puede escribir ficheros ni llamar a funciones
  FFI**: no hay `io.open` ni `require` de librerías nativas; `vise.storage`
  solo escribe el JSON privado del script en `scripts/.data/`. Por eso la
  página **no** toca `config.ini`: emite eventos por el bus de VISE y el proxy
  (`plugins/radio-subs-vise.asi` → `mods/radio-subs.asi`) hace la escritura
  con el módulo común de Rust. `vise.storage` no se usa para estos ajustes
  (evita dos fuentes de verdad).
- Eventos usados por el script:
  - `radio-subs:hello` `{}` → el puente responde `radio-subs:state`
  - `radio-subs:state` (puente → script) con `{ ok, version, lang, menus,
    values = { <clave de config.ini> = ... } }`
  - `radio-subs:set` `{ key = "<clave>", value = <bool|número|texto> }` →
    `radio-subs:set-result` `{ ok, key, error? }`
  - `radio-subs:reset` `{}` o `{ keys = {...} }` → `radio-subs:reset-result`
- Opciones de la página, con los **ids iguales a las claves de config.ini /
  estilo.ini**:
  - Pestaña **Subtítulos**: interruptores `subtitulos_podcast`,
    `subtitulos_policia`; selector `anclar_juego` (Todos / Solo pódcast /
    Solo policía / Ninguno; por defecto Todos); selector `nombre_hablante`
    (Juego / Sí / No).
  - Pestaña **Cuando hable el juego**: selectores `ceder_nativos_podcast` y
    `ceder_nativos_policia` (Apartarse / Ocultar / Nada).
  - Pestaña **Aspecto**: deslizadores base (`menu_tamano_pct`,
    `menu_fondo_alfa`, `duracion_minima_ms`, `contorno_pct`, `sombra_pct`) y
    deslizadores propios de cada canal (`podcast_tamano`,
    `podcast_fondo_alfa`, `podcast_contorno_pct`, `podcast_sombra_pct`, y los
    `policia_*` equivalentes) con acciones «Restablecer posición» por canal
    (`podcast_reset_pos`/`policia_reset_pos` emiten `*_pos_x` y `*_pos_y` a
    `auto`). Si el kit permite ocultar filas (`row.hidden`, como en
    `ui_kit_pause`), las filas propias de un canal se ocultan mientras ese
    canal está anclado y reaparecen al desanclarlo.
  - Pestaña **Sistema**: selector `idioma` (Español / English), duración
    mínima (`duracion_minima_ms`), ayuda y versión.
  - **Restablecer ajustes** (Y/F en la página) borra las claves gestionadas
    para volver a los valores por defecto del mod.
- Textos **ES/EN** según el idioma del juego (el puente lo consulta y lo envía
  en `state.lang`). La página se construye con el idioma del primer estado;
  si cambias el idioma del juego a mitad de sesión, recarga el script o VISE
  para regenerar las etiquetas (limitación del prototipo).
- La página no tiene ratón ni vista previa ni arrastre de posición: para eso
  está el menú F4.

### El puente (`radio-subs.asi` en `mods\` y `radio-subs-vise.asi` en `plugins\`)

- **Proxy mínimo en `plugins\`.** `mods\radio-subs.asi` es el único binario
  del mod y lo carga VODKA como mod nativo. En `plugins\radio-subs-vise.asi`
  va un proxy diminuto sin dependencias (crate `vise-proxy/`, < 50 KB) que
  exporta `vise_plugin_init` / `vise_plugin_shutdown` (ABI 1.3) y localiza
  `..\mods\radio-subs.asi` relativo a sí mismo. Lo busca con
  `GetModuleHandleW` por ruta completa (nunca lo carga: evita un segundo
  `DllMain`/doble init) y reenvía a las exportaciones nuevas del mod
  principal `radio_subs_vise_init` / `radio_subs_vise_shutdown`.
- Si VODKA aún no ha cargado el mod cuando VISE inicializa el plugin, el
  proxy reintenta en ticks/eventos posteriores (`radio-subs:hello`) hasta
  encontrarlo. Si el fichero falta, la versión (`radio_subs_settings_version`)
  no es la esperada o faltan las exportaciones, el proxy se desactiva sin
  errores ni avisos.
- **Respaldo documentado:** el papel doble antiguo sigue funcionando si
  copias el `radio-subs.asi` completo a `plugins\radio-subs.asi`; el
  `DllMain` detecta que no existe `radio-subs\` a su lado y solo actúa como
  plugin VISE. Al actualizar, el actualizador e instalador nuevos retiran ese
  `plugins\radio-subs.asi` viejo **solo si es el nuestro** (su PE exporta
  `radio_subs_settings_version`) renombrándolo a `radio-subs.asi.antes-proxy`,
  con rollback; un fichero ajeno con ese nombre no se toca.
- La lógica de ajustes lee/escribe `..\mods\radio-subs\config.ini` y
  `estilo.ini` con el mismo módulo `settings_bridge.rs`.
- También se exportan funciones C estables por si otro consumidor quiere
  hablar con el `.asi` sin pasar por eventos:
  - `radio_subs_settings_version() -> uint32` (=1)
  - `radio_subs_settings_state_json() -> const char*` (JSON válido en el hilo
    actual hasta la siguiente llamada)
  - `radio_subs_settings_set(key, value) -> int` (0 ok, 1 clave
    desconocida, 2 valor inválido, 3 error de E/S)
  - `radio_subs_settings_reset() -> int`
  - `radio_subs_settings_poll() -> int` (1 si cambió algo)
  - `radio_subs_vise_init` / `radio_subs_vise_shutdown` (las usa el proxy)
- **Recarga en caliente:** el bucle del overlay (el del menú F4) llama a
  `settings_bridge::poll()` cada 200 ms y el puente de VISE cada 250 ms;
  releen ambos INI, comparan el texto y, si cambió, aplican `Settings::publish`
  (pódcast, policía, cesión, idioma, duración, atómicos), actualizan `menus` y
  avisan a los hilos de idioma (petición 1/2) si cambió `idioma`. Los cambios
  de tamaño/fondo/contorno/sombra se aplican al siguiente repintado porque
  `Settings` lleva los overrides `podcast_*`, `policia_*` y los antiguos
  `menu_*`. Las claves base de `estilo.ini`
  (`fuente`, `peso`, `tamano`, `margen_inferior_pct`, `ancho_max_pct`,
  `color_*`, etc.) se leen una sola vez en `subtitle::configure`, como antes:
  cambiarlas sigue necesitando reiniciar VODKA.
- Las escrituras son atómicas (temporal + rename en el mismo directorio),
  validan el valor antes de tocar el fichero y conservan comentarios, BOM,
  saltos de línea y claves ajenas. Las claves inválidas se rechazan con error
  (`invalid_value`) sin escribir nada.

## Clave `menus=`

En `mods/radio-subs/config.ini`:

```ini
menus=f4,vise_kit,vise_apps
```

- `f4`: el menú propio del mod (tecla `menu_tecla`, ratón, vista previa y
  arrastre de posición).
- `vise_kit`: la página Luau de ui_kit (vía B).
- `vise_apps`: los interruptores de vise-apps (vía A).

Valores:

- **Clave ausente** → todas activas por defecto.
- Lista separada por comas (también vale `;` o espacios): se activan solo los
  tokens presentes; vacía (`menus=`) → ninguna.
- Tokens desconocidos se ignoran. Si el valor no está vacío pero no contiene
  ningún token conocido, se cae a «todas» para que una errata no apague todos
  los menús.
- Se puede cambiar en caliente: el menú F4 se cierra si quitas `f4`; la página
  ui_kit se cierra y desactiva si quitas `vise_kit`; el puente deja de ofrecer
  y envía `vise-mod-settings:gone` si quitas `vise_apps`.
- Si VISE, `vise-luau.asi` o `vise-mod-settings.asi` no están, la vía
  correspondiente simplemente no aparece: el script espera ~15 s al puente,
  registra en `vise.log` que la página queda desactivada y no da errores; el
  puente no ofrece nada si `vise-mod-settings` no escucha y no falla.

## Claves gestionadas por el puente

`config.ini`:

| Clave | Valores | Por defecto |
| --- | --- | --- |
| `idioma` | `es` / `en` | `es` |
| `menu_tecla` | `F1`–`F12` | `F4` |
| `menu_mando` | `1` / `0` | `1` |
| `anclar_juego` | `todos` / `podcast` / `policia` / `ninguno` (legado `1`/`si` → `todos`, `0`/`no` → `ninguno`) | `todos` |
| `nombre_hablante` | `juego` / `si` / `no` (también `1`/`0`) | `juego` |
| `subtitulos_podcast` | `1` / `0` | `1` |
| `subtitulos_policia` | `1` / `0` | `1` |
| `ceder_nativos_podcast` | `apartar` / `1` (ocultar) / `0` (nada) | `apartar` |
| `ceder_nativos_policia` | `apartar` / `1` / `0` | `apartar` |
| `duracion_minima_ms` | 0–3000 | `1200` |
| `menus` | tokens `f4`, `vise_kit`, `vise_apps` | todas |

`estilo.ini`:

| Clave | Valores | Por defecto |
| --- | --- | --- |
| `menu_tamano_pct` | 0,5–10 | valor base de `estilo.ini` |
| `menu_fondo_alfa` | 0–255 | valor base del fondo |
| `menu_posicion` | `auto` o `x,y` con 0–1 | `auto` |
| `contorno_pct` | 0–1 | 0,13 |
| `sombra_pct` | 0–1 | 0,1 |
| `podcast_tamano`, `policia_tamano` | 0,5–10 | heredan `menu_tamano_pct` / base |
| `podcast_fondo_alfa`, `policia_fondo_alfa` | 0–255 | heredan `menu_fondo_alfa` / base |
| `podcast_pos_x`, `podcast_pos_y`, `policia_pos_x`, `policia_pos_y` | `auto` o 0–1 | heredan `menu_posicion` / `auto` |
| `podcast_contorno_pct`, `policia_contorno_pct` | 0–1 | heredan `contorno_pct` |
| `podcast_sombra_pct`, `policia_sombra_pct` | 0–1 | heredan `sombra_pct` |

Las claves históricas `ceder_nativos` y `color_*` no se tocan al restablecer.
«Restablecer ajustes» borra las claves de las dos tablas (solo las lista de la
vía que lo pide) para que vuelvan los valores por defecto.

## Instalar cada vía

Requisitos comunes: VODKA 0.7.5 o posterior, GTA VI 1.0.2.1, y el mod ya
instalado en `mods\`:

```
mods\radio-subs.asi
mods\radio-subs\config.ini, estilo.ini, es.txt, en.txt, huellas.bin, ...
```

### Vía A — vise-apps

1. Instala **VISE 0.6.0 o posterior** (probado en 0.7.1) y comprueba que
   `plugins\vise-luau.asi` está presente.
2. Copia `radio-subs-vise.asi` (el proxy mínimo, viaja en los extras) a
   `plugins\radio-subs-vise.asi`. Es **obligatorio** para el puente: sin él no
   hay bus de eventos con VISE. Si venías de una instalación vieja con
   `plugins\radio-subs.asi`, el actualizador lo renombra a
   `.antes-proxy` solo si es el nuestro.
3. Descarga **vise-apps 0.2.0** de sus releases
   (`https://github.com/bagelshootingvertigo/vise-apps/releases`) y copia
   `vise-mod-settings.asi` a `plugins\` (para VODKA, la raíz de VISE es la
   carpeta de `vodka.exe`, con `plugins\` y `scripts\`). El resto del zip es
   opcional (carpeta del móvil).
4. Con el juego cerrado, entra y mira Ajustes → **Mod settings**. Debe
   aparecer la sección **Subtítulos de radio** con sus interruptores. En
   `vise.log`: `vise-mod-settings: loaded 0.2.0` y
   `radio-subs: puente VISE (ui_kit y vise-apps) activo`.
5. Si no la ves: comprueba que `radio-subs.asi` está en `mods\`, que
   `plugins\radio-subs-vise.asi` existe, que `config.ini` no tiene `menus=`
   sin `vise_apps`, y que no hay otro plugin que haya fallado al enganchar los
   Ajustes (vise-mod-settings lo dice en `vise.log`).

Ficheros añadidos para esta vía: `plugins\radio-subs-vise.asi` (proxy) y el
`plugins\vise-mod-settings.asi` de vise-apps.

### Vía B — VISE ui_kit

1. Instala **VISE 0.6.0 o posterior** (probado en 0.7.1) con
   `plugins\vise-luau.asi`, `scripts\`, `scripts\lib\` y `plugins\`.
2. Comprueba que en `scripts\lib\` están los ficheros del kit:
   `ui_kit.luau`, `ui_kit_alert.luau`, `ui_kit_cards.luau`,
   `ui_kit_draw.luau`, `ui_kit_extras.luau`, `ui_kit_font.luau`,
   `ui_kit_game.luau`, `ui_kit_input.luau`, `ui_kit_look.luau`,
   `ui_kit_page.luau`, `ui_kit_parts.luau`, `ui_kit_pause.luau`,
   `ui_kit_pieces.luau`, `ui_kit_world.luau` y `ui_kit_atlas.png`. El bundle de
   VISE 0.7.1 los incluye; si tu instalación solo tiene `vise-luau.asi`, copia
   la carpeta `scripts\lib\ui_kit*` del zip de VISE o del paquete de prueba
   (no sobrescribas otras librerías).
3. Copia el proxy mínimo `radio-subs-vise.asi` a `plugins\radio-subs-vise.asi`
   (imprescindible porque Luau no puede escribir ficheros).
4. Copia `vise\radio_subs_settings.luau` (en el paquete:
   `scripts\radio_subs_settings.luau`) a `scripts\`.
5. Con el juego cerrado, abre VISE y comprueba:
   - **F10** (o LB + RB) → página **Mods** compartida → **Subtítulos de
     radio**.
   - **F6** (o LB + D-pad izquierda) → pantalla de pausa con la fila
     **Subtítulos de radio** (icono de ajustes) que abre la página.
6. Requisitos de versión: el kit existe desde VISE 0.4.0, pero el bus de
   eventos (`vise.events`, ABI 1.3) y por tanto el puente necesitan **VISE
   0.6.0 o posterior**. En 0.7.1 está verificado el formato de la API usada
   (`UI.page`, `UI.pause`, `UI.register`, `UI.open_with`, `UI.toggle`,
   `UI.choice`, `UI.slider`, `UI.confirm`).

Ficheros añadidos para esta vía: `plugins\radio-subs-vise.asi` (proxy),
`scripts\radio_subs_settings.luau` y (si faltan) `scripts\lib\ui_kit*`.

## Limitaciones y notas

- **Sin VISE o sin `plugins\radio-subs-vise.asi`:** la vía ui_kit no se
  registra y la de vise-apps no aparece; el mod y el menú F4 funcionan igual.
  No hay errores ni cuelgues; como mucho una línea informativa en `vise.log`.
- **Menú de pausa:** la «entrada en el menú de pausa» es la pantalla con el
  aspecto del menú de pausa del kit (`UI.pause`, tecla F6), no una fila
  inyectada en el menú de pausa nativo del juego. El juego no se parchea.
- **Idioma de los textos:** ES/EN según el idioma del juego; si el juego está
  en otro idioma se usan los textos EN. Cambiar el idioma del juego con la
  página ya creada no reconstruye las etiquetas (recarga el script desde VISE
  o reinicia); los interruptores de vise-apps sí se vuelven a ofrecer con el
  nuevo idioma.
- **Interruptores de vise-apps:** `nombre_hablante` es de 3 valores y allí se
  muestra como Sí/No; al tocarlo se pierde el valor `juego`. El resto de
  opciones no cabe en un interruptor.
- **`estilo.ini` base:** el puente solo aplica en caliente las claves que
  gestiona (`menu_*`, `podcast_*`, `policia_*`, `contorno_pct`, `sombra_pct`).
  `fuente`, `peso`, `tamano`, márgenes y colores base siguen leyéndose al
  iniciar.
- **Proxy y respaldo:** lo normal es `plugins\radio-subs-vise.asi` (proxy
  mínimo) con `mods\radio-subs.asi` (único binario del mod). Si en una
  instalación manual vieja queda el `radio-subs.asi` completo también en
  `plugins\`, sigue funcionando como respaldo; el actualizador nuevo lo
  renombra a `radio-subs.asi.antes-proxy` solo si exporta
  `radio_subs_settings_version`. No cargues dos versiones distintas.
- **C vs Luau:** no se puede llamar a las exportaciones C desde Luau (sin
  FFI); por eso el puente es un plugin de VISE que reenvía al mod principal.
  Las exportaciones C quedan para otros plugins o pruebas.

## Pruebas

- Proxy y puente: `cargo test --release --lib` (tests de `settings_bridge`,
  `json_lite` y del plugin con host VISE simulado en `vise_bridge`), más
  `cargo test --release --manifest-path vise-proxy/Cargo.toml` (lógica pura
  del proxy: presente/ausente/tardío/otra versión, ambos órdenes, ruta
  `..\mods\radio-subs.asi`).
- Guion Luau: `vise\tests\run_tests.py` con un `luau` en el `PATH` o en
  `LUAU` (usa el muñón `ui_stub.luau` y simula estados, set, reset,
  desactivación por `menus` y descarga; cubre el selector de 4 posiciones de
  anclaje, los deslizadores por canal con su formato, la ocultación de filas
  según anclaje, la herencia de booleanos antiguos y el restablecimiento de
  posición por canal).
- Paquete listo para probar sin instalar: la carpeta de salida que indiques a
  `tools/empaquetar.py` (`--out`), con su `LEEME - README.txt` y el `.rar`.
