//! Touch mode: MothDMX on a touchscreen next to the decks. One page over the whole window with big things to tap:
//! the scenes, the override buttons and the shows as big tiles, big upright faders for brightness and speed, Tap,
//! Blackout and Stop all. Switched on from Window → Touch mode, Setup → Screen ("Try touch mode"), or by itself when
//! MothDMX is on a touchscreen (`screens::ScreenUi::tick`, unless Setup says Always / Never). Hold "Leave touch mode"
//! (or press Esc) to get the full app back. "My set" (`Show::touch`, saved with the location) shows the scenes and buttons
//! picked for a set, in their own order and colours: "Arrange my set" drags them round, colours them, adds and removes.

use super::control;
use super::live::{self, T};
use super::modern::{self as m, ACCENT};
use super::overrides;
use super::shows;
use super::theme::*;
use super::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use mothdmx_core::engine::{speed_factor, Engine};
use mothdmx_core::show::{TouchItem, TouchTile};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    Set,
    Scenes,
    Buttons,
    Shows,
}

#[derive(Default)]
pub struct TouchUi {
    pub on: bool,
    /// None = "My set" when it has tiles, else Scenes.
    tab: Option<Tab>,
    /// Arranging "My set": the tile picked (index into `Show::touch`) and the one being dragged.
    arrange: bool,
    picked: Option<usize>,
    drag: Option<usize>,
    page: usize,
    /// Starting a scene stops the others.
    solo: bool,
    leave: m::Hold,
    message: Option<(String, bool)>,
}

impl TouchUi {
    pub fn new(on: bool) -> Self {
        Self { on, ..Default::default() }
    }
}

/// Room for a finger.
const GAP: f32 = 14.0;

/// The whole window in touch mode.
pub fn show(app: &mut App, ctx: &egui::Context) {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.touch.on = false;
        return;
    }
    let icon = app.assets.art(ctx, super::assets::Art::AppIcon);
    let location = app.show_path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    egui::TopBottomPanel::top("touch-top")
        .frame(egui::Frame::default().fill(bg()).inner_margin(egui::Margin::symmetric(16, 12)).stroke(Stroke::new(1.0_f32, border())))
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(GAP, 10.0);
                let (r, _) = ui.allocate_exact_size(vec2(40.0, 52.0), Sense::hover());
                ui.painter().image(icon.id(), Rect::from_center_size(r.center(), vec2(40.0, 40.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("MothDMX").font(bold(18.0)).color(ink()));
                    ui.label(egui::RichText::new(&location).font(m::font(12.5)).color(muted()));
                });
                ui.add_space(12.0);
                let t = &mut app.touch;
                let shown = t.tab.unwrap_or(if app.rt.engine.lock().unwrap().show.touch.is_empty() { Tab::Scenes } else { Tab::Set });
                for (tab, name) in [(Tab::Set, "My set"), (Tab::Scenes, "Scenes"), (Tab::Buttons, "Override buttons"), (Tab::Shows, "Shows")] {
                    if big_pill(ui, name, shown == tab, true, 0.0).clicked() {
                        t.tab = Some(tab);
                        t.message = None;
                        t.arrange = false;
                    }
                }
                ui.add_space(12.0);
                let mut e = app.rt.engine.lock().unwrap();
                let bo = e.blackout;
                let r = big_pill(ui, if bo { "Blackout ON" } else { "Blackout" }, false, true, 0.0);
                if bo {
                    ui.painter().rect(r.rect, 26.0, RED, Stroke::NONE, StrokeKind::Inside);
                    ui.painter().text(r.rect.center(), Align2::CENTER_CENTER, "Blackout ON", bold(17.0), Color32::WHITE);
                }
                if r.clicked() {
                    e.blackout = !bo;
                }
                let any = live::anything_playing(&e, &app.st);
                if big_pill(ui, "■ Stop all", false, any, 0.0).clicked() {
                    live::stop_everything(&mut e, &mut app.st);
                }
                drop(e);
                if m::hold_pill_sized(ui, &mut t.leave, "Hold to leave touch mode", 0.8, true, 52.0) {
                    t.on = false;
                }
            });
        });
    egui::SidePanel::right("touch-master")
        .resizable(false)
        .exact_width(232.0)
        .frame(egui::Frame::default().fill(bg()).inner_margin(egui::Margin::same(16)).stroke(Stroke::new(1.0_f32, border())))
        .show(ctx, |ui| master(app, ui));
    egui::CentralPanel::default().frame(egui::Frame::default().fill(page()).inner_margin(egui::Margin::same(16))).show(ctx, |ui| {
        egui::ScrollArea::vertical().id_salt("touch-main").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            let set_empty = app.rt.engine.lock().unwrap().show.touch.is_empty();
            match app.touch.tab.unwrap_or(if set_empty { Tab::Scenes } else { Tab::Set }) {
                Tab::Set => my_set(app, ui),
                Tab::Scenes => scenes(app, ui),
                Tab::Buttons => buttons(app, ui),
                Tab::Shows => shows_tab(app, ui),
            }
        });
    });
}

