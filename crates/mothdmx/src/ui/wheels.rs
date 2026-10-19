//! Colour and gobo wheel slots: how a slot is drawn everywhere (tiles), the slot editor used by the Fixture
//! Creator and by the "Colours & gobos" window (pick the colour a slot gives, draw its gobo with the gobo maker or
//! take a picture from the fixture library's Gobos folder), and the gobo maker's drawing code.

use super::assets::{self, Assets};
use super::gobo_ai;
use super::modern as m;
use super::theme::*;
use super::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextureHandle, Ui};
use mothdmx_core::fixture::{ChannelRole as R, FixtureDef, GoboPic, GoboShape, Wheel, WheelSlot};
use std::f32::consts::{PI, TAU};
use std::time::Duration;

/// Colours a slot can be given with one click. The names match the colour names MothDMX understands, so a slot
/// named "Light blue" shows light blue even without a picked colour.
pub const PALETTE: [(&str, [u8; 3]); 18] = [
    ("Red", [255, 0, 0]),
    ("Orange", [255, 128, 0]),
    ("Amber", [255, 170, 0]),
    ("Yellow", [255, 230, 0]),
    ("Lime", [170, 255, 0]),
    ("Green", [0, 220, 0]),
    ("Cyan", [0, 230, 230]),
    ("Light blue", [90, 180, 255]),
    ("Blue", [0, 60, 255]),
    ("Dark blue", [0, 0, 200]),
    ("Lavender", [180, 150, 255]),
    ("Purple", [150, 0, 255]),
    ("Magenta", [255, 0, 220]),
    ("Pink", [255, 110, 180]),
    ("UV", [110, 0, 255]),
    ("CTO", [255, 190, 120]),
    ("Warm white", [255, 220, 170]),
    ("White", [255, 255, 255]),
];

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

// ----------------------------------------------------------------- drawing

/// Draw a gobo made with the gobo maker into `rect`: light shapes in a dark disc (dark in light when inverted).
pub fn paint_gobo(p: &Painter, rect: Rect, g: &GoboPic) {
    paint_gobo_in(p, rect, g, Color32::WHITE);
}

/// `paint_gobo` with the light in colour `light` (a beam through a colour wheel).
pub fn paint_gobo_in(p: &Painter, rect: Rect, g: &GoboPic, light: Color32) {
    let (bg, fg) = if g.invert { (light, Color32::from_gray(15)) } else { (Color32::from_gray(15), light) };
    p.extend(gobo_shapes(rect, g, bg, fg));
}

