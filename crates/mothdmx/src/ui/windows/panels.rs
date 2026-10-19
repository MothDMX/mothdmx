//! Small tool windows: what is being sent (DMX output), submasters, override buttons, groups, the fog machine and the
//! master. They share one look with the rest of the app: the page colour behind white cards, a picture and a line
//! saying what the window is for, upright faders, round play / stop / back / next buttons and pills.

use super::*;
use super::super::modern as m;
use super::super::{control, manage, overrides, rail, ribbon, MainView};
use assets::Art;
use eframe::egui::{Align, CornerRadius, Layout, RichText, ScrollArea, TextureHandle, Vec2};

/// Space between cards and tiles.
const GAP: f32 = 10.0;

// ----------------------------------------------------------------- shared pieces

/// The body of a modern tool window: the page colour behind the cards, a margin all round, top-down layout.
fn body<T>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> T) -> T {
    let r = ui.max_rect();
    let fill = Rect::from_min_max(pos2(r.left() + 1.0, r.top()), pos2(r.right() - 1.0, r.bottom() - 1.0));
    ui.painter().rect_filled(fill, CornerRadius { nw: 0, ne: 0, sw: 9, se: 9 }, page());
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(12.0)).layout(Layout::top_down(Align::Min)));
    c.spacing_mut().item_spacing = vec2(8.0, 8.0);
    add(&mut c)
}

/// A picture, a title and a line saying what the window is for. `right` (`right_w` wide, laid out right to left)
/// adds controls on the right.
fn header(ui: &mut Ui, pic: &TextureHandle, title: &str, sub: &str, right_w: f32, right: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
        let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
        assets::paint_fit(ui.painter(), r, pic);
        let tw = (ui.available_width() - if right_w > 0.0 { right_w + 10.0 } else { 0.0 }).max(80.0);
        ui.vertical(|ui| {
            ui.set_width(tw);
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            ui.add(egui::Label::new(RichText::new(title).font(bold(15.0)).color(ink())).selectable(false));
            m::hint(ui, sub);
        });
        if right_w > 0.0 {
            ui.allocate_ui_with_layout(vec2(right_w, 44.0), Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                right(ui);
            });
        }
    });
}

/// A line of text that never wraps or gets selected.
fn text(ui: &mut Ui, t: impl Into<String>, font: FontId, col: Color32) {
    ui.add(egui::Label::new(RichText::new(t.into()).font(font).color(col)).selectable(false));
}

/// 0..255 as a percentage.
fn pct(v: u8) -> u32 {
    (v as u32 * 100 + 127) / 255
}

/// What a round button shows.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Glyph {
    Play,
    Stop,
    Back,
    Next,
    Up,
    Down,
    Plus,
    Cross,
}

fn paint_glyph(p: &egui::Painter, c: Pos2, k: f32, g: Glyph, col: Color32) {
    let tri = |pts: [(f32, f32); 3]| egui::Shape::convex_polygon(pts.iter().map(|&(x, y)| c + vec2(x, y) * k).collect(), col, Stroke::NONE);
    match g {
        Glyph::Play => {
            p.add(tri([(-4.0, -7.0), (7.0, 0.0), (-4.0, 7.0)]));
        }
        Glyph::Stop => {
            p.rect_filled(Rect::from_center_size(c, vec2(11.0, 11.0) * k), 2.0 * k, col);
        }
        Glyph::Back => {
            p.rect_filled(Rect::from_center_size(c + vec2(-5.5, 0.0) * k, vec2(2.6, 12.0) * k), 1.0, col);
            p.add(tri([(6.0, -6.5), (-3.5, 0.0), (6.0, 6.5)]));
        }
        Glyph::Next => {
            p.rect_filled(Rect::from_center_size(c + vec2(5.5, 0.0) * k, vec2(2.6, 12.0) * k), 1.0, col);
            p.add(tri([(-6.0, -6.5), (3.5, 0.0), (-6.0, 6.5)]));
        }
        Glyph::Up => icons::chevron(p, Rect::from_center_size(c, vec2(15.0, 15.0) * k), Dir::Up, 1.8, col),
        Glyph::Down => icons::chevron(p, Rect::from_center_size(c, vec2(15.0, 15.0) * k), Dir::Down, 1.8, col),
        Glyph::Plus => {
            let s = Stroke::new(2.0_f32, col);
            p.line_segment([c - vec2(6.0, 0.0) * k, c + vec2(6.0, 0.0) * k], s);
            p.line_segment([c - vec2(0.0, 6.0) * k, c + vec2(0.0, 6.0) * k], s);
        }
        Glyph::Cross => icons::cross(p, Rect::from_center_size(c, vec2(18.0, 18.0) * k), 1.7, col),
    }
}

/// A round icon button in `r`, filled while `on`.
fn round_at(ui: &mut Ui, r: Rect, id: Id, g: Glyph, on: bool, enabled: bool) -> egui::Response {
    let enabled = enabled && ui.is_enabled();
    let resp = ui.interact(r, id, if enabled { Sense::click() } else { Sense::hover() });
    let danger = g == Glyph::Cross;
    let (fill, fg, stroke) = if !enabled {
        (track_off(), faint(), card_border())
    } else if on {
        (m::ACCENT, Color32::WHITE, m::ACCENT)
    } else if resp.is_pointer_button_down_on() {
        (accent_press(), if danger { themed(RED) } else { accent_dark() }, m::ACCENT)
    } else if resp.hovered() {
        (accent_soft(), if danger { themed(RED) } else { accent_dark() }, m::ACCENT)
    } else {
        (bg(), if danger { muted() } else { accent_dark() }, pill_border())
    };
    let p = ui.painter();
    p.circle(r.center(), r.width().min(r.height()) / 2.0 - 0.5, fill, Stroke::new(1.0_f32, stroke));
    paint_glyph(p, r.center(), r.width().min(r.height()) / 34.0, g, fg);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A round icon button `size` across, in the layout.
fn round(ui: &mut Ui, id: Id, g: Glyph, size: f32, on: bool, enabled: bool) -> egui::Response {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    round_at(ui, r, id, g, on, enabled)
}

/// A small rounded button painted in `r` (for rows drawn by hand); `danger` = red text.
fn chip_at(ui: &mut Ui, r: Rect, id: Id, label: &str, danger: bool) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click());
    let (fill, stroke) = if resp.hovered() { (if danger { themed(Color32::from_rgb(0xFD, 0xEC, 0xEC)) } else { accent_soft() }, if danger { themed(RED) } else { m::ACCENT }) } else { (bg(), pill_border()) };
    ui.painter().rect(r, r.height() / 2.0, fill, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, m::font(12.0), if danger { themed(RED) } else { ink() });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// An upright fader: press anywhere on it and slide. `text` (may be empty) is written inside it.
