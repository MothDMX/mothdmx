//! The cue: scenes lined up in 20 slots to play one after another or side by side. Each slot plays one scene with its
//! own speed and options; the cue itself can be saved on one of 96 "saved cue" buttons and brought back with a click.

use super::super::assets::{self as pics, Art};
use super::super::control;
use super::super::live::{self, T};
use super::super::manage;
use super::super::modern as m;
use super::super::ribbon;
use super::*;
use mothdmx_core::sequence::CUE_SLOTS;

/// The options a slot has besides "Loop" (shown in its "Options" menu): the flag, its name and what it does.
const OPTIONS: [(u8, &str, &str); 7] = [
    (flags::REVERSE, "Play backwards", "The steps play from the last one to the first."),
    (flags::RANDOM, "Shuffle the steps", "Each next step is picked at random."),
    (flags::DISABLE_FADES, "No fades", "Every step switches straight to its look, without fading."),
    (flags::REACT_TO_SOUND, "Step to the beat", "Goes on one step on every beat (the music it hears, or your taps) instead of after each step's time."),
    (flags::REACT_TO_TAP, "Wait for \"Next step\"", "It doesn't go on by itself: every press of \"Next step\" moves it on one step."),
    (flags::RELEASE_ALL, "Stop the other slots when it starts", "Starting this slot stops every other slot that is playing."),
    (flags::RESTORE, "Restore when stopped", "Kept with the cue for cues made elsewhere; it doesn't change how it plays yet."),
];

/// Short words for the options that are on, for the slot's second line.
fn option_words(opts: mothdmx_core::sequence::PlaybackOptions) -> String {
    let words = [
        (flags::REVERSE, "backwards"),
        (flags::RANDOM, "shuffled"),
        (flags::DISABLE_FADES, "no fades"),
        (flags::REACT_TO_SOUND, "to the beat"),
        (flags::REACT_TO_TAP, "waits for Next step"),
        (flags::RELEASE_ALL, "stops the others"),
        (flags::RESTORE, "restores"),
    ];
    words.iter().filter(|(f, _)| opts.has(*f)).map(|(_, w)| *w).collect::<Vec<_>>().join(", ")
}

/// Speed value (0..255, 128 = normal) as a percentage.
fn speed_pct(v: u8) -> String {
    format!("{}%", (speed_factor(v) * 100.0).round() as i32)
}

/// What the window does this frame after drawing (the engine is locked while drawing).
#[derive(Default)]
struct After {
    new_name: Option<String>,
    switch_to: Option<usize>,
}

pub(super) fn cue(app: &mut App, ctx: &egui::Context) {
    let mut st = app.w.cue;
    if !st.open {
        return;
    }
    let cue_pic = app.assets.art(ctx, Art::RibbonCue);
    let go_pic = app.assets.art(ctx, Art::RibbonGo);
    let mut e = app.rt.engine.lock().unwrap();
    let assets = &mut app.assets;
    let mut after = After::default();
    super::w::tool_window_resizable(
        ctx,
        "cue",
        "Cue",
        &mut st,
        vec2(1100.0, 660.0),
        vec2(520.0, 380.0),
        vec2(0.0, 0.0),
        |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(clock_now()).font(m::font(12.0)).color(muted())).on_hover_text("The time now (UTC)");
            });
        },
        |ui| {
            let body = ui.max_rect();
            ui.painter().rect_filled(body, egui::CornerRadius { nw: 0, ne: 0, sw: 9, se: 9 }, page());
            let inner = body.shrink2(vec2(14.0, 12.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            header(&mut ui, &mut e, &cue_pic, &mut after);
            let wide = ui.available_width() >= 860.0;
            if wide {
                let side_w = 300.0;
                let h = ui.available_height();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - side_w - 12.0);
                        ui.set_height(h);
                        slots(ui, &mut e, assets, ctx, h);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(side_w);
                        egui::ScrollArea::vertical().id_salt("cue-side").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
                            side(ui, &mut e, &go_pic);
                        });
                    });
                });
            } else {
                egui::ScrollArea::vertical().id_salt("cue-narrow").auto_shrink([false, false]).show(&mut ui, |ui| {
                    slots(ui, &mut e, assets, ctx, f32::INFINITY);
                    ui.add_space(8.0);
                    side(ui, &mut e, &go_pic);
                });
            }
        },
    );
    if let Some(n) = after.new_name {
        e.show.cue.name = n;
    }
    if let Some(i) = after.switch_to {
        e.load_cuelist(i);
        e.active_cuelist = None;
    }
    if e.playbacks.iter().any(|p| p.running) {
        ctx.request_repaint();
    }
    app.w.cue = st;
}