/// The shapes of a drawn gobo in `rect`: the disc in `bg`, the pattern in `fg`. The 3D stage projects them onto the room.
pub fn gobo_shapes(rect: Rect, g: &GoboPic, bg: Color32, fg: Color32) -> Vec<Shape> {
    let mut out = Vec::new();
    let c = rect.center();
    let r = rect.width().min(rect.height()) / 2.0 - 0.5;
    out.push(Shape::circle_filled(c, r, bg));
    let r = r * 0.92;
    let k = (g.size.clamp(5, 100) as f32) / 100.0;
    let n = g.count.clamp(1, 24) as usize;
    let turn = (g.turn as f32).to_radians() - PI / 2.0; // 0° points up
    let at = |a: f32, d: f32| c + vec2((a + turn).cos(), (a + turn).sin()) * d;
    let fill = |pts: Vec<Pos2>| Shape::convex_polygon(pts, fg, Stroke::new(0.6_f32, fg));
    match g.shape {
        GoboShape::Open => {
            out.push(Shape::circle_filled(c, r, fg));
        }
        GoboShape::Spot => {
            out.push(Shape::circle_filled(c, r * k, fg));
        }
        GoboShape::Ring => {
            let w = (r * k * 0.8).max(1.0);
            out.push(Shape::circle_stroke(c, r - w / 2.0, Stroke::new(w, fg)));
        }
        GoboShape::Rings => {
            let gap = r / n as f32;
            let w = (gap * k * 0.9).max(1.0);
            for i in 0..n {
                out.push(Shape::circle_stroke(c, gap * (i + 1) as f32 - w / 2.0, Stroke::new(w, fg)));
            }
        }
        GoboShape::Dots => {
            if n == 1 {
                out.push(Shape::circle_filled(c, r * k, fg));
            } else {
                let s = (PI / n as f32).sin();
                let dr = r * s / (1.0 + s) * (0.3 + 0.7 * k);
                for i in 0..n {
                    out.push(Shape::circle_filled(at(TAU * i as f32 / n as f32, r - dr), dr, fg));
                }
            }
        }
        GoboShape::Star => {
            let n = n.max(3);
            let (outer, inner) = (r * (0.5 + 0.5 * k), r * (0.5 + 0.5 * k) * 0.42);
            for i in 0..n {
                let a = TAU * i as f32 / n as f32;
                let h = PI / n as f32;
                out.push(fill(vec![c, at(a - h, inner), at(a, outer), at(a + h, inner)]));
            }
        }
        GoboShape::Polygon => {
            let n = n.max(3);
            out.push(fill((0..n).map(|i| at(TAU * i as f32 / n as f32, r * k)).collect()));
        }
        GoboShape::Petals => {
            let len = r * (0.4 + 0.6 * k);
            let wid = (len * 0.42).min(len * (PI / n as f32).sin() * 1.6);
            for i in 0..n {
                let a = TAU * i as f32 / n as f32 + turn;
                let (u, v) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
                let mid = c + u * (len / 2.0 + r * 0.04);
                out.push(fill((0..20).map(|t| {
                    let t = TAU * t as f32 / 20.0;
                    mid + u * t.cos() * len / 2.0 + v * t.sin() * wid / 2.0
                }).collect()));
            }
        }
        GoboShape::Rays => {
            let half = PI / n as f32 * k.max(0.1);
            for i in 0..n {
                let a = TAU * i as f32 / n as f32;
                let mut pts = vec![c];
                pts.extend((0..=6).map(|t| at(a - half + 2.0 * half * t as f32 / 6.0, r)));
                out.push(fill(pts));
            }
        }
        GoboShape::Lines => {
            // bands across the disc, cut to its edge
            let pitch = 2.0 * r / n as f32;
            let w = pitch * (0.15 + 0.75 * k);
            let rot = |q: egui::Vec2| {
                let a = turn + PI / 2.0;
                c + vec2(q.x * a.cos() - q.y * a.sin(), q.x * a.sin() + q.y * a.cos())
            };
            for i in 0..n {
                let mid = -r + pitch * (i as f32 + 0.5);
                let (y0, y1) = ((mid - w / 2.0).max(-r), (mid + w / 2.0).min(r));
                let ys: Vec<f32> = (0..=8).map(|t| y0 + (y1 - y0) * t as f32 / 8.0).collect();
                let mut pts: Vec<Pos2> = ys.iter().map(|y| rot(vec2((r * r - y * y).max(0.0).sqrt(), *y))).collect();
                pts.extend(ys.iter().rev().map(|y| rot(vec2(-(r * r - y * y).max(0.0).sqrt(), *y))));
                out.push(fill(pts));
            }
        }
        GoboShape::Spiral => {
            let w = (r * 0.28 * k / (n as f32).sqrt()).max(1.0);
            for i in 0..n {
                let base = TAU * i as f32 / n as f32;
                let pts: Vec<Pos2> = (0..=40).map(|t| {
                    let t = t as f32 / 40.0;
                    at(base + t * 2.4 * PI, (r - w / 2.0) * t)
                }).collect();
                out.push(Shape::line(pts, Stroke::new(w, fg)));
            }
        }
        GoboShape::Cross => {
            let w = r * (0.1 + 0.6 * k) / 2.0;
            for a in [0.0, PI / 2.0] {
                let (u, v) = (vec2((a + turn).cos(), (a + turn).sin()), vec2(-(a + turn).sin(), (a + turn).cos()));
                let l = (r * r - w * w).max(0.0).sqrt();
                out.push(fill(vec![c - u * l - v * w, c + u * l - v * w, c + u * l + v * w, c - u * l + v * w]));
            }
        }
        GoboShape::Breakup => {
            // blobs at made-up but fixed places: the same count always gives the same pattern
            let mut seed = 0x9E37_79B9u32 ^ (n as u32 * 7919);
            let mut rnd = || {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed % 10_000) as f32 / 10_000.0
            };
            for _ in 0..n * 2 {
                let rad = r * (0.06 + 0.16 * rnd()) * (0.5 + k);
                let d = rnd().sqrt() * (r - rad).max(0.0);
                let a = rnd() * TAU;
                out.push(Shape::circle_filled(at(a, d), rad, fg));
            }
        }
    }
    out
}

/// Draw a wheel slot into a tile: a picked colour, its picture, its drawn gobo, colour stripes from its name, or
/// its name. `pic` is the slot's picture (`Assets::get` on Colors/ or Gobos/).
pub fn paint_slot(p: &Painter, r: Rect, slot: &WheelSlot, pic: Option<&TextureHandle>, gobo_wheel: bool) {
    if !gobo_wheel && slot.colour.is_some() {
        stripes(p, r, &slot.colours());
        return;
    }
    if let Some(t) = pic {
        if gobo_wheel {
            p.circle_filled(r.center(), r.width().min(r.height()) / 2.0, Color32::BLACK);
            assets::paint_fit(p, r.shrink(2.0), t);
        } else {
            p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        return;
    }
    if gobo_wheel {
        match &slot.gobo {
            Some(g) => paint_gobo(p, r.shrink(1.0), g),
            None => {
                p.circle_filled(r.center(), r.width().min(r.height()) / 2.0 - 1.0, Color32::from_gray(70));
                let short: String = slot.name().chars().take(5).collect();
                p.text(r.center(), Align2::CENTER_CENTER, short, m::font(9.5), Color32::WHITE);
            }
        }
        return;
    }
    let parts = slot.colours();
    if parts.is_empty() {
        p.rect_filled(r, 5.0, themed(Color32::from_gray(210)));
        let short: String = slot.name().chars().take(5).collect();
        p.text(r.center(), Align2::CENTER_CENTER, short, m::font(9.5), ink());
    } else {
        stripes(p, r, &parts);
    }
}

/// One stripe per colour, left to right: a split slot shows its two halves, "Red + Blue" red | blue.
fn stripes(p: &Painter, r: Rect, parts: &[(u8, u8, u8)]) {
    let n = parts.len().max(1);
    let sw = r.width() / n as f32;
    for (i, (cr, cg, cb)) in parts.iter().enumerate() {
        let sr = Rect::from_min_size(pos2(r.left() + i as f32 * sw, r.top()), vec2(sw, r.height()));
        let (first, last) = (i == 0, i + 1 == n);
        let rad = egui::CornerRadius { nw: if first { 5 } else { 0 }, sw: if first { 5 } else { 0 }, ne: if last { 5 } else { 0 }, se: if last { 5 } else { 0 } };
        p.rect_filled(sr, rad, Color32::from_rgb(*cr, *cg, *cb));
    }
}

/// A clickable tile (colour preset, gobo) with a ring around the current one.
pub fn tile(ui: &mut Ui, size: egui::Vec2, selected: bool, bg: Color32, paint: impl FnOnce(&Painter, Rect)) -> egui::Response {
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    p.rect_filled(rect, 6.0, bg);
    paint(&p.with_clip_rect(rect.shrink(1.0)), rect);
    if selected {
        p.rect_stroke(rect.expand(1.0), 7.0, Stroke::new(3.0_f32, m::ACCENT), StrokeKind::Outside);
        p.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, super::theme::bg()), StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_stroke(rect, 6.0, Stroke::new(2.0_f32, accent_dark()), StrokeKind::Inside);
    } else {
        p.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, themed(Color32::from_black_alpha(40))), StrokeKind::Inside);
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

