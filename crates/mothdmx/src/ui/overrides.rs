//! Override buttons, the new way: a grid of big buttons that each put a look on top of everything else while on (or
//! while held). Each tile shows what its look does (the lights' colours and gobo, with badges for strobe, movement,
//! dimmer, speed and programs) and its name. "Make & edit buttons" walks through making one: set a look in Fixture
//! control, pick a button, record it, try it.
//!
//! Same data as the FreeStyler-style override buttons (`Show::buttons`: a scene each, whose first step is the look; 6 pages
//! of 30), so the Button window and the TCP codes work on the same buttons.

use super::control::{self, Look};
use super::modern as m;
use super::theme::*;
use super::windows::WindowStates;
use super::{assets, App};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::ChannelRole as R;
use mothdmx_core::sequence::{ChannelMode, OverrideButton, Sequence};

pub const PER_PAGE: usize = 30;
pub const PAGES: usize = 6;

/// The Buttons tab's own state.
#[derive(Default)]
pub struct ButtonsPanel {
    pub page: usize,
    pub editing: bool,
    pub picked: Option<usize>,
    message: Option<(String, bool)>,
}

/// What a button's look does, for its tile.
pub(super) struct Summary {
    pub look: Look,
    pub strobe: bool,
    pub moves: bool,
    pub dimmer: Option<u8>,
    pub speed: bool,
    pub program: bool,
}

/// A plain name for a colour ("Red", "Warm white").
fn colour_name(c: Color32) -> Option<&'static str> {
    let (r, g, b) = (c.r() as f32, c.g() as f32, c.b() as f32);
    let max = r.max(g).max(b);
    if max < 18.0 {
        return None;
    }
    let min = r.min(g).min(b);
    if max - min < max * 0.25 {
        return Some(if r > b + 25.0 { "Warm white" } else { "White" });
    }
    let h = egui::ecolor::Hsva::from(c).h * 360.0;
    Some(match h as u32 {
        0..=14 | 345..=360 => "Red",
        15..=40 => "Orange",
        41..=70 => "Yellow",
        71..=160 => "Green",
        161..=200 => "Cyan",
        201..=255 => "Blue",
        256..=295 => "Purple",
        _ => "Pink",
    })
}

