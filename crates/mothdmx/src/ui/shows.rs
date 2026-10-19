//! Shows: scenes on a timeline, in tracks stacked like tracks in music software (`timeline::Timeline`). Drag a scene
//! from the palette onto a track; drag a clip to move it (also to another track), its right edge to make it longer
//! (the scene repeats), the small handles at its top corners to fade it in and out. Higher tracks play over lower
//! ones. A tempo gives the beat grid; with Snap on, clips land on the beat; "Fit to the beat" makes a scene's round a
//! whole number of beats. Select clips to fade, speed up, duplicate, merge (one after the other, into one new scene)
//! or delete them.

use super::control;
use super::live;
use super::modern as m;
use super::theme::*;
use super::{assets, App, MainView};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Sense, Stroke, StrokeKind, Ui};
use mothdmx_core::engine::Engine;
use mothdmx_core::sequence::Sequence;
use mothdmx_core::timeline::{scene_ms, Clip, Timeline, Track};
use std::time::Instant;

const HEAD_W: f32 = 150.0;
const RULER_H: f32 = 30.0;
const TRACK_H: f32 = 66.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum DragKind {
    Move,
    Length,
    FadeIn,
    FadeOut,
}

/// A clip being dragged: what is changing, which clip, where it was grabbed (ms into the clip) and, when moving, the
/// track it is over.
#[derive(Clone, Copy, Debug)]
struct Drag {
    kind: DragKind,
    track: usize,
    clip: usize,
    grab_ms: f64,
    to_track: usize,
}

/// A scene dragged from the palette.
#[derive(Clone, Copy)]
struct SceneDrop(usize);

/// The Shows tab's own state.
pub struct ShowsPanel {
    pub current: usize,
    /// Selected clips: (track, clip).
    sel: Vec<(usize, usize)>,
    /// Pixels per second.
    zoom: f32,
    snap: bool,
    drag: Option<Drag>,
    taps: Vec<Instant>,
    message: Option<(String, bool)>,
    /// Where a show that isn't playing starts (the white line set on the ruler): (show, seconds).
    cued: Option<(usize, f64)>,
}

impl Default for ShowsPanel {
    fn default() -> Self {
        ShowsPanel { current: 0, sel: Vec::new(), zoom: 40.0, snap: true, drag: None, taps: Vec::new(), message: None, cued: None }
    }
}

impl ShowsPanel {
    /// Move the white line of show `cur`: a playing (or paused) show jumps there; one that isn't playing starts there
    /// when Play is pressed (it doesn't take the lights now).
    fn seek(&mut self, e: &mut Engine, cur: usize, secs: f64) {
        if e.show_state(cur).is_some() {
            e.seek_show(cur, secs);
        } else {
            self.cued = Some((cur, secs.max(0.0)));
        }
    }

    /// Where the white line of show `cur` is.
    fn line(&self, e: &Engine, cur: usize) -> f64 {
        e.show_state(cur).map(|p| p.pos).or(self.cued.filter(|c| c.0 == cur).map(|c| c.1)).unwrap_or(0.0)
    }

    /// Show `i` was deleted: the tab stays on the show it was on, and no clips stay selected.
    pub fn show_removed(&mut self, i: usize, shows: usize) {
        if self.current > i {
            self.current -= 1;
        }
        self.current = self.current.min(shows.saturating_sub(1));
        self.sel.clear();
        self.cued = None;
    }
}

/// Each scene's step colours, to draw clips with the colours they go through.
pub(super) fn scene_colours(e: &Engine) -> Vec<Vec<Color32>> {
    e.show.sequences.iter().map(|q| q.steps.iter().map(|st| control::step_colour(e, st)).collect()).collect()
}

fn dark(c: Color32, k: f32) -> Color32 {
    Color32::from_rgb((c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8)
}

fn time_text(s: f64) -> String {
    let s = s.max(0.0);
    format!("{}:{:04.1}", (s / 60.0).floor() as u32, s % 60.0)
}

/// A small picture of a show: its tracks with their clips in the scenes' colours, and where it is playing.
pub(super) fn paint_mini(p: &egui::Painter, r: Rect, tl: &Timeline, colours: &[Vec<Color32>], pos: Option<f64>) {
    p.rect_filled(r, 6.0, Color32::from_rgb(0x1A, 0x23, 0x36));
    let len = (tl.length_ms().max(1000)) as f32;
    let n = tl.tracks.len().max(1);
    let inner = r.shrink2(vec2(6.0, 5.0));
    let row = inner.height() / n as f32;
    for (k, tr) in tl.tracks.iter().enumerate() {
        for c in &tr.clips {
            let x0 = inner.left() + inner.width() * c.start_ms as f32 / len;
            let x1 = inner.left() + inner.width() * c.end_ms() as f32 / len;
            let y = inner.top() + row * k as f32;
            let col = colours.get(c.scene).and_then(|v| v.first()).copied().unwrap_or(Color32::GRAY);
            let cr = Rect::from_min_max(pos2(x0, y + 1.0), pos2(x1.max(x0 + 2.0), y + row - 1.0));
            p.rect_filled(cr, 2.0, if tr.mute { dark(col, 0.35) } else { dark(col, 0.85) });
        }
    }
    if let Some(t) = pos {
        let x = inner.left() + inner.width() * (t as f32 * 1000.0 / len).clamp(0.0, 1.0);
        p.line_segment([pos2(x, r.top() + 2.0), pos2(x, r.bottom() - 2.0)], Stroke::new(2.0_f32, Color32::WHITE));
    }
}

// ----------------------------------------------------------------- the Shows tab

pub fn panel(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let go: Option<MainView> = None;
    let mut open_control = false;
    {
        let mut e = app.rt.engine.lock().unwrap();
        let sp = &mut app.shows;
        live::header(ui, "Shows", "Put your scenes on a timeline, like tracks in music software, then press play. Higher tracks play over lower ones.");
        // the shows
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for i in 0..e.show.timelines.len() {
                let name = e.show.timelines[i].name.clone();
                let playing = e.show_state(i).is_some_and(|p| p.running);
                let r = m::pill(ui, &if playing { format!("▶ {name}") } else { name }, sp.current == i).on_hover_text("Right-click: play, rename, duplicate, delete…");
                r.context_menu(|ui| super::manage::show_menu(ui, &mut e, i));
                if r.clicked() && sp.current != i {
                    sp.current = i;
                    sp.sel.clear();
                }
            }
            if m::pill(ui, "+ New show", false).clicked() {
                let n = e.show.timelines.len() + 1;
                e.show.timelines.push(Timeline::named(&format!("Show {n}")));
                sp.current = n - 1;
                sp.sel.clear();
            }
        });
        if e.show.timelines.is_empty() {
            empty_state(ui, &e, &mut open_control);
        } else {
            body(ui, &mut e, sp, &mut app.assets, &ctx, &mut open_control);
        }
    }
    if let Some(v) = go {
        app.view = v;
    }
    if open_control {
        app.control.show_section(control::Section::Light);
    }
}

