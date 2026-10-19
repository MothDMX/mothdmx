//! The Lights screen: every light in the location as a card (its picture glowing in the colour it shines now, its
//! name, DMX address and how bright it is). Click picks a light (Ctrl/Shift+click adds it), dragging the empty
//! screen picks the lights in the box, dragging a card moves it (and the other picked ones with it), double-click
//! opens the Fixture control panel, right-click the Lights menu. The bar on top tidies the cards up, sets their size
//! and locks their places.
//!
//! Places are kept in the location file's units (`PatchedFixture::pos`, a 66 × 92 icon), so the location files stay the
//! same; the cards are drawn `z` times bigger and shrink when the places wouldn't fit on the screen. Lights without
//! a place are laid out in rows, each kind of light on a row of its own, round the ones that have one.

use super::assets::{self, Art};
use super::icons::{self, Icon};
use super::modern::{self, font, ACCENT};
use super::theme::*;
use super::{App, MainView};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use std::collections::HashSet;

/// A light's place in the location file's units: its icon's size and the room the automatic rows leave round it.
const BLOCK: egui::Vec2 = vec2(66.0, 92.0);
const STEP: egui::Vec2 = vec2(76.0, 102.0);
const MARGIN: f32 = 8.0;
/// The header bar over the cards.
const HEAD_H: f32 = 52.0;

/// Card sizes the user can pick (how many times the 66 × 92 unit).
const SIZES: [(&str, f32); 3] = [("Small", 1.15), ("Medium", 1.45), ("Large", 1.8)];

/// Lights being dragged: where the pointer went down, where each light was (on screen) and the card scale then.
pub struct Drag {
    from: Pos2,
    carried: Vec<(u32, Pos2)>,
    z: f32,
}

fn size_id() -> Id {
    Id::new("lights-size")
}

/// Where every light goes, in the location file's units: its own place, or the next free spot in the rows (`width` units
/// wide). `lights` = (kind, place) in patch order.
pub fn layout(lights: &[(usize, Option<(f32, f32)>)], width: f32) -> Vec<(f32, f32)> {
    let placed: Vec<Rect> = lights.iter().filter_map(|(_, p)| p.map(|(x, y)| Rect::from_min_size(pos2(x, y), BLOCK))).collect();
    let free = |x: f32, y: f32| {
        let r = Rect::from_min_size(pos2(x, y), BLOCK).shrink(2.0);
        !placed.iter().any(|p| p.intersects(r))
    };
    let per_row = (((width - MARGIN * 2.0 - BLOCK.x) / STEP.x).floor() as usize + 1).max(1);
    // kinds in the order they first appear, each one's lights in patch order
    let mut kinds: Vec<usize> = Vec::new();
    for (k, p) in lights {
        if p.is_none() && !kinds.contains(k) {
            kinds.push(*k);
        }
    }
    let mut out: Vec<(f32, f32)> = lights.iter().map(|(_, p)| p.unwrap_or_default()).collect();
    let (mut col, mut row) = (0usize, 0usize);
    let mut last_alone = false;
    for k in kinds {
        let mine: Vec<usize> = (0..lights.len()).filter(|&i| lights[i].0 == k && lights[i].1.is_none()).collect();
        // a kind starts a new row, unless it and the one before are single lights
        let alone = mine.len() == 1;
        if col > 0 && !(alone && last_alone) {
            col = 0;
            row += 1;
        }
        last_alone = alone;
        for i in mine {
            loop {
                if col >= per_row {
                    col = 0;
                    row += 1;
                }
                let (x, y) = (MARGIN + col as f32 * STEP.x, MARGIN + row as f32 * STEP.y);
                col += 1;
                if free(x, y) {
                    out[i] = (x, y);
                    break;
                }
            }
        }
    }
    out
}

