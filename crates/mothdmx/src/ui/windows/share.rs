//! Share my setup: save the location's lights, room and looks as one file for someone else, and open one you were
//! given (from the list, or dropped on the window) as a new location. What goes in and what never does is in
//! `mothdmx_core::share`.

use super::*;
use crate::ui::assets::Art;
use crate::ui::modern;
use egui::RichText;
use mothdmx_core::share::{self, Include, Summary};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// The Share my setup window's own state.
#[derive(Default)]
pub struct ShareUi {
    /// Showing "Open one I was given" (else "Share mine").
    opening: bool,
    name: String,
    note: String,
    inc: Option<Include>,
    /// The file just saved.
    saved: Option<PathBuf>,
    problem: Option<String>,
    /// Setup files found in the usual folders, and when they were looked for.
    found: Vec<Found>,
    looked: Option<Instant>,
    /// The file picked to open: what's in it, or why it can't be opened.
    picked: Option<(PathBuf, Result<Picked, String>)>,
}

impl ShareUi {
    /// Open the window on "Share mine" or on "Open one I was given".
    pub fn open_on(&mut self, opening: bool) {
        self.opening = opening;
        self.looked = None;
        self.problem = None;
    }
}

struct Found {
    path: PathBuf,
    changed: Option<SystemTime>,
}

struct Picked {
    name: String,
    note: String,
    made_with: String,
    sum: Summary,
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Where shared setups are saved: Documents\MothDMX setups (a test run with MOTHDMX_HOME keeps them inside it).
pub fn setups_dir() -> PathBuf {
    if std::env::var_os("MOTHDMX_HOME").is_none() {
        if let Some(docs) = home().map(|h| h.join("Documents")).filter(|d| d.is_dir()) {
            return docs.join("MothDMX setups");
        }
    }
    crate::config::data_dir().join("Setups")
}

/// The folders a setup someone sent is likely to be in.
fn look_in() -> Vec<PathBuf> {
    let mut v = vec![setups_dir()];
    if std::env::var_os("MOTHDMX_HOME").is_none() {
        if let Some(h) = home() {
            v.extend([h.join("Downloads"), h.join("Desktop")]);
        }
    }
    v
}

fn is_setup(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case(share::EXT))
}

fn find_setups() -> Vec<Found> {
    let mut v: Vec<Found> = look_in()
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten())
        .map(|e| e.path())
        .filter(|p| is_setup(p) && p.is_file())
        .map(|path| Found { changed: std::fs::metadata(&path).and_then(|m| m.modified()).ok(), path })
        .collect();
    v.sort_by(|a, b| b.changed.cmp(&a.changed));
    v
}

