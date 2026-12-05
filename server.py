"""
mimic - servidor local para el overlay de OBS.

Lee la configuración de TabletDriverGUI (hawku / Devocub) desde config/config.xml,
sigue el cursor de Windows y lo convierte en la posición del lápiz sobre la tableta (en mm).
Envía los datos al overlay por Server-Sent Events (http://127.0.0.1:PUERTO/events).

Solo usa la biblioteca estándar de Python 3.8+.
Uso:  python server.py            (Windows, modo normal)
      python server.py --demo     (sin driver: cursor simulado, para probar el overlay)
"""
import json
import math
import os
import socket
import sys
import threading
import time
import urllib.parse
import xml.etree.ElementTree as ET
from http.server import ThreadingHTTPServer, SimpleHTTPRequestHandler

import paths  # noqa: E402  (dónde están los recursos y dónde se guardan tus datos)
BASE = paths.RES          # overlay/, datos/, ejemplo/ (solo lectura)
DATA = paths.DATA         # settings.json, imagenes/, perfiles/, sesiones/ (tus cosas)
SETTINGS_PATH = os.path.join(DATA, "settings.json")
DEMO = "--demo" in sys.argv


# ---------------------------------------------------------------- ajustes
def load_settings():
    paths.ensure_settings()
    with open(SETTINGS_PATH, "r", encoding="utf-8") as f:
        return json.load(f)


def save_settings(data):
    tmp = SETTINGS_PATH + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=2)
    os.replace(tmp, SETTINGS_PATH)


IMG_DIR = os.path.join(DATA, "imagenes")
PROFILES_DIR = os.path.join(DATA, "perfiles")
IMG_EXT = {".png", ".jpg", ".jpeg", ".gif", ".webp"}
MAX_UPLOAD = 15 * 1024 * 1024


def safe_name(name, exts=None):
    """Nombre de archivo sin rutas ni caracteres raros."""
    name = os.path.basename(name or "").strip()
    base, ext = os.path.splitext(name)
    base = "".join(ch for ch in base if ch.isalnum() or ch in "-_ ").strip()[:60]
    ext = ext.lower()
    if not base or (exts is not None and ext not in exts):
        return None
    return base + ext


# ---------------------------------------------------------------- driver config
def _area(node):
    def num(tag, default=0.0):
        el = node.find(tag) if node is not None else None
        try:
            return float(el.text) if el is not None and el.text else default
        except ValueError:
            return default
    return {"w": num("Width"), "h": num("Height"), "x": num("X"), "y": num("Y"), "rot": num("Rotation")}


def read_driver_config(path):
    """Devuelve el mapeo tal como lo envía TabletDriverGUI al servicio."""
    root = ET.parse(path).getroot()
    full = _area(root.find("TabletFullArea"))
    area = _area(root.find("TabletArea"))
    screen = _area(root.find("ScreenArea"))
    desktop = _area(root.find("DesktopSize"))
    invert = (root.findtext("Invert") or "false").strip().lower() == "true"
    auto_desktop = (root.findtext("AutomaticDesktopSize") or "true").strip().lower() == "true"
    mode = (root.findtext("OutputMode") or "Absolute").strip()

    # Igual que MainWindow.xaml.cs: con Invert el centro se refleja y se suman 180°
    cx, cy, rot = area["x"], area["y"], area["rot"]
    if invert:
        cx, cy, rot = full["w"] - area["x"], full["h"] - area["y"], area["rot"] + 180
    return {
        "full": {"w": full["w"], "h": full["h"]},
        "area": {"w": area["w"], "h": area["h"], "cx": cx, "cy": cy, "rot": rot},
        "screen": {"w": screen["w"], "h": screen["h"], "x": screen["x"], "y": screen["y"]},
        "desktop": None if auto_desktop else {"w": desktop["w"], "h": desktop["h"]},
        "invert": invert,
        "mode": mode,
    }


def area_corners(cfg):
    """Esquinas del área en mm de la tableta (sentido horario desde arriba-izquierda)."""
    a = cfg["area"]
    return [list(local_to_tablet(cfg, dx * a["w"] / 2, dy * a["h"] / 2))
            for dx, dy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]


def local_to_tablet(cfg, lx, ly):
    # Inversa de ScreenMapper::GetScreenPosition: p = c + R^T * local
    a = cfg["area"]
    t = math.radians(a["rot"])
    c, s = math.cos(t), math.sin(t)
    return a["cx"] + c * lx + s * ly, a["cy"] - s * lx + c * ly


def tablet_to_screen(cfg, px, py):
    """Mapeo directo del driver (sin recortes). Se usa para las pruebas."""
    a, sc = cfg["area"], cfg["screen"]
    t = math.radians(a["rot"])
    c, s = math.cos(t), math.sin(t)
    mx, my = px - a["cx"], py - a["cy"]
    mx, my = mx * c - my * s, mx * s + my * c
    u, v = (mx + a["w"] / 2) / a["w"], (my + a["h"] / 2) / a["h"]
    return sc["x"] + u * sc["w"], sc["y"] + v * sc["h"]


