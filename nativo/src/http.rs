//! Servidor local (127.0.0.1): overlay, Personalizar, su API y /events (config + lápiz).
//! Un hilo por conexión; es solo para esta PC, así que alcanza con algo simple.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::detect;
use crate::tosu;
use crate::paths;
use crate::settings;
use crate::state::State;

const MAX_UPLOAD: usize = 15 * 1024 * 1024;

static LAST_SAVED: std::sync::Mutex<Option<(String, Instant, Value)>> = std::sync::Mutex::new(None);

/// Fecha y hora local para el nombre del archivo (AAAA-MM-DD_HH-MM-SS).
fn now_stamp() -> String {
    #[cfg(windows)]
    unsafe {
        let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        return format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        format!("{secs}")
    }
}
const IMG_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    fn q(&self, name: &str) -> Option<&str> {
        self.query.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

pub fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut r = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut headers = vec![];
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).ok()? == 0 {
            break;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
        if headers.len() > 100 {
            return None;
        }
    }
    let len: usize = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = vec![];
    if len > 0 {
        if len > MAX_UPLOAD {
            body = b"__demasiado_grande__".to_vec();
        } else {
            body = vec![0; len];
            r.read_exact(&mut body).ok()?;
        }
    }
    let target = target.split('#').next().unwrap_or("").to_string();
    let (p, qs) = target.split_once('?').unwrap_or((&target, ""));
    let query = qs
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|kv| {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            (url_decode(k), url_decode(v))
        })
        .collect();
    Some(Request { method, path: url_decode(p), query, headers, body })
}

pub struct Resp {
    code: u16,
    ctype: String,
    body: Vec<u8>,
    extra: Vec<(String, String)>,
}

impl Resp {
    pub fn json(v: &Value) -> Resp {
        Resp::json_code(v, 200)
    }
    pub fn json_code(v: &Value, code: u16) -> Resp {
        Resp { code, ctype: "application/json; charset=utf-8".into(), body: v.to_string().into_bytes(), extra: vec![] }
    }
    fn err(msg: &str, code: u16) -> Resp {
        Resp::json_code(&json!({"error": msg}), code)
    }
    fn file(p: &Path) -> Resp {
        match std::fs::read(p) {
            Ok(body) => Resp { code: 200, ctype: content_type(p).into(), body, extra: vec![] },
            Err(_) => Resp::err("No encontrado", 404),
        }
    }
}

fn content_type(p: &Path) -> &'static str {
    match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Orígenes que pueden llamar a la API: la propia página y tosu (el contador vive en su puerto).
fn allowed_origin(origin: &str, port: u16, tosu: &str) -> bool {
    let tosu_port = tosu.rsplit(':').next().unwrap_or("24050");
    [port.to_string(), tosu_port.to_string()].iter().any(|p| {
        origin == format!("http://127.0.0.1:{p}") || origin == format!("http://localhost:{p}")
    })
}

fn write_resp(stream: &mut TcpStream, r: Resp, origin: Option<&str>) {
    let reason = match r.code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: {}\r\nConnection: close\r\n",
        r.code, reason, r.ctype, r.body.len(), origin.unwrap_or("*")
    );
    for (k, v) in &r.extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&r.body);
    let _ = stream.flush();
}

/// Nombre de archivo sin rutas ni caracteres raros.
fn safe_name(name: &str, exts: &[&str]) -> Option<String> {
    let name = Path::new(name.trim()).file_name()?.to_string_lossy().into_owned();
    let (base, ext) = match name.rfind('.') {
        Some(i) => (&name[..i], name[i + 1..].to_lowercase()),
        None => (name.as_str(), String::new()),
    };
    let base: String = base.chars().filter(|c| c.is_alphanumeric() || "-_ ".contains(*c)).take(60).collect();
    let base = base.trim().to_string();
    if base.is_empty() || !exts.contains(&ext.as_str()) {
        return None;
    }
    Some(format!("{base}.{ext}"))
}