/// The current show: the steps (while it's new), transport, timeline, clip tools and the scenes to add.
fn body(ui: &mut Ui, e: &mut Engine, sp: &mut ShowsPanel, pics: &mut assets::Assets, ctx: &egui::Context, open_control: &mut bool) {
    {
        sp.current = sp.current.min(e.show.timelines.len() - 1);
        let cur = sp.current;
        ui.add_space(4.0);
        // the steps, while the show is still empty or short
        let scenes = e.show.sequences.iter().filter(|q| !control::is_button_scene(&q.name)).count();
        let clips: usize = e.show.timelines[cur].tracks.iter().map(|t| t.clips.len()).sum();
        let shaped = e.show.timelines[cur].tracks.iter().flat_map(|t| &t.clips).any(|c| c.fade_in_ms > 0 || c.fade_out_ms > 0) || clips > 2;
        let playing = e.show_state(cur).is_some();
        if !(scenes > 0 && clips > 0 && shaped && playing) {
            let steps = [
                m::WorkStep { title: "Make scenes", hint: "In Fixture control: set a look, \"Add as new step\", \"Save scene\".", done: scenes > 0 },
                m::WorkStep { title: "Drag scenes onto tracks", hint: "From \"Your scenes\" below. Higher tracks play over lower ones.", done: clips > 0 },
                m::WorkStep { title: "Shape it", hint: "Move clips, drag the right edge to repeat, the top corners to fade.", done: shaped },
                m::WorkStep { title: "Press play", hint: "▶ plays from where the white line is. Click the ruler to jump.", done: playing },
            ];
            if m::workflow(ui, &steps) == Some(0) {
                *open_control = true;
            }
            ui.add_space(4.0);
        }
        show_row(ui, e, sp, cur);
        if cur >= e.show.timelines.len() {
            return;
        }
        transport(ui, e, sp, cur);
        ui.add_space(4.0);
        let colours = scene_colours(e);
        timeline(ui, e, sp, cur, &colours);
        ui.add_space(6.0);
        clip_tools(ui, e, sp, cur);
        ui.add_space(6.0);
        palette(ui, e, sp, cur, pics, ctx);
    }
}

fn empty_state(ui: &mut Ui, e: &Engine, open_control: &mut bool) {
    let scenes = e.show.sequences.iter().filter(|q| !control::is_button_scene(&q.name)).count();
    m::card(ui, true, |ui| {
        ui.label(egui::RichText::new("No shows yet").font(bold(17.0)).color(ink()));
        m::hint(ui, "A show plays your scenes one after another (and on top of each other) on a timeline. Press \"+ New show\" above to start one.");
        if scenes == 0 {
            m::hint(ui, "First make a few scenes: in Fixture control, set a look, press \"Add as new step\" and \"Save scene\".");
            if m::action(ui, "Open Fixture control", true).clicked() {
                *open_control = true;
            }
        }
    });
}

/// The current show's name, and copying or deleting it.
fn show_row(ui: &mut Ui, e: &mut Engine, sp: &mut ShowsPanel, cur: usize) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        ui.label(egui::RichText::new("Name").font(m::font(12.0)).color(muted()));
        ui.add(egui::TextEdit::singleline(&mut e.show.timelines[cur].name).desired_width(220.0));
        if m::pill(ui, "Duplicate show", false).on_hover_text("A copy to try changes on").clicked() {
            let mut copy = e.show.timelines[cur].clone();
            copy.name = format!("{} (copy)", copy.name);
            e.show.timelines.push(copy);
            sp.current = e.show.timelines.len() - 1;
            sp.sel.clear();
        }
        if m::pill(ui, "Delete show…", false).clicked() {
            super::manage::request(ui.ctx(), super::manage::Act::Delete(super::manage::Target::Show(cur)));
        }
    });
}

