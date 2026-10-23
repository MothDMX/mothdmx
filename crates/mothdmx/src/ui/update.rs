//! The Update menu and window: look on GitHub for a newer MothDMX (by itself when it starts, then every few hours),
//! fetch it, put it in place of this copy and start again on the same location (`mothdmx_core::update`). Where updates
//! come from (the repository, a token for a private one) is kept per computer in the start-up file.

use super::ai::Job;
use super::assets::Art;
use super::modern;
use super::theme::*;
use super::widgets::tool_window;
use super::{App, LocSwitch};
use eframe::egui::{self, vec2, RichText, Ui};
use mothdmx_core::update::{self, Checked, Installed, Source, Status, UpdateSettings};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The first look after start (the location and the output start first).
const FIRST_LOOK: Duration = Duration::from_secs(8);
/// Then every so often while MothDMX runs.
const LOOK_EVERY: Duration = Duration::from_secs(6 * 3600);

/// The commit this copy was built from (stamped by build.rs).
pub fn built_from() -> Option<&'static str> {
    option_env!("MOTHDMX_BUILT_FROM").map(str::trim).filter(|c| !c.is_empty())
}

/// The repository this build updates from, when the build names one.
fn built_for() -> Option<&'static str> {
    option_env!("MOTHDMX_UPDATE_REPO").map(str::trim).filter(|r| !r.is_empty())
}

fn short(commit: &str) -> &str {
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

enum Work {
    Idle,
    Checking(Job<Checked>),
    Fetching { job: Job<Installed>, got: Arc<AtomicU64>, total: u64 },
    /// The new version is in place: restarting, or waiting for the user to restart.
    Ready(Installed),
}

pub struct UpdateUi {
    pub settings: UpdateSettings,
    saved: UpdateSettings,
    show_token: bool,
    work: Work,
    /// What the last look found.
    found: Option<Checked>,
    problem: Option<String>,
    /// When the last look finished, and when MothDMX started (for the looks it makes by itself).
    looked: Option<Instant>,
    started: Instant,
    /// The look running is one MothDMX made by itself: a problem doesn't open the window.
    quiet: bool,
    /// Update now before anything was found: update as soon as the look finds a new version.
    then_update: bool,
    /// The program to start again once this one has closed (set while closing for an update).
    pub restart: Option<PathBuf>,
    /// The restart has been asked for (the window closes, after the "save the changes?" question if there is one).
    asked: bool,
}

impl UpdateUi {
    pub fn new() -> Self {
        let settings = crate::config::AppConfig::load().update.unwrap_or_default();
        UpdateUi {
            saved: settings.clone(),
            settings,
            show_token: false,
            work: Work::Idle,
            found: None,
            problem: None,
            looked: None,
            started: Instant::now(),
            quiet: false,
            then_update: false,
            restart: None,
            asked: false,
        }
    }

    fn source(&self) -> Source {
        Source { repo: self.settings.repo_or(built_for()), token: self.settings.token.trim().to_string() }
    }

    fn busy(&self) -> bool {
        !matches!(self.work, Work::Idle)
    }

    /// A new version is waiting.
    pub fn available(&self) -> bool {
        self.found.as_ref().is_some_and(|c| c.status == Status::Available)
    }

    /// Look on GitHub (`quiet`: by itself, so a problem stays in the window).
    pub fn check(&mut self, ctx: &egui::Context, quiet: bool) {
        if self.busy() {
            return;
        }
        let src = self.source();
        self.quiet = quiet;
        self.problem = None;
        self.work = Work::Checking(Job::spawn(ctx, move || update::check(&src, built_from())));
    }

    /// Update now: fetch the new version and put it in place (looking first when nothing was found yet).
    pub fn update_now(&mut self, ctx: &egui::Context) {
        if matches!(self.work, Work::Fetching { .. } | Work::Ready(_)) {
            return;
        }
        let Some(found) = self.found.clone().filter(|c| c.status == Status::Available) else {
            self.then_update = true;
            self.check(ctx, false);
            return;
        };
        let Some(asset) = found.release.asset.clone() else {
            self.problem = Some(no_download());
            return;
        };
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                self.problem = Some(format!("MothDMX can't tell where its program is ({e})."));
                return;
            }
        };
        let (src, got, total, commit) = (self.source(), Arc::new(AtomicU64::new(0)), asset.size, found.release.commit.clone());
        let counter = got.clone();
        self.problem = None;
        let job = Job::spawn(ctx, move || {
            let zip = update::download(&src, &asset, &counter)?;
            let files = update::program_files(update::unzip(&zip)?);
            update::install(&files, &exe, &commit)
        });
        self.work = Work::Fetching { job, got, total };
    }

    /// The menu row's chip: a new version is waiting, or is being fetched.
    pub fn chip(&self) -> Option<String> {
        match &self.work {
            Work::Fetching { .. } => Some("Updating…".into()),
            Work::Ready(_) => Some("Restart to update".into()),
            _ if self.available() => Some("Update available".into()),
            _ => None,
        }
    }

    /// One line for the Update menu: this copy and what was found.
    fn note(&self) -> String {
        let here = version_words();
        match (&self.work, &self.found) {
            (Work::Checking(_), _) => format!("{here} · looking for a new version…"),
            (Work::Fetching { .. }, _) => format!("{here} · fetching the new version…"),
            (Work::Ready(_), _) => format!("{here} · the new version is ready: restart"),
            (_, Some(c)) if c.status == Status::Available => format!("{here} · a new version is ready ({})", short(&c.release.commit)),
            (_, Some(c)) if c.status == Status::UpToDate => format!("{here} · the newest version"),
            _ => here,
        }
    }
}

