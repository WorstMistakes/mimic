"""
mimic - análisis de partidas con tosu.

Se conecta al websocket de tosu (ws://127.0.0.1:24050/websocket/v2), detecta cuándo juegas
y cuándo llegas a la pantalla de resultados, y combina eso con la posición del lápiz:
  - mapa de calor del uso de la tableta durante la canción
  - dónde estaba el lápiz en cada miss y dónde estaba el círculo (en mm de tu tableta)
Solo usa la biblioteca estándar de Python.
"""
import base64
import bisect
import collections
import datetime
import json
import math
import os
import shutil
import socket
import struct
import threading
import time

STATE_PLAY = 2
STATE_RESULTS = 7

CELL_MM = 1.0          # tamaño de cada celda del mapa de calor (mm)
SAMPLE_HZ = 120        # muestras del lápiz por segundo durante la partida


# ---------------------------------------------------------------- websocket mínimo
class MiniWebSocket:
    """Cliente websocket muy simple (solo texto), suficiente para tosu en localhost."""

    def __init__(self, host, port, path):
        self.sock = socket.create_connection((host, port), timeout=5)
        key = base64.b64encode(os.urandom(16)).decode()
        req = (f"GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\n"
               f"Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n")
        self.sock.sendall(req.encode())
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = self.sock.recv(1024)
            if not chunk:
                raise ConnectionError("tosu cerró la conexión")
            head += chunk
        status = head.split(b"\r\n", 1)[0]
        if b" 101 " not in status + b" ":
            raise ConnectionError(f"tosu respondió {status.decode(errors='replace')}")
        self.buf = head.split(b"\r\n\r\n", 1)[1]
        self.sock.settimeout(10)

    def _read(self, n):
        while len(self.buf) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise ConnectionError("conexión cerrada")
            self.buf += chunk
        out, self.buf = self.buf[:n], self.buf[n:]
        return out

    def _send(self, opcode, payload=b""):
        mask = os.urandom(4)
        n = len(payload)
        if n < 126:
            hdr = struct.pack("!BB", 0x80 | opcode, 0x80 | n)
        elif n < 65536:
            hdr = struct.pack("!BBH", 0x80 | opcode, 0x80 | 126, n)
        else:
            hdr = struct.pack("!BBQ", 0x80 | opcode, 0x80 | 127, n)
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        self.sock.sendall(hdr + mask + masked)

    def recv_text(self):
        parts = []
        while True:
            b0, b1 = self._read(2)
            fin, opcode = b0 & 0x80, b0 & 0x0F
            n = b1 & 0x7F
            if n == 126:
                n = struct.unpack("!H", self._read(2))[0]
            elif n == 127:
                n = struct.unpack("!Q", self._read(8))[0]
            mask = self._read(4) if b1 & 0x80 else None
            data = self._read(n)
            if mask:
                data = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
            if opcode == 0x8:
                raise ConnectionError("tosu cerró el websocket")
            if opcode == 0x9:
                self._send(0xA, data)
                continue
            if opcode in (0x1, 0x0):
                parts.append(data)
                if fin:
                    return b"".join(parts).decode("utf-8", errors="replace")

    def close(self):
        try:
            self.sock.close()
        except OSError:
            pass


# ---------------------------------------------------------------- mapa (.osu)
def parse_osu(path):
    """Devuelve (objetos, CS): objetos = [(tiempo_ms, x, y, tipo)] en píxeles osu! (512x384)."""
    objs = []
    cs = 4.0
    section = None
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            line = line.strip()
            if line.startswith("[") and line.endswith("]"):
                section = line
                continue
            if section == "[Difficulty]" and line.startswith("CircleSize:"):
                try:
                    cs = float(line.split(":", 1)[1])
                except ValueError:
                    pass
            if section != "[HitObjects]" or not line:
                continue
            p = line.split(",")
            try:
                x, y, t, typ = float(p[0]), float(p[1]), int(float(p[2])), int(p[3])
            except (ValueError, IndexError):
                continue
            kind = "spinner" if typ & 8 else ("slider" if typ & 2 else "circle")
            objs.append((t, x, y, kind))
    objs.sort(key=lambda o: o[0])
    return objs, cs


def _bezier(pts, steps=16):
    out = []
    for i in range(steps + 1):
        t, q = i / steps, [list(p) for p in pts]
        for k in range(len(q) - 1, 0, -1):
            for j in range(k):
                q[j] = [q[j][0] + (q[j + 1][0] - q[j][0]) * t, q[j][1] + (q[j + 1][1] - q[j][1]) * t]
        out.append(q[0])
    return out


