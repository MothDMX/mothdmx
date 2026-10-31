//! Super Overrides: one screen to take over every light at once, whatever show, scene or button is playing, without
//! making anything first. Big buttons for blackout, all on, the strobe (also while held down), fading out and fog; one
//! colour for every light; gobos, the prism and the beam size of every head; patterns that need no programming (lights
//! taking turns, colours moving along the lights, moving heads dancing, gobos changing) at one speed that can be tapped
//! to the music. The bar at the top says what is overriding the
//! lights, shows them live and has Release, which goes straight back to the show. The engine side is
//! `mothdmx_core::super_override`.

use super::assets::Art;
use super::icons::{self, Icon};
use super::live::header;
use super::modern as m;
use super::stage;
use super::theme::*;
use super::wheels;
use super::App;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Layout, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle, Ui};
use mothdmx_core::beam::Range;
use mothdmx_core::effects::{Effect, FxKind};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::FixtureDef;
use mothdmx_core::super_override::{self as so, BeamFx, ColourFx, Dance, GoboFx, GoboMove, LightFx, Part, PrismFx};
use std::time::Duration;

/// Behind the lights in the pictures.
const STAGE: Color32 = Color32::from_rgb(0x1A, 0x23, 0x36);
/// The Release button.
const RELEASE: Color32 = Color32::from_rgb(0xE0, 0x3A, 0x2F);
/// Lights in the moving pictures on the pattern tiles, and the speed they show.
const DOTS: usize = 5;
const DEMO_BPM: f32 = 150.0;
const TILE: egui::Vec2 = egui::vec2(96.0, 66.0);
/// A gobo to pick: its picture over its number (big enough for a finger).
const GOBO_TILE: egui::Vec2 = egui::vec2(66.0, 82.0);
/// Warm light in the pictures.
const WARM: Color32 = Color32::from_rgb(255, 236, 190);
/// The big buttons: as wide as five fit on the row, within these.
const BIG_H: f32 = 106.0;
const BIG_MIN: f32 = 116.0;
const BIG_MAX: f32 = 210.0;
/// Two columns of cards from this width.
const TWO_COLUMNS: f32 = 860.0;

/// The tab's own state.
#[derive(Default)]
pub struct SuperPanel {
    /// A "Hold to strobe" button is down: the strobe stops when it is let go.
    holding: bool,
    /// "Hold for fog" is down: the fog stops when it is let go.
    fogging: bool,
    /// Something that happened by itself, said once ("Nothing was playing, so ...").
    note: Option<String>,
}

/// The tab isn't shown: a held strobe can't be let go of there, so stop it.
pub fn let_go(app: &mut App) {
    if app.supers.holding {
        app.supers.holding = false;
        app.rt.engine.lock().unwrap().super_override.strobe_held = false;
    }
    if app.supers.fogging {
        app.supers.fogging = false;
        app.rt.engine.lock().unwrap().fog = false;
    }
}

/// What the lights taking part can do.
struct Rig {
    /// Lights taking part, left to right in the room.
    ids: Vec<u32>,
    total: usize,
    bright: usize,
    colour: usize,
    movers: usize,
    own_strobe: usize,
    /// Heads with gobos, whose gobos can shake / turn; lights with a prism (one that turns), that size their beam.
    gobos: usize,
    shake: usize,
    spin: usize,
    prism: usize,
    turning: usize,
    beams: usize,
    /// A fog machine is patched.
    fog: bool,
    /// Kinds of light taking part that can only switch on and off (a shutter, no dimmer).
    switches: Vec<String>,
}

fn rig(e: &Engine) -> Rig {
    let ids = e.super_override.lights(&e.show);
    let count = |f: fn(&FixtureDef) -> bool| ids.iter().filter(|id| e.show.fixture(**id).is_some_and(|x| f(e.show.def_of(x)))).count();
    Rig {
        total: e.show.patch.len(),
        bright: count(so::makes_light),
        colour: count(so::has_colour),
        movers: count(so::moves),
        own_strobe: count(so::can_strobe),
        gobos: count(so::has_gobos),
        shake: count(so::can_shake),
        spin: count(so::can_spin),
        prism: count(|d| so::has_prism(d, false)),
        turning: count(|d| so::has_prism(d, true)),
        beams: count(so::sizes_beam),
        fog: e.show.patch.iter().any(|f| e.show.def_of(f).find(mothdmx_core::fixture::ChannelRole::Fog).is_some()),
        switches: {
            let mut names: Vec<String> = Vec::new();
            for f in ids.iter().filter_map(|id| e.show.fixture(*id)).filter(|f| so::only_switches(e.show.def_of(f))) {
                let n = e.show.def_of(f).display_name();
                if !names.contains(&n) {
                    names.push(n);
                }
            }
            names
        },
        ids,
    }
}

/// Lights taking part that can show colour `c`.
fn makes(e: &Engine, r: &Rig, c: [u8; 3]) -> usize {
    r.ids.iter().filter(|id| e.show.fixture(**id).is_some_and(|f| so::makes_colour(e.show.def_of(f), c))).count()
}

/// Why a card can't be used: no lights take part, or theirs can't do it (`cant`).
fn why(r: &Rig, cant: &str) -> String {
    if r.ids.is_empty() {
        "No lights take part: tick some in Which lights at the top.".into()
    } else {
        cant.into()
    }
}

fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// A colour or colour pattern on a rig where nothing plays: the lights are dark, so turn them all on too (and say so).
fn light_them_up(e: &mut Engine, sp: &mut SuperPanel) {
    if e.super_light_up() {
        sp.note = Some("Nothing was playing, so every light was turned on too (All on). Tap All on to let go of that.".into());
    }
}

pub fn panel(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let t = ctx.input(|i| i.time);
    // smooth while something runs or the pointer is on the page (pictures move on hover); calmer otherwise, so an
    // older PC isn't kept busy drawing a page nobody touches
    let busy = app.rt.engine.lock().unwrap().super_on() || ui.ui_contains_pointer();
    ctx.request_repaint_after(Duration::from_millis(if busy { 33 } else { 100 }));
    let mut add_lights = false;
    {
        let mut e = app.rt.engine.lock().unwrap();
        // patterns go through the lights left to right as they are in the room
        e.super_override.order = stage::left_to_right(&e);
        let sp = &mut app.supers;
        header(
            ui,
            "Super Overrides",
            "Take over every light at once, whatever show or scene is playing. Nothing to program first: tap a button and all your lights do it. Release puts everything back to the show.",
        );
        if e.show.patch.is_empty() {
            m::card(ui, true, |ui| {
                m::hint(ui, "No lights yet. Add your lights first; then everything here works on all of them at once.");
                add_lights = m::action(ui, "Add lights…", true).clicked();
            });
        } else {
            which_lights(ui, &mut e);
            ui.add_space(2.0);
            let r = rig(&e);
            let (mut held, mut fog) = (false, false);
            status(ui, &mut e, sp, &r);
            ui.add_space(2.0);
            big_buttons(ui, &mut e, &mut app.assets, &r, &mut held, &mut fog);
            ui.add_space(4.0);
            let assets = &mut app.assets;
            if ui.available_width() >= TWO_COLUMNS {
                ui.columns(2, |c| {
                    for col in c.iter_mut() {
                        col.spacing_mut().item_spacing = vec2(8.0, 10.0);
                    }
                    colour_card(&mut c[0], &mut e, sp, &r, t);
                    gobo_card(&mut c[0], &mut e, sp, assets, &r, t);
                    brightness_card(&mut c[0], &mut e, &r);
                    strobe_card(&mut c[0], &mut e, &r, &mut held);
                    light_card(&mut c[1], &mut e, &r, t);
                    dance_card(&mut c[1], &mut e, &r, t);
                    beam_card(&mut c[1], &mut e, sp, &r, t);
                    speed_card(&mut c[1], &mut e);
                });
            } else {
                ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
                colour_card(ui, &mut e, sp, &r, t);
                gobo_card(ui, &mut e, sp, assets, &r, t);
                beam_card(ui, &mut e, sp, &r, t);
                light_card(ui, &mut e, &r, t);
                dance_card(ui, &mut e, &r, t);
                speed_card(ui, &mut e);
                brightness_card(ui, &mut e, &r);
                strobe_card(ui, &mut e, &r, &mut held);
            }
            // "Hold for fog": fog while the button is down
            if fog {
                e.fog = true;
                sp.fogging = true;
            } else if sp.fogging {
                e.fog = false;
                sp.fogging = false;
            }
            // "Hold to strobe": strobes while a hold button is down
            if held {
                e.super_override.strobe_held = true;
                sp.holding = true;
            } else if sp.holding {
                e.super_override.strobe_held = false;
                sp.holding = false;
            }
            if !e.super_on() {
                sp.note = None;
            }
        }
    }
    if add_lights {
        app.w.addfix.open = true;
    }
}