/// Returns its response (for a hint) and the new value when it moved.
fn vfader(ui: &mut Ui, id: Id, value: u8, text: &str, size: Vec2, enabled: bool) -> (egui::Response, Option<u8>) {
    let enabled = enabled && ui.is_enabled();
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let resp = ui.interact(r, id, if enabled { Sense::click_and_drag() } else { Sense::hover() });
    // the knob's centre stops this far from each end
    let pad = 10.0;
    let mut set = None;
    if enabled {
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on() || resp.clicked()) {
            let t = ((r.bottom() - pad - p.y) / (r.height() - 2.0 * pad)).clamp(0.0, 1.0);
            let v = (t * 255.0).round() as u8;
            if v != value {
                set = Some(v);
            }
        }
    }
    let p = ui.painter();
    let rad = (size.x / 2.0).min(14.0);
    let active = enabled && (resp.hovered() || resp.dragged());
    p.rect(r, rad, if enabled { track() } else { track_off() }, Stroke::new(1.0_f32, if active { accent_dark() } else { card_border() }), StrokeKind::Inside);
    let shown = set.unwrap_or(value);
    let level = r.bottom() - pad - (r.height() - 2.0 * pad) * shown as f32 / 255.0;
    if enabled {
        let fill = Rect::from_min_max(pos2(r.left(), level), r.max);
        p.with_clip_rect(fill).rect_filled(r, rad, m::ACCENT);
        let knob = Rect::from_center_size(pos2(r.center().x, level), vec2(size.x - 8.0, 12.0));
        p.rect(knob, 6.0, Color32::WHITE, Stroke::new(1.5_f32, m::ACCENT_DEEP), StrokeKind::Inside);
    }
    if !text.is_empty() {
        // near the top while there is room above the fill, else inside the fill
        let (ty, col) = if level > r.top() + 44.0 { (r.top() + 18.0, if enabled { ink() } else { faint() }) } else { (r.bottom() - 18.0, Color32::WHITE) };
        p.text(pos2(r.center().x, ty), Align2::CENTER_CENTER, text, bold(13.0), col);
    }
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::ResizeVertical) } else { resp };
    (resp, set)
}

// ----------------------------------------------------------------- DMX output

/// A short name for what a channel does ("Dimmer", "Pan fine", or the fixture's own name for an unknown one).
fn what_it_does(role: R, name: &str) -> String {
    let s = match role {
        R::Generic => return name.trim().to_string(),
        R::Intensity => "Dimmer",
        R::PanFine => "Pan fine",
        R::TiltFine => "Tilt fine",
        R::White2 => "Warm white",
        R::Color1 => "Colour",
        R::Color2 => "Colour 2",
        R::Gobo1 => "Gobo",
        R::Gobo2 => "Gobo 2",
        R::Gobo3 => "Gobo 3",
        R::GoboRot1 => "Gobo turn",
        R::GoboRot2 => "Gobo 2 turn",
        R::PrismRot => "Prism turn",
        R::Lamp => "Lamp",
        R::PtSpeed => "Move speed",
        R::Program => "Programs",
        R::ProgramSpeed => "Prog. speed",
        _ => role.label(),
    };
    s.to_string()
}

/// The colour a channel's level is drawn in: its own colour for colour mixing, else the accent.
fn level_colour(role: R) -> Color32 {
    match role {
        R::Red => Color32::from_rgb(0xE5, 0x39, 0x35),
        R::Green => Color32::from_rgb(0x2E, 0xA0, 0x4A),
        R::Blue => Color32::from_rgb(0x1E, 0x6F, 0xE5),
        R::White | R::White2 => Color32::from_rgb(0xA8, 0xB2, 0xBD),
        R::Amber => Color32::from_rgb(0xFF, 0x9F, 0x00),
        R::Uv => Color32::from_rgb(0x8E, 0x3A, 0xD8),
        R::Cyan => Color32::from_rgb(0x00, 0xB8, 0xD4),
        R::Magenta => Color32::from_rgb(0xD8, 0x1B, 0x8A),
        R::Yellow => Color32::from_rgb(0xF2, 0xC8, 0x00),
        _ => m::ACCENT,
    }
}

/// Who uses a channel: the light (its place in the patch) and the channel of it.
#[derive(Clone, Copy)]
struct Owner {
    fixture: usize,
    channel: usize,
}

/// For every output channel, the light that uses it.
fn owners(e: &Engine) -> Vec<Option<Owner>> {
    let mut v = vec![None; e.output().len()];
    for (fi, f) in e.show.patch.iter().enumerate() {
        for c in 0..e.show.def_of(f).channels.len() {
            if let Some(o) = v.get_mut(f.slot(c)) {
                *o = Some(Owner { fixture: fi, channel: c });
            }
        }
    }
    v
}

/// One channel as a tile: its number, its value, what it does, and a level rising from the bottom.
/// `starts` marks the first channel of a light.
fn channel_tile(ui: &mut Ui, size: Vec2, number: usize, value: u8, what: &str, colour: Color32, used: bool, starts: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    let fill = if used { bg() } else { themed(Color32::from_rgb(0xF6, 0xF8, 0xFA)) };
    p.rect(r, 8.0, fill, Stroke::new(1.0_f32, if resp.hovered() { m::ACCENT } else { card_border() }), StrokeKind::Inside);
    if value > 0 {
        let h = (r.height() - 2.0) * value as f32 / 255.0;
        let lvl = Rect::from_min_max(pos2(r.left(), r.bottom() - 1.0 - h), r.max);
        p.with_clip_rect(lvl).rect_filled(r.shrink(1.0), 7.0, colour.gamma_multiply(if is_dark() { 0.45 } else { 0.3 }));
    }
    if starts {
        p.rect_filled(Rect::from_min_size(r.min + vec2(0.0, 8.0), vec2(3.0, r.height() - 16.0)), 1.5, m::ACCENT);
    }
    let small = if size.y >= 54.0 { 10.5 } else { 9.5 };
    p.text(r.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, format!("{number}"), m::font(small), if used { muted() } else { faint() });
    let vy = if what.is_empty() { r.center().y + 3.0 } else { r.center().y };
    p.text(pos2(r.center().x, vy), Align2::CENTER_CENTER, format!("{value}"), bold(if size.y >= 54.0 { 15.0 } else { 13.0 }), if value > 0 { ink() } else { faint() });
    if !what.is_empty() {
        let g = m::clipped(ui, what, m::font(small), muted(), r.width() - 8.0);
        ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.bottom() - g.size().y - 3.0), g, muted());
    }
    resp
}