/// A big rounded tab / button for fingers; `selected` is filled.
fn big_pill(ui: &mut Ui, text: &str, selected: bool, enabled: bool, min_w: f32) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), bold(17.0), ink());
    let size = vec2((g.size().x + 44.0).max(min_w), 52.0);
    let (r, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let (fill, stroke, fg) = match (enabled, selected) {
        (false, _) => (track_off(), card_border(), faint()),
        (true, true) => (ACCENT, ACCENT, Color32::WHITE),
        (true, false) if resp.is_pointer_button_down_on() => (accent_press(), ACCENT, ink()),
        (true, false) => (bg(), pill_border(), ink()),
    };
    ui.painter().rect(r, 26.0, fill, Stroke::new(1.5_f32, stroke), StrokeKind::Inside);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, bold(17.0), fg);
    resp
}

/// Tiles across the width: how many and how wide (at least `min_w` each).
fn columns(ui: &Ui, min_w: f32) -> (usize, f32) {
    let avail = ui.available_width();
    let cols = ((avail + GAP) / (min_w + GAP)).floor().max(1.0) as usize;
    (cols, ((avail - GAP * (cols as f32 - 1.0)) / cols as f32).floor())
}

/// A line of explanation with big pills after it, lined up on their middles (wraps when narrow).
fn hint_row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 52.0), egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true), add);
}

fn say(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).font(m::font(16.0)).color(muted())).wrap());
}

fn message(ui: &mut Ui, msg: &Option<(String, bool)>) {
    if let Some((t, warn)) = msg {
        ui.add(egui::Label::new(egui::RichText::new(t).font(m::font(15.0)).color(themed(if *warn { RED } else { TEAL }))).wrap());
    }
}

fn scenes(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let mut e = app.rt.engine.lock().unwrap();
    let t = &mut app.touch;
    let list: Vec<usize> = (0..e.show.sequences.len()).filter(|&q| !control::is_button_scene(&e.show.sequences[q].name)).collect();
    hint_row(ui, |ui| {
        say(ui, "Tap a scene to play it, tap it again to stop.");
        if big_pill(ui, "One at a time", t.solo, true, 0.0).clicked() {
            t.solo = !t.solo;
        }
    });
    message(ui, &t.message);
    if list.is_empty() {
        say(ui, "No scenes yet. Leave touch mode and make them in Fixture control: set a look, \"Add as new step\", \"Save scene\".");
        return;
    }
    let (cols, w) = columns(ui, 230.0);
    let size = vec2(w, (w * 0.66).clamp(150.0, 230.0));
    for row in list.chunks(cols) {
        ui.horizontal(|ui| {
            for &q in row {
                if scene_tile(ui, &e, q, size, &mut app.assets, &ctx).clicked() {
                    if let Some(msg) = live::tap_scene(&mut e, q, t.solo) {
                        t.message = msg;
                    }
                }
            }
        });
    }
}