/// The card scale: the size picked, smaller when the places wouldn't fit on `area`.
fn scale_for(lights: &[(usize, Option<(f32, f32)>)], area: egui::Vec2, picked: f32) -> f32 {
    let mut z = picked;
    for _ in 0..8 {
        let places = layout(lights, area.x / z);
        let far = places.iter().fold(vec2(0.0, 0.0), |a, (x, y)| a.max(vec2(x + BLOCK.x, y + BLOCK.y)));
        let fit = (area.x / far.x.max(1.0)).min(area.y / far.y.max(1.0));
        if fit >= z || z <= 0.7 {
            break;
        }
        z = (z * 0.92).max(fit).max(0.7);
    }
    z
}

/// One light as the screen shows it.
struct Card {
    id: u32,
    kind: usize,
    pos: Option<(f32, f32)>,
    image: String,
    moving: bool,
    label: String,
    full: String,
    address: String,
    pct: u8,
    colour: (u8, u8, u8),
    picked: bool,
    in_step: bool,
}

impl App {
    pub(super) fn lights_screen(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let ctx = ui.ctx().clone();
        let in_step = self.st.step_fixtures();
        let cards: Vec<Card> = {
            let e = self.rt.engine.lock().unwrap();
            e.show
                .patch
                .iter()
                .map(|f| {
                    let def = e.show.def_of(f);
                    Card {
                        id: f.id,
                        kind: f.def,
                        pos: f.pos,
                        image: def.image.clone(),
                        moving: icons::fallback(def) == Icon::PanTilt,
                        label: f.label.clone(),
                        full: format!("{} {}", def.manufacturer.trim(), def.model.trim()).trim().to_string(),
                        address: if f.universe > 0 { format!("DMX {} · U{}", f.address, f.universe + 1) } else { format!("DMX {}", f.address) },
                        pct: e.intensity_pct(f.id),
                        colour: e.fixture_color(f.id),
                        picked: e.selected.contains(&f.id),
                        in_step: in_step.contains(&f.id),
                    }
                })
                .collect()
        };
        let head = Rect::from_min_size(full.min, vec2(full.width(), HEAD_H));
        self.lights_header(ui, head, &cards);
        dots(ui.painter(), Rect::from_min_max(pos2(full.left(), head.bottom()), full.max));
        let banners = self.lights_banners(ui, pos2(full.center().x, head.bottom() + 8.0));
        let area = Rect::from_min_max(pos2(full.left() + 6.0, head.bottom() + banners), full.max - vec2(6.0, 24.0));
        if cards.is_empty() {
            self.lights_empty(ui, area);
            return;
        }

        let picked_size = ctx.data_mut(|d| *d.get_persisted_mut_or(size_id(), 1usize)).min(SIZES.len() - 1);
        let kinds: Vec<(usize, Option<(f32, f32)>)> = cards.iter().map(|c| (c.kind, c.pos)).collect();
        let z = match &self.drag {
            Some(d) => d.z,
            None => scale_for(&kinds, area.size(), SIZES[picked_size].1),
        };
        let places = layout(&kinds, area.width() / z);
        let to_screen = |(x, y): (f32, f32)| area.min + vec2(x, y) * z;
        let positions: Vec<(u32, Pos2)> = cards.iter().zip(&places).map(|(c, p)| (c.id, to_screen(*p))).collect();
        let size = BLOCK * z;

        let bg_resp = ui.interact(area, Id::new("canvas-bg"), Sense::click_and_drag());
        let mods = ui.input(|i| i.modifiers);
        let seq_open = self.w.sequence.open;
        let dragging: HashSet<u32> = self.drag.iter().flat_map(|d| d.carried.iter().map(|(id, _)| *id)).collect();
        let mut clicked = None;
        let mut drag_start = None;
        // carried cards last, so they are drawn over the others
        let mut order: Vec<usize> = (0..cards.len()).collect();
        order.sort_by_key(|&i| dragging.contains(&cards[i].id));
        for i in order {
            let c = &cards[i];
            let rect = Rect::from_min_size(positions[i].1, size);
            let resp = ui.interact(rect, Id::new(("fx", c.id)), Sense::click_and_drag());
            let tex = self.assets.fixture(&ctx, &c.image, c.moving);
            paint_card(ui, rect, c, &tex, z, resp.hovered(), dragging.contains(&c.id), seq_open);
            let resp = resp.on_hover_text(format!("{}\n{} · {}\nDouble-click: its controls · right-click: more", c.label, c.full, c.address));
            if resp.clicked() {
                clicked = Some(c.id);
            }
            if resp.double_clicked() {
                self.control.open = true;
            }
            if resp.drag_started() && !self.lock_places {
                drag_start = Some(c.id);
            }
            resp.context_menu(|ui| {
                {
                    let mut e = self.rt.engine.lock().unwrap();
                    if !e.selected.contains(&c.id) {
                        e.selected = [c.id].into_iter().collect();
                    }
                }
                self.fixture_menu(ui);
            });
        }
        self.drag_lights(ui, area, &positions, z, drag_start, mods);
        if let Some(id) = clicked {
            let mut e = self.rt.engine.lock().unwrap();
            if mods.ctrl || mods.shift {
                if !e.selected.remove(&id) {
                    e.selected.insert(id);
                }
            } else {
                e.selected = [id].into_iter().collect();
            }
        }
        // a box dragged on the empty screen picks the lights in it
        if bg_resp.drag_started() {
            self.band = bg_resp.interact_pointer_pos();
        }
        if let (Some(a), Some(b)) = (self.band, ui.input(|i| i.pointer.interact_pos())) {
            let r = Rect::from_two_pos(a, b);
            ui.painter().rect(r, 6.0, accent_soft().gamma_multiply(0.6), Stroke::new(1.0_f32, accent_dark()), StrokeKind::Inside);
            if bg_resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                let hit: HashSet<u32> = positions.iter().filter(|(_, p)| r.intersects(Rect::from_min_size(*p, size))).map(|(id, _)| *id).collect();
                let mut e = self.rt.engine.lock().unwrap();
                if !(mods.ctrl || mods.shift) {
                    e.selected.clear();
                }
                e.selected.extend(hit);
                self.band = None;
            }
        }
        if bg_resp.clicked() && !(mods.ctrl || mods.shift) {
            self.rt.engine.lock().unwrap().selected.clear();
        }
        let tip = if self.lock_places {
            "Click a light to pick it  ·  Ctrl+click adds it  ·  drag round lights to pick them  ·  places are locked"
        } else {
            "Click a light to pick it  ·  Ctrl+click adds it  ·  drag round lights to pick them  ·  drag a light to move it  ·  double-click: its controls"
        };
        let g = modern::clipped(ui, tip, FontId::proportional(11.5), muted(), full.width() - 24.0);
        ui.painter().galley(pos2(full.left() + 12.0, full.bottom() - 19.0), g, muted());
    }

    /// The bar on top: title, how many lights (on / picked), and Tidy up, the card size and Lock places. The buttons
    /// go first from the right; the note shortens (or goes) when there is no room left for it.
    fn lights_header(&mut self, ui: &mut Ui, head: Rect, cards: &[Card]) {
        let ctx = ui.ctx().clone();
        let p = ui.painter();
        p.rect_filled(head, 0.0, page());
        p.line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1.0_f32, card_border()));
        let inner = head.shrink2(vec2(16.0, 10.0));
        let total = cards.len();
        let mut used_left = inner.right();
        if total > 0 {
            let wide = inner.width() > 560.0;
            let r = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                if modern::pill(ui, if self.lock_places { "Places locked" } else { "Lock places" }, self.lock_places)
                    .on_hover_text("Stop the lights moving when you drag them (also Edit → Lock fixture places)")
                    .clicked()
                {
                    self.lock_places = !self.lock_places;
                }
                ui.add_space(8.0);
                let now = ctx.data_mut(|d| *d.get_persisted_mut_or(size_id(), 1usize));
                for (i, (name, _)) in SIZES.iter().enumerate().rev() {
                    if modern::pill(ui, name, now == i).on_hover_text("How big the lights are on this screen").clicked() {
                        ctx.data_mut(|d| d.insert_persisted(size_id(), i));
                    }
                }
                if wide {
                    ui.label(egui::RichText::new("Size").size(12.0).color(muted()));
                }
                ui.add_space(8.0);
                let placed = cards.iter().any(|c| c.pos.is_some());
                let why = match (self.lock_places, placed) {
                    (true, _) => "The places are locked",
                    (false, false) => "They are in neat rows already",
                    _ => "Put the lights back in neat rows, each kind of light on its own row",
                };
                if modern::pill_on(ui, "Tidy up", false, 0.0, placed && !self.lock_places).on_hover_text(why).clicked() {
                    let mut e = self.rt.engine.lock().unwrap();
                    self.tidy_undo = Some(e.show.patch.iter().map(|f| (f.id, f.pos)).collect());
                    for f in e.show.patch.iter_mut() {
                        f.pos = None;
                    }
                }
                if self.tidy_undo.is_some() && modern::pill(ui, "Undo", false).on_hover_text("Put the lights back where they were before Tidy up").clicked() {
                    let undo = self.tidy_undo.take().unwrap_or_default();
                    let mut e = self.rt.engine.lock().unwrap();
                    for f in e.show.patch.iter_mut() {
                        if let Some((_, p)) = undo.iter().find(|(id, _)| *id == f.id) {
                            f.pos = *p;
                        }
                    }
                }
            });
            used_left = r.response.rect.left();
        }
        let p = ui.painter();
        let title = p.layout_no_wrap("Your lights".into(), bold(17.0), ink());
        let tw = title.size().x;
        p.galley(pos2(inner.left(), inner.center().y - title.size().y / 2.0), title, ink());
        if total == 0 {
            return;
        }
        let on = cards.iter().filter(|c| c.pct > 0).count();
        let picked = cards.iter().filter(|c| c.picked).count();
        let mut parts = vec![format!("{total} light{}", if total == 1 { "" } else { "s" })];
        if on > 0 {
            parts.push(format!("{on} on"));
        }
        if picked > 0 {
            parts.push(format!("{picked} picked"));
        }
        let room = used_left - 16.0 - (inner.left() + tw + 10.0);
        // as many parts as fit
        while !parts.is_empty() {
            let g = p.layout_no_wrap(parts.join("  ·  "), font(12.5), muted());
            if g.size().x <= room {
                p.galley(pos2(inner.left() + tw + 10.0, inner.center().y - g.size().y / 2.0 + 1.0), g, muted());
                break;
            }
            parts.pop();
        }
    }

    /// No lights in the location yet: say what to do, with the buttons for it.
    fn lights_empty(&mut self, ui: &mut Ui, area: Rect) {
        let r = Rect::from_center_size(area.center() - vec2(0.0, 40.0), vec2(430.0_f32.min(area.width() - 20.0), 300.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(r), |ui| {
            modern::card(ui, true, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(6.0);
                    let tex = self.assets.art(ui.ctx(), Art::AddLights);
                    ui.add(egui::Image::new(&tex).fit_to_exact_size(vec2(96.0, 96.0)));
                    ui.label(egui::RichText::new("No lights yet").font(bold(18.0)).color(ink()));
                });
                modern::hint(
                    ui,
                    "Add the lights you have: pick them from the library, then set the same DMX address on each light itself \
                     (its little display or DIP switches). Your light isn't in the library? Make it in a few steps.",
                );
                ui.horizontal(|ui| {
                    if modern::action(ui, "Add lights", true).clicked() {
                        self.w.addfix.open = true;
                    }
                    if modern::action(ui, "Make a fixture", false).clicked() {
                        self.w.creator.open = true;
                    }
                });
            });
        });
    }

    /// Blackout, and the super overrides holding every light (a click away from letting go), centred under `top`.
    /// Returns the height they take.
    fn lights_banners(&mut self, ui: &mut Ui, top: Pos2) -> f32 {
        let (blackout, overriding) = {
            let e = self.rt.engine.lock().unwrap();
            (e.blackout, e.super_override.active().then(|| e.super_override.parts().into_iter().map(|p| p.1).collect::<Vec<_>>().join(" · ")))
        };
        let mut y = top.y;
        if blackout {
            let g = ui.painter().layout_no_wrap("Blackout: every light is dark".into(), bold(13.0), Color32::WHITE);
            let r = Rect::from_min_size(pos2(top.x - g.size().x / 2.0 - 14.0, y), g.size() + vec2(28.0, 12.0));
            ui.painter().rect_filled(r, r.height() / 2.0, Color32::from_rgb(0x30, 0x30, 0x34));
            ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
            y = r.bottom() + 6.0;
        }
        if let Some(what) = overriding {
            let g = ui.painter().layout_no_wrap(format!("Super overrides on: {what}"), bold(12.5), Color32::WHITE);
            let r = Rect::from_min_size(pos2(top.x - g.size().x / 2.0 - 12.0, y), g.size() + vec2(24.0, 10.0));
            let resp = ui.interact(r, Id::new("super-banner"), Sense::click());
            ui.painter().rect_filled(r, r.height() / 2.0, Color32::from_rgb(0xE0, 0x3A, 0x2F));
            ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open Super Overrides (Release all is there)").clicked() {
                self.view = MainView::Super;
            }
            y = r.bottom() + 6.0;
        }
        y - top.y
    }

    /// Drag lights round the screen: the one under the mouse and, when it is picked, the other picked ones with it.
    /// They stay on the screen, and their places save themselves with the rig.
    fn drag_lights(&mut self, ui: &Ui, area: Rect, positions: &[(u32, Pos2)], z: f32, start: Option<u32>, mods: egui::Modifiers) {
        if let Some(id) = start {
            self.tidy_undo = None;
            let mut e = self.rt.engine.lock().unwrap();
            if !e.selected.contains(&id) {
                if !(mods.ctrl || mods.shift) {
                    e.selected.clear();
                }
                e.selected.insert(id);
            }
            // pin every light where it is now, so the ones laid out by themselves don't jump when one leaves the row
            for (f, (_, p)) in e.show.patch.iter_mut().zip(positions) {
                if f.pos.is_none() {
                    let u = (*p - area.min) / z;
                    f.pos = Some((u.x.round(), u.y.round()));
                }
            }
            let carried = positions.iter().filter(|(i, _)| e.selected.contains(i)).copied().collect();
            let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(positions.iter().find(|(i, _)| *i == id).map(|(_, p)| *p).unwrap_or_default());
            self.drag = Some(Drag { from, carried, z });
        }
        let Some(d) = &self.drag else { return };
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
            return;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let Some(now) = ui.input(|i| i.pointer.interact_pos()) else { return };
        let size = BLOCK * d.z;
        // the whole group stays on the screen
        let lo = d.carried.iter().fold(pos2(f32::MAX, f32::MAX), |a, (_, p)| a.min(*p));
        let hi = d.carried.iter().fold(pos2(f32::MIN, f32::MIN), |a, (_, p)| a.max(*p + size));
        let mut m = now - d.from;
        m.x = m.x.clamp(area.left() - lo.x, (area.right() - hi.x).max(area.left() - lo.x));
        m.y = m.y.clamp(area.top() - lo.y, (area.bottom() - hi.y).max(area.top() - lo.y));
        let mut e = self.rt.engine.lock().unwrap();
        for (id, p) in &d.carried {
            if let Some(f) = e.show.patch.iter_mut().find(|f| f.id == *id) {
                let u = (*p + m - area.min) / d.z;
                f.pos = Some((u.x.round(), u.y.round()));
            }
        }
    }
}

