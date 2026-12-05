"""
mimic - dónde están las cosas.

RES  = archivos de la app (overlay/, datos/, ejemplo/). Solo lectura.
DATA = tus cosas (settings.json, imagenes/, perfiles/, sesiones/).

- Desde el código (python server.py): las dos son esta carpeta, como siempre.
- App instalada (mimic.exe): DATA = %APPDATA%\\mimic, así las actualizaciones no tocan tus datos.
- Zip portable: si junto a mimic.exe hay un archivo "portable.txt", DATA = la carpeta del exe.
"""
import json
import os
import shutil
import sys

FROZEN = getattr(sys, "frozen", False)
APP_DIR = os.path.dirname(sys.executable) if FROZEN else os.path.dirname(os.path.abspath(__file__))
RES = getattr(sys, "_MEIPASS", APP_DIR)
PORTABLE = (not FROZEN) or os.path.isfile(os.path.join(APP_DIR, "portable.txt"))

if PORTABLE:
    DATA = APP_DIR
else:
    DATA = os.path.join(os.environ.get("APPDATA") or os.path.expanduser("~"), "mimic")
os.makedirs(DATA, exist_ok=True)


def ensure_settings():
    """Primera vez: crea settings.json con los valores por defecto."""
    dst = os.path.join(DATA, "settings.json")
    if os.path.isfile(dst):
        return
    src = os.path.join(RES, "settings.default.json")
    if os.path.isfile(src):
        shutil.copyfile(src, dst)
    else:
        with open(dst, "w", encoding="utf-8") as f:
            json.dump({"tosu": "127.0.0.1:24050", "tosuActivado": True, "driverConfig": "", "driver": "auto",
                       "otdSettings": "", "port": 7373, "udpPort": 7374, "fps": 120, "style": {}}, f, indent=2)
