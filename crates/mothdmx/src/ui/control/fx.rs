//! The Effects card: make the selected lights flash, fade, go through the rainbow or move, all together or taking
//! turns (a chase, back and forth, can-can, from the middle, random), at a speed. Effects run straight away
//! (`Engine::fx`) and "Add as new step" records them with the step (`Step::effects`), so a scene, a show or a button
//! plays them. Every choice is a small picture that moves the way the lights will.

use super::*;
use eframe::egui::Response;
use mothdmx_core::effects::{rainbow, Effect, FxGroup, FxKind, FxStyle};

const TILE: egui::Vec2 = egui::vec2(92.0, 64.0);
/// Lights in the moving pictures on the tiles.
const DOTS: usize = 5;

/// The effect the card works on: the newest one of `kind` that has any of the selected lights.
fn current(e: &Engine, kind: FxKind) -> Option<usize> {
    e.fx.iter().rposition(|f| f.kind == kind && f.fixtures.iter().any(|id| e.selected.contains(id)))
}

/// The selected lights in the order effects go through them: left to right in the room as you face the front.
fn ordered(e: &Engine) -> Vec<u32> {
    let mut ids: Vec<(f32, u32)> = e.selected.iter().map(|&id| (stage::place_of(e, id)[0], id)).collect();
    ids.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    ids.into_iter().map(|x| x.1).collect()
}

/// Whether the selected lights can do `kind`, and why not.
fn can(cx: &Cx, kind: FxKind) -> Result<(), &'static str> {
    let has = |r: R| cx.caps.has(r) > 0;
    let ok = match kind.group() {
        FxGroup::Brightness => has(R::Intensity) || has(R::Shutter) || [R::Red, R::Green, R::Blue, R::White].iter().any(|r| has(*r)),
        FxGroup::Colour => cx.caps.rgb + cx.caps.cmy > 0 || first_with(cx.e, |d| !d.color_wheels.is_empty()).is_some(),
        FxGroup::Movement => match kind {
            FxKind::Pan => has(R::Pan),
            FxKind::Tilt => has(R::Tilt),
            _ => has(R::Pan) && has(R::Tilt),
        },
    };
    match (ok, kind.group()) {
        (true, _) => Ok(()),
        (false, FxGroup::Brightness) => Err("No dimmer, shutter or colour LEDs to flash."),
        (false, FxGroup::Colour) => Err("No colour mixing or colour wheel: these lights only make white."),
        (false, _) => Err("Only for lights that move (moving heads, scanners)."),
    }
}

/// The settings a new effect of `kind` starts with: the current one's when there is one (so switching from Flash to
/// Fade keeps the chase), else the usual ones.
fn fresh(cx: &Cx, kind: FxKind, ids: Vec<u32>) -> Effect {
    let style = current(cx.e, cx.cs.fx_kind).map(|k| cx.e.fx[k].style).unwrap_or(if ids.len() > 1 { cx.cs.fx_style } else { FxStyle::Together });
    let mut fx = Effect::new(kind, style, ids);
    if let Some(k) = current(cx.e, cx.cs.fx_kind).filter(|&k| cx.e.fx[k].kind.group() == kind.group()) {
        fx.bpm = cx.e.fx[k].bpm;
        fx.reverse = cx.e.fx[k].reverse;
    }
    fx
}

/// Change the effect the card works on (starting it on the selected lights when it isn't running).
fn edit(cx: &mut Cx, f: impl FnOnce(&mut Effect)) {
    let kind = cx.cs.fx_kind;
    match current(cx.e, kind) {
        Some(k) => f(&mut cx.e.fx[k]),
        None => {
            let mut fx = fresh(cx, kind, ordered(cx.e));
            f(&mut fx);
            cx.e.set_fx(fx);
        }
    }
}

