//! settings.json (mismo formato que la versión en Python).

use serde_json::{json, Value};
use std::fs;

use crate::paths;

pub fn defaults() -> Value {
    json!({"tosu": "127.0.0.1:24050", "tosuActivado": true, "driverConfig": "", "driver": "auto",
           "otdSettings": "", "port": 7373, "udpPort": 7374, "fps": 120, "style": {}})
}

fn path() -> std::path::PathBuf {
    paths::data("settings.json")
}

/// Primera vez: crea settings.json con los valores por defecto.
pub fn ensure() {
    let dst = path();
    if dst.is_file() {
        return;
    }
    let src = paths::res("settings.default.json");
    if src.is_file() && fs::copy(&src, &dst).is_ok() {
        return;
    }
    let _ = fs::write(&dst, serde_json::to_string_pretty(&defaults()).unwrap_or_default());
}

/// Lee settings.json y completa lo que falte con los valores por defecto.
pub fn load() -> Value {
    ensure();
    let mut v = fs::read_to_string(path())
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
        .filter(Value::is_object)
        .unwrap_or_else(defaults);
    if let (Some(obj), Value::Object(def)) = (v.as_object_mut(), defaults()) {
        for (k, d) in def {
            obj.entry(k).or_insert(d);
        }
    }
    v
}

pub fn save(v: &Value) -> std::io::Result<()> {
    let p = path();
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(v).unwrap_or_default())?;
    fs::rename(&tmp, &p)
}

pub fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn int_of(v: &Value, key: &str, default: i64) -> i64 {
    v.get(key).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))).unwrap_or(default)
}