def screen_to_tablet_raw(cfg, sx, sy):
    """Como screen_to_tablet pero sin recortar al área (para proyectar círculos de osu!)."""
    a, sc = cfg["area"], cfg["screen"]
    u = (sx - sc["x"]) / sc["w"]
    v = (sy - sc["y"]) / sc["h"]
    return local_to_tablet(cfg, (u - 0.5) * a["w"], (v - 0.5) * a["h"])


def primary_offset():
    """Dónde empieza el monitor principal dentro del escritorio virtual (osu! en pantalla completa va ahí)."""
    if sys.platform == "win32":
        import ctypes
        u = ctypes.windll.user32
        return -u.GetSystemMetrics(76), -u.GetSystemMetrics(77)
    return 0, 0


def screen_to_tablet(cfg, sx, sy):
    """Cursor (px relativos al escritorio virtual) -> lápiz en mm. Devuelve (x, y, dentro)."""
    a, sc = cfg["area"], cfg["screen"]
    if sc["w"] <= 0 or sc["h"] <= 0 or a["w"] <= 0 or a["h"] <= 0:
        return None
    u = (sx - sc["x"]) / sc["w"]
    v = (sy - sc["y"]) / sc["h"]
    eps = 1.5 / max(sc["w"], sc["h"])  # el driver recorta el cursor al borde del área
    inside = eps < u < 1 - eps and eps < v < 1 - eps
    u, v = min(max(u, 0.0), 1.0), min(max(v, 0.0), 1.0)
    x, y = local_to_tablet(cfg, (u - 0.5) * a["w"], (v - 0.5) * a["h"])
    return x, y, inside


# ---------------------------------------------------------------- detección automática del driver
DRIVER_EXES = ("tabletdrivergui.exe", "tabletdriverservice.exe")


def _config_from_exe(exe_path):
    """De la ruta del .exe del driver saca la ruta a config/config.xml."""
    d = os.path.dirname(exe_path)
    for base in (d, os.path.dirname(d)):  # el servicio vive en bin/, la GUI en la raíz
        cand = os.path.join(base, "config", "config.xml")
        if os.path.isfile(cand):
            return cand
    return None


def _running_driver_exes(names=DRIVER_EXES):
    """Rutas de los procesos con esos nombres abiertos ahora (solo Windows)."""
    if sys.platform != "win32":
        return []
    import ctypes
    from ctypes import wintypes
    k32, psapi = ctypes.windll.kernel32, ctypes.windll.psapi
    arr = (wintypes.DWORD * 4096)()
    needed = wintypes.DWORD()
    if not psapi.EnumProcesses(ctypes.byref(arr), ctypes.sizeof(arr), ctypes.byref(needed)):
        return []
    found = []
    for pid in arr[: needed.value // ctypes.sizeof(wintypes.DWORD)]:
        h = k32.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not h:
            continue
        try:
            buf = ctypes.create_unicode_buffer(1024)
            size = wintypes.DWORD(1024)
            if k32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(size)):
                if os.path.basename(buf.value).lower() in names:
                    found.append(buf.value)
        finally:
            k32.CloseHandle(h)
    return found


_history_cache = {}


def _exes_from_windows_history(names=DRIVER_EXES):
    """Igual que _read_windows_history, pero recuerda el resultado 30 s (se consulta seguido)."""
    hit = _history_cache.get(names)
    if hit and time.time() - hit[0] < 30:
        return hit[1]
    found = _read_windows_history(names)
    _history_cache[names] = (time.time(), found)
    return found


def _read_windows_history(names):
    """Rutas de esos .exe que Windows recuerda haber abierto (al instante, sin recorrer discos):
    registro (MuiCache y Compatibility Assistant) y accesos directos del escritorio, inicio y menú."""
    if sys.platform != "win32":
        return []
    import re
    found = []

    def add(path):
        path = path.strip().strip('"')
        if os.path.basename(path).lower() in names and os.path.isfile(path) and path not in found:
            found.append(path)

    try:
        import winreg
        keys = [r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache",
                r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store",
                r"Software\Microsoft\Windows\CurrentVersion\Run"]
        for sub in keys:
            try:
                with winreg.OpenKey(winreg.HKEY_CURRENT_USER, sub) as k:
                    i = 0
                    while True:
                        try:
                            name, value, _ = winreg.EnumValue(k, i)
                        except OSError:
                            break
                        i += 1
                        j = name.lower().find(".exe")
                        add(name[: j + 4] if j >= 0 else name)
                        if isinstance(value, str) and ".exe" in value.lower():
                            add(value[: value.lower().index(".exe") + 4])
            except OSError:
                continue
    except Exception as e:  # noqa: BLE001
        print("[detectar] no pude leer el registro:", e)
    # Accesos directos (.lnk): la ruta del .exe va adentro como texto
    pat = re.compile(r"[A-Za-z]:\\[^\x00-\x1f\"*?<>|]{0,250}?\.exe", re.I)
    home = os.path.expanduser("~")
    appdata = os.environ.get("APPDATA", "")
    progdata = os.environ.get("PROGRAMDATA", r"C:\ProgramData")
    dirs = [os.path.join(home, "Desktop"), os.path.join(home, "Escritorio"),
            os.path.join(appdata, r"Microsoft\Windows\Start Menu\Programs"),
            os.path.join(progdata, r"Microsoft\Windows\Start Menu\Programs"),
            os.path.join(home, r"OneDrive\Desktop"), os.path.join(home, r"OneDrive\Escritorio")]
    for d in dirs:
        for root, _, files in os.walk(d):
            for f in files:
                if not f.lower().endswith(".lnk"):
                    continue
                try:
                    with open(os.path.join(root, f), "rb") as fh:
                        raw = fh.read(65536)
                except OSError:
                    continue
                for text in (raw.decode("utf-16-le", "ignore"), raw.decode("latin-1", "ignore")):
                    for m in pat.findall(text):
                        add(m)
    return found


