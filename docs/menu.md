# Menú de radio-subs

Menú superpuesto independiente en una ventana Win32/GDI propia. No usa ImGui,
no parchea VODKA ni el render del juego y no lee memoria de opciones para
pintar: solo la usa (con comprobación de vtable) para heredar los subtítulos
nativos.

## Abrir y usar

- **F4** abre y cierra; **Esc** sale (si estás moviendo el subtítulo, vuelve primero al panel). Se puede cambiar con `menu_tecla=F1`…`F12` en `mods/radio-subs/config.ini` con VODKA cerrado. Si el archivo conserva la tecla antigua por defecto `menu_tecla=F3`, al abrir se migra sola a `F4` y se guarda una copia intacta en `mods/radio-subs/config.ini.antes-f4`; cualquier otra tecla configurada se respeta tal cual. `F3` ya no se usa como tecla por defecto (también se lee como F4 para no dejar nadie sin menú).
- **Choque de F4 comprobado en VODKA 0.9.2:** el atajo nativo de ajustes de VODKA es `F10` por defecto (configurable en `settings.ini` a F1–F4), el overlay de rendimiento es `F9`, la vista en primera persona `F7`, la cámara automática `F8`, y `F5`/`F6` tienen sus atajos. `launcher-config.json` no asigna teclas; `vise.ini` no tiene mapeo de teclas; `MenyooDX12` (`mods/menyooStuff/menyooConfig.ini`) usa `open_key = 118` (F7) y `waypoint_key = 117` (F6), no F4. **Riesgo conocido:** VISE puede usar su propio menú ImGui en F4 y VODKA permite reasignar su menú de ajustes a F4; si en tu instalación coincide, cambia `menu_tecla` en `config.ini` o elige otra tecla en el aviso de conflicto.
- **Mando XInput:** mantén **Back/View + RB** al menos 600 ms, y suelta ambos antes de repetir. Con DualSense mediante DS4Windows en modo Xbox corresponde a **Share/Create + R1** (según el perfil). Cruceta para elegir/cambiar, **A** confirma y **B** vuelve. `menu_mando=0` desactiva estas lecturas. El mod no intercepta la API del juego: la combinación puede provocar también una acción del juego y no se garantiza bloquear un mando leído en segundo plano. Si ocurre, usa F4 o abre el menú con el juego pausado. El DualSense HID nativo no forma parte de este backend.
- **Ratón/teclado:** clic en una fila para seleccionarla/activarla; clic en un segmento de los selectores elige ese valor directamente (4 en **Anclar al juego**, 3 en el resto); arrastra los deslizadores; ↑↓, ←→ e Intro desde teclado. Los cambios se guardan al pulsar o al soltar el ratón al terminar un arrastre.
- **Posición:** cada canal sin anclar tiene su propia muestra y posición. Arrastra la muestra de subtítulo en pantalla (se usa el primer canal sin anclar, o el pódcast si ambos están anclados); si se mete detrás del panel, elige **Mover subtítulo** en la sección de ese canal para plegar el panel a una tarjeta pequeña. Arrastra la muestra, pulsa otro punto o usa las flechas/cruceta. Intro/A o la cabecera vuelven al panel; **Restablecer posición** de ese canal recupera el margen original. Se guarda el centro como `x,y` normalizados al área cliente del juego y se ajusta cada frase a los bordes.

## Diseño del panel

