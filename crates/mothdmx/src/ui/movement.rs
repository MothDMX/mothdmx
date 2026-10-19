//! Moves: make the moving heads dance. Pick a pattern (25 built in, or draw your own), shape it (size, speed or a
//! tempo, stretch, turn, direction), spread it over several lights (offset round the pattern, every other one
//! mirrored, left to right in the room), keep them out of places they shouldn't light (red keep-out areas: the wall
//! behind them, a window, the audience) and save it as a scene for shows (pan and tilt only, so it goes on a track
//! over colour scenes).
//!
//! The pattern runs live through the same shape player as the Fixture control panel (`windows::tick_shapes`); the
//! settings live in `WindowStates`. Keep-out areas are saved on each light (`PatchedFixture::keep_out`) and the
//! engine holds every output out of them (`moves::guard`).

use super::control::{self, Mover};
use super::live;
use super::modern as m;
use super::theme::*;
use super::windows::{self, WindowStates};
use super::{App, MainView};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use mothdmx_core::beam;
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{ChannelRole as R, Zone};
use mothdmx_core::moves::{self as mv, Direction, Pattern, PatternRef, Preset, ZONE_EDGE};
use std::time::Instant;

/// A colour per light, for its path and dot.
const LIGHT_COLS: [Color32; 6] = [
    Color32::from_rgb(0x3F, 0xD0, 0xF0),
    Color32::from_rgb(0xFF, 0x9F, 0x40),
    Color32::from_rgb(0xF0, 0x6E, 0xE0),
    Color32::from_rgb(0x9C, 0xE8, 0x5A),
    Color32::from_rgb(0xFF, 0xE0, 0x5A),
    Color32::from_rgb(0xA8, 0x8C, 0xFF),
];
const ZONE_RED: Color32 = Color32::from_rgba_premultiplied(0x78, 0x10, 0x16, 0x78);

/// Drawing a pattern of your own.
struct Editor {
    pts: Vec<[f32; 2]>,
    click: bool,
    closed: bool,
    smooth: bool,
    name: String,
    /// Changing one of the location's patterns (saving replaces it).
    replace: Option<usize>,
}

/// The Moves tab's own state.
pub struct MovesPanel {
    drawing_zone: bool,
    zone_pts: Vec<[f32; 2]>,
    editor: Option<Editor>,
    bpm: f32,
    taps: Vec<Instant>,
    /// Beats per round when synced to the tempo (0 = not synced).
    beats: u32,
    scene_name: String,
    steps: usize,
    saved: bool,
    message: Option<(String, bool)>,
    t0: Instant,
}

impl MovesPanel {
    /// Pattern `k` was deleted: the one open in the drawing area keeps saving over itself (or becomes a new one when it
    /// was the one deleted).
    pub fn pattern_removed(&mut self, k: usize) {
        if let Some(ed) = &mut self.editor {
            ed.replace = match ed.replace {
                Some(j) if j == k => None,
                Some(j) if j > k => Some(j - 1),
                other => other,
            };
        }
    }

    /// Open the drawing area with a pattern to change; `replace` = the location's pattern it saves over.
    pub fn edit_pattern(&mut self, name: &str, pts: Vec<[f32; 2]>, closed: bool, smooth: bool, replace: Option<usize>) {
        self.editor = Some(Editor { pts, click: false, closed, smooth, name: name.into(), replace });
    }
}

impl Default for MovesPanel {
    fn default() -> Self {
        MovesPanel {
            drawing_zone: false,
            zone_pts: Vec::new(),
            editor: None,
            bpm: 120.0,
            taps: Vec::new(),
            beats: 0,
            scene_name: String::new(),
            steps: 16,
            saved: false,
            message: None,
            t0: Instant::now(),
        }
    }
}

/// The pattern's path in `r`, and a dot going round it at `phase`.
fn paint_pattern(p: &egui::Painter, r: Rect, point: &dyn Fn(f32) -> (f32, f32), phase: f32, col: Color32) {
    let c = r.center();
    let k = r.width().min(r.height()) / 2.0 - 6.0;
    let at = |q: (f32, f32)| c + vec2(q.0.clamp(-1.3, 1.3), q.1.clamp(-1.3, 1.3)) * k;
    let pts: Vec<Pos2> = (0..=96).map(|i| at(point(i as f32 / 96.0))).collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.6_f32, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 170))));
    p.circle_filled(at(point(phase)), 3.5, Color32::WHITE);
}

