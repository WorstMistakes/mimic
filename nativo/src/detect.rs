//! Dónde está el driver: 1) procesos abiertos  2) lo que Windows recuerda (registro y accesos
//! directos)  3) búsqueda en discos. Igual que detect_driver_config de server.py.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const HAWKU_EXES: &[&str] = &["tabletdrivergui.exe", "tabletdriverservice.exe"];
pub const OTD_EXES: &[&str] = &["opentabletdriver.daemon.exe"];
pub const OTD_HISTORY_EXES: &[&str] = &["opentabletdriver.daemon.exe", "opentabletdriver.ux.wpf.exe"];

fn file_name_lower(p: &Path) -> String {
    p.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// De la ruta del .exe del driver saca la ruta a config/config.xml.
pub fn config_from_exe(exe: &Path) -> Option<PathBuf> {
    let d = exe.parent()?;
    // el servicio vive en bin/, la GUI en la raíz
    for base in [Some(d), d.parent()].into_iter().flatten() {
        let cand = base.join("config").join("config.xml");
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

// ------------------------------------------------------------------ procesos
#[cfg(windows)]
pub fn running_exes(names: &[&str]) -> Vec<PathBuf> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let mut pids = vec![0u32; 4096];
    let mut needed = 0u32;
    let ok = unsafe { K32EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut needed) };
    if ok == 0 {
        return vec![];
    }
    let mut found = vec![];
    for &pid in &pids[..(needed as usize / 4)] {
        if pid == 0 {
            continue;
        }
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            continue;
        }
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) };
        unsafe { CloseHandle(h) };
        if ok != 0 {
            let p = PathBuf::from(String::from_utf16_lossy(&buf[..size as usize]));
            if names.contains(&file_name_lower(&p).as_str()) {
                found.push(p);
            }
        }
    }
    found
}

#[cfg(not(windows))]
pub fn running_exes(_names: &[&str]) -> Vec<PathBuf> {
    vec![]
}

// ------------------------------------------------------------------ historial de Windows
static HISTORY: Mutex<Vec<(Vec<String>, Instant, Vec<PathBuf>)>> = Mutex::new(Vec::new());

/// Rutas de esos .exe que Windows recuerda (se guarda 30 s porque se consulta seguido).
pub fn exes_from_history(names: &[&str]) -> Vec<PathBuf> {
    let key: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    if let Ok(cache) = HISTORY.lock() {
        if let Some((_, t, v)) = cache.iter().find(|(k, _, _)| *k == key) {
            if t.elapsed() < Duration::from_secs(30) {
                return v.clone();
            }
        }
    }
    let found = read_history(names);
    if let Ok(mut cache) = HISTORY.lock() {
        cache.retain(|(k, _, _)| *k != key);
        cache.push((key, Instant::now(), found.clone()));
    }
    found
}

/// Busca rutas "X:\...\algo.exe" dentro de un texto.
fn exe_paths_in(text: &str, out: &mut Vec<String>) {
    let b = text.as_bytes();
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(".exe") {
        let end = from + i + 4;
        // retrocede hasta encontrar "X:\"
        let mut j = from + i;
        let mut start = None;
        let min = (from + i).saturating_sub(250);
        while j > min {
            j -= 1;
            let c = b[j];
            if c < 0x20 || matches!(c, b'"' | b'*' | b'?' | b'<' | b'>' | b'|') {
                break;
            }
            if c == b':' && j >= 1 && b[j - 1].is_ascii_alphabetic() && b.get(j + 1) == Some(&b'\\') {
                start = Some(j - 1);
            }
        }
        if let Some(s) = start {
            if text.is_char_boundary(s) && text.is_char_boundary(end) {
                out.push(text[s..end].to_string());
            }
        }
        from = end;
    }
}

#[cfg(windows)]
fn read_history(names: &[&str]) -> Vec<PathBuf> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let mut found: Vec<PathBuf> = vec![];
    let mut add = |s: &str| {
        let p = PathBuf::from(s.trim().trim_matches('"'));
        if names.contains(&file_name_lower(&p).as_str()) && p.is_file() && !found.contains(&p) {
            found.push(p);
        }
    };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for sub in [
        r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache",
        r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store",
        r"Software\Microsoft\Windows\CurrentVersion\Run",
    ] {
        let Ok(k) = hkcu.open_subkey(sub) else { continue };
        for (name, value) in k.enum_values().flatten() {
            let ln = name.to_lowercase();
            match ln.find(".exe") {
                Some(j) => add(&name[..j + 4]),
                None => add(&name),
            }
            let v = value.to_string();
            if let Some(j) = v.to_lowercase().find(".exe") {
                add(&v[..j + 4]);
            }
        }
    }
    // Accesos directos (.lnk): la ruta del .exe va adentro como texto
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    let progdata = std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".into());
    let dirs = [
        format!(r"{home}\Desktop"),
        format!(r"{home}\Escritorio"),
        format!(r"{appdata}\Microsoft\Windows\Start Menu\Programs"),
        format!(r"{progdata}\Microsoft\Windows\Start Menu\Programs"),
        format!(r"{home}\OneDrive\Desktop"),
        format!(r"{home}\OneDrive\Escritorio"),
    ];
    let mut stack: Vec<PathBuf> = dirs.iter().map(PathBuf::from).collect();
    let mut paths = vec![];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                stack.push(p);
            } else if file_name_lower(&p).ends_with(".lnk") {
                if let Ok(raw) = std::fs::read(&p) {
                    let raw = &raw[..raw.len().min(65536)];
                    let u16s: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                    exe_paths_in(&String::from_utf16_lossy(&u16s), &mut paths);
                    let latin: String = raw.iter().map(|&b| b as char).collect();
                    exe_paths_in(&latin, &mut paths);
                }
            }
        }
    }
    for p in paths {
        add(&p);
    }
    found
}