// ----------------------------------------------------------------- what's on

/// What plays under the overrides, in a few words.
fn underneath(e: &Engine) -> String {
    let mut bits: Vec<String> = Vec::new();
    for p in &e.show_plays {
        if let Some(tl) = e.show.timelines.get(p.index) {
            bits.push(format!("{} {}", if p.running { "▶" } else { "■" }, tl.name));
        }
    }
    let scenes = e.playbacks.iter().filter(|p| p.running).count();
    if scenes > 0 {
        bits.push(plural(scenes, "scene"));
    }
    let buttons = e.buttons.iter().filter(|b| b.active).count();
    if buttons > 0 {
        bits.push(plural(buttons, "override button"));
    }
    if !e.programmer.is_empty() || !e.fx.is_empty() {
        bits.push("what you set in Fixture control".into());
    }
    if e.autodj.playing() {
        bits.push("the Auto DJ".into());
    }
    match bits.is_empty() {
        true => "Nothing is playing underneath.".into(),
        false => format!("Playing underneath: {}", bits.join("  ·  ")),
    }
}

/// The bar at the top: what is overriding the lights (each one can be turned off), the lights live, and Release.
fn status(ui: &mut Ui, e: &mut Engine, sp: &mut SuperPanel, r: &Rig) {
    let on = e.super_on();
    m::card_lit(ui, true, on, |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(14.0, 40.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 6.0, if on { RELEASE } else { Color32::from_rgb(0x2E, 0xA0, 0x5A) });
            // room for the Release button on the right
            let w = (ui.available_width() - 200.0).max(160.0);
            ui.vertical(|ui| {
                ui.set_max_width(w);
                ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                let title = if on { "Super overrides are on" } else { "Your lights are following the show" };
                ui.label(egui::RichText::new(title).font(bold(16.0)).color(ink()));
                let lights = if r.ids.len() == r.total { format!("all {} lights", r.total) } else { format!("{} of your {} lights", r.ids.len(), r.total) };
                let sub = if on {
                    format!("They work on {lights}. {}", underneath(e))
                } else {
                    format!("Tap anything below and it works on {lights} straight away. {}", underneath(e))
                };
                ui.add(egui::Label::new(egui::RichText::new(sub).size(12.0).color(muted())).wrap());
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tip = "Turn every super override off (and the blackout): the lights go straight back to the show and scenes playing underneath.";
                if release_button(ui, on).on_hover_text(tip).clicked() {
                    e.release_super();
                    sp.note = None;
                }
            });
        });
        // what is on, each a chip that turns it off. The row is always there, so the buttons below never jump.
        let parts = e.super_override.parts();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.set_min_height(26.0);
            if !on {
                ui.add_sized(vec2(0.0, 26.0), egui::Label::new(egui::RichText::new("Nothing is overridden.").size(12.0).color(faint())));
            }
            if e.blackout {
                let r = chip(ui, "Blackout", true);
                if r.on_hover_text("Click to light them back up").clicked() {
                    e.blackout = false;
                }
            }
            for (part, text) in parts {
                if chip(ui, &text, false).on_hover_text("Click to turn this off").clicked() {
                    e.super_override.stop(part);
                }
            }
            if let Some(n) = &sp.note {
                ui.add_sized(vec2(0.0, 26.0), egui::Label::new(egui::RichText::new(n).size(12.0).color(themed(TEAL))));
            }
        });
        lights_now(ui, e);
        if r.ids.is_empty() {
            ui.label(egui::RichText::new("Every light is left out: tick some in Which lights at the top.").size(12.0).color(m::CHANGED));
        }
    });
}

/// "Red  ×": something on, click to turn it off.
fn chip(ui: &mut Ui, text: &str, danger: bool) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), bold(12.0), Color32::WHITE);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 40.0, 26.0), Sense::click());
    let base = if danger { Color32::from_rgb(0x30, 0x33, 0x3A) } else { m::ACCENT };
    let fill = if resp.hovered() { if danger { Color32::from_rgb(0x48, 0x4C, 0x55) } else { m::ACCENT_DEEP } } else { base };
    let p = ui.painter();
    p.rect_filled(rect, 13.0, fill);
    p.galley(pos2(rect.left() + 12.0, rect.center().y - g.size().y / 2.0), g, Color32::WHITE);
    p.text(pos2(rect.right() - 14.0, rect.center().y), Align2::CENTER_CENTER, "×", bold(14.0), Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The big Release button: red while something is overriding the lights.
fn release_button(ui: &mut Ui, enabled: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(178.0, 46.0), if enabled { Sense::click() } else { Sense::hover() });
    let (fill, fg) = if !enabled {
        (track_off(), faint())
    } else if resp.is_pointer_button_down_on() {
        (Color32::from_rgb(0xB8, 0x2A, 0x22), Color32::WHITE)
    } else if resp.hovered() {
        (Color32::from_rgb(0xEE, 0x50, 0x44), Color32::WHITE)
    } else {
        (RELEASE, Color32::WHITE)
    };
    let p = ui.painter();
    if enabled {
        p.add(egui::Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_rgba_unmultiplied(0xE0, 0x3A, 0x2F, 70) }.as_shape(rect, 12.0));
    }
    p.rect(rect, 12.0, fill, Stroke::new(1.0_f32, if enabled { fill } else { card_border() }), StrokeKind::Inside);
    p.text(rect.center() - vec2(0.0, 7.0), Align2::CENTER_CENTER, "Release all", bold(15.5), fg);
    p.text(rect.center() + vec2(0.0, 11.0), Align2::CENTER_CENTER, "back to the show", m::font(11.0), fg);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Every light as it is now, left to right in the room (lights left out as rings), on a dark strip. Click a light to
