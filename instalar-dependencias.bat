@echo off
title Sticky - Instalador automatico de dependencias
echo Comprobando e instalando componentes necesarios (WebView2, ViGEmBus e HidHide)...
echo.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install-deps.ps1"
echo.
pause