/// The hover text of a channel tile.
fn channel_hint(e: &Engine, slot: usize, owner: Option<Owner>, value: u8) -> String {
    let addr = slot % 512 + 1;
    let level = format!("{value} of 255 ({}%)", pct(value));
    match owner.and_then(|o| e.show.patch.get(o.fixture).map(|f| (o, f))) {
        Some((o, f)) => {
            let ch = &e.show.def_of(f).channels[o.channel];
            format!("DMX address {addr}\n{}, its channel {}: {} ({})\nGoing out now: {level}", f.label, o.channel + 1, ch.name, ch.role.label())
        }
        None => format!("DMX address {addr}: no light uses it\nGoing out now: {level}"),
    }
}

pub(super) fn output(app: &mut App, ctx: &egui::Context) {
    if !app.w.output.open {
        return;
    }
    let mut st = app.w.output;
    let pic = app.assets.art(ctx, Art::RibbonOutput);
    let e = app.rt.engine.lock().unwrap();
    let s = &mut app.st;
    let out = e.output().to_vec();
    let unis = (out.len() / 512).max(1);
    if s.out_universe >= unis {
        s.out_universe = 0;
    }
    let owners = owners(&e);
    // the view (by light / every channel) is only kept for this run
    let every_id = Id::new("output-every-channel");
    let mut every = ctx.data(|d| d.get_temp::<bool>(every_id)).unwrap_or(false);
    w::tool_window_resizable(ctx, "output", "DMX output", &mut st, vec2(740.0, 580.0), vec2(470.0, 380.0), Vec2::ZERO, |_| {}, |ui| {
        body(ui, |ui| {
            header(ui, &pic, "What is being sent to your lights", "Every DMX channel and the value going out now: 0 is off, 255 is full. Point at a channel to see what it does.", 0.0, |_| {});
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                if unis > 1 {
                    for u in 0..unis {
                        if m::pill(ui, &format!("Universe {}", u + 1), s.out_universe == u).on_hover_text("Each universe is 512 channels, sent on its own DMX line or network address").clicked() {
                            s.out_universe = u;
                        }
                    }
                    ui.add_space(10.0);
                }
                if m::pill(ui, "By light", !every).on_hover_text("Each light with its own channels").clicked() {
                    every = false;
                }
                if m::pill(ui, "All 512 channels", every).on_hover_text("Every channel in order, the ones your lights use in white").clicked() {
                    every = true;
                }
                if e.freeze {
                    ui.add_space(10.0);
                    let (r, resp) = ui.allocate_exact_size(vec2(150.0, 28.0), Sense::hover());
                    ui.painter().rect(r, 14.0, themed(Color32::from_rgb(0xFF, 0xF1, 0xDC)), Stroke::new(1.0_f32, m::CHANGED), StrokeKind::Inside);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "Frozen: held as it is", m::font(12.0), themed(Color32::from_rgb(0x9A, 0x55, 0x00)));
                    resp.on_hover_text("Freeze is on: the output stays as it was until you turn Freeze off.");
                }
            });
            let base = s.out_universe * 512;
            if every {
                every_channel(ui, &e, &out, &owners, base);
            } else {
                by_light(ui, &e, &out, &owners, s.out_universe);
            }
        });
    });
    ctx.data_mut(|d| d.insert_temp(every_id, every));
    app.w.output = st;
}

/// Every channel of the universe starting at `base`, as a grid of tiles.
fn every_channel(ui: &mut Ui, e: &Engine, out: &[u8], owners: &[Option<Owner>], base: usize) {
    let size = vec2(56.0, 48.0);
    let gap = 4.0;
    let cols = ((ui.available_width() - 12.0 + gap) / (size.x + gap)).floor().max(1.0) as usize;
    let rows = 512_usize.div_ceil(cols);
    ScrollArea::vertical().id_salt("out-every").auto_shrink([false, false]).show_rows(ui, size.y + gap, rows, |ui, range| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for row in range {
            ui.horizontal(|ui| {
                for c in 0..cols {
                    let n = row * cols + c;
                    if n >= 512 {
                        break;
                    }
                    let slot = base + n;
                    let v = out.get(slot).copied().unwrap_or(0);
                    let own = owners.get(slot).copied().flatten();
                    let (what, colour, starts) = match own.and_then(|o| e.show.patch.get(o.fixture).map(|f| (o, f))) {
                        Some((o, f)) => {
                            let ch = &e.show.def_of(f).channels[o.channel];
                            (what_it_does(ch.role, &ch.name), level_colour(ch.role), o.channel == 0)
                        }
                        None => (String::new(), m::ACCENT, false),
                    };
                    channel_tile(ui, size, n + 1, v, &what, colour, own.is_some(), starts).on_hover_text(channel_hint(e, slot, own, v));
                }
            });
        }
    });
}

/// The lights on universe `u`, each as a card with its channels.
fn by_light(ui: &mut Ui, e: &Engine, out: &[u8], owners: &[Option<Owner>], u: usize) {
    let mut lights: Vec<usize> = (0..e.show.patch.len()).filter(|&i| e.show.patch[i].universe == u).collect();
    lights.sort_by_key(|&i| e.show.patch[i].address);
    let base = u * 512;
    let loose: Vec<usize> = (0..512).filter(|&n| owners.get(base + n).copied().flatten().is_none() && out.get(base + n).copied().unwrap_or(0) > 0).collect();
    ScrollArea::vertical().id_salt(("out-lights", u)).auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        if lights.is_empty() {
            m::card(ui, true, |ui| {
                text(ui, "No lights on this universe", bold(13.0), ink());
                m::hint(ui, "Add your lights with Add lights (on the left), or pick another universe. Channels that are sent anyway show below.");
            });
        }
        let size = vec2(66.0, 56.0);
        for &fi in &lights {
            let f = &e.show.patch[fi];
            let d = e.show.def_of(f);
            let n = d.channels.len();
            m::card(ui, true, |ui| {
                ui.horizontal(|ui| {
                    text(ui, f.label.clone(), bold(13.0), ink());
                    let last = f.address as usize + n.saturating_sub(1);
                    text(ui, if n > 1 { format!("DMX {} – {}", f.address, last) } else { format!("DMX {}", f.address) }, m::font(12.0), muted());
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for (c, ch) in d.channels.iter().enumerate() {
                        let slot = f.slot(c);
                        let v = out.get(slot).copied().unwrap_or(0);
                        channel_tile(ui, size, c + 1, v, &what_it_does(ch.role, &ch.name), level_colour(ch.role), true, false)
                            .on_hover_text(channel_hint(e, slot, owners.get(slot).copied().flatten(), v));
                    }
                });
            });
        }
        if !loose.is_empty() {
            m::card(ui, true, |ui| {
                text(ui, "Channels no light uses", bold(13.0), ink());
                m::hint(ui, "These are sent with a value but none of your lights is set to them. A light there may need its DMX address checked.");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for &n in &loose {
                        let v = out.get(base + n).copied().unwrap_or(0);
                        channel_tile(ui, size, n + 1, v, "", m::ACCENT, false, false).on_hover_text(channel_hint(e, base + n, None, v));
                    }
                });
            });
        }
    });
}