/// A pattern as a tile: its path with a dot going round, and its name.
fn pattern_tile(ui: &mut Ui, name: &str, selected: bool, phase: f32, point: &dyn Fn(f32) -> (f32, f32)) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(86.0, 92.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 10.0, control::PAD_BG);
    let art = Rect::from_min_max(r.min + vec2(6.0, 4.0), pos2(r.right() - 6.0, r.bottom() - 20.0));
    paint_pattern(p, art, point, phase, control::PAD_DOT);
    let g = m::clipped(ui, name, m::font(11.0), Color32::WHITE, r.width() - 8.0);
    p.galley(pos2(r.center().x - g.size().x / 2.0, r.bottom() - 17.0), g, Color32::WHITE);
    let stroke = if selected {
        Stroke::new(3.0_f32, m::ACCENT)
    } else if resp.hovered() {
        Stroke::new(1.5_f32, m::ACCENT)
    } else {
        Stroke::new(1.0_f32, Color32::from_black_alpha(40))
    };
    p.rect_stroke(r, 10.0, stroke, StrokeKind::Inside);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Keep-out areas on a "where it points" disc (middle `c`, radius `rad` = `edge` degrees), filled red.
pub(super) fn paint_zones(p: &egui::Painter, c: Pos2, rad: f32, edge: f32, zones: &[Vec<Zone>]) {
    if zones.is_empty() {
        return;
    }
    let cell = (rad / 45.0).clamp(3.0, 6.0);
    let mut mesh = egui::Mesh::default();
    let n = (2.0 * rad / cell).ceil() as i32;
    for iy in 0..n {
        for ix in 0..n {
            let q = pos2(c.x - rad + (ix as f32 + 0.5) * cell, c.y - rad + (iy as f32 + 0.5) * cell);
            let v = (q - c) / rad;
            if v.length() > 1.0 {
                continue;
            }
            let zp = (v.x * edge / ZONE_EDGE, v.y * edge / ZONE_EDGE);
            if zones.iter().any(|z| mv::in_zones(z, zp)) {
                mesh.add_colored_rect(Rect::from_center_size(q, vec2(cell, cell)), ZONE_RED);
            }
        }
    }
    p.add(mesh);
    // a clean round rim instead of the cells' steps
    p.circle_stroke(c, rad + cell, Stroke::new(cell * 2.0, control::PAD_BG));
    p.circle_stroke(c, rad, Stroke::new(1.5_f32, Color32::from_rgb(0xC0, 0x40, 0x48)));
}

/// Seconds per round <-> a fader value (log scale: 0.5 s .. 60 s, faster to the right).
fn speed_v(ms: u32) -> u8 {
    let s = (ms as f32 / 1000.0).clamp(0.5, 60.0);
    ((1.0 - (s / 0.5).ln() / (120.0f32).ln()) * 255.0).round() as u8
}

fn speed_ms(v: u8) -> u32 {
    (0.5 * 120.0f32.powf(1.0 - v as f32 / 255.0) * 1000.0) as u32
}

pub fn panel(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let mut go: Option<MainView> = None;
    let mut open_control = false;
    {
        let mut e = app.rt.engine.lock().unwrap();
        let s = &mut app.st;
        let mp = &mut app.moves;
        live::header(
            ui,
            "Moves",
            "Make your moving heads dance: pick a pattern, shape it, spread it over your lights, keep them out of places they shouldn't light, then save it as a scene for your shows.",
        );
        let movers = control::movers(&e);
        let steps = [
            m::WorkStep { title: "Pick your moving heads", hint: "Click them on the Lights tab, or \"All moving heads\" below.", done: !movers.is_empty() },
            m::WorkStep { title: "Pick a pattern", hint: "Tap one below and press Start, or draw your own.", done: s.shape_on || mp.saved },
            m::WorkStep { title: "Shape and spread it", hint: "Size, speed, stretch. With several lights, spread them round it.", done: mp.saved || (s.shape_on && (s.shape_spread > 0.0 || movers.len() < 2)) },
            m::WorkStep { title: "Save it as a scene", hint: "Then drag it onto a track in Shows, above your colours.", done: mp.saved },
        ];
        if m::workflow(ui, &steps) == Some(0) {
            go = Some(MainView::Lights);
        }
        ui.add_space(4.0);
        // quick ways to pick moving heads
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.label(egui::RichText::new(format!("{} moving head{} selected", movers.len(), if movers.len() == 1 { "" } else { "s" })).font(bold(13.0)).color(ink()));
            let heads: Vec<u32> = e.show.patch.iter().filter(|f| e.show.def_of(f).find(R::Pan).is_some() || e.show.def_of(f).find(R::Tilt).is_some()).map(|f| f.id).collect();
            if m::pill_on(ui, "All moving heads", false, 0.0, !heads.is_empty()).clicked() {
                e.selected = heads.iter().copied().collect();
            }
            for g in 0..e.show.groups.len() {
                let name = e.show.groups[g].name.clone();
                if m::pill(ui, &name, false).on_hover_text("Group").clicked() {
                    e.select_group(g);
                }
            }
        });
        ui.add_space(4.0);
        gallery(ui, &mut e, s, mp);
        ui.add_space(8.0);
        let wide = ui.available_width() >= 900.0;
        let side = 380.0;
        if wide {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - side - 12.0);
                    stage_card(ui, &mut e, s, mp, &movers);
                });
                ui.vertical(|ui| {
                    ui.set_width(side);
                    settings(ui, &mut e, s, mp, &movers, &mut go);
                });
            });
        } else {
            stage_card(ui, &mut e, s, mp, &movers);
            ui.add_space(8.0);
            settings(ui, &mut e, s, mp, &movers, &mut go);
        }
        ui.add_space(8.0);
        keep_out_card(ui, &mut e, mp, &movers, &mut open_control);
        if s.shape_on || mp.editor.is_some() {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
    if let Some(v) = go {
        app.view = v;
    }
    if open_control {
        app.control.show_section(control::Section::Move);
    }
}

