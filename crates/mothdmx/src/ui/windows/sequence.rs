//! Create sequence: a scene's steps, how long each one fades and holds, and how they are recorded; plus the dialogs to
//! open a saved scene or save this one under a name (also used by "Save this look" in Fixture control).

use super::super::assets::{self as pics, Art};
use super::super::control;
use super::super::live;
use super::super::manage;
use super::super::modern as m;
use super::*;

/// What the window was asked to do this frame (done after drawing).
#[derive(Default)]
struct After {
    status: Option<(String, bool)>,
}

pub(super) fn sequence(app: &mut App, ctx: &egui::Context) {
    let mut st = app.w.sequence;
    if st.open {
        let pic = app.assets.art(ctx, Art::SceneSteps);
        let mut e = app.rt.engine.lock().unwrap();
        let s = &mut app.st;
        let assets = &mut app.assets;
        if s.seq.steps.is_empty() {
            s.seq.steps.push(Step::default());
        }
        s.seq_step = s.seq_step.min(s.seq.steps.len() - 1);
        let playing = e.playbacks.iter().any(|p| p.running);
        let mut after = After::default();
        // the last message, shown for a few seconds under the record buttons
        let msg: Option<((String, bool), Instant)> = ctx.data(|d| d.get_temp(Id::new("seq-status")));
        let msg = msg.filter(|m| m.1.elapsed().as_secs_f32() < 6.0).map(|m| m.0);
        w::tool_window_resizable(
            ctx,
            "createseq",
            "Create sequence",
            &mut st,
            vec2(640.0, 660.0),
            vec2(460.0, 360.0),
            vec2(0.0, 0.0),
            |ui| {
                if playing {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let g = ui.painter().layout_no_wrap("Scenes are playing".into(), bold(11.0), Color32::WHITE);
                        let (r, resp) = ui.allocate_exact_size(g.size() + vec2(16.0, 6.0), Sense::hover());
                        ui.painter().rect_filled(r, 9.0, m::CHANGED);
                        ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
                        resp.on_hover_text("Scenes are playing in the cue: the lights show them mixed with the step you are editing. Stop them to see only your step.");
                    });
                }
            },
            |ui| {
                let body = ui.max_rect();
                ui.painter().rect_filled(body, egui::CornerRadius { nw: 0, ne: 0, sw: 9, se: 9 }, page());
                let inner = body.shrink2(vec2(14.0, 12.0));
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
                egui::ScrollArea::vertical().id_salt("seq-body").auto_shrink([false, false]).show(&mut ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    header(ui, &mut e, s, &pic);
                    steps_card(ui, &mut e, s, assets, ctx, &mut after);
                    record_card(ui, &e, s, &mut after, msg.as_ref());
                    timing_card(ui, s);
                    repeat_card(ui, &e, s);
                });
            },
        );
        if let Some(st) = after.status {
            ctx.data_mut(|d| d.insert_temp(Id::new("seq-status"), (st, Instant::now())));
            ctx.request_repaint_after(std::time::Duration::from_secs(6));
        }
        if playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
    app.w.sequence = st;
    dialogs(app, ctx);
}