/// leave it out or bring it back.
fn lights_now(ui: &mut Ui, e: &mut Engine) {
    let order = stage::left_to_right(e);
    let n = order.len().max(1);
    let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(strip, 8.0, STAGE);
    let inner = strip.shrink2(vec2(12.0, 0.0));
    let gap = inner.width() / n as f32;
    let rad = (gap * 0.3).clamp(3.0, 11.0);
    for (k, id) in order.iter().enumerate() {
        let c = pos2(inner.left() + gap * (k as f32 + 0.5), strip.center().y);
        let left_out = e.super_override.skip.contains(id);
        let (r, g, b) = e.fixture_color(*id);
        let lit = r.max(g).max(b) as f32 / 255.0;
        if left_out {
            p.circle_stroke(c, rad, Stroke::new(1.5_f32, Color32::from_gray(90)));
        } else {
            p.circle_filled(c, rad, Color32::from_gray(55));
        }
        if lit > 0.03 {
            let col = Color32::from_rgb(r, g, b);
            p.circle_filled(c, rad * (1.0 + lit * 0.7), Color32::from_rgba_unmultiplied(r, g, b, (lit * 70.0) as u8));
            p.circle_filled(c, rad * if left_out { 0.6 } else { 1.0 }, col);
        }
        let hit = Rect::from_center_size(c, vec2(gap.min(30.0), 40.0));
        let label = e.show.fixture(*id).map(|f| f.label.clone()).unwrap_or_default();
        let tip = if left_out { format!("{label}: left out, follows the show. Click to bring it back in.") } else { format!("{label}: taking part. Click to leave it out.") };
        let resp = ui.interact(hit, ui.id().with(("light-now", *id)), Sense::click());
        if resp.hovered() {
            ui.painter().circle_stroke(c, rad + 4.0, Stroke::new(1.5_f32, Color32::from_rgb(0xE0, 0xF2, 0xFA)));
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() && !e.super_override.skip.remove(id) {
            e.super_override.skip.insert(*id);
        }
    }
}

// ----------------------------------------------------------------- the big buttons

/// A big picture button: what it shows, its name, a line under it. `on`: it's on now (`danger`: in red, for
/// blackout).
fn big_tile(ui: &mut Ui, w: f32, label: &str, sub: &str, on: bool, enabled: bool, danger: bool, picture: impl FnOnce(&egui::Painter, Rect)) -> Response {
    let enabled = enabled && ui.is_enabled();
    // drag too: a press longer than egui's click time stays "down" (holding the strobe)
    let (r, resp) = ui.allocate_exact_size(vec2(w, BIG_H), if enabled { Sense::click_and_drag() } else { Sense::hover() });
    let down = enabled && resp.is_pointer_button_down_on();
    let p = ui.painter();
    let (fill, stroke, fg) = if !enabled {
        (track_off(), Stroke::new(1.0_f32, card_border()), faint())
    } else if on && danger {
        (Color32::from_rgb(0x23, 0x26, 0x2E), Stroke::new(2.5_f32, RELEASE), Color32::WHITE)
    } else if on || down {
        (accent_soft(), Stroke::new(2.5_f32, m::ACCENT), ink())
    } else if resp.hovered() {
        (accent_soft(), Stroke::new(1.5_f32, m::ACCENT), ink())
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()), ink())
    };
    if enabled && !on {
        p.add(egui::Shadow { offset: [0, 1], blur: 4, spread: 0, color: Color32::from_black_alpha(16) }.as_shape(r, 12.0));
    }
    p.rect(r, 12.0, fill, stroke, StrokeKind::Inside);
    let pic = Rect::from_min_max(r.min + vec2(8.0, 8.0), pos2(r.right() - 8.0, r.top() + 62.0));
    picture(p, pic);
    if !enabled {
        p.rect_filled(pic, 6.0, themed(Color32::from_rgba_unmultiplied(0xF0, 0xF2, 0xF4, 160)));
    }
    p.text(pos2(r.center().x, r.top() + 76.0), Align2::CENTER_CENTER, label, bold(13.0), fg);
    let sub_col = if !enabled { faint() } else if on && danger { Color32::from_gray(200) } else { muted() };
    let g = m::clipped(ui, sub, m::font(11.0), sub_col, r.width() - 10.0);
    ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.top() + 86.0), g, sub_col);
    if on {
        let badge = Rect::from_min_size(pos2(r.right() - 36.0, r.top() + 6.0), vec2(30.0, 16.0));
        ui.painter().rect_filled(badge, 8.0, if danger { RELEASE } else { m::ACCENT });
        ui.painter().text(badge.center(), Align2::CENTER_CENTER, "ON", bold(10.0), Color32::WHITE);
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A built-in picture, scaled into `r`.
fn art(p: &egui::Painter, r: Rect, tex: &TextureHandle) {
    let [w, h] = tex.size();
    let k = (r.width() / w as f32).min(r.height() / h as f32);
    p.image(tex.id(), Rect::from_center_size(r.center(), vec2(w as f32 * k, h as f32 * k)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

/// Five lights getting darker (fading out) or brighter (fading back in).
fn fade_picture(p: &egui::Painter, r: Rect, out: bool) {
    p.rect_filled(r, 8.0, STAGE);
    let n = 5;
    let gap = r.width() / n as f32;
    for i in 0..n {
        let k = i as f32 / (n - 1) as f32;
        let l = if out { 1.0 - k } else { k };
        let c = pos2(r.left() + gap * (i as f32 + 0.5), r.center().y);
        let col = lerp_col(Color32::from_gray(55), Color32::from_rgb(255, 226, 160), l);
        if l > 0.05 {
            p.circle_filled(c, 9.0 * (1.0 + l * 0.6), Color32::from_rgba_unmultiplied(255, 220, 150, (l * 60.0) as u8));
        }
        p.circle_filled(c, 8.0, col);
    }
}

/// Blackout, All on, Strobe, Hold to strobe, Fade out / back in, and Hold for fog when there is a fog machine.
fn big_buttons(ui: &mut Ui, e: &mut Engine, assets: &mut super::assets::Assets, r: &Rig, held: &mut bool, fog: &mut bool) {
    let ctx = ui.ctx().clone();
    let dim_ok = r.bright > 0;
    let no_light = why(r, "None of your lights have a dimmer, shutter or colour LEDs.");
    let no_light = no_light.as_str();
    let gap = 10.0;
    let n = if r.fog { 6.0 } else { 5.0 };
    let w = ((ui.available_width() - (n - 1.0) * gap) / n).floor().clamp(BIG_MIN, BIG_MAX);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        let tex = assets.art(&ctx, Art::QuickOff);
        let bo = e.blackout;
        let resp = big_tile(ui, w, "Blackout", if bo { "click to light up" } else { "every light dark" }, bo, true, true, |p, rc| art(p, rc, &tex));
        if resp.on_hover_text("Every light dark at once. Shows and scenes keep playing underneath; click again to see them.").clicked() {
            e.blackout = !bo;
        }
        let tex = assets.art(&ctx, Art::QuickFull);
        let full = e.super_override.level == Some(255);
        let resp = big_tile(ui, w, "All on", "every light full", full, dim_ok, false, |p, rc| art(p, rc, &tex));
        if !dim_ok {
            resp.on_hover_text(no_light);
        } else if resp.on_hover_text("Every light on at full brightness, whatever the show does. Click again to let go.").clicked() {
            e.super_override.level = if full { None } else { Some(255) };
        }
        let tex = assets.art(&ctx, Art::QuickStrobe);
        let st = e.super_override.strobe;
        let speed = format!("{} a second", fmt_hz(e.super_override.strobe_hz));
        let resp = big_tile(ui, w, "Strobe", &speed, st, dim_ok, false, |p, rc| art(p, rc, &tex));
        if !dim_ok {
            resp.on_hover_text(no_light);
        } else if resp.on_hover_text("Every light flashes, all at the same moment. Click again to stop; the speed is in the Strobe card.").clicked() {
            e.super_override.strobe = !st;
        }
        let resp = big_tile(ui, w, "Hold to strobe", "while you hold it", e.super_override.strobe_held, dim_ok, false, |p, rc| art(p, rc, &tex));
        if resp.is_pointer_button_down_on() {
            *held = true;
        }
        if !dim_ok {
            resp.on_hover_text(no_light);
        } else {
            resp.on_hover_text("Strobes while you hold it down, stops when you let go: for the drop.");
        }
        let so_ = &e.super_override;
        let out = so_.fade_to < 1.0;
        let (label, sub) = if out { ("Fade back in", format!("over {} s", fmt_secs(so_.fade_secs))) } else { ("Fade out", format!("to dark over {} s", fmt_secs(so_.fade_secs))) };
        let resp = big_tile(ui, w, label, &sub, so_.fading(), dim_ok, false, |p, rc| fade_picture(p, rc, !out));
        if !dim_ok {
            resp.on_hover_text(no_light);
        } else {
            let tip = if out { "Fade every light back up to what the show is doing" } else { "Fade every light smoothly down to dark; the show carries on underneath" };
            if resp.on_hover_text(tip).clicked() {
                e.super_override.fade(!out);
            }
        }
        if r.fog {
            let tex = assets.art(&ctx, Art::QuickFog);
            let resp = big_tile(ui, w, "Hold for fog", "while you hold it", e.fog, true, false, |p, rc| art(p, rc, &tex));
            if resp.is_pointer_button_down_on() {
                *fog = true;
            }
            resp.on_hover_text("Every fog machine puffs while you hold it down, stops when you let go.");
        }
    });
}

fn fmt_hz(hz: f32) -> String {
    let v = (hz * 10.0).round() / 10.0;
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

fn fmt_secs(s: f32) -> String {
    fmt_hz(s)
}

// ----------------------------------------------------------------- cards

/// Card title: icon, title and on the right whether it is on ("ON · Red") or a note.
fn card_head(ui: &mut Ui, icon: Icon, title: &str, on: Option<&str>, note: &str, available: bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
    let p = ui.painter();
    icons::draw(p, Rect::from_min_size(rect.min + vec2(0.0, 1.0), vec2(22.0, 22.0)), icon, available);
    let col = if available { ink() } else { faint() };
    let g = m::clipped(ui, title, bold(15.0), col, w * 0.55);
    let tw = g.size().x;
    ui.painter().galley(pos2(rect.left() + 30.0, rect.center().y - g.size().y / 2.0), g, col);
    let room = (w - 30.0 - tw - 20.0).max(30.0);
    match on {
        Some(text) => {
            let g = m::clipped(ui, &format!("ON · {text}"), bold(11.0), Color32::WHITE, room - 18.0);
            let badge = Rect::from_min_size(pos2(rect.right() - g.size().x - 18.0, rect.center().y - 10.0), vec2(g.size().x + 18.0, 20.0));
            ui.painter().rect_filled(badge, 10.0, m::ACCENT);
            ui.painter().galley(pos2(badge.left() + 9.0, badge.center().y - g.size().y / 2.0), g, Color32::WHITE);
        }
        None if !note.is_empty() => {
            let g = m::clipped(ui, note, m::font(12.0), muted(), room);
            ui.painter().galley(pos2(rect.right() - g.size().x, rect.center().y - g.size().y / 2.0), g, muted());
        }
        None => {}
    }
}

/// A round colour to pick, its name under it; `can` of `of` lights can show it. `tall`: room for that line (when any
/// swatch in the row has it, so they all line up).
fn swatch(ui: &mut Ui, c: [u8; 3], name: &str, picked: bool, can: usize, of: usize, tall: bool) -> Response {
    let enabled = can > 0 && ui.is_enabled();
    let (r, resp) = ui.allocate_exact_size(vec2(60.0, if tall { 70.0 } else { 60.0 }), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let centre = pos2(r.center().x, r.top() + 20.0);
    let col = Color32::from_rgb(c[0], c[1], c[2]);
    if picked {
        p.circle_stroke(centre, 20.5, Stroke::new(3.0_f32, m::ACCENT));
    } else if resp.hovered() && enabled {
        p.circle_stroke(centre, 19.5, Stroke::new(1.5_f32, accent_dark()));
    }
    p.circle(centre, 16.0, if enabled { col } else { col.gamma_multiply(0.3) }, Stroke::new(1.0_f32, themed(Color32::from_black_alpha(40))));
    if picked {
        m::tick(p, centre, 12.0, m::text_on(col));
    }
    let fg = if enabled { ink() } else { faint() };
    let g = m::clipped(ui, name, m::font(11.0), fg, r.width());
    ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.top() + 40.0), g, fg);
    if can < of {
        ui.painter().text(pos2(r.center().x, r.top() + 61.0), Align2::CENTER_CENTER, format!("{can} of {of}"), m::font(10.0), faint());
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A small colour to pick (the two colours of a pattern).
fn small_swatch(ui: &mut Ui, c: [u8; 3], picked: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
    let p = ui.painter();
    let col = Color32::from_rgb(c[0], c[1], c[2]);
    p.circle(r.center(), 10.0, col, Stroke::new(1.0_f32, themed(Color32::from_black_alpha(40))));
    if picked {
        p.circle_stroke(r.center(), 12.0, Stroke::new(2.5_f32, m::ACCENT));
    } else if resp.hovered() {
        p.circle_stroke(r.center(), 12.0, Stroke::new(1.0_f32, accent_dark()));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A pattern to pick: lights in a row doing it, its name under them. They only move while the pointer is on the tile
/// or the pattern runs, so the screen stays calm.
fn tile(ui: &mut Ui, label: &str, on: bool, enabled: bool, t: f64, paint: impl FnOnce(&egui::Painter, Rect, f64)) -> Response {
    let enabled = enabled && ui.is_enabled();
    let (r, resp) = ui.allocate_exact_size(TILE, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let (fill, stroke) = if !enabled {
        (track_off(), Stroke::new(1.0_f32, card_border()))
    } else if on {
        (accent_soft(), Stroke::new(2.5_f32, m::ACCENT))
    } else if resp.hovered() {
        (accent_soft(), Stroke::new(1.0_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    let stage = Rect::from_min_max(r.min + vec2(6.0, 6.0), pos2(r.right() - 6.0, r.top() + 42.0));
    p.rect_filled(stage, 6.0, if enabled { STAGE } else { themed(Color32::from_gray(200)) });
    if enabled {
        paint(p, stage.shrink2(vec2(5.0, 3.0)), if on || resp.hovered() { t } else { 0.3 });
    }
    if on {
        p.circle_filled(r.right_top() + vec2(-9.0, 9.0), 4.0, Color32::from_rgb(0x2E, 0xA0, 0x5A));
    }
    let col = if enabled { ink() } else { faint() };
    let g = m::clipped(ui, label, m::font(11.0), col, r.width() - 8.0);
    ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.bottom() - 19.0), g, col);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

fn lerp_col(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// `DOTS` lights in `r`: centre and radius of light `i`.
fn dot(r: Rect, i: usize) -> (egui::Pos2, f32) {
    let gap = r.width() / DOTS as f32;
    (pos2(r.left() + gap * (i as f32 + 0.5), r.center().y), (gap * 0.26).min(r.height() * 0.28))
}

fn paint_light_fx(p: &egui::Painter, r: Rect, fx: LightFx, t: f64) {
    let e = fx.effect((0..DOTS as u32).collect(), DEMO_BPM);
    for i in 0..DOTS {
        let (c, rad) = dot(r, i);
        let l = e.level(i, t);
        if l > 0.05 {
            p.circle_filled(c, rad * (1.0 + l), Color32::from_rgba_unmultiplied(255, 220, 150, (l * 60.0) as u8));
        }
        p.circle_filled(c, rad, lerp_col(Color32::from_gray(55), Color32::from_rgb(255, 236, 190), l));
    }
}

fn paint_colour_fx(p: &egui::Painter, r: Rect, fx: ColourFx, a: [u8; 3], b: [u8; 3], t: f64) {
    let beats = t * DEMO_BPM as f64 / 60.0;
    for i in 0..DOTS {
        let (c, rad) = dot(r, i);
        let (cr, cg, cb) = fx.colour(i, DOTS, beats, a, b);
        p.circle_filled(c, rad * 1.5, Color32::from_rgba_unmultiplied(cr, cg, cb, 50));
        p.circle_filled(c, rad, Color32::from_rgb(cr, cg, cb));
    }
}

fn paint_dance(p: &egui::Painter, r: Rect, d: Dance, t: f64) {
    let fx: Effect = d.effect((0..DOTS as u32).collect(), DEMO_BPM, 255);
    for i in 0..DOTS {
        let (c, rad) = dot(r, i);
        let a = (fx.phase(i, t) * std::f64::consts::TAU) as f32;
        let (dx, dy) = match fx.kind {
            FxKind::Pan => (a.sin(), 0.0),
            FxKind::Tilt => (0.0, -a.sin()),
            _ => (a.sin(), -a.cos()),
        };
        let gap = r.width() / DOTS as f32;
        let at = c + vec2(dx * gap * 0.3, dy * (r.height() / 2.0 - rad));
        // the beam from the head (bottom) to where it points
        p.line_segment([pos2(c.x, r.bottom()), at], Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(170, 225, 255, 70)));
        p.circle_filled(at, rad, Color32::from_rgb(170, 225, 255));
    }
}

/// One colour for every light, or colours that move.
fn colour_card(ui: &mut Ui, e: &mut Engine, sp: &mut SuperPanel, r: &Rig, t: f64) {
    let avail = r.colour > 0;
    let so_ = &e.super_override;
    let state = so_.colour.map(|c| so::colour_name(c).unwrap_or("One colour").to_string()).or(so_.colour_fx.map(|f| f.name().to_string()));
    m::card_lit(ui, avail, state.is_some(), |ui| {
        card_head(ui, Icon::Color, "Colour", state.as_deref(), "Off: their own colours", avail);
        if !avail {
            m::hint(ui, &why(r, "None of your lights can change colour: they have no colour mixing and no colour wheel."));
            return;
        }
        m::hint(ui, "Only the colours your lights can make are here. Lights keep their own brightness, so a show that is playing carries on in the new colour.");
        // only the colours a light taking part can show, and how many can
        let palette: Vec<(&str, [u8; 3], usize)> = so::COLOURS.iter().map(|(n, c)| (*n, *c, makes(e, r, *c))).filter(|x| x.2 > 0).collect();
        m::sub_heading(ui, "One colour for every light");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
            let tall = palette.iter().any(|x| x.2 < r.colour);
            for &(name, c, can) in &palette {
                let picked = e.super_override.colour == Some(c);
                let resp = swatch(ui, c, name, picked, can, r.colour, tall);
                let tip = match can {
                    n if n < r.colour => format!("{n} of your {} colour lights can make {name}; the others keep their colour (their colour wheel has nothing near it).", r.colour),
                    _ if picked => format!("{name} on every light. Click again to go back to their own colours."),
                    _ => format!("Every light {}", name.to_lowercase()),
                };
                if resp.on_hover_text(tip).clicked() {
                    if picked {
                        e.super_override.set_colour(None);
                    } else {
                        e.super_override.set_colour(Some(c));
                        light_them_up(e, sp);
                    }
                }
            }
        });
        let own = e.super_override.colour.is_none() && e.super_override.colour_fx.is_none();
        if m::pill(ui, "Their own colours", own).on_hover_text("Let go of the colour: every light shows the colour the show gives it").clicked() {
            e.super_override.set_colour(None);
            e.super_override.set_colour_fx(None);
        }
        m::sub_heading(ui, "Colours that move");
        let (a, b) = (e.super_override.colour_a, e.super_override.colour_b);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for fx in ColourFx::ALL {
                let on = e.super_override.colour_fx == Some(fx);
                let resp = tile(ui, fx.name(), on, true, t, |p, rc, t| paint_colour_fx(p, rc, fx, a, b, t));
                let tip = if on { format!("{}. Click to stop.", fx.tip()) } else { fx.tip().to_string() };
                if resp.on_hover_text(tip).clicked() {
                    if on {
                        e.super_override.set_colour_fx(None);
                    } else {
                        e.super_override.set_colour_fx(Some(fx));
                        light_them_up(e, sp);
                    }
                }
            }
        });
        if let Some(fx) = e.super_override.colour_fx.filter(|f| f.two_colours()) {
            for (k, title) in [(0, "First colour"), (1, "Second colour")] {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    ui.add_sized(vec2(92.0, 24.0), egui::Label::new(egui::RichText::new(title).size(12.0).color(muted())));
                    for &(name, c, _) in &palette {
                        let cur = if k == 0 { e.super_override.colour_a } else { e.super_override.colour_b };
                        if small_swatch(ui, c, cur == c).on_hover_text(name).clicked() {
                            if k == 0 {
                                e.super_override.colour_a = c;
                            } else {
                                e.super_override.colour_b = c;
                            }
                        }
                    }
                });
            }
            let _ = fx;
        }
    });
}

/// Lights taking turns.
fn light_card(ui: &mut Ui, e: &mut Engine, r: &Rig, t: f64) {
    let avail = r.bright > 0;
    let cur = e.super_override.light_fx;
    m::card_lit(ui, avail, cur.is_some(), |ui| {
        card_head(ui, Icon::Dmx400, "Light patterns", cur.map(|f| f.name()), "Off", avail);
        if !avail {
            m::hint(ui, &why(r, "None of your lights have a dimmer, shutter or colour LEDs to flash."));
            return;
        }
        m::hint(ui, "The lights take turns, left to right as they stand in the room. Dark lights join in. Mix it with a colour for a quick show.");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for fx in LightFx::ALL {
                let on = cur == Some(fx);
                let resp = tile(ui, fx.name(), on, r.ids.len() > 1 || fx == LightFx::Pulse, t, |p, rc, t| paint_light_fx(p, rc, fx, t));
                let tip = if on { format!("{}. Click to stop.", fx.tip()) } else { fx.tip().to_string() };
                if resp.on_hover_text(tip).clicked() {
                    e.super_override.light_fx = if on { None } else { Some(fx) };
                }
            }
        });
    });
}

/// Moving heads dancing.
fn dance_card(ui: &mut Ui, e: &mut Engine, r: &Rig, t: f64) {
    let avail = r.movers > 0;
    let cur = e.super_override.dance;
    m::card_lit(ui, avail, cur.is_some(), |ui| {
        card_head(ui, Icon::PanTilt, "Moving heads", cur.map(|d| d.name()), "Off", avail);
        if !avail {
            m::hint(ui, &why(r, "None of your lights move. This is for moving heads and scanners."));
            return;
        }
        m::hint(ui, &format!("{} dance round where the show points them. Keep-out areas are kept.", plural(r.movers, "head")));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for d in Dance::ALL {
                let on = cur == Some(d);
                let resp = tile(ui, d.name(), on, true, t, |p, rc, t| paint_dance(p, rc, d, t));
                let tip = if on { format!("{}. Click to stop.", d.tip()) } else { d.tip().to_string() };
                if resp.on_hover_text(tip).clicked() {
                    e.super_override.dance = if on { None } else { Some(d) };
                }
            }
        });
        let range = r.ids.iter().filter_map(|id| e.show.fixture(*id)).map(|f| e.show.def_of(f)).find(|d| so::moves(d)).map(Range::of);
        let size = e.super_override.dance_size;
        let deg = range.map(|x| x.pan.min(x.tilt)).unwrap_or(270.0) * size as f32 / 255.0 * 0.25;
        let out = m::fader(ui, "super-size", "How far they move", size, &format!("about {deg:.0}° each way"), m::ACCENT, false, false);
        if let Some(v) = out.set {
            e.super_override.dance_size = v.max(8);
        }
    });
}