/// Every pattern as a moving picture: the built-in ones by group, the user's own, and "Draw your own".
fn gallery(ui: &mut Ui, e: &mut Engine, s: &mut WindowStates, mp: &mut MovesPanel) {
    let phase = (mp.t0.elapsed().as_secs_f32() / 3.0).fract();
    m::card(ui, true, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Patterns").font(bold(16.0)).color(ink()));
            m::hint(ui, "Tap one to use it. The dot shows how the light goes round.");
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (i, (name, _)) in mv::BUILTINS.iter().enumerate() {
                let point = |ph: f32| mv::builtin_point(i, ph);
                let r = pattern_tile(ui, name, s.shape == PatternRef::Builtin(i), phase, &point);
                r.context_menu(|ui| super::manage::pattern_menu(ui, e, PatternRef::Builtin(i)));
                if r.clicked() {
                    s.shape = PatternRef::Builtin(i);
                }
            }
            for i in 0..e.show.patterns.len() {
                let pat = e.show.patterns[i].clone();
                let point = |ph: f32| pat.point(ph);
                let r = pattern_tile(ui, &pat.name, s.shape == PatternRef::Custom(i), phase, &point).on_hover_text("Your own pattern. Right-click: change, rename, delete…");
                r.context_menu(|ui| super::manage::pattern_menu(ui, e, PatternRef::Custom(i)));
                if r.clicked() {
                    s.shape = PatternRef::Custom(i);
                }
            }
            // draw your own
            let (r, resp) = ui.allocate_exact_size(vec2(86.0, 92.0), Sense::click());
            let p = ui.painter();
            let open = mp.editor.is_some();
            p.rect_filled(r, 10.0, if open || resp.hovered() { accent_soft() } else { bg() });
            p.extend(egui::Shape::dashed_line(&control::rounded_path(r.shrink(1.0), 9.0), Stroke::new(1.5_f32, m::ACCENT), 5.0, 4.0));
            p.text(r.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, "+", bold(22.0), m::ACCENT);
            p.text(r.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, "Draw your own", m::font(10.5), accent_dark());
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                mp.editor = Some(Editor { pts: Vec::new(), click: false, closed: true, smooth: true, name: format!("My pattern {}", e.show.patterns.len() + 1), replace: None });
            }
        });
    });
}

/// The big map of where the lights point: keep-out areas in red, each light's path in its colour, the dots. Drag to
/// aim (the pattern goes round where they point), or draw a keep-out area. The pattern editor takes its place while
/// drawing a pattern.
fn stage_card(ui: &mut Ui, e: &mut Engine, s: &mut WindowStates, mp: &mut MovesPanel, movers: &[Mover]) {
    m::card(ui, true, |ui| {
        if mp.editor.is_some() {
            editor(ui, e, s, mp);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            let can = !movers.is_empty();
            let r = m::action_on(ui, if s.shape_on { "■ Stop" } else { "▶ Start" }, !s.shape_on, can);
            if !can {
                r.on_hover_text("Pick your moving heads first (step 1).");
            } else if r.clicked() {
                s.shape_on = !s.shape_on;
            }
            ui.label(egui::RichText::new(s.shape.name(&e.show.patterns)).font(bold(15.0)).color(ink()));
            if m::pill(ui, "Surprise me", false).on_hover_text("A random pattern, size, speed and spread").clicked() {
                surprise(s);
            }
        });
        let size = ui.available_width().min(460.0);
        map(ui, e, s, mp, movers, size);
        m::hint(
            ui,
            if mp.drawing_zone {
                "Drawing a keep-out area: hold the mouse down and draw round the area the lights must never point into, then let go."
            } else {
                "The middle is straight up, the dashed ring is level with the walls, the front of the room is at the top. Drag to aim: the pattern goes round where the lights point."
            },
        );
    });
}

