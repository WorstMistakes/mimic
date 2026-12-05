"""
mimic - app de bandeja de Windows.

Arranca el servidor (server.py) en segundo plano y deja un ícono junto al reloj con:
estado del driver y de tosu, Personalizar, copiar la URL para OBS, carpeta de sesiones,
iniciar con Windows y salir.

Uso:  python mimic.py           (necesita: pip install pystray pillow)
      mimic.exe                 (versión empaquetada, ya trae todo)
      mimic.exe --sin-bandeja   (solo el servidor, sin ícono: lo usa el plugin de OBS)
"""
import os
import subprocess
import sys
import threading
import time
import webbrowser

import paths

# Sin consola (exe con ventana oculta): lo que se imprimiría va a un archivo de registro
if paths.FROZEN or sys.stdout is None:
    try:
        log = open(os.path.join(paths.DATA, "mimic.log"), "w", encoding="utf-8", buffering=1)
        sys.stdout = sys.stderr = log
    except OSError:
        pass

import server  # noqa: E402

APP = "mimic"
PINK, CYAN, INK, GREY = (255, 95, 162), (69, 225, 210), (18, 16, 26), (110, 104, 130)
CREATE_NO_WINDOW = 0x08000000


def lang():
    """Idioma de la bandeja: el elegido en Personalizar, o el de Windows si está en automático."""
    v = (server.STATE.settings.get("style") or {}).get("idioma", "auto")
    if v in ("es", "en"):
        return v
    try:
        import ctypes
        import locale
        code = locale.windows_locale.get(ctypes.windll.kernel32.GetUserDefaultUILanguage(), "")
    except Exception:  # noqa: BLE001
        import locale
        code = (locale.getlocale()[0] or "")
    return "es" if code.lower().startswith("es") else "en"


def T(es, en):
    return es if lang() == "es" else en


def port():
    return int(server.STATE.settings.get("port", 7373))


def url(path=""):
    return f"http://127.0.0.1:{port()}/{path}"


# ---------------------------------------------------------------- estado
def driver_text():
    cfg = server.STATE.cfg
    if not cfg:
        return T("Driver: no detectado", "Driver: not found")
    if cfg.get("driver") == "otd":
        return "Driver: OpenTabletDriver" + ("" if server.STATE.plugin.active() else T(" (sin plugin)", " (no plugin)"))
    return "Driver: TabletDriver (hawku)"


def tosu_text():
    if not server.STATE.settings.get("tosuActivado", True):
        return T("tosu: desactivado", "tosu: off")
    return T("tosu: conectado", "tosu: connected") if server.ANALYZER.connected else T("tosu: no está abierto", "tosu: not open")


def map_text():
    live = server.ANALYZER.live or {}
    t = live.get("title")
    if not t:
        return T("Mapa: —", "Map: —")
    return T("Mapa: ", "Map: ") + (t if len(t) <= 48 else t[:47] + "…")


def all_ok():
    tosu_ok = server.ANALYZER.connected or not server.STATE.settings.get("tosuActivado", True)
    return bool(server.STATE.cfg) and tosu_ok


# ---------------------------------------------------------------- ícono
def make_icon(ok=True, size=64):
    """El ícono de mimic: tableta con el punto del lápiz. Rosa si todo anda, gris si falta algo."""
    from PIL import Image, ImageDraw
    s = 4  # se dibuja grande y se achica: bordes suaves
    W = size * s
    img = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([0, 0, W - 1, W - 1], radius=int(W * 0.24), fill=PINK if ok else GREY)
    m, t = int(W * 0.14), int(W * 0.085)
    d.rounded_rectangle([m, int(W * 0.24), W - m, W - int(W * 0.24)], radius=int(W * 0.12), outline=INK, width=t)
    r = int(W * 0.1)
    cx, cy = int(W * 0.56), int(W * 0.47)
    d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=INK)
    return img.resize((size, size), Image.LANCZOS)