fn no_download() -> String {
    "The new version has no download for this computer (there is one for Windows, 64-bit).".into()
}

/// Update in the menu row.
pub fn menu(app: &mut App, ui: &mut Ui) {
    use super::ribbon::{art_item, item, note};
    ui.menu_button("Update", |ui| {
        super::ribbon::menu_style(ui);
        if art_item(ui, &mut app.assets, Art::AppIcon, "Check for updates")
            .on_hover_text("Look on GitHub for a newer version of MothDMX")
            .clicked()
        {
            app.w.update.open = true;
            app.update.check(ui.ctx(), false);
            ui.close_menu();
        }
        let tip = if app.update.available() {
            "Fetch the new version, then MothDMX starts again on the same location"
        } else {
            "Look for a new version and, when there is one, fetch it and start again on the same location"
        };
        if item(ui, "Update now").on_hover_text(tip).clicked() {
            app.w.update.open = true;
            app.update.update_now(ui.ctx());
            ui.close_menu();
        }
        ui.separator();
        if item(ui, "Update settings…").on_hover_text("Where new versions come from, and looking for them when MothDMX starts").clicked() {
            app.w.update.open = true;
            ui.close_menu();
        }
        note(ui, &app.update.note());
    });
}

/// Every frame: the looks MothDMX makes by itself, the work running, saving the settings, restarting.
pub fn tick(app: &mut App, ctx: &egui::Context) {
    let u = &mut app.update;
    if u.settings != u.saved {
        let s = u.settings.clone();
        match crate::config::AppConfig::update(|c| c.update = Some(s.clone())) {
            Ok(()) => u.saved = s,
            Err(e) => u.problem = Some(e),
        }
    }
    if u.settings.check_at_start && !u.busy() && u.restart.is_none() {
        let due = match u.looked {
            None => u.started.elapsed() > FIRST_LOOK,
            Some(t) => t.elapsed() > LOOK_EVERY,
        };
        if due {
            u.check(ctx, true);
        }
    }
    match std::mem::replace(&mut u.work, Work::Idle) {
        Work::Checking(job) => match job.poll() {
            None => u.work = Work::Checking(job),
            Some(res) => {
                u.looked = Some(Instant::now());
                match res {
                    Ok(c) => {
                        let go = u.then_update && c.status == Status::Available;
                        u.found = Some(c);
                        if go {
                            u.update_now(ctx);
                        }
                    }
                    Err(e) => {
                        if !u.quiet {
                            app.w.update.open = true;
                        }
                        u.problem = Some(e);
                    }
                }
                u.then_update = false;
            }
        },
        Work::Fetching { job, got, total } => match job.poll() {
            None => {
                u.work = Work::Fetching { job, got, total };
                ctx.request_repaint_after(Duration::from_millis(150));
            }
            Some(Ok(done)) => {
                u.restart = Some(done.program.clone());
                u.work = Work::Ready(done);
                restart(app, ctx);
            }
            Some(Err(e)) => {
                app.w.update.open = true;
                u.problem = Some(e);
            }
        },
        other => u.work = other,
    }
    // the "save the changes?" question was answered Cancel: stay open, the new version waits for a restart
    if app.update.asked && !app.exit_ok && app.loc_pending.is_none() {
        app.update.asked = false;
        app.update.restart = None;
    }
}