/// The picture, the cue's name, switching to a saved cue, and what is playing.
fn header(ui: &mut Ui, e: &mut Engine, pic: &egui::TextureHandle, after: &mut After) {
    let cue_name = e.show.cue.name.clone();
    let stored: Vec<(usize, String)> =
        e.show.cuelists.iter().enumerate().filter_map(|(i, c)| c.as_ref().map(|c| (i, c.name.clone()))).collect();
    let filled = e.show.cue.slots.iter().filter(|s| s.sequence.is_some()).count();
    let playing = e.playbacks.iter().filter(|p| p.running).count();
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
        pics::paint_fit(ui.painter(), r, pic);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            ui.horizontal(|ui| {
                let mut nm = cue_name.clone();
                let r = ui
                    .add(egui::TextEdit::singleline(&mut nm).hint_text("Name of this cue").font(bold(15.0)).desired_width(220.0))
                    .on_hover_text("The cue's name (it is saved with it on a saved-cue button)");
                if r.changed() {
                    after.new_name = Some(nm);
                }
                let sw = drop_pill(ui, "Switch to a saved cue", 0.0)
                    .on_hover_text("Bring back a cue you saved on one of the buttons on the right (it doesn't start)");
                let pop = ui.make_persistent_id("cue-switch-pop");
                if sw.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(pop));
                }
                egui::popup::popup_below_widget(ui, pop, &sw, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                    ui.set_min_width(240.0);
                    ribbon::menu_style(ui);
                    if stored.is_empty() {
                        ui.set_max_width(280.0);
                        m::hint(ui, "No saved cues yet. Right-click a button under \"Saved cues\" and choose \"Save the cue here\".");
                    }
                    for (i, n) in &stored {
                        if ribbon::item(ui, n).clicked() {
                            after.switch_to = Some(*i);
                            ui.memory_mut(|m| m.close_popup());
                        }
                    }
                });
            });
            let what = match (filled, playing) {
                (0, _) => "No scenes in the cue yet.".to_string(),
                (n, 0) => format!("{n} of {CUE_SLOTS} slots have a scene. Press ▶ on a slot to play it."),
                (n, p) => format!("{n} of {CUE_SLOTS} slots have a scene, {p} playing. When two set the same light, the one started last wins."),
            };
            m::hint(ui, &what);
        });
    });
    if filled == 0 {
        m::card(ui, true, |ui| {
            ui.label(egui::RichText::new("How to fill the cue").font(bold(13.5)).color(ink()));
            m::hint(
                ui,
                "Click \"Choose a scene…\" in a slot and pick one of your scenes, or in Fixture control → Save this look press \"Put in cue\". \
                 Then press ▶ to play it. Each slot has its own speed and options.",
            );
        });
    }
}

const ROW_H: f32 = 58.0;
const ROW_H_2: f32 = 96.0;

/// The 20 slots, one row each, in a scroll area `h` high.
fn slots(ui: &mut Ui, e: &mut Engine, assets: &mut pics::Assets, ctx: &egui::Context, h: f32) {
    let names: Vec<String> = e.show.sequences.iter().map(|q| q.name.clone()).collect();
    egui::ScrollArea::vertical().id_salt("cue-slots").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for i in 0..CUE_SLOTS.min(e.show.cue.slots.len()) {
            slot_row(ui, e, i, &names, assets, ctx);
        }
    });
}

