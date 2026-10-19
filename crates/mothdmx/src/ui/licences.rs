//! Help → About → Open source licences: MothDMX's own MIT licence and the crates it is built with, each with its
//! licence text (from THIRD_PARTY_LICENSES.md, built into the program).

use super::assets::{self, Art};
use super::modern as m;
use super::theme::*;
use super::widgets::tool_window_resizable;
use super::{App, WinState};
use eframe::egui::{self, pos2, vec2, RichText};

const OURS: &str = include_str!("../../../../LICENSE");
const THEIRS: &str = include_str!("../../../../THIRD_PARTY_LICENSES.md");

#[derive(Default)]
pub struct LicencesUi {
    pub win: WinState,
    /// 0 = MothDMX's licence, 1 = what it is built with.
    tab: u8,
    filter: String,
    /// The crate whose licence text shows.
    picked: Option<usize>,
}

impl LicencesUi {
    /// `open`: show the window at start (MOTHDMX_OPEN=licences).
    pub fn new(open: bool) -> Self {
        let mut l = Self::default();
        l.win.open = open;
        l
    }

    pub fn open(&mut self) {
        self.win.open = true;
    }
}

/// A crate built into MothDMX: name, version, licence.
struct Crate {
    name: &'static str,
    version: &'static str,
    licence: &'static str,
}

fn crates() -> Vec<Crate> {
    THEIRS
        .lines()
        .filter(|l| l.starts_with("| ") && !l.starts_with("| Crate"))
        .filter_map(|l| {
            let f: Vec<&str> = l.trim_matches('|').split('|').map(str::trim).collect();
            (f.len() == 3).then(|| Crate { name: f[0], version: f[1], licence: f[2] })
        })
        .collect()
}

/// The licence texts that belong to `c` (a crate can have several: MIT and Apache, a NOTICE...).
fn texts_of(c: &Crate) -> Vec<(&'static str, &'static str)> {
    let key = format!("{} {} (", c.name, c.version);
    let mut out = Vec::new();
    let mut rest = THEIRS;
    while let Some(i) = rest.find("\n### ") {
        let head_end = rest[i + 5..].find('\n').map(|e| i + 5 + e).unwrap_or(rest.len());
        let head = &rest[i + 5..head_end];
        let body = &rest[head_end..];
        let body = body.strip_prefix("\n\n```\n").unwrap_or(body);
        let end = body.find("\n```").unwrap_or(body.len());
        if head.split(", ").any(|h| h.starts_with(&key)) {
            let file = head.split(", ").find(|h| h.starts_with(&key)).and_then(|h| h.strip_prefix(&key)).unwrap_or("");
            out.push((file.trim_end_matches(')'), &body[..end]));
        }
        rest = &rest[head_end..];
    }
    if out.is_empty() {
        out.push(("", "This crate ships no licence file: its licence is the standard text of the licence named above, with copyright held by its authors."));
        // the standard MIT text closes the "Crates without a licence file" section
        let mit = THEIRS.find("### Crates without a licence file").and_then(|i| {
            let b = THEIRS[i..].find("```\n")? + i + 4;
            Some(&THEIRS[b..b + THEIRS[b..].find("\n```")?])
        });
        if let Some(t) = mit.filter(|_| c.licence.contains("MIT")) {
            out.push(("MIT licence", t));
        }
    }
    out
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    if std::mem::take(&mut app.st.licences) {
        app.licences.open();
    }
    if !app.licences.win.open {
        return;
    }
    let mut st = app.licences.win;
    let icon = app.assets.art(ctx, Art::AppIcon);
    let l = &mut app.licences;
    tool_window_resizable(ctx, "licences", "Open source licences", &mut st, vec2(720.0, 560.0), vec2(460.0, 360.0), vec2(0.0, 0.0), |_| {}, |ui| {
        egui::Frame::default().inner_margin(egui::Margin::symmetric(14, 6)).show(ui, |ui| body(ui, l, &icon));
    });
    app.licences.win = st;
}