/// A gobo in the dark circle of a picture: the open beam (`kind` None) or one of three patterns, turned by `turn`.
fn mini_gobo(p: &egui::Painter, c: egui::Pos2, rad: f32, kind: Option<usize>, turn: f32) {
    p.circle_filled(c, rad + 2.0, Color32::from_rgba_unmultiplied(255, 220, 150, 40));
    match kind {
        None => {
            p.circle_filled(c, rad, WARM);
        }
        Some(k) => {
            p.circle_filled(c, rad, Color32::from_gray(25));
            let at = |a: f32, d: f32| c + vec2(a.cos(), a.sin()) * d;
            match k % 3 {
                // four light petals
                0 => {
                    for i in 0..4 {
                        p.circle_filled(at(turn + i as f32 * std::f32::consts::FRAC_PI_2, rad * 0.5), rad * 0.36, WARM);
                    }
                }
                // a ring of dots round one
                1 => {
                    p.circle_filled(c, rad * 0.24, WARM);
                    for i in 0..6 {
                        p.circle_filled(at(turn + i as f32 * std::f32::consts::TAU / 6.0, rad * 0.68), rad * 0.17, WARM);
                    }
                }
                // spokes
                _ => {
                    for i in 0..3 {
                        let a = turn + i as f32 * std::f32::consts::TAU / 3.0;
                        p.line_segment([at(a, rad * 0.9), at(a + std::f32::consts::PI, rad * 0.9)], Stroke::new(rad * 0.22, WARM));
                    }
                }
            }
        }
    }
}