/// Play / pause / stop, where it is, loop, tempo and tap, snap, zoom and adding a track.
fn transport(ui: &mut Ui, e: &mut Engine, sp: &mut ShowsPanel, cur: usize) {
    let play = e.show_state(cur);
    let pos = sp.line(e, cur);
    let len = e.show.timelines[cur].length_ms() as f64 / 1000.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let running = play.is_some_and(|p| p.running);
        if live::tbutton(ui, live::T::Play, running, len > 0.0).on_hover_text("Play from the white line").clicked() {
            let from = if pos >= len { 0.0 } else { pos };
            e.start_show(cur, from);
        }
        if live::tbutton(ui, live::T::Pause, play.is_some_and(|p| !p.running), running).on_hover_text("Pause: the look stays").clicked() {
            e.pause_show(cur);
        }
        if live::tbutton(ui, live::T::Stop, false, play.is_some()).on_hover_text("Stop: back to the start, the show's scenes let go").clicked() {
            e.stop_show(cur);
        }
        ui.label(egui::RichText::new(format!("{}  /  {}", time_text(pos), time_text(len))).font(bold(14.0)).color(ink()));
        ui.add_space(10.0);
        let tl = &mut e.show.timelines[cur];
        ui.label(egui::RichText::new("Tempo").font(m::font(12.0)).color(muted()));
        ui.add(egui::DragValue::new(&mut tl.bpm).range(30.0..=240.0).speed(0.5).max_decimals(1).suffix(" BPM"));
        if m::pill(ui, "Tap", false).on_hover_text("Tap along with the music (4 taps or more) to set the tempo").clicked() {
            let now = Instant::now();
            sp.taps.retain(|t| now.duration_since(*t).as_secs_f32() < 2.5);
            sp.taps.push(now);
            if sp.taps.len() >= 3 {
                let span = now.duration_since(sp.taps[0]).as_secs_f32() / (sp.taps.len() - 1) as f32;
                if span > 0.2 {
                    tl.bpm = (60.0 / span * 2.0).round() / 2.0;
                }
            }
        }
        if m::pill(ui, "Snap to beat", sp.snap).on_hover_text("Clips land on the beat when you move or stretch them").clicked() {
            sp.snap = !sp.snap;
        }
        ui.add_space(10.0);
        if m::pill(ui, "−", false).on_hover_text("Zoom out").clicked() {
            sp.zoom = (sp.zoom / 1.4).max(6.0);
        }
        if m::pill(ui, "+", false).on_hover_text("Zoom in").clicked() {
            sp.zoom = (sp.zoom * 1.4).min(300.0);
        }
        if m::pill(ui, "+ Track", false).clicked() {
            let n = tl.tracks.len() + 1;
            tl.tracks.push(Track::named(&format!("Track {n}")));
        }
    });
    // how often it plays and what comes after it
    let others: Vec<(usize, String)> = e.show.timelines.iter().enumerate().filter(|(i, _)| *i != cur).map(|(i, t)| (i, t.name.clone())).collect();
    let tl = &mut e.show.timelines[cur];
    let (mut repeat, mut then) = (tl.repeat(), tl.then);
    if super::repeat::rows(ui, &format!("show-then-{cur}"), &mut repeat, &mut then, &others, "show") {
        tl.set_repeat(repeat);
        tl.then = then;
    }
    playing_now(ui, e, cur);
}

/// The other shows playing (with a stop button each), and whether a show swaps out the ones on the same lights.
pub(super) fn playing_now(ui: &mut Ui, e: &mut Engine, cur: usize) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let others: Vec<(usize, String, bool)> =
            e.show_plays.iter().filter(|p| p.index != cur).filter_map(|p| e.show.timelines.get(p.index).map(|t| (p.index, t.name.clone(), p.running))).collect();
        if !others.is_empty() {
            ui.label(egui::RichText::new("Also playing").font(m::font(12.0)).color(muted()));
            for (i, name, running) in others {
                let label = if running { format!("▶ {name}  ■") } else { format!("{name} (paused)  ■") };
                if m::pill(ui, &label, running).on_hover_text("Stop it").clicked() {
                    e.stop_show(i);
                }
            }
            ui.add_space(8.0);
        }
        swap_pill(ui, e);
    });
}

/// Whether starting a show stops the shows on the same lights (on) or plays it on top of them.
pub(super) fn swap_pill(ui: &mut Ui, e: &mut Engine) {
    let swap = !e.layer_shows;
    if m::pill(ui, "A new show replaces shows on the same lights", swap)
        .on_hover_text(
            "On: starting a show stops the shows that use any of its lights, so your PARs can switch shows while the moving \
             heads carry on. Off: it plays on top of them (where both set a light, the last one started wins).",
        )
        .clicked()
    {
        e.layer_shows = swap;
    }
}

/// The track headers and the lanes with their clips, a beat ruler and the playhead.
fn timeline(ui: &mut Ui, e: &mut Engine, sp: &mut ShowsPanel, cur: usize, colours: &[Vec<Color32>]) {
    let n_tracks = e.show.timelines[cur].tracks.len();
    let height = RULER_H + n_tracks as f32 * TRACK_H + 4.0;
    let frame = egui::Frame::default().fill(Color32::from_rgb(0x1E, 0x29, 0x36)).corner_radius(10.0).inner_margin(egui::Margin::same(6));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            // headers
            ui.vertical(|ui| {
                ui.set_width(HEAD_W);
                ui.add_space(RULER_H);
                let mut remove = None;
                for k in 0..n_tracks {
                    let (r, _) = ui.allocate_exact_size(vec2(HEAD_W, TRACK_H), Sense::hover());
                    let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(8.0, 8.0))));
                    track_head(&mut cu, e, cur, k, &mut remove);
                    cu.painter().line_segment([pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0_f32, Color32::from_rgb(0x2C, 0x3A, 0x4A)));
                }
                if let Some(k) = remove {
                    e.show.timelines[cur].tracks.remove(k);
                    sp.sel.clear();
                }
            });
            egui::ScrollArea::horizontal().id_salt(("tl-scroll", cur)).auto_shrink([false, true]).show(ui, |ui| {
                lanes(ui, e, sp, cur, colours, height);
            });
        });
    });
}