/// Close MothDMX (saving or asking first, as when closing it any other way); it starts again in `on_exit`.
fn restart(app: &mut App, ctx: &egui::Context) {
    let Work::Ready(done) = &app.update.work else { return };
    app.update.restart = Some(done.program.clone());
    app.update.asked = true;
    app.request_location(LocSwitch::Exit);
    if app.exit_ok {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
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
    let until = Instant::now() + Duration::from_secs(30);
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
    while std::path::Path::new(&format!("/proc/{pid}")).exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = until;
}

/// `--check-update` / `--update`: look (and with `install`, fetch and put in place) without opening the window, for
/// scripts on computers looked after from afar. Returns the exit code: 0 = up to date or updated, 1 = a problem,
/// 2 = a new version is waiting (`--check-update`).
pub fn from_command_line(install: bool) -> i32 {
    mothdmx_core::secret::set_key_dir(crate::config::data_dir());
    let u = UpdateUi::new();
    let src = u.source();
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
        eprintln!("{}", no_download());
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

/// The Update window.
pub fn window(app: &mut App, ctx: &egui::Context) {
    let mut st = app.w.update;
    if !st.open {
        return;
    }
    let pic = app.assets.art(ctx, Art::AppIcon);
    let mut act = None;
    let repo_shown = app.update.source().repo;
    tool_window(ctx, "update", "Update MothDMX", &mut st, vec2(480.0, 600.0), |_| {}, |ui| {
        let body = ui.max_rect();
        ui.painter().rect_filled(body, egui::CornerRadius { sw: 9, se: 9, ..Default::default() }, page());
        let inner = body.shrink2(vec2(18.0, 14.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            header(
                ui,
                &pic,
                56.0,
                "Update MothDMX",
                "New versions come from GitHub. MothDMX swaps itself for the new one and starts again on the same location.",
            );
            egui::ScrollArea::vertical().id_salt("update-body").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                act = status_card(ui, &app.update);
                settings_card(ui, &mut app.update, &repo_shown);
            });
        });
    });
    match act {
        Some(Act::Check) => app.update.check(ctx, false),
        Some(Act::Update) => app.update.update_now(ctx),
        Some(Act::Restart) => restart(app, ctx),
        None => {}
    }
    app.w.update = st;
}

/// The picture beside the title and a line under it.
fn header(ui: &mut Ui, tex: &egui::TextureHandle, size: f32, title: &str, hint: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
        super::assets::paint_fit(ui.painter(), r, tex);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(title).font(bold(18.0)).color(ink()));
            ui.add(egui::Label::new(RichText::new(hint).size(12.0).color(muted())).wrap());
        });
    });
}

enum Act {
    Check,
    Update,
    Restart,
}

fn line(ui: &mut Ui, text: &str, size: f32, colour: egui::Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(size).color(colour)).wrap());
}