- Cabecera con marca (`RADIO-SUBS`), título, subtítulo y chapa de tecla activa (`F4`).
- **Vista previa integrada** en una tarjeta bajo la cabecera (hablante en color y frase de ejemplo en el idioma activo del menú) más la muestra real arrastrable dibujada con el estilo de subtítulos actual sobre el fondo atenuado.
- Secciones agrupadas en este orden: **Subtítulos** (Anclar al juego, Nombre del hablante, Idioma de subtítulos, Duración mínima), **Pódcast**, **Policía** y **Menú** (Idioma del menú y Cerrar). Cada título de sección lleva un punto turquesa de 6 uds y una línea fina dorada apagada. Las filas propias de un canal (**Tamaño**, **Opacidad**, **Contorno**, **Sombra**, **Mover subtítulo**, **Restablecer posición**) solo aparecen cuando ese canal no está anclado; el panel se reduce o crece por secciones según el anclaje elegido.
- Controles diferenciados: interruptores tipo *switch* (pódcast, policía), selectores segmentados (**Anclar al juego**: Todos / Solo pódcast / Solo policía / Ninguno; **Cuando hable el juego** por canal: Apartarse / Ocultar / Nada; **Nombre del hablante** e **Idioma del menú**), selector ES/EN para el idioma de subtítulos, y deslizadores con relleno degradado y tirador. Fila seleccionada con **píldora iridiscente sutil** (degradado horizontal teal `#1E4E56` → medio `#3A3A4E` → rosa `#5A294A` a baja intensidad, brillo perlado `#7C93A6`), borde dorado fino `#C9A24A`, barra lateral turquesa `#4FD6C8` y tipografía reforzada; filas alternas con `#162832`.
- **Panel translúcido azul-petróleo** (`#0F1D24` al 244/255 ≈ 0.957, como el 0.96 del panel de pausa del juego): el mundo atenuado se ve muy levemente a través; la cabecera lleva un degradado sutil de 8 bandas (violeta de neón apagado → base) y una línea dorada `#C9A24A` de 3 uds arriba. La chapa de tecla (`F4`) es turquesa profundo `#16514F` con borde dorado fino y texto hueso. Tipografía Segoe UI con *ClearType* (GDI), esquinas redondeadas con antialias por software y sombra suave translúcida alrededor del panel.
- **Descripción de la fila seleccionada** en el pie del panel (línea de ayuda superior, 13 px): una frase breve por opción en ES y EN (`datos/menu.es.txt` y `datos/menu.en.txt`, líneas 46–61 y 66–77, mismo orden que `ROWS`). La segunda línea del pie conserva las teclas/mando o el aviso de error. No cambia geometría ni tapa filas (tests de layout y de ancho real de cada frase a 1080p/1440p/4K).
- Escala con resolución y DPI: unidades lógicas diseñadas a 1080p; el factor es `max(alto/1080, dpi/96)` limitado para que el panel y su sombra quepan siempre en el área cliente con margen. Comprobado en tests a 720p, 1080p, 1440p (96/144/192 dpi) y 4K (96/288 dpi), sin solapes ni recortes.

### Paleta y estilo (tarde tropical de neón: turquesa, rosa perlado y oro)

Inspirada en las capturas de referencia del lowrider clásico de GTA VI de noche
(pintura verde agua/turquesa metalizada, rosa-magenta perlado iridiscente,
molduras doradas y blanco hueso sobre noche oscura con neones verde lima y
violeta), sin copiar esos colores literalmente. Se mantiene la estructura del
panel translúcido y se evita el neón chillón: los acentos saturados viven en
superficies pequeñas (segmentos activos, interruptores, barra lateral) y el
texto descansa en hueso/rosa/turquesa claros sobre la base oscura.