// ----------------------------------------------------------------- slot editor

/// A name nobody chose: empty, "Colour 3", "Gobo 2", "Slot 1", or a palette / shape name (those get replaced when
/// another colour or shape is picked).
fn is_default_name(label: &str) -> bool {
    let l = label.trim();
    let numbered = ["Colour ", "Color ", "Gobo ", "Slot "].iter().any(|p| l.strip_prefix(p).map(|n| n.chars().all(|c| c.is_ascii_digit())).unwrap_or(false));
    let palette = |n: &str| PALETTE.iter().any(|(p, _)| p.eq_ignore_ascii_case(n.trim()));
    l.is_empty()
        || numbered
        || palette(l)
        || l.split_once(" / ").is_some_and(|(a, b)| palette(a) && palette(b))
        || GoboShape::ALL.iter().any(|s| s.label().eq_ignore_ascii_case(l))
}

/// Palette name of a colour, if it is one.
fn palette_name(c: [u8; 3]) -> Option<&'static str> {
    PALETTE.iter().find(|(_, p)| *p == c).map(|(n, _)| *n)
}

/// Name for a slot from its picked colours: "Red", or "Red / White" for half and half.
fn auto_name(slot: &WheelSlot) -> Option<String> {
    let a = palette_name(slot.colour?)?;
    match slot.colour2 {
        Some(c2) => Some(format!("{a} / {}", palette_name(c2)?)),
        None => Some(a.to_string()),
    }
}

/// Default name for a new slot.
fn new_name(gobo: bool, n: usize) -> String {
    format!("{} {}", if gobo { "Gobo" } else { "Colour" }, n)
}

#[derive(Default)]
pub struct SlotEditor {
    pub selected: Option<usize>,
    /// Half of a split colour slot the palette sets (0 left, 1 right).
    half: usize,
    /// Showing the library's gobo pictures.
    browse: bool,
    /// Sub-folder of Gobos/ being shown ("" = the main folder); None until listed.
    folder: Option<String>,
    folders: Vec<String>,
    files: Vec<String>,
    /// Where gobo pictures are made with AI (an OpenAI key, `AiSettings::images`), set by the window every frame;
    /// None = not available.
    pub images: Option<mothdmx_core::ai::Endpoint>,
    /// "Make a picture with AI": the description, the picture being made, and what went wrong.
    ai_text: String,
    making: Option<gobo_ai::Making>,
    ai_error: Option<String>,
}

/// The slots of one wheel, each with its picture, name and DMX value, and below them the editor for the selected
/// slot: a colour palette for colour wheels, the gobo maker and the library's pictures for gobo wheels.
/// Returns a DMX value to send to the fixture when the user picks or tries a slot, so they can see it.
pub fn slot_editor(ui: &mut Ui, ed: &mut SlotEditor, slots: &mut Vec<WheelSlot>, gobo: bool, assets: &mut Assets, current: Option<u8>) -> Option<u8> {
    if ed.selected.is_some_and(|k| k >= slots.len()) {
        ed.selected = None;
    }
    // a gobo picture made with AI is ready: save it and put it on its slot
    if let Some(res) = ed.making.as_ref().and_then(|mk| mk.poll()) {
        let mk = ed.making.take().expect("polled above");
        ed.ai_error = match res.and_then(|png| gobo_ai::save(&gobo_ai::dir(), &mk.label, &png)) {
            Ok(image) => (!gobo_ai::apply(slots, mk.value, &image)).then(|| format!("The picture for \"{}\" is saved in {}, but that gobo isn't on the wheel any more.", mk.label, gobo_ai::FOLDER)),
            Err(e) => Some(e),
        };
    }
    let mut test = None;
    // the list and the editor side by side when there is room, else the editor below the list
    if ui.available_width() >= 820.0 {
        ui.columns(2, |cols| {
            let (left, right) = cols.split_at_mut(1);
            left[0].with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                test = test.or(slot_list(ui, ed, slots, gobo, assets, current));
            });
            right[0].with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                if ed.selected.is_none() {
                    m::hint(ui, if gobo { "Select a gobo on the left to draw its picture." } else { "Select a colour on the left to pick its colour." });
                }
                test = test.or(slot_detail(ui, ed, slots, gobo, assets));
            });
        });
    } else {
        test = slot_list(ui, ed, slots, gobo, assets, current);
        test = test.or(slot_detail(ui, ed, slots, gobo, assets));
    }
    test
}