/// This copy, what GitHub has, and the buttons.
fn status_card(ui: &mut Ui, u: &UpdateUi) -> Option<Act> {
    let mut act = None;
    modern::card(ui, true, |ui| {
        ui.label(RichText::new("This computer has").font(bold(12.5)).color(muted()));
        line(ui, &version_words(), 15.0, ink());
        if built_from().is_none() {
            modern::hint(ui, "This copy doesn't know which version it was built from, so any release counts as new.");
        }
    });
    modern::card(ui, true, |ui| {
        match (&u.work, &u.found) {
            (Work::Checking(_), _) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    line(ui, "Looking on GitHub…", 13.5, ink());
                });
            }
            (Work::Fetching { got, total, .. }, _) => {
                let got = got.load(Ordering::Relaxed);
                let mb = |b: u64| b as f64 / 1_000_000.0;
                let (frac, text) = if *total > 0 && got >= *total {
                    (1.0, "Putting the new version in place…".to_string())
                } else if *total > 0 {
                    (got as f32 / *total as f32, format!("Fetching the new version: {:.1} of {:.1} MB", mb(got), mb(*total)))
                } else {
                    (0.0, format!("Fetching the new version: {:.1} MB", mb(got)))
                };
                line(ui, &text, 13.5, ink());
                ui.add(egui::ProgressBar::new(frac).desired_width(ui.available_width()).fill(modern::ACCENT));
                modern::hint(ui, "Keep MothDMX open. It starts again by itself when this is done.");
            }
            (Work::Ready(done), _) => {
                ui.label(RichText::new("The new version is in place").font(bold(15.0)).color(ink()));
                if u.restart.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        line(ui, "Starting again…", 13.0, ink());
                    });
                } else {
                    line(ui, "MothDMX uses it once it starts again.", 13.0, ink());
                    if modern::action(ui, "Restart now", true).clicked() {
                        act = Some(Act::Restart);
                    }
                }
                if let Some(p) = &done.previous {
                    modern::hint(ui, &format!("The copy you had is kept as {}, in case you want it back.", p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
                }
            }
            (Work::Idle, Some(c)) => match c.status {
                Status::Available => {
                    ui.label(RichText::new("A new version is ready").font(bold(15.0)).color(accent_dark()));
                    line(ui, &format!("{} · published {}", short(&c.release.commit), c.release.published), 12.5, muted());
                    if !c.release.changes.is_empty() {
                        ui.label(RichText::new("What's new").font(bold(12.5)).color(ink()));
                        for t in &c.release.changes {
                            line(ui, &format!("•  {t}"), 12.5, ink());
                        }
                        if c.release.more > 0 {
                            line(ui, &format!("…and {} more", c.release.more), 12.0, muted());
                        }
                    }
                    let can = c.release.asset.is_some();
                    if modern::action_on(ui, "Update now", true, can).clicked() {
                        act = Some(Act::Update);
                    }
                    if can {
                        modern::hint(
                            ui,
                            "MothDMX saves your location (or asks first when autosave is off), swaps itself for the new version and \
                             starts again on the same location. The lights pause for a few seconds.",
                        );
                    } else {
                        modern::hint(ui, &no_download());
                    }
                }
                Status::UpToDate => {
                    ui.label(RichText::new("You have the newest version").font(bold(15.0)).color(ink()));
                    line(ui, &format!("Published {}", c.release.published), 12.5, muted());
                }
                Status::Newer => {
                    ui.label(RichText::new("This copy is newer than the one on GitHub").font(bold(15.0)).color(ink()));
                    line(ui, &format!("GitHub has {} from {}.", short(&c.release.commit), c.release.published), 12.5, muted());
                }
            },
            (Work::Idle, None) => {
                line(ui, "Not looked yet.", 13.5, ink());
            }
        }
        if let Some(p) = &u.problem {
            line(ui, p, 12.5, themed(RED));
        }
        if matches!(u.work, Work::Idle) && ui.add(egui::Button::new("Check for updates").min_size(vec2(140.0, 28.0))).clicked() {
            act = Some(Act::Check);
        }
    });
    act
}

/// Where new versions come from.
fn settings_card(ui: &mut Ui, u: &mut UpdateUi, repo_shown: &str) {
    modern::card(ui, true, |ui| {
        ui.label(RichText::new("Where new versions come from").font(bold(12.5)).color(ink()));
        ui.label(RichText::new("GitHub repository").size(12.0).color(muted()));
        ui.add(egui::TextEdit::singleline(&mut u.settings.repo).desired_width(f32::INFINITY).hint_text(repo_shown));
        ui.label(RichText::new("Access token (only for a private repository)").size(12.0).color(muted()));
        ui.horizontal(|ui| {
            let w = ui.available_width() - 70.0;
            ui.add(egui::TextEdit::singleline(&mut u.settings.token).password(!u.show_token).desired_width(w).hint_text("github_pat_…"));
            if ui.button(if u.show_token { "Hide" } else { "Show" }).clicked() {
                u.show_token = !u.show_token;
            }
        });
        modern::hint(
            ui,
            "Make one on github.com: Settings → Developer settings → Fine-grained tokens. Give it only this repository, \
             with Contents: Read-only. It is kept encrypted on this computer.",
        );
        if modern::switch(ui, u.settings.check_at_start, "Look for new versions when MothDMX starts", true).clicked() {
            u.settings.check_at_start = !u.settings.check_at_start;
        }
        modern::hint(ui, "It only looks (and then every few hours): nothing changes until you choose Update now.");
    });
}