fn paint_gobo_fx(p: &egui::Painter, r: Rect, fx: GoboFx, t: f64) {
    let bar = (t * DEMO_BPM as f64 / 60.0 / 4.0).floor() as usize;
    let gap = r.width() / 3.0;
    let rad = (gap * 0.36).min(r.height() * 0.42);
    for i in 0..3 {
        let c = pos2(r.left() + gap * (i as f32 + 0.5), r.center().y);
        let k = match fx {
            GoboFx::Change => bar,
            GoboFx::Mixed => bar + i,
        };
        mini_gobo(p, c, rad, Some(k), 0.0);
    }
}

fn paint_gobo_move(p: &egui::Painter, r: Rect, mv: GoboMove, t: f64) {
    let rad = r.height() * 0.44;
    let (shift, turn) = match mv {
        GoboMove::Shake => (((t * 30.0).sin() * 2.5) as f32, ((t * 23.0).sin() * 0.12) as f32),
        GoboMove::Spin => (0.0, (t * 1.6) as f32),
    };
    mini_gobo(p, r.center() + vec2(shift, 0.0), rad, Some(0), turn);
}

/// A light on the left and its beam to the right: split by a prism (still, turning, or in and out).
fn paint_prism(p: &egui::Painter, r: Rect, fx: PrismFx, t: f64) {
    let src = pos2(r.left() + 6.0, r.center().y);
    let beats = t * DEMO_BPM as f64 / 60.0;
    let split = fx != PrismFx::InAndOut || (beats / 2.0).floor() as u64 % 2 == 0;
    let ray = Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(255, 236, 190, 200));
    p.circle_filled(src, 4.0, WARM);
    if !split {
        p.line_segment([src, pos2(r.right(), src.y)], Stroke::new(3.0_f32, WARM));
        return;
    }
    let mid = pos2(r.left() + r.width() * 0.3, src.y);
    p.line_segment([src, mid], Stroke::new(3.0_f32, WARM));
    // a little triangle: the prism
    let tri = vec![mid + vec2(-4.0, -6.0), mid + vec2(4.0, 0.0), mid + vec2(-4.0, 6.0)];
    p.add(egui::Shape::convex_polygon(tri, Color32::from_rgb(170, 225, 255), Stroke::NONE));
    let spin = if fx == PrismFx::Turning { (t * 2.2) as f32 } else { 0.0 };
    for k in 0..3 {
        let a = spin + k as f32 * std::f32::consts::TAU / 3.0;
        let end = pos2(r.right() - 2.0, r.center().y + a.sin() * r.height() * 0.42);
        p.line_segment([mid, end], ray);
        p.circle_filled(end, 2.5, WARM);
    }
}