/// Read a setup file to show what's in it.
fn peek(path: &Path) -> Result<Picked, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("It can't be read: {e}"))?.len();
    if size as usize > share::MAX_BYTES {
        return Err("The file is too big to be a MothDMX setup.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("It can't be read: {e}"))?;
    let setup = share::read(&bytes).map_err(|e| e.to_string())?;
    let name = if setup.name.trim().is_empty() { stem(path) } else { setup.name.clone() };
    Ok(Picked { sum: share::summary(&setup), name, note: setup.note, made_with: setup.made_with })
}

fn stem(path: &Path) -> String {
    path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// Show the file in Explorer (the folder elsewhere).
fn show_file(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(not(windows))]
    if let Some(dir) = path.parent() {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// One switch row: what it is, with a line under it saying what that means.
fn include_row(ui: &mut Ui, on: &mut bool, label: &str, sub: &str, enabled: bool) {
    if modern::switch(ui, *on, label, enabled).clicked() && enabled {
        *on = !*on;
    }
    ui.horizontal(|ui| {
        ui.add_space(48.0);
        ui.add(egui::Label::new(RichText::new(sub).size(11.5).color(if enabled { muted() } else { faint() })).wrap());
    });
}

/// A setup file in the list: its name, where it is and when it changed.
fn setup_card(ui: &mut Ui, f: &Found, selected: bool, now: SystemTime) -> egui::Response {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 46.0), Sense::click());
    let p = ui.painter();
    let (fill, stroke) = if selected {
        (accent_soft(), Stroke::new(2.0_f32, modern::ACCENT))
    } else if resp.hovered() {
        (bg(), Stroke::new(1.5_f32, modern::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 8.0, fill, stroke, StrokeKind::Inside);
    let g = modern::clipped(ui, &stem(&f.path), bold(13.0), ink(), w - 24.0);
    p.galley(pos2(r.left() + 12.0, r.top() + 7.0), g, ink());
    let folder = f.path.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let when = f.changed.map(|t| about::when(t, now).replacen("Changed", "saved", 1)).unwrap_or_default();
    let sub = modern::clipped(ui, &format!("In {folder} · {when}"), FontId::proportional(11.5), muted(), w - 24.0);
    p.galley(pos2(r.left() + 12.0, r.top() + 26.0), sub, muted());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn share_window(app: &mut App, ctx: &egui::Context) {
    // a setup file dropped anywhere on MothDMX opens this window with it picked
    let dropped = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).find(|p| is_setup(p)));
    if let Some(path) = dropped {
        app.w.share.open = true;
        app.share.opening = true;
        app.share.picked = Some((path.clone(), peek(&path)));
    }
    let mut st = app.w.share;
    if !st.open {
        app.share.looked = None;
        return;
    }
    let pic = app.assets.art(ctx, Art::Location);
    let location = stem(&app.show_path);
    let (custom_dir, gobo_dir) = (app.custom_dir(), crate::ui::gobo_ai::dir());
    let counts = {
        let e = app.rt.engine.lock().unwrap();
        let s = &e.show;
        (
            s.patch.len(),
            s.sequences.len(),
            s.timelines.len(),
            s.autodj.taste.votes,
            s.autodj.memory.songs.len(),
            s.library.iter().filter(|d| mothdmx_core::custom::is_custom(d, &custom_dir)).count(),
        )
    };
    let (lights, scenes, shows, votes, songs, custom) = counts;
    let u = &mut app.share;
    if u.name.trim().is_empty() && !location.is_empty() {
        u.name = location.clone();
    }
    let mut inc = u.inc.unwrap_or_default();
    if u.opening && u.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
        u.found = find_setups();
        u.looked = Some(Instant::now());
        // the newest one (most likely the one just downloaded) is picked to start with
        if u.picked.is_none() {
            u.picked = u.found.first().map(|f| (f.path.clone(), peek(&f.path)));
        }
    }
    let now = SystemTime::now();
    let mut save = false;
    let mut open: Option<PathBuf> = None;
    tool_window(ctx, "share", "Share my setup", &mut st, vec2(500.0, 620.0), |_| {}, |ui| {
        let body = ui.max_rect();
        ui.painter().rect_filled(body, egui::CornerRadius { sw: 9, se: 9, ..Default::default() }, page());
        let inner = body.shrink2(vec2(18.0, 14.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            about::header(
                ui,
                &pic,
                64.0,
                if u.opening { "Open a setup you were given" } else { "Share my setup" },
                "One file with the lights, the room and the looks. A friend opens it as a new location, ready to play.",
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                if modern::pill(ui, "Share mine", !u.opening).clicked() {
                    u.opening = false;
                }
                if modern::pill(ui, "Open one I was given", u.opening).clicked() {
                    u.opening = true;
                    u.looked = None;
                }
            });
            egui::ScrollArea::vertical().id_salt("share-body").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                if u.opening {
                    open = opening(ui, u, now);
                } else {
                    save = sharing(ui, u, &mut inc, (lights, scenes, shows, votes, songs, custom));
                }
            });
        });
    });
    u.inc = Some(inc);
    if save {
        let setup = {
            let e = app.rt.engine.lock().unwrap();
            share::make(&e.show, &u.name, &u.note, inc, &custom_dir, &gobo_dir)
        };
        {
            let dir = setups_dir();
            let path = dir.join(share::file_name(&u.name));
            let res = share::to_bytes(&setup).map_err(|e| e.to_string()).and_then(|b| {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                std::fs::write(&path, b).map_err(|e| e.to_string())
            });
            match res {
                Ok(()) => (u.saved, u.problem) = (Some(path), None),
                Err(e) => (u.saved, u.problem) = (None, Some(format!("The file couldn't be saved in {}: {e}", dir.display()))),
            }
        }
    }
    if let Some(path) = open {
        st.open = false;
        u.picked = None;
        app.request_location(super::super::LocSwitch::Shared(path));
    }
    app.w.share = st;
}