fn slot_list(ui: &mut Ui, ed: &mut SlotEditor, slots: &mut Vec<WheelSlot>, gobo: bool, assets: &mut Assets, current: Option<u8>) -> Option<u8> {
    let ctx = ui.ctx().clone();
    let folder = if gobo { "Gobos" } else { "Colors" };
    let mut test = None;
    if slots.is_empty() {
        m::hint(ui, if gobo { "No gobos yet. Add one for each gobo on the wheel." } else { "No colours yet. Add one for each colour on the wheel." });
    }
    let mut remove = None;
    for k in 0..slots.len() {
        let sel = ed.selected == Some(k);
        ui.horizontal(|ui| {
            let pic = assets.get(&ctx, folder, &slots[k].image);
            let bg = themed(if gobo { Color32::from_gray(235) } else { Color32::from_gray(210) });
            let on = sel || (ed.selected.is_none() && current == Some(slots[k].value));
            let r = tile(ui, vec2(40.0, 40.0), on, bg, |p, r| paint_slot(p, r, &slots[k], pic.as_ref(), gobo));
            if r.on_hover_text("Edit this slot (and show it on the fixture)").clicked() {
                ed.selected = Some(k);
                test = Some(slots[k].value);
            }
            let te = ui.add(egui::TextEdit::singleline(&mut slots[k].label).desired_width(140.0).hint_text("Name"));
            if te.gained_focus() {
                ed.selected = Some(k);
            }
            let mut v = slots[k].value;
            if ui.add(egui::DragValue::new(&mut v).range(0..=255).prefix("DMX ")).on_hover_text("The DMX value that selects this slot").changed() {
                slots[k].value = v;
                ed.selected = Some(k);
                test = Some(v);
            }
            if m::pill(ui, "Try", false).on_hover_text("Send this value to the fixture").clicked() {
                ed.selected = Some(k);
                test = Some(v);
            }
            if m::pill(ui, "Remove", false).clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(k) = remove {
        slots.remove(k);
        ed.selected = None;
    }
    if m::pill(ui, "+  Add a slot", false).on_hover_text("Adds a slot after the last one; set its DMX value").clicked() {
        let v = slots.iter().map(|s| s.value).max().map(|v| v.saturating_add(10)).unwrap_or(0);
        slots.push(WheelSlot::new(v, &new_name(gobo, slots.len() + 1)));
        ed.selected = Some(slots.len() - 1);
        test = Some(v);
    }
    test
}

/// The editor for the selected slot. Returns its value when the user picked something, to show it on the fixture.
fn slot_detail(ui: &mut Ui, ed: &mut SlotEditor, slots: &mut [WheelSlot], gobo: bool, assets: &mut Assets) -> Option<u8> {
    let k = ed.selected.filter(|k| *k < slots.len())?;
    let mut test = None;
    egui::Frame::default().fill(page()).corner_radius(8).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let picked = if gobo { gobo_maker(ui, ed, &mut slots[k], assets) } else { colour_picker(ui, ed, &mut slots[k]) };
        if picked {
            test = Some(slots[k].value);
        }
    });
    test
}

/// Palette + any colour for one colour slot, as one colour or half and half. Returns true when a colour was picked.
fn colour_picker(ui: &mut Ui, ed: &mut SlotEditor, slot: &mut WheelSlot) -> bool {
    let mut picked = false;
    let split = slot.colour2.is_some();
    ui.horizontal(|ui| {
        if m::pill(ui, "One colour", !split).clicked() && split {
            slot.colour2 = None;
            ed.half = 0;
            picked = true;
        }
        if m::pill(ui, "Half and half", split).on_hover_text("A split colour: the wheel stops between two colours, e.g. red | white").clicked() && !split {
            let first = slot.colour.unwrap_or_else(|| {
                let (r, g, b) = mothdmx_core::fixture::mix_colours(&slot.colours()).unwrap_or((255, 0, 0));
                [r, g, b]
            });
            slot.colour = Some(first);
            slot.colour2 = Some([255, 255, 255]);
            ed.half = 1;
            picked = true;
        }
    });
    let split = slot.colour2.is_some();
    if split {
        ui.horizontal(|ui| {
            for (h, label) in [(0, "Left half"), (1, "Right half")] {
                let c = if h == 0 { slot.colour } else { slot.colour2 }.unwrap_or([255, 255, 255]);
                if tile(ui, vec2(56.0, 40.0), ed.half == h, rgb(c), |_, _| {}).on_hover_text(label).clicked() {
                    ed.half = h;
                }
            }
            ui.label(egui::RichText::new("Click a half, then pick its colour.").size(12.0).color(muted()));
        });
    } else {
        ed.half = 0;
    }
    let target = |slot: &WheelSlot, half: usize| if half == 1 { slot.colour2 } else { slot.colour };
    let set = |slot: &mut WheelSlot, half: usize, c: [u8; 3]| {
        if half == 1 {
            slot.colour2 = Some(c);
        } else {
            slot.colour = Some(c);
        }
    };
    m::sub_heading(
        ui,
        &if split {
            format!("What colour is the {} half of \"{}\"?", if ed.half == 1 { "right" } else { "left" }, slot.name())
        } else {
            format!("What colour does \"{}\" give? Look at the light and pick the closest.", slot.name())
        },
    );
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (name, c) in PALETTE {
            if tile(ui, vec2(32.0, 32.0), target(slot, ed.half) == Some(c), rgb(c), |_, _| {}).on_hover_text(name).clicked() {
                set(slot, ed.half, c);
                // half and half: the next pick goes to the other half
                if split && ed.half == 0 {
                    ed.half = 1;
                }
                picked = true;
            }
        }
    });
    ui.horizontal(|ui| {
        let mut c = target(slot, ed.half).unwrap_or_else(|| {
            let (r, g, b) = mothdmx_core::fixture::mix_colours(&slot.colours()).unwrap_or((255, 255, 255));
            [r, g, b]
        });
        ui.label(egui::RichText::new(if split { "Any other colour for this half:" } else { "Any other colour:" }).color(muted()));
        if ui.color_edit_button_srgb(&mut c).changed() {
            set(slot, ed.half, c);
            picked = true;
        }
        if slot.colour.is_some() && m::pill(ui, "No colour (use the name)", false).clicked() {
            slot.colour = None;
            slot.colour2 = None;
        }
    });
    if picked && is_default_name(&slot.label) {
        if let Some(n) = auto_name(slot) {
            slot.label = n;
        }
    }
    picked
}

