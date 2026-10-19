//! Quick picks: a strip of picture buttons between the section chips and the cards, for what people reach for most
//! (off / brightness / full, strobe, a colour, a gobo, point up, go round in a circle, fog, the light's own sound
//! program), so they don't have to scroll to a card. Each one goes through the same engine calls as the cards.
//! Groups the selection can't use are left out to keep the strip short; the section chips above say why a section is
//! missing.

use super::*;
use eframe::egui::{Layout, Response, TextureHandle, UiBuilder};
use mothdmx_core::fixture::ChannelRange;

/// Height of a tile; two rows of `CELL` fill it.
const H: f32 = 54.0;
const CELL: f32 = 25.0;
const CELL_GAP: f32 = 4.0;
/// Room round a group inside its grey tray, and between the tiles of a group.
const PAD: f32 = 4.0;
const GAP: f32 = 6.0;
/// Space between groups.
const GROUP_GAP: f32 = 8.0;
/// The dimmer fader: as wide as fits on one line with the other groups, within these.
const FADER_MIN: f32 = 126.0;
const FADER_MAX: f32 = 180.0;
const CIRCLE: PatternRef = PatternRef::Builtin(1);
/// Colour LEDs "Off" turns down on lights without a dimmer or shutter.
const COLOUR_LEDS: [R; 7] = [R::Red, R::Green, R::Blue, R::White, R::White2, R::Amber, R::Uv];

/// The strip (drawn while something is selected).
pub(super) fn strip(ui: &mut Ui, cx: &mut Cx) {
    let mut fog_down = false;
    let avail = ui.available_width();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GROUP_GAP, GROUP_GAP);
        // the fader takes what the other groups leave on the line (their width from the last frame); no dimmer, no fader
        let fixed = widths(&[tile_w(ui, "Off"), tile_w(ui, "Full"), tile_w(ui, "Strobe")]) + GAP + 2.0 * PAD + GROUP_GAP;
        let fit = avail - fixed - cx.cs.quick_rest;
        let fader = match cx.caps.has(R::Intensity) {
            0 => None,
            _ if fit >= FADER_MIN => Some(fit.min(FADER_MAX)),
            _ => Some(150.0),
        };
        light(ui, cx, fader);
        let mut rest = colours(ui, cx) + gobos(ui, cx) + moves(ui, cx);
        let (w, held) = extras(ui, cx);
        rest += w;
        fog_down = held;
        if (rest - cx.cs.quick_rest).abs() > 0.5 {
            cx.cs.quick_rest = rest;
            ui.ctx().request_repaint();
        }
    });
    if !fog_down {
        let_go(cx);
    }
}

/// Stop the fog the Fog button turned on, if it's still on.
pub(super) fn let_go(cx: &mut Cx) {
    for s in std::mem::take(&mut cx.cs.fog) {
        cx.e.programmer.remove(&s);
    }
}

// ----------------------------------------------------------------- building blocks

fn tile_w(ui: &Ui, label: &str) -> f32 {
    (ui.painter().layout_no_wrap(label.to_string(), m::font(11.0), ink()).size().x + 12.0).max(42.0)
}

/// What a group's tray `w` wide inside takes on the line.
fn taken(w: f32) -> f32 {
    w + 2.0 * PAD + GROUP_GAP
}

/// Width of a group of items `ws` wide.
fn widths(ws: &[f32]) -> f32 {
    ws.iter().sum::<f32>() + GAP * ws.len().saturating_sub(1) as f32
}

fn cells_w(cols: usize) -> f32 {
    cols as f32 * (CELL + CELL_GAP) - CELL_GAP
}

/// A grey tray holding one group, `w` wide inside: returns the Ui to put the group in, left to right. One allocation,
/// so the strip wraps whole groups.
fn tray(ui: &mut Ui, salt: &str, w: f32) -> Ui {
    let (r, _) = ui.allocate_exact_size(vec2(w + 2.0 * PAD, H + 2.0 * PAD), Sense::hover());
    ui.painter().rect_filled(r, 12.0, page());
    let mut t = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(r.shrink(PAD)).layout(Layout::left_to_right(Align::Center)));
    t.spacing_mut().item_spacing = vec2(GAP, CELL_GAP);
    t
}