/// A scene as a big card (its look now, playing or not).
fn scene_tile(ui: &mut Ui, e: &Engine, q: usize, size: Vec2, pics: &mut super::assets::Assets, ctx: &egui::Context) -> egui::Response {
    let seq = &e.show.sequences[q];
    let slot = e.scene_slot(q);
    let step = slot.map(|i| e.playbacks[i].step).unwrap_or(0);
    let look = seq.steps.get(step).or(seq.steps.first()).map(|st| control::look_of(e, st, pics, ctx)).unwrap_or((Vec::new(), 0));
    let n = seq.steps.len();
    let sub = match slot {
        Some(_) => format!("step {} of {n}", step + 1),
        None => format!("{n} step{}", if n == 1 { "" } else { "s" }),
    };
    if slot.is_some() {
        ui.ctx().request_repaint();
    }
    live::scene_card_sized(ui, size, &seq.name.clone(), &look, &sub, slot.is_some(), slot.map(|i| e.step_progress(i)))
}

/// An override button as a big tile; None when it has no look.
fn button_tile(ui: &mut Ui, e: &Engine, i: usize, size: Vec2, pics: &mut super::assets::Assets, ctx: &egui::Context) -> egui::Response {
    let b = e.show.buttons[i].clone();
    let sum = overrides::summary(e, &b, pics, ctx);
    overrides::tile(ui, size, i, &b, sum.as_ref(), e.buttons.get(i).is_some_and(|x| x.active), false)
}

/// Still points at something: the scene is there, the button has a look.
fn usable(e: &Engine, what: TouchItem) -> bool {
    match what {
        TouchItem::Scene(q) => q < e.show.sequences.len(),
        TouchItem::Button(i) => e.show.buttons.get(i).is_some_and(|b| b.sequence.is_some()),
    }
}

/// Colours to find a tile by in the dark.
const COLOURS: [(&str, [u8; 3]); 8] = [
    ("Red", [0xE5, 0x39, 0x35]),
    ("Orange", [0xFB, 0x8C, 0x00]),
    ("Yellow", [0xFD, 0xD8, 0x35]),
    ("Green", [0x43, 0xA0, 0x47]),
    ("Cyan", [0x00, 0xAC, 0xC1]),
    ("Blue", [0x1E, 0x63, 0xE6]),
    ("Purple", [0x8E, 0x24, 0xAA]),
    ("Pink", [0xEC, 0x40, 0x7A]),
];

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// A tile's own colour: a thick outline and a light tint under the picture (the lights keep their own colours, the
/// text stays readable).
fn paint_colour(p: &egui::Painter, r: Rect, c: [u8; 3]) {
    let lower = Rect::from_min_max(pos2(r.left(), r.top() + r.height() * 0.6), r.max);
    p.rect_filled(lower, egui::CornerRadius { sw: 12, se: 12, ..Default::default() }, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 40));
    p.rect_stroke(r, 12.0, Stroke::new(5.0_f32, rgb(c)), StrokeKind::Inside);
}

