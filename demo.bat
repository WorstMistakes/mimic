@echo off
cd /d "%~dp0"
where python >nul 2>nul
if errorlevel 1 (
  echo No encontre Python. Instala Python 3 desde https://www.python.org/downloads/ ^(marca "Add python.exe to PATH"^).
  pause
  exit /b 1
)
python server.py --demo
pause