/// A light on the left and its cone: tight, wide and soft, or opening and closing.
fn paint_beam(p: &egui::Painter, r: Rect, fx: BeamFx, t: f64) {
    let src = pos2(r.left() + 6.0, r.center().y);
    let beats = t * DEMO_BPM as f64 / 60.0;
    let open = match fx {
        BeamFx::Tight => 0.0,
        BeamFx::Wide => 1.0,
        BeamFx::Breathe => (0.5 - 0.5 * (beats / 8.0 * std::f64::consts::TAU).cos()) as f32,
    };
    let half = r.height() * (0.1 + 0.4 * open);
    let alpha = (170.0 - 100.0 * open) as u8;
    let cone = vec![src, pos2(r.right(), r.center().y - half), pos2(r.right(), r.center().y + half)];
    p.add(egui::Shape::convex_polygon(cone, Color32::from_rgba_unmultiplied(255, 236, 190, alpha), Stroke::NONE));
    p.circle_filled(src, 4.0, WARM);
}

/// A gobo to pick: the picture in a dark circle, its number under it.
fn gobo_tile(ui: &mut Ui, label: &str, on: bool, paint: impl FnOnce(&egui::Painter, Rect)) -> Response {
    let enabled = ui.is_enabled();
    let (r, resp) = ui.allocate_exact_size(GOBO_TILE, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let (fill, stroke) = if on {
        (accent_soft(), Stroke::new(2.5_f32, m::ACCENT))
    } else if resp.hovered() {
        (accent_soft(), Stroke::new(1.0_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    let pic = Rect::from_center_size(pos2(r.center().x, r.top() + 32.0), vec2(52.0, 52.0));
    p.circle_filled(pic.center(), 26.0, STAGE);
    paint(&p.with_clip_rect(pic.expand(1.0)), pic);
    let col = if on { accent_dark() } else { ink() };
    let g = m::clipped(ui, label, bold(12.0), col, r.width() - 6.0);
    ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.bottom() - 20.0), g, col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What is on in parts `of`, in words ("Prism in · Tight beams").
fn on_words(e: &Engine, of: &[Part]) -> Option<String> {
    let words: Vec<String> = e.super_override.parts().into_iter().filter(|p| of.contains(&p.0)).map(|p| p.1).collect();
    (!words.is_empty()).then(|| words.join(" · "))
}

/// The same gobo in every head, gobos changing with the music, and the gobo shaking or turning.
fn gobo_card(ui: &mut Ui, e: &mut Engine, sp: &mut SuperPanel, assets: &mut super::assets::Assets, r: &Rig, t: f64) {
    let avail = r.gobos > 0;
    let state = on_words(e, &[Part::Gobo]);
    m::card_lit(ui, avail, state.is_some(), |ui| {
        card_head(ui, Icon::Gobo, "Gobos", state.as_deref(), "Off: their own gobos", avail);
        if !avail {
            m::hint(ui, &why(r, "None of your lights has a gobo wheel. This is for moving heads and scanners with gobos."));
            return;
        }
        m::hint(ui, &format!("The same gobo in all {} at once. Heads with fewer gobos show one of theirs.", plural(r.gobos, "head")));
        let ctx = ui.ctx().clone();
        let choices = so::gobo_choices(&e.show, &r.ids);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let own = !e.super_override.gobos();
            if gobo_tile(ui, "Their own", own, |p, rc| mini_gobo(p, rc.center(), 22.0, None, 0.0)).on_hover_text("Every head shows the gobo the show gives it").clicked() {
                e.super_override.stop(Part::Gobo);
            }
            for g in &choices {
                let Some(slot) = e.show.library.get(g.def).and_then(|d| d.gobo_wheels.first()).and_then(|w| w.slots.get(g.slot)).cloned() else { continue };
                let pic = assets.get(&ctx, "Gobos", &slot.image);
                let on = e.super_override.gobo == Some(g.n);
                let resp = gobo_tile(ui, &format!("{}", g.n), on, |p, rc| wheels::paint_slot(p, rc, &slot, pic.as_ref(), true));
                let mut tip = format!("Gobo {}: {}", g.n, g.name);
                if g.lights < r.gobos {
                    tip += &format!("\n{} of your {} heads have it; the others show one of theirs.", g.lights, r.gobos);
                }
                if on {
                    tip += "\nClick again to go back to their own gobos.";
                }
                if resp.on_hover_text(tip).clicked() {
                    e.super_override.set_gobo(if on { None } else { Some(g.n) });
                    if !on {
                        light_them_up(e, sp);
                    }
                }
            }
        });
        m::sub_heading(ui, "Gobos that change with the music");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for fx in GoboFx::ALL {
                let on = e.super_override.gobo_fx == Some(fx);
                let resp = tile(ui, fx.name(), on, fx == GoboFx::Change || r.gobos > 1, t, |p, rc, t| paint_gobo_fx(p, rc, fx, t));
                let tip = if on { format!("{}. Click to stop.", fx.tip()) } else { fx.tip().to_string() };
                if resp.on_hover_text(tip).clicked() {
                    e.super_override.set_gobo_fx(if on { None } else { Some(fx) });
                    if !on {
                        light_them_up(e, sp);
                    }
                }
            }
        });
        if r.shake > 0 || r.spin > 0 {
            m::sub_heading(ui, "Moving in the beam");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for mv in GoboMove::ALL {
                    let can = if mv == GoboMove::Shake { r.shake } else { r.spin };
                    let on = e.super_override.gobo_move == Some(mv);
                    let resp = tile(ui, mv.name(), on, can > 0, t, |p, rc, t| paint_gobo_move(p, rc, mv, t));
                    if can == 0 {
                        resp.on_hover_text(if mv == GoboMove::Shake { "None of your heads' charts has a gobo shake." } else { "None of your heads can turn its gobo." });
                        continue;
                    }
                    let mut tip = format!("{} ({} of {})", mv.tip(), can, plural(r.gobos, "head"));
                    if e.super_override.gobo.is_none() && e.super_override.gobo_fx.is_none() {
                        tip += ". With no gobo picked, gobo 1 goes in.";
                    }
                    if resp.on_hover_text(tip).clicked() {
                        e.super_override.gobo_move = if on { None } else { Some(mv) };
                        if !on {
                            light_them_up(e, sp);
                        }
                    }
                }
            });
        }
    });
}