/// "My set": the picked scenes and buttons in their order; "Arrange my set" moves, colours, adds and removes them.
fn my_set(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let mut e = app.rt.engine.lock().unwrap();
    let s = &mut app.st;
    let t = &mut app.touch;
    overrides::ensure_buttons(&mut e, s);
    if t.arrange {
        // a button whose look was cleared, a scene that went: off the set
        let keep: Vec<bool> = e.show.touch.iter().map(|x| usable(&e, x.what)).collect();
        if keep.contains(&false) {
            let mut k = keep.into_iter();
            e.show.touch.retain(|_| k.next().unwrap_or(true));
            t.picked = None;
        }
    }
    let tiles: Vec<(usize, TouchTile)> = e.show.touch.iter().copied().enumerate().filter(|(_, x)| usable(&e, x.what)).collect();
    hint_row(ui, |ui| {
        if t.arrange {
            say(ui, "Drag the tiles into your order. Tap one to colour it or take it off. Add more below.");
            if big_pill(ui, "Done", true, true, 0.0).clicked() {
                t.arrange = false;
                t.picked = None;
            }
        } else {
            say(ui, if tiles.is_empty() { "Put the scenes and buttons you use during a set here, in your own order and colours." } else { "Tap to play. Buttons put their look on top." });
            if big_pill(ui, "Arrange my set", tiles.is_empty(), true, 0.0).clicked() {
                t.arrange = true;
            }
        }
    });
    if !t.arrange {
        message(ui, &t.message);
    }
    // the picked tile: its colour, or off the set
    if let Some(k) = t.picked.filter(|&k| k < e.show.touch.len() && t.arrange) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
            let name = match e.show.touch[k].what {
                TouchItem::Scene(q) => e.show.sequences[q].name.clone(),
                TouchItem::Button(i) => overrides::name_of(&e.show.buttons[i], i),
            };
            ui.label(egui::RichText::new(format!("{name}:")).font(bold(16.0)).color(ink()));
            for (cname, c) in COLOURS {
                let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                let on = e.show.touch[k].colour == Some(c);
                ui.painter().circle_filled(r.center(), 19.0, rgb(c));
                if on {
                    ui.painter().circle_stroke(r.center(), 21.0, Stroke::new(3.0_f32, ink()));
                    m::tick(ui.painter(), r.center(), 16.0, Color32::WHITE);
                }
                if resp.on_hover_text(cname).clicked() {
                    e.show.touch[k].colour = if on { None } else { Some(c) };
                }
            }
            if big_pill(ui, "No colour", e.show.touch[k].colour.is_none(), true, 0.0).clicked() {
                e.show.touch[k].colour = None;
            }
            if big_pill(ui, "Take it off my set", false, true, 0.0).clicked() {
                e.show.touch.remove(k);
                t.picked = None;
            }
        });
    }
    let tiles: Vec<(usize, TouchTile)> = e.show.touch.iter().copied().enumerate().filter(|(_, x)| usable(&e, x.what)).collect();
    if tiles.is_empty() && !t.arrange {
        say(ui, "Press \"Arrange my set\" and tap the scenes and buttons to add. In the full app, right-click a scene or a button → \"On the touch page\" does the same.");
        return;
    }
    let (cols, w) = columns(ui, 230.0);
    let size = vec2(w, (w * 0.66).clamp(150.0, 230.0));
    let mut rects: Vec<(usize, Rect)> = Vec::new();
    for row in tiles.chunks(cols) {
        ui.horizontal(|ui| {
            for &(k, tile) in row {
                let resp = match tile.what {
                    TouchItem::Scene(q) => scene_tile(ui, &e, q, size, &mut app.assets, &ctx),
                    TouchItem::Button(i) => button_tile(ui, &e, i, size, &mut app.assets, &ctx),
                };
                let r = resp.rect;
                if let Some(c) = tile.colour {
                    paint_colour(ui.painter(), r, c);
                }
                rects.push((k, r));
                if !t.arrange {
                    match tile.what {
                        TouchItem::Scene(q) => {
                            if resp.clicked() {
                                if let Some(msg) = live::tap_scene(&mut e, q, t.solo) {
                                    t.message = msg;
                                }
                            }
                        }
                        TouchItem::Button(i) => overrides::fire(ui, &resp, &mut e, s, i),
                    }
                    continue;
                }
                // arranging: tap picks it, drag moves it
                let grab = ui.interact(r, Id::new(("touch-set", k)), Sense::click_and_drag());
                if grab.clicked() {
                    t.picked = if t.picked == Some(k) { None } else { Some(k) };
                }
                if grab.drag_started() {
                    t.drag = Some(k);
                }
                let p = ui.painter();
                if t.picked == Some(k) {
                    p.rect_stroke(r.expand(4.0), 15.0, Stroke::new(3.0_f32, accent_dark()), StrokeKind::Inside);
                }
                if t.drag == Some(k) {
                    p.rect_filled(r, 12.0, Color32::from_black_alpha(110));
                }
                // a grip in the corner says it can be dragged
                let g = r.right_bottom() - vec2(22.0, 22.0);
                for (dx, dy) in [(0.0, 0.0), (6.0, 0.0), (12.0, 0.0), (0.0, 6.0), (6.0, 6.0), (12.0, 6.0)] {
                    p.circle_filled(g + vec2(dx, dy + 4.0), 1.8, muted());
                }
            }
        });
    }
    // dragging: the tile under the finger is where it goes
    if let Some(from) = t.drag {
        let at = ui.input(|i| i.pointer.interact_pos());
        let to = at.and_then(|p| rects.iter().find(|(_, r)| r.expand(GAP / 2.0).contains(p)).map(|(k, _)| *k));
        if let (Some(p), Some(to)) = (at, to) {
            if let Some((_, r)) = rects.iter().find(|(k, _)| *k == to) {
                ui.painter().rect_stroke(r.expand(4.0), 15.0, Stroke::new(3.0_f32, ACCENT), StrokeKind::Inside);
            }
            ui.painter().circle_filled(p, 10.0, ACCENT);
        }
        if ui.input(|i| !i.pointer.any_down()) {
            if let Some(to) = to.filter(|&to| to != from && from < e.show.touch.len()) {
                let x = e.show.touch.remove(from);
                let to = to.min(e.show.touch.len());
                e.show.touch.insert(to, x);
                t.picked = Some(to);
            }
            t.drag = None;
        }
        ui.ctx().request_repaint();
    }
    if !t.arrange {
        return;
    }
    // what can be added
    ui.add_space(8.0);
    ui.label(egui::RichText::new("Add to my set").font(bold(18.0)).color(ink()));
    let scenes: Vec<usize> = (0..e.show.sequences.len()).filter(|&q| !control::is_button_scene(&e.show.sequences[q].name) && !e.show.on_touch(TouchItem::Scene(q))).collect();
    let buttons: Vec<usize> = (0..e.show.buttons.len()).filter(|&i| usable(&e, TouchItem::Button(i)) && !e.show.on_touch(TouchItem::Button(i))).collect();
    if scenes.is_empty() && buttons.is_empty() {
        say(ui, "Every scene and button is on your set.");
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        for q in scenes {
            if scene_tile(ui, &e, q, vec2(176.0, 120.0), &mut app.assets, &ctx).on_hover_text("Tap to add it").clicked() {
                e.show.toggle_touch(TouchItem::Scene(q));
            }
        }
        for i in buttons {
            if button_tile(ui, &e, i, vec2(176.0, 120.0), &mut app.assets, &ctx).on_hover_text("Tap to add it").clicked() {
                e.show.toggle_touch(TouchItem::Button(i));
            }
        }
    });
}

