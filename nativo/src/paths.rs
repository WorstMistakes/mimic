//! Dónde están las cosas (igual que paths.py).
//!
//! RES  = archivos de la app (overlay/, datos/, ejemplo/). Solo lectura.
//! DATA = tus cosas (settings.json, imagenes/, perfiles/, sesiones/).
//! - App instalada: DATA = %APPDATA%\mimic, así las actualizaciones no tocan tus datos.
//! - Portable: si junto a mimic.exe hay un "portable.txt", DATA = la carpeta del exe.
//! - Desarrollo: con --res <carpeta> se usan los archivos del repo.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[allow(dead_code)]
pub struct Paths {
    pub app_dir: PathBuf,
    pub res: PathBuf,
    pub data: PathBuf,
    pub portable: bool,
}

static PATHS: OnceLock<Paths> = OnceLock::new();

pub fn init(res_override: Option<PathBuf>) -> &'static Paths {
    PATHS.get_or_init(|| {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("mimic.exe"));
        let app_dir = exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        let res = res_override.clone().unwrap_or_else(|| app_dir.clone());
        let portable = res_override.is_some() || app_dir.join("portable.txt").is_file();
        let data = if portable {
            if res_override.is_some() { res.clone() } else { app_dir.clone() }
        } else {
            let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| app_dir.clone());
            base.join("mimic")
        };
        let _ = std::fs::create_dir_all(&data);
        Paths { app_dir, res, data, portable }
    })
}

pub fn get() -> &'static Paths {
    PATHS.get().expect("paths::init no se llamó")
}

pub fn data(rel: &str) -> PathBuf {
    get().data.join(rel)
}

pub fn res(rel: &str) -> PathBuf {
    get().res.join(rel)
}
