//! Live: run the show from one screen, for people who aren't lighting pros. The shows (timelines) to play, the scenes
//! to tap on and off, the override buttons on top, and the master (brightness, speed, blackout, stop everything).
//! When something isn't made yet, the steps to get there come first, each one a click away.

use super::control::{self, Look};
use super::modern as m;
use super::overrides;
use super::shows;
use super::theme::*;
use super::{App, MainView};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use mothdmx_core::engine::{speed_factor, Engine};
use mothdmx_core::sequence::Repeat;
use mothdmx_core::timeline::scene_ms;

/// The Live tab's own state.
#[derive(Default)]
pub struct LivePanel {
    page: usize,
    /// Starting a scene stops the others.
    solo: bool,
    message: Option<(String, bool)>,
}

/// A big title and what the screen is for.
pub(super) fn header(ui: &mut Ui, title: &str, sub: &str) {
    ui.label(egui::RichText::new(title).font(bold(22.0)).color(ink()));
    m::hint(ui, sub);
    ui.add_space(6.0);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum T {
    Play,
    Pause,
    Stop,
}

/// A round transport button (play, pause, stop), filled when `on`.
pub(super) fn tbutton(ui: &mut Ui, t: T, on: bool, enabled: bool) -> egui::Response {
    tbutton_sized(ui, t, on, enabled, 34.0)
}

/// The same `size` across (touch mode's are bigger).
pub(super) fn tbutton_sized(ui: &mut Ui, t: T, on: bool, enabled: bool, size: f32) -> egui::Response {
    let k = size / 34.0;
    let enabled = enabled && ui.is_enabled();
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let c = r.center();
    let (fill, fg) = if !enabled {
        (track_off(), faint())
    } else if on {
        (m::ACCENT, Color32::WHITE)
    } else if resp.hovered() {
        (accent_soft(), accent_dark())
    } else {
        (bg(), accent_dark())
    };
    p.circle(c, size / 2.0 - 1.0, fill, Stroke::new(1.0_f32, if enabled { m::ACCENT } else { card_border() }));
    match t {
        T::Play => {
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-4.0, -7.0) * k, c + vec2(7.0, 0.0) * k, c + vec2(-4.0, 7.0) * k], fg, Stroke::NONE));
        }
        T::Pause => {
            p.rect_filled(Rect::from_center_size(c - vec2(3.5, 0.0) * k, vec2(4.0, 13.0) * k), 1.0, fg);
            p.rect_filled(Rect::from_center_size(c + vec2(3.5, 0.0) * k, vec2(4.0, 13.0) * k), 1.0, fg);
        }
        T::Stop => {
            p.rect_filled(Rect::from_center_size(c, vec2(11.0, 11.0) * k), 2.0 * k, fg);
        }
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A scene as a card: its look, its name and a line under it. A playing scene glows and shows how far it is.
pub(super) fn scene_card(ui: &mut Ui, name: &str, look: &Look, sub: &str, playing: bool, progress: Option<f32>) -> egui::Response {
    scene_card_sized(ui, vec2(156.0, 96.0), name, look, sub, playing, progress)
}

