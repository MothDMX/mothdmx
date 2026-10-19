//! Moving the 3D stage's camera round the room. With the mouse: right-drag turns round the room, Shift + right-drag,
//! the middle button or dragging the room where that does nothing else slides over it, scrolling zooms towards what is
//! under the mouse. With the mouse over the view: the arrow keys or W A S D slide, Q / E turn, R / F look from higher /
//! lower, + / − zoom, Home shows the whole room. The buttons in the view's corner (`pad`) do the same for a touchpad or
//! a touchscreen: hold one to keep going.

use super::{add, m, scale, Cam, View, SELECT, TEXT_DIM};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use mothdmx_core::show::Stage;
use std::f32::consts::{FRAC_PI_2, PI};

/// How close and how far the camera goes (`Cam::zoom`, 1 = the whole room in view).
pub(super) const ZOOM: (f32, f32) = (0.2, 3.0);
/// How low and how high it looks from (`Cam::pitch`).
const PITCH: (f32, f32) = (0.05, 1.5);
/// Held keys and buttons: turning and looking higher / lower in radians a second, zooming e-fold a second, sliding
/// across this share of the room a second.
const TURN: f32 = 1.3;
const TILT: f32 = 0.7;
const ZOOMING: f32 = 1.1;
const SLIDE: f32 = 0.45;

/// Slide `right` and `ahead` metres the way the camera faces (never far past the walls).
pub(super) fn slide(cam: &mut Cam, st: &Stage, right: f32, ahead: f32) {
    let (s, c) = cam.yaw.sin_cos();
    cam.look[0] += c * right + s * ahead;
    cam.look[1] += -s * right + c * ahead;
    keep_in(cam, st);
}

fn keep_in(cam: &mut Cam, st: &Stage) {
    let (w, d) = (st.width / 2.0 + 1.0, st.depth / 2.0 + 1.0);
    cam.look = [cam.look[0].clamp(-w, w), cam.look[1].clamp(-d, d)];
}

/// Round the room (positive: the room turns to the right, like dragging to the right).
pub(super) fn turn(cam: &mut Cam, by: f32) {
    cam.yaw += by;
}

/// Look from higher (positive) or lower.
pub(super) fn tilt(cam: &mut Cam, by: f32) {
    cam.pitch = (cam.pitch + by).clamp(PITCH.0, PITCH.1);
}

/// Further away (`k` > 1) or closer.
pub(super) fn zoom(cam: &mut Cam, k: f32) {
    cam.zoom = (cam.zoom * k).clamp(ZOOM.0, ZOOM.1);
}

/// The whole room in view again, from the same side.
pub(super) fn whole_room(cam: &mut Cam) {
    cam.zoom = 1.0;
    cam.look = [0.0, 0.0];
}

/// Where the ray through screen point `s` meets the level plane at height `z`, in front of the camera and nearer
/// than `far`.
fn on_level(v: &View, s: Pos2, z: f32, far: f32) -> Option<[f32; 2]> {
    let r = v.ray(s);
    if r[2].abs() < 1e-4 {
        return None;
    }
    let t = (z - v.eye[2]) / r[2];
    (t > 0.0 && t < far).then(|| {
        let p = add(v.eye, scale(r, t));
        [p[0], p[1]]
    })
}

/// The mouse dragged the room from `from` to `to`: slide so the floor under the mouse stays under it (over the
/// horizon, by the pixels at the middle of the view).
pub(super) fn drag(cam: &mut Cam, st: &Stage, v: &View, from: Pos2, to: Pos2) {
    let far = 3.0 * st.width.max(st.depth).max(st.top());
    match (on_level(v, from, 0.0, far), on_level(v, to, 0.0, far)) {
        (Some(a), Some(b)) => {
            cam.look = [cam.look[0] + a[0] - b[0], cam.look[1] + a[1] - b[1]];
            keep_in(cam, st);
        }
        _ => {
            let per_px = 1.0 / v.px(v.target);
            slide(cam, st, -(to.x - from.x) * per_px, (to.y - from.y) * per_px / cam.pitch.sin().max(0.3));
        }
    }
}

