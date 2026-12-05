//! Ícono junto al reloj (solo Windows).

#![cfg(windows)]

use std::sync::Arc;
use std::time::{Duration, Instant};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIconBuilder, TrayIconEvent};

use crate::app;
use crate::state::State;

const PINK: [u8; 3] = [255, 95, 162];
const GREY: [u8; 3] = [110, 104, 130];
const INK: [u8; 3] = [18, 16, 26];

/// Distancia con signo a un rectángulo redondeado (para dibujar el ícono sin imágenes).
fn sd_round_rect(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hx, hy) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
    let (qx, qy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// Mismo dibujo que la versión en Python: tableta con el punto del lápiz.
pub fn make_icon(ok: bool) -> Icon {
    const W: u32 = 64;
    let bg = if ok { PINK } else { GREY };
    let wf = W as f32;
    let mut rgba = vec![0u8; (W * W * 4) as usize];
    for y in 0..W {
        for x in 0..W {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let cov = |d: f32| (0.5 - d).clamp(0.0, 1.0);
            let a_bg = cov(sd_round_rect(px, py, 0.0, 0.0, wf, wf, wf * 0.24));
            let (m, t) = (wf * 0.14, wf * 0.085);
            let d_in = sd_round_rect(px, py, m, wf * 0.24, wf - m, wf - wf * 0.24, wf * 0.12);
            let a_ring = cov(d_in.abs() - t / 2.0);
            let (cx, cy, r) = (wf * 0.56, wf * 0.47, wf * 0.1);
            let a_dot = cov(((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r);
            let a_ink = a_ring.max(a_dot);
            let i = ((y * W + x) * 4) as usize;
            for c in 0..3 {
                rgba[i + c] = (bg[c] as f32 * (1.0 - a_ink) + INK[c] as f32 * a_ink) as u8;
            }
            rgba[i + 3] = (a_bg * 255.0) as u8;
        }
    }
    Icon::from_rgba(rgba, W, W).expect("ícono")
}

fn pump_messages() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE};
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn run(st: Arc<State>, port: u16) {
    let s = st.settings();
    let tt = |es: &str, en: &str| app::t(&st.settings(), es, en).to_string();
    let status = MenuItem::new(app::driver_text(&st).0, false, None);
    let customize = MenuItem::new(tt("Personalizar…", "Customize…"), true, None);
    let copy = MenuItem::new(tt("Copiar URL para OBS", "Copy URL for OBS"), true, None);
    let sessions = MenuItem::new(tt("Abrir carpeta de sesiones", "Open sessions folder"), true, None);
    let autostart = CheckMenuItem::new(tt("Iniciar con Windows", "Start with Windows"), true, app::autostart_enabled(), None);
    let quit = MenuItem::new(tt("Salir", "Quit"), true, None);
    let menu = Menu::new();
    let _ = menu.append_items(&[
        &status,
        &PredefinedMenuItem::separator(),
        &customize,
        &copy,
        &sessions,
        &PredefinedMenuItem::separator(),
        &autostart,
        &quit,
    ]);
    let (text, ok) = app::driver_text(&st);
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(format!("mimic · {text}"))
        .with_icon(make_icon(ok))
        .build()
        .expect("no pude crear el ícono de la bandeja");
    drop(s);

    let mut last_ok = ok;
    let mut last_lang = app::lang(&st.settings());
    let mut last_refresh = Instant::now();
    let mut copied_at: Option<Instant> = None;
    loop {
        pump_messages();
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == customize.id() {
                app::open_customize(port);
            } else if ev.id == copy.id() {
                app::copy_obs_url(port);
                copy.set_text(tt("URL copiada: pegala en OBS › Fuente de navegador", "URL copied: paste it in OBS › Browser Source"));
                copied_at = Some(Instant::now());
            } else if ev.id == sessions.id() {
                app::open_sessions();
            } else if ev.id == autostart.id() {
                app::toggle_autostart();
                autostart.set_checked(app::autostart_enabled());
            } else if ev.id == quit.id() {
                return;
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } = ev {
                app::open_customize(port);
            }
        }
        if last_refresh.elapsed() > Duration::from_secs(2) {
            last_refresh = Instant::now();
            let (text, ok) = app::driver_text(&st);
            status.set_text(&text);
            let _ = tray.set_tooltip(Some(format!("mimic · {text}")));
            if ok != last_ok {
                let _ = tray.set_icon(Some(make_icon(ok)));
                last_ok = ok;
            }
            let lang = app::lang(&st.settings());
            if lang != last_lang {
                last_lang = lang;
                customize.set_text(tt("Personalizar…", "Customize…"));
                copy.set_text(tt("Copiar URL para OBS", "Copy URL for OBS"));
                sessions.set_text(tt("Abrir carpeta de sesiones", "Open sessions folder"));
                autostart.set_text(tt("Iniciar con Windows", "Start with Windows"));
                quit.set_text(tt("Salir", "Quit"));
            }
            if copied_at.map(|t| t.elapsed() > Duration::from_secs(4)).unwrap_or(false) {
                copied_at = None;
                copy.set_text(tt("Copiar URL para OBS", "Copy URL for OBS"));
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}