/// Une una ruta pedida con una carpeta sin dejar salir de ella.
fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut p = root.to_path_buf();
    for part in rel.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return None,
            s if s.contains(':') => return None,
            s => p.push(s),
        }
    }
    Some(p)
}

fn list_dir(dir: &Path, pred: impl Fn(&str) -> bool) -> Vec<String> {
    let _ = std::fs::create_dir_all(dir);
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| pred(n)).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn ext_of(n: &str) -> String {
    n.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

/// Última partida guardada, o nada (el overlay muestra su propio ejemplo).
fn last_session(st: &State) -> Value {
    let dir = paths::data("sesiones");
    let files = list_dir(&dir, |n| n.ends_with(".json"));
    if let Some(last) = files.last() {
        if let Ok(s) = std::fs::read_to_string(dir.join(last)) {
            if let Ok(v) = serde_json::from_str::<Value>(&s) {
                return json!({"summary": v, "ejemplo": false});
            }
        }
    }
    example_session(st)
}

/// Generador simple y repetible (siempre el mismo ejemplo).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    fn gauss(&mut self, mu: f64, sigma: f64) -> f64 {
        let (u1, u2) = (self.next().max(1e-12), self.next());
        mu + sigma * (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

/// Partida de ejemplo para ver cómo queda el panel antes de jugar.
fn example_session(st: &State) -> Value {
    let cfg = st.inner.lock().unwrap().cfg.clone();
    let (fw, fh, aw, ah, acx, acy) = match &cfg {
        Some(c) => (c.full_w, c.full_h, c.area.w, c.area.h, c.area.cx, c.area.cy),
        None => (152.0, 95.0, 60.0, 34.0, 76.0, 47.5),
    };
    let mut rnd = Rng(0x9E37_79B9_7F4A_7C15);
    let cell = 1.0;
    let (cols, rows) = ((fw / cell).ceil().max(1.0) as usize, (fh / cell).ceil().max(1.0) as usize);
    let mut grid = vec![0u32; cols * rows];
    // Movimiento de ejemplo: saltos entre varias zonas + recorridos
    let spots: Vec<(f64, f64)> = (0..7).map(|_| (rnd.uniform(-0.35, 0.35), rnd.uniform(-0.35, 0.35))).collect();
    for i in 0..20000 {
        let (sx, sy) = if rnd.next() < 0.7 { spots[i % spots.len()] } else { (rnd.uniform(-0.4, 0.4), rnd.uniform(-0.4, 0.4)) };
        let x = rnd.gauss(acx + sx * aw, aw / 18.0);
        let y = rnd.gauss(acy + sy * ah, ah / 18.0);
        if x >= 0.0 && y >= 0.0 {
            let (c, r) = ((x / cell) as usize, (y / cell) as usize);
            if c < cols && r < rows {
                grid[r * cols + c] += 1;
            }
        }
    }
    let mut misses = vec![];
    let mut total = 0.0;
    for _ in 0..5 {
        let (ox, oy) = (acx + rnd.uniform(-0.45, 0.45) * aw, acy + rnd.uniform(-0.45, 0.45) * ah);
        let (px, py) = (ox + rnd.uniform(-4.0, 4.0), oy + rnd.uniform(-4.0, 4.0));
        let d = ((ox - px).powi(2) + (oy - py).powi(2)).sqrt();
        total += d;
        misses.push(json!({"obj": [ox, oy], "pen": [px, py], "dist": (d * 100.0).round() / 100.0}));
    }
    let (x0, x1, y0, y1) = (acx - aw * 0.4, acx + aw * 0.4, acy - ah * 0.4, acy + ah * 0.4);
    let points: Vec<Value> = (0..400)
        .map(|_| json!([(rnd.gauss(0.13, 0.38) * 1000.0).round() / 1000.0, (rnd.gauss(0.08, 0.38) * 1000.0).round() / 1000.0]))
        .collect();
    json!({"ejemplo": true, "summary": {
        "title": "Artista - Canción de ejemplo [Insane]", "mods": "HD", "cellMm": cell, "cols": cols, "rows": rows,
        "grid": grid, "max": grid.iter().max().copied().unwrap_or(0),
        "used": {"x0": x0, "x1": x1, "y0": y0, "y1": y1, "w": x1 - x0, "h": y1 - y0}, "usedPct": 64.0,
        "date": "ejemplo", "misses": misses, "hits": {"300": 412, "100": 23, "50": 2, "0": 5},
        "map": {"stars": 6.42, "bpm": 234, "cs": 4, "ar": 9.8, "od": 9.8, "hp": 6},
        "missDistAvg": (total / 5.0 * 100.0).round() / 100.0, "samples": 6000,
        "aim": {"hits": 400, "radiusMm": 2.6, "avgMm": 1.1, "medianMm": 0.9, "biasMm": [0.35, 0.2], "spreadMm": 1.0,
                "insidePct": 91.0, "timingUsed": true, "points": points}}})
}

/// Explorador de archivos de Windows para elegir el config.xml.
fn browse_for_config() -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; \
            $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Title='Elige el config.xml de tu TabletDriver'; \
            $d.Filter='config.xml|config.xml|XML|*.xml'; $f=New-Object System.Windows.Forms.Form -Property @{TopMost=$true}; \
            if($d.ShowDialog($f) -eq 'OK'){[Console]::Out.Write($d.FileName)}";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if p.is_empty() { None } else { Some(p) }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn handle_get(st: &State, req: &Request) -> Option<Resp> {
    let p = req.path.as_str();
    let ov = paths::res("overlay");
    Some(match p {
        "/" | "/overlay" | "/overlay/" => Resp::file(&ov.join("index.html")),
        "/personalizar" | "/personalizar/" => Resp::file(&ov.join("personalizar.html")),
        "/api/settings" => Resp::json(&st.settings()),
        "/api/ultima-sesion" => Resp::json(&last_session(st)),
        // Skin, fondo y estado de tosu: el overlay los pide directo a tosu
        "/api/skin" => Resp::json(&json!({"skin": null})),
        "/api/tosu" => {
            let s = st.settings();
            let on = s.get("tosuActivado").and_then(Value::as_bool).unwrap_or(true) && tosu::is_open(settings::str_of(&s, "tosu"));
            Resp::json(&json!({"conectado": on, "nativo": true}))
        }
        "/api/imagenes" => {
            let v: Vec<String> = list_dir(&paths::data("imagenes"), |n| IMG_EXT.contains(&ext_of(n).as_str()))
                .into_iter()
                .map(|n| format!("imagenes/{n}"))
                .collect();
            Resp::json(&json!(v))
        }
        "/api/perfiles" => {
            let v: Vec<String> = list_dir(&paths::data("perfiles"), |n| n.ends_with(".json"))
                .into_iter()
                .map(|n| n[..n.len() - 5].to_string())
                .collect();
            Resp::json(&json!(v))
        }
        "/state" => Resp::json(&st.config_payload()),
        "/version" => Resp::json(&json!({"app": "mimic", "version": env!("CARGO_PKG_VERSION"), "nativo": true})),
        _ => {
            if let Some(rel) = p.strip_prefix("/overlay/") {
                Resp::file(&inside(&ov, rel)?)
            } else if let Some(rel) = p.strip_prefix("/imagenes/") {
                Resp::file(&inside(&paths::data("imagenes"), rel)?)
            } else if let Some(rel) = p.strip_prefix("/sesiones/") {
                if !IMG_EXT.contains(&ext_of(rel).as_str()) {
                    return None;
                }
                Resp::file(&inside(&paths::data("sesiones"), rel)?)
            } else if let Some(rest) = p.strip_prefix("/tosu/") {
                // Archivos de tosu (.osu, fondo, skin) para las páginas servidas por mimic
                if !rest.starts_with("files/") {
                    return None;
                }
                let s = st.settings();
                let qs: Vec<String> = req.query.iter().map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v))).collect();
                let path = format!("/{}{}", url_encode_path(rest), if qs.is_empty() { String::new() } else { format!("?{}", qs.join("&")) });
                match tosu::get(settings::str_of(&s, "tosu"), &path) {
                    Some(u) => Resp { code: u.code, ctype: u.ctype, body: u.body, extra: vec![] },
                    None => Resp::err("tosu no está abierto", 404),
                }
            } else {
                // Archivos del overlay también desde la raíz (fonts/, i18n.js, juego.js…)
                let f = inside(&ov, p)?;
                if !f.is_file() {
                    return None;
                }
                Resp::file(&f)
            }
        }
    })
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn url_encode_path(s: &str) -> String {
    s.split('/').map(url_encode).collect::<Vec<_>>().join("/")
}