pub(super) fn card(ui: &mut Ui, cx: &mut Cx) {
    let t = ui.ctx().input(|i| i.time);
    ui.ctx().request_repaint_after(Duration::from_millis(33));
    m::hint(ui, "Make the selected lights flash, fade, change colour or move. It starts straight away; press \"Add as new step\" below to keep it in the scene.");
    let n = cx.caps.n;
    let cur = current(cx.e, cx.cs.fx_kind);
    let shown = cur.map(|k| cx.e.fx[k].clone()).unwrap_or_else(|| fresh(cx, cx.cs.fx_kind, ordered(cx.e)));
    // what it does
    m::sub_heading(ui, "What it does");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for kind in FxKind::ALL {
            let ok = can(cx, kind);
            let running = current(cx.e, kind);
            let demo = Effect { kind, ..preview_of(&shown, kind) };
            let r = tile(ui, &demo, kind.name(), running.is_some(), cx.cs.fx_kind == kind && running.is_some(), ok.is_ok(), t);
            match ok {
                Err(why) => {
                    r.on_hover_text(why);
                }
                Ok(()) => {
                    let tip = match running {
                        Some(_) if cx.cs.fx_kind == kind => "Running. Click to stop it.",
                        Some(_) => "Running. Click to change its settings below.",
                        None => "Click to start it on the selected lights",
                    };
                    if r.on_hover_text(tip).clicked() {
                        match running {
                            Some(k) if cx.cs.fx_kind == kind => {
                                cx.e.fx.remove(k);
                            }
                            Some(_) => cx.cs.fx_kind = kind,
                            None => {
                                let fx = fresh(cx, kind, ordered(cx.e));
                                cx.cs.fx_kind = kind;
                                cx.e.set_fx(fx);
                            }
                        }
                    }
                }
            }
        }
    });
    let cur = current(cx.e, cx.cs.fx_kind);
    let shown = cur.map(|k| cx.e.fx[k].clone()).unwrap_or(shown);
    // the lights, doing it
    if let Some(k) = cur {
        let fx = cx.e.fx[k].clone();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        ui.painter().rect_filled(r, 8.0, STAGE);
        paint_dots(ui.painter(), r.shrink2(vec2(10.0, 4.0)), &fx, fx.fixtures.len().min(24), t);
        let mine = ordered(cx.e);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let what = format!("{} on {} light{}, left to right as they are in the room", fx.kind.name(), fx.fixtures.len(), if fx.fixtures.len() == 1 { "" } else { "s" });
            ui.label(egui::RichText::new(what).font(m::font(11.5)).color(muted()));
            if fx.fixtures != mine
                && m::pill(ui, "Use the selected lights", false).on_hover_text("Put the lights selected now in this effect, in their order").clicked()
            {
                let mut fx = fx.clone();
                fx.fixtures = mine;
                cx.e.fx.remove(k);
                cx.e.set_fx(fx);
            }
        });
    }
    let cur = current(cx.e, cx.cs.fx_kind);
    // taking turns
    let alone = n < 2;
    m::sub_heading(ui, "How the lights take turns");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for style in FxStyle::ALL {
            let demo = Effect { style, ..preview_of(&shown, shown.kind) };
            let on = cur.is_some() && shown.style == style;
            let r = tile(ui, &demo, style.name(), on, on, !alone || style == FxStyle::Together, t);
            if alone && style != FxStyle::Together {
                r.on_hover_text("Select two or more lights to make them take turns.");
            } else if r.on_hover_text(style_tip(style)).clicked() {
                cx.cs.fx_style = style;
                edit(cx, |fx| {
                    if fx.length == Effect::usual_length(fx.kind, fx.style) {
                        fx.length = Effect::usual_length(fx.kind, style);
                    }
                    fx.style = style;
                });
            }
        }
    });
    // speed
    let group = shown.kind.group();
    m::sub_heading(ui, "Speed");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let presets: [(&str, f32); 4] =
            if group == FxGroup::Brightness { [("Slow", 60.0), ("Medium", 120.0), ("Fast", 240.0), ("Very fast", 480.0)] } else { [("Slow", 15.0), ("Medium", 30.0), ("Fast", 60.0), ("Very fast", 120.0)] };
        for (name, bpm) in presets {
            if m::pill(ui, name, cur.is_some() && (shown.bpm - bpm).abs() < 0.5).clicked() {
                edit(cx, |fx| fx.bpm = bpm);
            }
        }
        if m::pill(ui, "Tap", false).on_hover_text("Tap along with the music (3 taps or more): one flash, or one light of a chase, per tap").clicked() {
            let now = Instant::now();
            cx.cs.fx_taps.retain(|x| now.duration_since(*x).as_secs_f32() < 2.5);
            cx.cs.fx_taps.push(now);
            if cx.cs.fx_taps.len() >= 3 {
                let span = now.duration_since(cx.cs.fx_taps[0]).as_secs_f32() / (cx.cs.fx_taps.len() - 1) as f32;
                if span > 0.05 {
                    let bpm = (60.0 / span).round();
                    edit(cx, |fx| fx.bpm = bpm);
                }
            }
        }
    });
    let v = ((shown.bpm / 10.0).max(1.0).ln() / 60f32.ln() * 255.0).round().clamp(0.0, 255.0) as u8;
    let text = if group == FxGroup::Brightness {
        format!("{:.0} BPM · {}", shown.bpm, per_second(shown.bpm / 60.0))
    } else {
        format!("once round every {:.1} s", 60.0 / shown.bpm * 4.0)
    };
    let out = m::fader(ui, "fx-speed", "Speed", v, &text, m::ACCENT, false, false);
    if let Some(v) = out.set {
        let bpm = (10.0 * 60f32.powf(v as f32 / 255.0)).round();
        edit(cx, |fx| fx.bpm = bpm);
    }
    // how long, how bright, how far
    if group == FxGroup::Brightness {
        let v = ((shown.length / 0.05).max(1.0).ln() / 80f32.ln() * 255.0).round().clamp(0.0, 255.0) as u8;
        let beats = shown.length;
        let text = if beats < 0.95 { format!("{:.0}% of a beat", beats * 100.0) } else { format!("{beats:.1} beat{}", if beats < 1.05 { "" } else { "s" }) };
        let out = m::fader(ui, "fx-length", "How long each light is on", v, &text, m::ACCENT, false, false);
        if let Some(v) = out.set {
            let len = 0.05 * 80f32.powf(v as f32 / 255.0);
            edit(cx, |fx| fx.length = (len * 20.0).round() / 20.0);
        }
        let out = m::fader(ui, "fx-low", "Brightness between flashes", shown.amount, &format!("{}%", pct(shown.amount)), m::ACCENT, false, false);
        if let Some(v) = out.set {
            edit(cx, |fx| fx.amount = v);
        }
    } else if group == FxGroup::Movement {
        let range = first_with(cx.e, |d| d.find(R::Pan).is_some() || d.find(R::Tilt).is_some()).map(|x| Range::of(&x.1));
        let deg = range.map(|r| if shown.kind == FxKind::Pan { r.pan } else { r.tilt }).unwrap_or(270.0) * shown.amount as f32 / 255.0 * 0.25;
        let out = m::fader(ui, "fx-far", "How far they move", shown.amount, &format!("{deg:.0}° each way"), m::ACCENT, false, false);
        if let Some(v) = out.set {
            edit(cx, |fx| fx.amount = v);
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let r = m::pill_on(ui, "Other way round", shown.reverse && cur.is_some(), 0.0, !alone);
        if alone {
            r.on_hover_text("Select two or more lights first.");
        } else if r.on_hover_text("Last light first: a chase goes the other way, \"From the middle\" comes in from the ends").clicked() {
            edit(cx, |fx| fx.reverse = !fx.reverse);
        }
        if m::pill_on(ui, "Stop this effect", false, 0.0, cur.is_some()).clicked() {
            if let Some(k) = cur {
                cx.e.fx.remove(k);
            }
        }
    });
    // everything running on these lights
    let running: Vec<usize> = (0..cx.e.fx.len()).filter(|&k| cx.e.fx[k].fixtures.iter().any(|id| cx.e.selected.contains(id))).collect();
    if !running.is_empty() {
        m::sub_heading(ui, "Running on these lights");
        let mut stop = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for &k in &running {
                let fx = &cx.e.fx[k];
                let label = format!("{} · {} · {:.0} BPM", fx.kind.name(), fx.style.name(), fx.bpm);
                if m::pill(ui, &label, fx.kind == cx.cs.fx_kind).on_hover_text("Show its settings").clicked() {
                    cx.cs.fx_kind = fx.kind;
                }
                if m::pill_sized(ui, "×", false, 28.0).on_hover_text("Stop it").clicked() {
                    stop = Some(k);
                }
            }
        });
        if let Some(k) = stop {
            cx.e.fx.remove(k);
        }
    }
}