/// The picture, the scene's name, where we are, and New / Open / Save.
fn header(ui: &mut Ui, e: &mut Engine, s: &mut WindowStates, pic: &egui::TextureHandle) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(84.0, 56.0), Sense::hover());
        pics::paint_fit(ui.painter(), r, pic);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
            ui.add(egui::TextEdit::singleline(&mut s.seq.name).hint_text("Name this scene").font(bold(15.0)).desired_width(ui.available_width().min(300.0)))
                .on_hover_text("The scene's name (\"Save\" asks for one when it has none)");
            let n = s.seq.steps.len();
            let saved = match s.seq_index.and_then(|i| e.show.sequences.get(i)) {
                Some(q) if *q == s.seq => "saved",
                Some(_) => "changes not saved",
                None => "new scene, not saved",
            };
            m::hint(ui, &format!("A scene is a list of looks (steps) that play one after another. {n} step{} · {saved}", if n == 1 { "" } else { "s" }));
        });
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        if m::pill(ui, "New scene", false).on_hover_text("Start a new, empty scene and let go of what is set on the lights").clicked() {
            if unsaved(e, s) {
                // asks first, so nothing is lost
                s.seq_open = Some(None);
            } else {
                s.forget_scene();
                e.release_all();
            }
        }
        if m::pill(ui, "Open…", false).on_hover_text("Edit a scene you saved before").clicked() {
            s.seq_dialog = Some(false);
        }
        if m::pill(ui, "Save", false).on_hover_text("Save the scene (asks for a name the first time)").clicked() {
            if s.seq.name.is_empty() {
                s.seq_dialog = Some(true);
            } else {
                upsert_seq(e, s);
            }
        }
        if m::pill(ui, "Save as…", false).on_hover_text("Save it under a name you type").clicked() {
            s.seq_dialog = Some(true);
        }
    });
}

const TILE: egui::Vec2 = vec2(104.0, 78.0);

/// The steps as pictures (click one to show it on the lights), step arrows and "Play it".
fn steps_card(ui: &mut Ui, e: &mut Engine, s: &mut WindowStates, assets: &mut pics::Assets, ctx: &egui::Context, after: &mut After) {
    m::card(ui, true, |ui| {
        let n = s.seq.steps.len();
        let running_test = e.playbacks.last().map(|p| p.running).unwrap_or(false);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            ui.label(egui::RichText::new("Steps").font(bold(15.0)).color(ink()));
            ui.add_space(6.0);
            if arrow(ui, Dir::Left, s.seq_step > 0).on_hover_text("Previous step (shows it on the lights)").clicked() && s.seq_step > 0 {
                s.seq_step -= 1;
                load_step(e, s);
            }
            ui.label(egui::RichText::new(format!("Step {} of {n}", s.seq_step + 1)).font(m::font(13.0)).color(ink()));
            if arrow(ui, Dir::Right, s.seq_step + 1 < n).on_hover_text("Next step (shows it on the lights)").clicked() && s.seq_step + 1 < n {
                s.seq_step += 1;
                load_step(e, s);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if running_test { "■  Stop" } else { "▶  Play it" };
                let tip = if running_test { "Stop playing the scene" } else { "Save the scene and play it from the start (in cue slot 20)" };
                if m::action_on(ui, label, !running_test, running_test || !s.seq.steps.is_empty()).on_hover_text(tip).clicked() {
                    if running_test {
                        e.stop_slot(19);
                    } else if !s.seq.steps.is_empty() {
                        let idx = upsert_seq(e, s);
                        e.play_in_slot(19, idx);
                        after.status = Some((format!("Playing \"{}\".", s.seq.name), false));
                    }
                }
            });
        });
        let playing_step = running_test.then(|| (e.playbacks[19].step, e.step_progress(19))).filter(|_| s.seq_index.is_some() && e.slot_scene(19) == s.seq_index);
        egui::ScrollArea::horizontal().id_salt("seq-steps").auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                for i in 0..n {
                    let look = control::look_of(e, &s.seq.steps[i], assets, ctx);
                    let (r, resp) = ui.allocate_exact_size(TILE, Sense::click());
                    let play = playing_step.filter(|p| p.0 == i).map(|p| p.1);
                    step_tile(ui.painter(), r, i, &s.seq.steps[i], &look, i == s.seq_step, resp.hovered(), play);
                    let tip = format!("Step {}: fades in over {}, lasts {}. Click to show it on the lights and edit it.", i + 1, secs(s.seq.steps[i].fade_ms), secs(s.seq.steps[i].scene_ms));
                    if resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        s.seq_step = i;
                        load_step(e, s);
                    }
                }
            });
        });
        if playing_step.is_some() {
            ui.ctx().request_repaint();
        }
        let st = &s.seq.steps[s.seq_step];
        if !st.effects.is_empty() {
            let names: Vec<&str> = st.effects.iter().map(|f| f.kind.name()).collect();
            ui.horizontal_wrapped(|ui| {
                let g = ui.painter().layout_no_wrap("Fx".into(), bold(11.0), Color32::WHITE);
                let (r, _) = ui.allocate_exact_size(g.size() + vec2(12.0, 6.0), Sense::hover());
                ui.painter().rect_filled(r, 5.0, Color32::from_rgb(0xC2, 0x1E, 0x8C));
                ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
                m::hint(ui, &format!("Effects in this step: {}", names.join(", ")));
            });
        }
    });
}