/// Room for `cols` columns of small cells (colours, gobos) in two rows: a Ui that wraps after `cols`.
fn cells(t: &mut Ui, cols: usize) -> Ui {
    let (r, _) = t.allocate_exact_size(vec2(cells_w(cols), H), Sense::hover());
    let mut b = t.new_child(UiBuilder::new().max_rect(r.expand2(vec2(0.5, 0.0))).layout(Layout::left_to_right(Align::Min).with_main_wrap(true)));
    b.spacing_mut().item_spacing = vec2(CELL_GAP, CELL_GAP);
    b
}

/// The last cell when not everything fits: "+3", opens the card.
fn more_cell(ui: &mut Ui, n: usize) -> Response {
    wheels::tile(ui, vec2(CELL, CELL), false, track(), |p, r| {
        p.text(r.center(), Align2::CENTER_CENTER, format!("+{n}"), bold(10.5), muted());
    })
}

/// A picture with its name under it. `on`: it's doing that now (strobing, going round). `flip` turns the picture
/// upside down (a hanging light).
fn tile(ui: &mut Ui, tex: &TextureHandle, flip: bool, label: &str, on: bool, enabled: bool) -> Response {
    let enabled = enabled && ui.is_enabled();
    // drag too: a press longer than egui's click time stays "down" (holding Fog)
    let (r, resp) = ui.allocate_exact_size(vec2(tile_w(ui, label), H), if enabled { Sense::click_and_drag() } else { Sense::hover() });
    let down = enabled && resp.is_pointer_button_down_on();
    let (fill, stroke) = if !enabled {
        (track_off(), Stroke::new(1.0_f32, card_border()))
    } else if on || down {
        (accent_soft(), Stroke::new(2.0_f32, m::ACCENT))
    } else if resp.hovered() {
        (accent_soft(), Stroke::new(1.0_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    let p = ui.painter();
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    let pic = Rect::from_min_max(r.min + vec2(4.0, 4.0), pos2(r.right() - 4.0, r.top() + 36.0));
    let [w, h] = tex.size();
    let k = (pic.width() / w as f32).min(pic.height() / h as f32);
    let (top, bottom) = if flip { (1.0, 0.0) } else { (0.0, 1.0) };
    let uv = Rect::from_min_max(pos2(0.0, top), pos2(1.0, bottom));
    p.image(tex.id(), Rect::from_center_size(pic.center(), vec2(w as f32 * k, h as f32 * k)), uv, if enabled { Color32::WHITE } else { Color32::from_white_alpha(90) });
    p.text(pos2(r.center().x, r.bottom() - 10.0), Align2::CENTER_CENTER, label, m::font(11.0), if enabled { ink() } else { faint() });
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

// ----------------------------------------------------------------- groups

/// Off, the dimmer fader (`fader` wide, when there is a dimmer), Full and Strobe. Not there when none of it works
/// (a fog machine).
fn light(ui: &mut Ui, cx: &mut Cx, fader: Option<f32>) {
    let ctx = ui.ctx().clone();
    let (off, full) = (levels(cx.e, false), levels(cx.e, true));
    let st = strobe_info(cx.e);
    if off.is_empty() && full.is_empty() && st.is_none() && fader.is_none() {
        return;
    }
    let mut ws = vec![tile_w(ui, "Off"), tile_w(ui, "Full"), tile_w(ui, "Strobe")];
    ws.extend(fader);
    let w = widths(&ws);
    let mut t = tray(ui, "quick-light", w);
    let r = tile(&mut t, &cx.assets.art(&ctx, Art::QuickOff), false, "Off", is_set(cx.e, &off), !off.is_empty());
    if off.is_empty() {
        r.on_hover_text("Nothing on this fixture makes light.");
    } else if r.on_hover_text("Turn the light off (dimmer to 0; also stops a flash, fade or rainbow effect on it)").clicked() {
        set(cx.e, &off);
        cx.e.stop_light_fx_selected();
    }
    if let Some(fw) = fader {
        t.allocate_ui_with_layout(vec2(fw, 28.0), Layout::top_down(Align::Min), |ui| role_fader_as(ui, cx, R::Intensity, "Dimmer", m::ACCENT, false));
    }
    let r = tile(&mut t, &cx.assets.art(&ctx, Art::QuickFull), false, "Full", is_set(cx.e, &full), !full.is_empty());
    if full.is_empty() {
        r.on_hover_text("No dimmer or shutter: this light is as bright as its colour. Pick White for the brightest.");
    } else if r.on_hover_text("Full brightness, shutter open").clicked() {
        set(cx.e, &full);
    }
    let on = st.as_ref().is_some_and(StrobeInfo::strobing);
    let r = tile(&mut t, &cx.assets.art(&ctx, Art::QuickStrobe), false, "Strobe", on, st.is_some());
    match st {
        None => {
            r.on_hover_text("This fixture can't strobe.");
        }
        Some(_) => {
            let tip = if on { "Stop the strobe" } else { "Flash on and off. Click again to stop; more speeds in Brightness & strobe." };
            if r.on_hover_text(tip).clicked() {
                // each light its own way: strobe channel, mode channel or shutter, with its own values
                let sets = super::strobe_sets(cx.e, if on { 0 } else { 2 });
                set(cx.e, &sets);
            }
        }
    }
}

/// What "Off" (`full` false) and "Full" set on each selected light: the dimmer to its zero / full; the shutter open
/// for Full, and closed for Off on lights without a dimmer. Lights with neither go dark through their colour LEDs.
fn levels(e: &Engine, full: bool) -> Vec<(u32, usize, u8)> {
    let mut sets = Vec::new();
    for f in selected(e) {
        let d = e.show.def_of(f);
        let (dim, shutter) = (d.find(R::Intensity), d.find(R::Shutter));
        if let Some(c) = dim {
            sets.push((f.id, c, if full { d.intensity_range.1 } else { d.intensity_range.0 }));
        }
        if let Some(c) = shutter.filter(|_| full || dim.is_none()) {
            let (closed, open) = d.shutter();
            sets.push((f.id, c, if full { open } else { closed }));
        }
        // a laser's colours that switch: Full = all of them on, Off = all off
        if dim.is_none() && shutter.is_none() {
            sets.extend(d.laser_switches().iter().map(|(c, _)| (f.id, *c, d.switch_value(*c, full))));
        }
        if dim.is_none() && shutter.is_none() && !full && d.laser_switches().is_empty() {
            sets.extend(COLOUR_LEDS.iter().filter_map(|r| d.find(*r)).map(|c| (f.id, c, 0)));
            // and out of its own programs (sound, jump, a colour preset): those don't use the LED channels
            if let Some(m) = d.mode_channel.filter(|m| m.channel < d.channels.len()) {
                sets.push((f.id, m.channel, d.channels[m.channel].default));
            }
        }
    }
    sets
}

fn set(e: &mut Engine, sets: &[(u32, usize, u8)]) {
    for &(id, c, v) in sets {
        e.set_channel(id, c, v);
    }
}

fn is_set(e: &Engine, sets: &[(u32, usize, u8)]) -> bool {
    !sets.is_empty() && sets.iter().all(|&(id, c, v)| current(e, id, c) == Some(v))
}

/// The quick colours for colour mixing lights, or the wheel's own colours when only colour-wheel lights are selected.
/// Groups return the width they took on the line (`taken`), 0 when they aren't there.
fn colours(ui: &mut Ui, cx: &mut Cx) -> f32 {
    if !cx.caps.available(Section::Colour) {
        0.0
    } else if cx.caps.lasers > 0 && cx.caps.rgb + cx.caps.cmy == 0 {
        laser_cells(ui, cx)
    } else if cx.caps.rgb + cx.caps.cmy > 0 {
        swatches(ui, cx)
    } else {
        wheel_colours(ui, cx)
    }
}

/// The colours of the selected lasers that switch theirs (each alone, all together, off) as tiles in their colour.
fn laser_cells(ui: &mut Ui, cx: &mut Cx) -> f32 {
    let choices = laser_choices(cx.e);
    let cols = choices.len().div_ceil(2);
    let mut t = tray(ui, "quick-lasers", cells_w(cols));
    let mut b = cells(&mut t, cols);
    let now = laser_now(cx.e);
    for (name, on) in &choices {
        let col = laser_tile_colour(on);
        if wheels::tile(&mut b, vec2(CELL, CELL), now.as_ref() == Some(on), col, |_, _| {}).on_hover_text(name).clicked() {
            set_laser(cx.e, on);
            if on.is_empty() {
                cx.e.stop_light_fx_selected();
            }
        }
    }
    taken(cells_w(cols))
}

/// The quick colours: mixed on RGB / CMY lights; lights with only a colour wheel turn it to the nearest colour it has.
fn swatches(ui: &mut Ui, cx: &mut Cx) -> f32 {
    let mut t = tray(ui, "quick-colours", cells_w(5));
    let mut b = cells(&mut t, 5);
    let now = current_colour(cx.e);
    for (name, c) in QUICK_COLOURS {
        let col = Color32::from_rgb(c[0], c[1], c[2]);
        let on = now.is_some_and(|n| (0..3).map(|i| (n[i] as i32 - c[i] as i32).abs()).sum::<i32>() <= 24);
        if wheels::tile(&mut b, vec2(CELL, CELL), on, col, |_, _| {}).on_hover_text(name).clicked() {
            pick_colour(cx.e, c, name == "White");
            for (id, ch, v) in nearest_slots(cx.e, c) {
                cx.e.set_channel(id, ch, v);
            }
        }
    }
    taken(cells_w(5))
}

/// Selected lights that only have a colour wheel: the slot nearest colour `c`, when one is near enough to call it
/// that colour (a wheel without purple stays where it is).
fn nearest_slots(e: &Engine, c: [u8; 3]) -> Vec<(u32, usize, u8)> {
    selected(e)
        .filter_map(|f| {
            let d = e.show.def_of(f);
            if d.has_rgb() || d.find(R::Cyan).is_some() {
                return None;
            }
            d.nearest_colour((c[0], c[1], c[2])).map(|(ch, v)| (f.id, ch, v))
        })
        .collect()
}

/// Up to `max` slots of the first wheel of the first selected light that has one, as cells in two rows, with a
/// "+n" cell that opens `sec` when there are more. `keep` says which slots to show.
fn wheel_cells(ui: &mut Ui, cx: &mut Cx, gobo: bool, max: usize, keep: impl Fn(&WheelSlot, bool) -> bool) -> f32 {
    let ctx = ui.ctx().clone();
    let (folder, sec, bg) = if gobo { ("Gobos", Section::Gobo, themed(Color32::from_gray(235))) } else { ("Colors", Section::Colour, themed(Color32::from_gray(210))) };
    let Some((di, d)) = first_with(cx.e, |d| !(if gobo { &d.gobo_wheels } else { &d.color_wheels }).is_empty()) else { return 0.0 };
    let wh = if gobo { &d.gobo_wheels[0] } else { &d.color_wheels[0] };
    let pics: Vec<Option<TextureHandle>> = wh.slots.iter().map(|s| cx.assets.get(&ctx, folder, &s.image)).collect();
    let slots: Vec<usize> = (0..wh.slots.len()).filter(|&i| keep(&wh.slots[i], pics[i].is_some())).collect();
    if slots.is_empty() {
        return 0.0;
    }
    let shown = if slots.len() > max { max - 1 } else { slots.len() };
    let more = slots.len() - shown;
    let cols = (shown + (more > 0) as usize).div_ceil(2);
    let mut t = tray(ui, if gobo { "quick-gobos" } else { "quick-wheel" }, cells_w(cols));
    let mut b = cells(&mut t, cols);
    let ids = ids_of(cx.e, di);
    let cur = ids.first().and_then(|id| current(cx.e, *id, wh.channel));
    for &i in &slots[..shown] {
        let s = &wh.slots[i];
        let r = wheels::tile(&mut b, vec2(CELL, CELL), cur == Some(s.value), bg, |p, r| wheels::paint_slot(p, r, s, pics[i].as_ref(), gobo));
        if r.on_hover_text(s.name()).clicked() {
            for id in &ids {
                cx.e.set_channel(*id, wh.channel, s.value);
            }
        }
    }
    if more > 0 && more_cell(&mut b, more).on_hover_text(format!("{more} more: open the {} card", sec.title())).clicked() {
        cx.cs.show_section(sec);
    }
    taken(cells_w(cols))
}

/// Only colour-wheel lights selected: the colours on the wheel (not its "rotate" or speed slots).
fn wheel_colours(ui: &mut Ui, cx: &mut Cx) -> f32 {
    wheel_cells(ui, cx, false, 10, |s, pic| pic || !s.colours().is_empty())
}

/// The first gobos on the wheel; a gobo channel whose wheel isn't set up gets a button to the Gobos card.
fn gobos(ui: &mut Ui, cx: &mut Cx) -> f32 {
    if !cx.caps.available(Section::Gobo) {
        return 0.0;
    }
    if first_with(cx.e, |d| !d.gobo_wheels.is_empty()).is_some() {
        return wheel_cells(ui, cx, true, 8, |_, _| true);
    }
    let ctx = ui.ctx().clone();
    let w = tile_w(ui, "Gobos");
    let mut t = tray(ui, "quick-gobos", w);
    if tile(&mut t, &cx.assets.art(&ctx, Art::QuickGobo), false, "Gobos", false, true)
        .on_hover_text("The patterns this light projects: open the Gobos card")
        .clicked()
    {
        cx.cs.show_section(Section::Gobo);
    }
    taken(w)
}

/// Point straight up (down for hanging lights) and go round in a circle.
fn moves(ui: &mut Ui, cx: &mut Cx) -> f32 {
    if !cx.caps.available(Section::Move) {
        return 0.0;
    }
    let ctx = ui.ctx().clone();
    let down = middle_is(&movers(cx.e)) == Some("down");
    let (name, tip) = if down { ("Point down", "Point straight down at the floor") } else { ("Point up", "Point straight up at the ceiling") };
    let w = widths(&[tile_w(ui, name), tile_w(ui, "Circle")]);
    let mut t = tray(ui, "quick-move", w);
    if tile(&mut t, &cx.assets.art(&ctx, Art::QuickUp), down, name, false, true).on_hover_text(tip).clicked() {
        aim(cx.e, cx.s, Some(0.5), Some(0.5));
    }
    let on = cx.s.shape_on && cx.s.shape == CIRCLE;
    let tip = if on { "Stop going round" } else { "Go round in a circle where it points. Click again to stop; size and speed are in the Movement card." };
    if tile(&mut t, &cx.assets.art(&ctx, Art::QuickCircle), down, "Circle", on, true).on_hover_text(tip).clicked() {
        if on {
            cx.s.shape_on = false;
        } else {
            cx.s.shape = CIRCLE;
            cx.s.shape_on = true;
        }
    }
    taken(w)
}

/// A selected light's own sound-to-light program: its program channel and the range named for sound or music.
struct SoundProgram {
    id: u32,
    ch: usize,
    range: ChannelRange,
    /// What the channel goes back to when it stops (for a mode channel: colour mixing).
    default: u8,
}

fn sound_programs(e: &Engine) -> Vec<SoundProgram> {
    let is_sound = |l: &str| ["sound", "music", "audio"].iter().any(|w| l.to_lowercase().contains(w));
    selected(e)
        .filter_map(|f| {
            let d = e.show.def_of(f);
            d.channels.iter().enumerate().filter(|(_, c)| c.role == R::Program).find_map(|(ch, c)| {
                let range = c.ranges.iter().find(|r| is_sound(&r.label))?.clone();
                Some(SoundProgram { id: f.id, ch, range, default: c.default })
            })
        })
        .collect()
}

/// Fog (hold it) and the light's own sound program, when the selection has them. Returns the width taken and whether
/// Fog is held.
fn extras(ui: &mut Ui, cx: &mut Cx) -> (f32, bool) {
    let fog = cx.caps.has(R::Fog) > 0;
    let sound = sound_programs(cx.e);
    if !fog && sound.is_empty() {
        return (0.0, false);
    }
    let ctx = ui.ctx().clone();
    let mut ws = Vec::new();
    if fog {
        ws.push(tile_w(ui, "Fog"));
    }
    if !sound.is_empty() {
        ws.push(tile_w(ui, "Sound"));
    }
    let w = widths(&ws);
    let mut t = tray(ui, "quick-extras", w);
    let mut held = false;
    if fog {
        let r = tile(&mut t, &cx.assets.art(&ctx, Art::QuickFog), false, "Fog", !cx.cs.fog.is_empty(), true).on_hover_text("Hold for fog, let go to stop");
        held = r.is_pointer_button_down_on();
        if held && cx.cs.fog.is_empty() {
            cx.e.set_role_selected(R::Fog, 255);
            cx.cs.fog = selected(cx.e).filter_map(|f| cx.e.show.def_of(f).find(R::Fog).map(|c| f.slot(c))).collect();
        }
    }
    if !sound.is_empty() {
        let on = sound.iter().all(|s| current(cx.e, s.id, s.ch).is_some_and(|v| s.range.contains(v)));
        let tip = if on {
            "Stop the sound program"
        } else {
            "The light's own sound-to-light program: it changes with the music its microphone hears. Click again to stop."
        };
        if tile(&mut t, &cx.assets.art(&ctx, Art::QuickSound), false, "Sound", on, true).on_hover_text(tip).clicked() {
            for s in &sound {
                cx.e.set_channel(s.id, s.ch, if on { s.default } else { s.range.value() });
            }
        }
    }
    (taken(w), held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::{ChannelDef, Wheel};
    use mothdmx_core::show::Show;

    fn ch(n: &str, r: R) -> ChannelDef {
        ChannelDef { name: n.into(), role: r, ..Default::default() }
    }

    /// A moving head with a shutter but no dimmer, and a colour wheel (like the cheap 7-channel heads).
    fn wheel_head() -> FixtureDef {
        let slot = |v: u8, l: &str| WheelSlot::new(v, l);
        FixtureDef {
            model: "Wheel head".into(),
            channels: vec![ch("Pan", R::Pan), ch("Tilt", R::Tilt), ch("Colour", R::Color1), ch("Shutter", R::Shutter)],
            color_wheels: vec![Wheel {
                channel: 2,
                slots: vec![slot(0, "White"), slot(10, "Red"), slot(20, "Blue"), slot(30, "Red / White"), slot(40, "ASlow")],
            }],
            shutter_values: Some((0, 255)),
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    /// An RGB PAR with a dimmer and a program channel that has a sound program.
    fn par() -> FixtureDef {
        let mut prog = ch("Program", R::Program);
        prog.ranges = vec![ChannelRange::new(0, 9, "No function"), ChannelRange::new(10, 99, "Auto"), ChannelRange::new(100, 255, "Sound active")];
        FixtureDef {
            model: "Par".into(),
            channels: vec![ch("Dimmer", R::Intensity), ch("Red", R::Red), ch("Green", R::Green), ch("Blue", R::Blue), prog],
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    fn engine() -> (Engine, u32, u32) {
        let mut show = Show::default();
        let h = show.add_def(wheel_head());
        let p = show.add_def(par());
        let head = show.patch_fixtures(h, 1, 0, Some(1))[0];
        let par = show.patch_fixtures(p, 1, 0, Some(101))[0];
        (Engine::new(show), head, par)
    }

    #[test]
    fn off_and_full_use_the_dimmer_or_the_shutter() {
        let (mut e, head, par) = engine();
        e.selected = vec![head, par].into_iter().collect();
        let off = levels(&e, false);
        set(&mut e, &off);
        // no dimmer on the head: its shutter closes; the PAR's dimmer goes to 0
        assert_eq!(e.programmer_value(head, 3), Some(0));
        assert_eq!(e.programmer_value(par, 0), Some(0));
        assert!(is_set(&e, &levels(&e, false)));
        let full = levels(&e, true);
        set(&mut e, &full);
        assert_eq!(e.programmer_value(head, 3), Some(255));
        assert_eq!(e.programmer_value(par, 0), Some(255));
        assert!(is_set(&e, &levels(&e, true)) && !is_set(&e, &levels(&e, false)));
        // a fixture file that never set its shutter values (both 0): 0 closed, 255 open
        e.show.library[0].shutter_values = Some((0, 0));
        e.selected = vec![head].into_iter().collect();
        assert_eq!(levels(&e, true), vec![(head, 3, 255)]);
        assert_eq!(levels(&e, false), vec![(head, 3, 0)]);
    }

    #[test]
    fn a_quick_colour_turns_a_wheel_to_the_nearest_colour() {
        let (mut e, head, par) = engine();
        e.selected = vec![head, par].into_iter().collect();
        // red: the wheel's red (not the red / white split), the PAR mixes it
        assert_eq!(nearest_slots(&e, [255, 0, 0]), vec![(head, 2, 10)]);
        assert_eq!(nearest_slots(&e, [255, 255, 255]), vec![(head, 2, 0)]);
        // no purple on the wheel: it stays where it is
        assert!(nearest_slots(&e, [130, 0, 255]).is_empty());
    }

    #[test]
    fn the_sound_program_is_found_by_name() {
        let (mut e, head, par) = engine();
        e.selected = vec![head].into_iter().collect();
        assert!(sound_programs(&e).is_empty());
        e.selected = vec![head, par].into_iter().collect();
        let s = sound_programs(&e);
        assert_eq!((s.len(), s[0].id, s[0].ch), (1, par, 4));
        assert!(s[0].range.contains(s[0].range.value()) && s[0].range.from == 100);
    }

    #[test]
    fn strobe_through_the_shutter_is_not_on_when_closed() {
        let (mut e, head, _) = engine();
        e.selected = vec![head].into_iter().collect();
        e.set_channel(head, 3, 255);
        assert!(!strobe_info(&e).unwrap().strobing());
        e.set_channel(head, 3, 0);
        assert!(!strobe_info(&e).unwrap().strobing(), "closed is not strobing");
        e.set_channel(head, 3, 128);
        assert!(strobe_info(&e).unwrap().strobing());
    }
}
