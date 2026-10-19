//! The left side: every kind of light in the location as a picture card (click = pick all the lights of that kind,
//! Ctrl/Shift+click adds them or takes them out, double-click opens the Fixture control panel, right-click = the
//! Lights menu), the saved groups, and "Add lights" / "Make a fixture" at the bottom. The « button folds it to
//! pictures only (kept in egui memory).

use super::assets::{self, Art};
use super::icons::{self, Dir};
use super::modern::{self, font, ACCENT};
use super::theme::*;
use super::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Response, Sense, Stroke, StrokeKind, Ui};

const WIDE: f32 = 192.0;
const NARROW: f32 = 66.0;

/// One kind of light in the location.
struct Kind {
    def: usize,
    name: String,
    full: String,
    image: String,
    moving: bool,
    ids: Vec<u32>,
    picked: usize,
}

struct GroupRow {
    name: String,
    ids: Vec<u32>,
    picked: usize,
}

fn narrow_id() -> Id {
    Id::new("rail-narrow")
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let narrow = ctx.data_mut(|d| *d.get_persisted_mut_or_default::<bool>(narrow_id()));
    egui::SidePanel::left("rail")
        .exact_width(if narrow { NARROW } else { WIDE })
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::default().fill(page()).inner_margin(egui::Margin { left: 6, right: 6, top: 2, bottom: 8 }))
        .show(ctx, |ui| body(app, ui, narrow));
}