/// A small round arrow button.
fn arrow(ui: &mut Ui, dir: Dir, enabled: bool) -> egui::Response {
    let r = m::pill_on(ui, "", false, 34.0, enabled);
    icons::arrow(ui.painter(), Rect::from_center_size(r.rect.center(), vec2(14.0, 14.0)), dir, if enabled { accent_dark() } else { faint() });
    r
}

/// One step: its look on a dark stage, its number, and how long it fades and holds (a ramp, then flat).
#[allow(clippy::too_many_arguments)]
fn step_tile(p: &egui::Painter, r: Rect, i: usize, st: &Step, look: &control::Look, selected: bool, hovered: bool, play: Option<f32>) {
    let (fill, stroke) = if selected {
        (accent_soft(), Stroke::new(2.0_f32, m::ACCENT))
    } else if hovered {
        (bg(), Stroke::new(1.0_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    let stage = Rect::from_min_max(r.min + vec2(6.0, 6.0), pos2(r.right() - 6.0, r.top() + 38.0));
    control::paint_lights(p, stage, look);
    if !st.effects.is_empty() {
        let tag = Rect::from_min_size(stage.left_top() + vec2(3.0, 3.0), vec2(18.0, 12.0));
        p.rect_filled(tag, 3.0, Color32::from_rgb(0xC2, 0x1E, 0x8C));
        p.text(tag.center(), Align2::CENTER_CENTER, "Fx", bold(8.5), Color32::WHITE);
    }
    let y = r.top() + 51.0;
    let badge = pos2(r.left() + 14.0, y);
    p.circle_filled(badge, 9.0, if selected { m::ACCENT } else { track() });
    p.text(badge, Align2::CENTER_CENTER, format!("{}", i + 1), bold(10.5), if selected { Color32::WHITE } else { ink() });
    let t = format!("{} / {}", secs(st.fade_ms), secs(st.scene_ms));
    p.text(pos2(r.right() - 7.0, y), Align2::RIGHT_CENTER, t, m::font(10.5), if selected { ink() } else { muted() });
    // fade ramp, then the hold
    let (x0, x1) = (r.left() + 8.0, r.right() - 8.0);
    let (base, top) = (r.bottom() - 6.0, r.bottom() - 13.0);
    let f = (st.fade_ms as f32 / st.scene_ms.max(1) as f32).min(1.0);
    let xf = x0 + f * (x1 - x0);
    let line = if selected { accent_dark() } else { themed(Color32::from_rgb(0xB4, 0xBE, 0xCA)) };
    p.line(vec![pos2(x0, base), pos2(xf, top), pos2(x1, top)], Stroke::new(1.5_f32, line));
    if let Some(t) = play {
        let xp = x0 + t.clamp(0.0, 1.0) * (x1 - x0);
        let yp = if xp < xf { base + (top - base) * (xp - x0) / (xf - x0).max(0.1) } else { top };
        p.circle(pos2(xp, yp), 3.5, Color32::WHITE, Stroke::new(1.5_f32, accent_dark()));
    }
}

fn secs(ms: u32) -> String {
    let s = ms as f32 / 1000.0;
    if s < 100.0 {
        format!("{s:.1} s")
    } else {
        format!("{s:.0} s")
    }
}

/// Record what is set on the lights into the steps; what goes in.
fn record_card(ui: &mut Ui, e: &Engine, s: &mut WindowStates, after: &mut After, msg: Option<&(String, bool)>) {
    m::card(ui, true, |ui| {
        ui.label(egui::RichText::new("Record").font(bold(15.0)).color(ink()));
        m::hint(ui, "Set up a look on the lights (Fixture control: colour, brightness, position…), then record it.");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if m::action(ui, "+  Add as new step", true).on_hover_text("Record what is set now as a new step after this one").clicked() {
                capture_step(e, s, true);
                after.status = Some((format!("Recorded step {} of {}.", s.seq_step + 1, s.seq.steps.len()), false));
            }
            if m::action(ui, "Update this step", false).on_hover_text("Replace this step with what is set now").clicked() {
                capture_step(e, s, false);
                after.status = Some((format!("Step {} updated.", s.seq_step + 1), false));
            }
            if m::action(ui, "Insert empty step", false).on_hover_text("Put an empty step before this one").clicked() {
                s.seq.steps.insert(s.seq_step, Step::default());
            }
            let many = s.seq.steps.len() > 1;
            if m::action_on(ui, "Delete this step", false, many).on_hover_text("Take this step out of the scene").clicked() && many {
                s.seq.steps.remove(s.seq_step);
                s.seq_step = s.seq_step.min(s.seq.steps.len() - 1);
            }
        });
        if let Some((t, warn)) = msg {
            ui.label(egui::RichText::new(t).font(m::font(12.0)).color(themed(if *warn { RED } else { TEAL })));
        }
        m::sub_heading(ui, "What goes into a step");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if m::pill(ui, "Only what I changed", s.seq_transparent)
                .on_hover_text("Only the channels you set go in, so other scenes can still control the rest of the lights")
                .clicked()
            {
                s.seq_transparent = true;
            }
            if m::pill(ui, "Every channel of the selected lights", !s.seq_transparent)
                .on_hover_text("Every channel of the selected lights goes in, also the ones you didn't touch: the scene sets the whole look")
                .clicked()
            {
                s.seq_transparent = false;
            }
        });
    });
}

