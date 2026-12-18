//! Embeds Couch Bonbon's icon in the launcher exe when building for Windows, so Explorer,
//! the Start menu shortcut and the `.couch` file type can show it.
//!
//! `build.rs` runs on the build machine, so the target is read from `CARGO_CFG_TARGET_OS`
//! (not `cfg!(windows)`). If no resource compiler is found (for example a Windows lint check
//! on Linux without `windres`), the exe is built without the icon and a warning is printed.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/couch_bonbon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon/couch_bonbon.ico")
        .set("FileDescription", "Couch Bonbon")
        .set("ProductName", "Couch Bonbon")
        .set("CompanyName", "Couch Bonbon");
    if let Err(e) = res.compile() {
        println!("cargo:warning=building couch_launcher without its icon (no resource compiler?): {e}");
    }
}