/// The same at `size` (touch mode's are bigger; the text grows with the height).
pub(super) fn scene_card_sized(ui: &mut Ui, size: egui::Vec2, name: &str, look: &Look, sub: &str, playing: bool, progress: Option<f32>) -> egui::Response {
    let k = (size.y / 120.0).max(1.0);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    if playing {
        p.add(egui::Shadow { offset: [0, 0], blur: 12, spread: 1, color: Color32::from_rgba_unmultiplied(0x24, 0xA0, 0xCD, 110) }.as_shape(r, 12.0));
    }
    let (fill, stroke) = if playing {
        (themed(Color32::from_rgb(0xE4, 0xF5, 0xFB)), Stroke::new(2.5_f32, m::ACCENT))
    } else if resp.hovered() {
        (bg(), Stroke::new(1.5_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 12.0, fill, stroke, StrokeKind::Inside);
    let stage = Rect::from_min_max(r.min + vec2(6.0, 6.0), pos2(r.right() - 6.0, r.top() + r.height() - 50.0 * k));
    control::paint_lights(p, stage, look);
    if playing {
        let on = Rect::from_min_size(pos2(stage.right() - 30.0 * k, stage.top() + 4.0), vec2(26.0, 15.0) * k);
        p.rect_filled(on, 7.5 * k, m::ACCENT);
        p.text(on.center(), Align2::CENTER_CENTER, "ON", bold(9.5 * k), Color32::WHITE);
    }
    let g = m::clipped(ui, name, bold(12.5 * k), ink(), r.width() - 14.0);
    p.galley(pos2(r.left() + 8.0, stage.bottom() + 5.0), g, ink());
    p.text(pos2(r.left() + 8.0, r.bottom() - 8.0), Align2::LEFT_BOTTOM, sub, m::font(10.5 * k), muted());
    if let Some(t) = progress {
        let bar = Rect::from_min_max(pos2(r.left() + 8.0, r.bottom() - 5.0), pos2(r.right() - 8.0, r.bottom() - 3.0));
        p.rect_filled(bar, 1.0, track());
        p.rect_filled(Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * t.clamp(0.0, 1.0), bar.bottom())), 1.0, m::ACCENT);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A section title with an optional link to the tab where it is made.
fn section(ui: &mut Ui, title: &str, link: Option<&str>) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).font(bold(16.0)).color(ink()));
        if let Some(l) = link {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                clicked = m::pill(ui, l, false).clicked();
            });
        }
    });
    clicked
}

pub fn panel(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let mut go: Option<MainView> = None;
    let mut open_control = false;
    {
        let mut e = app.rt.engine.lock().unwrap();
        let s = &mut app.st;
        let lp = &mut app.live;
        overrides::ensure_buttons(&mut e, s);
        header(ui, "Live", "Everything to run your show: play a show, tap scenes on and off, and put override buttons on top.");
        let scenes: Vec<usize> = (0..e.show.sequences.len()).filter(|&q| !control::is_button_scene(&e.show.sequences[q].name)).collect();
        let shows_made = e.show.timelines.iter().any(|t| t.tracks.iter().any(|tr| !tr.clips.is_empty()));
        let buttons_made = e.show.buttons.iter().any(|b| b.sequence.is_some());
        let anything_on = !e.show_plays.is_empty() || e.playbacks.iter().any(|p| p.running) || e.buttons.iter().any(|b| b.active);
        if scenes.is_empty() || !shows_made || !buttons_made {
            let steps = [
                m::WorkStep { title: "Make scenes", hint: "Fixture control: set a look, \"Add as new step\", \"Save scene\".", done: !scenes.is_empty() },
                m::WorkStep { title: "Build a show", hint: "Shows tab: drag your scenes onto a timeline.", done: shows_made },
                m::WorkStep { title: "Make override buttons", hint: "Buttons tab: looks to put on top with one tap.", done: buttons_made },
                m::WorkStep { title: "Play!", hint: "Press play on a show, tap scenes and buttons here.", done: anything_on },
            ];
            match m::workflow(ui, &steps) {
                Some(0) => open_control = true,
                Some(1) => go = Some(MainView::Shows),
                Some(2) => go = Some(MainView::Buttons),
                _ => {}
            }
            ui.add_space(8.0);
        }
        let colours = shows::scene_colours(&e);
        let wide = ui.available_width() >= 940.0;
        let side_w = 300.0;
        let mut main = |ui: &mut Ui, e: &mut Engine| {
            m::card(ui, true, |ui| {
                if section(ui, "Shows", Some("Edit shows…")) {
                    go = Some(MainView::Shows);
                }
                shows_row(ui, e, &colours, &mut go);
            });
            ui.add_space(10.0);
            m::card(ui, true, |ui| {
                if section(ui, "Scenes", Some("Make a scene…")) {
                    open_control = true;
                }
                scenes_grid(ui, e, lp, &scenes, &mut app.assets, &ctx);
            });
        };
        if wide {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - side_w - 12.0);
                    main(ui, &mut e);
                });
                ui.vertical(|ui| {
                    ui.set_width(side_w);
                    master(ui, &mut e, s);
                });
            });
        } else {
            main(ui, &mut e);
            ui.add_space(10.0);
            master(ui, &mut e, s);
        }
        ui.add_space(10.0);
        m::card(ui, true, |ui| {
            if section(ui, "Override buttons", Some("Make & edit buttons…")) {
                go = Some(MainView::Buttons);
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for pg in 0..overrides::PAGES {
                    let on = (pg * overrides::PER_PAGE..(pg + 1) * overrides::PER_PAGE).any(|i| e.buttons.get(i).is_some_and(|b| b.active));
                    let r = m::pill_sized(ui, &format!("{}", pg + 1), lp.page == pg, 34.0);
                    if on {
                        ui.painter().circle_filled(r.rect.right_top() + vec2(-5.0, 5.0), 3.5, m::ACCENT);
                    }
                    if r.clicked() {
                        lp.page = pg;
                    }
                }
                if m::pill_on(ui, "Let go of all buttons", false, 0.0, e.buttons.iter().any(|b| b.active)).clicked() {
                    e.disable_all_buttons();
                }
            });
            ui.add_space(4.0);
            if let Some(i) = overrides::grid(ui, &mut e, s, &mut app.assets, lp.page, false, None, 132.0) {
                // an empty button: make it on the Buttons tab
                app.buttons.editing = true;
                app.buttons.picked = Some(i);
                app.buttons.page = i / overrides::PER_PAGE;
                go = Some(MainView::Buttons);
            }
        });
        if let Some((t, warn)) = &lp.message {
            ui.label(egui::RichText::new(t).font(m::font(12.0)).color(themed(if *warn { RED } else { TEAL })));
        }
    }
    if let Some(v) = go {
        app.view = v;
    }
    if open_control {
        app.control.show_section(control::Section::Light);
    }
}

