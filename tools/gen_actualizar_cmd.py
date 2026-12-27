#!/usr/bin/env python3
"""Genera datos/actualizar.cmd con el bloque de relleno compatible con los
actualizadores viejos 0.1.2 (188 bytes) y 0.1.3 (231 bytes), y 160 lineas de
dos puntos para absorber cualquier desplazamiento de cmd.exe tras sustituirse
el .cmd mientras el viejo se ejecuta."""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PS = r'"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe"'
lines = ["@goto inicio"]
lines += [":"] * 160
lines.append("@call :tras_viejo & exit /b")
lines.append(":tras_viejo")
lines.append(PS + ' -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%~dp0actualizar.ps1" -Modo tras_actualizar')
lines.append('set "RC=%ERRORLEVEL%"')
lines.append("pause")
lines.append("exit /b %RC%")
lines.append(":inicio")
lines.append(PS + ' -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%~dp0actualizar.ps1"')
lines.append('set "RC=%ERRORLEVEL%"')
lines.append("pause")
lines.append("exit /b %RC%")
data = ("\r\n".join(lines) + "\r\n").encode("ascii")
(ROOT / "datos" / "actualizar.cmd").write_bytes(data)
print(len(data), "bytes; padding", 15, "..", 15 + 160 * 3)