/// What a click does to the selection: a plain click picks just these, Ctrl/Shift+click adds them (or takes them
/// out when they are all picked already).
pub fn pick(selected: &mut std::collections::BTreeSet<u32>, ids: &[u32], add: bool) {
    if !add {
        selected.clear();
        selected.extend(ids.iter().copied());
    } else if ids.iter().all(|id| selected.contains(id)) {
        for id in ids {
            selected.remove(id);
        }
    } else {
        selected.extend(ids.iter().copied());
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn body(app: &mut App, ui: &mut Ui, narrow: bool) {
    let ctx = ui.ctx().clone();
    let (kinds, groups, total) = {
        let e = app.rt.engine.lock().unwrap();
        let mut kinds: Vec<Kind> = Vec::new();
        for f in &e.show.patch {
            match kinds.iter_mut().find(|k| k.def == f.def) {
                Some(k) => k.ids.push(f.id),
                None => {
                    let def = &e.show.library[f.def];
                    let stem = def
                        .source
                        .as_ref()
                        .and_then(|s| std::path::Path::new(s).file_stem().map(|x| x.to_string_lossy().replace('_', " ")))
                        .unwrap_or_default();
                    let name = if def.model.trim().is_empty() { stem } else { def.model.trim().to_string() };
                    let full = format!("{} {}", def.manufacturer.trim(), name).trim().to_string();
                    kinds.push(Kind { def: f.def, name, full, image: def.image.clone(), moving: icons::fallback(def) == icons::Icon::PanTilt, ids: vec![f.id], picked: 0 });
                }
            }
        }
        for k in &mut kinds {
            k.picked = k.ids.iter().filter(|id| e.selected.contains(id)).count();
        }
        let groups: Vec<GroupRow> = e
            .show
            .groups
            .iter()
            .map(|g| GroupRow { name: g.name.clone(), ids: g.fixtures.clone(), picked: g.fixtures.iter().filter(|id| e.selected.contains(id)).count() })
            .collect();
        (kinds, groups, e.show.patch.len())
    };
    let add = ui.input(|i| i.modifiers.shift || i.modifiers.ctrl || i.modifiers.command);
    let full = ui.max_rect();

    // header: title, how many lights, fold button
    let head = Rect::from_min_size(full.min, vec2(full.width(), 32.0));
    let fold = Rect::from_center_size(pos2(if narrow { head.center().x } else { head.right() - 12.0 }, head.center().y), vec2(24.0, 24.0));
    let fr = ui.interact(fold, Id::new("rail-fold"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if fr.hovered() {
        ui.painter().rect_filled(fold, 6.0, bg());
    }
    let dir = if narrow { Dir::Right } else { Dir::Left };
    icons::chevron(ui.painter(), fold.shrink(7.0), dir, 1.6, if fr.hovered() { accent_dark() } else { muted() });
    if fr.on_hover_text(if narrow { "Show the names" } else { "Pictures only (more room for the rest)" }).clicked() {
        ctx.data_mut(|d| d.insert_persisted(narrow_id(), !narrow));
    }
    if !narrow {
        let g = ui.painter().layout_no_wrap("Your lights".into(), bold(13.5), ink());
        let tw = g.size().x;
        ui.painter().galley(pos2(head.left() + 4.0, head.center().y - g.size().y / 2.0), g, ink());
        if total > 0 {
            let n = format!("{total}");
            let nw = ui.painter().layout_no_wrap(n.clone(), bold(11.0), Color32::WHITE).size().x;
            let badge = Rect::from_center_size(pos2(head.left() + 4.0 + tw + 8.0 + (nw + 12.0) / 2.0, head.center().y), vec2(nw + 12.0, 18.0));
            ui.painter().rect_filled(badge, 9.0, themed(Color32::from_rgb(0xD5, 0xDC, 0xE4)));
            ui.painter().text(badge.center(), Align2::CENTER_CENTER, n, bold(11.0), ink());
        }
    }

    // footer: add lights, make a fixture
    let foot_h = if narrow { 96.0 } else { 74.0 };
    let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - foot_h), full.max);
    let list = Rect::from_min_max(pos2(full.left(), head.bottom() + 2.0), pos2(full.right(), foot.top() - 6.0));
    let mut open_control = false;
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(list), |ui| {
        egui::ScrollArea::vertical().id_salt("rail-list").auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
            if kinds.is_empty() && !narrow {
                empty(app, ui);
            }
            for k in &kinds {
                let resp = kind_card(app, ui, k, narrow);
                if resp.clicked() {
                    pick(&mut app.rt.engine.lock().unwrap().selected, &k.ids, add);
                }
                if resp.double_clicked() {
                    open_control = true;
                }
                resp.context_menu(|ui| {
                    {
                        let mut e = app.rt.engine.lock().unwrap();
                        if !k.ids.iter().all(|id| e.selected.contains(id)) {
                            pick(&mut e.selected, &k.ids, false);
                        }
                    }
                    app.fixture_menu(ui);
                });
            }
            if !groups.is_empty() {
                ui.add_space(6.0);
                if !narrow {
                    ui.label(egui::RichText::new("Groups").font(bold(12.0)).color(muted()));
                }
                for g in &groups {
                    if group_row(app, ui, g, narrow).clicked() {
                        pick(&mut app.rt.engine.lock().unwrap().selected, &g.ids, add);
                    }
                }
            }
        });
    });
    if open_control {
        app.control.open = true;
    }
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(foot), |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
        if foot_button(app, ui, Art::AddLights, "Add lights", true, narrow)
            .on_hover_text("Add the lights you have from the library (and change their DMX addresses)")
            .clicked()
        {
            app.w.addfix.open = true;
        }
        if foot_button(app, ui, Art::MakeFixture, "Make a fixture", false, narrow)
            .on_hover_text("Fixture Creator: set up a light that isn't in the library, step by step")
            .clicked()
        {
            app.w.creator.open = true;
        }
    });
    ui.allocate_rect(full, Sense::hover());
}

/// No lights in the location yet: say what to do.
fn empty(app: &mut App, ui: &mut Ui) {
    ui.add_space(10.0);
    ui.vertical_centered(|ui| {
        let tex = app.assets.art(ui.ctx(), Art::AddLights);
        ui.add(egui::Image::new(&tex).fit_to_exact_size(vec2(56.0, 56.0)));
        ui.label(egui::RichText::new("No lights yet").font(bold(13.0)).color(ink()));
    });
    modern::hint(ui, "Press \"Add lights\" below and pick the lights you have, then set the same DMX address on each light itself.");
}

