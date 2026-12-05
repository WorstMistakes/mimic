//! Estado compartido: ajustes, área del driver, lápiz y el aviso a los clientes de /events.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, RwLock};
use std::time::{Instant, SystemTime};

use crate::detect;
use crate::driver::{self, Cfg, PluginTablet};
use crate::paths;
use crate::settings;

#[derive(Clone, Debug, PartialEq)]
pub struct Pen {
    pub range: bool,
    pub x: f64,
    pub y: f64,
    pub inside: bool,
    pub p: Option<f64>,
    pub real: bool,
}

impl Pen {
    pub fn to_json(&self) -> Value {
        if !self.range {
            return json!({"type": "pen", "range": false});
        }
        let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
        let mut v = json!({"type": "pen", "range": true, "x": r3(self.x), "y": r3(self.y), "inside": self.inside});
        if self.real {
            v["real"] = json!(true);
            v["p"] = json!(self.p.unwrap_or(0.0));
        }
        v
    }
}

#[derive(Default)]
pub struct Plugin {
    pub tablet: Option<PluginTablet>,
    pub last_tablet: Option<Instant>,
    pub pen: Option<(bool, f64, f64, f64)>, // range, x, y, presión
    pub last_pen: Option<Instant>,
}

impl Plugin {
    pub fn active(&self) -> bool {
        let last = [self.last_tablet, self.last_pen].into_iter().flatten().max();
        last.map(|t| t.elapsed().as_secs_f64() < 3.0).unwrap_or(false)
    }
}

pub struct Shared {
    pub settings: Value,
    pub cfg: Option<Cfg>,
    pub cfg_error: Option<String>,
    pub cfg_key: Option<String>,
    pub driver: &'static str,
    pub version: u64,
    pub pen: Option<Pen>,
    pub pen_seq: u64,
}