impl Summary {
    /// The colours of the look, by name ("Red", "Red and blue", "Mixed colours").
    fn colours(&self) -> Option<String> {
        let mut names: Vec<&str> = Vec::new();
        for (c, _) in &self.look.0 {
            if let Some(n) = colour_name(*c) {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        match names.len() {
            0 => None,
            1 => Some(names[0].to_string()),
            2 => Some(format!("{} and {}", names[0], names[1].to_lowercase())),
            _ => Some("Mixed colours".into()),
        }
    }

    /// A name for a new button from what it does ("Red strobe", "Blue moving").
    fn name(&self) -> String {
        let mut n = self.colours().unwrap_or_else(|| if self.dimmer == Some(0) { "Dark".into() } else { "Look".into() });
        if self.strobe {
            n.push_str(" strobe");
        } else if self.moves {
            n.push_str(" moving");
        }
        n
    }

    /// In words, for the editor ("2 lights · red · strobe · moves").
    fn words(&self) -> String {
        let mut w = vec![format!("{} light{}", self.look.1, if self.look.1 == 1 { "" } else { "s" })];
        if let Some(c) = self.colours() {
            w.push(c.to_lowercase());
        }
        if self.look.0.iter().any(|l| l.1.is_some()) {
            w.push("gobo".into());
        }
        if self.strobe {
            w.push("strobe".into());
        }
        if self.moves {
            w.push("moves them".into());
        }
        if let Some(d) = self.dimmer {
            w.push(if d == 0 { "dark".into() } else { format!("dimmer {}%", (d as u32 * 100 + 127) / 255) });
        }
        if self.speed {
            w.push("speed".into());
        }
        if self.program {
            w.push("program".into());
        }
        w.join("  ·  ")
    }
}

/// What button `b`'s look does, or None when it has none.
pub(super) fn summary(e: &Engine, b: &OverrideButton, pics: &mut assets::Assets, ctx: &egui::Context) -> Option<Summary> {
    let seq = e.show.sequences.get(b.sequence?)?;
    let st = seq.steps.first()?;
    let mut s = Summary { look: control::look_of(e, st, pics, ctx), strobe: false, moves: false, dimmer: None, speed: false, program: false };
    for v in st.values.iter().filter(|v| v.mode != ChannelMode::Off) {
        let Some(f) = e.show.fixture(v.fixture) else { continue };
        let d = e.show.def_of(f);
        let Some(ch) = d.channels.get(v.channel) else { continue };
        match ch.role {
            R::Strobe => s.strobe |= v.value != ch.default,
            R::Shutter => s.strobe |= ch.range_of(v.value).is_some_and(|r| r.label.to_lowercase().contains("strob")),
            R::Pan | R::Tilt | R::PanFine | R::TiltFine => s.moves = true,
            R::Intensity => s.dimmer = Some(s.dimmer.unwrap_or(0).max(v.value)),
            R::PtSpeed | R::ProgramSpeed => s.speed = true,
            R::Program => s.program |= v.value != ch.default,
            _ => {}
        }
        if let Some((mc, sv, _)) = d.mode_strobe() {
            if v.channel == mc && d.same_mode(mc, v.value, sv) {
                s.strobe = true;
            }
        }
    }
    Some(s)
}

// ----------------------------------------------------------------- tile

/// A small dark round badge with a drawn symbol.
fn badge(p: &egui::Painter, c: Pos2, r: f32, draw: impl FnOnce(&egui::Painter, Pos2, f32)) {
    p.circle_filled(c, r, Color32::from_black_alpha(150));
    p.circle_stroke(c, r, Stroke::new(1.0_f32, Color32::from_white_alpha(60)));
    draw(p, c, r * 0.62);
}

fn bolt(p: &egui::Painter, c: Pos2, s: f32) {
    let pts = [(0.15, -1.0), (-0.45, 0.15), (0.05, 0.15), (-0.15, 1.0), (0.5, -0.2), (0.0, -0.2), (0.15, -1.0)];
    p.line(pts.iter().map(|&(x, y)| c + vec2(x, y) * s).collect(), Stroke::new(1.6_f32, Color32::from_rgb(0xFF, 0xD3, 0x3D)));
}

fn arrows(p: &egui::Painter, c: Pos2, s: f32) {
    let st = Stroke::new(1.5_f32, Color32::WHITE);
    for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
        let tip = c + d * s;
        let side = vec2(-d.y, d.x) * s * 0.35;
        p.line_segment([c, tip], st);
        p.line(vec![tip - d * s * 0.4 + side, tip, tip - d * s * 0.4 - side], st);
    }
}

fn chevrons(p: &egui::Painter, c: Pos2, s: f32) {
    let st = Stroke::new(1.6_f32, Color32::from_rgb(0x7F, 0xE0, 0xFF));
    for dx in [-0.45, 0.25] {
        let x = c.x + dx * s;
        p.line(vec![pos2(x - 0.3 * s, c.y - 0.6 * s), pos2(x + 0.3 * s, c.y), pos2(x - 0.3 * s, c.y + 0.6 * s)], st);
    }
}

fn sparkle(p: &egui::Painter, c: Pos2, s: f32) {
    let col = Color32::from_rgb(0xF5, 0x8B, 0xFF);
    for (a, b) in [(vec2(0.0, -1.0), vec2(0.0, 1.0)), (vec2(-1.0, 0.0), vec2(1.0, 0.0))] {
        p.add(egui::Shape::convex_polygon(vec![c + a * s, c + vec2(0.18, 0.18) * s, c + b * s, c - vec2(0.18, 0.18) * s], col, Stroke::NONE));
    }
}

/// A button tile: what its look does on top (the lights, with badges), its name and how it works under it.
/// `active` = on now, `picked` = being edited.
pub(super) fn tile(ui: &mut Ui, size: Vec2, i: usize, b: &OverrideButton, sum: Option<&Summary>, active: bool, picked: bool) -> egui::Response {
    // the text grows on bigger tiles (touch mode)
    let k = if size.y > 140.0 { size.y / 110.0 } else { 1.0 };
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let hovered = resp.hovered();
    let Some(sum) = sum else {
        // an empty button
        let col = if picked { m::CHANGED } else if hovered { m::ACCENT } else { card_border() };
        p.rect_filled(r, 12.0, themed(Color32::from_rgb(0xF7, 0xF9, 0xFB)));
        p.extend(egui::Shape::dashed_line(&control::rounded_path(r.shrink(1.0), 11.0), Stroke::new(if picked { 2.0_f32 } else { 1.2_f32 }, col), 5.0, 4.0));
        p.text(r.center() - vec2(0.0, 8.0), Align2::CENTER_CENTER, "+", bold(20.0), if hovered || picked { m::ACCENT } else { faint() });
        p.text(r.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, format!("Empty  ·  {}", i + 1), m::font(11.0), faint());
        return resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    };
    if active {
        p.add(egui::Shadow { offset: [0, 0], blur: 14, spread: 1, color: Color32::from_rgba_unmultiplied(0x24, 0xA0, 0xCD, 110) }.as_shape(r, 12.0));
    }
    let (fill, stroke) = if active {
        (themed(Color32::from_rgb(0xE4, 0xF5, 0xFB)), Stroke::new(2.5_f32, m::ACCENT))
    } else if picked {
        (bg(), Stroke::new(2.5_f32, m::CHANGED))
    } else if hovered {
        (bg(), Stroke::new(1.5_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 12.0, fill, stroke, StrokeKind::Inside);
    let stage = Rect::from_min_max(r.min + vec2(6.0, 6.0), pos2(r.right() - 6.0, r.top() + (r.height() * 0.56).max(40.0)));
    control::paint_lights(p, stage, &sum.look);
    // what else it does, as badges along the bottom of the stage
    let br = 8.5;
    let mut x = stage.left() + br + 4.0;
    let y = stage.bottom() - br - 3.0;
    let mut next = |p: &egui::Painter, draw: &dyn Fn(&egui::Painter, Pos2, f32)| {
        badge(p, pos2(x, y), br, |p, c, s| draw(p, c, s));
        x += br * 2.0 + 3.0;
    };
    if sum.strobe {
        next(p, &bolt);
    }
    if sum.moves {
        next(p, &arrows);
    }
    if sum.speed {
        next(p, &chevrons);
    }
    if sum.program {
        next(p, &sparkle);
    }
    if let Some(d) = sum.dimmer {
        let pct = (d as u32 * 100 + 127) / 255;
        let t = p.layout_no_wrap(format!("{pct}%"), m::font(9.5), Color32::WHITE);
        let pill = Rect::from_min_size(pos2(x - br, y - br), vec2(t.size().x + 10.0, br * 2.0));
        p.rect_filled(pill, br, Color32::from_black_alpha(150));
        p.galley(pill.center() - t.size() / 2.0, t, Color32::WHITE);
    }
    if active {
        let on = Rect::from_min_size(pos2(stage.right() - 30.0 * k, stage.top() + 4.0), vec2(26.0, 15.0) * k);
        p.rect_filled(on, 7.5 * k, m::ACCENT);
        p.text(on.center(), Align2::CENTER_CENTER, "ON", bold(9.5 * k), Color32::WHITE);
    }
    // name, and how it works
    let name = name_of(b, i);
    let g = m::clipped(ui, &name, bold(12.5 * k), ink(), r.width() - 14.0);
    let ty = stage.bottom() + 5.0;
    p.galley(pos2(r.left() + 8.0, ty), g, ink());
    let how = format!("{}{}", if b.flash { "hold" } else { "tap on / off" }, if b.exclusive { "  ·  only one" } else { "" });
    p.text(pos2(r.left() + 8.0, r.bottom() - 7.0), Align2::LEFT_BOTTOM, how, m::font(10.5 * k), muted());
    p.text(pos2(r.right() - 8.0, r.bottom() - 7.0), Align2::RIGHT_BOTTOM, format!("{}", i + 1), m::font(10.5 * k), faint());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A button's name ("Button 7" when it has none).
pub(super) fn name_of(b: &OverrideButton, i: usize) -> String {
    if b.label.trim().is_empty() { format!("Button {}", i + 1) } else { b.label.clone() }
}

// ----------------------------------------------------------------- grid

/// Page pills; returns the page picked. A dot marks pages with a button on.
fn pages(ui: &mut Ui, e: &Engine, page: &mut usize) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        ui.label(egui::RichText::new("Page").font(m::font(12.0)).color(muted()));
        for pg in 0..PAGES {
            let on = (pg * PER_PAGE..(pg + 1) * PER_PAGE).any(|i| e.buttons.get(i).is_some_and(|b| b.active));
            let r = m::pill_sized(ui, &format!("{}", pg + 1), *page == pg, 34.0);
            if on {
                ui.painter().circle_filled(r.rect.right_top() + vec2(-5.0, 5.0), 3.5, m::ACCENT);
            }
            if r.clicked() {
                *page = pg;
            }
        }
    });
}

/// The buttons of `page` as tiles, `cols` wide (0 = fit the width). In play mode a tap fires a button (a "hold"
/// button stays on while the mouse is down); in edit mode a tap picks it. Returns the button tapped in edit mode.
pub(super) fn grid(ui: &mut Ui, e: &mut Engine, s: &mut WindowStates, pics: &mut assets::Assets, page: usize, editing: bool, picked: Option<usize>, min_w: f32) -> Option<usize> {
    let ctx = ui.ctx().clone();
    let gap = 10.0;
    let avail = ui.available_width();
    let cols = ((avail + gap) / (min_w + gap)).floor().clamp(2.0, 12.0) as usize;
    let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let h = (w * 0.8).clamp(96.0, 136.0);
    let first = page * PER_PAGE;
    let infos: Vec<(usize, OverrideButton, Option<Summary>, bool)> = (first..first + PER_PAGE)
        .filter_map(|i| {
            let b = e.show.buttons.get(i)?.clone();
            let sum = summary(e, &b, pics, &ctx);
            Some((i, b, sum, e.buttons.get(i).is_some_and(|x| x.active)))
        })
        .collect();
    let mut tapped = None;
    for row in infos.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for (i, b, sum, active) in row {
                let resp = tile(ui, vec2(w, h), *i, b, sum.as_ref(), *active, picked == Some(*i));
                resp.context_menu(|ui| super::manage::button_menu(ui, e, *i));
                if editing {
                    if resp.clicked() {
                        tapped = Some(*i);
                    }
                    continue;
                }
                if sum.is_none() {
                    if resp.on_hover_text("Empty: press \"Make & edit buttons\" to record a look into it").clicked() {
                        tapped = Some(*i);
                    }
                    continue;
                }
                fire(ui, &resp, e, s, *i);
            }
        });
        ui.add_space(gap - ui.spacing().item_spacing.y);
    }
    tapped
}