// ----------------------------------------------------------------- Submasters

pub(super) fn submaster(app: &mut App, ctx: &egui::Context) {
    if !app.w.submaster.open {
        return;
    }
    let mut st = app.w.submaster;
    let pic = app.assets.art(ctx, Art::RibbonSubmaster);
    let mut e = app.rt.engine.lock().unwrap();
    e.resize();
    let names: Vec<String> = e.show.sequences.iter().map(|q| q.name.clone()).collect();
    w::tool_window_resizable(ctx, "submaster", "Submasters", &mut st, vec2(1060.0, 540.0), vec2(800.0, 470.0), Vec2::ZERO, |_| {}, |ui| {
        body(ui, |ui| {
            header(
                ui,
                &pic,
                "Submasters",
                "Each submaster plays a list of scenes. Pick a scene in the list and press ▶; the fader sets how bright it is.",
                4.0 * 60.0,
                |ui| {
                    // right to left: the last page first
                    for pg in (0..4).rev() {
                        let on = (pg * 5..pg * 5 + 5).any(|i| e.playbacks.get(i).is_some_and(|p| p.running) && e.slot_htp.get(i).copied().unwrap_or(false));
                        let r = m::pill_sized(ui, &format!("{}–{}", pg * 5 + 1, pg * 5 + 5), e.sub_page == pg, 54.0).on_hover_text("Show these submasters (a dot: one of them is playing)");
                        if on {
                            ui.painter().circle_filled(r.rect.right_top() + vec2(-5.0, 5.0), 3.5, if e.sub_page == pg { Color32::WHITE } else { m::ACCENT });
                        }
                        if r.clicked() {
                            e.sub_page = pg;
                        }
                    }
                },
            );
            let side_w = 236.0;
            let cw = ((ui.available_width() - side_w - GAP * 5.0) / 5.0).floor().max(110.0);
            let h = ui.available_height();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                for k in 0..5 {
                    let i = e.sub_page * 5 + k;
                    if i >= e.sub_pos.len() {
                        continue;
                    }
                    ui.allocate_ui_with_layout(vec2(cw, h), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(cw);
                        sub_card(ui, &mut e, &names, i, h);
                    });
                }
                ui.allocate_ui_with_layout(vec2(side_w, h), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(side_w);
                    all_card(ui, &mut e, h);
                });
            });
        });
    });
    app.w.submaster = st;
}