fn track_head(ui: &mut Ui, e: &mut Engine, cur: usize, k: usize, remove: &mut Option<usize>) {
    let tr = &mut e.show.timelines[cur].tracks[k];
    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
    ui.visuals_mut().override_text_color = Some(Color32::WHITE);
    ui.add(egui::TextEdit::singleline(&mut tr.name).frame(false).font(bold(12.5)).text_color(Color32::WHITE).desired_width(HEAD_W - 16.0));
    ui.horizontal(|ui| {
        if m::pill_sized(ui, if tr.mute { "Muted" } else { "On" }, !tr.mute, 52.0).on_hover_text("Mute: the track doesn't play").clicked() {
            tr.mute = !tr.mute;
        }
        let empty = tr.clips.is_empty();
        if m::pill_on(ui, "×", false, 28.0, empty).on_hover_text("Remove this track (empty tracks only)").clicked() {
            *remove = Some(k);
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn lanes(ui: &mut Ui, e: &mut Engine, sp: &mut ShowsPanel, cur: usize, colours: &[Vec<Color32>], height: f32) {
    let zoom = sp.zoom;
    let (len_ms, bpm) = (e.show.timelines[cur].length_ms(), e.show.timelines[cur].bpm);
    let visible = ui.available_width().max(200.0);
    let width = ((len_ms as f32 / 1000.0 + 20.0) * zoom + 16.0).max(visible);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let p = ui.painter_at(rect.expand(1.0));
    let x0 = rect.left() + 8.0;
    let x_of = |ms: f64| x0 + (ms / 1000.0) as f32 * zoom;
    let ms_of = |x: f32| (((x - x0) / zoom) as f64 * 1000.0).max(0.0);
    let row_top = |k: usize| rect.top() + RULER_H + k as f32 * TRACK_H;
    let last_track = e.show.timelines[cur].tracks.len().saturating_sub(1);
    let row_of = |y: f32| (((y - rect.top() - RULER_H) / TRACK_H).floor().max(0.0) as usize).min(last_track);
    // ruler and beat grid
    let beat = 60.0 / bpm.clamp(20.0, 300.0);
    let bar_px = beat * 4.0 * zoom;
    let label_every = if bar_px >= 46.0 { 1 } else if bar_px >= 22.0 { 2 } else if bar_px >= 11.0 { 4 } else { 8 };
    let n_beats = ((width / zoom) / beat).ceil() as usize + 1;
    for b in 0..n_beats {
        let x = x0 + b as f32 * beat * zoom;
        let bar = b % 4 == 0;
        if !bar && beat * zoom < 6.0 {
            continue;
        }
        let col = if bar { Color32::from_rgb(0x3A, 0x4B, 0x5E) } else { Color32::from_rgb(0x28, 0x35, 0x44) };
        p.line_segment([pos2(x, rect.top() + RULER_H - if bar { 10.0 } else { 5.0 }), pos2(x, rect.bottom())], Stroke::new(1.0_f32, col));
        if bar && (b / 4) % label_every == 0 {
            p.text(pos2(x + 3.0, rect.top() + 4.0), Align2::LEFT_TOP, format!("{}", b / 4 + 1), m::font(10.5), Color32::from_rgb(0x8A, 0x9B, 0xAE));
        }
    }
    p.text(pos2(rect.right() - 6.0, rect.top() + 4.0), Align2::RIGHT_TOP, "bars", m::font(10.0), Color32::from_rgb(0x5A, 0x6B, 0x7E));
    for k in 0..=e.show.timelines[cur].tracks.len() {
        let y = row_top(k);
        p.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0_f32, Color32::from_rgb(0x2C, 0x3A, 0x4A)));
    }
    // clips
    let mut clicked_clip: Option<(usize, usize)> = None;
    let mods = ui.input(|i| i.modifiers);
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let n_tracks = e.show.timelines[cur].tracks.len();
    for k in 0..n_tracks {
        for c in 0..e.show.timelines[cur].tracks[k].clips.len() {
            // a menu may have removed a clip this frame
            let Some(&clip) = e.show.timelines[cur].tracks.get(k).and_then(|t| t.clips.get(c)) else { break };
            let dragging = sp.drag.filter(|d| d.track == k && d.clip == c);
            let row = dragging.filter(|d| d.kind == DragKind::Move).map(|d| d.to_track).unwrap_or(k);
            let top = row_top(row) + 5.0;
            let r = Rect::from_min_max(pos2(x_of(clip.start_ms as f64), top), pos2(x_of(clip.end_ms() as f64).max(x_of(clip.start_ms as f64) + 6.0), top + TRACK_H - 10.0));
            let id = Id::new(("clip", cur, k, c));
            let body = ui.interact(r, id, Sense::click_and_drag());
            let edge = ui.interact(Rect::from_min_max(pos2(r.right() - 7.0, r.top() + 12.0), r.max), id.with("len"), Sense::drag());
            let fin = Rect::from_center_size(pos2(x_of((clip.start_ms + clip.fade_in_ms) as f64), r.top() + 6.0), vec2(14.0, 14.0));
            let fout = Rect::from_center_size(pos2(x_of((clip.end_ms().saturating_sub(clip.fade_out_ms)) as f64), r.top() + 6.0), vec2(14.0, 14.0));
            let hin = ui.interact(fin, id.with("in"), Sense::drag());
            let hout = ui.interact(fout, id.with("out"), Sense::drag());
            let selected = sp.sel.contains(&(k, c));
            paint_clip(&p, r, &clip, e.show.sequences.get(clip.scene), colours.get(clip.scene), zoom, selected, body.hovered() || selected);
            // the fade handles, when it's pointed at or selected
            if body.hovered() || selected || hin.hovered() || hout.hovered() || dragging.is_some() {
                for (h, hr) in [(&hin, fin), (&hout, fout)] {
                    p.circle(hr.center(), 5.0, if h.hovered() || h.dragged() { m::ACCENT } else { Color32::WHITE }, Stroke::new(1.0_f32, Color32::from_black_alpha(120)));
                }
            }
            if edge.hovered() || edge.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            let start_drag = |kind: DragKind, grab: f64| Drag { kind, track: k, clip: c, grab_ms: grab, to_track: k };
            if hin.drag_started() {
                sp.drag = Some(start_drag(DragKind::FadeIn, 0.0));
            } else if hout.drag_started() {
                sp.drag = Some(start_drag(DragKind::FadeOut, 0.0));
            } else if edge.drag_started() {
                sp.drag = Some(start_drag(DragKind::Length, 0.0));
            } else if body.drag_started() {
                let at = pointer.map(|q| ms_of(q.x)).unwrap_or(clip.start_ms as f64);
                sp.drag = Some(start_drag(DragKind::Move, at - clip.start_ms as f64));
                if !selected {
                    sp.sel = vec![(k, c)];
                }
            }
            if body.clicked() {
                clicked_clip = Some((k, c));
            }
            let body = body.on_hover_text(format!(
                "{}  ·  {:.1} s  ·  drag to move, right edge to make it longer, top corners to fade. Right-click for more.",
                e.show.sequences.get(clip.scene).map(|q| q.name.as_str()).unwrap_or("?"),
                clip.len_ms as f32 / 1000.0
            ));
            body.context_menu(|ui| clip_menu(ui, e, sp, cur, k, c));
        }
    }
    // dragging a clip
    if let (Some(d), Some(q)) = (sp.drag, pointer) {
        let still = ui.input(|i| i.pointer.primary_down());
        let ms = ms_of(q.x);
        let tl = &mut e.show.timelines[cur];
        let beat_ms = tl.beat_ms();
        let snap_on = sp.snap;
        if let Some(clip) = tl.tracks.get_mut(d.track).and_then(|t| t.clips.get_mut(d.clip)) {
            match d.kind {
                DragKind::Move => {
                    let s = (ms - d.grab_ms).max(0.0);
                    clip.start_ms = if snap_on { ((s / beat_ms).round() * beat_ms) as u32 } else { s as u32 };
                    sp.drag = Some(Drag { to_track: row_of(q.y), ..d });
                }
                DragKind::Length => {
                    let end = if snap_on { (ms / beat_ms).round() * beat_ms } else { ms };
                    let min = if snap_on { beat_ms } else { 200.0 };
                    clip.len_ms = (end - clip.start_ms as f64).max(min) as u32;
                    clip.fade_in_ms = clip.fade_in_ms.min(clip.len_ms);
                    clip.fade_out_ms = clip.fade_out_ms.min(clip.len_ms.saturating_sub(clip.fade_in_ms));
                }
                DragKind::FadeIn => {
                    clip.fade_in_ms = (ms - clip.start_ms as f64).clamp(0.0, (clip.len_ms.saturating_sub(clip.fade_out_ms)) as f64) as u32;
                }
                DragKind::FadeOut => {
                    clip.fade_out_ms = (clip.end_ms() as f64 - ms).clamp(0.0, (clip.len_ms.saturating_sub(clip.fade_in_ms)) as f64) as u32;
                }
            }
        }
        if !still {
            // let go: move to the other track, keep the clips in time order
            finish_drag(e, sp, cur, d);
        }
    }
    if let Some(kc) = clicked_clip {
        if mods.ctrl || mods.shift || mods.command {
            if let Some(i) = sp.sel.iter().position(|x| *x == kc) {
                sp.sel.remove(i);
            } else {
                sp.sel.push(kc);
            }
        } else {
            sp.sel = vec![kc];
        }
    } else if resp.clicked() {
        // the ruler moves the white line; the empty lanes clear the selection
        if let Some(q) = resp.interact_pointer_pos() {
            if q.y < rect.top() + RULER_H {
                sp.seek(e, cur, ms_of(q.x) / 1000.0);
            } else {
                sp.sel.clear();
            }
        }
    }
    if resp.dragged() {
        if let Some(q) = resp.interact_pointer_pos().filter(|q| q.y < rect.top() + RULER_H) {
            sp.seek(e, cur, ms_of(q.x) / 1000.0);
        }
    }
    // a scene dragged from the palette: show where it lands, add it when let go
    if let Some(drop) = resp.dnd_hover_payload::<SceneDrop>() {
        if let Some(q) = ui.input(|i| i.pointer.hover_pos()).filter(|q| q.y > rect.top() + RULER_H) {
            let k = row_of(q.y);
            let len = e.show.sequences.get(drop.0).map(scene_ms).unwrap_or(1000).max(1000) as f64;
            let start = if sp.snap { e.show.timelines[cur].snap(ms_of(q.x)) as f64 } else { ms_of(q.x) };
            let gr = Rect::from_min_size(pos2(x_of(start), row_top(k) + 5.0), vec2((len / 1000.0) as f32 * zoom, TRACK_H - 10.0));
            p.rect(gr, 8.0, Color32::from_rgba_unmultiplied(0x3F, 0xD0, 0xF0, 50), Stroke::new(2.0_f32, m::ACCENT), StrokeKind::Inside);
        }
    }
    if let Some(drop) = resp.dnd_release_payload::<SceneDrop>() {
        if let Some(q) = ui.input(|i| i.pointer.interact_pos()).filter(|q| q.y > rect.top() + RULER_H) {
            let k = row_of(q.y);
            let ms = if sp.snap { e.show.timelines[cur].snap(ms_of(q.x)) as f64 } else { ms_of(q.x) };
            add_clip(e, sp, cur, k, drop.0, Some(ms as u32));
        }
    }
    // where it is playing
    if let Some(pl) = e.show_state(cur) {
        let x = x_of(pl.pos * 1000.0);
        p.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(2.0_f32, Color32::WHITE));
        p.add(egui::Shape::convex_polygon(vec![pos2(x - 6.0, rect.top()), pos2(x + 6.0, rect.top()), pos2(x, rect.top() + 8.0)], Color32::WHITE, Stroke::NONE));
        if pl.running {
            ui.ctx().request_repaint();
        }
    } else {
        // not playing: where it will start
        let x = x_of(sp.line(e, cur) * 1000.0);
        p.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.5_f32, Color32::from_white_alpha(150)));
        p.add(egui::Shape::convex_polygon(vec![pos2(x - 5.0, rect.top()), pos2(x + 5.0, rect.top()), pos2(x, rect.top() + 7.0)], Color32::from_white_alpha(150), Stroke::NONE));
    }
}

