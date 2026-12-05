//! Servidor local (127.0.0.1): overlay, Personalizar, su API y /events (config + lápiz).
//! Un hilo por conexión; es solo para esta PC, así que alcanza con algo simple.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::detect;
use crate::paths;
use crate::settings;
use crate::state::State;

const MAX_UPLOAD: usize = 15 * 1024 * 1024;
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
fn last_session() -> Value {
    let dir = paths::data("sesiones");
    let files = list_dir(&dir, |n| n.ends_with(".json"));
    if let Some(last) = files.last() {
        if let Ok(s) = std::fs::read_to_string(dir.join(last)) {
            if let Ok(v) = serde_json::from_str::<Value>(&s) {
                return json!({"summary": v, "ejemplo": false});
            }
        }
    }
    json!({"summary": null, "ejemplo": true})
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
        "/api/ultima-sesion" => Resp::json(&last_session()),
        // Skin, fondo y estado de tosu: el overlay los pide directo a tosu
        "/api/skin" => Resp::json(&json!({"skin": null})),
        "/api/tosu" => Resp::json(&json!({"conectado": false, "estado": null, "grabando": false, "hayResumen": false, "nativo": true})),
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
            } else {
                return None;
            }
        }
    })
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
        // El overlay manda el resumen al terminar una partida
        "/api/sesion" => {
            let data = body_json();
            if !data.is_object() {
                return Resp::err("Resumen no válido", 400);
            }
            let dir = paths::data("sesiones");
            let _ = std::fs::create_dir_all(&dir);
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let name = format!("sesion-{secs}.json");
            match std::fs::write(dir.join(&name), serde_json::to_string_pretty(&data).unwrap_or_default()) {
                Ok(_) => Resp::json(&json!({"ok": true, "archivo": name})),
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