/// "Share mine": the name, a note, what goes in, and Save. True when Save was pressed.
fn sharing(ui: &mut Ui, u: &mut ShareUi, inc: &mut Include, counts: (usize, usize, usize, u32, usize, usize)) -> bool {
    let (lights, scenes, shows, votes, songs, custom) = counts;
    let mut save = false;
    if lights == 0 {
        modern::hint(ui, "This location has no lights yet. Add your lights first (Setup → Add/Remove fixtures), then share it.");
    }
    ui.label(RichText::new("Name").font(bold(12.5)).color(ink()));
    ui.add(egui::TextEdit::singleline(&mut u.name).desired_width(f32::INFINITY).hint_text("e.g. Living room, Village hall"));
    ui.label(RichText::new("A note for them (optional)").font(bold(12.5)).color(ink()));
    ui.add(egui::TextEdit::multiline(&mut u.note).desired_rows(2).desired_width(f32::INFINITY).hint_text("e.g. 4 heads over the decks, PARs on the walls"));
    ui.label(RichText::new("What goes in").font(bold(12.5)).color(ink()));
    modern::card(ui, true, |ui| {
        include_row(
            ui,
            &mut true,
            &format!("Your lights and your room ({})", plural(lights, "light", "lights")),
            "Always in: which lights, their DMX addresses, where each one is, how it hangs and points, the room's shape.",
            false,
        );
        include_row(
            ui,
            &mut inc.looks,
            &format!("Scenes, shows, buttons and moves ({}, {})", plural(scenes, "scene", "scenes"), plural(shows, "show", "shows")),
            "Everything you made to play.",
            true,
        );
        include_row(ui, &mut inc.autodj, &format!("Auto DJ style and taste ({})", plural(votes as usize, "vote", "votes")), "How wild it is, its colours, and what you told it you love.", true);
        include_row(
            ui,
            &mut inc.songs,
            &format!("Looks you loved in songs ({})", plural(songs, "song", "songs")),
            "Off unless you want it: the file then lists the names of those songs.",
            songs > 0,
        );
        include_row(ui, &mut inc.gobos, "Gobo pictures you made", "So their gobos look the same. Fixtures you made in the Fixture Creator always go in.", true);
    });
    modern::card(ui, true, |ui| {
        ui.label(RichText::new("Never in the file").font(bold(12.5)).color(ink()));
        modern::hint(
            ui,
            "AI keys and settings · your DMX interface, ports and phone remote PIN · your microphone · song recognition \
             (they switch it on themselves) · folders on this computer.",
        );
        if custom > 0 {
            modern::hint(ui, &format!("{} made in the Fixture Creator go in, so the lights work for them.", plural(custom, "fixture", "fixtures")));
        }
    });
    ui.horizontal(|ui| {
        if modern::action_on(ui, "Save the file", true, lights > 0 && !u.name.trim().is_empty()).clicked() {
            save = true;
        }
        if let Some(p) = &u.saved {
            if modern::action(ui, "Show the file", false).on_hover_text(p.display().to_string()).clicked() {
                show_file(p);
            }
        }
    });
    if let Some(p) = &u.saved {
        modern::hint(ui, &format!("Saved as {}. Send it to a friend, or share it with others in the MothDMX Discord.", p.display()));
        ui.hyperlink_to(RichText::new("MothDMX on Discord").size(12.5).color(accent_dark()).underline(), about::DISCORD);
    } else {
        modern::hint(ui, &format!("It goes in {}.", setups_dir().display()));
    }
    if let Some(p) = &u.problem {
        ui.add(egui::Label::new(RichText::new(p).size(12.0).color(themed(RED))).wrap());
    }
    save
}