def _arc(a, b, c, steps=24):
    """Arco de círculo que pasa por a, b, c (sliders 'P' de osu!)."""
    d = 2 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]))
    if abs(d) < 1e-6:
        return [a, c]
    sq = lambda p: p[0] ** 2 + p[1] ** 2
    ux = (sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d
    uy = (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d
    r = math.hypot(a[0] - ux, a[1] - uy)
    t0, t1, tm = (math.atan2(p[1] - uy, p[0] - ux) for p in (a, c, b))
    # Sentido del arco: el que pasa por b
    def between(x, s, e):
        x, e = (x - s) % (2 * math.pi), (e - s) % (2 * math.pi)
        return x <= e
    if between(tm, t0, t1):
        sweep = (t1 - t0) % (2 * math.pi)
    else:
        sweep = -((t0 - t1) % (2 * math.pi))
    return [[ux + r * math.cos(t0 + sweep * i / steps), uy + r * math.sin(t0 + sweep * i / steps)] for i in range(steps + 1)]


def _truncate(path, length):
    """Corta (o alarga) el camino a la longitud del slider."""
    if not length or len(path) < 2:
        return path
    out, acc = [path[0]], 0.0
    for p, q in zip(path, path[1:]):
        seg = math.dist(p, q)
        if acc + seg >= length:
            f = (length - acc) / seg if seg else 0
            out.append([p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f])
            return out
        acc += seg
        out.append(q)
    return out


def parse_notes(path, mods=""):
    """Notas para dibujar en vivo: círculos, sliders (con su camino y duración) y spinners, más el AR."""
    diff, timing, objs, section = {}, [], [], None
    with open(path, encoding="utf-8-sig", errors="replace") as f:
        for line in f:
            line = line.strip()
            if line.startswith("[") and line.endswith("]"):
                section = line
                continue
            if not line or line.startswith("//"):
                continue
            if section == "[Difficulty]" and ":" in line:
                k, v = line.split(":", 1)
                try:
                    diff[k.strip()] = float(v)
                except ValueError:
                    pass
            elif section == "[TimingPoints]":
                p = line.split(",")
                try:
                    timing.append((float(p[0]), float(p[1]), (p[6].strip() != "0") if len(p) > 6 else True))
                except (ValueError, IndexError):
                    pass
            elif section == "[HitObjects]":
                objs.append(line.split(","))
    timing.sort(key=lambda x: x[0])
    sm = diff.get("SliderMultiplier", 1.4)
    ar = diff.get("ApproachRate", diff.get("OverallDifficulty", 5))
    if "HR" in mods:
        ar = min(10.0, ar * 1.4)
    if "EZ" in mods:
        ar *= 0.5
    preempt = 1200 + 600 * (5 - ar) / 5 if ar < 5 else 1200 - 750 * (ar - 5) / 5
    fade = 800 + 400 * (5 - ar) / 5 if ar < 5 else 800 - 500 * (ar - 5) / 5

    def beat_at(t):
        bl, sv = 500.0, 1.0
        for tt, b, unin in timing:
            if tt > t + 1:
                break
            if unin and b > 0:
                bl, sv = b, 1.0
            elif not unin and b < 0:
                sv = max(0.1, min(10.0, -100.0 / b))
        return bl, sv

    notes = []
    combo_num, combo_idx, force_new = 0, -1, True
    for p in objs:
        try:
            x, y, t, typ = float(p[0]), float(p[1]), int(float(p[2])), int(p[3])
        except (ValueError, IndexError):
            continue
        # Número de combo y color (bit 4 = combo nuevo, bits 4-6 = colores a saltear)
        if typ & 4 or force_new:
            combo_idx += 1 + ((typ >> 4) & 7)
            combo_num = 0
        combo_num += 1
        force_new = bool(typ & 8)   # después de un spinner empieza combo nuevo
        before = len(notes)
        if typ & 8:
            try:
                end = int(float(p[5]))
            except (ValueError, IndexError):
                end = t
            notes.append({"t": t, "k": "sp", "end": end, "x": x, "y": y})
        elif typ & 2 and len(p) > 7:
            try:
                kind, *pts = p[5].split("|")
                ctrl = [[x, y]] + [[float(a), float(b)] for a, b in (q.split(":") for q in pts)]
                slides, length = int(p[6]), float(p[7])
            except (ValueError, IndexError):
                notes.append({"t": t, "k": "c", "x": x, "y": y})
                continue
            if kind == "P" and len(ctrl) == 3:
                path = _arc(*ctrl)
            elif kind == "B":
                path, seg = [], [ctrl[0]]
                for q in ctrl[1:]:
                    if q == seg[-1]:           # punto repetido = empieza otra curva
                        path += _bezier(seg); seg = [q]
                    else:
                        seg.append(q)
                path += _bezier(seg)
            else:                                # L, C (aprox. en línea) o P raro
                path = ctrl
            path = _truncate(path, length)
            bl, sv = beat_at(t)
            dur = length / (sm * 100.0 * sv) * bl * slides
            notes.append({"t": t, "k": "s", "x": x, "y": y, "end": int(t + dur), "slides": slides, "path": path})
        else:
            notes.append({"t": t, "k": "c", "x": x, "y": y})
        if len(notes) > before:
            notes[-1]["n"], notes[-1]["ci"] = combo_num, max(0, combo_idx)
    notes.sort(key=lambda n: n["t"])
    return notes, preempt, fade


SKIN_FILES = ["hitcircle", "hitcircleoverlay", "approachcircle", "sliderb0", "sliderb", "sliderfollowcircle",
              "reversearrow", "sliderstartcircle", "sliderstartcircleoverlay", "spinner-approachcircle"]


def read_skin(folder):
    """Lee skin.ini (colores de combo, del slider, prefijo y solapamiento de los números) y qué imágenes tiene."""
    info = {"name": os.path.basename(folder.rstrip("\\/")), "colors": [], "sliderBorder": None, "sliderTrack": None,
            "prefix": "default", "overlap": -2, "files": {}}
    ini = None
    for f in os.listdir(folder):
        if f.lower() == "skin.ini":
            ini = os.path.join(folder, f)
    combos = {}
    if ini:
        section = None
        with open(ini, encoding="utf-8-sig", errors="replace") as fh:
            for line in fh:
                line = line.split("//")[0].strip()
                if line.startswith("["):
                    section = line.lower(); continue
                if ":" not in line:
                    continue
                k, v = [x.strip() for x in line.split(":", 1)]
                kl = k.lower()
                rgb = lambda: [int(c) for c in v.replace(" ", "").split(",")[:3]]
                try:
                    if section == "[colours]" and kl.startswith("combo") and kl[5:].isdigit():
                        combos[int(kl[5:])] = rgb()
                    elif section == "[colours]" and kl == "sliderborder":
                        info["sliderBorder"] = rgb()
                    elif section == "[colours]" and kl == "slidertrackoverride":
                        info["sliderTrack"] = rgb()
                    elif section == "[fonts]" and kl == "hitcircleprefix":
                        info["prefix"] = v.replace("\\", "/")
                    elif section == "[fonts]" and kl == "hitcircleoverlap":
                        info["overlap"] = int(v)
                except ValueError:
                    pass
    info["colors"] = [combos[k] for k in sorted(combos)] or [[255, 192, 0], [0, 202, 0], [18, 124, 255], [242, 24, 57]]
    names = SKIN_FILES + [f"{info['prefix']}-{i}" for i in range(10)]
    lower = {}
    for root, _dirs, files in os.walk(folder):
        if root.count(os.sep) - folder.count(os.sep) > 2:
            continue
        for f in files:
            rel = os.path.relpath(os.path.join(root, f), folder).replace("\\", "/")
            lower[rel.lower()] = rel
    for n in names:
        for cand in (n + "@2x.png", n + ".png"):
            if cand.lower() in lower:
                info["files"][n] = {"path": lower[cand.lower()], "hd": "@2x" in cand}
                break
    return info


def find_background(osu_path):
    """Imagen de fondo del mapa: la primera línea de imagen en [Events] del .osu (0,0,"archivo.jpg",...)."""
    try:
        with open(osu_path, encoding="utf-8-sig", errors="replace") as f:
            section = None
            for line in f:
                line = line.strip()
                if line.startswith("["):
                    if section == "[Events]":
                        break
                    section = line
                    continue
                if section == "[Events]" and line.startswith("0,0,"):
                    parts = line.split(",")
                    if len(parts) >= 3:
                        name = parts[2].strip().strip('"')
                        full = os.path.join(os.path.dirname(osu_path), name)
                        if os.path.isfile(full):
                            return full
    except OSError:
        pass
    return None


def map_info(d):
    """Estrellas, BPM y CS/AR/OD/HP del mapa (con mods) según tosu v2: beatmap.stats."""
    st = ((d.get("beatmap") or {}).get("stats")) or {}
    num = lambda v: float(v) if isinstance(v, (int, float)) else None
    def attr(k):
        a = st.get(k) or {}
        v = num(a.get("converted"))
        return round(v if v else (num(a.get("original")) or 0), 1) or None
    stars = st.get("stars") or {}
    bpm = st.get("bpm") or {}
    info = {"stars": num(stars.get("total")), "bpm": num(bpm.get("common")),
            "bpmMin": num(bpm.get("min")), "bpmMax": num(bpm.get("max")),
            "cs": attr("cs"), "ar": attr("ar"), "od": attr("od"), "hp": attr("hp")}
    if info["stars"]:
        info["stars"] = round(info["stars"], 2)
    return {k: v for k, v in info.items() if v}


def circle_radius_osu(cs, mods):
    """Radio del círculo en píxeles osu! según CS (HR x1.3 hasta 10, EZ x0.5)."""
    if "HR" in mods:
        cs = min(10.0, cs * 1.3)
    if "EZ" in mods:
        cs *= 0.5
    return 54.4 - 4.48 * cs


def playfield_to_screen(ox, oy, width, height, hard_rock=False):
    """osu! stable: el campo de juego 512x384 ocupa el 80% del alto, centrado y 8 px osu! más abajo."""
    if hard_rock:
        oy = 384 - oy
    scale = height / 480.0
    x0 = (width - 512 * scale) / 2
    y0 = (height - 384 * scale) / 2 + 8 * scale
    return x0 + ox * scale, y0 + oy * scale


# ---------------------------------------------------------------- análisis
class Analyzer:
    """Escucha tosu, graba la partida y arma el resumen para la pantalla de resultados."""

    def __init__(self, state, screen_to_tablet_raw, primary_offset):
        self.state = state                      # State del servidor (cfg y pen_payload)
        self.to_tablet = screen_to_tablet_raw   # (cfg, sx, sy) -> (x_mm, y_mm)
        self.primary_offset = primary_offset    # () -> (dx, dy) del monitor principal en el escritorio virtual
        self.lock = threading.Lock()
        self.connected = False
        self.game_state = None
        self.last = None                         # último mensaje de tosu
        self.clock = None                        # (ms de canción, momento local, rate)
        self.recording = None
        self.summary = None                      # resumen que se muestra en resultados
        self.show = False
        self.notes = None         # notas del mapa en mm de la tableta (para dibujarlas en vivo)
        self.notes_version = 0
        self.hits_version = 0
        self.skin_dir, self.skin = None, None
        self.live = None          # datos en vivo mientras juegas (se recalculan cada segundo)
        self.show_failed = False
        self.show_until = 0.0                    # resumen temporal al salir de la canción
        self.version = 0
        self._map_cache = (None, ([], 4.0))
        self._clock_off = None

    # ---------- reloj de la canción
    def song_ms(self, now=None):
        c = self.clock
        if not c:
            return None
        ms, t, rate, paused = c
        if paused:
            return ms
        return ms + ((now or time.time()) - t) * 1000.0 * rate

    # ---------- conexión
    def run(self):
        while True:
            settings = self.state.settings
            if not settings.get("tosuActivado", True):
                time.sleep(2)
                continue
            host, _, port = (settings.get("tosu") or "127.0.0.1:24050").partition(":")
            try:
                ws = MiniWebSocket(host, int(port or 24050), "/websocket/v2")
            except (OSError, ConnectionError, ValueError):
                self._set_connected(False)
                time.sleep(3)
                continue
            self._set_connected(True)
            print("[tosu] conectado")
            try:
                while True:
                    self.on_message(json.loads(ws.recv_text()))
            except (OSError, ConnectionError, ValueError) as e:
                print("[tosu] desconectado:", e)
            finally:
                ws.close()
                self._set_connected(False)
                time.sleep(2)

    def _set_connected(self, v):
        if v != self.connected:
            self.connected = v
            self.version += 1

    # ---------- mensajes de tosu
    def on_message(self, d):
        now = time.time()
        st = (d.get("state") or {}).get("number")
        bm = d.get("beatmap") or {}
        play = d.get("play") or {}
        live = ((bm.get("time") or {}).get("live"))
        rate = ((play.get("mods") or {}).get("rate")) or 1.0
        paused = bool((d.get("game") or {}).get("paused"))
        if live is not None:
            # tosu manda el tiempo cada ~150 ms con algo de retraso variable: se suaviza el desfase
            inst = float(live) - now * 1000.0 * float(rate)
            off = self._clock_off
            if paused or off is None or abs(inst - off) > 120 or (self.clock and self.clock[2] != float(rate)):
                off = inst
            else:
                off = off * 0.85 + inst * 0.15
            self._clock_off = off
            self.clock = (now * 1000.0 * float(rate) + off, now, float(rate), paused)
        self.last = d
        prev = self.game_state
        self.game_state = st
        # Carpeta de la skin que estás usando (para dibujar las notas con tus imágenes)
        fo = d.get("folders") or {}
        sk = fo.get("skin") or ""
        if sk and not os.path.isabs(sk) and fo.get("game"):
            sk = os.path.join(fo["game"], "Skins", sk)
        if sk != self.skin_dir and (not sk or os.path.isdir(sk)):
            self.skin_dir = sk
            try:
                self.skin = read_skin(sk) if sk else None
            except OSError as e:
                print("[tosu] no pude leer la skin:", e); self.skin = None
            if self.skin:
                print(f"[tosu] skin: {self.skin['name']} ({len(self.skin['files'])} imágenes)")
            self.version += 1
        # Para mostrar el overlay solo al jugar: si está jugando y si osu! está en pantalla completa
        res = ((d.get("settings") or {}).get("resolution")) or {}
        vis = (st == STATE_PLAY, bool(res.get("fullscreen", False)))
        if vis != getattr(self, "_vis", None):
            self._vis = vis
            self.version += 1

        settings = self.state.settings.get("style", {})
        if st == STATE_PLAY:
            hits = play.get("hits") or {}
            if play.get("failed"):
                # Pantalla de "fallaste": se arma el resumen y se muestra hasta reintentar o salir
                if self.recording is not None:
                    self.check_misses(hits)
                    self.finish_recording("fallada")
                self.show_failed = bool(settings.get("resumenAlFallar", True))
            else:
                if self.show_failed:
                    self.show_failed = False
                    self.recording = None
                if self.recording is None or self._restarted(hits, live):
                    self.start_recording(d)
                nh = {k: int(hits.get(k, 0) or 0) for k in ("300", "100", "50", "0")}
                if nh != self.recording.get("lastHitsN"):
                    # Los hits se mandan al instante (cada mensaje de tosu), no esperan al recálculo de cada medio segundo
                    self.recording["lastHitsN"] = nh
                    self.hits_version += 1
                self.recording["lastHits"] = hits
                self.recording["hitErrors"] = play.get("hitErrorArray") or self.recording["hitErrors"]
                self.check_misses(hits)
        else:
            self.show_failed = False
            if prev == STATE_PLAY and self.recording is not None:
                if st == STATE_RESULTS:
                    self.finish_recording("completada")
                else:
                    self.finish_recording("abandonada")
                    secs = float(settings.get("segundosResumenAlSalir", 10) or 0)
                    if secs > 0 and self.summary is not None:
                        self.show_until = now + secs

        show = self.summary is not None and (st == STATE_RESULTS or self.show_failed or now < self.show_until)
        if st == STATE_PLAY and not self.show_failed:
            show = False
        if show != self.show:
            self.show = show
            self.version += 1

    def _restarted(self, hits, live):
        r = self.recording
        judged = sum(int(hits.get(k, 0) or 0) for k in ("300", "100", "50", "0"))
        # Reintento (Ctrl+R): los hits vuelven a 0 o el tiempo salta hacia atrás
        if judged < r["judged"]:
            return True
        if live is not None and r.get("lastLive") is not None and live + 2000 < r["lastLive"]:
            return True
        r["lastLive"] = live
        return False

    # ---------- grabación
    def start_recording(self, d):
        bm, play = d.get("beatmap") or {}, d.get("play") or {}
        # tosu da la ruta del .osu relativa a la carpeta Songs
        path = (d.get("directPath") or {}).get("beatmapFile") or ""
        songs = (d.get("folders") or {}).get("songs") or ""
        if path and not os.path.isfile(path) and songs:
            path = os.path.join(songs, path)
        if not os.path.isfile(path):
            print(f"[tosu] no encontré el .osu del mapa: {path!r} (sin diana ni posición de los círculos)")
        objs = []
        if path and os.path.isfile(path):
            if self._map_cache[0] != path:
                try:
                    self._map_cache = (path, parse_osu(path))
                except OSError:
                    self._map_cache = (path, ([], 4.0))
            objs, cs = self._map_cache[1]
        else:
            cs = 4.0
        # Fondo del mapa (para el panel de resultados): del .osu, o la ruta que da tosu
        bg = find_background(path) if path and os.path.isfile(path) else None
        if not bg:
            p2 = (d.get("directPath") or {}).get("beatmapBackground") or ""
            if p2 and not os.path.isfile(p2) and songs:
                p2 = os.path.join(songs, p2)
            bg = p2 if p2 and os.path.isfile(p2) else None
        res = ((d.get("settings") or {}).get("resolution")) or {}
        if res.get("fullscreen", True):
            w, h = res.get("widthFullscreen") or res.get("width"), res.get("heightFullscreen") or res.get("height")
        else:
            w, h = res.get("width"), res.get("height")
        mods = (play.get("mods") or {}).get("name") or ""
        cfg = self.state.cfg
        self.recording = {
            "title": f"{bm.get('artist', '')} - {bm.get('title', '')} [{bm.get('version', '')}]",
            "mods": mods,
            "objects": objs,
            "cs": cs,
            "hitErrors": [],
            "screen": (w or 1920, h or 1080),
            "hardRock": "HR" in mods,
            "judged": 0,
            "misses": 0,
            "missEvents": [],
            "samples": collections.deque(maxlen=SAMPLE_HZ * 60 * 30),  # hasta 30 min
            "cfg": cfg,
            "lastHits": {},
            "lastLive": None,
            "started": time.time(),
            "bg": bg,
            "map": map_info(d),
        }
        print(f"[tosu] grabando: {self.recording['title']} {mods}")
        # Notas para mostrar en vivo sobre la tableta (en mm de la tableta)
        self.notes = None
        if path and os.path.isfile(path) and cfg:
            try:
                self.notes = self.build_notes(path, mods, cfg, (w or 1920, h or 1080))
            except Exception as e:
                print("[tosu] no pude preparar las notas:", e)
        self.notes_version += 1

    def build_notes(self, path, mods, cfg, screen):
        notes, preempt, fade = parse_notes(path, mods)
        sw, sh = screen
        dx, dy = self.primary_offset()
        hr = "HR" in mods
        proj = lambda ox, oy: [round(v, 2) for v in self.to_tablet(cfg, *[a + b for a, b in zip(playfield_to_screen(ox, oy, sw, sh, hr), (dx, dy))])]
        rad_osu = circle_radius_osu(self.recording.get("cs", 4.0), mods)
        c0 = proj(256, 192)
        rad = (math.dist(c0, proj(256 + rad_osu, 192)) + math.dist(c0, proj(256, 192 + rad_osu))) / 2
        out = []
        for n in notes:
            o = {"t": n["t"], "k": n["k"], "p": proj(n["x"], n["y"]) if n["k"] != "sp" else c0}
            if "end" in n:
                o["e"] = n["end"]
            if "n" in n:
                o["n"], o["ci"] = n["n"], n["ci"]
            if n["k"] == "s":
                o["s"] = n["slides"]
                step = max(1, len(n["path"]) // 40)
                pts = n["path"][::step] + ([n["path"][-1]] if (len(n["path"]) - 1) % step else [])
                o["path"] = [proj(px, py) for px, py in pts]
            out.append(o)
        return {"type": "notes", "notes": out, "radiusMm": round(rad, 3), "preempt": preempt, "fade": fade}

    def hits_payload(self):
        r = self.recording
        if r is None or self.game_state != STATE_PLAY:
            return None
        return {"type": "hits", "hits": r.get("lastHitsN") or {"300": 0, "100": 0, "50": 0, "0": 0}}

    def notes_payload(self):
        if self.notes is None or self.recording is None:
            return {"type": "notes", "notes": None}
        return self.notes

    def clock_payload(self):
        c = self.clock
        if not c or self.recording is None:
            return None
        ms, t, rate, paused = c
        return {"type": "clock", "ms": round(ms, 1), "at": round(t * 1000.0, 1), "rate": rate, "paused": paused}

    def live_loop(self):
        """Mientras juegas arma cada segundo los datos del panel: hits, precisión y zona usada hasta ahora."""
        while True:
            time.sleep(0.5)
            r = self.recording
            if r is None or self.game_state != STATE_PLAY:
                if self.live is not None:
                    self.live = None
                    self.version += 1
                continue
            try:
                self.live = self.build_live(r)
            except Exception as e:  # nunca cortar el hilo por un dato raro
                print("[tosu] datos en vivo:", e)
                continue
            self.version += 1

    def build_live(self, r):
        cfg = r["cfg"] or self.state.cfg
        for _ in range(3):
            try:
                samples = sorted(list(r["samples"]))
                break
            except RuntimeError:  # la lista cambió mientras se copiaba
                time.sleep(0.01)
        else:
            return self.live
        h = r.get("lastHits") or {}
        # Las estrellas pueden llegar un poco después de empezar: se actualizan con el último mensaje de tosu
        mi = map_info(self.last or {})
        if mi:
            r["map"] = mi
        live = {"map": r.get("map") or {},"title": r["title"], "mods": r["mods"], "live": True,
                "hits": {k: int(h.get(k, 0) or 0) for k in ("300", "100", "50", "0")},
                "misses": [], "usedPct": 0.0, "aim": None,
                "bg": ("api/fondo-actual?v=%d" % int(r["started"])) if r.get("bg") else None}
        if len(samples) >= SAMPLE_HZ and cfg:
            xs, ys = sorted(p[1] for p in samples), sorted(p[2] for p in samples)
            q = lambda v, p: v[min(len(v) - 1, max(0, int(p * (len(v) - 1))))]
            w, hh = q(xs, 0.975) - q(xs, 0.025), q(ys, 0.975) - q(ys, 0.025)
            a = cfg["area"]
            live["usedPct"] = round(100.0 * w * hh / max(1e-6, a["w"] * a["h"]), 1)
            sw, sh = r["screen"]
            dx, dy = self.primary_offset()
            live["aim"] = self.build_aim(r, cfg, samples, r["objects"], sw, sh, dx, dy)
            if self.not_yours(r["mods"], live["aim"]):
                live["aim"], live["ajeno"] = None, True   # repetición/autoplay: la precisión no es tuya
        return live

    def background_path(self):
        r = self.recording
        return r.get("bg") if r else None

    def sample_loop(self):
        """Guarda la posición del lápiz (con el tiempo de la canción) mientras juegas."""
        while True:
            time.sleep(1.0 / SAMPLE_HZ)
            r = self.recording
            if r is None or self.game_state != STATE_PLAY:
                continue
            try:
                pen = self.state.pen_payload()
            except Exception:
                continue
            if not pen or pen.get("range") is False:
                continue
            ms = self.song_ms()
            if ms is None:
                continue
            r["samples"].append((ms, pen["x"], pen["y"], bool(pen.get("inside", True))))

    def check_misses(self, hits):
        r = self.recording
        judged = sum(int(hits.get(k, 0) or 0) for k in ("300", "100", "50", "0"))
        misses = int(hits.get("0", 0) or 0)
        if misses > r["misses"]:
            # El objeto recién juzgado es el número judged-1 (se juzgan en orden)
            for i in range(misses - r["misses"]):
                idx = judged - 1 - i
                r["missEvents"].append({"index": idx, "wall": time.time(), "song": self.song_ms()})
        r["judged"], r["misses"] = judged, misses

    def pen_at(self, samples, ms):
        """Posición del lápiz más cercana a ese momento de la canción."""
        if not samples:
            return None
        times = [s[0] for s in samples]
        i = bisect.bisect_left(times, ms)
        best = min((j for j in (i - 1, i) if 0 <= j < len(samples)), key=lambda j: abs(times[j] - ms))
        if abs(times[best] - ms) > 250:
            return None
        return samples[best]

    @staticmethod
    def not_yours(mods, aim):
        """Autoplay, Cinema o una repetición: el lápiz no es el que jugó, así que no se guarda como partida tuya."""
        pairs = {mods[i:i + 2] for i in range(0, len(mods), 2)}
        if pairs & {"AT", "CN"}:
            return True
        # En una repetición tu lápiz no sigue las notas: el error mediano queda muy lejos del círculo
        return bool(aim and aim.get("hits", 0) >= 20 and aim["medianMm"] > 3 * aim["radiusMm"])

    def finish_recording(self, outcome):
        r, self.recording = self.recording, None
        if not r["samples"] or len(r["samples"]) < SAMPLE_HZ:  # menos de 1 s jugado: nada que mostrar
            return
        try:
            self.summary = self.build_summary(r)
            if self.not_yours(r["mods"], self.summary.get("aim")):
                print("[tosu] repetición o autoplay: no se guarda")
                self.summary = None
                self.version += 1
                return
            self.summary["resultado"] = outcome
            h = r.get("lastHits") or {}
            self.summary["hits"] = {k: int(h.get(k, 0) or 0) for k in ("300", "100", "50", "0")}
            self.summary["map"] = r.get("map") or {}
            self.save_session(self.summary, r.get("bg"))
        except Exception as e:
            print("[tosu] no pude armar el resumen:", e)
            self.summary = None
        self.version += 1

    # ---------- resumen
    def build_summary(self, r):
        cfg = r["cfg"] or self.state.cfg
        samples = sorted(r["samples"])
        fw, fh = cfg["full"]["w"], cfg["full"]["h"]
        cols, rows = max(1, int(math.ceil(fw / CELL_MM))), max(1, int(math.ceil(fh / CELL_MM)))
        grid = [0] * (cols * rows)
        xs, ys = [], []
        for _, x, y, _inside in samples:
            c, rr = int(x / CELL_MM), int(y / CELL_MM)
            if 0 <= c < cols and 0 <= rr < rows:
                grid[rr * cols + c] += 1
            xs.append(x)
            ys.append(y)

        # Zona usada de verdad: donde está el 95% central del movimiento
        def pct(v, p):
            v = sorted(v)
            return v[min(len(v) - 1, max(0, int(p * (len(v) - 1))))]
        used = {"x0": pct(xs, 0.025), "x1": pct(xs, 0.975), "y0": pct(ys, 0.025), "y1": pct(ys, 0.975)}
        used["w"], used["h"] = used["x1"] - used["x0"], used["y1"] - used["y0"]
        center = {"x": sum(xs) / len(xs), "y": sum(ys) / len(ys)}

        # Misses: dónde estaba el círculo y dónde estaba el lápiz
        misses = []
        sw, sh = r["screen"]
        dx, dy = self.primary_offset()
        objs = r["objects"]
        for ev in r["missEvents"]:
            idx = ev["index"]
            item = {"index": idx}
            if 0 <= idx < len(objs):
                t, ox, oy, kind = objs[idx]
                item["kind"] = kind
                if kind != "spinner":
                    sx, sy = playfield_to_screen(ox, oy, sw, sh, r["hardRock"])
                    item["obj"] = list(map(lambda v: round(v, 2), self.to_tablet(cfg, sx + dx, sy + dy)))
                pen = self.pen_at(samples, t)
            else:
                pen = self.pen_at(samples, ev["song"]) if ev["song"] is not None else None
            if pen:
                item["pen"] = [round(pen[1], 2), round(pen[2], 2)]
            if "obj" in item and "pen" in item:
                item["dist"] = round(math.dist(item["obj"], item["pen"]), 2)
            misses.append(item)

        aim = self.build_aim(r, cfg, samples, objs, sw, sh, dx, dy)

        a = cfg["area"]
        used_pct = 100.0 * (used["w"] * used["h"]) / max(1e-6, a["w"] * a["h"])
        dists = [m["dist"] for m in misses if "dist" in m]
        return {
            "title": r["title"],
            "mods": r["mods"],
            "date": datetime.datetime.now().isoformat(timespec="seconds"),
            "cellMm": CELL_MM,
            "cols": cols,
            "rows": rows,
            "grid": grid,
            "max": max(grid) if grid else 0,
            "used": {k: round(v, 2) for k, v in used.items()},
            "usedPct": round(used_pct, 1),
            "center": {k: round(v, 2) for k, v in center.items()},
            "areaCenter": {"x": a["cx"], "y": a["cy"]},
            "misses": misses,
            "missDistAvg": round(sum(dists) / len(dists), 2) if dists else None,
            "samples": len(samples),
            "objects": len(objs),
            "aim": aim,
        }

    def build_aim(self, r, cfg, samples, objs, sw, sh, dx, dy):
        """Precisión de aim: en cada hit, dónde estaba el lápiz respecto al centro del círculo (mm)."""
        if not objs:
            return None
        proj = lambda ox, oy: self.to_tablet(cfg, *[v + o for v, o in zip(playfield_to_screen(ox, oy, sw, sh, r["hardRock"]), (dx, dy))])
        # Radio del círculo en mm de tu tableta
        rad_osu = circle_radius_osu(r.get("cs", 4.0), r["mods"])
        c0 = proj(256, 192)
        rx = math.dist(c0, proj(256 + rad_osu, 192))
        ry = math.dist(c0, proj(256, 192 + rad_osu))
        rad_mm = (rx + ry) / 2
        missed = {ev["index"] for ev in r["missEvents"]}
        hit_objs = [objs[i] for i in range(min(r["judged"], len(objs))) if i not in missed and objs[i][3] != "spinner"]
        errs = [e for e in (r.get("hitErrors") or []) if isinstance(e, (int, float))]
        use_errs = len(errs) == len(hit_objs)
        pts = []
        for j, (t, ox, oy, _kind) in enumerate(hit_objs):
            when = t + (errs[j] if use_errs else 0)   # el momento real del click
            pen = self.pen_at(samples, when)
            if not pen:
                continue
            cx, cy = proj(ox, oy)
            pts.append((pen[1] - cx, pen[2] - cy))
        if len(pts) < 5:
            return None
        n = len(pts)
        mx, my = sum(p[0] for p in pts) / n, sum(p[1] for p in pts) / n
        dists = sorted(math.hypot(*p) for p in pts)
        spread = math.sqrt(sum((p[0] - mx) ** 2 + (p[1] - my) ** 2 for p in pts) / n)
        step = max(1, n // 800)  # como mucho ~800 puntos para la diana
        return {
            "hits": n,
            "radiusMm": round(rad_mm, 2),
            "avgMm": round(sum(dists) / n, 2),
            "medianMm": round(dists[n // 2], 2),
            "biasMm": [round(mx, 2), round(my, 2)],
            "spreadMm": round(spread, 2),
            "insidePct": round(100.0 * sum(1 for d in dists if d <= rad_mm) / n, 1),
            "timingUsed": use_errs,
            "points": [[round(p[0] / rad_mm, 3), round(p[1] / rad_mm, 3)] for p in pts[::step]],
        }

    def save_session(self, s, bg=None):
        import paths
        folder = os.path.join(paths.DATA, "sesiones")
        os.makedirs(folder, exist_ok=True)
        safe = "".join(ch for ch in s["title"] if ch.isalnum() or ch in " -_[]()")[:80].strip() or "partida"
        name = datetime.datetime.now().strftime("%Y-%m-%d_%H-%M-%S") + "_" + safe + ".json"
        # Copia el fondo del mapa junto a la sesión (así se sigue viendo aunque borres el mapa)
        if bg:
            ext = os.path.splitext(bg)[1].lower()
            if ext in (".jpg", ".jpeg", ".png", ".webp", ".gif"):
                try:
                    shutil.copyfile(bg, os.path.join(folder, name[:-5] + ext))
                    s["bg"] = "sesiones/" + name[:-5] + ext
                except OSError as e:
                    print("[tosu] no pude copiar el fondo del mapa:", e)
        with open(os.path.join(folder, name), "w", encoding="utf-8") as f:
            json.dump(s, f, ensure_ascii=False)

    def payload(self):
        vis = getattr(self, "_vis", None) or (False, False)
        return {"type": "session", "show": self.show, "tosu": self.connected,
                "jugando": vis[0], "pantallaCompleta": vis[1], "live": self.live,
                "skin": self.skin["name"] if self.skin else None,
                "summary": self.summary if self.show else None}
