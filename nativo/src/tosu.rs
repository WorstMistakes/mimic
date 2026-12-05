//! Acceso a tosu desde mimic.exe: pasar archivos (.osu, fondo, skin) a las páginas servidas por mimic,
//! saber si tosu está abierto y copiar el fondo del mapa junto a cada sesión guardada.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub struct Upstream {
    pub code: u16,
    pub ctype: String,
    pub body: Vec<u8>,
}

fn addr(host: &str) -> Option<std::net::SocketAddr> {
    let h = if host.contains(':') { host.to_string() } else { format!("{host}:24050") };
    h.to_socket_addrs().ok()?.next()
}

pub fn is_open(host: &str) -> bool {
    addr(host).map(|a| TcpStream::connect_timeout(&a, Duration::from_millis(300)).is_ok()).unwrap_or(false)
}

fn dechunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    loop {
        let Some(i) = b.windows(2).position(|w| w == b"\r\n") else { break };
        let size = std::str::from_utf8(&b[..i]).ok().and_then(|s| usize::from_str_radix(s.split(';').next().unwrap_or("").trim(), 16).ok());
        let Some(size) = size else { break };
        if size == 0 || b.len() < i + 2 + size {
            break;
        }
        out.extend_from_slice(&b[i + 2..i + 2 + size]);
        b = &b[(i + 2 + size + 2).min(b.len())..];
    }
    out
}

/// GET simple a tosu (solo localhost, respuestas chicas: imágenes, .osu, skin.ini).
pub fn get(host: &str, path: &str) -> Option<Upstream> {
    let a = addr(host)?;
    let mut s = TcpStream::connect_timeout(&a, Duration::from_millis(500)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nAccept-Encoding: identity\r\n\r\n");
    s.write_all(req.as_bytes()).ok()?;
    let mut raw = vec![];
    s.take(64 * 1024 * 1024).read_to_end(&mut raw).ok()?;
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&raw[..end]).to_string();
    let mut body = raw[end + 4..].to_vec();
    let mut lines = head.split("\r\n");
    let code = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
    let mut ctype = "application/octet-stream".to_string();
    let mut chunked = false;
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
            if k == "content-type" {
                ctype = v.to_string();
            } else if k == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
        }
    }
    if chunked {
        body = dechunk(&body);
    }
    Some(Upstream { code, ctype, body })
}

#[cfg(test)]
mod tests {
    #[test]
    fn chunks() {
        assert_eq!(super::dechunk(b"4\r\nhola\r\n3\r\n ok\r\n0\r\n\r\n"), b"hola ok");
    }
}