/// One slot: number, play / stop, a picture of its scene, the scene (click to choose another), its speed, Loop and
/// its other options. Two lines when narrow.
fn slot_row(ui: &mut Ui, e: &mut Engine, i: usize, names: &[String], assets: &mut pics::Assets, ctx: &egui::Context) {
    let w = ui.available_width();
    let one_line = w >= 640.0;
    let running = e.playbacks.get(i).is_some_and(|p| p.running);
    let seq = e.show.cue.slots[i].sequence;
    // narrow: the controls go on a second line, only for a slot with a scene
    let tall = !one_line && (seq.is_some() || running);
    let (r, row) = ui.allocate_exact_size(vec2(w, if tall { ROW_H_2 } else { ROW_H }), Sense::click());
    let now = e.slot_scene(i);
    let p = ui.painter();
    let (fill, stroke) = if running {
        (accent_soft(), Stroke::new(2.0_f32, m::ACCENT))
    } else if row.hovered() {
        (bg(), Stroke::new(1.0_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    let top = Rect::from_min_size(r.min, vec2(w, ROW_H));
    let cy = top.center().y;
    // number
    let badge = pos2(r.left() + 20.0, cy);
    p.circle_filled(badge, 11.0, if running { m::ACCENT } else { track() });
    p.text(badge, Align2::CENTER_CENTER, format!("{}", i + 1), bold(11.5), if running { Color32::WHITE } else { ink() });
    // play / stop
    let mut x = r.left() + 40.0;
    let pr = Rect::from_min_size(pos2(x, cy - 17.0), vec2(34.0, 34.0));
    let mut pu = ui.new_child(egui::UiBuilder::new().max_rect(pr));
    let tip = if running { "Stop this slot" } else if now.is_some() { "Play this slot" } else { "Choose a scene first" };
    if live::tbutton(&mut pu, if running { T::Stop } else { T::Play }, running, running || now.is_some()).on_hover_text(tip).clicked() {
        e.toggle_slot(i);
    }
    x += 44.0;
    // the look of the step playing (or the first step)
    let stage = Rect::from_min_size(pos2(x, cy - 19.0), vec2(76.0, 38.0));
    let shown = if running { now } else { seq };
    match shown.and_then(|q| e.show.sequences.get(q)) {
        Some(sq) => {
            let k = if running { e.playbacks[i].step } else { 0 };
            let look = sq.steps.get(k).or(sq.steps.first()).map(|st| control::look_of(e, st, assets, ctx)).unwrap_or((Vec::new(), 0));
            control::paint_lights(ui.painter(), stage, &look);
        }
        None => {
            let pts = control::rounded_path(stage, 7.0);
            ui.painter().add(egui::Shape::dashed_line(&pts, Stroke::new(1.0_f32, pill_border()), 4.0, 3.0));
            ui.painter().text(stage.center(), Align2::CENTER_CENTER, "empty", m::font(11.0), faint());
        }
    }
    x += 86.0;
    // where the controls on the right start (on the first line, or the second one when narrow)
    let ctl_w = 160.0 + 8.0 + 58.0 + 8.0 + 100.0;
    let name_right = if one_line { r.right() - ctl_w - 12.0 } else { r.right() - 12.0 };
    let name_r = Rect::from_min_max(pos2(x, top.top() + 8.0), pos2(name_right.max(x + 60.0), top.bottom() - 8.0));
    let name_resp = scene_chooser(ui, e, i, name_r, names, running);
    // speed, loop, options
    let ctl = if one_line {
        Rect::from_min_max(pos2(r.right() - ctl_w - 10.0, cy - 14.0), pos2(r.right() - 10.0, cy + 14.0))
    } else {
        Rect::from_min_max(pos2(r.left() + 40.0, r.bottom() - 38.0), pos2(r.right() - 10.0, r.bottom() - 10.0))
    };
    // an empty slot shows its controls only while the pointer is on it (or its options are open)
    let show = seq.is_some() || running || (one_line && (ui.rect_contains_pointer(r) || ui.memory(|m| m.is_popup_open(Id::new(("cue-slot-opts", i))))));
    if !show {
        return;
    }
    let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(ctl).layout(egui::Layout::right_to_left(egui::Align::Center)));
    cu.spacing_mut().item_spacing = vec2(8.0, 0.0);
    options_pill(&mut cu, e, i);
    let opts = e.show.cue.slots[i].options;
    let lp = opts.has(flags::LOOP);
    // a scene set to play once, a number of times or for a time decides that itself
    let own = now.or(seq).and_then(|q| e.show.sequences.get(q)).map(|q| q.repeat).filter(|r| *r != mothdmx_core::sequence::Repeat::Forever);
    let tip = match (own, lp) {
        (Some(r), _) => format!("This scene says how often it plays itself ({}), so Loop doesn't change it. Loop counts for scenes that play forever.", r.describe().to_lowercase()),
        (None, true) => "Loops: it starts again after the last step. Click to play it through once.".to_string(),
        (None, false) => "Plays through once. Click to make it start again after the last step.".to_string(),
    };
    if m::pill_sized(&mut cu, "Loop", lp, 58.0).on_hover_text(tip).clicked()
    {
        e.show.cue.slots[i].options.toggle(flags::LOOP);
    }
    let sp = e.show.cue.slots[i].speed;
    let fw = cu.available_width().min(160.0);
    cu.allocate_ui_with_layout(vec2(fw, 28.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        let out = m::fader(ui, ("cue-speed", i), "Speed", sp, &speed_pct(sp), m::ACCENT, sp != 128, true);
        if let Some(v) = out.set {
            e.show.cue.slots[i].speed = v;
        }
        if out.release {
            e.show.cue.slots[i].speed = 128;
        }
    })
    .response
    .on_hover_text("How fast this slot plays (100% = the scene's own times). Click the orange dot to go back to 100%.");
    // right-click anywhere on the row: the scene's menu
    if let Some(q) = seq {
        row.union(name_resp).context_menu(|ui| slot_menu(ui, e, i, q));
    }
}

/// Right-click on a slot: the scene's own menu, and taking it out of the slot.
fn slot_menu(ui: &mut Ui, e: &mut Engine, i: usize, q: usize) {
    manage::scene_menu(ui, e, q);
    ui.separator();
    if ui.button("Take it out of this slot").clicked() {
        e.stop_slot(i);
        e.show.cue.slots[i].sequence = None;
        ui.close_menu();
    }
}

/// The slot's scene: its name and a line saying how it plays; click to pick another scene (or none).
fn scene_chooser(ui: &mut Ui, e: &mut Engine, i: usize, r: Rect, names: &[String], running: bool) -> egui::Response {
    let seq = e.show.cue.slots[i].sequence;
    let now = e.slot_scene(i);
    let id = Id::new(("cue-slot-name", i));
    let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(r.expand2(vec2(4.0, 2.0)), 6.0, accent_soft());
    }
    let (name, name_col) = match seq.and_then(|q| names.get(q)) {
        Some(n) => (n.clone(), ink()),
        None => ("Choose a scene…".to_string(), accent_dark()),
    };
    let g = m::clipped(ui, &name, bold(13.0), name_col, r.width() - 18.0);
    let gw = g.size().x;
    p.galley(pos2(r.left(), r.top() + 2.0), g, name_col);
    icons::chevron(p, Rect::from_center_size(pos2(r.left() + gw + 10.0, r.top() + 10.0), vec2(10.0, 10.0)), Dir::Down, 1.3, muted());
    // second line: how far it is, or what it is
    let sub = match now.and_then(|q| e.show.sequences.get(q)) {
        Some(sq) if running => {
            let pb = &e.playbacks[i];
            let mut t = format!("step {} of {}", pb.step + 1, sq.steps.len());
            if pb.loops > 0 {
                t += &format!(" · played {}×", pb.loops);
            }
            if now != seq {
                t += &format!(" · playing \"{}\" for now", sq.name);
            }
            t
        }
        Some(sq) => {
            let n = sq.steps.len();
            format!("{n} step{} · {:.1} s", if n == 1 { "" } else { "s" }, mothdmx_core::timeline::scene_ms(sq) as f32 / 1000.0)
        }
        None if i + 1 == CUE_SLOTS => "\"Try it\" in Save this look plays here".to_string(),
        None => "click to put a scene here".to_string(),
    };
    let words = option_words(e.show.cue.slots[i].options);
    let sub = if words.is_empty() || seq.is_none() { sub } else { format!("{sub} · {words}") };
    let g = m::clipped(ui, &sub, m::font(11.5), muted(), r.width());
    p.galley(pos2(r.left(), r.bottom() - g.size().y - 1.0), g, muted());
    if running {
        let t = e.step_progress(i);
        let bar = Rect::from_min_max(pos2(r.left(), r.bottom() + 3.0), pos2(r.right(), r.bottom() + 5.0));
        p.rect_filled(bar, 1.0, track());
        p.rect_filled(Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * t, bar.bottom())), 1.0, m::ACCENT);
    }
    let pop = id.with("pop");
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(pop));
    }
    egui::popup::popup_below_widget(ui, pop, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_min_width(260.0);
        ribbon::menu_style(ui);
        ui.label(egui::RichText::new(format!("Scene for slot {}", i + 1)).font(bold(12.5)).color(muted()));
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            if ribbon::check(ui, seq.is_none(), "Nothing (an empty slot)").clicked() {
                e.stop_slot(i);
                e.show.cue.slots[i].sequence = None;
                ui.memory_mut(|m| m.close_popup());
            }
            if names.is_empty() {
                ui.set_max_width(280.0);
                m::hint(ui, "No scenes yet. Make one in Fixture control → Save this look.");
            }
            for (k, n) in names.iter().enumerate() {
                if ribbon::check(ui, seq == Some(k), n).clicked() {
                    e.stop_slot(i);
                    e.show.cue.slots[i].sequence = Some(k);
                    ui.memory_mut(|m| m.close_popup());
                }
            }
        });
    });
    resp.on_hover_text(if seq.is_some() { "Click to choose another scene for this slot. Right-click: the scene's menu" } else { "Click to choose the scene this slot plays" })
}

