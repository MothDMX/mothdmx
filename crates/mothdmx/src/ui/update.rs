//! The Update menu and window over the program's updater (`crate::updating`, `mothdmx_core::update::Updater`): what
//! it found, What's new, Update now, where new versions come from. Once the new version is in place the window closes
//! (saving or asking first, or as the web remote said) and `on_exit` starts it.

use super::assets::Art;
use super::modern;
use super::theme::*;
use super::widgets::tool_window;
use super::{App, LocSwitch};
use crate::updating::{short, version_words};
use eframe::egui::{self, vec2, RichText, Ui};
use mothdmx_core::update::{Leave, Phase, Status, Updater, View};
use mothdmx_web::IfUnsaved;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub struct UpdateUi {
    pub up: Arc<Updater>,
    show_token: bool,
    /// The program to start again once this one has closed (set while closing for an update).
    pub restart: Option<PathBuf>,
    /// Closing for the update was asked for: wait for the window to close (or the question to be answered Cancel).
    asked: bool,
    /// Cancel was the answer, or saving failed: the new version waits for Restart now.
    held: bool,
    /// The last problem put in front of the user (a new one opens the window).
    shown: Option<String>,
}

impl UpdateUi {
    pub fn new(up: Arc<Updater>, ctx: &egui::Context) -> Self {
        let c = ctx.clone();
        up.set_wake(move || c.request_repaint());
        UpdateUi { up, show_token: false, restart: None, asked: false, held: false, shown: None }
    }

    /// The menu row's chip: a new version is waiting, or is being fetched.
    pub fn chip(&self) -> Option<String> {
        let v = self.up.view();
        match v.phase {
            Phase::Fetching => Some("Updating…".into()),
            Phase::Ready => Some("Restart to update".into()),
            _ if v.available() => Some("Update available".into()),
            _ => None,
        }
    }
}

/// One line for the Update menu: this copy and what was found.
fn note(v: &View) -> String {
    let here = version_words();
    match (v.phase, &v.found) {
        (Phase::Checking, _) => format!("{here} · looking for a new version…"),
        (Phase::Fetching, _) => format!("{here} · fetching the new version…"),
        (Phase::Ready, _) => format!("{here} · the new version is ready: restart"),
        (_, Some(c)) if c.status == Status::Available => format!("{here} · a new version is ready ({})", short(&c.release.commit)),
        (_, Some(c)) if c.status == Status::UpToDate => format!("{here} · the newest version"),
        _ => here,
    }
}

/// Update in the menu row.
pub fn menu(app: &mut App, ui: &mut Ui) {
    use super::ribbon::{art_item, item, note as menu_note};
    ui.menu_button("Update", |ui| {
        super::ribbon::menu_style(ui);
        let v = app.update.up.view();
        if art_item(ui, &mut app.assets, Art::AppIcon, "Check for updates")
            .on_hover_text("Look on GitHub for a newer version of MothDMX")
            .clicked()
        {
            app.w.update.open = true;
            app.update.up.check(false);
            ui.close_menu();
        }
        let tip = if v.available() {
            "Fetch the new version, then MothDMX starts again on the same location"
        } else {
            "Look for a new version and, when there is one, fetch it and start again on the same location"
        };
        if item(ui, "Update now").on_hover_text(tip).clicked() {
            app.w.update.open = true;
            app.update.held = false;
            app.update.up.update_now(Leave::Ask);
            ui.close_menu();
        }
        ui.separator();
        if item(ui, "Update settings…").on_hover_text("Where new versions come from, and looking for them when MothDMX starts").clicked() {
            app.w.update.open = true;
            ui.close_menu();
        }
        menu_note(ui, &note(&v));
    });
}

/// Every frame: the looks MothDMX makes by itself, keeping the settings, a problem to show, restarting.
pub fn tick(app: &mut App, ctx: &egui::Context) {
    let up = app.update.up.clone();
    up.tick();
    if let Err(e) = crate::updating::keep_settings(&up) {
        up.problem(e);
    }
    let v = up.view();
    if matches!(v.phase, Phase::Checking | Phase::Fetching) {
        ctx.request_repaint_after(Duration::from_millis(200));
    }
    // a problem with something the user asked for (here or on the remote) shows the window
    if v.problem.is_some() && v.loud && v.problem != app.update.shown {
        app.w.update.open = true;
    }
    app.update.shown = v.problem.clone();
    if v.phase == Phase::Ready && !app.update.asked && !app.update.held {
        restart(app, ctx);
    }
    // the "save the changes?" question was answered Cancel: stay open, the new version waits for Restart now
    if app.update.asked && !app.exit_ok && app.loc_pending.is_none() {
        app.update.asked = false;
        app.update.held = true;
        app.update.restart = None;
    }
}

