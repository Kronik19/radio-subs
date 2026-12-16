@echo off
rem radio-subs: doble clic para actualizar el mod / double-click to update the mod.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0actualizar.ps1" %*
echo.
pause