| Uso | Hex | De dónde sale |
| --- | --- | --- |
| Base oscura azul-petróleo translúcida (panel, α 244/255 ≈ 0.957) | `#0F1D24` | Noche de Vice City llevada al petróleo frío (no negro puro ni gris), para que el mundo atenuado se vea muy levemente a través como el panel de pausa del juego (0.96). |
| Borde del panel | `#8A6E36` | Oro antiguo apagado de las molduras del lowrider. |
| Fila alterna | `#162832` | Base + ~2 % de petróleo/turquesa claro, para separar filas sin rayas. |
| Píldora seleccionada iridiscente (degradado horizontal de 8 bandas, índices 33–40) | teal `#1E4E56`, `#274954`, `#2F4353`, `#383E51`, `#40394F`, `#49344D`, `#512E4C`, rosa `#5A294A` | Pintura metalizada turquesa → rosa perlado de la carrocería, oscurecida a baja intensidad para que la píldora sea sutil y legible. |
| Borde de la píldora / filetes dorados (cabecera, chapa F4, borde de tarjeta) | `#C9A24A` | Molduras doradas del coche, apagadas para no deslumbrar. |
| Brillo perlado de la píldora | `#7C93A6` | Reflejo frío perlado sobre la pintura iridiscente. |
| **Acento principal**: turquesa / verde agua | `#4FD6C8` | Pintura verde agua metalizada del lowrider: segmentos activos, interruptores encendidos, barra de selección, puntos de sección, marca, anillo del tirador. |
| Acento principal oscuro (chapa de tecla `F4`) | `#16514F` | Turquesa profundo (sombra de la pintura verde agua) con borde dorado `#C9A24A` y texto hueso. |
| **Acento secundario**: rosa-magenta perlado | `#E48FBF` | Rosa perlado de la carrocería: títulos de sección y etiqueta de vista previa. |
| **Texto hueso** | `#F5F0E4` | Blanco hueso de la tapicería y los cromados del coche. |
| Texto atenuado | `#ACC3C6` | Hueso frío gris-turquesa: subtítulos, valores apagados y ayuda. |
| Texto tenue | `#86A2A8` | Ayuda de teclado cuando el mando está activo. |
| Tinta oscura sobre turquesa | `#06211F` | Petróleo casi negro para el texto de píldoras turquesa activas. |
| Tarjeta de vista previa | fondo `#0A161C`, borde `#7C6534` | Noche más profunda que la base y filete dorado apagado. |
| Líneas y separadores | `#6B562B` | Oro apagado para filetes finos de sección y pie. |
| Pistas, segmentos e interruptores | pista `#2A4650`, segmentos `#13262F`, interruptor apagado `#1A3038` con borde `#3C5F6B` | Tonos de petróleo/turquesa oscura derivados de la base. |
| Relleno de deslizadores (degradado horizontal de 8 bandas, índices 41–48) | `#4FD6C8`, `#64CCC7`, `#7AC2C5`, `#8FB8C4`, `#A4ADC3`, `#B9A3C2`, `#CF99C0`, `#E48FBF` | Degradado turquesa → rosa perlado de la pintura; tirador hueso `#F5F0E4` con anillo turquesa. |
| Nombre del hablante en la vista previa | `#F2C14E` | `color_hablante` de `estilo.ini`, se conserva para que la vista previa coincida con los subtítulos reales (dorado cálido, a juego con las molduras). |
| Aviso (error de guardado/idioma) | `#F6AD97` | Coral suave y luminoso, legible sobre la base. |
| Degradado de cabecera (8 bandas de 12 uds lógicas) | `#272B47`, `#242942`, `#20273D`, `#1D2538`, `#1A2333`, `#16212E`, `#131F29`, `#0F1D24` | Violeta de neón apagado en la noche que baja hasta el petróleo de la base. |

Contraste WCAG AA (test `palette_text_pairs_meet_wcag_aa_contrast`): hueso sobre
base 15.1:1; atenuado 9.3:1; tenue 6.3:1; rosa perlado 7.4:1; turquesa 9.7:1;
aviso 9.3:1; oro del hablante 10.2:1; hueso sobre la píldora 8.1–10.0:1; tinta
oscura sobre turquesa 9.5:1; hueso sobre la chapa turquesa oscura 8.0:1; hueso
sobre el fondo de vista previa 16.1:1; oro sobre vista previa 10.9:1. Se evitan
el neón rosa/cian chillón y el azul/gris de plantilla. El dibujo sigue siendo
GDI puro con recursos reutilizados: los degradados de píldora y deslizadores son
8 bandas sólidas pintadas con los pinceles ya creados (cero objetos GDI nuevos
por repintado, sin animación) y el cuerpo translúcido se premultiplica con una
tabla de 256 valores (`PANEL_PREMUL`) para no crear objetos GDI ni coste cerrado.
La muestra flotante de vista previa usa la etiqueta del hablante del idioma del
menú (`Locutor` en ES, `Speaker` en EN), igual que la tarjeta integrada.