#[cfg(not(windows))]
fn read_history(_names: &[&str]) -> Vec<PathBuf> {
    vec![]
}

// ------------------------------------------------------------------ búsqueda en disco
const SKIP_DIRS: &[&str] = &[
    "windows", "$recycle.bin", "system volume information", "programdata", "appdata",
    "node_modules", ".git", "msocache", "recovery", "perflogs",
];

/// Busca TabletDriverGUI.exe en lugares típicos y en la raíz de cada disco (poca profundidad).
fn scan_for_driver(max_depth: usize) -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = vec![];
    if let Ok(home) = std::env::var("USERPROFILE") {
        for sub in ["Desktop", "Escritorio", "Downloads", "Descargas", "Documents", "Documentos"] {
            roots.push(Path::new(&home).join(sub));
        }
    }
    if cfg!(windows) {
        for letter in "CDEFGHIJ".chars() {
            let d = PathBuf::from(format!("{letter}:\\"));
            if d.is_dir() {
                roots.push(d);
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    for root in roots {
        let mut stack = vec![(root, 0usize)];
        while let Some((path, lvl)) = stack.pop() {
            if !seen.insert(path.to_string_lossy().to_lowercase()) {
                continue;
            }
            let Ok(rd) = std::fs::read_dir(&path) else { continue };
            for e in rd.flatten() {
                let Ok(ft) = e.file_type() else { continue };
                let name = e.file_name().to_string_lossy().to_lowercase();
                if ft.is_file() && name == "tabletdrivergui.exe" {
                    if let Some(c) = config_from_exe(&e.path()) {
                        return Some(c);
                    }
                } else if ft.is_dir() && lvl < max_depth && !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push((e.path(), lvl + 1));
                }
            }
        }
    }
    None
}

pub fn detect_hawku_config(scan: bool) -> Option<(PathBuf, &'static str)> {
    for exe in running_exes(HAWKU_EXES) {
        if let Some(c) = config_from_exe(&exe) {
            return Some((c, "driver abierto"));
        }
    }
    for exe in exes_from_history(HAWKU_EXES) {
        if let Some(c) = config_from_exe(&exe) {
            return Some((c, "historial de Windows"));
        }
    }
    if scan {
        if let Some(c) = scan_for_driver(3) {
            return Some((c, "búsqueda en disco"));
        }
    }
    None
}

/// Dónde puede estar el settings.json de OTD: carpeta portable (userdata) o AppData.
pub fn otd_settings_candidates() -> Vec<PathBuf> {
    let mut out = vec![];
    for exe in running_exes(OTD_EXES).into_iter().chain(exes_from_history(OTD_HISTORY_EXES)) {
        if let Some(d) = exe.parent() {
            out.push(d.join("userdata").join("settings.json"));
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        out.push(Path::new(&local).join("OpenTabletDriver").join("settings.json"));
    }
    if !cfg!(windows) {
        if let Ok(home) = std::env::var("HOME") {
            out.push(Path::new(&home).join(".config/OpenTabletDriver/settings.json"));
        }
    }
    out
}

pub fn find_otd_settings(override_path: &str) -> Option<PathBuf> {
    if !override_path.is_empty() && Path::new(override_path).is_file() {
        return Some(PathBuf::from(override_path));
    }
    otd_settings_candidates().into_iter().find(|c| c.is_file())
}

#[cfg(test)]
mod tests {
    #[test]
    fn rutas_en_texto() {
        let mut v = vec![];
        super::exe_paths_in("xx\u{0}C:\\Juegos\\TabletDriver\\TabletDriverGUI.exe\u{0}D:\\a b\\c.EXE", &mut v);
        assert_eq!(v, vec!["C:\\Juegos\\TabletDriver\\TabletDriverGUI.exe", "D:\\a b\\c.EXE"]);
    }
}
