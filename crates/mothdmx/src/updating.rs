//! What this build knows about itself for Update (the commit and repository build.rs stamped in), the program's
//! updater (`mothdmx_core::update::Updater`, shared by the window, the web remote and headless MothDMX), starting the
//! new version once this one closes, and `--check-update` / `--update`.

use mothdmx_core::update::{self, Status, Updater};
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

/// The commit this copy was built from (stamped by build.rs).
pub fn built_from() -> Option<&'static str> {
    option_env!("MOTHDMX_BUILT_FROM").map(str::trim).filter(|c| !c.is_empty())
}

/// The repository this build updates from, when the build names one.
fn built_for() -> Option<&'static str> {
    option_env!("MOTHDMX_UPDATE_REPO").map(str::trim).filter(|r| !r.is_empty())
}

pub fn short(commit: &str) -> &str {
    &commit[..commit.len().min(7)]
}

/// "MothDMX 0.1.0 (abc1234)".
pub fn version_words() -> String {
    let v = env!("CARGO_PKG_VERSION");
    match built_from() {
        Some(c) => format!("MothDMX {v} ({})", short(c)),
        None => format!("MothDMX {v}"),
    }
}

/// The program's updater, with the settings kept in the start-up file; the web remote finds it too.
pub fn start() -> Arc<Updater> {
    let settings = crate::config::AppConfig::load().update.unwrap_or_default();
    let u = Updater::new(settings, built_from(), built_for());
    update::set_updater(u.clone());
    u
}

/// Keep settings changed in the window or from the remote in the start-up file.
pub fn keep_settings(u: &Updater) -> Result<(), String> {
    match u.take_changed_settings() {
        Some(s) => crate::config::AppConfig::update(|c| c.update = Some(s.clone())),
        None => Ok(()),
    }
}

/// Start the new program, which waits for this one to close (`--after-update <pid>`), with the same command line.
pub fn relaunch(exe: &std::path::Path) -> std::io::Result<()> {
    let mut args: Vec<String> = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        if a == "--after-update" {
            it.next();
        } else {
            args.push(a);
        }
    }
    args.push("--after-update".into());
    args.push(std::process::id().to_string());
    let mut cmd = std::process::Command::new(exe);
    cmd.args(&args);
    if let Ok(dir) = std::env::current_dir() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(|_| ())
}

/// The new version's first moments: wait (up to half a minute) until the copy that started it has closed, so its DMX
/// interface and ports are free.
pub fn wait_for(pid: u32) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h != 0 {
            WaitForSingleObject(h, 30_000);
            CloseHandle(h);
        }
    }
    #[cfg(not(windows))]
    {
        use std::time::{Duration, Instant};
        let until = Instant::now() + Duration::from_secs(30);
        while std::path::Path::new(&format!("/proc/{pid}")).exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// `--check-update` / `--update`: look (and with `install`, fetch and put in place) without opening the window, for
/// scripts on computers looked after from afar. Returns the exit code: 0 = up to date or updated, 1 = a problem,
/// 2 = a new version is waiting (`--check-update`).
pub fn from_command_line(install: bool) -> i32 {
    mothdmx_core::secret::set_key_dir(crate::config::data_dir());
    let settings = crate::config::AppConfig::load().update.unwrap_or_default();
    let src = Updater::new(settings, built_from(), built_for()).source();
    println!("{} · updates from github.com/{}", version_words(), src.repo);
    let found = match update::check(&src, built_from()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let r = &found.release;
    match found.status {
        Status::UpToDate => {
            println!("This is the newest version ({}, published {}).", short(&r.commit), r.published);
            return 0;
        }
        Status::Newer => {
            println!("This copy is newer than the release on GitHub ({}, published {}).", short(&r.commit), r.published);
            return 0;
        }
        Status::Available => {
            println!("A new version is ready: {}, published {}.", short(&r.commit), r.published);
            for t in &r.changes {
                println!("  - {t}");
            }
            if r.more > 0 {
                println!("  ... and {} more", r.more);
            }
        }
    }
    if !install {
        return 2;
    }
    let Some(asset) = r.asset.clone() else {
        eprintln!("The new version has no download for this computer (there is one for Windows, 64-bit).");
        return 1;
    };
    let res = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| {
        println!("Fetching {} ({:.1} MB)...", asset.name, asset.size as f64 / 1_000_000.0);
        let zip = update::download(&src, &asset, &AtomicU64::new(0))?;
        update::install(&update::program_files(update::unzip(&zip)?), &exe, &r.commit)
    });
    match res {
        Ok(done) => {
            println!("Updated: {}. Start MothDMX again to use it.", done.changed.join(", "));
            if let Some(p) = done.previous {
                println!("The copy you had is kept as {}.", p.display());
            }
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