/// One submaster: its list of scenes, its fader and play / back / next.
fn sub_card(ui: &mut Ui, e: &mut Engine, names: &[String], i: usize, h: f32) {
    let items = e.show.submasters.get(i).cloned().unwrap_or_default();
    let running = e.playbacks.get(i).is_some_and(|p| p.running) && e.slot_htp.get(i).copied().unwrap_or(false);
    let pos = e.sub_pos[i];
    m::card_lit(ui, true, running, |ui| {
        ui.set_min_height(h - 28.0);
        ui.horizontal(|ui| {
            text(ui, format!("Submaster {}", i + 1), bold(13.0), ink());
            if running {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| text(ui, "playing", m::font(11.5), accent_dark()));
            }
        });
        // the list of scenes
        let list_h = 4.0 * 26.0 + 30.0;
        let mut pick = None;
        let mut remove = None;
        let mut clear = false;
        let mut add = None;
        ScrollArea::vertical().id_salt(("sub-list", i)).max_height(list_h).min_scrolled_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            let rw = ui.available_width();
            for (n, q) in items.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(rw, 24.0), Sense::click());
                let cur = n == pos;
                let (fill, fg) = if cur && running {
                    (m::ACCENT, Color32::WHITE)
                } else if cur {
                    (row_sel(), ink())
                } else if resp.hovered() {
                    (accent_soft(), ink())
                } else {
                    (Color32::TRANSPARENT, ink())
                };
                ui.painter().rect_filled(r, 6.0, fill);
                let name = names.get(*q).cloned().unwrap_or_else(|| "(scene gone)".into());
                let g = m::clipped(ui, &name, if cur { bold(12.0) } else { m::font(12.0) }, fg, rw - 30.0);
                ui.painter().galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, fg);
                let x = Rect::from_center_size(pos2(r.right() - 12.0, r.center().y), vec2(20.0, 20.0));
                let show_x = resp.hovered() || ui.rect_contains_pointer(x);
                if show_x {
                    let xr = ui.interact(x, Id::new(("sub-x", i, n)), Sense::click()).on_hover_text("Take it out of this list");
                    icons::cross(ui.painter(), x, 1.5, if xr.hovered() { themed(RED) } else if cur && running { Color32::WHITE } else { muted() });
                    if xr.clicked() {
                        remove = Some(n);
                    }
                }
                let resp = resp.on_hover_text(if running { "Click: play this scene instead" } else { "Click: pick this scene, then press ▶" }).on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() && remove.is_none() {
                    pick = Some(n);
                }
                resp.context_menu(|ui| {
                    if ui.button("Take it out of the list").clicked() {
                        remove = Some(n);
                        ui.close_menu();
                    }
                    if ui.button("Clear the whole list").clicked() {
                        clear = true;
                        ui.close_menu();
                    }
                });
            }
            // add a scene: a menu of every scene
            let (r, resp) = ui.allocate_exact_size(vec2(rw, 26.0), Sense::click());
            let col = if resp.hovered() { accent_dark() } else { muted() };
            ui.painter().extend(egui::Shape::dashed_line(&control::rounded_path(r.shrink(1.0), 6.0), Stroke::new(1.0_f32, if resp.hovered() { m::ACCENT } else { card_border() }), 4.0, 3.0));
            ui.painter().text(r.center(), Align2::CENTER_CENTER, "+ Add a scene", m::font(12.0), col);
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let pop = Id::new(("sub-add", i));
            if resp.clicked() {
                ui.memory_mut(|mm| mm.toggle_popup(pop));
            }
            egui::popup_below_widget(ui, pop, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.set_min_width(200.0);
                ribbon::menu_style(ui);
                let scenes: Vec<(usize, &String)> = names.iter().enumerate().filter(|(_, n)| !control::is_button_scene(n)).collect();
                if scenes.is_empty() {
                    ui.label(RichText::new("No scenes yet: make one with \"Save this look\" in Fixture control.").size(12.0).color(muted()));
                }
                ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for (q, n) in scenes {
                        if ribbon::item(ui, n).clicked() {
                            add = Some(q);
                        }
                    }
                });
            });
        });
        if let Some(q) = add {
            if let Some(l) = e.show.submasters.get_mut(i) {
                l.push(q);
            }
        }
        if let Some(n) = pick {
            e.sub_pos[i] = n;
            if running {
                e.sub_run(i);
            }
        }
        if let Some(n) = remove {
            if let Some(l) = e.show.submasters.get_mut(i) {
                if n < l.len() {
                    l.remove(n);
                }
                if e.sub_pos[i] >= l.len() {
                    e.sub_pos[i] = 0;
                }
            }
        }
        if clear {
            e.sub_stop(i);
            if let Some(l) = e.show.submasters.get_mut(i) {
                l.clear();
            }
            e.sub_pos[i] = 0;
        }
        ui.add_space(2.0);
        // fader and what it plays
        let fh = (h - 28.0 - 24.0 - list_h - 8.0 * 4.0 - 38.0 - 10.0).max(90.0);
        let items = e.show.submasters.get(i).cloned().unwrap_or_default();
        let pos = e.sub_pos[i];
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
            let lvl = e.slot_intensity.get(i).copied().unwrap_or(255);
            let (r, set) = vfader(ui, Id::new(("sub-fader", i)), lvl, "", vec2(38.0, fh), true);
            r.on_hover_text("How bright this submaster's scenes are");
            if let Some(v) = set {
                e.sub_level(i, v);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                text(ui, format!("{}%", pct(e.slot_intensity.get(i).copied().unwrap_or(255))), bold(18.0), ink());
                text(ui, "brightness", m::font(11.5), muted());
                ui.add_space(10.0);
                if items.is_empty() {
                    ui.add(egui::Label::new(RichText::new("Add scenes to the list first").size(11.5).color(muted())).wrap());
                } else {
                    text(ui, format!("Scene {} of {}", pos + 1, items.len()), m::font(11.5), muted());
                    if running {
                        let len = e.slot_scene(i).and_then(|q| e.show.sequences.get(q)).map(|q| q.steps.len()).unwrap_or(0);
                        text(ui, format!("Step {} of {}", e.playbacks[i].step + 1, len), m::font(11.5), muted());
                    }
                }
            });
        });
        // back, play / stop, next
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            let has = !items.is_empty();
            let used = 30.0 + 38.0 + 30.0 + 12.0;
            ui.add_space(((ui.available_width() - used) / 2.0).max(0.0));
            if round(ui, Id::new(("sub-back", i)), Glyph::Back, 30.0, false, has).on_hover_text("Play the scene before it in the list").clicked() {
                e.sub_back(i);
            }
            let tip = if running { "Stop" } else { "Play the picked scene" };
            if round(ui, Id::new(("sub-run", i)), if running { Glyph::Stop } else { Glyph::Play }, 38.0, running, has || running).on_hover_text(tip).clicked() {
                e.sub_toggle(i);
            }
            if round(ui, Id::new(("sub-go", i)), Glyph::Next, 30.0, false, has).on_hover_text("Play the next scene in the list").clicked() {
                e.sub_go(i);
            }
        });
    });
}

/// The card for every submaster at once: their brightness together, start all, step, tap, let go.
fn all_card(ui: &mut Ui, e: &mut Engine, h: f32) {
    m::card(ui, true, |ui| {
        ui.set_min_height(h - 28.0);
        text(ui, "All of them", bold(13.0), ink());
        let fh = (h - 28.0 - 24.0 - 8.0 * 3.0 - 28.0 - 32.0 - 4.0).max(120.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
            let (r, set) = vfader(ui, Id::new("sub-grand"), e.sub_grand, "", vec2(38.0, fh), true);
            r.on_hover_text("Brightness of all the submasters together");
            if let Some(v) = set {
                e.sub_grand = v;
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    text(ui, format!("{}%", pct(e.sub_grand)), bold(18.0), ink());
                    text(ui, "all together", m::font(11.5), muted());
                });
                ui.add_space(6.0);
                let any = e.show.submasters.iter().any(|l| !l.is_empty());
                if m::action_on(ui, "▶  Play all", true, any).on_hover_text("Starts every submaster that has scenes in its list").clicked() {
                    e.sub_run_all();
                }
                if m::pill(ui, "Next step", false).on_hover_text("Moves every scene that is playing on to its next step").clicked() {
                    e.manual_trigger();
                }
                if m::pill(ui, "Tap to the beat", false).on_hover_text("Tap 3 times or more in time with the music: the scenes follow its beat").clicked() {
                    e.tap();
                }
                text(ui, format!("Speed {:.0}%", speed_factor(e.master_speed) * 100.0), m::font(11.5), muted());
            });
        });
        let wdt = ui.available_width();
        let any_btn = e.buttons.iter().any(|b| b.active);
        if m::pill_on(ui, "Turn every button off", false, wdt, any_btn).on_hover_text("Turns every override button off").clicked() {
            e.disable_all_buttons();
        }
        if m::action(ui, "■  Stop all and let go", false).on_hover_text("Stops every scene that is playing and lets go of everything you set by hand").clicked() {
            e.stop_all();
            e.release_all();
        }
    });
}

// ----------------------------------------------------------------- Override buttons

