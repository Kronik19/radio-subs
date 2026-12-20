Público: jugadores (español). English below.

# radio-subs 0.1.3 (BETA) — Subtítulos para los podcasts de la radio de GTA VI en VODKA

Requisitos: VODKA 0.7.5 o posterior, con GTA VI versión 1.0.2.1.

## Instalar
1. Abre la carpeta de VODKA (donde está `vodka.exe`) y entra en `mods` (créala si no existe).
2. Copia ahí `radio-subs.asi` y la carpeta `radio-subs` completa:
   mods/radio-subs.asi
   mods/radio-subs/ (config.ini, estilo.ini, es.txt, en.txt, huellas.bin, actualizar.cmd...)
3. En el launcher de VODKA, pestaña Mods, comprueba que radio-subs está activado.
4. IMPORTANTE: en el juego, la opción Subtítulos tiene que estar en «Sí». Con «Solo misiones» o «No», los subtítulos de la radio no se muestran.
5. Juega: pon un podcast en la radio de un coche o en los auriculares (las llamadas de oyentes también salen).

Tamaño y fondo de los subtítulos siguen las opciones de subtítulos del propio juego.

## Actualizar
Con el juego cerrado, haz doble clic en `mods/radio-subs/actualizar.cmd`. Descarga la última versión de https://github.com/Kronik19/radio-subs y solo la instala si lleva la firma del autor; si algo falla a mitad, deja los ficheros como estaban (y avisa si no pudiera). Conserva tu `config.ini`, `estilo.ini` y `translate.txt`. El mod en sí no se conecta a internet; solo lo hace este actualizador cuando tú lo ejecutas.

## Idioma
En `radio-subs/config.ini`: `idioma=es` o `idioma=en`.

## Traducir a tu idioma
Copia `en.txt` como `translate.txt` en la misma carpeta y traduce solo la última columna (el texto). Si existe `translate.txt`, se usa en lugar del idioma oficial. No edites `huellas.bin`.

## Próximamente
Intentaremos subtitular también lo que dicen los locutores entre canciones.

## Desinstalar
Desactívalo en la pestaña Mods o borra `radio-subs.asi` y la carpeta `radio-subs`. El mod no modifica VODKA ni el juego: actualizar VODKA no deja restos.

## Problemas
Mira `mods/radio-subs/radio-subs.log`. Problema conocido: si cambias de podcast muy rápido, los subtítulos pueden tardar unos segundos en volver.

---

Audience: players (English).

# radio-subs 0.1.3 (BETA) — Subtitles for GTA VI radio podcasts on VODKA

Requires VODKA 0.7.5 or later, GTA VI build 1.0.2.1.

Install: put `radio-subs.asi` and the whole `radio-subs` folder into the `mods` folder next to `vodka.exe` (create it if missing), enable it in the launcher's Mods tab, and play a podcast on a car radio or on the headphones (listener calls included). IMPORTANT: the game's Subtitles option must be On; with "Missions only" or "Off" radio captions are hidden. Size and background follow the game's own subtitle options.

Update: with the game closed, double-click `mods/radio-subs/actualizar.cmd`. It downloads the latest release from https://github.com/Kronik19/radio-subs and installs it only if it carries the author's signature (if something fails halfway it puts the previous files back), keeping your `config.ini`, `estilo.ini` and `translate.txt`. The mod itself never goes online; only this updater does, when you run it.

Language: `idioma=en` (or `es`) in `radio-subs/config.ini`. To translate, copy `en.txt` to `translate.txt` and translate only the last column; it replaces the official language when present. Do not edit `huellas.bin`.

Coming next: we will try to subtitle DJ talk between songs.

Uninstall: disable it in the Mods tab or delete `radio-subs.asi` and `radio-subs`. Nothing inside VODKA or the game is changed. Log: `mods/radio-subs/radio-subs.log`.