/// A random pattern and settings, for ideas.
fn surprise(s: &mut WindowStates) {
    let mut seed = Instant::now().elapsed().as_nanos() as u64 ^ (std::process::id() as u64) << 17 ^ (s.shape_ms as u64).wrapping_mul(0x9E37_79B9);
    let mut rnd = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1)) as usize
    };
    s.shape = PatternRef::Builtin(rnd(mv::BUILTINS.len() as u64));
    s.shape_size = [40u8, 55, 70, 90, 110][rnd(5)];
    s.shape_ms = [2000u32, 3000, 4000, 6000, 8000][rnd(5)];
    s.shape_spread = [0.0, 0.25, 0.5, 1.0][rnd(4)];
    s.shape_mirror = rnd(2) == 1;
    s.shape_dir = [Direction::Forward, Direction::Backward, Direction::BackAndForth][rnd(3)];
    s.shape_rot = [0.0, 0.0, 45.0, 90.0][rnd(4)];
    s.shape_on = true;
}

fn map(ui: &mut Ui, e: &mut Engine, s: &mut WindowStates, mp: &mut MovesPanel, movers: &[Mover], size: f32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 10.0, control::PAD_BG);
    let edge = movers.iter().map(|m| m.range.tilt / 2.0).fold(90.0, f32::max);
    let c = rect.center();
    let rad = rect.width() / 2.0 - 12.0;
    let to_screen = |q: (f32, f32)| c + vec2(q.0, q.1) * rad;
    p.circle_filled(c, rad, Color32::from_rgb(0x1D, 0x28, 0x35));
    let level = rad * 90.0 / edge;
    p.circle_filled(c, level, Color32::from_rgb(0x2B, 0x3C, 0x50));
    for deg in [30.0, 60.0, 120.0] {
        if deg < edge {
            p.circle_stroke(c, rad * deg / edge, Stroke::new(1.0_f32, control::PAD_LINE));
        }
    }
    p.line_segment([c - vec2(rad, 0.0), c + vec2(rad, 0.0)], Stroke::new(1.0_f32, control::PAD_LINE));
    p.line_segment([c - vec2(0.0, rad), c + vec2(0.0, rad)], Stroke::new(1.0_f32, control::PAD_LINE));
    // keep-out areas of the selected lights, in red
    let zones: Vec<Vec<Zone>> = movers.iter().filter_map(|m| e.show.fixture(m.id)).map(|f| f.keep_out.clone()).filter(|z| !z.is_empty()).collect();
    paint_zones(&p, c, rad, edge, &zones);
    let ring: Vec<Pos2> = (0..=96).map(|i| c + egui::Vec2::angled(i as f32 / 96.0 * std::f32::consts::TAU) * level).collect();
    p.extend(egui::Shape::dashed_line(&ring, Stroke::new(1.5_f32, Color32::from_rgb(0x6A, 0x85, 0xA0)), 6.0, 5.0));
    p.text(c - vec2(0.0, rad - 4.0), Align2::CENTER_TOP, "Front", m::font(11.5), Color32::from_rgb(0xB8, 0xC6, 0xD4));
    let centre = match control::middle_is(movers) {
        Some("up") => "Ceiling",
        Some(_) => "Floor",
        None => "Straight out",
    };
    p.text(c + vec2(0.0, 21.0), Align2::CENTER_TOP, centre, m::font(11.0), control::PAD_TEXT);
    p.text(c + vec2(4.0, level - 4.0), Align2::LEFT_BOTTOM, "Walls", m::font(11.0), control::PAD_TEXT);
    // each light's path round the pattern (where it will go), in its own colour, and where it points now
    let fx = windows::move_fx(s);
    let order = windows::move_order(e, s);
    let n = order.len().max(1);
    let customs = e.show.patterns.clone();
    for (k, m) in movers.iter().enumerate().take(12) {
        let i = order.iter().position(|id| *id == m.id).unwrap_or(k);
        let col = LIGHT_COLS[i % LIGHT_COLS.len()];
        let Some(f) = e.show.fixture(m.id) else { continue };
        let (mount, zones) = (f.mount, f.keep_out.clone());
        let disc = m.disc(edge);
        let mut run = s.shape_runs.get(&m.id).filter(|_| s.shape_on).map(|r| r.0.clone()).unwrap_or_else(|| beam::ShapeRun::new(m.at));
        let steps = (120.0 * fx.cycle()) as usize;
        let point = |ph: f32| fx.point(&customs, i, n, ph);
        let rdisc = beam::Disc::mounted(90.0, &mount);
        let pts: Vec<Pos2> = (0..steps)
            .map(|_| {
                let a = run.step_with(&rdisc, &point, fx.size, 1.0 / 120.0, m.range);
                let a = mv::keep_out_angles(&mount, &zones, m.range, a);
                run.last = a;
                to_screen(disc.point(beam::direction(a)))
            })
            .collect();
        let stroke = Stroke::new(if s.shape_on { 2.0_f32 } else { 1.4_f32 }, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), if s.shape_on { 190 } else { 120 }));
        if s.shape_on {
            p.add(egui::Shape::line(pts, stroke));
        } else {
            p.extend(egui::Shape::dashed_line(&pts, stroke, 5.0, 4.0));
        }
        let dot = to_screen(disc.point(m.facing()));
        p.circle_filled(dot, 7.0, col);
        p.circle_stroke(dot, 7.0, Stroke::new(1.5_f32, Color32::WHITE));
        p.text(dot, Align2::CENTER_CENTER, format!("{}", i + 1), bold(9.0), Color32::from_rgb(0x10, 0x18, 0x22));
    }
    if movers.is_empty() {
        p.text(c, Align2::CENTER_CENTER, "Pick your moving heads first", m::font(13.0), control::PAD_TEXT);
    }
    // a keep-out area being drawn
    if mp.drawing_zone {
        let pts: Vec<Pos2> = mp.zone_pts.iter().map(|q| to_screen((q[0] * ZONE_EDGE / edge, q[1] * ZONE_EDGE / edge))).collect();
        if pts.len() > 1 {
            p.add(egui::Shape::closed_line(pts, Stroke::new(2.0_f32, Color32::from_rgb(0xFF, 0x50, 0x50))));
        }
        p.rect_stroke(rect, 10.0, Stroke::new(2.0_f32, Color32::from_rgb(0xFF, 0x50, 0x50)), StrokeKind::Inside);
    }
    // input
    let pointer = resp.interact_pointer_pos();
    if mp.drawing_zone {
        if resp.drag_started() {
            mp.zone_pts.clear();
        }
        if let Some(q) = pointer.filter(|_| resp.dragged()) {
            let v = (q - c) / rad;
            let zp = [v.x * edge / ZONE_EDGE, v.y * edge / ZONE_EDGE];
            if mp.zone_pts.last().is_none_or(|l| (l[0] - zp[0]).hypot(l[1] - zp[1]) > 0.008) {
                mp.zone_pts.push(zp);
            }
        }
        if resp.drag_stopped() {
            if mp.zone_pts.len() >= 3 {
                let zone = Zone::Area(std::mem::take(&mut mp.zone_pts));
                for m in movers {
                    if let Some(f) = e.show.patch.iter_mut().find(|f| f.id == m.id) {
                        f.keep_out.push(zone.clone());
                    }
                }
                mp.message = Some(("Keep-out area added. The lights now stay out of it.".into(), false));
            }
            mp.zone_pts.clear();
            mp.drawing_zone = false;
        }
        resp.on_hover_cursor(egui::CursorIcon::Crosshair);
    } else {
        if let Some(q) = pointer.filter(|_| resp.is_pointer_button_down_on()) {
            let mut v = (q - c) / rad;
            if v.length() > 1.0 {
                v = v.normalized();
            }
            control::aim_dir(e, s, (v.x, v.y), edge);
        }
        resp.on_hover_text("Drag to aim every selected light. The pattern goes round where they point.").on_hover_cursor(egui::CursorIcon::Crosshair);
    }
}

