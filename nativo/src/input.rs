//! Hilos de entrada: el cursor (Devocub/hawku), el UDP del plugin de OTD y la vigilancia de archivos.

use serde_json::Value;
use std::net::UdpSocket;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::driver::PluginTablet;
use crate::paths;
use crate::settings;
use crate::state::State;

// ------------------------------------------------------------------ cursor
#[cfg(windows)]
pub fn cursor() -> (f64, f64) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};
    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut pt);
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        ((pt.x - vx) as f64, (pt.y - vy) as f64)
    }
}

#[cfg(not(windows))]
pub fn cursor() -> (f64, f64) {
    (0.0, 0.0)
}

/// Espera precisa de ~2 ms sin cambiar el reloj de todo Windows (timer de alta resolución).
#[cfg(windows)]
struct Ticker(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Ticker {
    fn new() -> Ticker {
        use windows_sys::Win32::System::Threading::{
            CreateWaitableTimerExW, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
        };
        let h = unsafe {
            CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS)
        };
        Ticker(h)
    }
    fn wait(&self, d: Duration) {
        use windows_sys::Win32::System::Threading::{SetWaitableTimer, WaitForSingleObject, INFINITE};
        if self.0.is_null() {
            std::thread::sleep(d);
            return;
        }
        let due: i64 = -((d.as_nanos() / 100) as i64); // relativo, en unidades de 100 ns
        unsafe {
            if SetWaitableTimer(self.0, &due, 0, None, std::ptr::null(), 0) == 0 {
                std::thread::sleep(d);
                return;
            }
            WaitForSingleObject(self.0, INFINITE);
        }
    }
}

#[cfg(not(windows))]
struct Ticker;

#[cfg(not(windows))]
impl Ticker {
    fn new() -> Ticker {
        Ticker
    }
    fn wait(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// Lee el cursor (o el último dato del plugin) unas 500 veces por segundo y guarda el lápiz si cambió.
pub fn sample_loop(st: Arc<State>) {
    let tick = Ticker::new();
    loop {
        tick.wait(Duration::from_micros(2000));
        let pen = st.compute_pen(cursor);
        st.set_pen(pen);
    }
}

// ------------------------------------------------------------------ plugin de OTD
pub fn udp_loop(st: Arc<State>, port: u16) {
    let sock = match UdpSocket::bind(("127.0.0.1", port)) {
        Ok(s) => s,
        Err(e) => {
            crate::log!("[plugin] no pude abrir el puerto UDP {port}: {e}");
            return;
        }
    };
    let mut buf = [0u8; 4096];
    loop {
        let Ok((n, _)) = sock.recv_from(&mut buf) else { continue };
        let Ok(msg) = serde_json::from_slice::<Value>(&buf[..n]) else { continue };
        let f = |k: &str| msg.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let mut pl = st.plugin.lock().unwrap();
        match msg.get("t").and_then(Value::as_str) {
            Some("tablet") => {
                let name = msg.get("name").and_then(Value::as_str).unwrap_or("?").to_string();
                if pl.tablet.as_ref().map(|t| t.name != name).unwrap_or(true) {
                    crate::log!("[plugin] conectado: {name} ({} x {} mm)", f("w"), f("h"));
                }
                pl.tablet = Some(PluginTablet { name, w: f("w"), h: f("h") });
                pl.last_tablet = Some(Instant::now());
            }
            Some("pen") => {
                let range = msg.get("range").and_then(Value::as_bool).unwrap_or(false);
                pl.pen = Some((range, f("x"), f("y"), f("p")));
                pl.last_pen = Some(Instant::now());
            }
            _ => {}
        }
    }
}

// ------------------------------------------------------------------ vigilancia
/// Cada segundo: si cambió settings.json lo aplica; si falta el driver lo busca; si cambió su config, recarga.
pub fn watch_loop(st: Arc<State>) {
    let settings_path = paths::data("settings.json");
    let mut last_detect = Instant::now() - Duration::from_secs(60);
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let m = std::fs::metadata(&settings_path).and_then(|m| m.modified()).ok();
        let known = *st.settings_mtime.read().unwrap();
        if m != known {
            *st.settings_mtime.write().unwrap() = m;
            let new = settings::load();
            if new != st.settings() {
                st.apply_settings(new);
                continue;
            }
        }
        let (err, driver) = {
            let g = st.inner.lock().unwrap();
            (g.cfg_error.is_some(), g.driver)
        };
        if err && driver == "hawku" && last_detect.elapsed().as_secs() > 5 {
            last_detect = Instant::now();
            if st.auto_detect(false) {
                st.reload(true);
                continue;
            }
        }
        st.reload(false);
    }
}

/// Primera búsqueda del driver en segundo plano: rápido primero, disco solo si hace falta.
pub fn detect_bg(st: Arc<State>) {
    let s = st.settings();
    let has = std::path::Path::new(settings::str_of(&s, "driverConfig")).is_file();
    if settings::str_of(&s, "driver") == "otd" || has {
        return;
    }
    if st.auto_detect(false) || st.auto_detect(true) {
        st.reload(true);
    }
}