SKIP_DIRS = {"windows", "$recycle.bin", "system volume information", "programdata", "appdata",
             "node_modules", ".git", "msocache", "recovery", "perflogs"}


def _scan_for_driver(max_depth=3):
    """Busca TabletDriverGUI.exe en lugares típicos y en la raíz de cada disco (poca profundidad)."""
    roots = []
    home = os.path.expanduser("~")
    for sub in ("Desktop", "Escritorio", "Downloads", "Descargas", "Documents", "Documentos"):
        roots.append((os.path.join(home, sub), max_depth))
    if sys.platform == "win32":
        for letter in "CDEFGHIJ":
            drive = f"{letter}:\\"
            if os.path.isdir(drive):
                roots.append((drive, max_depth))
    seen = set()
    for root, depth in roots:
        stack = [(root, 0)]
        while stack:
            path, lvl = stack.pop()
            key = os.path.normcase(path)
            if key in seen:
                continue
            seen.add(key)
            try:
                entries = list(os.scandir(path))
            except OSError:
                continue
            for e in entries:
                try:
                    if e.is_file() and e.name.lower() == "tabletdrivergui.exe":
                        cfg = _config_from_exe(e.path)
                        if cfg:
                            return cfg
                    elif e.is_dir(follow_symlinks=False) and lvl < depth and e.name.lower() not in SKIP_DIRS:
                        stack.append((e.path, lvl + 1))
                except OSError:
                    continue
    return None


def detect_driver_config(scan=True):
    """1) Driver abierto ahora  2) Lo que Windows recuerda (registro y accesos directos)  3) Búsqueda en discos."""
    try:
        for exe in _running_driver_exes():
            cfg = _config_from_exe(exe)
            if cfg:
                return cfg, "driver abierto"
    except Exception as e:
        print("[detectar] no pude revisar los procesos:", e)
    try:
        for exe in _exes_from_windows_history():
            cfg = _config_from_exe(exe)
            if cfg:
                return cfg, "historial de Windows"
    except Exception as e:  # noqa: BLE001
        print("[detectar] no pude revisar el historial:", e)
    if scan:
        cfg = _scan_for_driver()
        if cfg:
            return cfg, "búsqueda en disco"
    return None, None


def browse_for_config():
    """Abre el explorador de archivos de Windows para elegir el config.xml."""
    import tkinter
    from tkinter import filedialog
    root = tkinter.Tk()
    root.withdraw()
    root.attributes("-topmost", True)
    path = filedialog.askopenfilename(title="Elige el config.xml de tu TabletDriver",
                                      filetypes=[("config.xml", "config.xml"), ("XML", "*.xml")])
    root.destroy()
    return os.path.normpath(path) if path else None


# ---------------------------------------------------------------- OpenTabletDriver
OTD_EXES = ("opentabletdriver.daemon.exe",)
OTD_TABLETS_PATH = os.path.join(BASE, "datos", "tabletas_otd.json")
_otd_tablets = None


def otd_tablet_specs(name):
    """Tamaño físico de un modelo según las configuraciones de OTD (copiadas en datos/)."""
    global _otd_tablets
    if _otd_tablets is None:
        try:
            with open(OTD_TABLETS_PATH, encoding="utf-8") as f:
                _otd_tablets = json.load(f)
        except Exception:
            _otd_tablets = {}
    return _otd_tablets.get(name)


def otd_settings_candidates():
    """Dónde puede estar el settings.json de OTD: carpeta portable (userdata) o AppData."""
    out = []
    try:
        for exe in _running_driver_exes(OTD_EXES):
            out.append(os.path.join(os.path.dirname(exe), "userdata", "settings.json"))
    except Exception:
        pass
    try:
        for exe in _exes_from_windows_history(OTD_EXES + ("opentabletdriver.ux.wpf.exe",)):
            out.append(os.path.join(os.path.dirname(exe), "userdata", "settings.json"))
    except Exception:
        pass
    local = os.environ.get("LOCALAPPDATA")
    if local:
        out.append(os.path.join(local, "OpenTabletDriver", "settings.json"))
    if sys.platform != "win32":
        out.append(os.path.expanduser("~/.config/OpenTabletDriver/settings.json"))
    return out


def find_otd_settings(override=""):
    if override and os.path.isfile(override):
        return override
    for c in otd_settings_candidates():
        if os.path.isfile(c):
            return c
    return None


def _otd_area(a):
    a = a or {}
    return {k: float(a.get(k, 0) or 0) for k in ("Width", "Height", "X", "Y", "Rotation")}


