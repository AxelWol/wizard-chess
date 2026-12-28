//! Gives the Windows program its icon and the name File Explorer and Task Manager show.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon/stonewake.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon("assets/icon/stonewake.ico")
        .set("ProductName", "Stonewake")
        .set("FileDescription", "Stonewake")
        .set("OriginalFilename", "Stonewake.exe")
        .set("LegalCopyright", "MIT licence")
        .compile()
        .expect("the Windows icon could not be added");
}