/// Size, speed (or a tempo), stretch, turn, direction, spreading over the lights, and saving as a scene.
fn settings(ui: &mut Ui, e: &mut Engine, s: &mut WindowStates, mp: &mut MovesPanel, movers: &[Mover], go: &mut Option<MainView>) {
    m::card(ui, true, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        ui.label(egui::RichText::new("Shape it").font(bold(16.0)).color(ink()));
        let across = (windows::shape_degrees(s.shape_size) * 2.0).round();
        let out = m::fader(ui, "mv-size", "Size", s.shape_size, &format!("{across}° across"), m::ACCENT, false, false);
        if let Some(v) = out.set {
            s.shape_size = v.max(4);
        }
        let out = m::fader(ui, "mv-speed", "Speed", speed_v(s.shape_ms), &format!("{:.1} s per round", s.shape_ms as f32 / 1000.0), m::ACCENT, false, false);
        if let Some(v) = out.set {
            s.shape_ms = speed_ms(v);
            mp.beats = 0;
        }
        // or in time with the music
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            ui.label(egui::RichText::new("To the beat").font(m::font(12.0)).color(muted()));
            for b in [0u32, 1, 2, 4, 8, 16] {
                let label = if b == 0 { "off".to_string() } else { format!("{b}") };
                if m::pill_sized(ui, &label, mp.beats == b, 30.0).on_hover_text(if b == 0 { "Free speed" } else { "Beats per round" }).clicked() {
                    mp.beats = b;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            ui.add(egui::DragValue::new(&mut mp.bpm).range(40.0..=220.0).speed(0.5).max_decimals(1).suffix(" BPM"));
            if m::pill(ui, "Tap", false).on_hover_text("Tap along with the music").clicked() {
                let now = Instant::now();
                mp.taps.retain(|t| now.duration_since(*t).as_secs_f32() < 2.5);
                mp.taps.push(now);
                if mp.taps.len() >= 3 {
                    let span = now.duration_since(mp.taps[0]).as_secs_f32() / (mp.taps.len() - 1) as f32;
                    if span > 0.2 {
                        mp.bpm = (60.0 / span * 2.0).round() / 2.0;
                    }
                }
                if mp.beats == 0 {
                    mp.beats = 4;
                }
            }
        });
        if mp.beats > 0 {
            s.shape_ms = (mp.beats as f32 * 60_000.0 / mp.bpm.max(20.0)) as u32;
        }
        m::sub_heading(ui, "Stretch and turn");
        let pct = |v: f32| ((v / 2.0) * 255.0).round().clamp(0.0, 255.0) as u8;
        let out = m::fader(ui, "mv-w", "Wide", pct(s.shape_w), &format!("{:.0}%", s.shape_w * 100.0), m::ACCENT, (s.shape_w - 1.0).abs() > 0.01, false);
        if let Some(v) = out.set {
            s.shape_w = (v as f32 / 255.0 * 2.0).max(0.05);
        }
        if out.release {
            s.shape_w = 1.0;
        }
        let out = m::fader(ui, "mv-h", "High", pct(s.shape_h), &format!("{:.0}%", s.shape_h * 100.0), m::ACCENT, (s.shape_h - 1.0).abs() > 0.01, false);
        if let Some(v) = out.set {
            s.shape_h = (v as f32 / 255.0 * 2.0).max(0.05);
        }
        if out.release {
            s.shape_h = 1.0;
        }
        let rv = ((s.shape_rot + 180.0) / 360.0 * 255.0).round().clamp(0.0, 255.0) as u8;
        let out = m::fader(ui, "mv-rot", "Turn", rv, &format!("{:.0}°", s.shape_rot), m::ACCENT, s.shape_rot.abs() > 0.5, true);
        if let Some(v) = out.set {
            s.shape_rot = (v as f32 / 255.0 * 360.0 - 180.0).round();
        }
        if out.release {
            s.shape_rot = 0.0;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for (d, name) in [(Direction::Forward, "Forwards"), (Direction::Backward, "Backwards"), (Direction::BackAndForth, "Back and forth")] {
                if m::pill(ui, name, s.shape_dir == d).clicked() {
                    s.shape_dir = d;
                }
            }
        });
        m::sub_heading(ui, "Several lights");
        let several = movers.len() >= 2;
        ui.add_enabled_ui(several, |ui| {
            let sv = (s.shape_spread * 255.0).round() as u8;
            let text = match s.shape_spread {
                x if x <= 0.001 => "all together".to_string(),
                x if x >= 0.999 => "evenly round".to_string(),
                x => format!("{:.0}%", x * 100.0),
            };
            let out = m::fader(ui, "mv-spread", "Spread round the pattern", sv, &text, m::ACCENT, false, false);
            if let Some(v) = out.set {
                s.shape_spread = v as f32 / 255.0;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                if m::pill(ui, "Mirror every other one", s.shape_mirror).on_hover_text("Lights 2, 4, 6… go the mirror way: nice in pairs").clicked() {
                    s.shape_mirror = !s.shape_mirror;
                }
                if m::pill(ui, "As selected", !s.shape_lr).clicked() {
                    s.shape_lr = false;
                }
                if m::pill(ui, "Left to right", s.shape_lr).on_hover_text("In the order they stand in the room (3D stage): waves go across").clicked() {
                    s.shape_lr = true;
                }
            });
        })
        .response
        .on_disabled_hover_text("Pick two or more moving heads to spread a pattern over them.");
        if let PatternRef::Custom(ci) = s.shape {
            if m::pill(ui, "Delete this pattern…", false).clicked() {
                super::manage::request(ui.ctx(), super::manage::Act::Delete(super::manage::Target::Pattern(ci)));
            }
        }
        // save as a scene
        m::sub_heading(ui, "Save it as a scene");
        if mp.scene_name.trim().is_empty() || mp.scene_name.starts_with("Moves: ") {
            mp.scene_name = format!("Moves: {}", s.shape.name(&e.show.patterns));
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut mp.scene_name).desired_width(ui.available_width()));
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            ui.label(egui::RichText::new("Smoothness").font(m::font(12.0)).color(muted()));
            for (n, name) in [(8usize, "rough"), (16, "smooth"), (32, "very smooth")] {
                if m::pill(ui, name, mp.steps == n).on_hover_text(format!("{n} steps per round")).clicked() {
                    mp.steps = n;
                }
            }
        });
        let can = !movers.is_empty();
        let r = m::action_on(ui, "Save as a scene", true, can);
        if !can {
            r.on_hover_text("Pick your moving heads first.");
        } else if r.on_hover_text("Records the movement (pan and tilt only) as a scene you can play, and put in shows").clicked() {
            let ids = windows::move_order(e, s);
            let fx = windows::move_fx(s);
            // while the pattern runs, the middle is where it goes round, not where the lights are now
            let centre = |id: u32| -> Option<(f32, f32)> {
                let (run, _) = s.shape_runs.get(&id).filter(|_| s.shape_on)?;
                let f = e.show.fixture(id)?;
                let r = beam::Range::of(e.show.def_of(f));
                Some(r.positions(beam::aim(run.centre, r, run.last)))
            };
            let seq = mv::bake(e, &ids, &fx, mp.steps, mp.scene_name.trim(), &centre);
            e.show.sequences.push(seq);
            let q = e.show.sequences.len() - 1;
            // the lights hand over to the scene: the live movement stops and lets go of their pan and tilt (they sit
            // above scenes), and the scene plays, so they keep moving and it shows it works
            s.shape_on = false;
            s.shape_runs.retain(|id, _| !ids.contains(id));
            for &id in &ids {
                let Some(f) = e.show.fixture(id) else { continue };
                let chans: Vec<usize> = [R::Pan, R::PanFine, R::Tilt, R::TiltFine].iter().filter_map(|r| e.show.def_of(f).find(*r)).collect();
                for c in chans {
                    if let Some(slot) = e.fixture_slot(id, c) {
                        e.programmer.remove(&slot);
                    }
                }
            }
            e.play_scene(q);
            mp.saved = true;
            mp.message = Some((
                format!("Saved \"{}\": the lights play it now (tap it in Live to stop). In Shows, drag it onto a track above your colour scenes.", mp.scene_name.trim()),
                false,
            ));
        }
        if let Some((t, warn)) = &mp.message {
            ui.label(egui::RichText::new(t).font(m::font(12.0)).color(themed(if *warn { RED } else { TEAL })));
            if mp.saved && m::pill(ui, "Go to Shows", false).clicked() {
                *go = Some(MainView::Shows);
            }
        }
    });
}