fn body(ui: &mut egui::Ui, l: &mut LicencesUi, icon: &egui::TextureHandle) {
    {
        let all = crates();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), egui::Sense::hover());
            assets::paint_fit(ui.painter(), r, icon);
            ui.vertical(|ui| {
                ui.label(RichText::new("MothDMX is free and open source").size(16.0).strong().color(ink()));
                ui.label(RichText::new(format!("MIT licence. Built with {} open source crates, each under its own licence.", all.len())).color(muted()));
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if m::pill(ui, "MothDMX's licence", l.tab == 0).clicked() {
                l.tab = 0;
            }
            if m::pill(ui, "Built with", l.tab == 1).clicked() {
                l.tab = 1;
            }
        });
        ui.add_space(6.0);
        if l.tab == 0 {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.label(RichText::new(OURS).monospace().size(12.0).color(ink()));
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Find").color(muted()));
            ui.add(egui::TextEdit::singleline(&mut l.filter).hint_text("crate or licence, e.g. egui or Apache").desired_width(260.0));
        });
        ui.add_space(4.0);
        let want = l.filter.to_lowercase();
        let shown: Vec<usize> = (0..all.len())
            .filter(|&i| want.is_empty() || all[i].name.to_lowercase().contains(&want) || all[i].licence.to_lowercase().contains(&want))
            .collect();
        let avail = ui.available_size();
        let list_w = (avail.x * 0.42).clamp(200.0, 320.0);
        ui.horizontal_top(|ui| {
            let down = egui::Layout::top_down(egui::Align::Min);
            ui.allocate_ui_with_layout(vec2(list_w, avail.y), down, |ui| {
                egui::ScrollArea::vertical().id_salt("crates").auto_shrink([false, false]).show_rows(ui, 34.0, shown.len(), |ui, rows| {
                    for &i in &shown[rows] {
                        let c = &all[i];
                        let on = l.picked == Some(i);
                        let r = ui.allocate_exact_size(vec2(list_w - 14.0, 32.0), egui::Sense::click()).1;
                        let p = ui.painter();
                        if on || r.hovered() {
                            p.rect_filled(r.rect, 6.0, if on { accent_soft() } else { page() });
                        }
                        let x = r.rect.left() + 8.0;
                        p.text(pos2(x, r.rect.top() + 9.0), egui::Align2::LEFT_CENTER, format!("{}  {}", c.name, c.version), egui::FontId::proportional(13.0), ink());
                        p.text(pos2(x, r.rect.top() + 23.0), egui::Align2::LEFT_CENTER, c.licence, egui::FontId::proportional(11.0), muted());
                        if r.clicked() {
                            l.picked = Some(i);
                        }
                    }
                });
            });
            ui.separator();
            ui.allocate_ui_with_layout(ui.available_size(), down, |ui| egui::ScrollArea::vertical().id_salt("text").auto_shrink([false, false]).show(ui, |ui| match l.picked.filter(|&i| i < all.len()) {
                Some(i) => {
                    let c = &all[i];
                    ui.label(RichText::new(format!("{} {}", c.name, c.version)).size(15.0).strong().color(ink()));
                    ui.label(RichText::new(c.licence).color(muted()));
                    for (file, text) in texts_of(c) {
                        ui.add_space(8.0);
                        if !file.is_empty() {
                            ui.label(RichText::new(file).strong().color(accent_dark()));
                        }
                        ui.label(RichText::new(text).monospace().size(11.5).color(ink()));
                    }
                }
                None => m::hint(ui, "Pick a crate on the left to read its licence."),
            }));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_crate_has_its_licence_text() {
        let all = crates();
        assert!(all.len() > 100, "the crate table is read");
        let egui = all.iter().find(|c| c.name == "egui").expect("egui is listed");
        assert!(texts_of(egui).iter().any(|(_, t)| t.contains("Permission is hereby granted")), "egui's MIT text is found");
        let fonts = all.iter().find(|c| c.name == "epaint_default_fonts").unwrap();
        assert!(texts_of(fonts).iter().any(|(f, _)| f.contains("OFL")), "the font licences are found");
    }
}
