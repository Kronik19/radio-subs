# Diagnóstico de entrada del menú F4

En el binario 1.0.2.1, `dumpbin /imports:GameInput.dll game_scarlett_master.exe` da `GameInput.dll`, ordinal 1, IAT RVA `0x6793f10`. El listado completo no contiene los sondeos Win32/XInput del guard anterior. El log de partida ya identificaba el PE mapeado correcto por su enlace de XApu; el problema no era tomar `vodka.exe` por el juego, sino la frontera en la que se buscaban los imports.

`vodka.exe` sí importa `GetRawInputData`, `GetRawInputBuffer`, `RegisterRawInputDevices`, `GetCursorPos`, `SetCursorPos`, `GetAsyncKeyState` y `XInputGetState`. El HLE de VODKA resuelve el ordinal del juego dentro del runner y traduce teclado, ratón y mandos a lecturas GameInput; la cámara nativa también puede consumir Raw Input directamente. Su F10 deja el pad virtual neutro, vacía las teclas y aparta el mouselook. Como referencia independiente, VISE `vise-menu` bloquea acciones con `DISABLE_CONTROL_ACTION` en el tick de script, no mediante el foco de ImGui.

Radio-subs filtra los accesores de la tabla compartida `IGameInputReading` de VODKA, sin sustituir el objeto ni los callbacks. La tabla solo se toca si el import del juego apunta al código de `vodka.exe` y la forma de la tabla coincide una sola vez. La búsqueda encontró la tabla en RVA `0x1b2d838` del runner instalado, comprobado offline. Para las vías directas se encadenan los imports de entrada ya enlazados en los módulos no pertenecientes al sistema presentes al arrancar (menos radio-subs), y se filtran mensajes de la ventana del juego y del destino Raw Input de ratón si es otro HWND. Los procedimientos quedan en la cadena en modo pasa-directo al cerrar F4. Las lecturas de navegación de radio-subs no pasan por el filtro. No se parchean globalmente las exportaciones de Windows.

## Qué buscar en `radio-subs.log`

1. `importaciones de entrada`: dos líneas para el título y el runner, con base real, nombres de imports e IAT encadenadas; también líneas para los otros módulos con imports de entrada.
2. `GameInputCreate enlazado`: `GameInput.dll!#1`, dirección de ranura y destino. Deben seguir tres `GameInput IGameInputReading enganchado` y `cobertura de entrada instalada` con `gameinput=Ok(())`.
3. `ventana de entrada` y `guard de entrada adquirido`: HWND, clase, PID, `raw`, `installed`, `raw_hwnd`, `subclassed` y `clip_released`.
4. `guard de entrada liberado`: `discarded`, desglosado en `gameinput`, `win32`, `messages` y `raw`, y estado de restauración del clip/cursor. El contador mide llamadas/mensajes filtrados, no pulsaciones físicas independientes. `raw=0` no descarta que el ratón haya sido bloqueado: al tomar el foco el menú, parte de la entrada deja de llegar al HWND del juego o se filtra en Win32.

En partida: mantener WASD y mover el ratón antes, durante y después de abrir F4; comprobar que no se mueve el personaje ni la cámara mientras está abierto. Navegar, confirmar o cerrar con ratón, teclado y mando; comprobar recuperación del control y del cursor al cerrar. Esta prueba en partida no forma parte del test offline.

Referencias: [VODKA, HLE GameInput](https://github.com/skuza-oss/vodka/blob/main/crates/larp-hle/src/modules/gameinput.rs) (skuza, GPL-3.0); [VISE Menu, trainer](https://github.com/letilav0/VISE/blob/main/plugins/vise-menu/src/trainer.cpp) (letilav0 y colaboradores, MIT).