/// A button tile pressed: a press turns it on (or toggles it), a "hold" button goes off when let go.
pub(super) fn fire(ui: &Ui, resp: &egui::Response, e: &mut Engine, s: &mut WindowStates, i: usize) {
    let down = resp.is_pointer_button_down_on() && ui.input(|inp| inp.pointer.primary_down());
    let held = s.flash_held.get(i).copied().unwrap_or(false);
    if down && !held {
        e.button_down(i);
    }
    if !down && held {
        e.button_up(i);
    }
    if let Some(h) = s.flash_held.get_mut(i) {
        *h = down;
    }
}

/// Make sure there are 6 pages of buttons.
pub(super) fn ensure_buttons(e: &mut Engine, s: &mut WindowStates) {
    if e.show.buttons.len() < PER_PAGE * PAGES {
        e.show.buttons.resize(PER_PAGE * PAGES, OverrideButton::default());
        e.resize();
    }
    s.flash_held.resize(e.show.buttons.len(), false);
}

// ----------------------------------------------------------------- the Buttons tab

/// The Buttons tab: pages of big buttons, and the editor that walks through making one.
pub fn panel(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let mut open_control = false;
    {
        let mut e = app.rt.engine.lock().unwrap();
        let s = &mut app.st;
        let bp = &mut app.buttons;
        ensure_buttons(&mut e, s);
        super::live::header(ui, "Override buttons", "Tap a button to put its look on top of everything that is playing. Tap it again to let go. A \"hold\" button only works while you hold it down.");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            pages(ui, &e, &mut bp.page);
            ui.add_space(12.0);
            if m::pill(ui, if bp.editing { "Done editing" } else { "Make & edit buttons" }, bp.editing).clicked() {
                bp.editing = !bp.editing;
                bp.message = None;
            }
            let any_on = e.buttons.iter().any(|b| b.active);
            if m::pill_on(ui, "Let go of all buttons", false, 0.0, any_on).clicked() {
                e.disable_all_buttons();
            }
        });
        ui.add_space(4.0);
        if bp.editing {
            let picked_has = bp.picked.and_then(|i| e.show.buttons.get(i)).is_some_and(|b| b.sequence.is_some());
            let steps = [
                m::WorkStep { title: "Set up a look", hint: "Pick lights and set their colour, gobo, strobe… in Fixture control.", done: !e.programmer.is_empty() || !e.fx.is_empty() || picked_has },
                m::WorkStep { title: "Pick a button", hint: "Click a button below: an empty one, or one to change.", done: bp.picked.is_some() },
                m::WorkStep { title: "Record it", hint: "Press \"Record what's set now\" and give it a name.", done: picked_has },
                m::WorkStep { title: "Try it", hint: "Press Done editing, let go of your changes, then tap the button.", done: false },
            ];
            match m::workflow(ui, &steps) {
                Some(0) => open_control = true,
                Some(3) => {
                    bp.editing = false;
                    e.release_all();
                }
                _ => {}
            }
            ui.add_space(6.0);
        }
        let wide = ui.available_width() >= 900.0;
        let editor_w = 330.0;
        let picked = bp.picked.filter(|_| bp.editing);
        if wide && picked.is_some() {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - editor_w - 12.0);
                    if let Some(i) = grid(ui, &mut e, s, &mut app.assets, bp.page, true, picked, 150.0) {
                        bp.picked = Some(i);
                    }
                });
                ui.vertical(|ui| {
                    ui.set_width(editor_w);
                    if let Some(i) = picked {
                        editor(ui, &mut e, bp, &mut app.assets, &ctx, i);
                    }
                });
            });
        } else {
            if let Some(i) = picked {
                editor(ui, &mut e, bp, &mut app.assets, &ctx, i);
                ui.add_space(8.0);
            }
            if let Some(i) = grid(ui, &mut e, s, &mut app.assets, bp.page, bp.editing, picked, 150.0) {
                if bp.editing {
                    bp.picked = Some(i);
                } else {
                    // an empty button tapped: start making one
                    bp.editing = true;
                    bp.picked = Some(i);
                }
            }
        }
    }
    if open_control {
        app.control.show_section(control::Section::Colour);
    }
}