/// Scrolled by `by` points (up: closer) with the mouse at `at`: closer towards what is under it (it stays under the
/// mouse), further away back towards the middle of the room.
pub(super) fn scroll(cam: &mut Cam, st: &Stage, v: &View, at: Option<Pos2>, by: f32) {
    let old = cam.zoom;
    zoom(cam, (-by * 0.0015).exp());
    let k = cam.zoom / old;
    if k < 1.0 {
        let far = 3.0 * st.width.max(st.depth).max(st.top());
        if let Some(p) = at.and_then(|a| on_level(v, a, v.target[2], far)) {
            cam.look = [p[0] + (cam.look[0] - p[0]) * k, p[1] + (cam.look[1] - p[1]) * k];
        }
    } else if k > 1.0 {
        cam.look = [cam.look[0] / k, cam.look[1] / k];
    }
    keep_in(cam, st);
}

/// Which way the camera is going while a key or button is held, each -1..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Going {
    right: f32,
    ahead: f32,
    turn: f32,
    up: f32,
    closer: f32,
}

impl Going {
    fn apply(&self, cam: &mut Cam, st: &Stage, dt: f32) {
        let speed = SLIDE * st.width.max(st.depth) * cam.zoom * dt;
        slide(cam, st, self.right * speed, self.ahead * speed);
        turn(cam, self.turn * TURN * dt);
        tilt(cam, self.up * TILT * dt);
        zoom(cam, (-self.closer * ZOOMING * dt).exp());
    }
}

/// The time to move for this frame (not a jump after the screen stood still).
fn frame_dt(ui: &Ui) -> f32 {
    ui.input(|i| i.stable_dt).clamp(0.0, 0.05)
}

/// The keys, while the mouse is over the view `rect` and nothing is being typed.
pub(super) fn keys(ui: &Ui, rect: Rect, cam: &mut Cam, st: &Stage) {
    if !ui.rect_contains_pointer(rect) || ui.ctx().wants_keyboard_input() {
        return;
    }
    use egui::Key as K;
    let (go, home) = ui.input(|i| {
        if i.modifiers.ctrl || i.modifiers.command || i.modifiers.alt {
            return (Going::default(), false);
        }
        let held = |keys: &[K]| keys.iter().any(|k| i.key_down(*k)) as i8 as f32;
        let go = Going {
            right: held(&[K::ArrowRight, K::D]) - held(&[K::ArrowLeft, K::A]),
            ahead: held(&[K::ArrowUp, K::W]) - held(&[K::ArrowDown, K::S]),
            turn: held(&[K::E]) - held(&[K::Q]),
            up: held(&[K::R, K::PageUp]) - held(&[K::F, K::PageDown]),
            closer: held(&[K::Plus, K::Equals]) - held(&[K::Minus]),
        };
        (go, i.key_pressed(K::Home))
    });
    if home {
        whole_room(cam);
    }
    if go != Going::default() {
        go.apply(cam, st, frame_dt(ui));
        ui.ctx().request_repaint();
    }
}

/// The part of a round button at `at`: its middle, or the arrow up, right, down or left (0..4).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Middle,
    Arrow(usize),
}

fn part_at(c: Pos2, r: f32, at: Pos2) -> Option<Part> {
    let d = at - c;
    let l = d.length();
    if l > r {
        None
    } else if l < r * 0.38 {
        Some(Part::Middle)
    } else {
        // 0 = up, a quarter turn = right (the screen's y goes down)
        Some(Part::Arrow(((d.x.atan2(-d.y) / FRAC_PI_2).round() as i32).rem_euclid(4) as usize))
    }
}

/// Up, right, down, left as (x, y) with y up.
const ARROWS: [(f32, f32); 4] = [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)];

/// Radius of the round buttons.
const R: f32 = 29.0;