/// Every show as a card: its picture, play / pause / stop and where it is.
fn shows_row(ui: &mut Ui, e: &mut Engine, colours: &[Vec<Color32>], go: &mut Option<MainView>) {
    if e.show.timelines.is_empty() {
        m::hint(ui, "No shows yet. A show plays your scenes on a timeline, like tracks in music software.");
        if m::action(ui, "Make a show", true).clicked() {
            *go = Some(MainView::Shows);
        }
        return;
    }
    m::hint(ui, "Several shows can play at once: one for your moving heads, another for your PARs. Press ▶ on another PAR show to switch the PARs while the heads carry on.");
    shows::swap_pill(ui, e);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        for i in 0..e.show.timelines.len() {
            let (r, card) = ui.allocate_exact_size(vec2(270.0, 112.0), Sense::click());
            card.on_hover_text("Right-click: edit, rename, delete…").context_menu(|ui| super::manage::show_menu(ui, e, i));
            let play = e.show_state(i);
            let len = e.show.timelines.get(i).map(|t| t.length_ms() as f64 / 1000.0).unwrap_or(0.0);
            if i >= e.show.timelines.len() {
                continue;
            }
            let running = play.is_some_and(|p| p.running);
            let p = ui.painter();
            p.rect(r, 12.0, if running { themed(Color32::from_rgb(0xE4, 0xF5, 0xFB)) } else { bg() }, Stroke::new(if running { 2.5_f32 } else { 1.0_f32 }, if running { m::ACCENT } else { card_border() }), StrokeKind::Inside);
            // how often it plays and what comes after it, on the right
            let tl = &e.show.timelines[i];
            let next = tl.then.and_then(|j| e.show.timelines.get(j)).map(|t| format!(", then {}", t.name)).unwrap_or_default();
            let how = match tl.repeat() {
                Repeat::Once if next.is_empty() => String::new(),
                r => format!("{}{next}", r.describe()),
            };
            let hg = m::clipped(ui, &how, m::font(10.5), muted(), r.width() * 0.5);
            let hw = hg.size().x;
            ui.painter().galley(pos2(r.right() - 10.0 - hw, r.top() + 10.0), hg, muted());
            let g = m::clipped(ui, &tl.name, bold(13.5), ink(), r.width() - 30.0 - hw);
            ui.painter().galley(r.left_top() + vec2(10.0, 8.0), g, ink());
            let mini = Rect::from_min_max(r.left_top() + vec2(10.0, 30.0), pos2(r.right() - 10.0, r.top() + 64.0));
            shows::paint_mini(ui.painter(), mini, &e.show.timelines[i], colours, play.map(|p| p.pos));
            let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(r.left() + 10.0, r.top() + 70.0), pos2(r.right() - 10.0, r.bottom() - 6.0))));
            cu.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                if tbutton(ui, T::Play, running, len > 0.0).on_hover_text("Play").clicked() {
                    let from = play.map(|p| p.pos).filter(|&p| p < len).unwrap_or(0.0);
                    e.start_show(i, from);
                }
                if tbutton(ui, T::Pause, play.is_some_and(|p| !p.running), running).on_hover_text("Pause: the look stays").clicked() {
                    e.pause_show(i);
                }
                if tbutton(ui, T::Stop, false, play.is_some()).on_hover_text("Stop").clicked() {
                    e.stop_show(i);
                }
                let pos = play.map(|p| p.pos).unwrap_or(0.0);
                let t = format!("{:.0}:{:02.0} / {:.0}:{:02.0}", (pos / 60.0).floor(), pos % 60.0, (len / 60.0).floor(), len % 60.0);
                ui.label(egui::RichText::new(t).font(m::font(12.0)).color(muted()));
            });
            if running {
                ui.ctx().request_repaint();
            }
        }
    });
}