pub struct State {
    pub inner: Mutex<Shared>,
    pub changed: Condvar,
    pub plugin: Mutex<Plugin>,
    otd_specs: Value,
    running: Mutex<(Option<Instant>, bool, bool)>,
    pub demo: bool,
    started: Instant,
    pub settings_mtime: RwLock<Option<SystemTime>>,
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl State {
    pub fn new(demo: bool) -> State {
        let otd_specs = std::fs::read_to_string(paths::res("datos/tabletas_otd.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        let st = State {
            inner: Mutex::new(Shared {
                settings: settings::load(),
                cfg: None,
                cfg_error: None,
                cfg_key: None,
                driver: "hawku",
                version: 0,
                pen: None,
                pen_seq: 0,
            }),
            changed: Condvar::new(),
            plugin: Mutex::new(Plugin::default()),
            otd_specs,
            running: Mutex::new((None, false, false)),
            demo,
            started: Instant::now(),
            settings_mtime: RwLock::new(mtime(&paths::data("settings.json"))),
        };
        st.reload(false);
        st
    }

    pub fn settings(&self) -> Value {
        self.inner.lock().unwrap().settings.clone()
    }

    pub fn notify(&self) {
        self.changed.notify_all();
    }

    /// Drivers abiertos ahora (se revisa como mucho cada 3 s): (hawku, otd)
    fn running(&self) -> (bool, bool) {
        let mut r = self.running.lock().unwrap();
        if r.0.map(|t| t.elapsed().as_secs() >= 3).unwrap_or(true) {
            *r = (
                Some(Instant::now()),
                !detect::running_exes(detect::HAWKU_EXES).is_empty(),
                !detect::running_exes(detect::OTD_EXES).is_empty(),
            );
        }
        (r.1, r.2)
    }

    fn pick_driver(&self, s: &Value) -> &'static str {
        match settings::str_of(s, "driver") {
            "hawku" => return "hawku",
            "otd" => return "otd",
            _ => {}
        }
        if self.demo {
            return "hawku";
        }
        let (hawku, otd) = self.running();
        if otd || self.plugin.lock().unwrap().active() {
            return "otd";
        }
        if hawku || Path::new(settings::str_of(s, "driverConfig")).is_file() {
            return "hawku";
        }
        if detect::find_otd_settings(settings::str_of(s, "otdSettings")).is_some() {
            return "otd";
        }
        "hawku"
    }

    fn config_path(&self, driver: &str, s: &Value) -> PathBuf {
        if driver == "otd" {
            return detect::find_otd_settings(settings::str_of(s, "otdSettings"))
                .unwrap_or_else(|| PathBuf::from("(settings.json de OpenTabletDriver)"));
        }
        let p = PathBuf::from(settings::str_of(s, "driverConfig"));
        if self.demo && !p.is_file() {
            return paths::res("ejemplo/config.xml");
        }
        p
    }

    /// Si la ruta guardada de TabletDriver no sirve, la busca y guarda la encontrada.
    pub fn auto_detect(&self, scan: bool) -> bool {
        let has = |s: &Value| Path::new(settings::str_of(s, "driverConfig")).is_file();
        if self.demo || has(&self.settings()) {
            return false;
        }
        let Some((path, how)) = detect::detect_hawku_config(scan) else { return false };
        let mut g = self.inner.lock().unwrap();
        if has(&g.settings) {
            return false; // mientras buscábamos, otro camino ya la encontró
        }
        crate::log!("[detectar] config.xml encontrado ({how}): {}", path.display());
        g.settings["driverConfig"] = json!(path.to_string_lossy());
        let _ = settings::save(&g.settings);
        *self.settings_mtime.write().unwrap() = mtime(&paths::data("settings.json"));
        true
    }

    pub fn reload(&self, force: bool) {
        let s = self.settings();
        let driver = self.pick_driver(&s);
        let path = self.config_path(driver, &s);
        let plugin_tab = {
            let pl = self.plugin.lock().unwrap();
            if pl.active() { pl.tablet.clone() } else { None }
        };
        let key = format!("{driver}|{}|{:?}|{:?}", path.display(), mtime(&path), plugin_tab);
        {
            let g = self.inner.lock().unwrap();
            if !force && g.cfg_key.as_deref() == Some(key.as_str()) && g.driver == driver {
                return;
            }
        }
        let res = if driver == "otd" {
            driver::read_otd(&path, plugin_tab.as_ref(), &self.otd_specs)
        } else {
            driver::read_hawku(&path)
        };
        let mut g = self.inner.lock().unwrap();
        g.driver = driver;
        match res {
            Ok(cfg) => {
                crate::log!(
                    "[config] {}: tableta {:.1}x{:.1} mm ({}), área {:.2}x{:.2} mm, rotación {:.1}°",
                    if driver == "otd" { "OpenTabletDriver" } else { "TabletDriver" },
                    cfg.full_w, cfg.full_h, cfg.size_source, cfg.area.w, cfg.area.h, cfg.area.rot
                );
                g.cfg = Some(cfg);
                g.cfg_error = None;
                g.cfg_key = Some(key);
                g.version += 1;
            }
            Err(e) => {
                let msg = if path.as_os_str().is_empty() {
                    "Todavía no encontré tu driver: ábrelo, o elige su config.xml en Personalizar › Driver.".to_string()
                } else {
                    format!("No pude leer {}: {e}", path.display())
                };
                if g.cfg_error.as_deref() != Some(msg.as_str()) || force {
                    crate::log!("[config] {msg}");
                    g.cfg_error = Some(msg);
                    g.cfg_key = None;
                    g.version += 1;
                }
            }
        }
        drop(g);
        self.notify();
    }

    pub fn apply_settings(&self, new: Value) {
        self.inner.lock().unwrap().settings = new;
        self.reload(true);
    }

    pub fn config_payload(&self) -> Value {
        let plugin_active = self.plugin.lock().unwrap().active();
        let g = self.inner.lock().unwrap();
        json!({
            "type": "config",
            "config": g.cfg.as_ref().map(|c| c.to_json(plugin_active)),
            "error": g.cfg_error,
            "style": g.settings.get("style").cloned().unwrap_or(json!({})),
            "tosu": settings::str_of(&g.settings, "tosu"),
            "tosuActivado": g.settings.get("tosuActivado").and_then(Value::as_bool).unwrap_or(true),
            "primary": primary_offset(),
        })
    }

    /// Posición actual del lápiz (la calcula el hilo de muestreo).
    pub fn compute_pen(&self, cursor: impl Fn() -> (f64, f64)) -> Option<Pen> {
        let cfg = self.inner.lock().unwrap().cfg.clone()?;
        if cfg.driver == "otd" {
            let pl = self.plugin.lock().unwrap();
            if let (Some((range, x, y, p)), Some(t)) = (pl.pen, pl.last_pen) {
                if t.elapsed().as_secs_f64() < 2.0 {
                    if !range {
                        return Some(Pen { range: false, x: 0.0, y: 0.0, inside: false, p: None, real: true });
                    }
                    return Some(Pen { range: true, x, y, inside: cfg.point_in_area(x, y), p: Some(p), real: true });
                }
            }
        }
        let (cx, cy) = if self.demo { demo_cursor(self.started) } else { cursor() };
        let (x, y, inside) = cfg.screen_to_tablet(cx, cy)?;
        Some(Pen { range: true, x, y, inside, p: None, real: false })
    }

    pub fn set_pen(&self, pen: Option<Pen>) {
        let mut g = self.inner.lock().unwrap();
        if g.pen != pen {
            g.pen = pen;
            g.pen_seq += 1;
            drop(g);
            self.notify();
        }
    }
}

/// Cursor simulado para --demo: recorre la mitad de un 1920x1080 en forma de ocho.
fn demo_cursor(t0: Instant) -> (f64, f64) {
    let t = t0.elapsed().as_secs_f64();
    (960.0 + 700.0 * (t * 1.3).sin(), 540.0 + 380.0 * (t * 2.6).sin())
}

/// Dónde empieza el monitor principal dentro del escritorio virtual (osu! en pantalla completa va ahí).
pub fn primary_offset() -> [i32; 2] {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};
        return [-GetSystemMetrics(SM_XVIRTUALSCREEN), -GetSystemMetrics(SM_YVIRTUALSCREEN)];
    }
    #[allow(unreachable_code)]
    [0, 0]
}
