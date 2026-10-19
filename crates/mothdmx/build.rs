//! Puts MothDMX's icon (assets/mothdmx.ico) into the Windows exe, so Explorer, the taskbar and shortcuts show it.
//! Uses the resource compiler of the toolchain (`<target>-windres`, `llvm-windres` or `windres`); without one the exe
//! builds anyway, with the default icon.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/mothdmx.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico = dir.join("assets").join("mothdmx.ico");
    let rc = out.join("mothdmx.rc");
    let obj = out.join("mothdmx-icon.o");
    let path = ico.display().to_string().replace('\\', "/");
    std::fs::write(&rc, format!("1 ICON \"{path}\"\n")).unwrap();
    let target = std::env::var("TARGET").unwrap_or_default();
    let arch = target.split('-').next().unwrap_or("x86_64");
    let tools = [format!("{arch}-w64-mingw32-windres"), "llvm-windres".into(), "windres".into()];
    for tool in &tools {
        let ok = Command::new(tool).arg("-O").arg("coff").arg("-i").arg(&rc).arg("-o").arg(&obj).status();
        if ok.is_ok_and(|s| s.success()) {
            println!("cargo:rustc-link-arg-bins={}", obj.display());
            return;
        }
    }
    println!("cargo:warning=no windres found: mothdmx.exe gets no icon");
}