/// Every scene as a card: tap to play it, tap again to stop. "One at a time" stops the others.
fn scenes_grid(ui: &mut Ui, e: &mut Engine, lp: &mut LivePanel, scenes: &[usize], pics: &mut super::assets::Assets, ctx: &egui::Context) {
    ui.horizontal_wrapped(|ui| {
        m::hint(ui, "Tap a scene to play it, tap it again to stop. Several can play at once: the last one started wins.");
        if m::pill(ui, "One at a time", lp.solo).on_hover_text("Starting a scene stops the others").clicked() {
            lp.solo = !lp.solo;
        }
    });
    if scenes.is_empty() {
        m::hint(ui, "No scenes yet. In Fixture control: set a look, press \"Add as new step\", then \"Save scene\".");
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        for &q in scenes {
            let seq = &e.show.sequences[q];
            let slot = e.scene_slot(q);
            let step = slot.map(|i| e.playbacks[i].step).unwrap_or(0);
            let look = seq.steps.get(step).or(seq.steps.first()).map(|st| control::look_of(e, st, pics, ctx)).unwrap_or((Vec::new(), 0));
            let n = seq.steps.len();
            let times = match seq.repeat {
                Repeat::Forever => String::new(),
                Repeat::Once => " · once".into(),
                Repeat::Times(k) => format!(" · {k} times"),
                Repeat::For(ms) => format!(" · for {}", mothdmx_core::sequence::clock(ms)),
            };
            let sub = match slot {
                Some(_) => format!("step {} of {n}{times}", step + 1),
                None => format!("{n} step{} · {:.1} s{times}", if n == 1 { "" } else { "s" }, scene_ms(seq) as f32 / 1000.0),
            };
            let progress = slot.map(|i| e.step_progress(i));
            let name = seq.name.clone();
            let card = scene_card(ui, &name, &look, &sub, slot.is_some(), progress).on_hover_text("Tap to play or stop. Right-click: edit, rename, delete…");
            card.context_menu(|ui| super::manage::scene_menu(ui, e, q));
            if card.clicked() {
                if let Some(m) = tap_scene(e, q, lp.solo) {
                    lp.message = m;
                }
            }
            if slot.is_some() {
                ui.ctx().request_repaint();
            }
        }
    });
}