/// Keep-out areas of the selected lights: presets for walls and "not past level", draw your own, clear.
fn keep_out_card(ui: &mut Ui, e: &mut Engine, mp: &mut MovesPanel, movers: &[Mover], open_control: &mut bool) {
    m::card(ui, true, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Keep-out areas").font(bold(16.0)).color(ink()));
            m::hint(ui, "for the selected moving heads");
        });
        m::hint(
            ui,
            "Your lights never point into a red area. Anything that would (a pattern, a scene, a show, the Live tab) slides along its edge instead. \
             For the walls to be the right way round, set each light's front first.",
        );
        let n = movers.len();
        let zones: Vec<Vec<Zone>> = movers.iter().filter_map(|m| e.show.fixture(m.id)).map(|f| f.keep_out.clone()).collect();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for pr in Preset::ALL {
                let z = pr.zone();
                let all = n > 0 && zones.iter().all(|zs| zs.contains(&z));
                let r = m::pill_on(ui, pr.label(), all, 0.0, n > 0);
                if r.clicked() {
                    for m in movers {
                        if let Some(f) = e.show.patch.iter_mut().find(|f| f.id == m.id) {
                            if all {
                                f.keep_out.retain(|x| *x != z);
                            } else if !f.keep_out.contains(&z) {
                                f.keep_out.push(z.clone());
                            }
                        }
                    }
                }
            }
            if m::pill_on(ui, if mp.drawing_zone { "Drawing… (draw on the map)" } else { "Draw an area" }, mp.drawing_zone, 0.0, n > 0)
                .on_hover_text("Draw round an area on the map above: a window, the audience, a mirror…")
                .clicked()
            {
                mp.drawing_zone = !mp.drawing_zone;
                mp.zone_pts.clear();
            }
            let any = zones.iter().any(|z| !z.is_empty());
            if m::pill_on(ui, "Clear all", false, 0.0, any).clicked() {
                for m in movers {
                    if let Some(f) = e.show.patch.iter_mut().find(|f| f.id == m.id) {
                        f.keep_out.clear();
                    }
                }
            }
            if m::pill(ui, "Set the front…", false).on_hover_text("Fixture control → Movement → Where this light is").clicked() {
                *open_control = true;
            }
        });
        let counts: Vec<String> = movers
            .iter()
            .filter_map(|m| e.show.fixture(m.id))
            .filter(|f| !f.keep_out.is_empty())
            .map(|f| format!("{}: {}", f.label, f.keep_out.len()))
            .collect();
        if !counts.is_empty() {
            m::hint(ui, &format!("Areas: {}", counts.join("  ·  ")));
        }
    });
}

