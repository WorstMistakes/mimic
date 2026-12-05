@echo off
setlocal
cd /d "%~dp0"
set "DLL=plugin-otd\MimicOTD.dll"
if not exist "%DLL%" set "DLL=plugin-otd\compilado\MimicOTD.dll"
if not exist "%DLL%" (
  echo No encuentro el plugin MimicOTD.dll
  if not "%~2"=="/silencioso" pause
  exit /b 1
)
set "DEST=%LOCALAPPDATA%\OpenTabletDriver\Plugins\mimic"
if not "%~1"=="" if not "%~1"=="/silencioso" set "DEST=%~1\userdata\Plugins\mimic"
rem La version vieja se llamaba TabletTracker: se quita para que no queden dos plugins
if exist "%DEST%\..\TabletTracker" rmdir /s /q "%DEST%\..\TabletTracker"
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
echo   2. En la pestana Filters activa "mimic (overlay OBS)".
echo   3. Pulsa Save.
echo.
echo Si usas OpenTabletDriver portable, arrastra su carpeta sobre este .bat.
pause