/// A kind of light: picture, name (two lines at most) and how many are picked; pale blue when all of them are.
fn kind_card(app: &mut App, ui: &mut Ui, k: &Kind, narrow: bool) -> Response {
    let w = ui.available_width();
    let h = if narrow { 56.0 } else { 58.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let n = k.ids.len();
    let all = k.picked == n;
    let some = k.picked > 0 && !all;
    let p = ui.painter();
    if !all {
        p.add(egui::Shadow { offset: [0, 1], blur: 3, spread: 0, color: Color32::from_black_alpha(14) }.as_shape(r, 8));
    }
    let (fill, stroke) = if all {
        (accent_soft(), Stroke::new(1.5_f32, ACCENT))
    } else if resp.hovered() {
        (bg(), Stroke::new(1.0_f32, ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 8.0, fill, stroke, StrokeKind::Inside);
    if some {
        // a bar on the left: some of them are picked
        p.rect_filled(Rect::from_min_size(r.min + vec2(0.0, 10.0), vec2(3.0, r.height() - 20.0)), 1.5, ACCENT);
    }
    let tex = app.assets.fixture(ui.ctx(), &k.image, k.moving);
    if narrow {
        assets::paint_fit(p, Rect::from_center_size(r.center(), vec2(40.0, 40.0)), &tex);
        let label = format!("{n}");
        let lw = p.layout_no_wrap(label.clone(), bold(10.0), Color32::WHITE).size().x;
        let badge = Rect::from_center_size(r.right_bottom() + vec2(-6.0 - (lw + 8.0) / 2.0, -11.0), vec2(lw + 8.0, 15.0));
        p.rect_filled(badge, 7.5, if k.picked > 0 { ACCENT } else { Color32::from_rgb(0x42, 0x4E, 0x5C) });
        p.text(badge.center(), Align2::CENTER_CENTER, label, bold(10.0), Color32::WHITE);
    } else {
        let pic = Rect::from_min_size(pos2(r.left() + 6.0, r.center().y - 22.0), vec2(44.0, 44.0));
        assets::paint_fit(p, pic, &tex);
        let tx = pic.right() + 8.0;
        let max_w = r.right() - 8.0 - tx;
        let mut job = egui::text::LayoutJob::simple(k.name.clone(), bold(12.5), ink(), max_w);
        job.wrap.max_rows = 2;
        job.wrap.break_anywhere = false;
        let name = p.layout_job(job);
        let (count, col) = if all && n > 1 {
            (format!("All {n} picked"), accent_dark())
        } else if all {
            ("Picked".to_string(), accent_dark())
        } else if some {
            (format!("{} of {n} picked", k.picked), accent_dark())
        } else {
            (plural(n, "light", "lights"), muted())
        };
        let cg = p.layout_no_wrap(count, font(11.5), col);
        let total = name.size().y + 1.0 + cg.size().y;
        let y = r.center().y - total / 2.0;
        let name_h = name.size().y;
        p.galley(pos2(tx, y), name, ink());
        p.galley(pos2(tx, y + name_h + 1.0), cg, col);
    }
    let tip = format!(
        "{}\nClick: pick {}. Ctrl+click: add {} (or take {} out).\nDouble-click: open the controls. Right-click: more.",
        k.full,
        if n == 1 { "it".to_string() } else { format!("all {n}") },
        if n == 1 { "it" } else { "them" },
        if n == 1 { "it" } else { "them" },
    );
    resp.on_hover_text(tip)
}

/// A saved group: click to pick its lights.
fn group_row(app: &mut App, ui: &mut Ui, g: &GroupRow, narrow: bool) -> Response {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, if narrow { 40.0 } else { 32.0 }), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let all = !g.ids.is_empty() && g.picked == g.ids.len();
    let p = ui.painter();
    let (fill, stroke) = if all {
        (accent_soft(), Stroke::new(1.5_f32, ACCENT))
    } else if resp.hovered() {
        (bg(), Stroke::new(1.0_f32, ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 8.0, fill, stroke, StrokeKind::Inside);
    let tex = app.assets.art(ui.ctx(), Art::RibbonGroups);
    if narrow {
        assets::paint_fit(p, Rect::from_center_size(r.center(), vec2(34.0, 24.0)), &tex);
    } else {
        assets::paint_fit(p, Rect::from_min_size(pos2(r.left() + 6.0, r.center().y - 10.0), vec2(28.0, 20.0)), &tex);
        let n = format!("{}", g.ids.len());
        let ng = p.layout_no_wrap(n, font(11.5), muted());
        let nw = ng.size().x;
        p.galley(pos2(r.right() - 10.0 - nw, r.center().y - ng.size().y / 2.0), ng, muted());
        let name = modern::clipped(ui, &g.name, font(12.5), ink(), r.right() - 18.0 - nw - (r.left() + 40.0));
        ui.painter().galley(pos2(r.left() + 40.0, r.center().y - name.size().y / 2.0), name, ink());
    }
    resp.on_hover_text(format!("Group \"{}\": {}. Click to pick them, Ctrl+click to add them.", g.name, plural(g.ids.len(), "light", "lights")))
}

/// "Add lights" (`primary`, filled) and "Make a fixture" at the bottom; pictures only when narrow.
fn foot_button(app: &mut App, ui: &mut Ui, art: Art, text: &str, primary: bool, narrow: bool) -> Response {
    let w = ui.available_width();
    let h = if narrow { 44.0 } else { 34.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let (fill, stroke, fg) = match (primary, resp.hovered()) {
        (true, false) => (ACCENT, ACCENT, Color32::WHITE),
        (true, true) => (Color32::from_rgb(0x1C, 0x93, 0xC2), accent_dark(), Color32::WHITE),
        (false, false) => (bg(), card_border(), ink()),
        (false, true) => (accent_soft(), ACCENT, ink()),
    };
    p.rect(r, 8.0, fill, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
    let tex = app.assets.art(ui.ctx(), art);
    if narrow {
        assets::paint_fit(p, Rect::from_center_size(r.center(), vec2(30.0, 30.0)), &tex);
        resp.on_hover_text(text)
    } else {
        let pic = Rect::from_min_size(pos2(r.left() + 8.0, r.center().y - 12.0), vec2(24.0, 24.0));
        // the picture sits on a white disc on the filled button, so its dark outline reads
        if primary {
            p.circle_filled(pic.center(), 13.0, Color32::WHITE);
        }
        assets::paint_fit(p, pic.shrink(if primary { 2.0 } else { 0.0 }), &tex);
        p.text(pos2(pic.right() + 8.0, r.center().y), Align2::LEFT_CENTER, text, bold(12.5), fg);
        resp
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// A click picks just that kind; Ctrl+click adds it, and takes it out again when all of it is picked.
    #[test]
    fn clicking_a_kind_picks_adds_and_takes_out() {
        let mut sel: BTreeSet<u32> = [1, 2].into_iter().collect();
        pick(&mut sel, &[5, 6], false);
        assert_eq!(sel, [5, 6].into_iter().collect());
        pick(&mut sel, &[1], true);
        assert_eq!(sel, [1, 5, 6].into_iter().collect());
        pick(&mut sel, &[5, 6], true);
        assert_eq!(sel, [1].into_iter().collect(), "all picked already: Ctrl+click takes them out");
        pick(&mut sel, &[1, 7], true);
        assert_eq!(sel, [1, 7].into_iter().collect(), "some picked: Ctrl+click adds the rest");
    }
}