/// Fade and hold times of the step (or of every step), and keeping the fade as long as the step.
fn timing_card(ui: &mut Ui, s: &mut WindowStates) {
    m::card(ui, true, |ui| {
        ui.label(egui::RichText::new("Timing").font(bold(15.0)).color(ink()));
        let (fade, hold) = {
            let st = &s.seq.steps[s.seq_step];
            (st.fade_ms, st.scene_ms)
        };
        let label = |ui: &mut Ui, t: &str| {
            ui.add_sized(vec2(64.0, 28.0), egui::Label::new(egui::RichText::new(t).font(m::font(12.5)).color(muted())));
        };
        let every = |all: bool| if all { "every step" } else { "this step" };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            label(ui, "Fade in");
            if m::pill_sized(ui, "−", false, 30.0).on_hover_text(format!("0.1 s shorter ({})", every(s.seq_global_fade))).clicked() {
                adjust_time(s, 2, -100);
            }
            let mut v = fade as f64 / 1000.0;
            let r = ui
                .add(egui::DragValue::new(&mut v).speed(0.05).range(0.0..=600.0).suffix(" s").fixed_decimals(1))
                .on_hover_text("How long the lights take to fade into this step. Drag, or click and type.");
            if r.changed() {
                set_time(s, 2, (v * 1000.0).round() as i64);
            }
            if m::pill_sized(ui, "+", false, 30.0).on_hover_text(format!("0.1 s longer ({})", every(s.seq_global_fade))).clicked() {
                adjust_time(s, 2, 100);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            label(ui, "Hold for");
            if m::pill_sized(ui, "−1 s", false, 44.0).on_hover_text(format!("1 s shorter ({})", every(s.seq_global_scene))).clicked() {
                adjust_time(s, 1, -100);
            }
            if m::pill_sized(ui, "−", false, 30.0).on_hover_text(format!("0.1 s shorter ({})", every(s.seq_global_scene))).clicked() {
                adjust_time(s, 0, -100);
            }
            let mut v = hold as f64 / 1000.0;
            let r = ui
                .add(egui::DragValue::new(&mut v).speed(0.05).range(0.01..=3600.0).suffix(" s").fixed_decimals(1))
                .on_hover_text("How long this step lasts before the next one (the fade is part of it). Drag, or click and type.");
            if r.changed() {
                set_time(s, 0, (v * 1000.0).round() as i64);
            }
            if m::pill_sized(ui, "+", false, 30.0).on_hover_text(format!("0.1 s longer ({})", every(s.seq_global_scene))).clicked() {
                adjust_time(s, 0, 100);
            }
            if m::pill_sized(ui, "+1 s", false, 44.0).on_hover_text(format!("1 s longer ({})", every(s.seq_global_scene))).clicked() {
                adjust_time(s, 1, 100);
            }
        });
        if m::switch(ui, s.seq_global_fade, "Change the fade of every step together", true)
            .on_hover_text("The fade buttons add or take the same time on every step of the scene")
            .clicked()
        {
            s.seq_global_fade = !s.seq_global_fade;
        }
        if m::switch(ui, s.seq_global_scene, "Change the hold of every step together", true)
            .on_hover_text("The hold buttons add or take the same time on every step of the scene")
            .clicked()
        {
            s.seq_global_scene = !s.seq_global_scene;
        }
        if m::switch(ui, s.seq_sync, "Fade for the whole step", true)
            .on_hover_text("When a time changes, the fade becomes as long as the step: the lights never stand still")
            .clicked()
        {
            s.seq_sync = !s.seq_sync;
        }
    });
}