def read_otd_config(path, plugin_tablet=None):
    """Lee el área de OTD. El tamaño real sale del plugin, o de la tabla de modelos de OTD."""
    with open(path, encoding="utf-8-sig") as f:
        data = json.load(f)
    profiles = data.get("Profiles") or []
    want = (plugin_tablet or {}).get("name")
    prof = None
    for pr in profiles:
        if want and pr.get("Tablet") == want and pr.get("AbsoluteModeSettings"):
            prof = pr
            break
    if prof is None:
        for pr in profiles:
            mode = ((pr.get("OutputMode") or {}).get("Path") or "")
            if pr.get("AbsoluteModeSettings") and "Relative" not in mode:
                prof = pr
                break
    if prof is None:
        raise ValueError("No hay ningún perfil en modo absoluto en OpenTabletDriver")
    name = prof.get("Tablet") or "?"
    am = prof["AbsoluteModeSettings"]
    t, d = _otd_area(am.get("Tablet")), _otd_area(am.get("Display"))

    if plugin_tablet and plugin_tablet.get("name") == name and plugin_tablet.get("w"):
        full, source = {"w": plugin_tablet["w"], "h": plugin_tablet["h"]}, "plugin"
    elif otd_tablet_specs(name):
        sp = otd_tablet_specs(name)
        full, source = {"w": float(sp["w"]), "h": float(sp["h"])}, "tabla"
    else:
        # Modelo desconocido: tableta estimada a partir del área (instala el plugin para el tamaño real)
        full = {"w": max(t["X"] + t["Width"] / 2, t["Width"]) * 1.1, "h": max(t["Y"] + t["Height"] / 2, t["Height"]) * 1.1}
        source = "estimado"
    return {
        "driver": "otd",
        "tabletName": name,
        "sizeSource": source,
        "full": full,
        # OTD rota con -Rotation respecto a la convención de hawku que usa el resto del código
        "area": {"w": t["Width"], "h": t["Height"], "cx": t["X"], "cy": t["Y"], "rot": -t["Rotation"]},
        "screen": {"w": d["Width"], "h": d["Height"], "x": d["X"] - d["Width"] / 2, "y": d["Y"] - d["Height"] / 2},
        "invert": False,
        "mode": "Absolute",
    }


def point_in_area(cfg, x, y):
    a = cfg["area"]
    t = math.radians(a["rot"])
    c, s = math.cos(t), math.sin(t)
    dx, dy = x - a["cx"], y - a["cy"]
    lx, ly = dx * c - dy * s, dx * s + dy * c
    return abs(lx) <= a["w"] / 2 and abs(ly) <= a["h"] / 2


class PluginListener:
    """Recibe por UDP lo que manda el plugin de OTD (posición real, presión, tableta)."""

    def __init__(self, port):
        self.port = port
        self.tablet = None
        self.pen = None
        self.last_tablet = 0.0
        self.last_pen = 0.0

    def active(self):
        return time.time() - max(self.last_tablet, self.last_pen) < 3.0

    def run(self):
        import socket
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        try:
            sock.bind(("127.0.0.1", self.port))
        except OSError as e:
            print(f"[plugin] no pude abrir el puerto UDP {self.port}: {e}")
            return
        while True:
            try:
                data, _ = sock.recvfrom(4096)
                msg = json.loads(data.decode("utf-8"))
            except Exception:
                continue
            now = time.time()
            if msg.get("t") == "tablet":
                if not self.tablet or self.tablet.get("name") != msg.get("name"):
                    print(f"[plugin] conectado: {msg.get('name')} ({msg.get('w')} x {msg.get('h')} mm)")
                self.tablet, self.last_tablet = msg, now
            elif msg.get("t") == "pen":
                self.pen, self.last_pen = msg, now


# ---------------------------------------------------------------- cursor
if sys.platform == "win32" and not DEMO:
    import ctypes
    from ctypes import wintypes
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)  # píxeles reales, sin escalado DPI
    except Exception:
        try:
            ctypes.windll.user32.SetProcessDPIAware()
        except Exception:
            pass
    _user32 = ctypes.windll.user32

    def get_cursor():
        pt = wintypes.POINT()
        _user32.GetCursorPos(ctypes.byref(pt))
        vx = _user32.GetSystemMetrics(76)  # SM_XVIRTUALSCREEN
        vy = _user32.GetSystemMetrics(77)  # SM_YVIRTUALSCREEN
        return pt.x - vx, pt.y - vy
else:
    _t0 = time.time()

    def get_cursor():
        # Cursor simulado: recorre la mitad de un 1920x1080 en forma de ocho
        t = time.time() - _t0
        return 960 + 700 * math.sin(t * 1.3), 540 + 380 * math.sin(t * 2.6)