pub(super) fn buttons(app: &mut App, ctx: &egui::Context) {
    if !app.w.buttons.open {
        return;
    }
    let mut st = app.w.buttons;
    let pic = app.assets.art(ctx, Art::RibbonButtons);
    let mut edit = false;
    {
        let mut e = app.rt.engine.lock().unwrap();
        let s = &mut app.st;
        let pics = &mut app.assets;
        overrides::ensure_buttons(&mut e, s);
        let scenes: Vec<(usize, String)> = e.show.sequences.iter().enumerate().filter(|(_, q)| !control::is_button_scene(&q.name)).map(|(i, q)| (i, q.name.clone())).collect();
        w::tool_window_resizable(ctx, "buttons", "Override buttons", &mut st, vec2(840.0, 672.0), vec2(520.0, 400.0), Vec2::ZERO, |_| {}, |ui| {
            body(ui, |ui| {
                header(ui, &pic, "Override buttons", "Tap a button to put its look on top of everything that plays; tap it again to let go. A \"hold\" button only works while you hold it down.", 0.0, |_| {});
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    text(ui, "Page", m::font(12.0), muted());
                    for pg in 0..overrides::PAGES {
                        let on = (pg * overrides::PER_PAGE..(pg + 1) * overrides::PER_PAGE).any(|i| e.buttons.get(i).is_some_and(|b| b.active));
                        let r = m::pill_sized(ui, &format!("{}", pg + 1), s.btn_page == pg, 34.0);
                        if on {
                            ui.painter().circle_filled(r.rect.right_top() + vec2(-5.0, 5.0), 3.5, if s.btn_page == pg { Color32::WHITE } else { m::ACCENT });
                        }
                        if r.clicked() {
                            s.btn_page = pg;
                        }
                    }
                    ui.add_space(10.0);
                    let any_on = e.buttons.iter().any(|b| b.active);
                    if m::pill_on(ui, "Let go of all buttons", false, 0.0, any_on).clicked() {
                        e.disable_all_buttons();
                    }
                    if m::pill(ui, "Make & edit buttons…", false).on_hover_text("Opens the Buttons screen, which walks you through recording a look into a button").clicked() {
                        edit = true;
                    }
                });
                let page = s.btn_page.min(overrides::PAGES - 1);
                ScrollArea::vertical().id_salt("btn-grid").auto_shrink([false, false]).show(ui, |ui| {
                    button_grid(ui, &mut e, s, pics, page, &scenes);
                });
            });
        });
    }
    if edit {
        app.view = MainView::Buttons;
        app.buttons.editing = true;
        app.buttons.page = app.st.btn_page;
    }
    app.w.buttons = st;
}

/// The 30 buttons of `page` as picture tiles (the same tiles as the Buttons screen), 6 across when there is room.
fn button_grid(ui: &mut Ui, e: &mut Engine, s: &mut WindowStates, pics: &mut assets::Assets, page: usize, scenes: &[(usize, String)]) {
    let ctx = ui.ctx().clone();
    let gap = 8.0;
    let avail = ui.available_width() - 4.0;
    let cols = ((avail + gap) / (112.0 + gap)).floor().clamp(2.0, 6.0) as usize;
    let tw = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let th = (tw * 0.8).clamp(100.0, 124.0);
    let first = page * overrides::PER_PAGE;
    let infos: Vec<(usize, OverrideButton, Option<overrides::Summary>, bool)> = (first..first + overrides::PER_PAGE)
        .filter_map(|i| {
            let b = e.show.buttons.get(i)?.clone();
            let sum = overrides::summary(e, &b, pics, &ctx);
            Some((i, b, sum, e.buttons.get(i).is_some_and(|x| x.active)))
        })
        .collect();
    for row in infos.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for (i, b, sum, active) in row {
                let i = *i;
                let resp = overrides::tile(ui, vec2(tw, th), i, b, sum.as_ref(), *active, false);
                resp.context_menu(|ui| {
                    manage::button_menu(ui, e, i);
                    ui.separator();
                    ui.menu_button("Use one of my scenes", |ui| {
                        if scenes.is_empty() {
                            ui.label(RichText::new("No scenes yet").size(12.0).color(muted()));
                        }
                        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for (q, n) in scenes {
                                if ui.button(n.as_str()).clicked() {
                                    e.show.buttons[i].sequence = Some(*q);
                                    e.show.buttons[i].label = n.clone();
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                });
                if sum.is_none() {
                    if resp.on_hover_text("Empty: click to record a look into it (opens the Buttons screen)").clicked() {
                        manage::request(ui.ctx(), manage::Act::EditButton(i));
                    }
                    continue;
                }
                overrides::fire(ui, &resp, e, s, i);
            }
        });
        ui.add_space(gap - ui.spacing().item_spacing.y);
    }
}

// ----------------------------------------------------------------- Groups

/// What a group row asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum GroupAct {
    Pick,
    AddSelected,
    Up,
    Down,
    AskDelete,
    Delete,
    Keep,
}