## Idioma del menú e idioma de subtítulos (opciones distintas)

- **Idioma del menú** (`menu_idioma` en `config.ini`): `auto` (por defecto), `es` o `en`. En el menú: **Idioma del menú → Automático / Español / English**. Controla solo los textos del panel, la ayuda y la frase de ejemplo.
  - En `auto` el mod sigue el idioma del juego. El bloque de opciones del juego que el mod ya lee con comprobación de vtable (`radio_player::subtitle_prefs`: `+0x360` subtítulos, `+0x364` fondo, `+0x368` close captions, byte `+0x370` hablante, `+0x2F8` tamaño) **no tiene un campo de idioma verificado**, así que el respaldo es el idioma de la interfaz de Windows (`GetUserDefaultUILanguage`, leído una vez y cacheado): idioma primario español (`0x0A`) → ES; cualquier otro → EN. No bloquea el bucle ni toca el juego.
- **Idioma de subtítulos** (`idioma=es|en` en `config.ini`, fila **Idioma de subtítulos** ES/EN): sigue siendo independiente. Cambia los textos de subtítulos oficiales, dispara la recarga en caliente del archivo de idioma y conserva `translate.txt` como prioridad. Si falla la carga, se mantiene el último idioma válido y se avisa en el menú/log.

## Opciones y compatibilidad

| Opción | Predeterminada / efecto |
| --- | --- |
| Anclar al juego (`anclar_juego`) | **Todos** por defecto: ambos canales usan tamaño/fondo del juego y apilan juntos como antes. **Solo pódcast** o **Solo policía**: ese canal se ancla y el otro es independiente. **Ninguno**: ambos independientes. Las claves antiguas `1`/`si` migran a `todos` y `0`/`no` a `ninguno`. |
| Tamaño / fondo / contorno / sombra por canal | Canal sin anclar: cada uno tiene sus filas propias de deslizador (altura 0,5–10 % de la ventana, fondo 0–255, contorno y sombra 0–1) y las guarda en `podcast_*` / `policia_*`. Si faltan, heredan `menu_tamano_pct`, `menu_fondo_alfa`, `contorno_pct` y `sombra_pct` de `estilo.ini`. Un canal anclado ignora sus propias claves y usa el estilo del juego. |
| Nombre del hablante | Juego / Sí / No. «Juego» conserva el comportamiento anterior. |
| Pódcast / policía | Ambos en Sí. El de policía solo guarda la preferencia: no activa subtítulos policiales ni cambia el diagnóstico XApu. |
| Al hablar el juego (pódcast / policía) | Selector independiente de tres valores: **Apartarse** (por defecto), **Ocultar** o **Nada**. En «Apartarse», si el bloque del mod pisa la zona estimada de los subtítulos nativos (abajo-centro), se desplaza justo por encima de esa zona —o por debajo si el bloque está en la mitad superior— y vuelve a su sitio al terminar, con una transición de ~120 ms. Si la posición elegida no solapa, no se mueve. |
| Idioma de subtítulos | ES / EN (clave `idioma`). Independiente del idioma del menú. |
| Idioma del menú | Automático / Español / English (clave `menu_idioma`). Por defecto Automático. |
| Duración mínima | 1,2 s de serie. Evita que una frase desaparezca demasiado pronto en un hueco, sin retrasar la siguiente ni impedir los silencios inmediatos por pausa, radio apagada o cesión. |
| Contorno / sombra | Fuerza de cada efecto en proporción a la altura; 0 lo quita. Se muestra en % entero (0–100). |
| Colores | Automáticos como en el juego para todas las voces, incluida Centralita: cada voz nueva recibe un color de la paleta de `estilo.ini` (`colores_hablantes`, con `color_hablante` de reserva) y lo conserva mientras habla; las voces recientes no repiten color. La sección de colores ya no está en el menú. |