/// The buttons in the top right corner of a big enough view: Turn (round the room, from higher / lower; its middle:
/// from the back again), Move (slide over the room; its middle: the whole room) and Zoom. Hold one to keep going.
pub(super) fn pad(ui: &Ui, view: Rect, cam: &mut Cam, st: &Stage) {
    if view.width() < 460.0 || view.height() < 320.0 {
        return;
    }
    let (gap, label, zw) = (8.0, 13.0, 26.0);
    let size = vec2(gap * 4.0 + R * 4.0 + zw, gap * 1.5 + 2.0 * R + label);
    let panel = Rect::from_min_size(pos2(view.right() - 10.0 - size.x, view.top() + 10.0), size);
    let p = ui.painter_at(view);
    p.rect_filled(panel, 12.0, Color32::from_rgba_unmultiplied(0x10, 0x17, 0x20, 200));
    let turn_c = pos2(panel.left() + gap + R, panel.top() + gap + R);
    let move_c = turn_c + vec2(2.0 * R + gap, 0.0);
    let zoom_r = Rect::from_min_size(pos2(move_c.x + R + gap, panel.top() + gap), vec2(zw, 2.0 * R));
    let below = panel.top() + gap + 2.0 * R + label * 0.5 + 1.0;
    for (text, x) in [("Turn", turn_c.x), ("Move", move_c.x), ("Zoom", zoom_r.center().x)] {
        p.text(pos2(x, below), Align2::CENTER_CENTER, text, m::font(10.5), TEXT_DIM);
    }
    let (dt, pressed) = (frame_dt(ui), ui.input(|i| i.pointer.any_pressed()));
    let id = ui.id().with("stage-nav");
    let mut go = Going::default();
    for (k, c) in [(0, turn_c), (1, move_c)] {
        let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(2.0 * R)), id.with(k), Sense::click_and_drag());
        let hover = resp.hover_pos().and_then(|at| part_at(c, R, at));
        let held = if resp.is_pointer_button_down_on() { resp.interact_pointer_pos().and_then(|at| part_at(c, R, at)) } else { None };
        disc(&p, c, k == 0, hover, held);
        if let Some(Part::Arrow(a)) = held {
            let (x, y) = ARROWS[a];
            if k == 0 {
                (go.turn, go.up) = (x, y);
            } else {
                (go.right, go.ahead) = (x, y);
            }
        }
        if resp.clicked() && resp.interact_pointer_pos().and_then(|at| part_at(c, R, at)) == Some(Part::Middle) {
            if k == 0 {
                (cam.yaw, cam.pitch) = (Cam::BEHIND.yaw, Cam::BEHIND.pitch);
            } else {
                whole_room(cam);
            }
        }
        let tip = match (k, hover) {
            (0, Some(Part::Middle)) => "From the back of the room again",
            (0, Some(Part::Arrow(0))) => "Look from higher up (hold it to keep going)",
            (0, Some(Part::Arrow(2))) => "Look from lower down",
            (0, Some(Part::Arrow(1))) => "Turn the room to the right (or right-drag in the room)",
            (0, Some(Part::Arrow(_))) => "Turn the room to the left (or right-drag in the room)",
            (_, Some(Part::Middle)) => "The whole room again",
            (_, Some(Part::Arrow(0))) => "Move forwards (hold it to keep going; or Shift + right-drag in the room, or the arrow keys)",
            (_, Some(Part::Arrow(2))) => "Move back",
            (_, Some(Part::Arrow(1))) => "Move to the right",
            _ => "Move to the left",
        };
        resp.on_hover_text(tip);
    }
    for (k, closer) in [(0, true), (1, false)] {
        let half = zoom_r.height() / 2.0;
        let r = Rect::from_min_size(zoom_r.min + vec2(0.0, k as f32 * half), vec2(zw, half)).shrink2(vec2(0.0, 1.0));
        let resp = ui.interact(r, id.with(("zoom", k)), Sense::click_and_drag());
        let held = resp.is_pointer_button_down_on();
        let ink = if held { SELECT } else if resp.hovered() { Color32::WHITE } else { TEXT_DIM };
        let fill = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, if resp.hovered() { 34 } else { 16 });
        let corner = if closer { egui::CornerRadius { nw: 8, ne: 8, sw: 2, se: 2 } } else { egui::CornerRadius { nw: 2, ne: 2, sw: 8, se: 8 } };
        p.rect_filled(r, corner, fill);
        let (mid, s) = (r.center(), 6.0);
        p.line_segment([mid - vec2(s, 0.0), mid + vec2(s, 0.0)], Stroke::new(2.0_f32, ink));
        if closer {
            p.line_segment([mid - vec2(0.0, s), mid + vec2(0.0, s)], Stroke::new(2.0_f32, ink));
        }
        if held {
            go.closer = if closer { 1.0 } else { -1.0 };
        }
        resp.on_hover_text(if closer { "Closer (hold it to keep going; or scroll in the room)" } else { "Further away" });
    }
    if go != Going::default() {
        // a quick click still moves a little
        go.apply(cam, st, if pressed { dt + 0.12 } else { dt });
        ui.ctx().request_repaint();
    }
}

