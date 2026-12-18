// Embeds the icon, manifest and version info into the exe.
// Needs windres: comes with MinGW, or with the MSVC toolchain use `rc` (see README).
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/batterytray.ico");
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") || !target.contains("gnu") {
        return; // MSVC builds: skip (icon optional)
    }
    let out = std::env::var("OUT_DIR").unwrap();
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| {
        if cfg!(windows) {
            "windres".into()
        } else {
            "x86_64-w64-mingw32-windres".into()
        }
    });
    let obj = format!("{out}/app_res.o");
    let ok = Command::new(&windres)
        .args([
            "--input",
            "assets/app.rc",
            "--output-format=coff",
            "--output",
            &obj,
            "-I",
            "assets",
        ])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bins={obj}");
    } else {
        println!("cargo:warning=windres not found; building without icon/manifest");
    }
}