/// A clip: the scene's colours along it (each step), its name, the repeats, and the fade ramps.
#[allow(clippy::too_many_arguments)]
fn paint_clip(p: &egui::Painter, r: Rect, clip: &Clip, seq: Option<&Sequence>, cols: Option<&Vec<Color32>>, zoom: f32, selected: bool, hot: bool) {
    let base = cols.and_then(|c| c.first()).copied().unwrap_or(Color32::GRAY);
    p.rect(r, 8.0, dark(base, 0.55), Stroke::NONE, StrokeKind::Inside);
    // the steps, in their colours, along the bottom; a line where the scene starts again
    if let (Some(seq), Some(cols)) = (seq, cols) {
        let band = Rect::from_min_max(pos2(r.left(), r.bottom() - 14.0), r.max);
        let painter = p.with_clip_rect(r.shrink(1.0));
        let speed = clip.speed.max(0.05);
        let mut t = 0.0f32;
        let len = clip.len_ms as f32;
        'outer: loop {
            for (i, st) in seq.steps.iter().enumerate() {
                let d = st.scene_ms.max(1) as f32 / speed;
                let a = r.left() + t / 1000.0 * zoom;
                let b = r.left() + (t + d).min(len) / 1000.0 * zoom;
                let c = cols.get(i).copied().unwrap_or(base);
                painter.rect_filled(Rect::from_min_max(pos2(a, band.top()), pos2(b.max(a + 1.0), band.bottom())), 0.0, c);
                if i == 0 && t > 0.0 {
                    painter.line_segment([pos2(a, r.top() + 3.0), pos2(a, r.bottom())], Stroke::new(1.0_f32, Color32::from_white_alpha(70)));
                }
                t += d;
                if t >= len || (b - a) < 0.2 && t > 60_000.0 {
                    break 'outer;
                }
            }
            if seq.steps.is_empty() {
                break;
            }
        }
    }
    // fades: the part that isn't fully on is darker, under a ramp line
    let (fi, fo) = (clip.fade_in_ms as f32 / 1000.0 * zoom, clip.fade_out_ms as f32 / 1000.0 * zoom);
    let shade = Color32::from_black_alpha(120);
    if fi > 0.5 {
        p.add(egui::Shape::convex_polygon(vec![r.left_top(), pos2(r.left() + fi, r.top()), r.left_bottom()], shade, Stroke::NONE));
        p.line_segment([r.left_bottom(), pos2(r.left() + fi, r.top())], Stroke::new(1.5_f32, Color32::WHITE));
    }
    if fo > 0.5 {
        p.add(egui::Shape::convex_polygon(vec![pos2(r.right() - fo, r.top()), r.right_top(), r.right_bottom()], shade, Stroke::NONE));
        p.line_segment([pos2(r.right() - fo, r.top()), r.right_bottom()], Stroke::new(1.5_f32, Color32::WHITE));
    }
    let name = seq.map(|q| q.name.clone()).unwrap_or_else(|| "(scene gone)".into());
    let painter = p.with_clip_rect(r.shrink(2.0));
    painter.text(r.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, name, bold(11.5), Color32::WHITE);
    if (clip.speed - 1.0).abs() > 0.01 {
        painter.text(r.left_top() + vec2(8.0, 22.0), Align2::LEFT_TOP, format!("{:.2}×", clip.speed), m::font(10.0), Color32::from_white_alpha(200));
    }
    let stroke = if selected { Stroke::new(2.0_f32, Color32::WHITE) } else if hot { Stroke::new(1.0_f32, Color32::from_white_alpha(160)) } else { Stroke::new(1.0_f32, Color32::from_black_alpha(80)) };
    p.rect_stroke(r, 8.0, stroke, StrokeKind::Inside);
    // the grip for making it longer
    p.line_segment([pos2(r.right() - 4.0, r.center().y - 7.0), pos2(r.right() - 4.0, r.center().y + 7.0)], Stroke::new(2.0_f32, Color32::from_white_alpha(130)));
}