`config.ini` guarda `idioma`, `menu_idioma`, `menu_tecla`, `menu_mando`, `anclar_juego`, `nombre_hablante`, `subtitulos_podcast`, `subtitulos_policia`, `ceder_nativos_podcast`, `ceder_nativos_policia` y `duracion_minima_ms`. `anclar_juego` acepta `todos`, `podcast`, `policia` o `ninguno`, además de los booleanos antiguos (`1`/`si` → todos, `0`/`no` → ninguno). Las dos claves de cesión aceptan `apartar`, `1` (ocultar) y `0` (nada); si faltan, se usa `apartar`. Se conservan los valores antiguos `0`/`1` y la clave legada `ceder_nativos` (0 = nada, 1 = ocultar), y las claves independientes tienen prioridad sobre la legada. La zona nativa se estima en `src/overlay.rs` a partir de `SubtitlePrefs` (tamaño nativo × 2 líneas, fondo/hablante y margen) mediante las constantes documentadas `NATIVE_ZONE_*`; la posición se ajusta siempre dentro de la pantalla. `menu_tecla`, `menu_idioma` y `menu_mando` se leen al iniciar. `estilo.ini` guarda los valores base `menu_tamano_pct`, `menu_fondo_alfa` (0–255), `menu_posicion`, `contorno_pct`, `sombra_pct`, `colores_hablantes` y `color_hablante`, y los overrides por canal `podcast_tamano`, `podcast_fondo_alfa`, `podcast_contorno_pct`, `podcast_sombra_pct`, `podcast_pos_x`, `podcast_pos_y` y los seis `policia_*` equivalentes (cada `pos_x`/`pos_y` es `auto` o 0–1). Las claves antiguas `color_locutor`, `color_oyente`, `color_senadora`, `color_sienna` y `color_centralita` se ignoran (sin romper la lectura) salvo con el interruptor oculto `colores_manuales=1`. El guardado modifica solo la clave elegida y sustituye el archivo por renombrado en el mismo directorio; conserva el resto, incluidos comentarios, BOM y saltos de línea. El actualizador ya conserva ambos INI. No se toca la configuración de VODKA, ni se cambian el interruptor de subtítulos del juego ni la cesión ante diálogo nativo.

## Decisión técnica y rendimiento