fn handle_post(st: &State, req: &Request) -> Resp {
    // Solo las páginas de mimic mandan este encabezado; bloquea pedidos de otras webs.
    if req.header("X-Tablet-Tracker") != Some("1") {
        return Resp::err("Pedido no permitido", 403);
    }
    if req.body == b"__demasiado_grande__" {
        return Resp::err("El archivo es demasiado grande (máximo 15 MB)", 400);
    }
    let body_json = || serde_json::from_slice::<Value>(&req.body).unwrap_or(json!({}));
    match req.path.as_str() {
        "/api/settings" => {
            let data = body_json();
            let mut cur = st.settings();
            if data.get("style").map(Value::is_object).unwrap_or(false) {
                cur["style"] = data["style"].clone();
            }
            if let Some(v) = data.get("driverConfig") {
                cur["driverConfig"] = json!(v.as_str().unwrap_or(""));
            }
            if let Some(d) = data.get("driver").and_then(Value::as_str) {
                if ["auto", "hawku", "otd"].contains(&d) {
                    cur["driver"] = json!(d);
                }
            }
            if let Some(v) = data.get("tosuActivado") {
                cur["tosuActivado"] = json!(v.as_bool().unwrap_or(true));
            }
            if let Some(v) = data.get("otdSettings") {
                cur["otdSettings"] = json!(v.as_str().unwrap_or(""));
            }
            if let Some(v) = data.get("fps").and_then(Value::as_f64) {
                cur["fps"] = json!((v as i64).clamp(10, 240));
            }
            if let Err(e) = settings::save(&cur) {
                return Resp::err(&e.to_string(), 400);
            }
            *st.settings_mtime.write().unwrap() = std::fs::metadata(paths::data("settings.json")).and_then(|m| m.modified()).ok();
            st.apply_settings(cur);
            Resp::json(&json!({"ok": true}))
        }
        "/api/detectar" => match detect::detect_hawku_config(true) {
            Some((p, how)) => Resp::json(&json!({"ok": true, "ruta": p.to_string_lossy(), "como": how})),
            None => Resp::err("No encontré el driver. Ábrelo y prueba de nuevo, o usa Examinar.", 404),
        },
        "/api/examinar" => match browse_for_config() {
            Some(p) => Resp::json(&json!({"ok": true, "ruta": p})),
            None => Resp::json(&json!({"ok": false})),
        },
        "/api/imagenes" => {
            let Some(name) = req.q("nombre").and_then(|n| safe_name(n, IMG_EXT)) else {
                return Resp::err("Usa una imagen PNG, JPG, GIF o WEBP", 400);
            };
            let dir = paths::data("imagenes");
            let _ = std::fs::create_dir_all(&dir);
            match std::fs::write(dir.join(&name), &req.body) {
                Ok(_) => Resp::json(&json!({"ok": true, "ruta": format!("imagenes/{name}")})),
                Err(e) => Resp::err(&e.to_string(), 400),
            }
        }
        "/api/perfiles/guardar" | "/api/perfiles/cargar" | "/api/perfiles/borrar" => {
            let Some(name) = safe_name(&format!("{}.json", req.q("nombre").unwrap_or("")), &["json"]) else {
                return Resp::err("Nombre de perfil no válido", 400);
            };
            let dir = paths::data("perfiles");
            let _ = std::fs::create_dir_all(&dir);
            let fp = dir.join(&name);
            if req.path.ends_with("guardar") {
                let style = st.settings().get("style").cloned().unwrap_or(json!({}));
                return match std::fs::write(&fp, serde_json::to_string_pretty(&style).unwrap_or_default()) {
                    Ok(_) => Resp::json(&json!({"ok": true})),
                    Err(e) => Resp::err(&e.to_string(), 400),
                };
            }
            if !fp.is_file() {
                return Resp::err("Ese perfil no existe", 404);
            }
            if req.path.ends_with("borrar") {
                return match std::fs::remove_file(&fp) {
                    Ok(_) => Resp::json(&json!({"ok": true})),
                    Err(e) => Resp::err(&e.to_string(), 400),
                };
            }
            let style: Value = std::fs::read_to_string(&fp).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!({}));
            let mut cur = st.settings();
            cur["style"] = style.clone();
            let _ = settings::save(&cur);
            *st.settings_mtime.write().unwrap() = std::fs::metadata(paths::data("settings.json")).and_then(|m| m.modified()).ok();
            st.apply_settings(cur);
            Resp::json(&json!({"ok": true, "style": style}))
        }
        // El overlay manda el resumen al terminar una partida; con varios overlays abiertos se guarda una vez
        "/api/sesion" => {
            let data = body_json();
            let Some(mut summary) = data.get("summary").filter(|v| v.is_object()).cloned() else {
                return Resp::err("Resumen no válido", 400);
            };
            let title = summary.get("title").and_then(Value::as_str).unwrap_or("partida").to_string();
            {
                let mut last = LAST_SAVED.lock().unwrap();
                if let Some((t, when, bg)) = last.as_ref() {
                    if *t == title && when.elapsed() < Duration::from_secs(60) {
                        return Resp::json(&json!({"ok": true, "repetida": true, "bg": bg}));
                    }
                }
                *last = Some((title.clone(), Instant::now(), Value::Null));
            }
            let dir = paths::data("sesiones");
            let _ = std::fs::create_dir_all(&dir);
            let safe: String = title.chars().filter(|c| c.is_alphanumeric() || " -_[]()".contains(*c)).take(80).collect();
            let safe = if safe.trim().is_empty() { "partida".to_string() } else { safe.trim().to_string() };
            let name = format!("{}_{safe}", now_stamp());
            // Copia el fondo del mapa junto a la sesión (así se sigue viendo aunque borres el mapa)
            let mut bg = Value::Null;
            if let Some(path) = data.get("bg").and_then(Value::as_str).filter(|p| p.starts_with("/files/beatmap/")) {
                if let Some(u) = tosu::get(settings::str_of(&st.settings(), "tosu"), path) {
                    let ext = match u.ctype.as_str() {
                        t if t.contains("png") => "png",
                        t if t.contains("webp") => "webp",
                        t if t.contains("gif") => "gif",
                        _ => "jpg",
                    };
                    if u.code == 200 && !u.body.is_empty() && std::fs::write(dir.join(format!("{name}.{ext}")), &u.body).is_ok() {
                        bg = json!(format!("sesiones/{name}.{ext}"));
                    }
                }
            }
            summary["bg"] = bg.clone();
            if let Some(l) = LAST_SAVED.lock().unwrap().as_mut() {
                l.2 = bg.clone();
            }
            match std::fs::write(dir.join(format!("{name}.json")), summary.to_string()) {
                Ok(_) => Resp::json(&json!({"ok": true, "archivo": format!("{name}.json"), "bg": bg})),
                Err(e) => Resp::err(&e.to_string(), 400),
            }
        }
        _ => Resp::err("No encontrado", 404),
    }
}