/// "Open one I was given": the setups found, what's in the picked one, and Open. The file to open when pressed.
fn opening(ui: &mut Ui, u: &mut ShareUi, now: SystemTime) -> Option<PathBuf> {
    let mut open = None;
    modern::hint(ui, &format!("Drag the .{} file onto MothDMX's window, or pick it here. Looked for in your Downloads, Desktop and Documents\\MothDMX setups.", share::EXT));
    if u.found.is_empty() {
        modern::card(ui, false, |ui| modern::hint(ui, "No setup files found there yet. Save the one you were sent to your Downloads, or drag it onto this window."));
    }
    for f in &u.found {
        let selected = u.picked.as_ref().is_some_and(|(p, _)| *p == f.path);
        if setup_card(ui, f, selected, now).clicked() {
            u.picked = Some((f.path.clone(), peek(&f.path)));
        }
    }
    let Some((path, picked)) = &u.picked else { return None };
    ui.add_space(4.0);
    modern::card(ui, true, |ui| match picked {
        Err(e) => {
            ui.label(RichText::new(stem(path)).font(bold(14.0)).color(ink()));
            ui.add(egui::Label::new(RichText::new(e).size(12.0).color(themed(RED))).wrap());
        }
        Ok(p) => {
            ui.label(RichText::new(&p.name).font(bold(15.0)).color(ink()));
            if !p.note.trim().is_empty() {
                ui.add(egui::Label::new(RichText::new(format!("\u{201c}{}\u{201d}", p.note.trim())).size(12.5).italics().color(ink())).wrap());
            }
            let s = &p.sum;
            let kinds: Vec<String> = s.kinds.iter().take(6).map(|(k, n)| format!("{n} × {k}")).collect();
            let more = if s.kinds.len() > 6 { ", …" } else { "" };
            modern::hint(ui, &format!("{}: {}{more}", plural(s.lights, "light", "lights"), kinds.join(", ")));
            let mut have = vec![plural(s.scenes, "scene", "scenes"), plural(s.shows, "show", "shows"), plural(s.buttons, "button", "buttons")];
            if s.moves > 0 {
                have.push(plural(s.moves, "drawn move", "drawn moves"));
            }
            modern::hint(ui, &have.join(", "));
            if s.votes > 0 {
                modern::hint(ui, &format!("Auto DJ taste from {}", plural(s.votes as usize, "vote", "votes")));
            }
            if s.songs > 0 {
                modern::hint(ui, &format!("Looks loved in {}", plural(s.songs, "song", "songs")));
            }
            if s.custom > 0 || s.gobos > 0 {
                modern::hint(
                    ui,
                    &format!(
                        "Adds {} and {} to yours (nothing of yours is replaced).",
                        plural(s.custom, "fixture", "fixtures"),
                        plural(s.gobos, "gobo picture", "gobo pictures")
                    ),
                );
            }
            if !p.made_with.is_empty() {
                ui.label(RichText::new(format!("Made with MothDMX {}", p.made_with)).size(11.0).color(faint()));
            }
            ui.add_space(2.0);
            if modern::action(ui, "Open it as a new location", true).clicked() {
                open = Some(path.clone());
            }
            modern::hint(
                ui,
                "It's saved in your Locations, so the one open now stays as it is. Your DMX interface and AI settings stay \
                 yours. Then set each light's DMX address on the light itself to match the Lights screen (or change \
                 them there).",
            );
        }
    });
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The demo rig shared and opened on another computer is the same rig, with this computer's settings left out.
    #[test]
    fn the_demo_rig_goes_round() {
        let mut show = crate::demo::demo_show();
        show.settings.web_pin = "2468".into();
        let none = Path::new("/nowhere");
        let bytes = share::to_bytes(&share::make(&show, "Demo", "", Include::default(), none, none)).unwrap();
        let dir = std::env::temp_dir().join(format!("mothdmx-share-ui-{}", std::process::id()));
        let path = dir.join(share::file_name("Demo"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let p = peek(&path).unwrap();
        assert_eq!((p.name.as_str(), p.sum.lights, p.sum.scenes), ("Demo", show.patch.len(), show.sequences.len()));
        let got = share::unpack(share::read(&bytes).unwrap(), &dir.join("c"), &dir.join("g")).unwrap();
        assert_eq!(got.show.patch, show.patch);
        assert_eq!(got.show.sequences.len(), show.sequences.len());
        assert!(got.show.settings.web_pin.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