# ---------------------------------------------------------------- estado
class State:
    def __init__(self):
        self.lock = threading.Lock()
        self.settings = load_settings()
        self.plugin = PluginListener(int(self.settings.get("udpPort", 7374)))
        self.cfg = None
        self.cfg_error = None
        self.cfg_key = None
        self.version = 0
        self.driver = None
        self._running = ({}, 0.0)
        self.reload()
        # La búsqueda del driver por los discos puede tardar más de un minuto la primera vez:
        # se hace en segundo plano para que el overlay y la bandeja arranquen al instante.
        if self.settings.get("driver", "auto") != "otd" and not os.path.isfile(self.settings.get("driverConfig", "")):
            threading.Thread(target=self._detect_bg, daemon=True).start()

    def _detect_bg(self):
        # Rápido primero (driver abierto + historial de Windows); el recorrido de discos solo si hace falta
        if self.auto_detect(scan=False) or self.auto_detect(scan=True):
            self.reload(force=True)

    # ---- qué driver usar
    def running(self):
        """Drivers abiertos ahora (se revisa como mucho cada 3 s)."""
        found, t = self._running
        if time.time() - t > 3:
            found = {"hawku": False, "otd": False}
            try:
                found["hawku"] = bool(_running_driver_exes(DRIVER_EXES))
                found["otd"] = bool(_running_driver_exes(OTD_EXES))
            except Exception:
                pass
            self._running = (found, time.time())
        return found

    def pick_driver(self):
        mode = self.settings.get("driver", "auto")
        if mode in ("hawku", "otd"):
            return mode
        if DEMO:
            return "hawku"
        run = self.running()
        if run["otd"] or self.plugin.active():
            return "otd"
        if run["hawku"]:
            return "hawku"
        if os.path.isfile(self.settings.get("driverConfig", "")):
            return "hawku"
        if find_otd_settings(self.settings.get("otdSettings", "")):
            return "otd"
        return "hawku"

    def auto_detect(self, scan=True):
        """Si la ruta guardada de TabletDriver no sirve, la busca y guarda la encontrada."""
        if DEMO or os.path.isfile(self.settings.get("driverConfig", "")):
            return None
        path, how = detect_driver_config(scan=scan)
        if os.path.isfile(self.settings.get("driverConfig", "")):
            return None   # mientras buscábamos, otro camino ya la encontró
        if path:
            print(f"[detectar] config.xml encontrado ({how}): {path}")
            new = dict(self.settings)
            new["driverConfig"] = path
            save_settings(new)
            self.settings = new
        return path

    def config_path(self):
        if self.driver == "otd":
            return find_otd_settings(self.settings.get("otdSettings", "")) or "(settings.json de OpenTabletDriver)"
        p = self.settings.get("driverConfig", "")
        if DEMO and not os.path.isfile(p):
            p = os.path.join(BASE, "ejemplo", "config.xml")
        return p

    def reload(self, force=False):
        self.driver = self.pick_driver()
        path = self.config_path()
        plugin_tab = self.plugin.tablet if self.plugin.active() else None
        try:
            # Se recarga si cambia el archivo, el driver o la tableta que informa el plugin
            key = (self.driver, path, os.path.getmtime(path), json.dumps(plugin_tab, sort_keys=True))
            if key == self.cfg_key and not force:
                return
            if self.driver == "otd":
                cfg = read_otd_config(path, plugin_tab)
            else:
                cfg = read_driver_config(path)
                cfg.update({"driver": "hawku", "tabletName": None, "sizeSource": "config"})
            cfg["corners"] = area_corners(cfg)
            cfg["configPath"] = path
            with self.lock:
                self.cfg, self.cfg_error, self.cfg_key = cfg, None, key
                self.version += 1
            name = "OpenTabletDriver" if self.driver == "otd" else "TabletDriver"
            print(f"[config] {name}: tableta {cfg['full']['w']:.1f}x{cfg['full']['h']:.1f} mm ({cfg['sizeSource']}), "
                  f"área {cfg['area']['w']:.2f}x{cfg['area']['h']:.2f} mm, rotación {cfg['area']['rot']:.1f}°")
        except Exception as e:
            msg = f"No pude leer {path}: {e}"
            if msg != self.cfg_error or force:
                print("[config]", msg)
                with self.lock:
                    self.cfg_error, self.cfg_key = msg, None
                    self.version += 1

    def apply_settings(self, new):
        self.settings = new
        self.reload(force=True)  # recarga config y avisa al overlay

    def watch(self):
        while True:
            time.sleep(1.0)
            try:
                new = load_settings()
                if new != self.settings:
                    self.apply_settings(new)
                    continue
            except Exception:
                pass
            if self.cfg_error and self.driver == "hawku" and time.time() - getattr(self, "_last_detect", 0) > 5:
                self._last_detect = time.time()
                if self.auto_detect(scan=False):
                    self.reload(force=True)
                    continue
            self.reload()

    def config_payload(self):
        with self.lock:
            cfg = dict(self.cfg) if self.cfg else None
            if cfg:
                cfg["plugin"] = cfg.get("driver") == "otd" and self.plugin.active()
            return {"type": "config", "config": cfg, "error": self.cfg_error,
                    "style": self.settings.get("style", {})}

    def pen_payload(self):
        cfg = self.cfg
        if not cfg:
            return None
        # Con el plugin de OTD: posición real del lápiz, presión y proximidad
        if cfg.get("driver") == "otd" and time.time() - self.plugin.last_pen < 2.0 and self.plugin.pen:
            pen = self.plugin.pen
            if not pen.get("range"):
                return {"type": "pen", "range": False}
            x, y = float(pen.get("x", 0)), float(pen.get("y", 0))
            return {"type": "pen", "range": True, "x": round(x, 3), "y": round(y, 3),
                    "inside": point_in_area(cfg, x, y), "p": pen.get("p", 0), "real": True}
        cx, cy = get_cursor()
        r = screen_to_tablet(cfg, cx, cy)
        if r is None:
            return None
        x, y, inside = r
        return {"type": "pen", "range": True, "x": round(x, 3), "y": round(y, 3), "inside": inside}


