//! Locations (open / save a location by name) and About.

use super::*;
use crate::ui::assets::Art;
use crate::ui::modern::{self, ACCENT};
use egui::{RichText, TextureHandle};
use std::time::{Duration, SystemTime};

/// Where MothDMX's code lives.
const REPO: &str = "https://github.com/MothDMX/mothdmx";
/// Where people chat about MothDMX and ask for help.
pub(crate) const DISCORD: &str = "https://discord.gg/JQ5aVcgQ";

/// A saved location in the locations folder.
struct Saved {
    name: String,
    changed: Option<SystemTime>,
}

fn saved_locations(dir: &std::path::Path) -> Vec<Saved> {
    let mut v: Vec<Saved> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(|n| n.to_string())?;
                    Some(Saved { name, changed: e.metadata().ok().and_then(|m| m.modified().ok()) })
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|l| l.name.to_lowercase());
    v
}

/// "Changed 5 minutes ago", "Changed yesterday", "Changed on 3 March 2026".
pub(super) fn when(t: SystemTime, now: SystemTime) -> String {
    let ago = now.duration_since(t).unwrap_or(Duration::ZERO).as_secs();
    let plural = |n: u64, what: &str| format!("Changed {n} {what}{} ago", if n == 1 { "" } else { "s" });
    match ago {
        0..=59 => "Changed just now".into(),
        60..=3599 => plural(ago / 60, "minute"),
        3600..=86_399 => plural(ago / 3600, "hour"),
        86_400..=172_799 => "Changed yesterday".into(),
        172_800..=2_591_999 => plural(ago / 86_400, "day"),
        _ => {
            let days = t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0) as i64;
            let (y, m, d) = civil(days);
            const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
            format!("Changed on {d} {} {y}", MONTHS[(m - 1) as usize])
        }
    }
}

/// The date of a day counted from 1 January 1970 (Howard Hinnant's algorithm).
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// One saved location as a card: name, when it changed, "Open now" when it is the one open.
fn location_card(ui: &mut Ui, l: &Saved, selected: bool, open_now: bool, now: SystemTime) -> egui::Response {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 52.0), Sense::click());
    let p = ui.painter();
    let (fill, stroke) = if selected {
        (accent_soft(), Stroke::new(2.0_f32, ACCENT))
    } else if resp.hovered() {
        (bg(), Stroke::new(1.5_f32, ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 8.0, fill, stroke, StrokeKind::Inside);
    // a little house mark in the accent colour
    let c = r.left_center() + vec2(22.0, 0.0);
    let col = if selected { accent_dark() } else { muted() };
    p.add(egui::Shape::convex_polygon(vec![c + vec2(-10.0, -1.0), c + vec2(0.0, -10.0), c + vec2(10.0, -1.0)], col, Stroke::NONE));
    p.rect_filled(Rect::from_min_max(c + vec2(-7.0, -2.0), c + vec2(7.0, 9.0)), 1.0, col);
    p.rect_filled(Rect::from_min_max(c + vec2(-2.0, 3.0), c + vec2(2.0, 9.0)), 0.0, fill);
    let badge = if open_now { 76.0 } else { 0.0 };
    let g = modern::clipped(ui, &l.name, bold(13.5), ink(), w - 60.0 - badge);
    p.galley(pos2(r.left() + 44.0, r.top() + 9.0), g, ink());
    let sub = l.changed.map(|t| when(t, now)).unwrap_or_default();
    p.text(pos2(r.left() + 44.0, r.top() + 36.0), Align2::LEFT_CENTER, sub, FontId::proportional(11.5), muted());
    if open_now {
        let b = Rect::from_min_size(pos2(r.right() - 82.0, r.center().y - 11.0), vec2(70.0, 22.0));
        p.rect_filled(b, 11.0, ACCENT);
        p.text(b.center(), Align2::CENTER_CENTER, "Open now", bold(11.0), Color32::WHITE);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A picture beside a title and a line under it.
pub(super) fn header(ui: &mut Ui, tex: &TextureHandle, size: f32, title: &str, hint: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
        assets::paint_fit(ui.painter(), r, tex);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(title).font(bold(18.0)).color(ink()));
            ui.add(egui::Label::new(RichText::new(hint).size(12.0).color(muted())).wrap());
        });
    });
}