/// The gobo maker for one gobo slot. Returns true when a shape or picture was picked.
fn gobo_maker(ui: &mut Ui, ed: &mut SlotEditor, slot: &mut WheelSlot, assets: &mut Assets) -> bool {
    let ctx = ui.ctx().clone();
    let mut picked = false;
    let pic = assets.get(&ctx, "Gobos", &slot.image);
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(112.0, 112.0), Sense::hover());
        ui.painter().rect_filled(r, 10.0, themed(Color32::from_gray(235)));
        paint_slot(ui.painter(), r.shrink(6.0), slot, pic.as_ref(), true);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            m::sub_heading(ui, "Draw it: pick the shape that looks most like this gobo");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for shape in GoboShape::ALL {
                    let on = pic.is_none() && slot.gobo.map(|g| g.shape) == Some(shape);
                    let mut g = shape.pic();
                    if let Some(cur) = slot.gobo {
                        g.invert = cur.invert;
                    }
                    if tile(ui, vec2(40.0, 40.0), on, themed(Color32::from_gray(235)), |p, r| paint_gobo(p, r.shrink(3.0), &g)).on_hover_text(shape.label()).clicked() {
                        slot.gobo = Some(g);
                        slot.image.clear();
                        if is_default_name(&slot.label) {
                            slot.label = shape.label().to_string();
                        }
                        picked = true;
                    }
                }
            });
        });
    });
    if let (Some(mut g), None) = (slot.gobo, &pic) {
        let uses_count = !matches!(g.shape, GoboShape::Open | GoboShape::Spot | GoboShape::Ring | GoboShape::Cross);
        let uses_size = g.shape != GoboShape::Open;
        let uses_turn = !matches!(g.shape, GoboShape::Open | GoboShape::Spot | GoboShape::Ring | GoboShape::Rings);
        let min_count = if matches!(g.shape, GoboShape::Star | GoboShape::Polygon) { 3 } else { 1 };
        let v = ((g.count.max(1) - 1) as f32 * 255.0 / 23.0).round() as u8;
        let out = ui.add_enabled_ui(uses_count, |ui| m::fader(ui, "gobo-count", "How many", v, &g.count.to_string(), m::ACCENT, false, false)).inner;
        if let Some(nv) = out.set {
            g.count = (1 + (nv as f32 * 23.0 / 255.0).round() as u8).max(min_count);
        }
        let v = ((g.size.clamp(5, 100) - 5) as f32 * 255.0 / 95.0).round() as u8;
        let out = ui.add_enabled_ui(uses_size, |ui| m::fader(ui, "gobo-size", "Size", v, &format!("{}%", g.size), m::ACCENT, false, false)).inner;
        if let Some(nv) = out.set {
            g.size = 5 + (nv as f32 * 95.0 / 255.0).round() as u8;
        }
        let v = (g.turn.min(359) as f32 * 255.0 / 359.0).round() as u8;
        let out = ui.add_enabled_ui(uses_turn, |ui| m::fader(ui, "gobo-turn", "Turn", v, &format!("{}°", g.turn), m::ACCENT, false, false)).inner;
        if let Some(nv) = out.set {
            g.turn = (nv as f32 * 359.0 / 255.0).round() as u16;
        }
        ui.horizontal(|ui| {
            if m::pill(ui, "Light shapes", !g.invert).clicked() {
                g.invert = false;
            }
            if m::pill(ui, "Dark shapes", g.invert).on_hover_text("Shadows in light, e.g. a breakup or window gobo").clicked() {
                g.invert = true;
            }
        });
        slot.gobo = Some(g);
    }
    ai_maker(ui, ed, slot);
    ui.horizontal_wrapped(|ui| {
        if m::pill(ui, if ed.browse { "Hide the library's gobo pictures" } else { "Pick a gobo picture from the fixture library…" }, ed.browse).clicked() {
            ed.browse = !ed.browse;
        }
        if (slot.gobo.is_some() || !slot.image.trim().is_empty()) && m::pill(ui, "No picture", false).clicked() {
            slot.gobo = None;
            slot.image.clear();
        }
    });
    if ed.browse && browser(ui, ed, slot, assets) {
        picked = true;
    }
    picked
}