/// /events: config cuando cambia y el lápiz en cuanto se mueve (hasta `fps` veces por segundo).
fn events(st: &State, mut stream: TcpStream, origin: Option<&str>) {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: {}\r\nConnection: keep-alive\r\n\r\n",
        origin.unwrap_or("*")
    );
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let _ = stream.set_nodelay(true);
    let fps = settings::int_of(&st.settings(), "fps", 120).clamp(120, 240) as f64;
    let min_gap = Duration::from_secs_f64(1.0 / fps);
    let (mut last_version, mut last_seq) = (u64::MAX, u64::MAX);
    let mut last_send = Instant::now() - Duration::from_secs(10);
    let mut last_pen_json = String::new();
    loop {
        let (version, seq, pen) = {
            let g = st.inner.lock().unwrap();
            let g = st
                .changed
                .wait_timeout_while(g, Duration::from_millis(1000), |g| g.version == last_version && g.pen_seq == last_seq)
                .unwrap()
                .0;
            (g.version, g.pen_seq, g.pen.clone())
        };
        let mut out = String::new();
        if version != last_version {
            last_version = version;
            out.push_str(&format!("data: {}\n\n", st.config_payload()));
        }
        let pen_json = pen.map(|p| p.to_json().to_string());
        if let Some(pj) = pen_json {
            if seq != last_seq || last_send.elapsed() > Duration::from_secs(1) {
                if pj != last_pen_json || last_send.elapsed() > Duration::from_secs(1) {
                    out.push_str(&format!("data: {pj}\n\n"));
                    last_pen_json = pj;
                    last_send = Instant::now();
                }
            }
        }
        last_seq = seq;
        if out.is_empty() {
            // latido para notar si el cliente se fue
            out.push_str(": .\n\n");
        }
        if stream.write_all(out.as_bytes()).and_then(|_| stream.flush()).is_err() {
            return;
        }
        std::thread::sleep(min_gap);
    }
}