/// The menu of clip `c` on track `k`: its scene (edit, rename), the clip (fades, copy, remove from the show).
fn clip_menu(ui: &mut Ui, e: &mut Engine, sp: &mut ShowsPanel, cur: usize, k: usize, c: usize) {
    let Some(clip) = e.show.timelines.get(cur).and_then(|t| t.tracks.get(k)).and_then(|t| t.clips.get(c)).copied() else {
        ui.close_menu();
        return;
    };
    ui.set_min_width(230.0);
    sp.sel = vec![(k, c)];
    let name = e.show.sequences.get(clip.scene).map(|q| q.name.clone()).unwrap_or_default();
    ui.label(egui::RichText::new("Clip of the scene").size(11.0).color(muted()));
    ui.label(egui::RichText::new(&name).font(bold(13.5)).color(ink()));
    if ui.button("Edit the scene's steps…").clicked() {
        super::manage::request(ui.ctx(), super::manage::Act::EditScene(clip.scene));
        ui.close_menu();
    }
    if let Some(q) = e.show.sequences.get_mut(clip.scene) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Scene name").size(12.0).color(muted()));
            super::manage::name_field(ui, &mut q.name, 160.0);
        });
    }
    ui.separator();
    let set = |e: &mut Engine, f: &dyn Fn(&mut Clip)| {
        if let Some(cl) = e.show.timelines[cur].tracks[k].clips.get_mut(c) {
            f(cl);
        }
    };
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Fade in").size(12.0).color(muted()));
        for s in [0u32, 500, 1000, 2000] {
            if super::manage::choice(ui, clip.fade_in_ms == s, &format!("{:.1} s", s as f32 / 1000.0)) {
                set(e, &|cl: &mut Clip| cl.fade_in_ms = s.min(cl.len_ms.saturating_sub(cl.fade_out_ms)));
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Fade out").size(12.0).color(muted()));
        for s in [0u32, 500, 1000, 2000] {
            if super::manage::choice(ui, clip.fade_out_ms == s, &format!("{:.1} s", s as f32 / 1000.0)) {
                set(e, &|cl: &mut Clip| cl.fade_out_ms = s.min(cl.len_ms.saturating_sub(cl.fade_in_ms)));
            }
        }
    });
    if ui.button("Duplicate (right after it)").clicked() {
        let tl = &mut e.show.timelines[cur];
        let mut copy = clip;
        copy.start_ms = clip.end_ms();
        tl.tracks[k].clips.push(copy);
        tl.tracks[k].clips.sort_by_key(|x| x.start_ms);
        sp.sel.clear();
        ui.close_menu();
    }
    ui.separator();
    if ui.add(egui::Button::new(egui::RichText::new("Remove from this show").color(themed(RED)))).on_hover_text("The scene itself stays").clicked() {
        e.show.timelines[cur].tracks[k].clips.remove(c);
        sp.sel.clear();
        ui.close_menu();
    }
}