STATE = State()

sys.path.insert(0, BASE)
from analisis import Analyzer  # noqa: E402
ANALYZER = Analyzer(STATE, screen_to_tablet_raw, primary_offset)


def last_session_or_example():
    """Última partida guardada; si no hay ninguna, un ejemplo para ver cómo queda."""
    if ANALYZER.summary:
        return {"summary": ANALYZER.summary, "ejemplo": False}
    folder = os.path.join(DATA, "sesiones")
    try:
        files = sorted(f for f in os.listdir(folder) if f.endswith(".json"))
        if files:
            with open(os.path.join(folder, files[-1]), encoding="utf-8") as f:
                return {"summary": json.load(f), "ejemplo": False}
    except OSError:
        pass
    cfg = STATE.cfg or {"full": {"w": 152, "h": 95}, "area": {"w": 60, "h": 34, "cx": 76, "cy": 47.5}}
    import random
    rnd = random.Random(7)
    cell = 1.0
    cols, rows = int(math.ceil(cfg["full"]["w"] / cell)), int(math.ceil(cfg["full"]["h"] / cell))
    a = cfg["area"]
    grid = [0] * (cols * rows)
    # Movimiento de ejemplo: saltos entre varias zonas + recorridos
    spots = [(rnd.uniform(-0.35, 0.35), rnd.uniform(-0.35, 0.35)) for _ in range(7)]
    for i in range(20000):
        sx, sy = spots[i % len(spots)] if rnd.random() < 0.7 else (rnd.uniform(-0.4, 0.4), rnd.uniform(-0.4, 0.4))
        x, y = rnd.gauss(a["cx"] + sx * a["w"], a["w"] / 18), rnd.gauss(a["cy"] + sy * a["h"], a["h"] / 18)
        c, r = int(x / cell), int(y / cell)
        if 0 <= c < cols and 0 <= r < rows:
            grid[r * cols + c] += 1
    misses = []
    for i in range(5):
        ox, oy = a["cx"] + rnd.uniform(-0.45, 0.45) * a["w"], a["cy"] + rnd.uniform(-0.45, 0.45) * a["h"]
        px, py = ox + rnd.uniform(-4, 4), oy + rnd.uniform(-4, 4)
        misses.append({"obj": [ox, oy], "pen": [px, py], "dist": round(math.dist((ox, oy), (px, py)), 2)})
    used = {"x0": a["cx"] - a["w"] * 0.4, "x1": a["cx"] + a["w"] * 0.4, "y0": a["cy"] - a["h"] * 0.4, "y1": a["cy"] + a["h"] * 0.4}
    used.update({"w": used["x1"] - used["x0"], "h": used["y1"] - used["y0"]})
    return {"ejemplo": True, "summary": {
        "title": "Artista - Canción de ejemplo [Insane]", "mods": "HD", "cellMm": cell, "cols": cols, "rows": rows,
        "grid": grid, "max": max(grid), "used": used, "usedPct": 64.0, "date": "ejemplo", "misses": misses,
        "hits": {"300": 412, "100": 23, "50": 2, "0": len(misses)},
        "map": {"stars": 6.42, "bpm": 234, "cs": 4, "ar": 9.8, "od": 9.8, "hp": 6},
        "missDistAvg": round(sum(m["dist"] for m in misses) / len(misses), 2), "samples": 6000,
        "aim": {"hits": 400, "radiusMm": 2.6, "avgMm": 1.1, "medianMm": 0.9, "biasMm": [0.35, 0.2], "spreadMm": 1.0,
                "insidePct": 91.0, "timingUsed": True,
                "points": [[round(rnd.gauss(0.13, 0.38), 3), round(rnd.gauss(0.08, 0.38), 3)] for _ in range(400)]}}}