pub(super) fn locations(app: &mut App, ctx: &egui::Context) {
    let mut st = app.w.locations;
    if !st.open {
        return;
    }
    let pic = app.assets.art(ctx, Art::Location);
    let current = app.show_path.clone();
    let s = &mut app.st;
    let dir = crate::config::locations_dir();
    let files = saved_locations(&dir);
    let now = SystemTime::now();
    let mut action: Option<String> = None;
    let title = if s.loc_save { "Save location as" } else { "Open a location" };
    tool_window(ctx, "locations", title, &mut st, vec2(470.0, 540.0), |_| {}, |ui| {
        let body = ui.max_rect();
        ui.painter().rect_filled(body, egui::CornerRadius { sw: 9, se: 9, ..Default::default() }, page());
        let inner = body.shrink2(vec2(18.0, 14.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            header(
                ui,
                &pic,
                64.0,
                if s.loc_save { "Save this location" } else { "Open a location" },
                "A location keeps your lights, scenes, shows and settings for one place: home, a club, a party.",
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                if modern::pill(ui, "Open", !s.loc_save).clicked() {
                    s.loc_save = false;
                }
                if modern::pill(ui, "Save as", s.loc_save).clicked() {
                    s.loc_save = true;
                }
            });
            // the name box and the button stay at the bottom; the list takes the room left
            let list_h = (ui.available_height() - 104.0).max(80.0);
            egui::ScrollArea::vertical().id_salt("loc-list").max_height(list_h).min_scrolled_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                if files.is_empty() {
                    ui.add_space(20.0);
                    modern::hint(ui, "No saved locations yet. Type a name below and press Save.");
                }
                for l in &files {
                    let open_now = current.file_stem().and_then(|n| n.to_str()) == Some(l.name.as_str()) && current.parent() == Some(dir.as_path());
                    let resp = location_card(ui, l, s.loc_name == l.name, open_now, now);
                    if resp.clicked() {
                        s.loc_name = l.name.clone();
                    }
                    if resp.double_clicked() {
                        action = Some(l.name.clone());
                    }
                }
            });
            ui.label(RichText::new("Name").font(bold(12.5)).color(ink()));
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 110.0).max(120.0);
                let resp = ui.add(egui::TextEdit::singleline(&mut s.loc_name).desired_width(w).hint_text("e.g. Home, Club night"));
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    action = Some(s.loc_name.clone());
                }
                let ok = !s.loc_name.trim().is_empty() && (s.loc_save || files.iter().any(|l| l.name == s.loc_name.trim()));
                if modern::action_on(ui, if s.loc_save { "Save" } else { "Open" }, true, ok).clicked() {
                    action = Some(s.loc_name.clone());
                }
            });
            let exists = files.iter().any(|l| l.name == s.loc_name.trim());
            let note = match (s.loc_save, exists) {
                (true, true) => "There is already a location with this name: saving replaces it (the old one is kept as a backup).",
                (true, false) => "Saved in MothDMX's Locations folder.",
                (false, true) => "Double-click a location to open it straight away.",
                (false, false) => "Pick a location from the list.",
            };
            modern::hint(ui, note);
        });
    });
    // a name, not a path: characters Windows doesn't allow in file names become "-"
    let action = action.map(|n| n.trim().chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect::<String>());
    if let Some(name) = action.filter(|n| !n.trim().is_empty()) {
        let path = dir.join(format!("{name}.json"));
        if s.loc_save {
            app.save_show_as(path);
        } else {
            app.request_location(super::super::LocSwitch::Open(path));
        }
        st.open = false;
    }
    app.w.locations = st;
}

pub(super) fn about(app: &mut App, ctx: &egui::Context) {
    let mut st = app.w.about;
    if !st.open {
        return;
    }
    let logo = app.assets.art(ctx, Art::Logo);
    let out = app.rt.output_name();
    let status = app.status.clone();
    let mut licences = false;
    tool_window(ctx, "about", "About", &mut st, vec2(440.0, 470.0), |_| {}, |ui| {
        let body = ui.max_rect();
        let inner = body.shrink2(vec2(20.0, 16.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            let (r, _) = ui.allocate_exact_size(vec2(inner.width(), 190.0), Sense::hover());
            assets::paint_fit(ui.painter(), r, &logo);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).size(12.5).color(muted()));
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Open source DMX lighting software inspired by FreeStyler. It opens many FreeStyler fixture files \
                (.fxt), and remote control apps made for FreeStyler can play MothDMX's cues and buttons").size(13.0).color(ink()));
            ui.label(RichText::new("Free and open source under the MIT licence").size(13.0).color(ink()));
            ui.horizontal(|ui| {
                ui.label(RichText::new("Code, news and problems:").size(13.0).color(ink()));
                ui.hyperlink_to(RichText::new("github.com/MothDMX/mothdmx").size(13.0).color(accent_dark()).underline(), REPO)
                    .on_hover_text("Opens MothDMX's page on GitHub in your browser");
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Help and chat:").size(13.0).color(ink()));
                ui.hyperlink_to(RichText::new("MothDMX on Discord").size(13.0).color(accent_dark()).underline(), DISCORD)
                    .on_hover_text("Opens the MothDMX community on Discord in your browser: ask questions, share your shows");
            });
            ui.add_space(2.0);
            if modern::action(ui, "Open source licences…", false).on_hover_text("The licences of the software MothDMX is built with").clicked() {
                licences = true;
            }
            ui.add_space(4.0);
            ui.separator();
            ui.label(RichText::new(format!("DMX output: {out}")).size(12.0).color(muted()));
            if !status.is_empty() {
                ui.add(egui::Label::new(RichText::new(&status).size(12.0).color(muted())).wrap());
            }
        });
    });
    if licences {
        app.st.licences = true;
    }
    app.w.about = st;
}