fn buttons(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let mut e = app.rt.engine.lock().unwrap();
    let s = &mut app.st;
    let t = &mut app.touch;
    overrides::ensure_buttons(&mut e, s);
    // only the buttons that have a look, and only the pages that have some
    let made = |e: &mothdmx_core::engine::Engine, i: usize| e.show.buttons.get(i).is_some_and(|b| b.sequence.is_some());
    let pages: Vec<usize> = (0..overrides::PAGES).filter(|pg| (pg * overrides::PER_PAGE..(pg + 1) * overrides::PER_PAGE).any(|i| made(&e, i))).collect();
    if pages.is_empty() {
        say(ui, "No override buttons yet. Leave touch mode and record looks into them on the Buttons screen.");
        return;
    }
    if !pages.contains(&t.page) {
        t.page = pages[0];
    }
    hint_row(ui, |ui| {
        say(ui, "Tap a button to put its look on top. \"Hold\" buttons stay on while your finger is down.");
        if pages.len() > 1 {
            for &pg in &pages {
                let r = big_pill(ui, &format!("Page {}", pg + 1), t.page == pg, true, 0.0);
                if (pg * overrides::PER_PAGE..(pg + 1) * overrides::PER_PAGE).any(|i| e.buttons.get(i).is_some_and(|b| b.active)) {
                    ui.painter().circle_filled(r.rect.right_top() + vec2(-8.0, 8.0), 5.0, if t.page == pg { Color32::WHITE } else { ACCENT });
                }
                if r.clicked() {
                    t.page = pg;
                }
            }
        }
        if big_pill(ui, "Let go of all buttons", false, e.buttons.iter().any(|b| b.active), 0.0).clicked() {
            e.disable_all_buttons();
        }
    });
    let first = t.page * overrides::PER_PAGE;
    let list: Vec<usize> = (first..first + overrides::PER_PAGE).filter(|&i| made(&e, i)).collect();
    let (cols, w) = columns(ui, 210.0);
    let size = vec2(w, (w * 0.72).clamp(150.0, 220.0));
    for row in list.chunks(cols) {
        ui.horizontal(|ui| {
            for &i in row {
                let b = e.show.buttons[i].clone();
                let sum = overrides::summary(&e, &b, &mut app.assets, &ctx);
                let active = e.buttons.get(i).is_some_and(|x| x.active);
                let resp = overrides::tile(ui, size, i, &b, sum.as_ref(), active, false);
                if sum.is_some() {
                    overrides::fire(ui, &resp, &mut e, s, i);
                }
            }
        });
    }
}