/// The drag ended: a moved clip changes track if it was dropped on another one; clips stay in time order.
fn finish_drag(e: &mut Engine, sp: &mut ShowsPanel, cur: usize, d: Drag) {
    sp.drag = None;
    let tl = &mut e.show.timelines[cur];
    let picked: Vec<Clip> = sp.sel.iter().filter_map(|&(k, c)| tl.tracks.get(k).and_then(|t| t.clips.get(c)).copied()).collect();
    let mut moved_to = None;
    if d.kind == DragKind::Move && d.to_track != d.track && d.to_track < tl.tracks.len() {
        if d.clip < tl.tracks[d.track].clips.len() {
            let clip = tl.tracks[d.track].clips.remove(d.clip);
            tl.tracks[d.to_track].clips.push(clip);
            moved_to = Some((d.to_track, clip));
        }
    }
    for t in &mut tl.tracks {
        t.clips.sort_by_key(|c| c.start_ms);
    }
    // find the selected clips again where they are now
    let mut sel = Vec::new();
    for c in picked {
        for (k, t) in tl.tracks.iter().enumerate() {
            if let Some(i) = t.clips.iter().position(|x| *x == c) {
                sel.push((k, i));
                break;
            }
        }
    }
    if let Some((k, c)) = moved_to {
        if let Some(i) = tl.tracks[k].clips.iter().position(|x| *x == c) {
            sel = vec![(k, i)];
        }
    }
    sp.sel = sel;
}

/// Add scene `scene` to track `k` at `at` ms (None: after the track's last clip), one round long (at least 1 s).
fn add_clip(e: &mut Engine, sp: &mut ShowsPanel, cur: usize, k: usize, scene: usize, at: Option<u32>) {
    let len = e.show.sequences.get(scene).map(scene_ms).unwrap_or(1000).max(1000);
    let tl = &mut e.show.timelines[cur];
    if tl.tracks.is_empty() {
        tl.tracks.push(Track::named("Track 1"));
    }
    let k = k.min(tl.tracks.len() - 1);
    let start = at.unwrap_or_else(|| tl.tracks[k].clips.iter().map(|c| c.end_ms()).max().unwrap_or(0));
    let clip = Clip::new(scene, start, len);
    tl.tracks[k].clips.push(clip);
    tl.tracks[k].clips.sort_by_key(|c| c.start_ms);
    let i = tl.tracks[k].clips.iter().position(|c| *c == clip).unwrap_or(0);
    sp.sel = vec![(k, i)];
}