/// Drawing a pattern of your own: with the mouse (freehand) or point by point, as a loop or there and back.
fn editor(ui: &mut Ui, e: &mut Engine, s: &mut WindowStates, mp: &mut MovesPanel) {
    let t = mp.t0.elapsed().as_secs_f32();
    let Some(ed) = mp.editor.as_mut() else { return };
    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
    ui.label(egui::RichText::new("Draw your own pattern").font(bold(16.0)).color(ink()));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        if m::pill(ui, "Draw with the mouse", !ed.click).clicked() {
            ed.click = false;
        }
        if m::pill(ui, "Click points", ed.click).clicked() {
            ed.click = true;
        }
        ui.add_space(8.0);
        if m::pill(ui, "Loop", ed.closed).on_hover_text("Goes round and round").clicked() {
            ed.closed = true;
        }
        if m::pill(ui, "There and back", !ed.closed).on_hover_text("Goes to the end and comes back").clicked() {
            ed.closed = false;
        }
        if m::pill(ui, "Smooth", ed.smooth).on_hover_text("Rounded corners").clicked() {
            ed.smooth = !ed.smooth;
        }
    });
    let size = ui.available_width().min(420.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 10.0, control::PAD_BG);
    for k in 1..8 {
        let f = k as f32 / 8.0;
        let col = if k == 4 { Color32::from_rgb(0x4A, 0x5E, 0x74) } else { control::PAD_LINE };
        p.line_segment([pos2(rect.left() + rect.width() * f, rect.top() + 4.0), pos2(rect.left() + rect.width() * f, rect.bottom() - 4.0)], Stroke::new(1.0_f32, col));
        p.line_segment([pos2(rect.left() + 4.0, rect.top() + rect.height() * f), pos2(rect.right() - 4.0, rect.top() + rect.height() * f)], Stroke::new(1.0_f32, col));
    }
    let to_screen = |q: [f32; 2]| pos2(rect.left() + (q[0] + 1.0) / 2.0 * rect.width(), rect.top() + (q[1] + 1.0) / 2.0 * rect.height());
    let of_screen = |q: Pos2| [((q.x - rect.left()) / rect.width() * 2.0 - 1.0).clamp(-1.0, 1.0), ((q.y - rect.top()) / rect.height() * 2.0 - 1.0).clamp(-1.0, 1.0)];
    // what was drawn, and the pattern it makes (evened out, with a dot going round)
    let raw: Vec<Pos2> = ed.pts.iter().map(|q| to_screen(*q)).collect();
    if raw.len() > 1 {
        p.add(egui::Shape::line(raw.clone(), Stroke::new(1.0_f32, Color32::from_white_alpha(70))));
    }
    if ed.click {
        for q in &raw {
            p.circle_filled(*q, 4.0, Color32::WHITE);
        }
    }
    let pattern = Pattern::from_drawing(&ed.name, &ed.pts, ed.closed, ed.smooth);
    if let Some(pat) = &pattern {
        let inner = rect.shrink(rect.width() * 0.1);
        paint_pattern(&p, inner, &|ph| pat.point(ph), (t / 3.0).fract(), control::PAD_DOT);
    } else {
        p.text(rect.center(), Align2::CENTER_CENTER, if ed.click { "Click to add points" } else { "Hold the mouse down and draw" }, m::font(13.0), control::PAD_TEXT);
    }
    if ed.click {
        if resp.clicked() {
            if let Some(q) = resp.interact_pointer_pos() {
                ed.pts.push(of_screen(q));
            }
        }
    } else {
        if resp.drag_started() {
            ed.pts.clear();
        }
        if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
            let v = of_screen(q);
            if ed.pts.last().is_none_or(|l| (l[0] - v[0]).hypot(l[1] - v[1]) > 0.015) {
                ed.pts.push(v);
            }
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::Crosshair);
    m::hint(ui, "It is scaled to fit and evened out, so the light moves at an even speed. The faint line is what you drew.");
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Name").font(m::font(12.0)).color(muted()));
        ui.add(egui::TextEdit::singleline(&mut ed.name).desired_width(200.0));
    });
    let mut close = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let ok = pattern.is_some() && !ed.name.trim().is_empty();
        if m::action_on(ui, "Save pattern", true, ok).clicked() {
            if let Some(mut pat) = pattern.clone() {
                pat.name = ed.name.trim().to_string();
                match ed.replace.filter(|&k| k < e.show.patterns.len()) {
                    Some(k) => {
                        e.show.patterns[k] = pat;
                        s.shape = PatternRef::Custom(k);
                    }
                    None => {
                        e.show.patterns.push(pat);
                        s.shape = PatternRef::Custom(e.show.patterns.len() - 1);
                    }
                }
                close = true;
            }
        }
        if m::pill_on(ui, "Clear", false, 0.0, !ed.pts.is_empty()).clicked() {
            ed.pts.clear();
        }
        if m::pill(ui, "Undo point", false).clicked() {
            ed.pts.pop();
        }
        if m::pill(ui, "Cancel", false).clicked() {
            close = true;
        }
    });
    if close {
        mp.editor = None;
        mp.message = Some(("Your pattern is in the patterns above. It is kept when the location is saved (File → Save, or on exit).".into(), false));
    }
}
