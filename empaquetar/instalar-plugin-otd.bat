@echo off
setlocal
cd /d "%~dp0"
set "DLL=plugin-otd\TabletTrackerOTD.dll"
if not exist "%DLL%" set "DLL=plugin-otd\compilado\TabletTrackerOTD.dll"
if not exist "%DLL%" (
  echo No encuentro el plugin TabletTrackerOTD.dll
  if not "%~2"=="/silencioso" pause
  exit /b 1
)
set "DEST=%LOCALAPPDATA%\OpenTabletDriver\Plugins\TabletTracker"
if not "%~1"=="" if not "%~1"=="/silencioso" set "DEST=%~1\userdata\Plugins\TabletTracker"
if not exist "%DEST%" mkdir "%DEST%"
copy /y "%DLL%" "%DEST%\" >nul
if errorlevel 1 (
  echo No pude copiar el plugin. Cierra OpenTabletDriver y proba de nuevo.
  if not "%~1"=="/silencioso" pause
  exit /b 1
)
if "%~1"=="/silencioso" exit /b 0
echo Plugin instalado en:
echo   %DEST%
echo.
echo Ahora:
echo   1. Reinicia OpenTabletDriver ^(cerra tambien el icono de la bandeja^).
echo   2. En la pestana Filters activa "Tablet Tracker (overlay OBS)".
echo   3. Pulsa Save.
echo.
echo Si usas OpenTabletDriver portable, arrastra su carpeta sobre este .bat.
pause
