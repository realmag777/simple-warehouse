@echo off
rem Pide permiso de administrador y ejecuta configurar.ps1
powershell -NoProfile -ExecutionPolicy Bypass -Command "Start-Process powershell -Verb RunAs -ArgumentList '-NoProfile -ExecutionPolicy Bypass -NoExit -File \"%~dp0configurar.ps1\"'"
