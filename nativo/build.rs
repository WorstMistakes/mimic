// Ícono y datos del .exe (solo al compilar para Windows).
fn main() {
    println!("cargo:rerun-if-changed=../assets/mimic.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../assets/mimic.ico")
            .set("ProductName", "mimic")
            .set("FileDescription", "mimic: overlay de tableta para osu!")
            .set("LegalCopyright", "MIT");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no pude poner el ícono: {e}");
        }
    }
}
