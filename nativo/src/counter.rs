//! Instala el overlay como contador de tosu (carpeta static/mimic), para verlo en la lista de tosu
//! y en su overlay dentro del juego. Se actualiza solo cuando cambian los archivos.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::detect;
use crate::paths;
use crate::state::State;

const FILES: &[&str] = &["index.html", "i18n.js", "mimic.png"];
/// Archivos de versiones anteriores del contador que ya no se usan.
const OLD: &[&str] = &["juego.js"];

/// Carpeta static de tosu: la de tosu.env (STATIC_FOLDER_PATH) o "static" junto a tosu.exe.
pub fn static_dir(tosu_exe: &Path) -> Option<PathBuf> {
    let dir = tosu_exe.parent()?;
    let mut st = String::from("./static");
    if let Ok(env) = std::fs::read_to_string(dir.join("tosu.env")) {
        for line in env.lines() {
            if let Some(v) = line.trim().strip_prefix("STATIC_FOLDER_PATH=") {
                let v = v.trim().trim_matches('"');
                if !v.is_empty() {
                    st = v.to_string();
                }
            }
        }
    }
    let p = PathBuf::from(&st);
    Some(if p.is_absolute() { p } else { dir.join(st.trim_start_matches("./").trim_start_matches(".\\")) })
}

fn find_tosu() -> Option<PathBuf> {
    let names = &["tosu.exe"];
    detect::running_exes(names).into_iter().chain(detect::exes_from_history(names)).next()
}

fn metadata() -> String {
    format!(
        "Usecase: obs-overlay, ingame\r\nName: mimic\r\nVersion: {}\r\nAuthor: mim\r\nCompatibleWith: tosu\r\nResolution: 640x360\r\n\
         authorLinks: https://github.com/WorstMistakes/mimic\r\n\
         Notes: Your tablet, area and pen. Needs mimic.exe (starts hidden with Windows). Customize at http://127.0.0.1:7373/personalizar\r\n",
        env!("CARGO_PKG_VERSION")
    )
}

fn copy_if_changed(src: &Path, dst: &Path) -> std::io::Result<bool> {
    let new = std::fs::read(src)?;
    if std::fs::read(dst).map(|old| old == new).unwrap_or(false) {
        return Ok(false);
    }
    if let Some(d) = dst.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(dst, new)?;
    Ok(true)
}

/// Copia el overlay a static/mimic. Devuelve la carpeta si quedó instalado.
pub fn install(static_dir: &Path) -> std::io::Result<PathBuf> {
    let src = paths::res("overlay");
    let dst = static_dir.join("mimic");
    let mut changed = 0;
    for f in FILES {
        changed += copy_if_changed(&src.join(f), &dst.join(f))? as usize;
    }
    if let Ok(rd) = std::fs::read_dir(src.join("fonts")) {
        for e in rd.flatten() {
            changed += copy_if_changed(&e.path(), &dst.join("fonts").join(e.file_name()))? as usize;
        }
    }
    for f in OLD {
        if std::fs::remove_file(dst.join(f)).is_ok() {
            changed += 1;
        }
    }
    let meta = dst.join("metadata.txt");
    if std::fs::read_to_string(&meta).ok().as_deref() != Some(metadata().as_str()) {
        std::fs::write(&meta, metadata())?;
        changed += 1;
    }
    if changed > 0 {
        crate::log!("[tosu] contador instalado/actualizado en {} ({changed} archivos)", dst.display());
    }
    Ok(dst)
}

/// Busca tosu cada 30 s hasta encontrarlo; después revisa cada 5 min por si cambió algo.
pub fn keep_installed(_st: Arc<State>) {
    loop {
        let wait = match find_tosu().and_then(|exe| static_dir(&exe)) {
            Some(dir) => match install(&dir) {
                Ok(_) => 300,
                Err(e) => {
                    crate::log!("[tosu] no pude instalar el contador en {}: {e}", dir.display());
                    60
                }
            },
            None => 30,
        };
        std::thread::sleep(Duration::from_secs(wait));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn carpeta_static() {
        let d = std::env::temp_dir().join("mimic-test-tosu");
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::remove_file(d.join("tosu.env"));
        assert_eq!(super::static_dir(&d.join("tosu.exe")).unwrap(), d.join("static"));
        std::fs::write(d.join("tosu.env"), "DEBUG_LOG=false\nSTATIC_FOLDER_PATH=./overlays\n").unwrap();
        assert_eq!(super::static_dir(&d.join("tosu.exe")).unwrap(), d.join("overlays"));
    }
}