/// "Make a picture with AI" for one gobo slot: OpenAI's image model draws what the user describes. Only with an
/// OpenAI key; otherwise it says how to get one.
fn ai_maker(ui: &mut Ui, ed: &mut SlotEditor, slot: &WheelSlot) {
    m::sub_heading(ui, "Or make a picture with AI");
    let Some(ep) = ed.images.clone() else {
        m::hint(ui, "Needs an OpenAI API key: open Setup → AI Settings, choose OpenAI, paste your key and press Test. Then describe the gobo here and AI draws it.");
        return;
    };
    if let Some(mk) = &ed.making {
        ui.horizontal(|ui| {
            ui.spinner();
            m::hint(ui, &format!("Making a picture for \"{}\"… {} s (about half a minute)", mk.label, mk.started.elapsed().as_secs()));
        });
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        return;
    }
    ui.add(
        egui::TextEdit::multiline(&mut ed.ai_text)
            .desired_rows(2)
            .desired_width(f32::INFINITY)
            .hint_text("What does this gobo look like? e.g. \"three curved blades meeting in the middle, like a fan\""),
    );
    ui.horizontal_wrapped(|ui| {
        let ok = !ed.ai_text.trim().is_empty();
        let r = m::action_on(ui, "Make picture", true, ok).on_hover_text("OpenAI draws the gobo; it replaces this slot's picture");
        if r.clicked() && ok {
            match gobo_ai::Making::start(ui.ctx(), &ep, slot.value, &slot.name(), &ed.ai_text) {
                Ok(mk) => {
                    ed.making = Some(mk);
                    ed.ai_error = None;
                }
                Err(e) => ed.ai_error = Some(e),
            }
        }
        ui.label(egui::RichText::new("Made by OpenAI's gpt-image-2 with your key: a few cents per picture.").size(12.0).color(muted()));
    });
    if let Some(e) = &ed.ai_error {
        ui.colored_label(themed(RED), e);
    }
}

fn is_picture(name: &str) -> bool {
    let l = name.to_lowercase();
    [".bmp", ".gif", ".png", ".jpg", ".jpeg"].iter().any(|e| l.ends_with(e))
}

/// The fixture library's Gobos folder, one sub-folder at a time. Returns true when a picture was picked.
fn browser(ui: &mut Ui, ed: &mut SlotEditor, slot: &mut WheelSlot, assets: &mut Assets) -> bool {
    let ctx = ui.ctx().clone();
    let root = assets.dir("Gobos");
    let list = |dir: &std::path::Path| -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            // by name only: checking each file is slow on big folders (thousands of pictures)
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| is_picture(n)).collect())
            .unwrap_or_default();
        v.sort_by_key(|s| s.to_lowercase());
        v
    };
    if ed.folder.is_none() {
        let mut f: Vec<String> = std::fs::read_dir(&root)
            .map(|rd| rd.flatten().filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).map(|e| e.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        f.sort_by_key(|s| s.to_lowercase());
        // the main folder holds most real gobo pictures (the sub-folders are per maker, lasers and macro labels)
        ed.files = list(&root);
        ed.folder = Some(String::new());
        ed.folders = f;
    }
    if ed.folders.is_empty() && ed.files.is_empty() {
        m::hint(ui, &format!("No gobo pictures found in {}.", root.display()));
        return false;
    }
    let cur = ed.folder.clone().unwrap_or_default();
    let shown = |f: &str| if f.is_empty() { "Main folder".to_string() } else { f.to_string() };
    let mut choose = None;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Folder").color(muted()));
        egui::ComboBox::from_id_salt("gobo-folder").width(220.0).selected_text(shown(&cur)).height(400.0).show_ui(ui, |ui| {
            for f in std::iter::once("").chain(ed.folders.iter().map(String::as_str)) {
                if ui.selectable_label(cur == f, shown(f)).clicked() {
                    choose = Some(f.to_string());
                }
            }
        });
        ui.label(egui::RichText::new(format!("{} pictures", ed.files.len())).size(12.0).color(muted()));
    });
    if let Some(f) = choose {
        ed.files = list(&if f.is_empty() { root.clone() } else { root.join(&f) });
        ed.folder = Some(f);
    }
    let cur = ed.folder.clone().unwrap_or_default();
    let per_row = ((ui.available_width() - 16.0) / 52.0).floor().max(1.0) as usize;
    let rows = ed.files.len().div_ceil(per_row);
    let mut picked = None;
    egui::ScrollArea::vertical().id_salt("gobo-pictures").max_height(270.0).auto_shrink([false, true]).show_rows(ui, 52.0, rows, |ui, range| {
        for row in range {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for file in ed.files.iter().skip(row * per_row).take(per_row) {
                    let rel = if cur.is_empty() { file.clone() } else { format!("{cur}\\{file}") };
                    let t = assets.get(&ctx, "Gobos", &rel);
                    let on = slot.image.eq_ignore_ascii_case(&rel);
                    let r = tile(ui, vec2(46.0, 46.0), on, Color32::BLACK, |p, r| {
                        if let Some(t) = &t {
                            assets::paint_fit(p, r.shrink(2.0), t);
                        }
                    });
                    if r.on_hover_text(file.as_str()).clicked() {
                        picked = Some((rel, file.clone()));
                    }
                }
            });
        }
    });
    if let Some((rel, file)) = picked {
        slot.image = rel;
        slot.gobo = None;
        if is_default_name(&slot.label) {
            slot.label = std::path::Path::new(&file).file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or(file);
        }
        return true;
    }
    false
}

