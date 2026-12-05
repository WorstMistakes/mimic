//! Área de la tableta: lectura del config.xml de TabletDriver (hawku/Devocub) y del settings.json
//! de OpenTabletDriver, y las cuentas para pasar del cursor a milímetros de la tableta.
//! Es la misma lógica que server.py.

use serde_json::{json, Value};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub w: f64,
    pub h: f64,
    pub cx: f64,
    pub cy: f64,
    pub rot: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cfg {
    pub driver: &'static str, // "hawku" | "otd"
    pub tablet_name: Option<String>,
    pub size_source: &'static str,
    pub full_w: f64,
    pub full_h: f64,
    pub area: Area,
    pub screen: Rect,
    pub desktop: Option<(f64, f64)>,
    pub invert: bool,
    pub mode: String,
    pub config_path: String,
}

impl Cfg {
    pub fn local_to_tablet(&self, lx: f64, ly: f64) -> (f64, f64) {
        // Inversa de ScreenMapper::GetScreenPosition: p = c + R^T * local
        let a = &self.area;
        let (s, c) = a.rot.to_radians().sin_cos();
        (a.cx + c * lx + s * ly, a.cy - s * lx + c * ly)
    }

    pub fn corners(&self) -> Vec<[f64; 2]> {
        let a = &self.area;
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .iter()
            .map(|(dx, dy)| {
                let (x, y) = self.local_to_tablet(dx * a.w / 2.0, dy * a.h / 2.0);
                [x, y]
            })
            .collect()
    }