pub(super) fn groups(app: &mut App, ctx: &egui::Context) {
    if !app.w.groups.open {
        return;
    }
    let mut st = app.w.groups;
    let pic = app.assets.art(ctx, Art::RibbonGroups);
    let mut e = app.rt.engine.lock().unwrap();
    let s = &mut app.st;
    let del_id = Id::new("groups-delete-asked");
    let mut asked: Option<usize> = ctx.data(|d| d.get_temp::<Option<usize>>(del_id)).flatten();
    w::tool_window_resizable(ctx, "groups", "Groups", &mut st, vec2(440.0, 540.0), vec2(360.0, 420.0), Vec2::ZERO, |_| {}, |ui| {
        body(ui, |ui| {
            header(ui, &pic, "Groups", "A group picks a set of lights with one click, here or on the left of the main window.", 0.0, |_| {});
            // make one
            let nsel = e.selected.len();
            m::card(ui, true, |ui| {
                text(ui, "Make a group", bold(13.0), ink());
                m::hint(
                    ui,
                    &if nsel == 0 {
                        "Pick its lights first: click them on the Lights screen.".to_string()
                    } else {
                        format!("{nsel} light{} picked: name the group and make it.", if nsel == 1 { "" } else { "s" })
                    },
                );
                let te = ui.add(egui::TextEdit::singleline(&mut s.group_name).hint_text("Name, e.g. Front wash").desired_width(f32::INFINITY));
                let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let r = m::action_on(ui, "+  Make a group from the selected lights", true, nsel > 0);
                let r = if nsel == 0 { r.on_hover_text("Pick some lights first") } else { r };
                if (r.clicked() || enter) && nsel > 0 {
                    let name = if s.group_name.trim().is_empty() { format!("Group {}", e.show.groups.len() + 1) } else { s.group_name.clone() };
                    let fixtures = e.show.patch.iter().filter(|f| e.selected.contains(&f.id)).map(|f| f.id).collect();
                    e.show.groups.push(Group { name, fixtures });
                    s.group_name.clear();
                    s.group_sel = Some(e.show.groups.len() - 1);
                }
            });
            // the groups
            let list_h = (ui.available_height() - 40.0).max(80.0);
            let mut act: Option<(usize, GroupAct)> = None;
            let mut renamed: Option<(usize, String)> = None;
            ScrollArea::vertical().id_salt("groups-list").max_height(list_h).min_scrolled_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                if e.show.groups.is_empty() {
                    ui.add_space(6.0);
                    m::hint(ui, "No groups yet. Pick some lights and make your first one above.");
                }
                let n = e.show.groups.len();
                for g in 0..n {
                    let (name, ids) = (e.show.groups[g].name.clone(), e.show.groups[g].fixtures.clone());
                    let picked = !ids.is_empty() && ids.iter().all(|id| e.selected.contains(id));
                    let can_add = e.selected.iter().any(|id| !ids.contains(id));
                    let (a, row) = group_row(ui, g, n, &name, ids.len(), picked, s.group_sel == Some(g), can_add, asked == Some(g));
                    if let Some(a) = a {
                        act = Some((g, a));
                    }
                    // rename from the right-click menu
                    {
                        row.context_menu(|ui| {
                            ui.label(RichText::new("Group").size(11.0).color(muted()));
                            let mut nm = name.clone();
                            manage::name_field(ui, &mut nm, 180.0);
                            if nm != name {
                                renamed = Some((g, nm));
                            }
                            ui.separator();
                            if ui.button(RichText::new("Delete group…").color(RED)).clicked() {
                                act = Some((g, GroupAct::AskDelete));
                                ui.close_menu();
                            }
                        });
                    }
                }
            });
            if let Some((g, nm)) = renamed {
                if let Some(gr) = e.show.groups.get_mut(g) {
                    gr.name = nm;
                }
            }
            if let Some((g, a)) = act {
                if a != GroupAct::Keep && a != GroupAct::AskDelete && a != GroupAct::Delete {
                    asked = None;
                }
                match a {
                    GroupAct::Pick => {
                        s.group_sel = Some(g);
                        let add = !s.one_group && ui.input(|i| i.modifiers.shift || i.modifiers.ctrl || i.modifiers.command);
                        if add {
                            let ids = e.show.groups[g].fixtures.clone();
                            rail::pick(&mut e.selected, &ids, true);
                        } else {
                            if s.one_group {
                                e.selected.clear();
                            }
                            e.select_group(g);
                        }
                    }
                    GroupAct::AddSelected => {
                        s.group_sel = Some(g);
                        let sel: Vec<u32> = e.selected.iter().copied().collect();
                        if let Some(gr) = e.show.groups.get_mut(g) {
                            for id in sel {
                                if !gr.fixtures.contains(&id) {
                                    gr.fixtures.push(id);
                                }
                            }
                        }
                    }
                    GroupAct::Up => {
                        if g > 0 {
                            e.show.groups.swap(g, g - 1);
                            s.group_sel = Some(g - 1);
                        }
                    }
                    GroupAct::Down => {
                        if g + 1 < e.show.groups.len() {
                            e.show.groups.swap(g, g + 1);
                            s.group_sel = Some(g + 1);
                        }
                    }
                    GroupAct::AskDelete => asked = Some(g),
                    GroupAct::Keep => asked = None,
                    GroupAct::Delete => {
                        asked = None;
                        if g < e.show.groups.len() {
                            e.show.groups.remove(g);
                        }
                        s.group_sel = match s.group_sel {
                            Some(x) if x == g => None,
                            Some(x) if x > g => Some(x - 1),
                            x => x,
                        };
                    }
                }
            }
            let mut one = s.one_group;
            if m::switch(ui, one, "One group at a time", true)
                .on_hover_text("On: picking a group lets go of the lights picked before. Off: hold Ctrl (or Shift) while you click a group to add it to the lights already picked.")
                .clicked()
            {
                one = !one;
            }
            s.one_group = one;
        });
    });
    if asked.is_some_and(|g| g >= e.show.groups.len()) {
        asked = None;
    }
    ctx.data_mut(|d| d.insert_temp(del_id, asked));
    app.w.groups = st;
}

/// One group as a row: name, how many lights, and add / up / down / delete buttons (or the delete question).
#[allow(clippy::too_many_arguments)]
fn group_row(ui: &mut Ui, g: usize, n: usize, name: &str, count: usize, picked: bool, current: bool, can_add: bool, asking: bool) -> (Option<GroupAct>, egui::Response) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 52.0), Sense::hover());
    let row = ui.interact(r, Id::new(("grp-row", g)), Sense::click());
    let p = ui.painter();
    let fill = if picked { accent_soft() } else { bg() };
    let stroke = if current { Stroke::new(2.0_f32, m::ACCENT) } else if row.hovered() { Stroke::new(1.0_f32, m::ACCENT) } else { Stroke::new(1.0_f32, card_border()) };
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    let mut act = None;
    let right_w = if asking { 150.0 } else { 4.0 * 34.0 };
    let tw = (r.width() - right_w - 28.0).max(40.0);
    let g1 = m::clipped(ui, name, bold(13.0), ink(), tw);
    ui.painter().galley(pos2(r.left() + 14.0, r.top() + 8.0), g1, ink());
    let sub = if asking {
        "Delete this group? The lights stay.".to_string()
    } else {
        format!("{count} light{}{}", if count == 1 { "" } else { "s" }, if picked { "  ·  picked" } else { "" })
    };
    let g2 = m::clipped(ui, &sub, m::font(11.5), if asking { themed(RED) } else { muted() }, tw.max(150.0));
    ui.painter().galley(pos2(r.left() + 14.0, r.top() + 28.0), g2, muted());
    if asking {
        let keep = Rect::from_min_size(pos2(r.right() - 10.0 - 64.0, r.center().y - 13.0), vec2(64.0, 26.0));
        let del = Rect::from_min_size(pos2(keep.left() - 6.0 - 70.0, r.center().y - 13.0), vec2(70.0, 26.0));
        if chip_at(ui, del, Id::new(("grp-del-yes", g)), "Delete", true).clicked() {
            act = Some(GroupAct::Delete);
        }
        if chip_at(ui, keep, Id::new(("grp-del-no", g)), "Keep", false).clicked() {
            act = Some(GroupAct::Keep);
        }
    } else {
        let size = 28.0;
        let mut x = r.right() - 10.0 - size;
        let mut at_x = |ui: &mut Ui, glyph: Glyph, key: &str, enabled: bool, tip: &str| {
            let b = Rect::from_min_size(pos2(x, r.center().y - size / 2.0), vec2(size, size));
            x -= size + 6.0;
            round_at(ui, b, Id::new(("grp-btn", key, g)), glyph, false, enabled).on_hover_text(tip).clicked()
        };
        if at_x(ui, Glyph::Cross, "del", true, "Delete this group (the lights stay)") {
            act = Some(GroupAct::AskDelete);
        }
        if at_x(ui, Glyph::Down, "down", g + 1 < n, "Move it down the list") {
            act = Some(GroupAct::Down);
        }
        if at_x(ui, Glyph::Up, "up", g > 0, "Move it up the list") {
            act = Some(GroupAct::Up);
        }
        if at_x(ui, Glyph::Plus, "add", can_add, "Add the selected lights to this group") {
            act = Some(GroupAct::AddSelected);
        }
    }
    let row = row.on_hover_text("Click: pick these lights. Right-click: rename or delete.").on_hover_cursor(egui::CursorIcon::PointingHand);
    if act.is_none() && row.clicked() {
        act = Some(GroupAct::Pick);
    }
    (act, row)
}