/// Slots ready to save: sorted by value, one per value, every one named, every gobo with a picture.
pub fn tidy(slots: &mut Vec<WheelSlot>, gobo: bool) {
    slots.sort_by_key(|s| s.value);
    slots.dedup_by_key(|s| s.value);
    for (k, s) in slots.iter_mut().enumerate() {
        if s.label.trim().is_empty() {
            s.label = new_name(gobo, k + 1);
        }
    }
    if gobo {
        placeholder_gobos(slots);
    }
}

/// Gobos without a picture get a drawn one: the open position an open disc, a name that says a shape ("Stars",
/// "Flower") that shape, the rest a different shape each, so they can be told apart until the user picks the real
/// picture.
pub fn placeholder_gobos(slots: &mut [WheelSlot]) {
    use GoboShape::*;
    const ORDER: [GoboShape; 11] = [Dots, Star, Petals, Rays, Spiral, Rings, Breakup, Lines, Polygon, Cross, Ring];
    let mut used: Vec<GoboShape> = slots.iter().filter_map(|s| s.gobo.map(|g| g.shape)).collect();
    used.extend(slots.iter().filter(|s| s.image.is_empty() && s.gobo.is_none()).filter_map(|s| GoboShape::from_name(&s.name())));
    for s in slots.iter_mut().filter(|s| s.image.is_empty() && s.gobo.is_none()) {
        let shape = GoboShape::from_name(&s.name()).unwrap_or_else(|| {
            let next = ORDER.into_iter().find(|x| !used.contains(x)).unwrap_or(ORDER[used.len() % ORDER.len()]);
            used.push(next);
            next
        });
        s.gobo = Some(shape.pic());
    }
}

// ----------------------------------------------------------------- "Colours & gobos" window

/// Edits the colour or gobo wheels of a patched fixture type: try each slot on the real fixtures, pick its colour
/// or picture, save into the location (and the custom fixture file, when it is one).
pub struct WheelWindow {
    def: usize,
    gobo: bool,
    wheel: usize,
    draft: Vec<Wheel>,
    ed: SlotEditor,
    name: String,
    saved: Option<String>,
}

impl WheelWindow {
    /// For library entry `def`. A fixture with a colour (gobo) wheel channel but no slots starts with its chart
    /// ranges, or empty.
    pub fn new(def: usize, d: &FixtureDef, gobo: bool) -> Self {
        let mut draft = if gobo { d.gobo_wheels.clone() } else { d.color_wheels.clone() };
        if draft.is_empty() {
            if let Some(ch) = d.find(if gobo { R::Gobo1 } else { R::Color1 }) {
                let rows = d.channels[ch].ranges.iter().filter(|r| !mothdmx_core::fixture::is_wheel_effect(&r.label));
                draft.push(Wheel { channel: ch, slots: rows.map(|r| WheelSlot::new(r.value(), &r.label)).collect() });
            }
        }
        Self { def, gobo, wheel: 0, draft, ed: SlotEditor::default(), name: d.display_name(), saved: None }
    }
}