/// A soft grid of dots behind the cards.
fn dots(p: &egui::Painter, r: Rect) {
    let col = themed(Color32::from_rgb(0xD0, 0xD6, 0xDE));
    let gap = 26.0;
    let mut y = r.top() + gap / 2.0;
    while y < r.bottom() {
        let mut x = r.left() + gap / 2.0;
        while x < r.right() {
            p.circle_filled(pos2(x, y), 1.1, col);
            x += gap;
        }
        y += gap;
    }
}

/// One light's card: the picture over a glow in the colour it shines now (as bright as it is), its name, DMX address,
/// brightness and a bar of it. Picked = accent outline and a tick; in the scene being made (Save this look open) = a
/// yellow dot.
#[allow(clippy::too_many_arguments)]
fn paint_card(ui: &Ui, rect: Rect, c: &Card, tex: &egui::TextureHandle, z: f32, hovered: bool, carried: bool, seq_open: bool) {
    let p = ui.painter();
    let s = (z / 1.45).clamp(0.75, 1.3);
    let radius = 10.0 * s;
    if carried {
        p.rect_filled(rect.translate(vec2(3.0, 6.0)).expand(1.0), radius, Color32::from_black_alpha(45));
    } else {
        p.rect_filled(rect.translate(vec2(0.0, 1.0)), radius, Color32::from_black_alpha(14));
    }
    let (fill, stroke) = if c.picked {
        (accent_soft(), Stroke::new(2.0_f32, accent_dark()))
    } else if hovered || carried {
        (bg(), Stroke::new(1.0_f32, accent_dark()))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(rect, radius, fill, stroke, StrokeKind::Inside);

    let pad = 6.0 * s;
    let inner = rect.shrink(pad);
    // picture with the light's glow behind it
    let pic_h = rect.height() * 0.44;
    let pic = Rect::from_min_size(inner.min + vec2(0.0, 2.0 * s), vec2(inner.width(), pic_h));
    let (r, g, b) = c.colour;
    let peak = r.max(g).max(b);
    if peak > 4 {
        let k = 255.0 / peak as f32;
        let hue = Color32::from_rgb((r as f32 * k) as u8, (g as f32 * k) as u8, (b as f32 * k) as u8);
        let strength = peak as f32 / 255.0;
        let rad = pic_h * 0.56;
        for (f, a) in [(1.0, 0.16), (0.78, 0.2), (0.56, 0.26), (0.34, 0.3)] {
            p.circle_filled(pic.center(), rad * f, hue.gamma_multiply(a * strength));
        }
    }
    assets::paint_fit(p, pic.shrink(4.0 * s), tex);
    // name, two lines at most
    let name_top = pic.bottom() + 3.0 * s;
    let mut job = egui::text::LayoutJob::simple(c.label.clone(), bold(11.5 * s), ink(), inner.width());
    job.wrap.max_rows = 2;
    job.halign = egui::Align::Center;
    let gal = p.layout_job(job);
    p.galley(pos2(inner.center().x, name_top), gal, ink());
    // address and brightness, then the brightness bar
    let bar = Rect::from_min_size(pos2(inner.left(), inner.bottom() - 4.0 * s), vec2(inner.width(), 4.0 * s));
    let small = FontId::proportional(10.5 * s);
    let row_y = bar.top() - 3.0 * s;
    if z >= 1.3 {
        p.text(pos2(inner.left(), row_y), Align2::LEFT_BOTTOM, &c.address, small.clone(), muted());
    }
    p.text(pos2(inner.right(), row_y), Align2::RIGHT_BOTTOM, format!("{}%", c.pct), bold(10.5 * s), if c.pct > 0 { ink() } else { faint() });
    p.rect_filled(bar, bar.height() / 2.0, track());
    if c.pct > 0 {
        let lit = Rect::from_min_size(bar.min, vec2((bar.width() * c.pct as f32 / 100.0).max(bar.height()), bar.height()));
        let col = if peak > 4 { Color32::from_rgb(r, g, b) } else { ACCENT };
        // a near-black or very pale colour doesn't show on the track: use the accent
        let l = 0.299 * col.r() as f32 + 0.587 * col.g() as f32 + 0.114 * col.b() as f32;
        let col = if !(40.0..=235.0).contains(&l) { ACCENT } else { col };
        p.rect_filled(lit, bar.height() / 2.0, col);
    }
    // picked: a tick in the corner
    let dot = 8.0 * s;
    if c.picked {
        let at = rect.left_top() + vec2(dot + 4.0 * s, dot + 4.0 * s);
        p.circle_filled(at, dot, ACCENT);
        modern::tick(p, at, dot * 1.1, Color32::WHITE);
    }
    // in the scene being made
    if seq_open {
        let at = rect.right_top() + vec2(-dot - 4.0 * s, dot + 4.0 * s);
        if c.in_step {
            p.circle_filled(at, dot * 0.8, YELLOW);
        } else {
            p.circle_stroke(at, dot * 0.7, Stroke::new(1.5_f32, faint()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlaps(places: &[(f32, f32)]) -> bool {
        let r = |(x, y): (f32, f32)| Rect::from_min_size(pos2(x, y), BLOCK).shrink(2.0);
        (0..places.len()).any(|i| (i + 1..places.len()).any(|j| r(places[i]).intersects(r(places[j]))))
    }

    /// Each kind of light gets a row of its own; rows wrap at the screen's width.
    #[test]
    fn rows_by_kind() {
        let lights = [(0, None), (1, None), (1, None), (2, None), (1, None), (2, None)];
        let p = layout(&lights, 1000.0);
        assert_eq!(p[0], (MARGIN, MARGIN));
        assert_eq!(p[1], (MARGIN, MARGIN + STEP.y));
        assert_eq!(p[2], (MARGIN + STEP.x, MARGIN + STEP.y));
        assert_eq!(p[4], (MARGIN + 2.0 * STEP.x, MARGIN + STEP.y));
        assert_eq!(p[3].1, MARGIN + 2.0 * STEP.y);
        assert_eq!(p[5], (MARGIN + STEP.x, MARGIN + 2.0 * STEP.y));
        // three fit on a row this narrow
        let many = vec![(0, None); 7];
        let p = layout(&many, MARGIN * 2.0 + BLOCK.x + 2.0 * STEP.x);
        assert_eq!(p[3], (MARGIN, MARGIN + STEP.y));
        assert_eq!(p[6], (MARGIN, MARGIN + 2.0 * STEP.y));
        // single lights of different kinds share a row
        let p = layout(&[(0, None), (1, None), (2, None)], 1000.0);
        assert!(p.iter().all(|(_, y)| *y == MARGIN));
    }

    /// Lights without a place go round the ones that have one; places of their own are kept.
    #[test]
    fn rows_go_round_placed_lights() {
        let lights = [(0, None), (0, Some((MARGIN + STEP.x + 10.0, MARGIN + 5.0))), (0, None), (0, None)];
        let p = layout(&lights, 1000.0);
        assert_eq!(p[1], (MARGIN + STEP.x + 10.0, MARGIN + 5.0));
        assert!(!overlaps(&p));
    }

    /// Cards shrink when the places wouldn't fit, never below 0.7.
    #[test]
    fn cards_shrink_to_fit() {
        let lights = vec![(0, None); 10];
        assert_eq!(scale_for(&lights, vec2(2000.0, 1000.0), 1.45), 1.45);
        let far = [(0, Some((900.0, 500.0)))];
        let z = scale_for(&far, vec2(1000.0, 800.0), 1.45);
        assert!(z < 1.45 && z >= 0.7, "{z}");
        assert!((900.0 + BLOCK.x) * z <= 1000.0 + 0.5);
    }
}