/// The prism (in, turning, in and out on the beat) and how wide the beams are.
fn beam_card(ui: &mut Ui, e: &mut Engine, sp: &mut SuperPanel, r: &Rig, t: f64) {
    let avail = r.prism > 0 || r.beams > 0;
    let state = on_words(e, &[Part::Prism, Part::Beam]);
    m::card_lit(ui, avail, state.is_some(), |ui| {
        card_head(ui, Icon::Beam, "Prism and beam", state.as_deref(), "Off: as the show has them", avail);
        if !avail {
            m::hint(ui, &why(r, "None of your lights has a prism, a zoom, frost or an iris."));
            return;
        }
        if r.prism > 0 {
            m::sub_heading(ui, &format!("Prism · {}", plural(r.prism, "light")));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for fx in PrismFx::ALL {
                    if fx == PrismFx::Turning && r.turning == 0 {
                        continue;
                    }
                    let on = e.super_override.prism == Some(fx);
                    let resp = tile(ui, fx.name(), on, true, t, |p, rc, t| paint_prism(p, rc, fx, t));
                    let tip = if on { format!("{}. Click to take it out.", fx.tip()) } else { fx.tip().to_string() };
                    if resp.on_hover_text(tip).clicked() {
                        e.super_override.prism = if on { None } else { Some(fx) };
                        if !on {
                            light_them_up(e, sp);
                        }
                    }
                }
            });
        }
        if r.beams > 0 {
            m::sub_heading(ui, &format!("Beam size · {}", plural(r.beams, "light")));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for fx in BeamFx::ALL {
                    let on = e.super_override.beam == Some(fx);
                    let resp = tile(ui, fx.name(), on, true, t, |p, rc, t| paint_beam(p, rc, fx, t));
                    let tip = if on { format!("{}. Click to let go.", fx.tip()) } else { fx.tip().to_string() };
                    if resp.on_hover_text(tip).clicked() {
                        e.super_override.beam = if on { None } else { Some(fx) };
                        if !on {
                            light_them_up(e, sp);
                        }
                    }
                }
            });
        }
        m::hint(ui, "Read from each light's DMX chart: a light whose chart doesn't say how is left as it is.");
    });
}

/// How fast the patterns go, and tap to the music.
fn speed_card(ui: &mut Ui, e: &mut Engine) {
    let bpm = e.super_override.bpm;
    m::card(ui, true, |ui| {
        card_head(ui, Icon::Sound, "Speed of the patterns", None, &format!("{bpm:.0} BPM"), true);
        m::hint(ui, "How fast the lights take turns, the colours move, the heads dance and the gobos change. Tap along with the music (3 taps or more) and the patterns follow the beat.");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (name, v) in [("Slow", 80.0), ("Medium", 120.0), ("Fast", 160.0), ("Very fast", 210.0)] {
                if m::pill(ui, name, (bpm - v).abs() < 0.5).clicked() {
                    let now = e.clock();
                    e.super_override.set_bpm(v, now);
                }
            }
            if m::action(ui, "Tap to the beat", true).on_hover_text("Tap 3 times or more along with the music").clicked() {
                let now = e.clock();
                e.super_override.tap(now);
            }
        });
        // 20-300 BPM spread evenly by ratio
        let span = so::MAX_BPM / so::MIN_BPM;
        let v = ((bpm / so::MIN_BPM).max(1.0).ln() / span.ln() * 255.0).round().clamp(0.0, 255.0) as u8;
        let out = m::fader(ui, "super-bpm", "Speed", v, &format!("{bpm:.0} BPM · {} beats a second", fmt_hz(bpm / 60.0)), m::ACCENT, false, false);
        if let Some(v) = out.set {
            let now = e.clock();
            e.super_override.set_bpm((so::MIN_BPM * span.powf(v as f32 / 255.0)).round(), now);
        }
    });
}

/// All on at a level, and fading out and back in.
fn brightness_card(ui: &mut Ui, e: &mut Engine, r: &Rig) {
    let avail = r.bright > 0;
    let so_ = &e.super_override;
    let pct = |l: u8| (l as u32 * 100 + 127) / 255;
    let state = match (so_.level, so_.fading()) {
        (Some(l), _) => Some(if l == 255 { "All on".to_string() } else { format!("{}%", pct(l)) }),
        (None, true) => Some("Fading".to_string()),
        _ => None,
    };
    m::card_lit(ui, avail, state.is_some(), |ui| {
        card_head(ui, Icon::Master, "Brightness", state.as_deref(), "Off: as the show has it", avail);
        if !avail {
            m::hint(ui, &why(r, "None of your lights have a dimmer, shutter or colour LEDs."));
            return;
        }
        m::hint(ui, "Every light at the same brightness, whatever the show does with it. Dark lights come on (in white when they have no colour).");
        if !r.switches.is_empty() {
            let text = format!(
                "{} {} only a shutter, no dimmer, so {} can't dim: {} stays on until the level or the fade reaches 0. If that channel really dims the light, set it to \"Dimmer (intensity)\" in the Fixture Creator and save the fixture.",
                r.switches.join(", "),
                if r.switches.len() == 1 { "has" } else { "have" },
                if r.switches.len() == 1 { "it" } else { "they" },
                if r.switches.len() == 1 { "it" } else { "each" },
            );
            ui.add(egui::Label::new(egui::RichText::new(text).size(12.0).color(m::CHANGED)).wrap());
        }
        let level = e.super_override.level;
        let text = level.map(|l| format!("{}%", pct(l))).unwrap_or_else(|| "as the show has it".into());
        let out = m::fader(ui, "super-level", "All lights at", level.unwrap_or(0), &text, m::ACCENT, level.is_some(), false);
        if let Some(v) = out.set {
            e.super_override.level = Some(v);
        }
        if out.release {
            e.super_override.level = None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if m::pill(ui, "As the show", level.is_none()).clicked() {
                e.super_override.level = None;
            }
            for (name, v) in [("25%", 64u8), ("50%", 128), ("75%", 191), ("Full", 255)] {
                if m::pill(ui, name, level == Some(v)).clicked() {
                    e.super_override.level = Some(v);
                }
            }
        });
        m::sub_heading(ui, "Fade out and back in");
        let so_ = &e.super_override;
        let out = so_.fade_to < 1.0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let label = if out { "Fade back in" } else { "Fade out" };
            if m::action(ui, label, true).clicked() {
                e.super_override.fade(!out);
            }
            ui.label(egui::RichText::new("taking").size(12.0).color(muted()));
            for s in [1.0f32, 3.0, 5.0, 10.0] {
                if m::pill(ui, &format!("{} s", fmt_secs(s)), (e.super_override.fade_secs - s).abs() < 0.01).clicked() {
                    e.super_override.fade_secs = s;
                }
            }
        });
        // where the fade is now
        let f = e.super_override.fade.clamp(0.0, 1.0);
        if e.super_override.fading() {
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
            ui.painter().rect_filled(bar, 4.0, track());
            ui.painter().rect_filled(Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * f, bar.bottom())), 4.0, m::CHANGED);
        }
        let words = match (f, out) {
            (x, _) if x >= 1.0 => "Lights as bright as the show has them".to_string(),
            (x, true) if x <= 0.0 => "Faded out: every light dark".to_string(),
            (x, _) => format!("Lights at {:.0}% of what the show has", x * 100.0),
        };
        ui.label(egui::RichText::new(words).size(11.5).color(muted()));
    });
}