/// How often the scene plays, and what plays after it.
fn repeat_card(ui: &mut Ui, e: &Engine, s: &mut WindowStates) {
    m::card(ui, true, |ui| {
        ui.label(egui::RichText::new("When it plays").font(bold(15.0)).color(ink()));
        let others: Vec<(usize, String)> = e
            .show
            .sequences
            .iter()
            .enumerate()
            .filter(|(q, x)| Some(*q) != s.seq_index && !control::is_button_scene(&x.name))
            .map(|(q, x)| (q, x.name.clone()))
            .collect();
        super::super::repeat::rows(ui, "seq-repeat", &mut s.seq.repeat, &mut s.seq.then, &others, "scene");
    });
}

/// Change a time by `delta` ms: `which` 0 = hold, 1 = hold by ten times as much, 2 = fade. On every step when the
/// matching "every step together" switch is on; "fade for the whole step" then sets the fade to the hold.
fn adjust_time(s: &mut WindowStates, which: usize, delta: i32) {
    let steps: Vec<usize> = if (which == 2 && s.seq_global_fade) || (which != 2 && s.seq_global_scene) {
        (0..s.seq.steps.len()).collect()
    } else {
        vec![s.seq_step]
    };
    for i in steps {
        let st = &mut s.seq.steps[i];
        let d = if which == 1 { delta * 10 } else { delta };
        if which == 2 {
            st.fade_ms = (st.fade_ms as i32 + d).max(0) as u32;
        } else {
            st.scene_ms = (st.scene_ms as i32 + d).max(10) as u32;
        }
        if s.seq_sync {
            st.fade_ms = st.scene_ms;
        }
    }
}

/// A time typed or dragged to `ms`: the step being edited gets it, the others (when changed together) move by as much.
fn set_time(s: &mut WindowStates, which: usize, ms: i64) {
    let st = &s.seq.steps[s.seq_step];
    let now = if which == 2 { st.fade_ms } else { st.scene_ms } as i64;
    let delta = (ms - now).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    if delta != 0 {
        adjust_time(s, if which == 2 { 2 } else { 0 }, delta);
    }
}