/// A scene tapped: stop it when it plays, else play it (`solo` stops the others first). Returns the message to show
/// (None = leave it as it is).
pub(super) fn tap_scene(e: &mut Engine, q: usize, solo: bool) -> Option<Option<(String, bool)>> {
    if e.scene_slot(q).is_some() {
        e.stop_scene(q);
        return None;
    }
    if solo {
        for i in 0..e.playbacks.len().saturating_sub(1) {
            e.stop_slot(i);
        }
    }
    let name = e.show.sequences.get(q).map(|s| s.name.clone()).unwrap_or_default();
    Some(match e.play_scene(q) {
        None => Some(("Can't play more scenes at once: stop one first.".to_string(), true)),
        // what is set in Fixture control sits above scenes: say why some lights don't follow
        Some(_) if held_by_user(e, q) => Some((
            format!("\"{name}\" plays, but some of its lights keep what you set in Fixture control. \"Undo my changes\" there lets the scene take over."),
            false,
        )),
        Some(_) => None,
    })
}

/// Something plays that "Stop everything" would stop.
pub(super) fn anything_playing(e: &Engine, s: &super::windows::WindowStates) -> bool {
    !e.show_plays.is_empty() || e.playbacks.iter().any(|p| p.running) || e.buttons.iter().any(|b| b.active) || !e.fx.is_empty() || s.shape_on
}

/// Stops every show, scene and override button, and the effects and moving shapes started in Fixture control.
pub(super) fn stop_everything(e: &mut Engine, s: &mut super::windows::WindowStates) {
    e.stop_shows();
    e.stop_all();
    e.disable_all_buttons();
    e.fx.clear();
    e.active_cuelist = None;
    s.shape_on = false;
    s.shape_runs.clear();
}

/// Brightness, speed, tap, blackout and stop everything.
/// Some channels scene `q` sets are held by the user's own values (Fixture control), which sit above scenes.
fn held_by_user(e: &Engine, q: usize) -> bool {
    e.show.sequences.get(q).is_some_and(|seq| {
        seq.steps.iter().flat_map(|st| st.values.iter()).any(|v| e.fixture_slot(v.fixture, v.channel).is_some_and(|s| e.programmer.contains_key(&s)))
    })
}

fn master(ui: &mut Ui, e: &mut Engine, s: &mut super::windows::WindowStates) {
    m::card(ui, true, |ui| {
        ui.label(egui::RichText::new("Master").font(bold(16.0)).color(ink()));
        let pct = (e.master as u32 * 100 + 127) / 255;
        let out = m::fader(ui, "live-master", "Brightness", e.master, &format!("{pct}%"), m::ACCENT, false, false);
        if let Some(v) = out.set {
            e.set_master(v);
        }
        let out = m::fader(ui, "live-speed", "Speed of scenes", e.master_speed, &format!("{:.0}%", speed_factor(e.master_speed) * 100.0), m::ACCENT, e.master_speed != 128, true);
        if let Some(v) = out.set {
            e.master_speed = v;
        }
        if out.release {
            e.master_speed = 128;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if m::pill(ui, "Tap to the beat", false).on_hover_text("Tap 3 times or more: scenes step with the beat (1 s steps)").clicked() {
                e.tap();
            }
            let bo = e.blackout;
            let r = m::pill(ui, if bo { "Blackout ON" } else { "Blackout" }, bo);
            if bo {
                ui.painter().rect_stroke(r.rect, 14.0, Stroke::new(2.0_f32, RED), StrokeKind::Inside);
            }
            if r.on_hover_text("All lights dark (everything keeps playing underneath)").clicked() {
                e.blackout = !bo;
            }
        });
        let tip = "Stops every show, scene and override button, and the effects and moving shapes started in Fixture control";
        if m::action_on(ui, "■ Stop everything", false, anything_playing(e, s)).on_hover_text(tip).clicked() {
            stop_everything(e, s);
        }
    });
}
