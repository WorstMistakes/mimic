//! Acciones de la app: abrir Personalizar, copiar la URL, idioma, inicio con Windows.

use serde_json::Value;

use crate::paths;
use crate::settings;

pub fn url(port: u16, path: &str) -> String {
    format!("http://127.0.0.1:{port}/{path}")
}

/// Idioma: el elegido en Personalizar, o el de Windows si está en automático.
pub fn lang(s: &Value) -> &'static str {
    match s.pointer("/style/idioma").and_then(Value::as_str) {
        Some("es") => return "es",
        Some("en") => return "en",
        _ => {}
    }
    #[cfg(windows)]
    {
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        if id & 0x3ff == 0x0a {
            return "es";
        }
        "en"
    }
    #[cfg(not(windows))]
    {
        if std::env::var("LANG").unwrap_or_default().starts_with("es") { "es" } else { "en" }
    }
}

pub fn t<'a>(s: &Value, es: &'a str, en: &'a str) -> &'a str {
    if lang(s) == "es" { es } else { en }
}

#[cfg(windows)]
fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000)
}

/// Edge (viene con Windows) o Chrome, para abrir Personalizar como ventana propia.
#[cfg(windows)]
fn app_browser() -> Option<std::path::PathBuf> {
    for var in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        let Ok(base) = std::env::var(var) else { continue };
        for rel in [r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe"] {
            let p = std::path::Path::new(&base).join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Abre Personalizar en una ventana de mimic (sin pestañas ni barra de direcciones).
pub fn open_customize(port: u16) {
    let u = url(port, "personalizar");
    #[cfg(windows)]
    {
        if let Some(exe) = app_browser() {
            let perfil = paths::data("ventana");
            let ok = hidden(&mut std::process::Command::new(exe))
                .args([
                    format!("--app={u}"),
                    format!("--user-data-dir={}", perfil.display()),
                    "--window-size=1440,900".into(),
                    "--no-first-run".into(),
                    "--no-default-browser-check".into(),
                    "--disable-sync".into(),
                ])
                .spawn()
                .is_ok();
            if ok {
                return;
            }
        }
        let _ = hidden(&mut std::process::Command::new("cmd")).args(["/c", "start", "", &u]).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(u).spawn();
    }
}

pub fn copy_obs_url(port: u16) {
    let u = url(port, "");
    #[cfg(windows)]
    {
        let _ = hidden(&mut std::process::Command::new("powershell"))
            .args(["-NoProfile", "-Command", &format!("Set-Clipboard -Value '{u}'")])
            .status();
    }
    #[cfg(not(windows))]
    let _ = u;
}

// Iniciar con Windows: una entrada en HKCU\...\Run
#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
pub fn autostart_enabled() -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .and_then(|k| k.get_value::<String, _>("mimic"))
        .is_ok()
}

#[cfg(windows)]
pub fn toggle_autostart() {
    use winreg::{enums::*, RegKey};
    let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE | KEY_READ) else { return };
    if autostart_enabled() {
        let _ = k.delete_value("mimic");
    } else if let Ok(exe) = std::env::current_exe() {
        let _ = k.set_value("mimic", &format!("\"{}\" --oculto", exe.display()));
    }
}

/// Si ya estaba en el inicio de Windows (de una versión anterior), que arranque escondido y desde este exe.
#[cfg(windows)]
pub fn fix_autostart() {
    use winreg::{enums::*, RegKey};
    let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE | KEY_READ) else { return };
    let (Ok(old), Ok(exe)) = (k.get_value::<String, _>("mimic"), std::env::current_exe()) else { return };
    let new = format!("\"{}\" --oculto", exe.display());
    if old != new {
        let _ = k.set_value("mimic", &new);
    }
}

/// Texto de estado del driver para la bandeja.
pub fn driver_text(st: &crate::state::State) -> (String, bool) {
    let s = st.settings();
    let g = st.inner.lock().unwrap();
    match (&g.cfg, &g.cfg_error) {
        (Some(c), _) => {
            let name = if c.driver == "otd" { "OpenTabletDriver" } else { "TabletDriver" };
            (format!("{name}: {:.0} x {:.0} mm", c.area.w, c.area.h), true)
        }
        _ => (t(&s, "Driver: no encontrado", "Driver: not found").to_string(), false),
    }
}

pub fn port_of(s: &Value) -> u16 {
    settings::int_of(s, "port", 7373).clamp(1, 65535) as u16
}