/// "Options" with how many are on; opens switches for each of them.
fn options_pill(ui: &mut Ui, e: &mut Engine, i: usize) {
    let opts = e.show.cue.slots[i].options;
    let on = OPTIONS.iter().filter(|(f, _, _)| opts.has(*f)).count();
    let text = if on > 0 { format!("Options ({on})") } else { "Options".to_string() };
    let r = drop_pill(ui, &text, 100.0).on_hover_text("Backwards, shuffled, no fades, to the beat…");
    if on > 0 {
        ui.painter().circle_filled(r.rect.right_top() + vec2(-6.0, 6.0), 3.5, m::ACCENT);
    }
    let pop = Id::new(("cue-slot-opts", i));
    if r.clicked() {
        ui.memory_mut(|m| m.toggle_popup(pop));
    }
    egui::popup::popup_below_widget(ui, pop, &r, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_width(320.0);
        ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
        ui.label(egui::RichText::new(format!("How slot {} plays", i + 1)).font(bold(12.5)).color(muted()));
        for (f, name, tip) in OPTIONS {
            let on = e.show.cue.slots[i].options.has(f);
            if m::switch(ui, on, name, true).clicked() {
                e.show.cue.slots[i].options.toggle(f);
            }
            ui.add(egui::Label::new(egui::RichText::new(tip).size(11.0).color(muted())).wrap());
            ui.add_space(4.0);
        }
    });
}