fn shows_tab(app: &mut App, ui: &mut Ui) {
    let mut e = app.rt.engine.lock().unwrap();
    if e.show.timelines.is_empty() {
        say(ui, "No shows yet. Leave touch mode and build one on the Shows screen: your scenes on a timeline, like tracks in music software.");
        return;
    }
    say(ui, "Press ▶ to play a show. Several can play at once: one for the moving heads, another for the PARs.");
    let colours = shows::scene_colours(&e);
    let (cols, w) = columns(ui, 380.0);
    let size = vec2(w, 190.0);
    let ids: Vec<usize> = (0..e.show.timelines.len()).collect();
    for row in ids.chunks(cols) {
        ui.horizontal(|ui| {
            for &i in row {
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                let play = e.show_state(i);
                let running = play.is_some_and(|p| p.running);
                let len = e.show.timelines[i].length_ms() as f64 / 1000.0;
                let p = ui.painter();
                let (fill, stroke) = if running {
                    (themed(Color32::from_rgb(0xE4, 0xF5, 0xFB)), Stroke::new(3.0_f32, ACCENT))
                } else {
                    (bg(), Stroke::new(1.0_f32, card_border()))
                };
                p.rect(r, 16.0, fill, stroke, StrokeKind::Inside);
                let g = m::clipped(ui, &e.show.timelines[i].name, bold(19.0), ink(), r.width() - 28.0);
                p.galley(r.left_top() + vec2(14.0, 12.0), g, ink());
                let mini = Rect::from_min_max(r.left_top() + vec2(14.0, 46.0), pos2(r.right() - 14.0, r.top() + 96.0));
                shows::paint_mini(p, mini, &e.show.timelines[i], &colours, play.map(|p| p.pos));
                let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(r.left() + 14.0, r.top() + 108.0), pos2(r.right() - 14.0, r.bottom() - 12.0))));
                cu.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
                    if live::tbutton_sized(ui, T::Play, running, len > 0.0, 60.0).clicked() {
                        let from = play.map(|p| p.pos).filter(|&p| p < len).unwrap_or(0.0);
                        e.start_show(i, from);
                    }
                    if live::tbutton_sized(ui, T::Pause, play.is_some_and(|p| !p.running), running, 60.0).clicked() {
                        e.pause_show(i);
                    }
                    if live::tbutton_sized(ui, T::Stop, false, play.is_some(), 60.0).clicked() {
                        e.stop_show(i);
                    }
                    let pos = play.map(|p| p.pos).unwrap_or(0.0);
                    let t = format!("{:.0}:{:02.0} / {:.0}:{:02.0}", (pos / 60.0).floor(), pos % 60.0, (len / 60.0).floor(), len % 60.0);
                    ui.label(egui::RichText::new(t).font(m::font(16.0)).color(muted()));
                });
                if running {
                    ui.ctx().request_repaint();
                }
            }
        });
    }
}