/// What can be done with the selected clips: fades, speed, fit to the beat, duplicate, merge, delete.
fn clip_tools(ui: &mut Ui, e: &mut Engine, sp: &mut ShowsPanel, cur: usize) {
    let sel: Vec<(usize, usize)> = sp.sel.iter().copied().filter(|&(k, c)| e.show.timelines[cur].tracks.get(k).is_some_and(|t| c < t.clips.len())).collect();
    sp.sel = sel.clone();
    m::card(ui, !sel.is_empty(), |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        let Some(&(k0, c0)) = sel.first() else {
            m::hint(ui, "Click a clip on the timeline to fade it, change its speed, copy, merge or delete it. Ctrl+click picks more than one.");
            return;
        };
        let first = e.show.timelines[cur].tracks[k0].clips[c0];
        let name = e.show.sequences.get(first.scene).map(|q| q.name.clone()).unwrap_or_default();
        let beats = first.len_ms as f64 / e.show.timelines[cur].beat_ms();
        let title = if sel.len() == 1 { format!("{name}  ·  {:.1} s  ·  {:.1} beats", first.len_ms as f32 / 1000.0, beats) } else { format!("{} clips selected", sel.len()) };
        ui.label(egui::RichText::new(title).font(bold(14.0)).color(ink()));
        let to_v = |ms: u32| ((ms as f32 / 10_000.0) * 255.0).round().clamp(0.0, 255.0) as u8;
        let of_v = |v: u8| (v as f32 / 255.0 * 10_000.0) as u32;
        let each = |e: &mut Engine, f: &dyn Fn(&mut Clip)| {
            for &(k, c) in &sel {
                if let Some(cl) = e.show.timelines[cur].tracks[k].clips.get_mut(c) {
                    f(cl);
                }
            }
        };
        ui.columns(2, |cols| {
            let out = m::fader(&mut cols[0], ("fade-in", cur), "Fade in", to_v(first.fade_in_ms), &format!("{:.1} s", first.fade_in_ms as f32 / 1000.0), m::ACCENT, false, false);
            if let Some(v) = out.set {
                each(e, &|c: &mut Clip| c.fade_in_ms = of_v(v).min(c.len_ms.saturating_sub(c.fade_out_ms)));
            }
            let out = m::fader(&mut cols[1], ("fade-out", cur), "Fade out", to_v(first.fade_out_ms), &format!("{:.1} s", first.fade_out_ms as f32 / 1000.0), m::ACCENT, false, false);
            if let Some(v) = out.set {
                each(e, &|c: &mut Clip| c.fade_out_ms = of_v(v).min(c.len_ms.saturating_sub(c.fade_in_ms)));
            }
        });
        m::hint(
            ui,
            "Fade in: how long the scene takes to blend in over what's under it (a clip on a lower track, else what the Cue \
             plays, else dark). Fade out: how long it takes to hand back at the end. Brightness, colour mixing and movement \
             blend smoothly; colour wheels, gobos and strobe switch straight away.",
        );
        let sv = (128.0 + 64.0 * first.speed.max(0.05).log2()).round().clamp(0.0, 255.0) as u8;
        let out = m::fader(ui, ("clip-speed", cur), "Speed of the scene", sv, &format!("{:.2}×", first.speed), m::ACCENT, (first.speed - 1.0).abs() > 0.01, true);
        if let Some(v) = out.set {
            let f = 2f32.powf((v as f32 - 128.0) / 64.0);
            each(e, &|c: &mut Clip| c.speed = f);
        }
        if out.release {
            each(e, &|c: &mut Clip| c.speed = 1.0);
        }
        ui.horizontal_wrapped(|ui| {
            if m::pill(ui, "Fit to the beat", false).on_hover_text("Speed up or slow down the scene so one round is a whole number of beats, and the clip ends on a beat").clicked() {
                let tl = &e.show.timelines[cur];
                let fits: Vec<(f32, u32, u32)> = sel
                    .iter()
                    .map(|&(k, c)| {
                        let cl = tl.tracks[k].clips[c];
                        let speed = e.show.sequences.get(cl.scene).map(|q| tl.beat_speed(q)).unwrap_or(1.0);
                        (speed, tl.snap(cl.start_ms as f64), (tl.snap(cl.len_ms as f64)).max(tl.beat_ms() as u32))
                    })
                    .collect();
                for (&(k, c), (speed, start, len)) in sel.iter().zip(fits) {
                    let cl = &mut e.show.timelines[cur].tracks[k].clips[c];
                    cl.speed = speed;
                    cl.start_ms = start;
                    cl.len_ms = len;
                    cl.fit_fades();
                }
            }
            if m::pill(ui, "Duplicate", false).on_hover_text("A copy right after each selected clip").clicked() {
                let tl = &mut e.show.timelines[cur];
                for &(k, c) in &sel {
                    let mut copy = tl.tracks[k].clips[c];
                    copy.start_ms = copy.end_ms();
                    tl.tracks[k].clips.push(copy);
                }
                for t in &mut tl.tracks {
                    t.clips.sort_by_key(|c| c.start_ms);
                }
                sp.sel.clear();
            }
            // picking more clips without the keyboard: the next one on the same track
            let last = sel.iter().filter(|s| s.0 == k0).map(|s| s.1).max().unwrap_or(c0);
            let has_next = last + 1 < e.show.timelines[cur].tracks[k0].clips.len();
            if m::pill_on(ui, "Select the next one too", false, 0.0, has_next).on_hover_text("Adds the next clip on this track (to merge them). Ctrl+click picks any clip.").clicked() {
                sp.sel.push((k0, last + 1));
            }
            let one_track = sel.len() >= 2 && sel.iter().all(|s| s.0 == k0);
            let r = m::pill_on(ui, "Merge into one scene", false, 0.0, one_track);
            if !one_track {
                r.on_hover_text("Select two or more clips on the same track (Ctrl+click).");
            } else if r.on_hover_text("Joins the selected clips, one after the other, into one new scene").clicked() {
                let idx: Vec<usize> = sel.iter().map(|s| s.1).collect();
                let names: Vec<String> = idx
                    .iter()
                    .filter_map(|&c| e.show.timelines[cur].tracks[k0].clips.get(c))
                    .filter_map(|cl| e.show.sequences.get(cl.scene).map(|q| q.name.clone()))
                    .collect();
                let name = if names.len() > 2 { format!("{} + {} more", names[0], names.len() - 1) } else { names.join(" + ") };
                if let Some(seq) = e.show.timelines[cur].merged_scene(k0, &idx, &e.show.sequences, &name) {
                    e.show.sequences.push(seq);
                    let q = e.show.sequences.len() - 1;
                    if let Some(i) = e.show.timelines[cur].replace_with(k0, &idx, q) {
                        sp.sel = vec![(k0, i)];
                    }
                    sp.message = Some((format!("Merged into the new scene \"{name}\"."), false));
                }
            }
            if m::pill(ui, "Delete", false).clicked() {
                let mut by: Vec<(usize, usize)> = sel.clone();
                by.sort_by(|a, b| b.cmp(a));
                for (k, c) in by {
                    e.show.timelines[cur].tracks[k].clips.remove(c);
                }
                sp.sel.clear();
            }
        });
        if let Some((t, warn)) = &sp.message {
            ui.label(egui::RichText::new(t).font(m::font(12.0)).color(themed(if *warn { RED } else { TEAL })));
        }
    });
}

/// Your scenes, to drag onto a track (or click: add to the end of the selected clip's track).
fn palette(ui: &mut Ui, e: &mut Engine, sp: &mut ShowsPanel, cur: usize, pics: &mut assets::Assets, ctx: &egui::Context) {
    m::card(ui, true, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Your scenes").font(bold(14.0)).color(ink()));
            m::hint(ui, "Drag one onto a track, or click it to add it at the end of the selected track.");
        });
        let list: Vec<usize> = (0..e.show.sequences.len()).filter(|&q| !control::is_button_scene(&e.show.sequences[q].name)).collect();
        if list.is_empty() {
            m::hint(ui, "No scenes yet. In Fixture control: set a look, press \"Add as new step\", then \"Save scene\".");
            return;
        }
        let mut add: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for q in list {
                let look = e.show.sequences[q].steps.first().map(|st| control::look_of(e, st, pics, ctx)).unwrap_or((Vec::new(), 0));
                let name = e.show.sequences[q].name.clone();
                let secs = scene_ms(&e.show.sequences[q]) as f32 / 1000.0;
                let steps = e.show.sequences[q].steps.len();
                let id = Id::new(("scene-src", q));
                let dr = ui.dnd_drag_source(id, SceneDrop(q), |ui| live::scene_card(ui, &name, &look, &format!("{steps} step{} · {secs:.1} s", if steps == 1 { "" } else { "s" }), false, None));
                dr.inner.context_menu(|ui| super::manage::scene_menu(ui, e, q));
                if dr.response.clicked() || dr.inner.clicked() {
                    add = Some(q);
                }
            }
        });
        if let Some(q) = add {
            let k = sp.sel.first().map(|s| s.0).unwrap_or(0);
            add_clip(e, sp, cur, k, q, None);
        }
    });
}