pub fn show_window(app: &mut App, ctx: &egui::Context) {
    let Some(mut w) = app.wheel_win.take() else { return };
    w.ed.images = app.ai.settings.images();
    let mut open = true;
    let mut save = false;
    let mut close = false;
    let what = if w.gobo { "Gobos" } else { "Colours" };
    let mut win = egui::Window::new(format!("{what} of {}", w.name))
        .id(egui::Id::new("wheel-window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([920.0, 620.0])
        .frame(super::widgets::window_frame().inner_margin(egui::Margin::same(14)));
    // 920 × 620 inside, plus the margins and egui's title bar
    if let Some(pos) = super::widgets::opening_pos(ctx, "wheel-window", vec2(948.0, 676.0)) {
        win = win.current_pos(pos);
    }
    let shown = win.show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if w.draft.is_empty() {
                m::hint(ui, "This fixture has no wheel channel for this.");
                return;
            }
            m::hint(
                ui,
                if w.gobo {
                    "Click a slot: the selected fixtures (or all of this type) show it. Look at the beam, then draw a matching gobo or pick a picture from the fixture library."
                } else {
                    "Click a slot: the selected fixtures (or all of this type) show it. Look at the light, then pick the colour it really gives."
                },
            );
            if w.draft.len() > 1 {
                ui.horizontal(|ui| {
                    for i in 0..w.draft.len() {
                        if m::pill(ui, &format!("Wheel {}", i + 1), w.wheel == i).clicked() {
                            w.wheel = i;
                            w.ed.selected = None;
                        }
                    }
                });
            }
            w.wheel = w.wheel.min(w.draft.len() - 1);
            let ch = w.draft[w.wheel].channel;
            let (ids, current) = {
                let e = app.rt.engine.lock().unwrap();
                let sel: Vec<u32> = e.show.patch.iter().filter(|f| f.def == w.def && e.selected.contains(&f.id)).map(|f| f.id).collect();
                let ids = if sel.is_empty() { e.show.patch.iter().filter(|f| f.def == w.def).map(|f| f.id).collect() } else { sel };
                let cur = ids.first().and_then(|id| e.fixture_slot(*id, ch)).map(|s| e.programmer.get(&s).copied().unwrap_or(e.output()[s]));
                (ids, cur)
            };
            egui::ScrollArea::vertical().id_salt("wheel-window-scroll").max_height(ui.available_height() - 60.0).auto_shrink([false, true]).show(ui, |ui| {
                if let Some(v) = slot_editor(ui, &mut w.ed, &mut w.draft[w.wheel].slots, w.gobo, &mut app.assets, current) {
                    let mut e = app.rt.engine.lock().unwrap();
                    for id in &ids {
                        e.set_channel(*id, ch, v);
                    }
                    w.saved = None;
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if m::action(ui, "Save", true).clicked() {
                    save = true;
                }
                if m::action(ui, "Close", false).clicked() {
                    close = true;
                }
                if let Some(s) = &w.saved {
                    ui.label(egui::RichText::new(s).size(12.0).color(themed(TEAL)));
                }
            });
        });
    if let Some(r) = shown {
        super::widgets::remember_pos(ctx, "wheel-window", &r.response);
    }
    if save {
        let gobo = w.gobo;
        for wh in &mut w.draft {
            tidy(&mut wh.slots, gobo);
        }
        let custom_dir = app.custom_dir();
        let (updated, fixtures) = {
            let mut e = app.rt.engine.lock().unwrap();
            let src = e.show.library.get(w.def).and_then(|d| d.source.clone());
            let targets: Vec<usize> = (0..e.show.library.len()).filter(|&i| i == w.def || (src.is_some() && e.show.library[i].source == src)).collect();
            for &i in &targets {
                let d = &mut e.show.library[i];
                if gobo {
                    d.gobo_wheels = w.draft.clone();
                } else {
                    d.color_wheels = w.draft.clone();
                }
            }
            let n = e.show.patch.iter().filter(|f| targets.contains(&f.def)).count();
            (e.show.library.get(w.def).cloned(), n)
        };
        let mut note = format!("Saved for the {fixtures} fixture(s) in this location.");
        if let Some(d) = updated.filter(|d| mothdmx_core::custom::is_custom(d, &custom_dir)) {
            let draft = w.draft.clone();
            let change = |f: &mut FixtureDef| {
                if gobo {
                    f.gobo_wheels = draft;
                } else {
                    f.color_wheels = draft;
                }
            };
            match mothdmx_core::custom::update(&custom_dir, &d, change) {
                Ok(_) => {
                    note.push_str(" Also saved in My_Custom_Fixtures, for fixtures you add later.");
                    app.reload_library();
                }
                Err(err) => note = format!("Saved in this location, but not in My_Custom_Fixtures: {err}"),
            }
        }
        w.saved = Some(note);
    }
    if open && !close {
        app.wheel_win = Some(w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_names_are_replaced_chosen_names_kept() {
        for n in ["", "Colour 1", "Gobo 12", "Slot 3", "light blue", "Dots", "Red / White"] {
            assert!(is_default_name(n), "{n}");
        }
        for n in ["Congo blue", "Colour wheel", "Gobo 1a", "My stars", "Red / Congo"] {
            assert!(!is_default_name(n), "{n}");
        }
    }

    #[test]
    fn palette_names_give_their_own_colour() {
        // a slot named from the palette shows that colour even without the picked colour saved
        for (name, c) in PALETTE {
            let named = WheelSlot::new(0, name).colours();
            assert_eq!(named.len(), 1, "{name}");
            let (r, g, b) = named[0];
            let close = |a: u8, b: u8| (a as i32 - b as i32).abs() <= 30;
            assert!(close(r, c[0]) && close(g, c[1]) && close(b, c[2]), "{name}: {:?} vs {:?}", named[0], c);
        }
    }

    #[test]
    fn split_slots_are_named_after_both_halves() {
        let mut s = WheelSlot::new(80, "Colour 5");
        s.colour = Some([255, 0, 0]);
        assert_eq!(auto_name(&s).as_deref(), Some("Red"));
        s.colour2 = Some([255, 255, 255]);
        assert_eq!(auto_name(&s).as_deref(), Some("Red / White"));
        s.colour2 = Some([1, 2, 3]);
        assert_eq!(auto_name(&s), None, "a colour that isn't in the palette keeps the name");
    }

    #[test]
    fn tidy_sorts_dedups_and_names() {
        let mut v = vec![WheelSlot::new(40, ""), WheelSlot::new(10, "Red"), WheelSlot::new(40, "x")];
        tidy(&mut v, false);
        assert_eq!(v.iter().map(|s| (s.value, s.label.as_str())).collect::<Vec<_>>(), vec![(10, "Red"), (40, "Colour 2")]);
        assert!(v.iter().all(|s| s.gobo.is_none()), "colour slots get no gobo pictures");
    }

    /// Gobos without a picture get a different placeholder each; named ones their shape; pictures are kept.
    #[test]
    fn gobos_get_placeholder_pictures() {
        let mut v: Vec<WheelSlot> = ["Open", "Gobo 1", "Stars", "Gobo 3", "Gobo 4", "Pic"].iter().enumerate().map(|(k, n)| WheelSlot::new(k as u8 * 16, n)).collect();
        v[5].image = "Patterns\\my-gobo.png".into();
        v[4].gobo = Some(GoboShape::Spiral.pic());
        tidy(&mut v, true);
        let shapes: Vec<Option<GoboShape>> = v.iter().map(|s| s.gobo.map(|g| g.shape)).collect();
        assert_eq!(shapes, [Some(GoboShape::Open), Some(GoboShape::Dots), Some(GoboShape::Star), Some(GoboShape::Petals), Some(GoboShape::Spiral), None]);
    }
}
