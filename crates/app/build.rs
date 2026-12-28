//! Menanam ikon dan informasi versi ke .exe, termasuk saat cross-compile dari Linux.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    if !cfg!(windows) {
        r.set_windres_path("x86_64-w64-mingw32-windres").set_ar_path("x86_64-w64-mingw32-ar");
    }
    r.set_icon("../../assets/icon.ico").set("ProductName", "Bernka Motion").set("FileDescription", "Bernka Motion").set("CompanyName", "Bernka").set("LegalCopyright", "MIT License");
    r.set_manifest(include_str!("app.manifest"));
    if let Err(e) = r.compile() {
        println!("cargo:warning=Ikon tidak tertanam: {e}");
    }
}