fn handle(st: Arc<State>, mut stream: TcpStream, port: u16) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Some(req) = read_request(&mut stream) else { return };
    let tosu = settings::str_of(&st.settings(), "tosu").to_string();
    let origin = req.header("Origin").filter(|o| allowed_origin(o, port, &tosu)).map(str::to_string);
    match req.method.as_str() {
        "OPTIONS" => {
            let mut r = Resp { code: 204, ctype: "text/plain".into(), body: vec![], extra: vec![] };
            if origin.is_some() {
                r.extra.push(("Access-Control-Allow-Methods".into(), "GET, POST, OPTIONS".into()));
                r.extra.push(("Access-Control-Allow-Headers".into(), "Content-Type, X-Tablet-Tracker".into()));
            }
            write_resp(&mut stream, r, origin.as_deref());
        }
        "GET" | "HEAD" if req.path == "/events" => {
            let _ = stream.set_read_timeout(None);
            events(&st, stream, origin.as_deref());
        }
        "GET" | "HEAD" => {
            let r = handle_get(&st, &req).unwrap_or_else(|| Resp::err("No encontrado", 404));
            write_resp(&mut stream, r, origin.as_deref());
        }
        "POST" => {
            // Desde otra web (no tosu ni mimic) no se acepta nada
            if req.header("Origin").is_some() && origin.is_none() {
                write_resp(&mut stream, Resp::err("Pedido no permitido", 403), None);
                return;
            }
            let r = handle_post(&st, &req);
            write_resp(&mut stream, r, origin.as_deref());
        }
        _ => write_resp(&mut stream, Resp::err("Método no permitido", 400), None),
    }
}

/// Abre el puerto en exclusiva (si ya hay un mimic abierto, falla) y atiende en segundo plano.
pub fn start(st: Arc<State>, port: u16) -> std::io::Result<()> {
    let listener = bind_exclusive(port)?;
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let st = st.clone();
            std::thread::spawn(move || handle(st, conn, port));
        }
    });
    Ok(())
}

#[cfg(windows)]
fn bind_exclusive(port: u16) -> std::io::Result<TcpListener> {
    // std en Windows no pone SO_REUSEADDR, así que un segundo bind al mismo puerto ya falla.
    TcpListener::bind(("127.0.0.1", port))
}

#[cfg(not(windows))]
fn bind_exclusive(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nombres() {
        assert_eq!(safe_name("../../a b?.PNG", IMG_EXT).as_deref(), Some("a b.png"));
        assert_eq!(safe_name("x.exe", IMG_EXT), None);
        assert!(inside(Path::new("/d"), "../x").is_none());
        assert_eq!(url_decode("a%20b+c%C3%B1"), "a b cñ");
    }
}
