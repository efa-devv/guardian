@echo off
rem Abre el Guardian empaquetado con la configuracion y los datos de esta carpeta (.env y data).
for %%I in ("%~dp0..") do set "GUARDIAN_HOME=%%~fI"
if not exist "%~dp0..\dist\GuardianFamilyAI\Guardian.exe" (
  echo Falta dist\GuardianFamilyAI\Guardian.exe. Ejecuta primero scripts\empaquetar.ps1
  pause
  exit /b 1
)
"%~dp0..\dist\GuardianFamilyAI\Guardian.exe" %*