# ---------------------------------------------------------------- acciones
def _app_browser():
    """Edge (viene con Windows) o Chrome, para abrir Personalizar como ventana propia."""
    env = os.environ.get
    for base in (env("ProgramFiles(x86)"), env("ProgramFiles"), env("LOCALAPPDATA")):
        if not base:
            continue
        for rel in (r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe"):
            exe = os.path.join(base, rel)
            if os.path.isfile(exe):
                return exe
    return None


def open_customize(*_):
    """Abre Personalizar en una ventana de mimic (sin pestañas ni barra de direcciones)."""
    u = url("personalizar")
    exe = _app_browser() if sys.platform == "win32" else None
    if exe:
        try:
            # Perfil propio: la ventana no se mezcla con el navegador del usuario y recuerda su tamaño
            perfil = os.path.join(paths.DATA, "ventana")
            subprocess.Popen([exe, f"--app={u}", f"--user-data-dir={perfil}", "--window-size=1440,900",
                              "--no-first-run", "--no-default-browser-check", "--disable-sync"],
                             creationflags=CREATE_NO_WINDOW)
            return
        except Exception as e:  # noqa: BLE001
            print("[bandeja] no pude abrir la ventana, uso el navegador:", e)
    webbrowser.open(u)


def copy_obs_url(icon, *_):
    u = url()
    try:
        subprocess.run(["powershell", "-NoProfile", "-Command", f"Set-Clipboard -Value '{u}'"],
                       creationflags=CREATE_NO_WINDOW, timeout=10)
        icon.notify(T(f"Pegala en OBS: Fuente de navegador › URL\n{u}", f"Paste it in OBS: Browser Source › URL\n{u}"),
                   T("URL copiada", "URL copied"))
    except Exception as e:  # noqa: BLE001
        print("[bandeja] no pude copiar:", e)


def open_sessions(*_):
    folder = os.path.join(paths.DATA, "sesiones")
    os.makedirs(folder, exist_ok=True)
    os.startfile(folder)  # noqa: S606 (solo Windows)


# Iniciar con Windows: una entrada en HKCU\...\Run (solo la app empaquetada)
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"


def autostart_enabled(*_):
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as k:
            winreg.QueryValueEx(k, APP)
            return True
    except OSError:
        return False


def toggle_autostart(*_):
    import winreg
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY, 0, winreg.KEY_SET_VALUE) as k:
        if autostart_enabled():
            winreg.DeleteValue(k, APP)
        else:
            winreg.SetValueEx(k, APP, 0, winreg.REG_SZ, f'"{sys.executable}"')


# ---------------------------------------------------------------- main
def run_tray():
    import pystray
    from pystray import Menu, MenuItem as Item

    menu = Menu(
        Item(lambda _: driver_text(), None, enabled=False),
        Item(lambda _: tosu_text(), None, enabled=False),
        Item(lambda _: map_text(), None, enabled=False),
        Menu.SEPARATOR,
        Item(lambda _: T("Personalizar…", "Customize…"), open_customize, default=True),
        Item(lambda _: T("Copiar URL para OBS", "Copy URL for OBS"), copy_obs_url),
        Item(lambda _: T("Abrir carpeta de sesiones", "Open sessions folder"), open_sessions),
        Menu.SEPARATOR,
        Item(lambda _: T("Iniciar con Windows", "Start with Windows"), toggle_autostart, checked=autostart_enabled, visible=paths.FROZEN),
        Item(lambda _: T("Salir", "Quit"), lambda icon, _: icon.stop()),
    )
    icons = {True: make_icon(True), False: make_icon(False)}
    icon = pystray.Icon(APP, icons[False], APP, menu)

    def refresh():
        last = None
        while True:
            ok = all_ok()
            if ok != last:
                icon.icon = icons[ok]
                last = ok
            icon.title = f"{APP} · {driver_text()[8:]} · {tosu_text()}"[:127]
            try:
                icon.update_menu()
            except Exception:  # noqa: BLE001
                pass
            time.sleep(2)

    def setup(ic):
        ic.visible = True
        threading.Thread(target=refresh, daemon=True).start()
        if not os.path.isfile(os.path.join(paths.DATA, ".bienvenida")):
            open(os.path.join(paths.DATA, ".bienvenida"), "w").close()
            open_customize()
            ic.notify(T("Está junto al reloj. Clic derecho para el menú; doble clic abre Personalizar.",
                        "It's next to the clock. Right-click for the menu; double-click opens Customize."),
                      T("mimic está corriendo", "mimic is running"))

    icon.run(setup=setup)


def main():
    try:
        server.start()
    except OSError:
        # Ya hay un mimic abierto (o algo usa el puerto): abrimos Personalizar y listo
        open_customize()
        return
    print(f"mimic listo en {url()}  (datos en {paths.DATA})")
    if "--sin-bandeja" in sys.argv:
        while True:
            time.sleep(3600)
    run_tray()


if __name__ == "__main__":
    main()