    /// Cursor (px relativos al escritorio virtual) -> lápiz en mm, y si está dentro del área.
    pub fn screen_to_tablet(&self, sx: f64, sy: f64) -> Option<(f64, f64, bool)> {
        let (a, sc) = (&self.area, &self.screen);
        if sc.w <= 0.0 || sc.h <= 0.0 || a.w <= 0.0 || a.h <= 0.0 {
            return None;
        }
        let u = (sx - sc.x) / sc.w;
        let v = (sy - sc.y) / sc.h;
        let eps = 1.5 / sc.w.max(sc.h); // el driver recorta el cursor al borde del área
        let inside = eps < u && u < 1.0 - eps && eps < v && v < 1.0 - eps;
        let (u, v) = (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
        let (x, y) = self.local_to_tablet((u - 0.5) * a.w, (v - 0.5) * a.h);
        Some((x, y, inside))
    }

    pub fn point_in_area(&self, x: f64, y: f64) -> bool {
        let a = &self.area;
        let (s, c) = a.rot.to_radians().sin_cos();
        let (dx, dy) = (x - a.cx, y - a.cy);
        let (lx, ly) = (dx * c - dy * s, dx * s + dy * c);
        lx.abs() <= a.w / 2.0 && ly.abs() <= a.h / 2.0
    }

    pub fn to_json(&self, plugin_active: bool) -> Value {
        let a = &self.area;
        let sc = &self.screen;
        json!({
            "driver": self.driver,
            "tabletName": self.tablet_name,
            "sizeSource": self.size_source,
            "full": {"w": self.full_w, "h": self.full_h},
            "area": {"w": a.w, "h": a.h, "cx": a.cx, "cy": a.cy, "rot": a.rot},
            "screen": {"w": sc.w, "h": sc.h, "x": sc.x, "y": sc.y},
            "desktop": self.desktop.map(|(w, h)| json!({"w": w, "h": h})),
            "invert": self.invert,
            "mode": self.mode,
            "corners": self.corners(),
            "configPath": self.config_path,
            "plugin": self.driver == "otd" && plugin_active,
        })
    }
}

// ------------------------------------------------------------------ TabletDriver (hawku / Devocub)
fn xml_area(node: Option<roxmltree::Node>) -> (f64, f64, f64, f64, f64) {
    let num = |tag: &str| -> f64 {
        node.and_then(|n| n.children().find(|c| c.has_tag_name(tag)))
            .and_then(|c| c.text())
            .and_then(|t| t.trim().parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    (num("Width"), num("Height"), num("X"), num("Y"), num("Rotation"))
}

/// Devuelve el mapeo tal como lo envía TabletDriverGUI al servicio.
pub fn read_hawku(path: &Path) -> Result<Cfg, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let doc = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    let child = |tag: &str| root.children().find(|c| c.has_tag_name(tag));
    let text_of = |tag: &str| child(tag).and_then(|c| c.text()).map(|t| t.trim().to_string());
    let full = xml_area(child("TabletFullArea"));
    let area = xml_area(child("TabletArea"));
    let screen = xml_area(child("ScreenArea"));
    let desktop = xml_area(child("DesktopSize"));
    let invert = text_of("Invert").map(|t| t.eq_ignore_ascii_case("true")).unwrap_or(false);
    let auto_desktop = text_of("AutomaticDesktopSize").map(|t| t.eq_ignore_ascii_case("true")).unwrap_or(true);
    let mode = text_of("OutputMode").filter(|s| !s.is_empty()).unwrap_or_else(|| "Absolute".into());

    // Igual que MainWindow.xaml.cs: con Invert el centro se refleja y se suman 180°
    let (mut cx, mut cy, mut rot) = (area.2, area.3, area.4);
    if invert {
        cx = full.0 - area.2;
        cy = full.1 - area.3;
        rot = area.4 + 180.0;
    }
    Ok(Cfg {
        driver: "hawku",
        tablet_name: None,
        size_source: "config",
        full_w: full.0,
        full_h: full.1,
        area: Area { w: area.0, h: area.1, cx, cy, rot },
        screen: Rect { w: screen.0, h: screen.1, x: screen.2, y: screen.3 },
        desktop: if auto_desktop { None } else { Some((desktop.0, desktop.1)) },
        invert,
        mode,
        config_path: path.to_string_lossy().into_owned(),
    })
}

// ------------------------------------------------------------------ OpenTabletDriver
#[derive(Clone, Debug, PartialEq)]
pub struct PluginTablet {
    pub name: String,
    pub w: f64,
    pub h: f64,
}

fn otd_area(a: Option<&Value>) -> (f64, f64, f64, f64, f64) {
    let g = |k: &str| a.and_then(|a| a.get(k)).and_then(Value::as_f64).unwrap_or(0.0);
    (g("Width"), g("Height"), g("X"), g("Y"), g("Rotation"))
}

/// Lee el área de OTD. El tamaño real sale del plugin, o de la tabla de modelos de OTD.
pub fn read_otd(path: &Path, plugin: Option<&PluginTablet>, specs: &Value) -> Result<Cfg, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let data: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let profiles = data.get("Profiles").and_then(Value::as_array).cloned().unwrap_or_default();
    let has_abs = |p: &Value| p.get("AbsoluteModeSettings").map(|v| !v.is_null()).unwrap_or(false);
    let want = plugin.map(|p| p.name.as_str());
    let prof = profiles
        .iter()
        .find(|p| want.is_some() && p.get("Tablet").and_then(Value::as_str) == want && has_abs(p))
        .or_else(|| {
            profiles.iter().find(|p| {
                let mode = p.pointer("/OutputMode/Path").and_then(Value::as_str).unwrap_or("");
                has_abs(p) && !mode.contains("Relative")
            })
        })
        .ok_or("No hay ningún perfil en modo absoluto en OpenTabletDriver")?;
    let name = prof.get("Tablet").and_then(Value::as_str).unwrap_or("?").to_string();
    let am = &prof["AbsoluteModeSettings"];
    let t = otd_area(am.get("Tablet"));
    let d = otd_area(am.get("Display"));

    let (full_w, full_h, source) = match plugin {
        Some(p) if p.name == name && p.w > 0.0 => (p.w, p.h, "plugin"),
        _ => match specs.get(&name) {
            Some(sp) => (
                sp.get("w").and_then(Value::as_f64).unwrap_or(0.0),
                sp.get("h").and_then(Value::as_f64).unwrap_or(0.0),
                "tabla",
            ),
            // Modelo desconocido: tableta estimada a partir del área (el plugin da el tamaño real)
            None => ((t.2 + t.0 / 2.0).max(t.0) * 1.1, (t.3 + t.1 / 2.0).max(t.1) * 1.1, "estimado"),
        },
    };
    Ok(Cfg {
        driver: "otd",
        tablet_name: Some(name),
        size_source: source,
        full_w,
        full_h,
        // OTD rota con -Rotation respecto a la convención de hawku
        area: Area { w: t.0, h: t.1, cx: t.2, cy: t.3, rot: -t.4 },
        screen: Rect { w: d.0, h: d.1, x: d.2 - d.0 / 2.0, y: d.3 - d.1 / 2.0 },
        desktop: None,
        invert: false,
        mode: "Absolute".into(),
        config_path: path.to_string_lossy().into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ejemplo_hawku() {
        let p = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../ejemplo/config.xml"));
        let c = read_hawku(p).unwrap();
        assert!(c.full_w > 0.0 && c.area.w > 0.0 && c.screen.w > 0.0);
        // El centro de la pantalla mapeada cae en el centro del área
        let (x, y, inside) = c.screen_to_tablet(c.screen.x + c.screen.w / 2.0, c.screen.y + c.screen.h / 2.0).unwrap();
        assert!((x - c.area.cx).abs() < 1e-6 && (y - c.area.cy).abs() < 1e-6 && inside);
        assert!(c.point_in_area(x, y));
    }
}
