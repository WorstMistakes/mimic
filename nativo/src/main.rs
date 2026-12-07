//! mimic: ayudante nativo para el overlay de tableta.
//!
//! Lee el área del driver (TabletDriver de hawku/Devocub u OpenTabletDriver), sigue el lápiz y lo
//! sirve en 127.0.0.1:7373 para el overlay de OBS y la página Personalizar.
//!
//! Uso:  mimic.exe                  ícono en la bandeja
//!       mimic.exe --sin-bandeja    solo el servidor
//!       mimic.exe --oculto         sin ícono ni ventanas (así arranca con Windows)
//!       mimic.exe --demo           cursor simulado y config de ejemplo
//!       mimic.exe --res <carpeta>  usa overlay/ y datos/ de esa carpeta (desarrollo)

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod counter;
mod detect;
mod driver;
mod http;
mod input;
mod paths;
mod settings;
mod state;
#[cfg(windows)]
mod tray;

use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};

static LOG: OnceLock<Mutex<std::fs::File>> = OnceLock::new();

pub fn log_line(s: &str) {
    if let Some(f) = LOG.get() {
        if let Ok(mut f) = f.lock() {
            let _ = writeln!(f, "{s}");
        }
    }
    eprintln!("{s}");
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::log_line(&format!($($arg)*)) };
}

fn dpi_aware() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
        // píxeles reales, sin escalado DPI (igual que el driver)
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let res = args.iter().position(|a| a == "--res").and_then(|i| args.get(i + 1)).map(std::path::PathBuf::from);
    let demo = has("--demo");
    let oculto = has("--oculto");
    let tray = !has("--sin-bandeja") && !oculto;

    let p = paths::init(res);
    if let Ok(mut f) = std::fs::File::create(p.data.join("mimic.log")) {
        let _ = f.write_all(b"\xEF\xBB\xBF"); // UTF-8 con BOM: el Bloc de notas muestra bien los acentos
        let _ = LOG.set(Mutex::new(f));
    }
    dpi_aware();

    let st = Arc::new(state::State::new(demo));
    let s = st.settings();
    let port = app::port_of(&s);
    if let Err(e) = http::start(st.clone(), port) {
        // Ya hay un mimic abierto (o algo usa el puerto): abrimos Personalizar y listo
        log!("El puerto {port} está ocupado ({e}): abro Personalizar del mimic que ya está abierto.");
        if !oculto {
            app::open_customize(port);
        }
        return;
    }
    log!("mimic {} listo en http://127.0.0.1:{port}/  (datos en {})", env!("CARGO_PKG_VERSION"), p.data.display());

    let udp = settings::int_of(&s, "udpPort", 7374).clamp(1, 65535) as u16;
    {
        let st = st.clone();
        std::thread::spawn(move || input::udp_loop(st, udp));
    }
    {
        let st = st.clone();
        std::thread::spawn(move || input::sample_loop(st));
    }
    {
        let st = st.clone();
        std::thread::spawn(move || input::watch_loop(st));
    }
    {
        let st = st.clone();
        std::thread::spawn(move || input::detect_bg(st));
    }
    {
        let st = st.clone();
        std::thread::spawn(move || counter::keep_installed(st));
    }

    // Primera vez: se abre Personalizar para que se vea que arrancó
    #[cfg(windows)]
    app::fix_autostart();
    let welcome = p.data.join(".bienvenida");
    if tray && !welcome.is_file() {
        let _ = std::fs::write(&welcome, "");
        // Arranca solo y escondido con Windows, para no tener que abrirlo nunca
        #[cfg(windows)]
        if !app::autostart_enabled() {
            app::toggle_autostart();
        }
        app::open_customize(port);
    }

    #[cfg(windows)]
    if tray {
        tray::run(st, port);
        return;
    }
    let _ = tray;
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}