# ---------------------------------------------------------------- HTTP
class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *a, **kw):
        super().__init__(*a, directory=BASE, **kw)

    def translate_path(self, path):
        # Tus imágenes y sesiones viven en la carpeta de datos; el overlay, junto a la app
        p = urllib.parse.unquote(path.split("?", 1)[0].split("#", 1)[0])
        if p.startswith("/imagenes/") or p.startswith("/sesiones/"):
            rel = os.path.normpath(p.lstrip("/"))
            full = os.path.normpath(os.path.join(DATA, rel))
            if full.startswith(os.path.normpath(DATA) + os.sep):
                return full
        return super().translate_path(path)

    def log_message(self, *a):
        pass

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        self.send_header("Access-Control-Allow-Origin", "*")
        super().end_headers()

    def do_GET(self):
        path = self.path.split("?", 1)[0]
        if path in ("/", "/overlay", "/overlay/"):
            self.path = "/overlay/index.html"
            return super().do_GET()
        if path in ("/personalizar", "/personalizar/"):
            self.path = "/overlay/personalizar.html"
            return super().do_GET()
        if path == "/api/settings":
            return self.send_json(STATE.settings)
        if path == "/api/ultima-sesion":
            return self.send_json(last_session_or_example())
        if path == "/api/skin":
            sk = ANALYZER.skin
            if not sk:
                return self.send_json({"skin": None})
            files = {n: {"url": "/api/skin/" + n + ".png", "hd": f["hd"]} for n, f in sk["files"].items()}
            return self.send_json({"skin": sk["name"], "colors": sk["colors"], "sliderBorder": sk["sliderBorder"],
                                   "sliderTrack": sk["sliderTrack"], "prefix": sk["prefix"], "overlap": sk["overlap"], "files": files})
        if path.startswith("/api/skin/") and path.endswith(".png"):
            sk = ANALYZER.skin
            name = urllib.parse.unquote(path[len("/api/skin/"):-4])
            f = sk and sk["files"].get(name)
            full = f and os.path.normpath(os.path.join(ANALYZER.skin_dir, f["path"]))
            if not full or not full.startswith(os.path.normpath(ANALYZER.skin_dir)) or not os.path.isfile(full):
                return self.send_json({"error": "No está en la skin"}, 404)
            with open(full, "rb") as fh:
                body = fh.read()
            self.send_response(200)
            self.send_header("Content-Type", "image/png")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-cache")
            self.end_headers()
            self.wfile.write(body)
            return
        if path == "/api/fondo-actual":
            bg = ANALYZER.background_path()
            if not bg or not os.path.isfile(bg):
                return self.send_json({"error": "Sin fondo"}, 404)
            ext = os.path.splitext(bg)[1].lower()
            ctype = {".png": "image/png", ".gif": "image/gif", ".webp": "image/webp"}.get(ext, "image/jpeg")
            with open(bg, "rb") as f:
                body = f.read()
            self.send_response(200)
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if path == "/api/tosu":
            return self.send_json({"conectado": ANALYZER.connected, "estado": ANALYZER.game_state,
                                   "grabando": ANALYZER.recording is not None, "hayResumen": ANALYZER.summary is not None})
        if path == "/api/imagenes":
            os.makedirs(IMG_DIR, exist_ok=True)
            files = sorted(f for f in os.listdir(IMG_DIR) if os.path.splitext(f)[1].lower() in IMG_EXT)
            return self.send_json(["imagenes/" + f for f in files])
        if path == "/api/perfiles":
            os.makedirs(PROFILES_DIR, exist_ok=True)
            return self.send_json(sorted(f[:-5] for f in os.listdir(PROFILES_DIR) if f.endswith(".json")))
        if path == "/events":
            return self.events()
        if path == "/state":
            body = json.dumps(STATE.config_payload()).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(body)
            return
        is_bg = path.startswith("/sesiones/") and os.path.splitext(path)[1].lower() in IMG_EXT
        if not (path.startswith("/overlay/") or path.startswith("/imagenes/") or is_bg):
            self.send_error(404)
            return
        return super().do_GET()

    # ---------------------------------------------------------- API de personalización
    def send_json(self, data, code=200):
        body = json.dumps(data, ensure_ascii=False).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def read_body(self):
        n = int(self.headers.get("Content-Length") or 0)
        if n > MAX_UPLOAD:
            raise ValueError("El archivo es demasiado grande (máximo 15 MB)")
        return self.rfile.read(n)

    def do_POST(self):
        # Solo la página de personalización manda este encabezado; bloquea pedidos de otras webs.
        if self.headers.get("X-Tablet-Tracker") != "1":
            return self.send_json({"error": "Pedido no permitido"}, 403)
        from urllib.parse import urlparse, parse_qs
        u = urlparse(self.path)
        q = {k: v[0] for k, v in parse_qs(u.query).items()}
        try:
            if u.path == "/api/settings":
                data = json.loads(self.read_body() or b"{}")
                cur = dict(STATE.settings)
                if "style" in data and isinstance(data["style"], dict):
                    cur["style"] = data["style"]
                if "driverConfig" in data:
                    cur["driverConfig"] = str(data["driverConfig"])
                if data.get("driver") in ("auto", "hawku", "otd"):
                    cur["driver"] = data["driver"]
                if "tosuActivado" in data:
                    cur["tosuActivado"] = bool(data["tosuActivado"])
                if "otdSettings" in data:
                    cur["otdSettings"] = str(data["otdSettings"])
                if "fps" in data:
                    cur["fps"] = max(10, min(240, int(data["fps"])))
                save_settings(cur)
                STATE.apply_settings(cur)
                return self.send_json({"ok": True})
            if u.path == "/api/detectar":
                path, how = detect_driver_config(scan=True)
                if not path:
                    return self.send_json({"error": "No encontré el driver. Ábrelo y prueba de nuevo, o usa Examinar."}, 404)
                return self.send_json({"ok": True, "ruta": path, "como": how})
            if u.path == "/api/examinar":
                path = browse_for_config()
                if not path:
                    return self.send_json({"ok": False})
                return self.send_json({"ok": True, "ruta": path})
            if u.path == "/api/imagenes":
                name = safe_name(q.get("nombre"), IMG_EXT)
                if not name:
                    return self.send_json({"error": "Usa una imagen PNG, JPG, GIF o WEBP"}, 400)
                data = self.read_body()
                os.makedirs(IMG_DIR, exist_ok=True)
                with open(os.path.join(IMG_DIR, name), "wb") as f:
                    f.write(data)
                return self.send_json({"ok": True, "ruta": "imagenes/" + name})
            if u.path in ("/api/perfiles/guardar", "/api/perfiles/cargar", "/api/perfiles/borrar"):
                name = safe_name((q.get("nombre") or "") + ".json", {".json"})
                if not name:
                    return self.send_json({"error": "Nombre de perfil no válido"}, 400)
                os.makedirs(PROFILES_DIR, exist_ok=True)
                fp = os.path.join(PROFILES_DIR, name)
                if u.path.endswith("guardar"):
                    with open(fp, "w", encoding="utf-8") as f:
                        json.dump(STATE.settings.get("style", {}), f, ensure_ascii=False, indent=2)
                    return self.send_json({"ok": True})
                if not os.path.isfile(fp):
                    return self.send_json({"error": "Ese perfil no existe"}, 404)
                if u.path.endswith("borrar"):
                    os.remove(fp)
                    return self.send_json({"ok": True})
                with open(fp, encoding="utf-8") as f:
                    style = json.load(f)
                cur = dict(STATE.settings)
                cur["style"] = style
                save_settings(cur)
                STATE.apply_settings(cur)
                return self.send_json({"ok": True, "style": style})
        except Exception as e:
            return self.send_json({"error": str(e)}, 400)
        return self.send_json({"error": "No encontrado"}, 404)

    def events(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        # Al menos 120 envíos por segundo: el lápiz llega con menos de 10 ms de retraso
        fps = max(120, min(240, int(STATE.settings.get("fps", 120))))
        last_version, last_pen, last_send, last_an = -1, None, 0.0, -1
        last_notes, last_clock, last_hits = -1, 0.0, -1
        try:
            while True:
                if STATE.version != last_version:
                    last_version = STATE.version
                    self.wfile.write(f"data: {json.dumps(STATE.config_payload())}\n\n".encode())
                if ANALYZER.version != last_an:
                    last_an = ANALYZER.version
                    self.wfile.write(f"data: {json.dumps(ANALYZER.payload())}\n\n".encode())
                # Notas del mapa (una vez por partida) y el reloj de la canción (5 veces por segundo)
                if ANALYZER.notes_version != last_notes:
                    last_notes = ANALYZER.notes_version
                    self.wfile.write(f"data: {json.dumps(ANALYZER.notes_payload())}\n\n".encode())
                if ANALYZER.hits_version != last_hits:
                    last_hits = ANALYZER.hits_version
                    hp = ANALYZER.hits_payload()
                    if hp:
                        self.wfile.write(f"data: {json.dumps(hp)}\n\n".encode())
                if time.time() - last_clock > 0.2:
                    last_clock = time.time()
                    ck = ANALYZER.clock_payload()
                    if ck:
                        self.wfile.write(f"data: {json.dumps(ck)}\n\n".encode())
                pen = STATE.pen_payload()
                now = time.time()
                if pen and (pen != last_pen or now - last_send > 1.0):
                    self.wfile.write(f"data: {json.dumps(pen)}\n\n".encode())
                    last_pen, last_send = pen, now
                self.wfile.flush()
                time.sleep(1.0 / fps)
        except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError, OSError):
            pass


