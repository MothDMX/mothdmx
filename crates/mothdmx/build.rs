//! Puts MothDMX's icon (assets/mothdmx.ico) into the Windows exe, so Explorer, the taskbar and shortcuts show it.
//! Uses the resource compiler of the toolchain (`<target>-windres`, `llvm-windres` or `windres`); without one the exe
//! builds anyway, with the default icon.
//!
//! Also stamps the commit the program is built from (`MOTHDMX_COMMIT` when the build sets it, else git's HEAD) and
//! the repository it updates from (`MOTHDMX_UPDATE_REPO`, when the build names one) into it, for Update.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/mothdmx.ico");
    stamp();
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

/// `MOTHDMX_BUILT_FROM` (the commit) and `MOTHDMX_UPDATE_REPO` for `option_env!`.
fn stamp() {
    println!("cargo:rerun-if-env-changed=MOTHDMX_COMMIT");
    println!("cargo:rerun-if-env-changed=MOTHDMX_UPDATE_REPO");
    let commit = match std::env::var("MOTHDMX_COMMIT") {
        Ok(c) => c.trim().to_string(),
        Err(_) => git_head(),
    };
    println!("cargo:rustc-env=MOTHDMX_BUILT_FROM={commit}");
    let repo = std::env::var("MOTHDMX_UPDATE_REPO").unwrap_or_default();
    println!("cargo:rustc-env=MOTHDMX_UPDATE_REPO={}", repo.trim());
}

/// The checkout's commit, stamped again whenever it changes (empty without git). Changes not committed yet aren't
/// seen: a release is built with `MOTHDMX_COMMIT` from a clean checkout.
fn git_head() -> String {
    let git = |args: &[&str]| {
        Command::new("git").args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let Some(head) = git(&["rev-parse", "HEAD"]) else { return String::new() };
    // HEAD, the branch it is on and the packed refs say when the commit changes
    for name in ["HEAD", "packed-refs"].map(str::to_string).into_iter().chain(git(&["symbolic-ref", "-q", "HEAD"])) {
        if let Some(p) = git(&["rev-parse", "--git-path", &name]) {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    head
}