fn style_tip(style: FxStyle) -> &'static str {
    match style {
        FxStyle::Together => "All the lights at the same time",
        FxStyle::Chase => "One after the other, left to right",
        FxStyle::Bounce => "Left to right and back again",
        FxStyle::CanCan => "Every other light: odd ones, then even ones",
        FxStyle::Middle => "From the middle out to both ends",
        FxStyle::Random => "A different random order every round",
    }
}

/// "2 a second", "one every 2 s".
fn per_second(hz: f32) -> String {
    if hz >= 0.95 {
        format!("{} a second", (hz * 10.0).round() / 10.0)
    } else {
        format!("one every {:.1} s", 1.0 / hz.max(0.01))
    }
}

/// `fx` as the moving picture on a tile: `DOTS` lights, the usual length for its kind and style, a bit faster.
fn preview_of(fx: &Effect, kind: FxKind) -> Effect {
    let bpm = if kind.pulses() { 150.0 } else { 45.0 };
    let length = if fx.kind == kind { fx.length } else { Effect::usual_length(kind, fx.style) };
    let amount = if kind.group() == FxGroup::Movement { 255 } else if fx.kind == kind { fx.amount } else { 0 };
    Effect { kind, fixtures: (0..DOTS as u32).collect(), bpm, length, amount, ..fx.clone() }
}