- **Mismo `HWND` GDI en capas.** Cerrado conserva `WS_EX_TRANSPARENT`, `WS_EX_NOACTIVATE` y `HTTRANSPARENT`; abierto ocupa el área cliente, recibe ratón y teclado Win32 y solo sale a esa capa si puede tomar el foco; con Alt+Tab cierra sin robarlo. No se usa hook de entrada, Raw Input, ImGui ni `Present`; el mando usa opcionalmente XInput de System32 por ruta absoluta.
- **Cerrado, coste cero de menú:** no se crea el DIB del panel, no hay timers ni redibujados del menú; el bucle solo comprueba el atajo con `GetAsyncKeyState` y el mando (espaciado) como antes. Los recursos GDI del menú viven dentro de `Ui` y se liberan al cerrar.
- **Abierto, solo se redibuja al cambiar algo:** entrada/ajuste (`editor.dirty`) o cambio de origen, tamaño, DPI, apariencia de subtítulos o error de idioma. No hay animación continua; el panel se recompone en un único pase cuando toca. El DIB/DC del panel se reutiliza mientras el tamaño no cambie.
- **Recursos GDI reutilizados:** fuentes (Segoe UI con ClearType) y pinceles/plumas de la paleta se crean una vez por escala/DC al abrir o cambiar de escala y se destruyen al cerrar/cambiar; cada repintado no crea objetos GDI. Un contador *thread-local* de objetos vivos (`gdi_live`) y tests comprueban que se crean una sola vez, que los repintados no aumentan el contador y que al cerrar vuelve al valor inicial.
- **Entrada bloqueada solo mientras el menú está abierto (`src/input_guard.rs`):** al abrir se subclasea la ventana del juego (se descartan mensajes de ratón/teclado y se consumen los `WM_INPUT` de la cola), se encadenan las importaciones del ejecutable del juego de `GetRawInputData`, `GetRawInputBuffer`, `GetCursorPos`, `GetAsyncKeyState`, `GetKeyState` y `XInputGetState` (instaladas una vez al inicio, con paso directo al original salvo con el menú abierto; los eventos de ratón se consumen y se devuelven vacíos, el cursor se congela y el mando devuelve estado neutro), se libera `ClipCursor` y se muestra el cursor del sistema. Un guard RAII guarda el rectángulo de clip, la posición del cursor, el número exacto de pasos de `ShowCursor` y la subclase anterior; al cerrar por cualquier vía (o si el bucle sale por panic o por perderse la ventana del juego) restaura todo, incluida la subclase solo si sigue siendo la nuestra (si otro mod subclaseó encima queda como eslabón de paso). No se toca VISE ni el menú F10 de VODKA: cuando el menú está cerrado todos los hooks son pasa-directo y no hay subclase activa.
- **Tiempo medido** (test `menu_repaint_reuses_gdi_objects_and_measures_full_redraw`, 2560×1440, DPI 144, incluye atenuado del fondo + pintado GDI del panel + esquinas con antialias + sombra, sin `UpdateLayeredWindow`): **~9,5 ms de media, ~10,5 ms el peor** de 8 fotogramas (antes de la paleta translúcida: ~8,2 ms / ~9,4 ms; el cuerpo premultiplicado añade ~1,3 ms con tabla de 256 valores). Solo ocurre cuando el menú está abierto y algo cambia; cerrado sigue con coste cero.
- **Rasterizado de bordes:** GDI pinta el panel rectangular; `Surface::finish_panel` aplica máscara redondeada con cobertura antialias (SDF) y compone la sombra translúcida sobre el fondo atenuado. La vista previa de subtítulos conserva su propio raster.

## Pruebas

- `cargo test --release` (151 tests): tecla por defecto F4 y migración F3→F4 en memoria y en archivo con copia `config.ini.antes-f4` y respeto de claves personalizadas; selección de idioma del menú (`auto`/`es`/`en`, respaldo por LANGID de Windows, independencia de `idioma` de subtítulos); migración de `anclar_juego` (`1`/`si` → todos, `0`/`no` → ninguno, y los cuatro modos), herencia/override de estilos por canal y `preview_channel`; render independiente por canal (posición y tamaño distintos) y apilado cuando ambos están anclados; visibilidad de filas propias solo con su canal sin anclar; navegación por secciones con filas dinámicas; layout puro a 720p/1080p/1440p/4K con varios DPI para las cuatro combinaciones de anclaje sin solapes ni recortes (incluida la línea de descripción del pie); textos ES/EN alineados y sin etiquetas vacías; **medida real GDI de cada texto dibujado (etiquetas, segmentos, sliders, interruptores, cabecera, vista previa y pie) contra su caja y sin cruces entre textos a 1280×720, 1920×1080, 2560×1440 y 3840×2160 con DPI 96/144/192, ES y EN y las cuatro combinaciones de anclaje** (`measured_text_fits_every_box_and_never_overlaps_anywhere`), donde los segmentos se miden con `GetTextExtentPoint32W` y crecen a la izquierda si hace falta; **descripción breve (≤ 70 caracteres) para cada una de las 22 filas en ES y EN** (`every_row_has_a_short_description_in_both_languages`), encaje real de cada descripción en el ancho del pie a 1080p/1440p/4K (`descriptions_fit_the_footer_at_1080p_1440p_and_4k`), **contraste WCAG AA de los pares de texto** (`palette_text_pairs_meet_wcag_aa_contrast`) y etiqueta del hablante de la vista previa por idioma (`preview_speaker_follows_the_menu_language`: `Locutor`/`Speaker`); puente de ajustes (normalización de `anclar_juego` y claves `podcast_*`/`policia_*`, snapshot JSON) y vise-apps con interruptores de anclaje por canal; **bloqueo de entrada del juego al abrir el menú** (`input_guard`): adquisición idempotente, liberación/drop que restaura siempre la instantánea exacta (subclase, pasos de cursor, rectángulo de clip y posición) incluso si no se instaló la subclase, y filtro de mensajes que solo descarta ratón/teclado/Raw Input; recursos GDI sin fugas y tiempo de redibujo; composición real a 1440p con panel translúcido (α 244), esquinas/sombra, hit-testing y vista previa.
- Capturas de referencia fuera del juego: `docs/menu-preview.png` (ES) y `docs/menu-preview-en.png` (EN) — 2560×1440, raster GDI real del test con `RADIO_SUBS_MENU_PREVIEW` y `RADIO_SUBS_MENU_PREVIEW_LANG=en` para la inglesa; se generan con **Anclar al juego = Solo pódcast** (la policía queda sin anclar) para que se vean las filas propias de policía, y la muestra se coloca a la derecha con `RADIO_SUBS_MENU_PREVIEW_POS=0.72,0.86` para que se vea entera. En la inglesa la muestra flotante dice `Speaker:`.