// ----------------------------------------------------------------- Fog / Master

pub(super) fn fog(app: &mut App, ctx: &egui::Context) {
    if !app.w.fog.open {
        return;
    }
    let mut st = app.w.fog;
    let pic = app.assets.art(ctx, Art::QuickFog);
    let mut e = app.rt.engine.lock().unwrap();
    let s = &mut app.st;
    let has = |e: &Engine, role: R| e.show.patch.iter().any(|f| e.show.def_of(f).find(role).is_some());
    let (has_fog, has_fan) = (has(&e, R::Fog), has(&e, R::Fan));
    tool_window(ctx, "fog", "Smoke", &mut st, vec2(380.0, 284.0), |_| {}, |ui| {
        body(ui, |ui| {
            header(ui, &pic, "Fog machine", "Hold the big button for a burst of fog. The faders set how much fog it makes and how hard its fan blows.", 0.0, |_| {});
            // held: fog only while the mouse is down on it
            let held_id = Id::new("fog-held");
            let was = ui.data(|d| d.get_temp::<bool>(held_id)).unwrap_or(false);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), if has_fog { Sense::click_and_drag() } else { Sense::hover() });
            let down = has_fog && resp.is_pointer_button_down_on();
            if down != was {
                e.fog = down;
                ui.data_mut(|d| d.insert_temp(held_id, down));
            }
            let (fill, stroke, fg) = if !has_fog {
                (track_off(), card_border(), faint())
            } else if down || e.fog {
                (m::ACCENT, m::ACCENT, Color32::WHITE)
            } else if resp.hovered() {
                (accent_press(), m::ACCENT, accent_dark())
            } else {
                (accent_soft(), m::ACCENT, accent_dark())
            };
            ui.painter().rect(r, 27.0, fill, Stroke::new(1.5_f32, stroke), StrokeKind::Inside);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, if down || (has_fog && e.fog) { "Fog is on…" } else { "Hold for fog" }, bold(16.0), fg);
            if has_fog {
                resp.on_hover_text("Full fog on every fog machine while you hold it down").on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            ui.add_space(4.0);
            ui.add_enabled_ui(has_fog, |ui| {
                let out = m::fader(ui, "fog-level", "Fog amount", s.fog_level, &format!("{}%", pct(s.fog_level)), m::ACCENT, false, false);
                if let Some(v) = out.set {
                    s.fog_level = v;
                    set_role_all(&mut e, R::Fog, v);
                }
            })
            .response
            .on_disabled_hover_text("None of your lights has a fog channel");
            ui.add_enabled_ui(has_fan, |ui| {
                let out = m::fader(ui, "fan-level", "Fan", s.fan_level, &format!("{}%", pct(s.fan_level)), m::ACCENT, false, false);
                if let Some(v) = out.set {
                    s.fan_level = v;
                    set_role_all(&mut e, R::Fan, v);
                }
            })
            .response
            .on_disabled_hover_text("None of your lights has a fan channel");
            if !has_fog {
                m::hint(ui, "None of your lights has a fog channel yet: add your fog machine with Add lights.");
            }
        });
    });
    app.w.fog = st;
}

pub(super) fn master(app: &mut App, ctx: &egui::Context) {
    if !app.w.master.open {
        return;
    }
    let mut st = app.w.master;
    let pic = app.assets.art(ctx, Art::RibbonMaster);
    let mut e = app.rt.engine.lock().unwrap();
    tool_window(ctx, "master", "Master", &mut st, vec2(270.0, 470.0), |_| {}, |ui| {
        body(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                assets::paint_fit(ui.painter(), r, &pic);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    text(ui, "Brightness of every light", bold(14.0), ink());
                    m::hint(ui, "All your lights up or down together.");
                });
            });
            let fh = (ui.available_height() - 28.0 - 32.0 - 8.0 * 3.0).max(120.0);
            ui.vertical_centered(|ui| {
                let (r, set) = vfader(ui, Id::new("master-fader"), e.master, &format!("{}%", pct(e.master)), vec2(72.0, fh), true);
                r.on_hover_text("Slide down to dim everything, up for full");
                if let Some(v) = set {
                    e.set_master(v);
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                let half = ((ui.available_width() - 8.0) / 2.0).floor();
                if m::pill_sized(ui, "Full  100%", e.master == 255, half).on_hover_text("Every light at its full brightness").clicked() {
                    e.set_master(255);
                }
                if m::pill_sized(ui, "Off  0%", e.master == 0, half).on_hover_text("Every light dark at once").clicked() {
                    e.set_master(0);
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                if m::action(ui, "Fade to dark", false).on_hover_text("Fades every light down to dark over 3 seconds").clicked() {
                    e.fade_master(0, 3.0);
                }
                if m::action(ui, "Fade back up", false).on_hover_text("Fades every light back up to full over 3 seconds").clicked() {
                    e.fade_master(255, 3.0);
                }
            });
        });
    });
    app.w.master = st;
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::show::Show;

    #[test]
    fn channels_know_their_light_and_what_they_do() {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_rgb());
        let ids = show.patch_fixtures(d, 2, 0, Some(1));
        let mut e = Engine::new(show);
        e.resize();
        let own = owners(&e);
        // two 4-channel lights from address 1: channels 1-4 and 5-8
        let first = own[0].unwrap();
        assert_eq!((first.fixture, first.channel), (0, 0));
        assert_eq!(own[4].map(|o| (o.fixture, o.channel)), Some((1, 0)));
        assert!(own[8].is_none());
        assert_eq!(e.show.patch[1].id, ids[1]);
        assert_eq!(what_it_does(R::Intensity, "Dim"), "Dimmer");
        assert_eq!(what_it_does(R::Generic, " Macro "), "Macro");
        assert_eq!(what_it_does(R::Red, "R"), "Red");
        assert!(channel_hint(&e, 8, None, 0).contains("no light uses it"));
        assert!(channel_hint(&e, 1, own[1], 255).contains("Red"));
    }
}