/// The strobe: on / held, speed, all together or each light's own.
fn strobe_card(ui: &mut Ui, e: &mut Engine, r: &Rig, held: &mut bool) {
    let avail = r.bright > 0;
    let so_ = &e.super_override;
    let state = so_.strobing().then(|| format!("{} a second", fmt_hz(so_.strobe_hz)));
    m::card_lit(ui, avail, state.is_some(), |ui| {
        card_head(ui, Icon::Lamp, "Strobe", state.as_deref(), "Off", avail);
        if !avail {
            m::hint(ui, &why(r, "None of your lights have a dimmer, shutter or colour LEDs to flash."));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let st = e.super_override.strobe;
            if m::action(ui, if st { "Stop the strobe" } else { "Strobe on" }, !st).clicked() {
                e.super_override.strobe = !st;
            }
            // held: strobes while the pointer is down on it
            let g = ui.painter().layout_no_wrap("Hold to strobe".to_string(), bold(12.5), ink());
            let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 28.0, 32.0), Sense::click_and_drag());
            let down = resp.is_pointer_button_down_on();
            let (fill, stroke, fg) = if down || e.super_override.strobe_held {
                (m::ACCENT, m::ACCENT, Color32::WHITE)
            } else if resp.hovered() {
                (accent_soft(), m::ACCENT, ink())
            } else {
                (bg(), card_border(), ink())
            };
            ui.painter().rect(rect, 8.0, fill, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Hold to strobe", bold(12.5), fg);
            if down {
                *held = true;
            }
            resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Strobes while you hold it down");
        });
        let hz = e.super_override.strobe_hz;
        let v = ((hz - so::MIN_HZ) / (so::MAX_HZ - so::MIN_HZ) * 255.0).round().clamp(0.0, 255.0) as u8;
        let out = m::fader(ui, "super-hz", "Speed", v, &format!("{} flashes a second", fmt_hz(hz)), m::ACCENT, false, false);
        if let Some(v) = out.set {
            e.super_override.strobe_hz = ((so::MIN_HZ + (so::MAX_HZ - so::MIN_HZ) * v as f32 / 255.0) * 2.0).round() / 2.0;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (name, v) in [("Slow", 2.0f32), ("Medium", 5.0), ("Fast", 9.0), ("Fastest", so::MAX_HZ)] {
                if m::pill(ui, name, (hz - v).abs() < 0.01).clicked() {
                    e.super_override.strobe_hz = v;
                }
            }
        });
        m::sub_heading(ui, "How they flash");
        let own = e.super_override.strobe_own;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if m::pill(ui, "All together, in step", !own).on_hover_text("MothDMX flashes every light itself, so they all flash at exactly the same moment").clicked() {
                e.super_override.strobe_own = false;
            }
            let r2 = m::pill_on(ui, "Each light's own strobe", own, 0.0, r.own_strobe > 0);
            if r.own_strobe == 0 {
                r2.on_hover_text("None of your lights has a strobe of its own.");
            } else if r2
                .on_hover_text(format!("{} of your lights use their own strobe: smoother when fast, but they won't flash at the same moment.", r.own_strobe))
                .clicked()
            {
                e.super_override.strobe_own = true;
            }
        });
        m::hint(
            ui,
            if own {
                "Lights with a strobe of their own use it (each at its own pace); the others still flash in step."
            } else {
                "Every light flashes at the same moment, whatever kind it is. Lights that are dark flash too."
            },
        );
    });
}

/// Which lights take part, at the top of the page: each kind of light, ticked while it takes part. Lights left out
/// keep doing what the show says.
fn which_lights(ui: &mut Ui, e: &mut Engine) {
    // the kinds of light, in patch order, with their lights
    let mut kinds: Vec<(usize, String, Vec<u32>)> = Vec::new();
    for f in &e.show.patch {
        match kinds.iter_mut().find(|k| k.0 == f.def) {
            Some(k) => k.2.push(f.id),
            None => kinds.push((f.def, e.show.def_of(f).display_name(), vec![f.id])),
        }
    }
    let total = e.show.patch.len();
    let taking = e.show.patch.iter().filter(|f| !e.super_override.skip.contains(&f.id)).count();
    m::card(ui, true, |ui| {
        let note = match taking {
            n if n == total => format!("All {total} lights take part"),
            0 => "No lights take part".to_string(),
            n => format!("{n} of {total} lights take part"),
        };
        card_head(ui, Icon::Groups, "Which lights", None, &note, true);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (_, name, ids) in &kinds {
                let inside = ids.iter().all(|id| !e.super_override.skip.contains(id));
                let tip = if inside { "Taking part. Click to leave these lights out: they keep doing what the show says." } else { "Left out: following the show. Click to bring them back in." };
                if kind_chip(ui, name, ids.len(), inside).on_hover_text(format!("{name}\n{tip}")).clicked() {
                    for id in ids {
                        if inside {
                            e.super_override.skip.insert(*id);
                        } else {
                            e.super_override.skip.remove(id);
                        }
                    }
                }
            }
            // always there (greyed when every light is in), so the row doesn't change size as lights go in and out
            if m::pill_on(ui, "Use every light", false, 0.0, taking < total).clicked() {
                e.super_override.skip.clear();
            }
        });
        m::hint(ui, "Click a kind of light to leave it out or bring it back (or click a light in the strip below). Everything on this page works on the lights that are ticked.");
    });
}

/// A kind of light: blue with a tick while it takes part, pale and marked "left out" when not.
fn kind_chip(ui: &mut Ui, name: &str, n: usize, inside: bool) -> Response {
    let fg = if inside { Color32::WHITE } else { muted() };
    let g = m::clipped(ui, &format!("{name} · {n}"), bold(12.5), fg, 380.0);
    let out = (!inside).then(|| ui.painter().layout_no_wrap("left out".to_string(), m::font(11.0), faint()));
    let w = 30.0 + g.size().x + out.as_ref().map(|o| o.size().x + 8.0).unwrap_or(0.0) + 12.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let p = ui.painter();
    let (fill, stroke) = match (inside, resp.hovered()) {
        (true, false) => (m::ACCENT, m::ACCENT),
        (true, true) => (m::ACCENT_DEEP, m::ACCENT_DEEP),
        (false, false) => (track_off(), card_border()),
        (false, true) => (accent_soft(), m::ACCENT),
    };
    p.rect(r, 15.0, fill, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
    let c = pos2(r.left() + 16.0, r.center().y);
    if inside {
        m::tick(p, c, 11.0, Color32::WHITE);
    } else {
        p.circle_stroke(c, 6.0, Stroke::new(1.5_f32, faint()));
    }
    let gw = g.size().x;
    p.galley(pos2(r.left() + 30.0, r.center().y - g.size().y / 2.0), g, fg);
    if let Some(o) = out {
        p.galley(pos2(r.left() + 30.0 + gw + 8.0, r.center().y - o.size().y / 2.0), o, faint());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