/// The editor card for button `i`: name, record / pick a scene, how it works, clear.
fn editor(ui: &mut Ui, e: &mut Engine, bp: &mut ButtonsPanel, pics: &mut assets::Assets, ctx: &egui::Context, i: usize) {
    let b = e.show.buttons[i].clone();
    let sum = summary(e, &b, pics, ctx);
    m::card(ui, true, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        ui.label(egui::RichText::new(format!("Button {}", i + 1)).font(bold(16.0)).color(ink()));
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Name").font(m::font(12.0)).color(muted()));
            let mut name = b.label.clone();
            if ui.add(egui::TextEdit::singleline(&mut name).hint_text("e.g. Red strobe").desired_width(ui.available_width())).changed() {
                rename(e, i, name);
            }
        });
        match &sum {
            Some(s) => m::hint(ui, &format!("What it does: {}", s.words())),
            None => m::hint(ui, "Empty. Set up a look in Fixture control, then record it here."),
        }
        ui.horizontal_wrapped(|ui| {
            let can = !e.programmer.is_empty() || !e.fx.is_empty();
            let r = m::action_on(ui, "● Record what's set now", true, can);
            if !can {
                r.on_hover_text("Nothing set yet: set up a look in Fixture control first (step 1).");
            } else if r.on_hover_text("Saves the look you set in Fixture control into this button").clicked() {
                record(e, i);
                // a name from what it does, unless the user gave one
                if b.label.trim().is_empty() {
                    let b2 = e.show.buttons[i].clone();
                    if let Some(sm) = summary(e, &b2, pics, ctx) {
                        rename(e, i, sm.name());
                    }
                }
                bp.message = Some(("Recorded. Press Done editing, let go of your changes and tap it to try.".into(), false));
            }
        });
        ui.horizontal(|ui| {
            // or use a scene that is already made
            ui.label(egui::RichText::new("or use a scene").font(m::font(12.0)).color(muted()));
            let names: Vec<String> = e.show.sequences.iter().map(|q| q.name.clone()).collect();
            egui::ComboBox::from_id_salt(("btn-scene", i))
                .selected_text(b.sequence.and_then(|q| names.get(q)).cloned().unwrap_or_else(|| "pick one…".into()))
                .width(ui.available_width().min(200.0))
                .show_ui(ui, |ui| {
                    for (q, n) in names.iter().enumerate() {
                        if ui.selectable_label(b.sequence == Some(q), n).clicked() {
                            e.show.buttons[i].sequence = Some(q);
                            if e.show.buttons[i].label.trim().is_empty() {
                                e.show.buttons[i].label = n.clone();
                            }
                        }
                    }
                });
        });
        m::sub_heading(ui, "When I tap it");
        ui.horizontal_wrapped(|ui| {
            if m::pill(ui, "On until I tap again", !b.flash).clicked() {
                e.show.buttons[i].flash = false;
            }
            if m::pill(ui, "Only while I hold it", b.flash).clicked() {
                e.show.buttons[i].flash = true;
            }
        });
        if m::pill(ui, "Turns the other buttons off", b.exclusive).on_hover_text("Only this button is on while it's on").clicked() {
            e.show.buttons[i].exclusive = !b.exclusive;
        }
        ui.horizontal_wrapped(|ui| {
            if m::pill_on(ui, "Clear this button…", false, 0.0, b.sequence.is_some() || !b.label.is_empty()).clicked() {
                super::manage::request(ui.ctx(), super::manage::Act::Delete(super::manage::Target::Button(i)));
            }
        });
        if let Some((text, warn)) = &bp.message {
            ui.label(egui::RichText::new(text).font(m::font(12.0)).color(themed(if *warn { RED } else { TEAL })));
        }
    });
}