/// Brightness and speed as big upright faders, and Tap.
fn master(app: &mut App, ui: &mut Ui) {
    let mut e = app.rt.engine.lock().unwrap();
    let h = (ui.available_height() - 210.0).max(180.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = vec2(16.0, 0.0);
        let pct = (e.master as u32 * 100 + 127) / 255;
        if let Some(v) = vfader(ui, "touch-master", "Brightness", e.master, &format!("{pct}%"), vec2(92.0, h), false) {
            e.set_master(v);
        }
        let sp = format!("{:.0}%", speed_factor(e.master_speed) * 100.0);
        if let Some(v) = vfader(ui, "touch-speed", "Speed", e.master_speed, &sp, vec2(92.0, h), true) {
            e.master_speed = v;
        }
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        if big_pill(ui, "Normal speed", false, e.master_speed != 128, 200.0).clicked() {
            e.master_speed = 128;
        }
    });
    ui.add_space(10.0);
    let (r, resp) = ui.allocate_exact_size(vec2(200.0, 64.0), Sense::click());
    let down = resp.is_pointer_button_down_on();
    ui.painter().rect(r, 32.0, if down { ACCENT } else { accent_soft() }, Stroke::new(1.5_f32, ACCENT), StrokeKind::Inside);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, "Tap to the beat", bold(17.0), if down { Color32::WHITE } else { accent_dark() });
    if resp.clicked() {
        e.tap();
    }
}

/// A tall fader for a finger: put it down anywhere on the bar and slide. `centred` fills from the middle (speed).
fn vfader(ui: &mut Ui, id: &str, label: &str, value: u8, text: &str, size: Vec2, centred: bool) -> Option<u8> {
    let mut set = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
        ui.label(egui::RichText::new(label).font(bold(15.0)).color(ink()));
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        let resp = ui.interact(r, Id::new(id), Sense::click_and_drag());
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on() || resp.clicked()) {
            let t = ((r.bottom() - 12.0 - p.y) / (r.height() - 24.0)).clamp(0.0, 1.0);
            let v = (t * 255.0).round() as u8;
            if v != value {
                set = Some(v);
            }
        }
        let p = ui.painter();
        p.rect(r, 18.0, track(), Stroke::new(1.0_f32, card_border()), StrokeKind::Inside);
        let y = |v: u8| r.bottom() - 12.0 - (r.height() - 24.0) * v as f32 / 255.0;
        let level = y(set.unwrap_or(value));
        let from = if centred { y(128) } else { r.bottom() };
        let fill = Rect::from_min_max(pos2(r.left(), level.min(from)), pos2(r.right(), level.max(from)));
        p.with_clip_rect(fill).rect_filled(r, 18.0, ACCENT);
        // the knob: a bar across where it is
        let knob = Rect::from_center_size(pos2(r.center().x, level), vec2(r.width() - 8.0, 14.0));
        p.rect(knob, 7.0, Color32::WHITE, Stroke::new(1.5_f32, accent_dark()), StrokeKind::Inside);
        let ty = if level > r.top() + 40.0 { r.top() + 20.0 } else { r.bottom() - 20.0 };
        p.text(pos2(r.center().x, ty), Align2::CENTER_CENTER, text, bold(17.0), if fill.contains(pos2(r.center().x, ty)) { Color32::WHITE } else { ink() });
    });
    set
}