/// A pill that opens a menu: the text and a small arrow pointing down.
fn drop_pill(ui: &mut Ui, text: &str, min_w: f32) -> egui::Response {
    let r = m::pill_sized(ui, &format!("{text}      "), false, min_w);
    let c = pos2(r.rect.right() - 16.0, r.rect.center().y);
    icons::chevron(ui.painter(), Rect::from_center_size(c, vec2(10.0, 10.0)), Dir::Down, 1.4, muted());
    r
}

/// Everything for the whole cue: speed of every scene, tap, next step, stop and let go, and the saved cues.
fn side(ui: &mut Ui, e: &mut Engine, go_pic: &egui::TextureHandle) {
    m::card(ui, true, |ui| {
        ui.label(egui::RichText::new("All slots").font(bold(15.0)).color(ink()));
        let out = m::fader(ui, "cue-master-speed", "Speed of every scene", e.master_speed, &speed_pct(e.master_speed), m::ACCENT, e.master_speed != 128, true);
        if let Some(v) = out.set {
            e.master_speed = v;
        }
        if out.release {
            e.master_speed = 128;
        }
        // "Next step": a big picture button
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
        let p = ui.painter();
        let (fill, stroke) = if resp.is_pointer_button_down_on() {
            (accent_press(), Stroke::new(1.5_f32, m::ACCENT))
        } else if resp.hovered() {
            (accent_soft(), Stroke::new(1.5_f32, m::ACCENT))
        } else {
            (bg(), Stroke::new(1.0_f32, pill_border()))
        };
        p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
        pics::paint_fit(p, Rect::from_min_size(r.min + vec2(8.0, 6.0), vec2(40.0, 40.0)), go_pic);
        p.text(pos2(r.left() + 58.0, r.top() + 17.0), Align2::LEFT_CENTER, "Next step", bold(13.5), ink());
        p.text(pos2(r.left() + 58.0, r.top() + 36.0), Align2::LEFT_CENTER, "every playing scene moves on", m::font(11.5), muted());
        if resp
            .on_hover_text("Every scene that is playing goes on to its next step now (use it with \"Wait for Next step\")")
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            e.manual_trigger();
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if m::pill(ui, "Tap to the beat", false).on_hover_text("Tap 3 times or more: the speed of every scene follows your taps (a 1 s step lasts one beat)").clicked() {
                e.tap();
            }
            let off = e.master_speed == 128 && e.show.cue.slots.iter().all(|s| s.speed == 128);
            if m::pill_on(ui, "Reset speeds", false, 0.0, !off).on_hover_text("Every slot and the speed of every scene back to 100%").clicked() {
                e.master_speed = 128;
                for sl in e.show.cue.slots.iter_mut() {
                    sl.speed = 128;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let busy = e.playbacks.iter().any(|p| p.running) || !e.programmer.is_empty() || !e.fx.is_empty();
            if m::action_on(ui, "■  Stop all & let go", false, busy)
                .on_hover_text("Stops every slot and lets go of everything you set on the lights (and their live effects)")
                .clicked()
            {
                e.stop_all();
                e.release_all();
            }
            let buttons = e.buttons.iter().any(|b| b.active);
            if m::action_on(ui, "Let go of buttons", false, buttons).on_hover_text("Turns every override button off").clicked() {
                e.disable_all_buttons();
            }
        });
    });
    ui.add_space(8.0);
    saved_cues(ui, e);
}