/// Open a saved scene (a picture of each), or save this one under a name.
fn dialogs(app: &mut App, ctx: &egui::Context) {
    let opened_id = Id::new("seq-dialog-opened");
    let Some(save) = app.st.seq_dialog else {
        ctx.data_mut(|d| d.remove::<(bool, u64)>(opened_id));
        return;
    };
    // the click that opened the dialog must not count as a click outside it
    let pass = ctx.cumulative_pass_nr();
    let opened = match ctx.data(|d| d.get_temp::<(bool, u64)>(opened_id)) {
        Some((kind, at)) if kind == save => at,
        _ => {
            ctx.data_mut(|d| d.insert_temp(opened_id, (save, pass)));
            pass
        }
    };
    let fresh = pass <= opened + 1;
    let mut e = app.rt.engine.lock().unwrap();
    let s = &mut app.st;
    let mut close = false;
    if save {
        let resp = egui::Modal::new(Id::new("seq-save-dialog")).frame(w::window_frame().inner_margin(egui::Margin::same(18))).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
            ui.label(egui::RichText::new("Save scene").font(bold(16.0)).color(ink()));
            m::hint(ui, "Give the scene a name you'll recognise on the Live screen, like \"Blue wash\" or \"Chorus chase\".");
            let r = ui.add(egui::TextEdit::singleline(&mut s.seq.name).hint_text("Scene name").desired_width(f32::INFINITY));
            if !r.has_focus() && s.seq.name.is_empty() {
                r.request_focus();
            }
            let ok = !s.seq.name.trim().is_empty();
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                if m::action_on(ui, "Save", true, ok).clicked() || (enter && ok) {
                    upsert_seq(&mut e, s);
                    close = true;
                }
                if m::action(ui, "Cancel", false).clicked() {
                    close = true;
                }
            });
        });
        if resp.should_close() && !fresh {
            close = true;
        }
    } else {
        let resp = egui::Modal::new(Id::new("seq-open-dialog")).frame(w::window_frame().inner_margin(egui::Margin::same(18))).show(ctx, |ui| {
            let wide = (ctx.screen_rect().width() - 80.0).clamp(340.0, 700.0);
            ui.set_width(wide);
            ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
            ui.label(egui::RichText::new("Open a scene").font(bold(16.0)).color(ink()));
            m::hint(ui, "Click a scene to edit its steps. Right-click: play, rename, duplicate, delete…");
            let n = e.show.sequences.len();
            if n == 0 {
                m::hint(ui, "No scenes saved yet. Record a step and press \"Save\" first.");
            }
            let max_h = (ctx.screen_rect().height() - 220.0).clamp(160.0, 460.0);
            egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                    for i in 0..n {
                        let Some(seq) = e.show.sequences.get(i) else { break };
                        let look = seq.steps.first().map(|st| control::look_of(&e, st, &mut app.assets, ctx)).unwrap_or((Vec::new(), 0));
                        let k = seq.steps.len();
                        let sub = format!("{k} step{} · {:.1} s", if k == 1 { "" } else { "s" }, mothdmx_core::timeline::scene_ms(seq) as f32 / 1000.0);
                        let name = seq.name.clone();
                        let editing = s.seq_index == Some(i);
                        let card = live::scene_card(ui, &name, &look, &sub, editing, None).on_hover_text("Click to edit it. Right-click for more.");
                        card.context_menu(|ui| manage::scene_menu(ui, &mut e, i));
                        if card.clicked() && i < e.show.sequences.len() {
                            s.seq_open = Some(Some(i));
                            close = true;
                        }
                    }
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if m::action(ui, "Cancel", false).clicked() {
                    close = true;
                }
            });
        });
        if resp.should_close() && !fresh {
            close = true;
        }
    }
    if close {
        s.seq_dialog = None;
    }
}
