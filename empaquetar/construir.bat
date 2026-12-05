@echo off
rem ============================================================
rem  mimic - arma las 3 descargas:
rem    dist\mimic\                 la app (carpeta lista para usar)
rem    salida\mimic-portable.zip   zip portable
rem    salida\mimic-setup.exe      instalador (si tenes Inno Setup 6)
rem  Todo queda dentro de esta carpeta del proyecto (disco D:).
rem ============================================================
setlocal
cd /d "%~dp0.."
set "ROOT=%CD%"
set "VENV=%ROOT%\empaquetar\.venv"
set "OUT=%ROOT%\salida"

where python >nul 2>nul || (echo Falta Python 3: https://www.python.org/downloads/ & pause & exit /b 1)

if not exist "%VENV%\Scripts\python.exe" (
  echo [1/4] Creando entorno de compilacion en empaquetar\.venv ...
  python -m venv "%VENV%" || ((if not "%~1"=="/sinpausa" pause) & exit /b 1)
)
"%VENV%\Scripts\python.exe" -m pip install -q --upgrade pip
"%VENV%\Scripts\python.exe" -m pip install -q -r empaquetar\requisitos.txt || ((if not "%~1"=="/sinpausa" pause) & exit /b 1)

echo [2/4] Empaquetando mimic.exe con PyInstaller ...
"%VENV%\Scripts\pyinstaller.exe" --noconfirm --clean --windowed --name mimic ^
  --icon "%ROOT%\assets\mimic.ico" ^
  --workpath empaquetar\build --distpath dist --specpath empaquetar\build ^
  --add-data "%ROOT%\overlay;overlay" --add-data "%ROOT%\datos;datos" --add-data "%ROOT%\ejemplo;ejemplo" ^
  --add-data "%ROOT%\settings.default.json;." --add-data "%ROOT%\assets;assets" ^
  --hidden-import pystray._win32 ^
  mimic.py || ((if not "%~1"=="/sinpausa" pause) & exit /b 1)

rem Plugin de OpenTabletDriver y su instalador, al lado del exe
if not exist "dist\mimic\plugin-otd" mkdir "dist\mimic\plugin-otd"
copy /y plugin-otd\compilado\TabletTrackerOTD.dll "dist\mimic\plugin-otd\" >nul
copy /y empaquetar\instalar-plugin-otd.bat "dist\mimic\" >nul

echo [3/4] Armando el zip portable ...
if not exist "%OUT%" mkdir "%OUT%"
if exist "%OUT%\portable" rmdir /s /q "%OUT%\portable"
xcopy /e /i /q "dist\mimic" "%OUT%\portable\mimic" >nul
echo Version portable: tus ajustes, imagenes y sesiones se guardan en esta carpeta.> "%OUT%\portable\mimic\portable.txt"
powershell -NoProfile -Command "Compress-Archive -Force -Path '%OUT%\portable\mimic' -DestinationPath '%OUT%\mimic-portable.zip'"
rmdir /s /q "%OUT%\portable"

echo [4/4] Instalador ...
set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" set "ISCC=%ProgramFiles%\Inno Setup 7\ISCC.exe"
if not exist "%ISCC%" set "ISCC=%ProgramFiles(x86)%\Inno Setup 7\ISCC.exe"
if not exist "%ISCC%" set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 7\ISCC.exe"
if exist "%ISCC%" (
  "%ISCC%" /Q /O"%OUT%" empaquetar\mimic.iss || ((if not "%~1"=="/sinpausa" pause) & exit /b 1)
) else (
  echo   No encontre Inno Setup (6 o 7). Instalalo desde https://jrsoftware.org/isdl.php para generar mimic-setup.exe.
)

echo.
echo Listo. Revisa la carpeta "%OUT%" y "dist\mimic\mimic.exe".
if not "%~1"=="/sinpausa" pause