## Prueba en partida

A 1440p, abre con F4, prueba Anclar al juego = Solo pódcast para ver las filas propias de policía y cambia tamaño/fondo de policía con ella sin anclar, arrastra la muestra de policía a una esquina, cambia a Ninguno y mueve también el pódcast, prueba ES/EN, cambia Idioma del menú y cierra. Verifica clic y movimiento de cámara tras cerrar, Alt+Tab, y el mismo ciclo con el mando. Reinicia y comprueba persistencia; repite con un pódcast activo y un diálogo nativo para comprobar que cada bloque se aparta y vuelve, o que se oculta con las otras opciones. El diagnóstico de policía se activa con la variable de entorno `RADIO_SUBS_POLICE_DIAG=1` al arrancar VODKA; el interruptor del menú no cambia las líneas de diagnóstico. Para deshacer una instalación manual: con VODKA cerrado restaura tu copia previa de `mods/radio-subs.asi` (y de `plugins/radio-subs-vise.asi` si usas el puente VISE).

## Ideas para más adelante

- **Colores manuales por rol en el menú:** el código antiguo de colores por rol (`speaker_role` en `src/overlay_subtitle.rs`, claves `color_locutor`, `color_oyente`, `color_senadora`, `color_sienna` y `color_centralita`) se conserva desactivado. Con `colores_manuales=1` en `config.ini` se recupera el comportamiento anterior. Por defecto `colores_manuales=0` y no hay filas de colores en el menú.
- **Idioma del juego:** si se identifica y valida en una build concreta un campo de idioma del juego (no verificado en el bloque `SubtitlePrefs` actual), `Auto` puede leerlo antes del respaldo de Windows.

## Fase 2: entrada en la pausa

1. Buscar primero un punto de extensión mantenido para añadir una fila a Ajustes de pausa. Si no existe, confirmar offline para la build exacta la creación de la página, el ciclo de vida y la entrega de foco, y verificarlo en una instalación de pruebas antes de modificar nada.
2. Prototipar una sola fila que abra este panel desde la pausa. Reutilizar la navegación, ajustes, localización y persistencia. Solo trasladar el dibujo a la UI del juego si hay un backend estable y probado; sin ABI confirmada no habrá parche nativo.
3. Verificar mando/teclado, vuelta segura a pausa, prioridad de subtítulos, cambios de resolución y guardado. Cualquier build no reconocida conserva F4 y el overlay GDI.