class Server(ThreadingHTTPServer):
    """Sin SO_REUSEADDR: en Windows ese flag deja que un segundo mimic use el mismo puerto."""
    allow_reuse_address = False

    def server_bind(self):
        if hasattr(socket, "SO_EXCLUSIVEADDRUSE"):  # solo Windows
            self.socket.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        super().server_bind()


def start(quiet=False):
    """Arranca todo en segundo plano y devuelve el servidor (lo usa la app de bandeja)."""
    port = int(STATE.settings.get("port", 7373))
    srv = Server(("127.0.0.1", port), Handler)   # OSError si el puerto está ocupado (otro mimic abierto)
    for target in (STATE.watch, STATE.plugin.run, ANALYZER.run, ANALYZER.sample_loop, ANALYZER.live_loop):
        threading.Thread(target=target, daemon=True).start()
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv


def main():
    port = int(STATE.settings.get("port", 7373))
    threading.Thread(target=STATE.watch, daemon=True).start()
    threading.Thread(target=STATE.plugin.run, daemon=True).start()
    threading.Thread(target=ANALYZER.run, daemon=True).start()
    threading.Thread(target=ANALYZER.sample_loop, daemon=True).start()
    threading.Thread(target=ANALYZER.live_loop, daemon=True).start()
    try:
        srv = Server(("127.0.0.1", port), Handler)
    except OSError:
        print(f"El puerto {port} está ocupado: seguramente mimic ya está abierto en otra ventana.")
        return
    print(f"mimic {'(DEMO) ' if DEMO else ''}listo.")
    print(f"  Overlay para OBS (Fuente de navegador): http://127.0.0.1:{port}/")
    print(f"  Personalizar: http://127.0.0.1:{port}/personalizar")
    print("  Ctrl+C para salir.")
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