/// 6 pages of 16 buttons, each holding a whole cue: click to start it (again to stop), right-click to save, load or
/// clear.
fn saved_cues(ui: &mut Ui, e: &mut Engine) {
    if e.show.cuelists.len() < 96 {
        e.show.cuelists.resize(96, None);
    }
    m::card(ui, true, |ui| {
        ui.label(egui::RichText::new("Saved cues").font(bold(15.0)).color(ink()));
        m::hint(ui, "Click one to start its whole cue, again to stop it. Right-click a button to save this cue on it.");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for pg in 0..6 {
                let on = e.active_cuelist.is_some_and(|a| a / 16 == pg);
                let r = m::pill_sized(ui, &format!("{}", pg + 1), e.cuelist_page == pg, 34.0).on_hover_text(format!("Page {}", pg + 1));
                if on {
                    ui.painter().circle_filled(r.rect.right_top() + vec2(-5.0, 5.0), 3.5, m::ACCENT);
                }
                if r.clicked() {
                    e.cuelist_page = pg;
                }
            }
        });
        let gap = 6.0;
        let cw = ((ui.available_width() - gap) / 2.0).floor();
        egui::Grid::new("cue-saved").spacing(vec2(gap, gap)).show(ui, |ui| {
            for k in 0..16 {
                let idx = e.cuelist_page * 16 + k;
                saved_tile(ui, e, idx, cw);
                if k % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    });
}

fn saved_tile(ui: &mut Ui, e: &mut Engine, idx: usize, w: f32) {
    let label = e.show.cuelists[idx].as_ref().map(|c| c.name.clone());
    let active = e.active_cuelist == Some(idx);
    let (r, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
    let p = ui.painter();
    let (fill, stroke, fg) = if active {
        (m::ACCENT, Stroke::new(1.0_f32, m::ACCENT), Color32::WHITE)
    } else if resp.hovered() {
        (accent_soft(), Stroke::new(1.0_f32, m::ACCENT), ink())
    } else if label.is_some() {
        (bg(), Stroke::new(1.0_f32, pill_border()), ink())
    } else {
        (page(), Stroke::new(1.0_f32, card_border()), faint())
    };
    p.rect(r, 8.0, fill, stroke, StrokeKind::Inside);
    let text = label.clone().unwrap_or_else(|| format!("{}", idx % 16 + 1));
    let g = m::clipped(ui, &text, if label.is_some() { bold(12.0) } else { m::font(11.5) }, fg, r.width() - 14.0);
    ui.painter().galley(r.center() - g.size() / 2.0, g, fg);
    let tip = match (&label, active) {
        (Some(_), true) => "Playing: click to stop it. Right-click to save, load or clear.",
        (Some(_), false) => "Click to start this cue. Right-click to save, load or clear.",
        (None, _) => "Empty: right-click and choose \"Save the cue here\".",
    };
    let resp = resp.on_hover_text(tip);
    if resp.clicked() {
        e.toggle_cuelist(idx);
    }
    resp.context_menu(|ui| {
        if ui.button("Save the cue here").on_hover_text("Keeps a copy of the cue as it is now on this button").clicked() {
            e.store_cuelist(idx);
            ui.close_menu();
        }
        if e.show.cuelists[idx].is_some() {
            if ui.button("Load into the cue (don't start)").clicked() {
                e.load_cuelist(idx);
                e.active_cuelist = None;
                ui.close_menu();
            }
            if ui.add(egui::Button::new(egui::RichText::new("Clear").color(RED))).clicked() {
                e.show.cuelists[idx] = None;
                if e.active_cuelist == Some(idx) {
                    e.active_cuelist = None;
                }
                ui.close_menu();
            }
        }
    });
}

/// The time now (UTC), hours:minutes:seconds.
fn clock_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("{:02}:{:02}:{:02}", (secs / 3600) % 24, (secs / 60) % 60, secs % 60)
}