/// A round button: four arrows round a middle (Turn: curved arrows to the sides and an eye in the middle; Move:
/// straight arrows and the whole room's corners).
fn disc(p: &egui::Painter, c: Pos2, turning: bool, hover: Option<Part>, held: Option<Part>) {
    let ink = |part: Part| {
        if held == Some(part) {
            SELECT
        } else if hover == Some(part) {
            Color32::WHITE
        } else {
            TEXT_DIM
        }
    };
    let lit = hover.is_some();
    p.circle(c, R, Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, if lit { 26 } else { 14 }), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 40)));
    if hover == Some(Part::Middle) || held == Some(Part::Middle) {
        p.circle_filled(c, R * 0.36, Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 30));
    }
    for (a, (x, y)) in ARROWS.iter().enumerate() {
        let col = ink(Part::Arrow(a));
        let dir = vec2(*x, -*y);
        let side = vec2(-dir.y, dir.x);
        if turning && *y == 0.0 {
            // an arc round the middle, its head going the way the room turns
            let mid = if *x > 0.0 { 0.0 } else { PI };
            let pts: Vec<Pos2> = (0..=8).map(|k| {
                let t = mid + (k as f32 / 8.0 - 0.5) * 0.9 * x.signum();
                c + vec2(t.cos(), -t.sin()) * (R * 0.68)
            }).collect();
            let (end, before) = (pts[8], pts[6]);
            let d = (end - before).normalized();
            let n = vec2(-d.y, d.x);
            p.add(Shape::line(pts, Stroke::new(2.0_f32, col)));
            p.add(Shape::convex_polygon(vec![end + d * 5.0, end - d * 1.5 + n * 4.5, end - d * 1.5 - n * 4.5], col, Stroke::NONE));
        } else {
            let tip = c + dir * (R * 0.86);
            p.add(Shape::convex_polygon(vec![tip, tip - dir * 7.0 + side * 6.0, tip - dir * 7.0 - side * 6.0], col, Stroke::NONE));
        }
    }
    let col = ink(Part::Middle);
    if turning {
        // an eye
        let pts: Vec<Pos2> = (0..=24).map(|k| {
            let t = k as f32 / 24.0 * std::f32::consts::TAU;
            c + vec2(t.cos() * 7.5, t.sin() * 4.2)
        }).collect();
        p.add(Shape::closed_line(pts, Stroke::new(1.5_f32, col)));
        p.circle_filled(c, 2.4, col);
    } else {
        // the whole room's corners
        let (s, l) = (6.5, 3.5);
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let corner = c + vec2(sx * s, sy * s);
            p.add(Shape::line(vec![corner - vec2(0.0, sy * l), corner, corner - vec2(sx * l, 0.0)], Stroke::new(1.5_f32, col)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> Stage {
        Stage { width: 6.0, depth: 8.0, height: 3.0, ..Stage::default() }
    }

    /// Slid up close, the camera is in the room: the walls and the floor passing behind it are cut, not left out.
    #[test]
    fn walls_behind_the_camera_are_cut() {
        let st = room();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0));
        let mut cam = Cam { zoom: ZOOM.0, ..Cam::BEHIND };
        slide(&mut cam, &st, 0.0, 2.0);
        let v = View::new(&st, &cam, rect);
        let floor = [[-3.0, -4.0, 0.0], [3.0, -4.0, 0.0], [3.0, 4.0, 0.0], [-3.0, 4.0, 0.0]];
        assert!(v.screen_all(&floor).is_none(), "part of the floor is behind the camera");
        let cut = v.screen_cut(&floor).expect("the floor in front of it shows");
        assert!(cut.len() >= 3);
        assert!(v.screen_line([0.0, -4.0, 0.0], [0.0, 4.0, 0.0]).is_some());
        assert!(v.screen_cut(&[[-3.0, -9.0, 0.0], [3.0, -9.0, 0.0], [0.0, -8.0, 0.0]]).is_none(), "all of it behind");
    }

    #[test]
    fn arrows_point_the_way_the_mouse_is() {
        let c = pos2(100.0, 100.0);
        assert_eq!(part_at(c, R, c), Some(Part::Middle));
        assert_eq!(part_at(c, R, c + vec2(0.0, -20.0)), Some(Part::Arrow(0)));
        assert_eq!(part_at(c, R, c + vec2(20.0, 2.0)), Some(Part::Arrow(1)));
        assert_eq!(part_at(c, R, c + vec2(-3.0, 20.0)), Some(Part::Arrow(2)));
        assert_eq!(part_at(c, R, c + vec2(-20.0, 0.0)), Some(Part::Arrow(3)));
        assert_eq!(part_at(c, R, c + vec2(40.0, 0.0)), None);
    }

    /// Sliding goes the way the camera faces, and stops a metre past the walls.
    #[test]
    fn sliding_follows_the_camera() {
        let st = room();
        let mut cam = Cam::BEHIND;
        slide(&mut cam, &st, 0.0, 1.0);
        assert!((cam.look[1] - 1.0).abs() < 1e-5 && cam.look[0].abs() < 1e-5, "from behind, ahead is to the front: {:?}", cam.look);
        let mut cam = Cam::SIDE;
        slide(&mut cam, &st, 0.0, 1.0);
        assert!((cam.look[0] + 1.0).abs() < 1e-5, "from the side (yaw -90°) ahead is to the left: {:?}", cam.look);
        slide(&mut cam, &st, 100.0, 100.0);
        assert!(cam.look[0].abs() <= 4.0 && cam.look[1].abs() <= 5.0, "{:?}", cam.look);
        whole_room(&mut cam);
        assert_eq!((cam.look, cam.zoom), ([0.0, 0.0], 1.0));
    }

    /// Dragging the room keeps the floor under the mouse; zooming in keeps what is under the mouse there.
    #[test]
    fn the_room_sticks_to_the_mouse() {
        let st = room();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0));
        let mut cam = Cam::BEHIND;
        let floor = |cam: &Cam, at: Pos2| on_level(&View::new(&st, cam, rect), at, 0.0, 100.0).unwrap();
        let (from, to) = (pos2(500.0, 500.0), pos2(620.0, 560.0));
        let spot = floor(&cam, from);
        let v = View::new(&st, &cam, rect);
        drag(&mut cam, &st, &v, from, to);
        let now = floor(&cam, to);
        assert!((now[0] - spot[0]).abs() < 1e-3 && (now[1] - spot[1]).abs() < 1e-3, "{spot:?} -> {now:?}");

        let mut cam = Cam::BEHIND;
        let at = pos2(700.0, 420.0);
        let v = View::new(&st, &cam, rect);
        let spot = on_level(&v, at, v.target[2], 100.0).unwrap();
        scroll(&mut cam, &st, &v, Some(at), 200.0);
        assert!(cam.zoom < 0.8);
        let v = View::new(&st, &cam, rect);
        let now = on_level(&v, at, v.target[2], 100.0).unwrap();
        assert!((now[0] - spot[0]).abs() < 1e-3 && (now[1] - spot[1]).abs() < 1e-3, "{spot:?} -> {now:?}");
        // further away goes back towards the middle
        let off = cam.look;
        scroll(&mut cam, &st, &v, Some(at), -200.0);
        assert!(cam.look[0].abs() < off[0].abs());
    }

    /// Held keys move the camera while the mouse is over the view; not while typing.
    #[test]
    fn keys_move_the_camera() {
        let st = room();
        let ctx = egui::Context::default();
        let mut cam = Cam::BEHIND;
        let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        for f in 0..4 {
            let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
            input.events.push(egui::Event::PointerMoved(pos2(400.0, 300.0)));
            if f == 1 {
                input.events.push(key(egui::Key::W, true));
                input.events.push(key(egui::Key::Q, true));
            }
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    keys(ui, ui.max_rect(), &mut cam, &st);
                });
            });
        }
        assert!(cam.look[1] > 0.0, "W moves forwards: {:?}", cam.look);
        assert!(cam.yaw < 0.0, "Q turns the room to the left: {}", cam.yaw);
    }
}