/// Name button `i`; the scene it recorded ("Button n: name") follows.
pub(super) fn rename(e: &mut Engine, i: usize, name: String) {
    let tag = format!("Button {}:", i + 1);
    if let Some(q) = e.show.buttons[i].sequence.filter(|&q| e.show.sequences.get(q).is_some_and(|s| s.name.starts_with(&tag))) {
        e.show.sequences[q].name = format!("{tag} {name}");
    }
    e.show.buttons[i].label = name;
}

/// Record what's set now (the user's changes) into button `i`: its own scene "Button n: name", made or replaced.
fn record(e: &mut Engine, i: usize) {
    let step = e.capture_step(true, 1000, 0);
    let label = if e.show.buttons[i].label.trim().is_empty() { format!("Button {}", i + 1) } else { e.show.buttons[i].label.clone() };
    let tag = format!("Button {}:", i + 1);
    let seq = Sequence::new(format!("{tag} {label}"), vec![step]);
    match e.show.buttons[i].sequence.filter(|&q| e.show.sequences.get(q).is_some_and(|s| s.name.starts_with(&tag))) {
        Some(q) => e.show.sequences[q] = seq,
        None => {
            e.show.sequences.push(seq);
            e.show.buttons[i].sequence = Some(e.show.sequences.len() - 1);
        }
    }
    e.show.buttons[i].label = label;
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::FixtureDef;
    use mothdmx_core::show::Show;

    #[test]
    fn recording_a_button_and_what_it_shows() {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_rgb());
        let ids = show.patch_fixtures(d, 2, 0, Some(1));
        let mut e = Engine::new(show);
        let mut s = WindowStates::default();
        ensure_buttons(&mut e, &mut s);
        assert_eq!(e.show.buttons.len(), 180);
        e.selected = ids.iter().copied().collect();
        e.set_color_selected(255, 0, 0);
        record(&mut e, 4);
        let b = e.show.buttons[4].clone();
        assert_eq!(b.label, "Button 5");
        let q = b.sequence.unwrap();
        assert!(e.show.sequences[q].name.starts_with("Button 5:"));
        // recording again replaces its own scene instead of adding one
        record(&mut e, 4);
        assert_eq!(e.show.sequences.len(), 1);
        let ctx = egui::Context::default();
        let mut pics = assets::Assets::new(std::path::PathBuf::from("/nonexistent"));
        let sum = summary(&e, &b, &mut pics, &ctx).unwrap();
        assert_eq!(sum.look.1, 2);
        assert_eq!(sum.look.0[0].0, Color32::from_rgb(255, 0, 0));
        assert!(!sum.strobe && !sum.moves);
        // firing it: the look goes on top of everything
        e.release_all();
        e.button_down(4);
        let out = e.tick(0.02).to_vec();
        assert_eq!(&out[1..4], &[255, 0, 0]);
    }
}