/// A picture tile: the dots doing `demo`, its name under them. `on`: it is running; `picked`: the card shows it.
fn tile(ui: &mut Ui, demo: &Effect, label: &str, on: bool, picked: bool, enabled: bool, t: f64) -> Response {
    let enabled = enabled && ui.is_enabled();
    let (r, resp) = ui.allocate_exact_size(TILE, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let (fill, stroke) = if !enabled {
        (track_off(), Stroke::new(1.0_f32, card_border()))
    } else if picked || on {
        (accent_soft(), Stroke::new(if picked { 2.5_f32 } else { 1.5_f32 }, m::ACCENT))
    } else if resp.hovered() {
        (accent_soft(), Stroke::new(1.0_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    let stage = Rect::from_min_max(r.min + vec2(6.0, 6.0), pos2(r.right() - 6.0, r.top() + 40.0));
    p.rect_filled(stage, 6.0, if enabled { STAGE } else { themed(Color32::from_gray(200)) });
    if enabled {
        // the pictures only move while the pointer is on them or the effect runs, so the card stays calm
        let moving = on || resp.hovered();
        paint_dots(p, stage.shrink2(vec2(5.0, 3.0)), demo, DOTS, if moving { t } else { 0.1 });
    }
    if on {
        p.circle_filled(r.right_top() + vec2(-9.0, 9.0), 4.0, Color32::from_rgb(0x2E, 0xA0, 0x5A));
    }
    let g = m::clipped(ui, label, m::font(11.0), if enabled { ink() } else { faint() }, r.width() - 8.0);
    ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.bottom() - 19.0), g, if enabled { ink() } else { faint() });
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// `n` lights in a row doing `fx` at `t` seconds: brightness as glow, colour as colour, movement as the dot moving.
fn paint_dots(p: &egui::Painter, r: Rect, fx: &Effect, n: usize, t: f64) {
    let n = n.max(1);
    let fx = Effect { fixtures: (0..n as u32).collect(), ..fx.clone() };
    let gap = r.width() / n as f32;
    let rad = (gap * 0.28).min(r.height() * 0.3).max(2.0);
    for i in 0..n {
        let mut c = pos2(r.left() + gap * (i as f32 + 0.5), r.center().y);
        let col = match fx.kind.group() {
            FxGroup::Brightness => {
                let low = fx.amount as f32 / 255.0;
                let l = low + (1.0 - low) * fx.level(i, t);
                let dark = Color32::from_gray(55);
                let lit = Color32::from_rgb(255, 236, 190);
                if l > 0.05 {
                    p.circle_filled(c, rad * (1.0 + l), Color32::from_rgba_unmultiplied(255, 220, 150, (l * 60.0) as u8));
                }
                lerp_col(dark, lit, l)
            }
            FxGroup::Colour => {
                let (r, g, b) = rainbow(fx.phase(i, t));
                Color32::from_rgb(r, g, b)
            }
            FxGroup::Movement => {
                let a = (fx.phase(i, t) * std::f64::consts::TAU) as f32;
                let (dx, dy) = match fx.kind {
                    FxKind::Pan => (a.sin(), 0.0),
                    FxKind::Tilt => (0.0, -a.sin()),
                    _ => (a.sin(), -a.cos()),
                };
                let k = fx.amount as f32 / 255.0;
                c += vec2(dx * gap * 0.3 * k.max(0.3), dy * (r.height() / 2.0 - rad) * k.max(0.3));
                Color32::from_rgb(170, 225, 255)
            }
        };
        p.circle_filled(c, rad, col);
    }
}

fn lerp_col(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_read_plainly() {
        assert_eq!(per_second(2.0), "2 a second");
        assert_eq!(per_second(0.5), "one every 2.0 s");
    }
}
