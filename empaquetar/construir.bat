@echo off
rem ============================================================
rem  mimic - arma las descargas en Windows:
rem    dist\mimic\                 la app (carpeta lista para usar)
rem    salida\mimic-portable.zip   zip portable
rem    salida\mimic-setup.exe      instalador (con Inno Setup 6 o 7)
rem  Compila mimic.exe con Rust (cargo). Con /sincompilar usa el
rem  dist\mimic\mimic.exe que ya este (por ejemplo, el de GitHub).
rem  Todo queda dentro de esta carpeta del proyecto.
rem ============================================================
setlocal
cd /d "%~dp0.."
set "ROOT=%CD%"
set "OUT=%ROOT%\salida"
set "PAUSA=1"
set "COMPILAR=1"
for %%a in (%*) do (
  if /i "%%~a"=="/sinpausa" set "PAUSA="
  if /i "%%~a"=="/sincompilar" set "COMPILAR="
)

if not defined COMPILAR goto :copiar
where cargo >nul 2>nul || (echo Falta Rust: https://rustup.rs - o usa /sincompilar con un mimic.exe ya armado. & goto :error)
echo [1/4] Compilando mimic.exe ...
pushd nativo
cargo build --release
if errorlevel 1 (popd & goto :error)
popd
if not exist "dist\mimic" mkdir "dist\mimic"
copy /y nativo\target\release\mimic.exe "dist\mimic\" >nul

:copiar
if not exist "dist\mimic\mimic.exe" (echo No encuentro dist\mimic\mimic.exe & goto :error)
echo [2/4] Copiando overlay, datos y plugin ...
rem Restos de la version en Python (0.1), si los hay
if exist "dist\mimic\_internal" rmdir /s /q "dist\mimic\_internal"
xcopy /e /i /q /y overlay "dist\mimic\overlay" >nul
xcopy /e /i /q /y datos "dist\mimic\datos" >nul
xcopy /e /i /q /y ejemplo "dist\mimic\ejemplo" >nul
copy /y settings.default.json "dist\mimic\" >nul
if not exist "dist\mimic\plugin-otd" mkdir "dist\mimic\plugin-otd"
copy /y plugin-otd\compilado\MimicOTD.dll "dist\mimic\plugin-otd\" >nul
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
if not exist "%ISCC%" (
  echo   No encontre Inno Setup 6 o 7. Instalalo desde https://jrsoftware.org/isdl.php para generar mimic-setup.exe.
  goto :listo
)
"%ISCC%" /Q /O"%OUT%" empaquetar\mimic.iss
if errorlevel 1 goto :error

:listo
echo.
echo Listo. Revisa la carpeta "%OUT%" y "dist\mimic\mimic.exe".
if defined PAUSA pause
exit /b 0

:error
if defined PAUSA pause
exit /b 1