/// Close MothDMX for the new version: unsaved changes saved, dropped or asked about (as the remote said, else as when
/// closing it any other way); it starts again in `on_exit`.
fn restart(app: &mut App, ctx: &egui::Context) {
    let up = app.update.up.clone();
    let Some(done) = up.view().ready else { return };
    app.update.restart = Some(done.program.clone());
    app.update.asked = true;
    match up.leave() {
        Leave::Ask => app.request_location(LocSwitch::Exit),
        Leave::Save => match super::web_host::leave(app, IfUnsaved::Save) {
            Ok(()) => app.exit_ok = true,
            Err(e) => {
                up.problem(format!("The new version is in place, but the location couldn't be saved: {e}"));
                app.update.asked = false;
                app.update.held = true;
                app.update.restart = None;
                return;
            }
        },
        Leave::Discard => {
            app.discard_on_exit = true;
            app.exit_ok = true;
        }
    }
    if app.exit_ok {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// The Update window.
pub fn window(app: &mut App, ctx: &egui::Context) {
    let mut st = app.w.update;
    if !st.open {
        return;
    }
    let pic = app.assets.art(ctx, Art::AppIcon);
    let v = app.update.up.view();
    let mut settings = v.settings.clone();
    let mut act = None;
    let held = app.update.held;
    let show_token = &mut app.update.show_token;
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
                act = status_card(ui, &v, held);
                settings_card(ui, &mut settings, show_token, &v.repo);
            });
        });
    });
    app.update.up.set_settings(settings);
    match act {
        Some(Act::Check) => app.update.up.check(false),
        Some(Act::Update) => {
            app.update.held = false;
            app.update.up.update_now(Leave::Ask);
        }
        Some(Act::Restart) => {
            app.update.held = false;
            restart(app, ctx);
        }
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
fn status_card(ui: &mut Ui, v: &View, held: bool) -> Option<Act> {
    let mut act = None;
    modern::card(ui, true, |ui| {
        ui.label(RichText::new("This computer has").font(bold(12.5)).color(muted()));
        line(ui, &version_words(), 15.0, ink());
        if crate::updating::built_from().is_none() {
            modern::hint(ui, "This copy doesn't know which version it was built from, so any release counts as new.");
        }
    });
    modern::card(ui, true, |ui| {
        match (v.phase, &v.found) {
            (Phase::Checking, _) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    line(ui, "Looking on GitHub…", 13.5, ink());
                });
            }
            (Phase::Fetching, _) => {
                let mb = |b: u64| b as f64 / 1_000_000.0;
                let (frac, text) = if v.total > 0 && v.got >= v.total {
                    (1.0, "Putting the new version in place…".to_string())
                } else if v.total > 0 {
                    (v.got as f32 / v.total as f32, format!("Fetching the new version: {:.1} of {:.1} MB", mb(v.got), mb(v.total)))
                } else {
                    (0.0, format!("Fetching the new version: {:.1} MB", mb(v.got)))
                };
                line(ui, &text, 13.5, ink());
                ui.add(egui::ProgressBar::new(frac).desired_width(ui.available_width()).fill(modern::ACCENT));
                modern::hint(ui, "Keep MothDMX open. It starts again by itself when this is done.");
            }
            (Phase::Ready, _) => {
                ui.label(RichText::new("The new version is in place").font(bold(15.0)).color(ink()));
                if held {
                    line(ui, "MothDMX uses it once it starts again.", 13.0, ink());
                    if modern::action(ui, "Restart now", true).clicked() {
                        act = Some(Act::Restart);
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        line(ui, "Starting again…", 13.0, ink());
                    });
                }
                if let Some(p) = v.ready.as_ref().and_then(|d| d.previous.as_ref()) {
                    modern::hint(ui, &format!("The copy you had is kept as {}, in case you want it back.", p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
                }
            }
            (Phase::Idle, Some(c)) => match c.status {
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
                        modern::hint(ui, "The new version has no download for this computer (there is one for Windows, 64-bit).");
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
            (Phase::Idle, None) => {
                line(ui, "Not looked yet.", 13.5, ink());
            }
        }
        if let Some(p) = &v.problem {
            line(ui, p, 12.5, themed(RED));
        }
        if v.phase == Phase::Idle && ui.add(egui::Button::new("Check for updates").min_size(vec2(140.0, 28.0))).clicked() {
            act = Some(Act::Check);
        }
    });
    act
}

/// Where new versions come from.
fn settings_card(ui: &mut Ui, s: &mut mothdmx_core::update::UpdateSettings, show_token: &mut bool, repo_shown: &str) {
    modern::card(ui, true, |ui| {
        ui.label(RichText::new("Where new versions come from").font(bold(12.5)).color(ink()));
        ui.label(RichText::new("GitHub repository").size(12.0).color(muted()));
        ui.add(egui::TextEdit::singleline(&mut s.repo).desired_width(f32::INFINITY).hint_text(repo_shown));
        ui.label(RichText::new("Access token (only for a private repository)").size(12.0).color(muted()));
        ui.horizontal(|ui| {
            let w = ui.available_width() - 70.0;
            ui.add(egui::TextEdit::singleline(&mut s.token).password(!*show_token).desired_width(w).hint_text("github_pat_…"));
            if ui.button(if *show_token { "Hide" } else { "Show" }).clicked() {
                *show_token = !*show_token;
            }
        });
        modern::hint(
            ui,
            "Make one on github.com: Settings → Developer settings → Fine-grained tokens. Give it only this repository, \
             with Contents: Read-only. It is kept encrypted on this computer, and only set here (never from the remote).",
        );
        if modern::switch(ui, s.check_at_start, "Look for new versions when MothDMX starts", true).clicked() {
            s.check_at_start = !s.check_at_start;
        }
        modern::hint(ui, "It only looks (and then every few hours): nothing changes until you choose Update now, here or on the phone remote.");
    });
}
