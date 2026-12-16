@echo off
setlocal DisableDelayedExpansion
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%~dp0actualizar.ps1"
set "RC=%ERRORLEVEL%"
pause
exit /b %RC%
