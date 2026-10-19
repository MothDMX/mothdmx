//! 3D stage: the room with every light at its place and its beam, to see and design a show in 3D. Drag on the
//! floor, walls or ceiling to point the selected lights there; "Place lights" moves them round the room. The room
//! (`Show::stage`), each light's place (`Mount::pos`) and where lights that can't move point (`Mount::aim`) are saved
//! with the location. Drawn with egui's painter through a small perspective camera (no GPU 3D needed).
//!
//! Room axes: x to the right and y towards the front as you face the front of the room, z up, from the middle of
//! the floor. `beam::to_room` turns a light's own direction into the room's, using its mount (front, hanging,
//! left/right swap), so the 3D view, the "where it points" pad and the real room agree.

use super::assets::{Art, Assets};
use super::modern as m;
use super::ribbon::{self, Folding, Group, Item, Picture};
use super::theme::*;
use super::widgets as w;
use super::windows::{self, WindowStates};
use super::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2};
use mothdmx_core::beam::{self, Range, Vec3};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{wrap180, Body, GoboPic, Mount, PatchedFixture, WheelSlot, Zone};
use mothdmx_core::moves as mv;
use mothdmx_core::room::{self, free_spot};
use mothdmx_core::show::{Raised, Roof, Stage};
use mothdmx_core::view3d::{pattern_colour, LaserMove, LASER_SPREAD};
use std::f32::consts::TAU;

mod models;
mod nav;
mod props;
mod undo;

pub use mothdmx_core::view3d::Cam;

/// What dragging in the 3D stage does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Drag the room: the selected lights point there (drag a light: move it).
    #[default]
    Aim,
    /// Drag lights to where they are in the room.
    Place,
    /// Drag the dots of the raised parts of the ceiling to fit the room.
    Shape,
    /// Add things to the room (tables, a DJ booth, pillars...), drag them to move them and their dots to size them.
    Objects,
}

/// The 3D stage window's own state.
#[derive(Default)]
pub struct StageWin {
    pub cam: Cam,
    pub mode: Mode,
    /// Lights saved on top of each other were moved apart (once, when the window first opens).
    separated: bool,
    /// Another location was opened: what could be undone was in the old one.
    forget_undo: bool,
}

impl StageWin {
    /// Another location was opened (or a new one started).
    pub fn new_location(&mut self) {
        self.forget_undo = true;
    }
}

const BG: Color32 = Color32::from_rgb(0x1E, 0x29, 0x36);
const LINE: Color32 = Color32::from_rgb(0x3A, 0x4B, 0x5E);
const TEXT_DIM: Color32 = Color32::from_rgb(0x8A, 0x9B, 0xAE);
const SELECT: Color32 = Color32::from_rgb(0x3F, 0xD0, 0xF0);

// ----------------------------------------------------------------- vectors

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: Vec3, k: f32) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norm(a: Vec3) -> Vec3 {
    let l = dot(a, a).sqrt();
    if l < 1e-9 {
        [0.0, 0.0, 1.0]
    } else {
        scale(a, 1.0 / l)
    }
}

// ----------------------------------------------------------------- camera

/// How far in front of the camera things start to show (metres): polygons and lines are cut there.
const NEAR: f32 = 0.06;

/// A perspective camera looking at the room (at its middle, unless slid over it: `Cam::look`).
struct View {
    eye: Vec3,
    /// What it looks at.
    target: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    focal: f32,
    mid: Pos2,
}

impl View {
    fn new(st: &Stage, cam: &Cam, rect: Rect) -> View {
        let target = [cam.look[0], cam.look[1], st.top() * 0.3];
        let size = st.width.max(st.depth).max(st.top());
        // further back over a raised ceiling, so it isn't right under the camera from above
        let dist = (size * 1.2 + 1.5 * (st.top() - st.height)) * cam.zoom;
        let (cp, sp) = (cam.pitch.cos(), cam.pitch.sin());
        let eye = add(target, scale([-cam.yaw.sin() * cp, -cam.yaw.cos() * cp, sp], dist));
        let fwd = norm(sub(target, eye));
        let right = norm(cross(fwd, [0.0, 0.0, 1.0]));
        let up = cross(right, fwd);
        // a 50° view, fitted to the shorter side
        let focal = rect.height().min(rect.width()) / 2.0 / 25.0f32.to_radians().tan();
        View { eye, target, right, up, fwd, focal, mid: rect.center() }
    }

    fn depth(&self, p: Vec3) -> f32 {
        dot(sub(p, self.eye), self.fwd)
    }

    /// Where `p` is on screen (None behind the camera).
    fn screen(&self, p: Vec3) -> Option<Pos2> {
        let v = sub(p, self.eye);
        let z = dot(v, self.fwd);
        (z > 0.05).then(|| pos2(self.mid.x + dot(v, self.right) / z * self.focal, self.mid.y - dot(v, self.up) / z * self.focal))
    }

    fn screen_all(&self, ps: &[Vec3]) -> Option<Vec<Pos2>> {
        ps.iter().map(|p| self.screen(*p)).collect()
    }

    /// A flat polygon on screen, cut off where it goes behind the camera (the camera can be inside the room, slid up to
    /// a wall); None when all of it is behind.
    fn screen_cut(&self, ps: &[Vec3]) -> Option<Vec<Pos2>> {
        let mut kept = Vec::with_capacity(ps.len() + 2);
        for (i, a) in ps.iter().enumerate() {
            let b = ps[(i + 1) % ps.len()];
            let (da, db) = (self.depth(*a) - NEAR, self.depth(b) - NEAR);
            if da >= 0.0 {
                kept.push(*a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                kept.push(add(*a, scale(sub(b, *a), da / (da - db))));
            }
        }
        if kept.len() < 3 {
            return None;
        }
        self.screen_all(&kept)
    }

    /// A line on screen, cut off where it goes behind the camera.
    fn screen_line(&self, a: Vec3, b: Vec3) -> Option<[Pos2; 2]> {
        let (da, db) = (self.depth(a) - NEAR, self.depth(b) - NEAR);
        if da < 0.0 && db < 0.0 {
            return None;
        }
        let cut = |p: Vec3, q: Vec3, dp: f32, dq: f32| add(p, scale(sub(q, p), dp / (dp - dq)));
        let (a, b) = (if da < 0.0 { cut(a, b, da, db) } else { a }, if db < 0.0 { cut(b, a, db, da) } else { b });
        Some([self.screen(a)?, self.screen(b)?])
    }

    /// The direction from the eye through screen point `s`.
    fn ray(&self, s: Pos2) -> Vec3 {
        let x = (s.x - self.mid.x) / self.focal;
        let y = -(s.y - self.mid.y) / self.focal;
        norm(add(self.fwd, add(scale(self.right, x), scale(self.up, y))))
    }

    /// Pixels per metre at `p`.
    fn px(&self, p: Vec3) -> f32 {
        self.focal / self.depth(p).max(0.05)
    }
}

// ----------------------------------------------------------------- lights

/// A light in the room, as the stage draws it.
struct Light {
    id: u32,
    label: String,
    pos: Vec3,
    /// Where the beam starts.
    head: Vec3,
    /// Which way the beam goes, in the room: where the head really is, turning at motor speed (`Engine::heads`).
    dir: Vec3,
    /// Where the DMX sends it (the same as `dir` once the head gets there).
    goal: Vec3,
    /// The light's colour at full brightness, and how bright it is (0..1).
    colour: Color32,
    bright: f32,
    moving: bool,
    selected: bool,
    mount: Mount,
    range: Range,
    /// Pan/tilt angles it is sent to (moving heads).
    at: (f32, f32),
    /// The gobo in the beam (None: open, or one without a picture: the beam is drawn round and full).
    gobo: Option<WheelSlot>,
    /// What kind of light it is (how it is drawn).
    body: Body,
    /// Which model it is drawn as.
    kind: mothdmx_core::model3d::Kind,
    /// Pan/tilt angles the head is at now (moving heads: the yoke turns with pan).
    now: (f32, f32),
    /// Half the beam's angle, in degrees.
    half: f32,
    /// A laser's beam colours (they take turns across the fan).
    beams: Vec<Color32>,
    /// How a laser's pattern sits and moves (`view3d::LaserMove`).
    laser: LaserMove,
    /// How much fog it puts out (fog machines, 0..1).
    fog: f32,
}

/// Every patched light's place in the room, in patch order (`room::places`).
fn layout(e: &Engine) -> Vec<Vec3> {
    room::places(&e.show)
}

/// Every light keeps the place it has now (lights placed automatically get it saved), so placing one light never
/// shifts the others.
fn pin_all(e: &mut Engine) {
    let places = layout(e);
    for (f, p) in e.show.patch.iter_mut().zip(places) {
        if f.mount.pos.is_none() {
            f.mount.pos = Some(p);
        }
    }
}

/// Move light `id` to `want`, or the nearest free spot (not on top of another light). Saved with the location.
fn place_light(e: &mut Engine, id: u32, want: Vec3) {
    let places = layout(e);
    let others: Vec<Vec3> = e.show.patch.iter().zip(&places).filter(|(f, _)| f.id != id).map(|(_, p)| *p).collect();
    let p = free_spot(&e.show.stage, e.show.stage.clamp(want), &others);
    if let Some(f) = e.show.patch.iter_mut().find(|f| f.id == id) {
        f.mount.pos = Some(p);
    }
}

/// Saved places that cover each other (from before lights were kept apart): the later light moves to a free spot.
fn separate(e: &mut Engine) {
    let st = e.show.stage.clone();
    let mut done: Vec<Vec3> = Vec::new();
    for f in e.show.patch.iter_mut() {
        if let Some(p) = f.mount.pos {
            let q = free_spot(&st, p, &done);
            if q != p {
                f.mount.pos = Some(q);
            }
            done.push(q);
        }
    }
}

/// Every light, left to right in the room as you face the front: the order effects and patterns go through them.
pub(super) fn left_to_right(e: &Engine) -> Vec<u32> {
    room::left_to_right(&e.show)
}

/// Where light `id` is in the room (its saved place, else where it is put automatically).
pub(super) fn place_of(e: &Engine, id: u32) -> Vec3 {
    room::place_of(&e.show, id)
}

fn lights(e: &Engine) -> Vec<Light> {
    let c = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    mothdmx_core::view3d::lights(e)
        .into_iter()
        .map(|l| Light {
            selected: e.selected.contains(&l.id),
            id: l.id,
            label: l.label,
            pos: l.pos,
            head: l.head,
            dir: l.dir,
            goal: l.goal,
            colour: c(l.colour),
            bright: l.bright,
            moving: l.moving,
            mount: l.mount,
            range: l.range,
            at: l.at,
            gobo: l.gobo,
            body: l.body,
            kind: l.kind,
            now: l.now,
            half: l.half,
            beams: l.beams.into_iter().map(c).collect(),
            laser: l.laser,
            fog: l.fog,
        })
        .collect()
}

/// Two directions across a beam (its gobo picture's right and down) and how far it opens per metre (`half`: half
/// its angle, in degrees).
fn across(dir: Vec3, half: f32) -> (Vec3, Vec3, f32) {
    let other = if dir[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let u = norm(cross(dir, other));
    (u, cross(dir, u), half.to_radians().tan())
}

/// Where a point of a beam's cross-section lands in the room: (a, b) in -1..1 across it, the beam's edge at radius 1.
fn lands(st: &Stage, head: Vec3, dir: Vec3, half: f32, a: f32, b: f32) -> Option<Vec3> {
    let (u, v, t) = across(dir, half);
    st.hit(head, norm(add(dir, scale(add(scale(u, a), scale(v, b)), t))))
}

/// A gobo picture (a light mask, `Assets::gobo_mask`) where the beam lands: the picture laid over a grid across the
/// beam, each point moved to where that part of the beam hits the floor, walls or ceiling.
fn project_picture(p: &egui::Painter, v: &View, st: &Stage, l: &Light, tex: &egui::TextureHandle, col: Color32) {
    const N: usize = 16;
    let mut mesh = egui::Mesh::with_texture(tex.id());
    let mut idx = vec![None; (N + 1) * (N + 1)];
    for j in 0..=N {
        for i in 0..=N {
            let (a, b) = (i as f32 / N as f32, j as f32 / N as f32);
            if let Some(pos) = lands(st, l.head, l.dir, l.half, 2.0 * a - 1.0, 2.0 * b - 1.0).and_then(|q| v.screen(q)) {
                idx[j * (N + 1) + i] = Some(mesh.vertices.len() as u32);
                mesh.vertices.push(egui::epaint::Vertex { pos, uv: pos2(a, b), color: col });
            }
        }
    }
    for j in 0..N {
        for i in 0..N {
            let k = j * (N + 1) + i;
            if let (Some(a), Some(b), Some(c), Some(d)) = (idx[k], idx[k + 1], idx[k + N + 2], idx[k + N + 1]) {
                mesh.add_triangle(a, b, c);
                mesh.add_triangle(a, c, d);
            }
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// A drawn gobo where the beam lands: its shapes cut into triangles, each corner moved to where that part of the beam
/// hits the room (light shapes in `col`; a dark-shapes gobo is a lit disc with the shapes in shadow).
fn project_drawn(p: &egui::Painter, v: &View, st: &Stage, l: &Light, g: &GoboPic, col: Color32) {
    const R: f32 = 100.0;
    let rect = Rect::from_center_size(pos2(R, R), vec2(2.0 * R, 2.0 * R));
    let (bg, fg) = if g.invert { (col, Color32::from_black_alpha(210)) } else { (Color32::TRANSPARENT, col) };
    let opts = egui::epaint::TessellationOptions { feathering: false, prerasterized_discs: false, ..Default::default() };
    let mut tess = egui::epaint::Tessellator::new(1.0, opts, [1, 1], Vec::new());
    let mut flat = egui::Mesh::default();
    for s in super::wheels::gobo_shapes(rect, g, bg, fg) {
        tess.tessellate_shape(s, &mut flat);
    }
    let at: Vec<Option<Pos2>> = flat.vertices.iter().map(|q| lands(st, l.head, l.dir, l.half, q.pos.x / R - 1.0, q.pos.y / R - 1.0).and_then(|w| v.screen(w))).collect();
    let mut mesh = egui::Mesh::default();
    for tri in flat.indices.chunks_exact(3) {
        let pts: Vec<Pos2> = tri.iter().filter_map(|&i| at[i as usize]).collect();
        if pts.len() == 3 {
            let base = mesh.vertices.len() as u32;
            for (k, &i) in tri.iter().enumerate() {
                mesh.vertices.push(egui::epaint::Vertex { pos: pts[k], uv: egui::epaint::WHITE_UV, color: flat.vertices[i as usize].color });
            }
            mesh.add_triangle(base, base + 1, base + 2);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Where the edge of a beam (`half`: half its angle) lands on the room's walls, floor and ceiling.
fn footprint(st: &Stage, head: Vec3, dir: Vec3, half: f32) -> Vec<Vec3> {
    let (u, v, t) = across(dir, half);
    (0..24)
        .filter_map(|i| {
            let q = i as f32 / 24.0 * TAU;
            st.hit(head, norm(add(dir, scale(add(scale(u, q.cos()), scale(v, q.sin())), t))))
        })
        .collect()
}

/// Point the selected lights at `target` in the room: moving heads the nearest way they can reach (a locked axis
/// stays put), lights that can't move remember the direction (`Mount::aim`, saved with the location).
fn aim_at(e: &mut Engine, s: &WindowStates, target: Vec3) {
    for l in lights(e).into_iter().filter(|l| l.selected) {
        // a light that can't move turns round its pivot, so its beam goes through the target from wherever it leaves
        let from = if l.moving { l.head } else { models::origin(l.body, l.pos, &l.mount, [0.0; 3]) };
        let r = norm(sub(target, from));
        if l.moving {
            let d = beam::from_room(&l.mount, r);
            let a = match (s.pt_lock_pan, s.pt_lock_tilt) {
                (true, true) => continue,
                (true, false) => (l.at.0, beam::tilt_towards(d, l.at.0)),
                (false, true) => (beam::pan_towards(d, l.at.1, l.range, l.at.0), l.at.1),
                _ => beam::aim(d, l.range, l.at),
            };
            let Some(f) = e.show.fixture(l.id) else { continue };
            let def = e.show.def_of(f).clone();
            windows::write_aim(e, l.id, &def, l.range.positions(a));
        } else if let Some(p) = e.show.patch.iter_mut().find(|p| p.id == l.id) {
            p.mount.aim = Some(r);
        }
    }
    windows::apply_fanning(e, s);
}

// ----------------------------------------------------------------- drawing

/// The convex hull of `pts` (to fill a beam's cone in one go).
fn hull(mut pts: Vec<Pos2>) -> Vec<Pos2> {
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let turn = |o: Pos2, a: Pos2, b: Pos2| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut h: Vec<Pos2> = Vec::new();
    for pass in 0..2 {
        let start = h.len();
        let it: Box<dyn Iterator<Item = &Pos2>> = if pass == 0 { Box::new(pts.iter()) } else { Box::new(pts.iter().rev()) };
        for &p in it {
            while h.len() >= start + 2 && turn(h[h.len() - 2], h[h.len() - 1], p) <= 0.0 {
                h.pop();
            }
            h.push(p);
        }
        h.pop();
    }
    h
}

fn fade(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// The room: floor with a 1 m grid, the far walls (the near ones would hide the room), the raised parts of the ceiling
/// (tinted while the room is being shaped, `shaping`) and its edges.
fn draw_room(p: &egui::Painter, v: &View, st: &Stage, shaping: bool, front: bool) {
    let (x, y, h) = (st.width / 2.0, st.depth / 2.0, st.height);
    // the surfaces facing the camera, far ones first (a raised part can hide the room behind it)
    let mut faces: Vec<_> = st.surfaces().into_iter().filter(|f| dot(f.normal, sub(v.eye, f.corners[0])) > 0.0).collect();
    faces.sort_by(|a, b| v.depth(b.centre()).total_cmp(&v.depth(a.centre())));
    let mut mesh = egui::Mesh::default();
    for f in faces {
        let Some(pts) = v.screen_cut(&f.corners) else { continue };
        let n = f.normal;
        let mut col = if n[2] > 0.5 {
            Color32::from_rgb(0x2B, 0x3A, 0x4C)
        } else if n[2] < -0.5 {
            Color32::from_rgb(0x20, 0x2A, 0x37)
        } else if n[1] < -0.5 {
            Color32::from_rgb(0x26, 0x33, 0x43)
        } else {
            Color32::from_rgb(0x22, 0x2E, 0x3C)
        };
        let raised = f.corners.iter().all(|c| c[2] >= h - 1e-3) && f.corners.iter().any(|c| c[2] > h + 1e-3);
        if shaping && raised {
            col = col.lerp_to_gamma(SELECT, 0.18);
        }
        let i = mesh.vertices.len() as u32;
        for k in 1..pts.len() as u32 - 1 {
            mesh.add_triangle(i, i + k, i + k + 1);
        }
        for q in pts {
            mesh.colored_vertex(q, col);
        }
    }
    p.add(mesh);
    // a 1 m grid on the floor
    let grid = Stroke::new(1.0_f32, Color32::from_rgb(0x34, 0x46, 0x5A));
    let line = |a: Vec3, b: Vec3, s: Stroke| {
        if let Some(ends) = v.screen_line(a, b) {
            p.line_segment(ends, s);
        }
    };
    let mut gx = (-x).ceil();
    while gx < x {
        line([gx, -y, 0.0], [gx, y, 0.0], grid);
        gx += 1.0;
    }
    let mut gy = (-y).ceil();
    while gy < y {
        line([-x, gy, 0.0], [x, gy, 0.0], grid);
        gy += 1.0;
    }
    let edge = Stroke::new(1.0_f32, LINE);
    for (a, b) in st.edges() {
        line(a, b, edge);
    }
    // the front of the room, on the front wall when it shows, else along the floor's front edge
    let front_wall = dot([0.0, -1.0, 0.0], sub(v.eye, [0.0, y, 0.0])) > 0.0;
    if let Some(at) = v.screen(if front_wall { [0.0, y, h * 0.9] } else { [0.0, y, 0.0] }).filter(|_| front) {
        p.text(at, Align2::CENTER_CENTER, "Front", m::font(12.0), Color32::from_rgb(0xB8, 0xC6, 0xD4));
    }
}

/// Which side of a raised part a dot in "Room shape" moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grip {
    Left,
    Right,
    Back,
    Front,
    /// How high its ceiling is.
    Top,
}

impl Grip {
    const ALL: [Grip; 5] = [Grip::Left, Grip::Right, Grip::Back, Grip::Front, Grip::Top];

    /// Where its dot is on raised part `r`: the middle of that edge of its ceiling (on the roof there), or the middle
    /// of its ridge.
    fn at(self, r: &Raised) -> Vec3 {
        let (cx, cy) = ((r.left + r.right) / 2.0, (r.back + r.front) / 2.0);
        let on = |x: f32, y: f32| [x, y, r.height_at(x, y)];
        match self {
            Grip::Left => on(r.left, cy),
            Grip::Right => on(r.right, cy),
            Grip::Back => on(cx, r.back),
            Grip::Front => on(cx, r.front),
            Grip::Top => r.ridge_mid(),
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Grip::Left => "Drag: its left side",
            Grip::Right => "Drag: its right side",
            Grip::Back => "Drag: its back (the step down)",
            Grip::Front => "Drag: its front",
            Grip::Top => "Drag up or down: how high its ceiling (the top of its roof) is",
        }
    }
}

/// Raised part `r` with the side `g` moved to `q` (a point on the plane of its ceiling): a side near a wall goes onto it.
fn grip_to(st: &Stage, r: &Raised, g: Grip, q: Vec3) -> Raised {
    let (w, d) = (st.width / 2.0, st.depth / 2.0);
    let snap = |v: f32, wall: f32| if (v.abs() - wall).abs() < 0.2 { wall * v.signum() } else { (v * 10.0).round() / 10.0 };
    let mut r = *r;
    match g {
        Grip::Left => r.left = snap(q[0], w).min(r.right - 0.3),
        Grip::Right => r.right = snap(q[0], w).max(r.left + 0.3),
        Grip::Back => r.back = snap(q[1], d).min(r.front - 0.3),
        Grip::Front => r.front = snap(q[1], d).max(r.back + 0.3),
        Grip::Top => {}
    }
    st.fit(&r)
}

/// How high a light at `pos` is when it moves to `x`, `y`: one hanging from the ceiling stays on it (up into a raised part
/// and back down), one standing on the floor or a thing in the room stands on whatever is there (up onto a table), any
/// other keeps its height.
fn slide_height(st: &Stage, pos: Vec3, hanging: bool, x: f32, y: f32) -> f32 {
    if hanging && (pos[2] - (st.ceiling_at(pos[0], pos[1]) - 0.15)).abs() < 0.3 {
        st.ceiling_at(x, y) - 0.15
    } else if !hanging && room::standing_on(st, pos) {
        st.floor_at(x, y, None)
    } else {
        pos[2]
    }
}

/// Lights hanging from the ceiling stay on it when the room changes shape (`old` → the room now): a raised part put
/// over one lifts it up into the part. Things in the room stay inside it (`props::follow_room`).
fn follow_ceiling(e: &mut Engine, old: &Stage) {
    let st = e.show.stage.clone();
    for f in e.show.patch.iter_mut().filter(|f| f.mount.hanging) {
        if let Some(p) = f.mount.pos.as_mut() {
            if (p[2] - (old.ceiling_at(p[0], p[1]) - 0.15)).abs() < 0.3 {
                p[2] = st.ceiling_at(p[0], p[1]) - 0.15;
            }
        }
    }
    props::follow_room(e, old);
}

/// A laser drawing its pattern (`pts`, from its pattern picture): the shape in dots where it lands, in its colours
/// taking turns, with faint beams from the laser to it as haze shows them; posed and moving as its channels say
/// (`LaserMove`).
fn draw_pattern(p: &egui::Painter, v: &View, st: &Stage, l: &Light, pts: &[[f32; 2]], time: f32) {
    let Some(head) = v.screen(models::apex(v, l)) else { return };
    let side = models::side(l.dir, l.mount.roll);
    let pose = l.laser.pose(time);
    let every = pts.len().div_ceil(40).max(1);
    for (i, q) in pts.iter().enumerate() {
        let d = LaserMove::ray(l.dir, side, &pose, *q);
        let Some(end) = st.hit(l.head, d).and_then(|q| v.screen(q)) else { continue };
        let col = l.beams[pattern_colour(*q, l.beams.len())];
        if i % every == 0 {
            p.line_segment([head, end], Stroke::new(1.0_f32, fade(col, 0.06 + 0.12 * l.bright)));
        }
        p.circle_filled(end, 1.8, fade(col, 0.55 + 0.45 * l.bright));
    }
}

/// Thin beams out of a laser (a fan that sweeps, in the laser's colours taking turns, posed and moving as its channels
/// say, with a faint sheet of light between the rays as haze shows it) or an effect light (narrow beams round its dome,
/// turning), each with a dot where it lands.
fn draw_rays(p: &egui::Painter, v: &View, st: &Stage, l: &Light, time: f32) {
    let Some(head) = v.screen(models::apex(v, l)) else { return };
    let laser = l.body == Body::Laser;
    let rays: Vec<(Vec3, Color32)> = if laser {
        let s = models::side(l.dir, l.mount.roll);
        let pose = l.laser.pose(time);
        let sweep = (time * 1.3).sin() * 12.0;
        (0..9)
            .map(|i| {
                let x = (-30.0 + i as f32 * 7.5 + sweep) / LASER_SPREAD;
                (LaserMove::ray(l.dir, s, &pose, [x, 0.0]), l.beams[i % l.beams.len()])
            })
            .collect()
    } else {
        let (u, w, _) = across(l.dir, 1.0);
        let lean = 30f32.to_radians();
        (0..6)
            .map(|i| {
                let a = i as f32 / 6.0 * TAU + time * 0.6;
                let side = add(scale(u, a.cos()), scale(w, a.sin()));
                (norm(add(scale(l.dir, lean.cos()), scale(side, lean.sin()))), l.colour)
            })
            .collect()
    };
    if laser {
        // the sheet: each pair of neighbouring rays that land, in their colours
        let ends: Vec<Option<Pos2>> = rays.iter().map(|(d, _)| st.hit(l.head, *d).and_then(|q| v.screen(q))).collect();
        for i in 1..rays.len() {
            if let (Some(a), Some(b)) = (ends[i - 1], ends[i]) {
                let col = if rays[i - 1].1 == rays[i].1 { rays[i].1 } else { rays[i - 1].1.lerp_to_gamma(rays[i].1, 0.5) };
                p.add(egui::Shape::convex_polygon(vec![head, a, b], fade(col, 0.05 + 0.07 * l.bright), Stroke::NONE));
            }
        }
    }
    for (d, col) in rays {
        let Some(end) = st.hit(l.head, d).and_then(|q| v.screen(q)) else { continue };
        if laser {
            p.line_segment([head, end], Stroke::new(1.4_f32, fade(col, 0.35 + 0.5 * l.bright)));
            p.circle_filled(end, 2.5, col);
        } else {
            let spot: Vec<Pos2> = footprint(st, l.head, d, l.half).iter().filter_map(|q| v.screen(*q)).collect();
            if spot.len() >= 3 {
                let mut cone = spot.clone();
                cone.push(head);
                p.add(egui::Shape::convex_polygon(hull(cone), fade(col, 0.08 + 0.12 * l.bright), Stroke::NONE));
                p.add(egui::Shape::convex_polygon(hull(spot), fade(col, 0.4 + 0.5 * l.bright), Stroke::NONE));
            }
        }
    }
}

/// Fog out of a fog machine's nozzle while it puts some out: puffs drifting away and growing.
fn draw_fog(p: &egui::Painter, v: &View, l: &Light, time: f32) {
    if l.fog <= 0.02 {
        return;
    }
    let from = models::apex(v, l);
    for i in 0..8 {
        let k = (i as f32 + (time * 0.4).fract()) / 8.0;
        let wobble = ((i as f32 * 2.3 + time * 0.7).sin() * 0.15) * k;
        let at = add(from, add(scale(l.dir, 0.15 + 1.8 * k), [wobble, -wobble, 0.4 * k * k]));
        let Some(c) = v.screen(at) else { continue };
        let r = (0.06 + 0.5 * k) * v.px(at);
        let a = (k * 4.0).min(1.0) * (1.0 - k) * 10.0 * l.fog.sqrt();
        p.circle_filled(c, r, Color32::from_rgba_unmultiplied(0xB8, 0xC2, 0xCE, a as u8));
    }
}

/// A light's name under it, unless it would cover a name already there (`taken`).
fn draw_name(p: &egui::Painter, l: &Light, at: Pos2, taken: &mut Vec<Rect>) {
    let name: String = l.label.chars().take(22).collect();
    let g = p.layout_no_wrap(name, m::font(10.5), if l.selected { Color32::WHITE } else { TEXT_DIM });
    let r = Rect::from_min_size(pos2(at.x - g.size().x / 2.0, at.y), g.size());
    if taken.iter().any(|t| t.expand(2.0).intersects(r)) {
        return;
    }
    taken.push(r);
    p.galley(r.min, g, TEXT_DIM);
}

/// A line through `pts`, broken where it jumps (the path going round the other way).
fn path_line(p: &egui::Painter, pts: &[Pos2], stroke: Stroke, dashed: bool) {
    let mut run: Vec<Pos2> = Vec::new();
    let flush = |run: &mut Vec<Pos2>| {
        if run.len() > 1 {
            if dashed {
                p.extend(egui::Shape::dashed_line(run, stroke, 5.0, 4.0));
            } else {
                p.add(egui::Shape::line(run.clone(), stroke));
            }
        }
        run.clear();
    };
    for &q in pts {
        if run.last().is_some_and(|l| l.distance(q) > 120.0) {
            flush(&mut run);
        }
        run.push(q);
    }
    flush(&mut run);
}

/// The 3D stage in `size`: drag on the room to aim the selected lights (`Mode::Place`: drag lights to move them,
/// `Mode::Shape`: drag the dots of the raised ceiling), click a light to select it (Ctrl/Shift: add); right-drag to
/// turn the view, Shift + right-drag, the middle button or a drag on the room that does nothing else to slide it,
/// scroll to zoom, and the buttons in its corner (`nav`). `path` is a shape's next round for one light (its id, pan/tilt angles, whether the shape
/// runs).
pub(super) fn view(
    ui: &mut Ui,
    size: Vec2,
    e: &mut Engine,
    s: &mut WindowStates,
    assets: &mut Assets,
    cam: &mut Cam,
    mode: Mode,
    path: Option<(u32, &[(f32, f32)], bool)>,
) -> egui::Response {
    // an id that stays when rows above it come and go (selecting a light adds the mount rows): drags and the right-click
    // menu keep going
    let (_, rect) = ui.allocate_space(size);
    let resp = ui.interact(rect, ui.id().with("stage-view"), Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 10.0, BG);
    let st = e.show.stage.clone();
    let v = View::new(&st, cam, rect);
    let shaping = mode == Mode::Shape;
    let objects = mode == Mode::Objects;
    draw_room(&p, &v, &st, shaping, true);
    // things in the room: in "Room objects" picked, moved and sized here (before drawing, so they follow the mouse)
    let (editing, prop_tip) = if objects { props::input(ui, &resp, &v, e) } else { ((None, None, None), None) };
    let st = e.show.stage.clone();
    props::draw(&p, &v, &st, objects.then_some((editing.0, editing.1)));
    props::hidden(&p, &v, &st);
    let lights = lights(e);
    let time = ui.input(|i| i.time) as f32;
    if lights.iter().any(|l| l.fog > 0.02 || (l.bright > 0.04 && matches!(l.body, Body::Laser | Body::Effect))) {
        ui.ctx().request_repaint();
    }
    draw_beams(&p, &v, &st, &lights, assets, ui.ctx(), time, true);
    // the first selected light's keep-out areas, in red where its beam would land (one light: the areas of several
    // lights overlap and say little)
    if let Some(l) = lights.iter().find(|l| l.selected && e.show.fixture(l.id).is_some_and(|f| !f.keep_out.is_empty())) {
        let zones = e.show.fixture(l.id).map(|f| f.keep_out.clone()).unwrap_or_default();
        let zdisc = beam::Disc::mounted(mv::ZONE_EDGE, &l.mount);
        // each patch of the walls, floor and ceiling the camera sees is red when the light would have to point into a
        // keep-out area to reach it
        let red = Color32::from_rgba_unmultiplied(0xE0, 0x30, 0x30, 80);
        let mut mesh = egui::Mesh::default();
        for f in st.surfaces() {
            let c = f.corners;
            if dot(f.normal, sub(v.eye, c[0])) <= 0.0 {
                continue;
            }
            let long = |a: Vec3, b: Vec3| dot(sub(a, b), sub(a, b)).sqrt();
            let (lu, lv) = (long(c[1], c[0]).max(long(c[2], c[3])), long(c[3], c[0]).max(long(c[2], c[1])));
            let (nu, nv) = (((lu / 0.12).ceil() as usize).clamp(2, 80), ((lv / 0.12).ceil() as usize).clamp(2, 80));
            for iu in 0..nu {
                for iv in 0..nv {
                    let at = |a: f32, b: f32| f.at(a / nu as f32, b / nv as f32);
                    let mid = at(iu as f32 + 0.5, iv as f32 + 0.5);
                    let dir = beam::from_room(&l.mount, norm(sub(mid, l.head)));
                    if !mv::in_zones(&zones, zdisc.point(dir)) {
                        continue;
                    }
                    let corners = [at(iu as f32, iv as f32), at(iu as f32 + 1.0, iv as f32), at(iu as f32 + 1.0, iv as f32 + 1.0), at(iu as f32, iv as f32 + 1.0)];
                    let Some(pts) = v.screen_all(&corners) else { continue };
                    let idx = mesh.vertices.len() as u32;
                    for q in pts {
                        mesh.colored_vertex(q, red);
                    }
                    mesh.add_triangle(idx, idx + 1, idx + 2);
                    mesh.add_triangle(idx, idx + 2, idx + 3);
                }
            }
        }
        p.add(mesh);
        if let Some(at) = v.screen(l.head) {
            p.text(at - vec2(0.0, 26.0), Align2::CENTER_BOTTOM, "keep-out", m::font(10.0), Color32::from_rgb(0xFF, 0x80, 0x80));
        }
    }
    // a shape's path, where the beam will land
    if let Some((id, angles, running)) = path {
        if let Some(l) = lights.iter().find(|l| l.id == id) {
            let pts: Vec<Pos2> = angles
                .iter()
                .filter_map(|a| st.hit(l.head, beam::to_room(&l.mount, beam::direction(*a))))
                .filter_map(|q| v.screen(q))
                .collect();
            let stroke = if running {
                Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(0x3F, 0xD0, 0xF0, 170))
            } else {
                Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 150))
            };
            path_line(&p, &pts, stroke, !running);
        }
    }
    // the lights under a point of the view, nearest first (several when they line up from where the camera is)
    let under = |at: Pos2| -> Vec<u32> {
        let mut hits: Vec<(u32, f32)> = lights.iter().filter_map(|l| v.screen(models::apex(&v, l)).map(|q| (l.id, q.distance(at)))).filter(|(_, d)| *d < 18.0).collect();
        hits.sort_by(|a, b| a.1.total_cmp(&b.1));
        hits.into_iter().map(|h| h.0).collect()
    };
    let picked = |at: Pos2| -> Option<u32> { under(at).first().copied() };
    let hovered = resp.hover_pos().and_then(picked);
    let resp = match resp.hover_pos().map(|q| under(q).len()).filter(|n| *n > 1) {
        Some(n) => resp.on_hover_text(format!("{n} lights here: click again to pick the next one")),
        None => resp,
    };
    // the lights, far ones first; then names for the hovered and the selected ones where they don't cover each other
    let mut order: Vec<&Light> = lights.iter().collect();
    order.sort_by(|a, b| v.depth(b.head).total_cmp(&v.depth(a.head)));
    let mut names: Vec<(&Light, Pos2)> = order.iter().filter_map(|l| models::draw(&p, &v, l).map(|at| (*l, at))).collect();
    names.retain(|(l, _)| l.selected || hovered == Some(l.id));
    names.sort_by_key(|(l, _)| hovered != Some(l.id));
    let mut taken = Vec::new();
    for (l, at) in names {
        draw_name(&p, l, at, &mut taken);
    }
    // "Room shape": a dot on each side of every raised part and one in its middle for its height
    let grips: Vec<(usize, Grip, Pos2)> = if shaping {
        st.parts().iter().enumerate().flat_map(|(i, r)| Grip::ALL.iter().map(move |g| (i, *g, g.at(r)))).filter_map(|(i, g, q)| v.screen(q).map(|s| (i, g, s))).collect()
    } else {
        Vec::new()
    };
    let grip_under = |at: Pos2| grips.iter().filter(|g| g.2.distance(at) < 14.0).min_by(|a, b| a.2.distance(at).total_cmp(&b.2.distance(at))).map(|g| (g.0, g.1));
    let grip_id = resp.id.with("room-grip");
    let held: Option<(usize, Grip, f32)> = ui.data(|d| d.get_temp(grip_id)).flatten();
    let hot = held.map(|h| (h.0, h.1)).or_else(|| resp.hover_pos().and_then(grip_under));
    for (i, g, at) in &grips {
        let on = hot == Some((*i, *g));
        let r = if on { 7.5 } else { 5.5 };
        p.circle(*at, r, if *g == Grip::Top { Color32::WHITE } else { SELECT }, Stroke::new(1.5_f32, BG));
        if *g == Grip::Top {
            // up and down arrows: this one sets the height
            for k in [-1.0f32, 1.0] {
                let tip = *at + vec2(0.0, k * (r + 7.0));
                p.add(egui::Shape::convex_polygon(vec![tip, tip + vec2(-4.0, -k * 5.0), tip + vec2(4.0, -k * 5.0)], Color32::WHITE, Stroke::NONE));
            }
        }
    }
    let resp = match (shaping, hot) {
        (true, Some((_, g))) if held.is_none() => resp.on_hover_text(g.tip()),
        _ => match prop_tip {
            Some(t) => resp.on_hover_text(t),
            None => resp,
        },
    };
    let wide = rect.width() > 520.0;
    let hint = match (mode, wide) {
        (Mode::Shape, _) if grips.is_empty() => "Add a raised part above to give the ceiling another height  ·  drag the room: slide  ·  right-drag: turn  ·  scroll: zoom",
        (Mode::Shape, true) => "Drag the blue dots to move the sides of a raised part, the white one to set how high it is  ·  drag the room: slide  ·  right-drag: turn  ·  scroll: zoom",
        (Mode::Shape, false) => "Blue dots: sides  ·  white dot: height  ·  right-drag: turn",
        (Mode::Objects, true) => "Click a thing to pick it, drag it to move it  ·  blue dots: its sides  ·  white dot: how high  ·  yellow dot: drag round to turn it  ·  Delete: remove it  ·  drag the room: slide  ·  right-drag: turn  ·  scroll: zoom",
        (Mode::Objects, false) => "Drag a thing: move  ·  dots: size  ·  yellow: turn  ·  right-drag: view",
        (Mode::Place, _) => "Drag a light to move it  ·  right-click a moving head: is it against a wall?  ·  drag the room: slide  ·  right-drag: turn  ·  scroll: zoom",
        (Mode::Aim, true) => "Drag on the room to aim the selected lights  ·  click a light to select it, drag it to move it  ·  right-click a light: put it back, let go, walls  ·  right-drag: turn  ·  Shift + right-drag: slide  ·  scroll: zoom",
        (Mode::Aim, false) => "Drag the room: aim  ·  drag a light: move  ·  right-drag: turn  ·  Shift + right-drag: slide",
    };
    if objects {
        props::marks(&p, &v, &st, editing.0, editing.2);
    }
    let g = m::clipped(ui, hint, m::font(10.5), TEXT_DIM, rect.width() - 20.0);
    p.galley(pos2(rect.left() + 10.0, rect.bottom() - 8.0 - g.size().y), g, TEXT_DIM);
    // the camera's buttons, over everything (and taking the clicks on them)
    nav::pad(ui, rect, cam, &st);

    // ---- input
    let pointer = resp.interact_pointer_pos();
    // a drag with the left button on the room where it does nothing else (not on a light, a thing or a dot; in Aim
    // off the room) slides the view
    let slide_id = resp.id.with("sliding");
    if resp.drag_started_by(egui::PointerButton::Primary) {
        let origin = ui.input(|i| i.pointer.press_origin()).or(pointer);
        let free = origin.is_some_and(|o| match mode {
            Mode::Objects => !props::holding(ui.ctx(), resp.id),
            Mode::Shape => grip_under(o).is_none(),
            Mode::Place => picked(o).is_none(),
            Mode::Aim => picked(o).is_none() && st.hit_seen(v.eye, v.ray(o)).is_none(),
        });
        ui.data_mut(|d| d.insert_temp(slide_id, free));
    }
    let sliding = ui.data(|d| d.get_temp::<bool>(slide_id)).unwrap_or(false) && resp.dragged_by(egui::PointerButton::Primary);
    let shift = ui.input(|i| i.modifiers.shift);
    if let Some(at) = pointer.filter(|_| sliding || resp.dragged_by(egui::PointerButton::Middle) || (shift && resp.dragged_by(egui::PointerButton::Secondary))) {
        nav::drag(cam, &st, &v, at - resp.drag_delta(), at);
    } else if resp.dragged_by(egui::PointerButton::Secondary) {
        let d = resp.drag_delta();
        nav::turn(cam, d.x * 0.008);
        nav::tilt(cam, d.y * 0.008);
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            nav::scroll(cam, &st, &v, resp.hover_pos(), scroll);
            // the panel around shouldn't scroll as well
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
    }
    nav::keys(ui, rect, cam, &st);
    let drag_id = resp.id.with("moving-light");
    if resp.clicked() && !objects {
        if let Some(at) = pointer {
            // where lights line up, each click picks the next one
            let ids = under(at);
            let next = match (e.selected.iter().next(), e.selected.len()) {
                (Some(cur), 1) => ids.iter().position(|i| i == cur).map(|k| ids[(k + 1) % ids.len()]),
                _ => None,
            };
            match next.or(ids.first().copied()) {
                Some(id) => {
                    if ui.input(|i| i.modifiers.ctrl || i.modifiers.shift || i.modifiers.command) {
                        if !e.selected.remove(&id) {
                            e.selected.insert(id);
                        }
                    } else {
                        e.selected = [id].into_iter().collect();
                    }
                }
                None if mode == Mode::Aim => {
                    if let Some(t) = st.hit_seen(v.eye, v.ray(at)) {
                        undo::keep_aim(ui.ctx(), e);
                        aim_at(e, s, t);
                    }
                }
                None => {}
            }
        }
    }
    if resp.drag_started_by(egui::PointerButton::Primary) && !objects && !sliding {
        let origin = ui.input(|i| i.pointer.press_origin()).or(pointer);
        if shaping {
            // a dot of a raised part: its side follows the mouse over the plane of its ceiling
            let g = origin.and_then(grip_under).and_then(|(i, g)| st.parts().get(i).map(|r| (i, g, g.at(r)[2])));
            ui.data_mut(|d| d.insert_temp(grip_id, g));
        } else {
            // the light under the press (the pointer has moved a little by the time a drag starts): grabbing a light
            // moves it, in Aim too (aiming there would hold the selected heads where they point, above every show)
            let id = origin.and_then(picked);
            if let Some(id) = id {
                if let Some(f) = e.show.fixture(id) {
                    undo::call_it(ui.ctx(), format!("moving {}", f.label));
                }
                pin_all(e);
                if !e.selected.contains(&id) {
                    e.selected = [id].into_iter().collect();
                }
            }
            if id.is_none() && mode == Mode::Aim {
                undo::keep_aim(ui.ctx(), e);
            }
            // it slides over the height its head starts at (it can go up into a raised part as it moves)
            let plane = id.and_then(|id| lights.iter().find(|l| l.id == id)).map(|l| l.head[2]).unwrap_or(0.0);
            ui.data_mut(|d| d.insert_temp(drag_id, id.map(|id| (id, plane))));
        }
    }
    let moving: Option<(u32, f32)> = ui.data(|d| d.get_temp(drag_id)).flatten();
    if resp.dragged_by(egui::PointerButton::Primary) && shaping {
        if let (Some((i, g, z)), Some(at)) = (held, pointer) {
            let old = st.clone();
            let r = st.parts()[i];
            let next = if g == Grip::Top {
                let mid = g.at(&r);
                Raised { height: (r.height - resp.drag_delta().y / v.px(mid)).clamp(st.height + 0.3, 30.0), ..r }
            } else {
                let ray = v.ray(at);
                let t = if ray[2].abs() > 1e-4 { (z - v.eye[2]) / ray[2] } else { -1.0 };
                if t > 0.0 { grip_to(&st, &r, g, add(v.eye, scale(ray, t))) } else { r }
            };
            if next != r {
                e.show.stage.raised[i] = next;
                follow_ceiling(e, &old);
            }
        }
    }
    if resp.dragged_by(egui::PointerButton::Primary) && !shaping && !objects && !sliding {
        if let Some(at) = pointer {
            if let Some((id, plane)) = moving {
                // slide the light over the floor (a hanging one along the ceiling: up into a raised part and back)
                if let Some(l) = lights.iter().find(|l| l.id == id) {
                    let r = v.ray(at);
                    if r[2].abs() > 1e-4 {
                        // the head follows the mouse (it is what you see and grab), the base goes under it
                        let t = (plane - v.eye[2]) / r[2];
                        if t > 0.0 {
                            let q = st.clamp(add(v.eye, scale(r, t)));
                            let z = slide_height(&st, l.pos, l.mount.hanging, q[0], q[1]);
                            if let Some(f) = e.show.patch.iter_mut().find(|f| f.id == l.id) {
                                f.mount.pos = Some([q[0], q[1], z]);
                            }
                        }
                    }
                }
            } else if mode == Mode::Aim {
                if let Some(t) = st.hit_seen(v.eye, v.ray(at)) {
                    aim_at(e, s, t);
                }
            }
        }
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| d.remove::<bool>(slide_id));
        ui.data_mut(|d| d.remove::<Option<(usize, Grip, f32)>>(grip_id));
        // it may pass over other lights while dragged; let go on top of one, it moves to the nearest free spot
        ui.data_mut(|d| d.remove::<Option<(u32, f32)>>(drag_id));
        if let Some((id, _)) = moving {
            let at = place_of(e, id);
            place_light(e, id, at);
        }
    }
    // right-click a light: put back where it points, let go of it; a moving head also which walls it is up against
    let menu_id = resp.id.with("light-menu");
    if resp.secondary_clicked() {
        let at = ui.input(|i| i.pointer.interact_pos());
        let id = at.and_then(picked);
        if let Some(id) = id {
            if !e.selected.contains(&id) {
                e.selected = [id].into_iter().collect();
            }
        }
        ui.data_mut(|d| d.insert_temp(menu_id, id));
    }
    if let Some(id) = ui.data(|d| d.get_temp::<Option<u32>>(menu_id)).flatten() {
        resp.context_menu(|ui| light_menu(ui, e, s, id));
        // (it gives None even while open)
        if !resp.context_menu_opened() {
            ui.data_mut(|d| d.remove::<Option<u32>>(menu_id));
        }
    }
    resp
}

/// Every light's beam: where it lands and its cone (lit beams in their colour, gobos projected where they land, lasers /
/// effects as rays, fog as puffs), dark ones as a dotted aim line, and a dashed line to where a moving head is going.
fn draw_beams(p: &egui::Painter, v: &View, st: &Stage, lights: &[Light], assets: &mut Assets, ctx: &egui::Context, time: f32, aim_lines: bool) {
    // where each beam lands, and its cone: lit beams in their colour, dark ones as a dotted aim line
    for l in lights {
        let Some(head) = v.screen(models::apex(v, l)) else { continue };
        if l.body == Body::Fog {
            draw_fog(p, v, l, time);
            continue;
        }
        // a laser's pattern picture, when it shows one
        let pattern = l.gobo.as_ref().filter(|g| l.body == Body::Laser && !g.image.trim().is_empty()).and_then(|g| assets.laser_points(&g.image));
        if l.bright > 0.04 && pattern.is_some() {
            draw_pattern(p, v, st, l, pattern.as_deref().map_or(&[], |x| x.as_slice()), time);
        } else if l.bright > 0.04 && matches!(l.body, Body::Laser | Body::Effect) {
            draw_rays(p, v, st, l, time);
        } else if l.bright > 0.04 {
            let fp = footprint(st, l.head, l.dir, l.half);
            let spot: Vec<Pos2> = fp.iter().filter_map(|q| v.screen(*q)).collect();
            if spot.len() >= 3 {
                // the gobo's pattern where the beam lands, when it has a picture; else the round spot
                let pic = l.gobo.as_ref().filter(|g| !g.image.trim().is_empty()).and_then(|g| assets.gobo_mask(ctx, &g.image));
                let drawn = l.gobo.as_ref().and_then(|g| g.gobo);
                let patterned = pic.is_some() || drawn.is_some();
                // a gobo lets less light through: a fainter haze, so the pattern isn't washed out
                let mut cone = spot.clone();
                cone.push(head);
                let haze = if patterned { 0.03 + 0.07 * l.bright } else { 0.06 + 0.14 * l.bright };
                p.add(egui::Shape::convex_polygon(hull(cone), fade(l.colour, haze), Stroke::NONE));
                let lit = fade(l.colour, if patterned { 0.4 + 0.6 * l.bright } else { 0.25 + 0.45 * l.bright });
                match (pic, drawn) {
                    (Some(tex), _) => project_picture(p, v, st, l, &tex, lit),
                    (None, Some(g)) => project_drawn(p, v, st, l, &g, lit),
                    _ => {
                        p.add(egui::Shape::convex_polygon(hull(spot), lit, Stroke::NONE));
                    }
                }
            }
        } else if let Some(end) = st.hit(l.head, l.dir).and_then(|q| v.screen(q)).filter(|_| aim_lines) {
            let col = if l.selected { fade(SELECT, 0.7) } else { Color32::from_rgba_unmultiplied(0x8A, 0x9B, 0xAE, 110) };
            p.extend(egui::Shape::dashed_line(&[head, end], Stroke::new(1.2_f32, col), 4.0, 4.0));
            p.circle_stroke(end, 4.0, Stroke::new(1.2_f32, col));
        }
        // still on its way: a thin dashed line to where it is going
        if aim_lines && l.moving && beam::angle_between(l.dir, l.goal) > 2.0 {
            if let Some(end) = st.hit(l.head, l.goal).and_then(|q| v.screen(q)) {
                let col = fade(if l.bright > 0.04 { l.colour } else { Color32::from_rgb(0x8A, 0x9B, 0xAE) }, 0.55);
                p.extend(egui::Shape::dashed_line(&[head, end], Stroke::new(1.0_f32, col), 3.0, 5.0));
                p.circle_stroke(end, 5.0, Stroke::new(1.0_f32, col));
            }
        }
    }
}

/// The 3D stage to look at, not to work in (the Auto DJ's show page on a big screen): the room darkened, the light
/// bouncing round it in the lights' colours, every beam with a soft glow where it lands, the lights, no selection, names
/// or aim lines, and no input. `cam` is moved by the caller.
pub(super) fn show_off(p: &egui::Painter, rect: Rect, e: &Engine, assets: &mut Assets, ctx: &egui::Context, cam: &Cam, time: f32) {
    let st = e.show.stage.clone();
    let v = View::new(&st, cam, rect);
    draw_room(p, &v, &st, false, false);
    props::draw(p, &v, &st, None);
    props::hidden(p, &v, &st);
    let mut lights = lights(e);
    for l in lights.iter_mut() {
        l.selected = false;
    }
    // the room in the dark, lit a little by the lights' colours
    let lit: Vec<&Light> = lights.iter().filter(|l| l.bright > 0.04 && l.body != Body::Fog).collect();
    let total: f32 = lit.iter().map(|l| l.bright).sum();
    let k = (total / lights.len().max(1) as f32).clamp(0.0, 1.0);
    p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(4, 6, 12, (150.0 - 50.0 * k) as u8));
    if total > 0.0 {
        let mix = |f: fn(Color32) -> u8| (lit.iter().map(|l| f(l.colour) as f32 * l.bright).sum::<f32>() / total) as u8;
        let c = Color32::from_rgb(mix(|c| c.r()), mix(|c| c.g()), mix(|c| c.b()));
        p.rect_filled(rect, 0.0, fade(c, 0.02 + 0.05 * k));
    }
    // a soft glow round where each beam lands
    for l in &lit {
        if matches!(l.body, Body::Laser | Body::Effect) {
            continue;
        }
        let spot: Vec<Pos2> = footprint(&st, l.head, l.dir, l.half).iter().filter_map(|q| v.screen(*q)).collect();
        if spot.len() < 3 {
            continue;
        }
        let k = 1.0 / spot.len() as f32;
        let mid = spot.iter().fold(Vec2::ZERO, |a, q| a + q.to_vec2() * k).to_pos2();
        for (grow, a) in [(2.0, 0.03), (1.4, 0.05)] {
            let ring: Vec<Pos2> = spot.iter().map(|q| mid + (*q - mid) * grow).collect();
            p.add(egui::Shape::convex_polygon(hull(ring), fade(l.colour, a * l.bright), Stroke::NONE));
        }
    }
    draw_beams(p, &v, &st, &lights, assets, ctx, time, false);
    let mut order: Vec<&Light> = lights.iter().collect();
    order.sort_by(|a, b| v.depth(b.head).total_cmp(&v.depth(a.head)));
    for l in order {
        models::draw(p, &v, l);
        // the lens glows in the light's colour
        if let (Some(at), true) = (v.screen(models::apex(&v, l)), l.bright > 0.04 && l.body != Body::Fog) {
            let r = (v.px(l.head) * 0.16).clamp(4.0, 20.0);
            p.circle_filled(at, r * 1.8, fade(l.colour, 0.07 * l.bright));
            p.circle_filled(at, r, fade(l.colour, 0.16 * l.bright));
        }
    }
}

/// The right-click menu of a light in the 3D stage (of every selected light, when it is one of them): undo the last
/// aim, point lights that can't move the way they came, let go of where heads were aimed or of everything set on the
/// lights; for moving heads also the walls they are up against (`wall_menu`).
fn light_menu(ui: &mut Ui, e: &mut Engine, s: &mut WindowStates, id: u32) {
    use super::ribbon::{item, note};
    super::ribbon::menu_style(ui);
    let ids: Vec<u32> = if e.selected.contains(&id) { e.show.patch.iter().filter(|f| e.selected.contains(&f.id)).map(|f| f.id).collect() } else { vec![id] };
    let Some(f) = e.show.fixture(id) else {
        ui.close_menu();
        return;
    };
    let one = ids.len() == 1;
    let title = if one { f.label.clone() } else { format!("{} lights", ids.len()) };
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(egui::RichText::new(title).font(bold(12.5)).color(ink()));
    });
    // the DMX channels each light uses, first to last
    let mut spans: Vec<(usize, u16, String)> = e
        .show
        .patch
        .iter()
        .filter(|f| ids.contains(&f.id))
        .map(|f| {
            let span = dmx_span(f, e.show.def_of(f).channel_count());
            (f.universe, f.address, if one { span } else { format!("{}  ·  {span}", f.label) })
        })
        .collect();
    spans.sort();
    const LISTED: usize = 8;
    for (_, _, text) in spans.iter().take(LISTED) {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(egui::RichText::new(text).size(11.5).color(muted()))
                .on_hover_text("Set the same start address on the light itself (its display or DIP switches)");
        });
    }
    if spans.len() > LISTED {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(egui::RichText::new(format!("and {} more", spans.len() - LISTED)).size(11.5).color(muted()));
        });
    }
    let mut offered = false;
    if let Some(what) = undo::next(ui.ctx()) {
        offered = true;
        if item(ui, &format!("Undo {what}")).on_hover_text("Undo the last thing done in the 3D stage (Ctrl+Z)").clicked() {
            undo::undo(ui.ctx(), e);
            ui.close_menu();
        }
    }
    // lights that can't move but were pointed somewhere else than the way they came
    let turned: Vec<(Body, Mount)> = e
        .show
        .patch
        .iter()
        .filter(|f| ids.contains(&f.id) && f.mount.aim.is_some())
        .map(|f| (e.show.def_of(f).body(), f.mount))
        .filter(|(b, _)| !b.moves())
        .collect();
    if let Some((body, mount)) = turned.first() {
        offered = true;
        let d = models::default_aim(*body, mount);
        let way = if d[2] > 0.9 { "straight up" } else if d[2] < -0.9 { "straight down" } else { "at the front" };
        let text = if turned.len() == 1 { format!("Point it {way} again") } else { format!("Point them {way} again") };
        if item(ui, &text).on_hover_text("Back to the way it points when it is first put in the room").clicked() {
            for f in e.show.patch.iter_mut().filter(|f| ids.contains(&f.id)) {
                f.mount.aim = None;
            }
            ui.close_menu();
        }
    }
    let held: Vec<u32> = e.held_heads().into_iter().filter(|h| ids.contains(h)).collect();
    if !held.is_empty() {
        offered = true;
        let text = if held.len() == 1 { "Let go of where you aimed it" } else { "Let go of where you aimed them" };
        if item(ui, text)
            .on_hover_text("Forget where you pointed it: scenes, shows and the Auto DJ move it again (colours and the rest you set stay)")
            .clicked()
        {
            e.release_aim(&held);
            ui.close_menu();
        }
    }
    let set: bool = e.show.patch.iter().filter(|f| ids.contains(&f.id)).any(|f| {
        let n = e.show.def_of(f).channel_count();
        e.programmer.range(f.slot(0)..f.slot(0) + n).next().is_some()
    });
    if set {
        offered = true;
        if item(ui, "Undo my changes")
            .on_hover_text("Let go of everything you set on it (brightness, colour, where it points...): scenes, shows and the Auto DJ take over")
            .clicked()
        {
            let keep = std::mem::replace(&mut e.selected, ids.iter().copied().collect());
            windows::undo_selected(e, s);
            e.selected = keep;
            ui.close_menu();
        }
    }
    if !offered {
        note(ui, if one { "Nothing set on it: it points the way it came" } else { "Nothing set on them: they point the way they came" });
    }
    if e.show.patch.iter().any(|f| ids.contains(&f.id) && e.show.def_of(f).body().moves()) {
        ui.separator();
        wall_menu(ui, e, id);
    }
}

/// The DMX channels a light of `n` channels uses: "DMX 1 – 12  ·  12 channels", with its universe when not the first.
fn dmx_span(f: &PatchedFixture, n: usize) -> String {
    let last = f.address as usize + n.max(1) - 1;
    let range = if n > 1 { format!("DMX {} – {last}  ·  {n} channels", f.address) } else { format!("DMX {}  ·  1 channel", f.address) };
    if f.universe > 0 {
        format!("Universe {}  ·  {range}", f.universe + 1)
    } else {
        range
    }
}

/// The walls in the right-click menu of a moving head (of every selected head, when it is one of them): the walls of
/// the room it is up against, so it never shines at them (`moves::Against`: the wall keep-out areas, kept by every
/// scene, show, button and the Auto DJ), or that it stands free and shines all round; and "never past level".
fn wall_menu(ui: &mut Ui, e: &mut Engine, id: u32) {
    let heads: Vec<u32> = if e.selected.contains(&id) {
        e.show.patch.iter().filter(|f| e.selected.contains(&f.id) && e.show.def_of(f).body().moves()).map(|f| f.id).collect()
    } else {
        vec![id]
    };
    let zones: Vec<Vec<Zone>> = heads.iter().filter_map(|h| e.show.fixture(*h)).map(|f| f.keep_out.clone()).collect();
    let all = |z: &Zone| zones.iter().all(|zs| zs.contains(z));
    let set = |e: &mut Engine, what: &dyn Fn(&mut Vec<Zone>)| {
        for f in e.show.patch.iter_mut().filter(|f| heads.contains(&f.id)) {
            what(&mut f.keep_out);
        }
    };
    let free = zones.iter().all(|z| !mv::Against::of(z).any());
    if super::ribbon::check(ui, free, "Stands free: shines all round")
        .on_hover_text("Nothing right next to it: it may point anywhere, behind it too")
        .clicked()
    {
        set(e, &|z| mv::Against::WALLS.iter().for_each(|w| mv::set_against(z, *w, false)));
        ui.close_menu();
    }
    // the wall nearest to it first
    let (nearest, gap) = mv::nearest_wall(&e.show.stage, place_of(e, id));
    let mut walls = mv::Against::WALLS.to_vec();
    walls.sort_by_key(|w| *w != nearest);
    for w in walls {
        let on = all(&w.zone());
        let text = if w == nearest && heads.len() == 1 {
            format!("Up against the {}  ·  {:.1} m away", w.wall_name(), gap)
        } else {
            format!("Up against the {}", w.wall_name())
        };
        if super::ribbon::check(ui, on, &text)
            .on_hover_text(format!("It never shines at the {} (nor at the floor or ceiling between it and that wall)", w.wall_name()))
            .clicked()
        {
            set(e, &|z| mv::set_against(z, w, !on));
            ui.close_menu();
        }
    }
    ui.separator();
    let level = mv::Preset::PastLevel.zone();
    let on = all(&level);
    if super::ribbon::check(ui, on, "Never past level")
        .on_hover_text("A hanging head never points up at the ceiling, one on the floor never down at it")
        .clicked()
    {
        set(e, &|z| {
            z.retain(|x| *x != level);
            if !on {
                z.push(level.clone());
            }
        });
        ui.close_menu();
    }
    super::ribbon::note(ui, "Draw areas of your own on the Moves tab");
}

// ----------------------------------------------------------------- window

/// The 3D stage ribbon's key in egui's memory (slim or whole).
const RIBBON: &str = "stage";

/// What the 3D stage's ribbon and menus do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Cmd {
    Mode(Mode),
    /// One of `VIEWS`.
    View(usize),
    Floor,
    Hang,
    /// Turn the picked lights 45° (true: to the right).
    Turn(bool),
    Swap,
    /// Point the picked lights that can't move one of the `POINTS` ways.
    Point(usize),
    OnSide,
    /// Undo / redo the last thing done in the 3D stage (`undo`).
    Undo,
    Redo,
    PutBack,
    /// Let the Auto DJ move the heads held where they were aimed.
    LetGo,
    /// Pick every light, or let go of the picked lights (and the picked room object).
    PickAll,
    PickNone,
    AddRaised,
    /// Add preset `i` (`props::presets`) to the room.
    Add(usize),
    CopyThing,
    RemoveThing,
    /// Closer (1), further (-1), the whole room in view (0).
    Zoom(i8),
    Slim,
    Maximise,
    /// The Auto DJ on a big screen (full screen here), or in the web browser.
    BigScreen,
    BigBrowser,
}

/// The four things dragging in the room can do: (mode, name, what it does, picture).
const MODES: [(Mode, &str, &str, Art); 4] = [
    (Mode::Aim, "Aim lights", "Drag on the floor, walls or ceiling: the picked lights point there", Art::StageAim),
    (Mode::Place, "Place lights", "Drag each light to where it really is in your room. Places are saved straight away.", Art::StagePlace),
    (Mode::Shape, "Room shape", "How big your room is, and parts of the ceiling that are higher (a roof lantern, skylights, a loft)", Art::StageShape),
    (
        Mode::Objects,
        "Room objects",
        "Tables, the DJ booth, speakers, sofas, doors: build up your room. Lights stand on them, beams land on them.",
        Art::StageObjects,
    ),
];

/// Where the camera can jump to: (name, what you see, picture, camera).
const VIEWS: [(&str, &str, Art, Cam); 3] = [
    ("From behind", "From the back of the room, looking at the front (right-drag in the room to turn the view)", Art::StageBehind, Cam::BEHIND),
    ("From above", "Straight down on the room, like a plan", Art::StageAbove, Cam::ABOVE),
    ("From the side", "From the side of the room: how high things are", Art::StageSide, Cam::SIDE),
];

/// Ways a light that can't move can be pointed: (name, what it does, degrees up, degrees round from the front).
/// Without "round" it keeps the way it faces round the room.
const POINTS: [(&str, &str, f32, Option<f32>); 7] = [
    ("Up", "Straight up, at the ceiling", 90.0, None),
    ("Level", "Level, the way it faces round the room", 0.0, None),
    ("Down", "Straight down, at the floor", -90.0, None),
    ("Front wall", "Level, at the front wall", 0.0, Some(0.0)),
    ("Left wall", "Level, at the left wall", 0.0, Some(-90.0)),
    ("Right wall", "Level, at the right wall", 0.0, Some(90.0)),
    ("Back wall", "Level, at the back wall", 0.0, Some(180.0)),
];

/// What the picked lights are, for the ribbon, the menus and the rows.
#[derive(Default)]
struct Picked {
    n: usize,
    /// Moving heads among them.
    heads: usize,
    hanging: usize,
    /// Heads with left and right swapped.
    swapped: usize,
    /// Lights that can't move (they point the way they are turned).
    fixed: usize,
    /// Bars, strobes or lasers among them (they can lie on their side).
    long: bool,
    /// Lights dragged to a place (Put back sends them back to where they were placed automatically).
    placed: usize,
}

fn picked_lights(e: &Engine) -> Picked {
    let mut p = Picked::default();
    for f in e.show.patch.iter().filter(|f| e.selected.contains(&f.id)) {
        let body = e.show.def_of(f).body();
        p.n += 1;
        p.heads += body.moves() as usize;
        p.fixed += !body.moves() as usize;
        p.hanging += f.mount.hanging as usize;
        p.swapped += (body.moves() && f.mount.mirror) as usize;
        p.long |= matches!(body, Body::Bar | Body::Strobe | Body::Laser);
        p.placed += f.mount.pos.is_some() as usize;
    }
    p
}

/// A room seen from above (the front at the top) with an arrow from the middle to the wall `round` degrees round from
/// the front: "point it at that wall".
fn wall_picture(round: f32) -> Picture {
    Picture::Draw(std::rc::Rc::new(move |p: &egui::Painter, r: Rect| {
        let s = r.width().min(r.height()) * 0.86;
        let room = Rect::from_center_size(r.center(), vec2(s, s));
        p.rect(room, 3.0, themed(Color32::from_rgb(0xF1, 0xEC, 0xDF)), Stroke::new(1.5_f32, themed(Color32::from_rgb(0x1E, 0x29, 0x3B))), egui::StrokeKind::Inside);
        let (sn, cs) = round.to_radians().sin_cos();
        let dir = vec2(sn, -cs);
        let c = room.center();
        let tip = c + dir * (s * 0.40);
        let col = Color32::from_rgb(0xD9, 0x2A, 0x8F);
        p.line_segment([c - dir * (s * 0.12), tip - dir * (s * 0.12)], Stroke::new(s * 0.09, col));
        let side = vec2(-dir.y, dir.x) * (s * 0.16);
        p.add(egui::Shape::convex_polygon(vec![tip, tip - dir * (s * 0.2) + side, tip - dir * (s * 0.2) - side], col, Stroke::NONE));
        p.circle_filled(c - dir * (s * 0.16), s * 0.09, Color32::from_rgb(0x1E, 0x29, 0x3B));
    }))
}

/// A curved arrow going back (undo), or forwards (`redo`: the same, mirrored).
fn undo_picture(redo: bool) -> Picture {
    Picture::Draw(std::rc::Rc::new(move |p: &egui::Painter, r: Rect| {
        let s = r.width().min(r.height());
        let c = r.center() + vec2(0.0, s * 0.08);
        let rad = s * 0.3;
        let k = if redo { -1.0 } else { 1.0 };
        let col = Color32::from_rgb(0xF2, 0xA9, 0x1E);
        let arc: Vec<Pos2> = (0..=16).map(|i| {
            let a = std::f32::consts::PI * (1.05 + 1.0 * i as f32 / 16.0);
            c + vec2(-a.cos() * k, a.sin()) * rad
        }).collect();
        let end = arc[0];
        p.add(egui::Shape::line(arc, Stroke::new(s * 0.11, col)));
        p.add(egui::Shape::convex_polygon(vec![end + vec2(-s * 0.2 * k, 0.0), end + vec2(s * 0.08 * k, -s * 0.16), end + vec2(s * 0.08 * k, s * 0.16)], col, Stroke::NONE));
    }))
}

/// The picked thing in the room drawn twice (Copy), or with a red cross over it (Remove).
fn thing_picture(q: Option<&mothdmx_core::props::Prop>, remove: bool) -> Picture {
    let Some(q) = q else { return Picture::Art(Art::StageObjects) };
    let draw = props::picture(q);
    Picture::Draw(std::rc::Rc::new(move |p: &egui::Painter, r: Rect| {
        if remove {
            draw(p, r.shrink(2.0));
            super::icons::cross(p, r, 3.0, Color32::from_rgb(0xE0, 0x3A, 0x2F));
        } else {
            let k = r.width().min(r.height()) * 0.18;
            draw(p, r.shrink(k).translate(vec2(-k * 0.6, -k * 0.6)));
            draw(p, r.shrink(k).translate(vec2(k * 0.6, k * 0.6)));
        }
    }))
}

/// The ribbon's groups: what dragging does, where to look from, and what can be done in this mode.
fn groups(e: &Engine, ctx: &egui::Context, win: &StageWin) -> Vec<Group<Cmd>> {
    let mut gs = vec![
        Group::new("What to do", 4, MODES.iter().map(|(m, label, tip, art)| Item::new(Cmd::Mode(*m), *art, label, tip, win.mode == *m)).collect()).switch(),
        Group::new("Look from", 3, VIEWS.iter().enumerate().map(|(i, (label, tip, art, cam))| Item::new(Cmd::View(i), *art, label, tip, win.cam == *cam)).collect()),
    ];
    match win.mode {
        Mode::Aim | Mode::Place => {
            let p = picked_lights(e);
            gs.push(Group::new("Pick lights", 2, pick_items(e, &p)));
            if p.n > 0 {
                gs.push(Group::new("How it is mounted", 2, mount_items(&p)));
            }
            if p.fixed > 0 {
                gs.push(Group::new("Where it points", 3, point_items(&p)));
            }
            gs.push(Group::new("Undo", 2, undo_items(e, ctx, &p)));
        }
        Mode::Shape => gs.push(Group::new(
            "Ceiling",
            1,
            vec![Item::new(
                Cmd::AddRaised,
                Art::StageRaise,
                "Add a raised part",
                "A part of the ceiling higher than the rest (a roof lantern, a loft, an extension): it starts over the front half of the room, 1 m higher",
                false,
            )],
        )),
        Mode::Objects => {
            for (group, _) in ADD_GROUPS {
                gs.push(Group::new(group, 0, add_items(group)));
            }
            let st = &e.show.stage;
            let sel = props::picked(ctx, st).and_then(|i| st.props.get(i));
            let pick = "Click a thing in the room first";
            gs.push(Group::new(
                "Picked thing",
                0,
                vec![
                    Item::drawn(Cmd::CopyThing, thing_picture(sel, false), "Copy", "Another one the same, next to it", false).unless(sel.is_some(), pick),
                    Item::drawn(Cmd::RemoveThing, thing_picture(sel, true), "Remove", "Take it out of the room (lights on it go down to the floor)", false)
                        .unless(sel.is_some(), pick),
                ],
            ));
        }
    }
    if matches!(win.mode, Mode::Shape | Mode::Objects) {
        gs.push(Group::new("Undo", 2, undo_redo(ctx, false)));
    }
    gs
}

/// Undo and Redo, for every mode (`lights`: with a light in their pictures).
fn undo_redo(ctx: &egui::Context, lights: bool) -> Vec<Item<Cmd>> {
    let (back, again) = if lights { (Picture::Art(Art::StageUndoAim), Picture::Mirror(Art::StageUndoAim)) } else { (undo_picture(false), undo_picture(true)) };
    vec![
        Item::drawn(Cmd::Undo, back, "Undo", "Undo the last thing you did in the 3D stage: moving or aiming lights, the room, its objects (Ctrl+Z)", false)
            .unless(undo::can_undo(ctx), "Nothing to undo yet"),
        Item::drawn(Cmd::Redo, again, "Redo", "Do again what you just undid (Ctrl+Y)", false).unless(undo::can_redo(ctx), "Nothing undone to do again"),
    ]
}

fn pick_items(e: &Engine, p: &Picked) -> Vec<Item<Cmd>> {
    vec![
        Item::new(Cmd::PickAll, Art::RibbonSelectAll, "Select all", "Pick every light in the room (Ctrl+click a light to add or take out just that one)", false)
            .unless(p.n < e.show.patch.len(), "Every light is picked already"),
        Item::new(Cmd::PickNone, Art::RibbonSelectNone, "Select none", "Let go of the picked lights (Esc)", false).unless(p.n > 0, "No light is picked"),
    ]
}

fn mount_items(p: &Picked) -> Vec<Item<Cmd>> {
    let mut items = vec![
        Item::new(Cmd::Floor, Art::DjRoleTable, "On the floor", "Stands on the floor, a table or a stand", p.n > 0 && p.hanging == 0),
        Item::new(Cmd::Hang, Art::DjRoleCeiling, "Hanging", "Hangs upside down from a bar or the ceiling", p.n > 0 && p.hanging == p.n),
        Item::new(Cmd::Turn(false), Art::StageTurn, "Turn left", "Turn it round 45° to the left (seen from above): its beam turns with it", false),
        Item::drawn(Cmd::Turn(true), Picture::Mirror(Art::StageTurn), "Turn right", "Turn it round 45° to the right (seen from above): its beam turns with it", false),
    ];
    if p.heads > 0 {
        items.push(Item::new(
            Cmd::Swap,
            Art::StageSwap,
            "Swap left ↔ right",
            "Does the head turn the other way to what you see here? Press this (saved for the picked moving heads)",
            p.swapped == p.heads,
        ));
    }
    items
}

fn point_items(p: &Picked) -> Vec<Item<Cmd>> {
    let mut items: Vec<Item<Cmd>> = POINTS
        .iter()
        .enumerate()
        .map(|(k, (label, tip, _, round))| {
            let pic = match (k, round) {
                (0, _) => Picture::Art(Art::StagePointUp),
                (1, _) => Picture::Art(Art::StagePointLevel),
                (_, None) => Picture::Art(Art::StagePointDown),
                (_, Some(r)) => wall_picture(*r),
            };
            Item::drawn(Cmd::Point(k), pic, label, tip, false)
        })
        .collect();
    if p.long {
        items.push(Item::new(Cmd::OnSide, Art::StageOnSide, "On its side", "Turn it a quarter round the way it points (a bar standing upright, a laser's fan upright)", false));
    }
    items
}

fn undo_items(e: &Engine, ctx: &egui::Context, p: &Picked) -> Vec<Item<Cmd>> {
    let mut items = undo_redo(ctx, true);
    items.extend([
        Item::new(Cmd::PutBack, Art::StagePutBack, "Put back", "Back to where they were placed by themselves (the picked lights you dragged to a place)", false)
            .unless(p.placed > 0, "Pick a light you dragged to a place: it goes back to where it was placed by itself"),
    ]);
    if e.autodj.playing() && !e.held_heads().is_empty() {
        items.push(Item::new(Cmd::LetGo, Art::RibbonAutoDj, "Let the Auto DJ move them", "Forget where you aimed the heads, so the Auto DJ moves them again", false));
    }
    items
}

/// The big screen's two ways, for the View menu.
fn big_items() -> Vec<Item<Cmd>> {
    vec![
        Item::new(Cmd::BigScreen, Art::BigScreen, "Show on a big screen", BIG_TIP, false),
        Item::new(Cmd::BigBrowser, Art::IfaceVirtual, "Big screen in a web browser", BROWSER_TIP, false),
    ]
}

const BIG_TIP: &str =
    "Full screen for a TV or a wall people can watch: this room filmed from moving angles, the music, the song and what the Auto DJ does. Press Esc to come back.";
const BROWSER_TIP: &str = "The same big screen in this computer's web browser: for a TV with a browser, or a second screen";

/// The big-screen tile: a dark stage (a colour that means something, the same in every theme) with beams sweeping.
const TILE_BG: Color32 = Color32::from_rgb(0x1A, 0x23, 0x36);
const TILE_BEAMS: [Color32; 3] = [Color32::from_rgb(0x3F, 0xD0, 0xF0), Color32::from_rgb(0xFF, 0x3D, 0x8B), Color32::from_rgb(0xFF, 0xC4, 0x3C)];
/// Under this window width the tile is small: the picture and "Big screen".
const WIDE_TILE: f32 = 1000.0;

/// "Show on a big screen", big at the right end of `area` (the ribbon's place): the picture of a TV, its name and the
/// web browser button (not on a small slim one). The command clicked and how wide it is.
fn big_tile(ui: &mut Ui, assets: &mut Assets, area: Rect, slim: bool, small: bool) -> (Option<Cmd>, f32) {
    let white = Color32::WHITE;
    let (title, title_font) = match (slim, small) {
        (_, true) => ("Big screen", bold(if slim { 12.5 } else { 13.0 })),
        (true, false) => ("Show on a big screen", bold(12.5)),
        (false, false) => ("Show on a big screen", bold(15.0)),
    };
    let title_g = ui.painter().layout_no_wrap(title.to_string(), title_font, white);
    let pill_g = ui.painter().layout_no_wrap((if small { "In a browser" } else { "In a web browser" }).to_string(), m::font(11.5), white);
    let pill_w = pill_g.size().x + 32.0;
    let h = area.height();
    let pic_w = if slim { 34.0 } else { 96.0 };
    let w = match (slim, small) {
        (true, true) => 6.0 + pic_w + 6.0 + title_g.size().x + 10.0,
        (true, false) => 6.0 + pic_w + 6.0 + title_g.size().x + 10.0 + pill_w + 5.0,
        (false, true) => title_g.size().x.max(pill_w) + 20.0,
        (false, false) => 8.0 + pic_w + 10.0 + title_g.size().x.max(pill_w) + 14.0,
    };
    let r = Rect::from_min_size(pos2(area.right() - w, area.top()), vec2(w, h));
    let pill = match (slim, small) {
        (true, true) => None,
        (true, false) => Some(Rect::from_min_size(pos2(r.right() - 5.0 - pill_w, r.center().y - 11.0), vec2(pill_w, 22.0))),
        (false, true) => Some(Rect::from_min_size(pos2(r.center().x - pill_w / 2.0, r.bottom() - 5.0 - 19.0), vec2(pill_w, 19.0))),
        (false, false) => Some(Rect::from_min_size(pos2(r.left() + 8.0 + pic_w + 10.0, r.bottom() - 9.0 - 22.0), vec2(pill_w, 22.0))),
    };
    let tile = ui.interact(r, egui::Id::new("stage-big-tile"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(BIG_TIP);
    let browser = pill.map(|pr| ui.interact(pr, egui::Id::new("stage-big-browser"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(BROWSER_TIP));
    let on_pill = browser.as_ref().is_some_and(|b| b.hovered());
    let (hov, down) = (tile.hovered() && !on_pill, tile.is_pointer_button_down_on() && !on_pill);

    let p = ui.painter();
    let radius = if slim { 7.0 } else { 10.0 };
    let glow = TILE_BEAMS[0];
    p.add(egui::Shadow { offset: [0, 2], blur: if hov { 14 } else { 9 }, spread: 0, color: glow.gamma_multiply(if hov { 0.45 } else { 0.28 }) }.as_shape(r, radius));
    let fill = if down {
        TILE_BG.lerp_to_gamma(Color32::BLACK, 0.3)
    } else if hov {
        TILE_BG.lerp_to_gamma(Color32::from_rgb(0x2B, 0x3A, 0x5C), 0.7)
    } else {
        TILE_BG
    };
    p.rect_filled(r, radius, fill);
    // three beams from the top swinging slowly, fading towards the bottom
    let t = ui.input(|i| i.time) as f32;
    let beams = p.with_clip_rect(r.shrink(1.0).intersect(p.clip_rect()));
    for (k, col) in TILE_BEAMS.iter().enumerate() {
        let apex = pos2(r.left() + r.width() * (0.22 + 0.28 * k as f32), r.top() + 1.0);
        let a = (t * 0.7 + k as f32 * 2.1).sin() * 0.55;
        let dir = vec2(a.sin(), a.cos());
        let len = h * 1.3;
        let side = vec2(dir.y, -dir.x) * len * 0.2;
        let end = apex + dir * len;
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(apex, col.gamma_multiply(if hov { 0.4 } else { 0.28 }));
        mesh.colored_vertex(end + side, Color32::TRANSPARENT);
        mesh.colored_vertex(end - side, Color32::TRANSPARENT);
        mesh.add_triangle(0, 1, 2);
        beams.add(mesh);
    }
    p.rect_stroke(r, radius, Stroke::new(1.5_f32, if hov { glow.lerp_to_gamma(white, 0.35) } else { glow }), egui::StrokeKind::Inside);
    // the picture
    let pic_box = if !slim && small {
        Rect::from_min_max(pos2(r.left() + 8.0, r.top() + 4.0), pos2(r.right() - 8.0, r.top() + 44.0))
    } else if slim {
        Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 3.0), vec2(pic_w, h - 6.0))
    } else {
        Rect::from_min_size(pos2(r.left() + 8.0, r.top() + 6.0), vec2(pic_w, h - 12.0))
    };
    let tex = assets.art(ui.ctx(), Art::BigScreen);
    let shown = super::assets::fit_rect(pic_box, &tex);
    // a little bigger under the mouse
    let shown = if hov { shown.expand(shown.width() * 0.03) } else { shown };
    p.image(tex.id(), shown, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), white);
    // the name (and what it is for)
    let text_x = pic_box.right() + if slim { 6.0 } else { 10.0 };
    match (slim, small) {
        (true, _) => p.galley(pos2(text_x, r.center().y - title_g.size().y / 2.0), title_g, white),
        (false, true) => p.galley(pos2(r.center().x - title_g.size().x / 2.0, r.top() + 46.0), title_g, white),
        (false, false) => {
            p.galley(pos2(text_x, r.top() + 10.0), title_g, white);
            p.text(pos2(text_x, r.top() + 33.0), Align2::LEFT_TOP, "For a TV or a wall", m::font(11.5), Color32::from_rgb(0xB8, 0xC6, 0xDD));
        }
    }
    // the web browser: a pill with a little browser window
    if let (Some(pr), Some(b)) = (pill, &browser) {
        let a = if b.is_pointer_button_down_on() { 0.05 } else if b.hovered() { 0.22 } else { 0.1 };
        p.rect(pr, pr.height() / 2.0, white.gamma_multiply(a), Stroke::new(1.0_f32, white.gamma_multiply(0.45)), egui::StrokeKind::Inside);
        let win = Rect::from_center_size(pos2(pr.left() + 15.0, pr.center().y), vec2(12.0, 9.5));
        p.rect_stroke(win, 2.0, Stroke::new(1.2_f32, white), egui::StrokeKind::Inside);
        p.line_segment([pos2(win.left(), win.top() + 3.0), pos2(win.right(), win.top() + 3.0)], Stroke::new(1.2_f32, white));
        p.galley(pos2(pr.left() + 25.0, pr.center().y - pill_g.size().y / 2.0), pill_g, white);
    }
    let cmd = if browser.is_some_and(|b| b.clicked()) {
        Some(Cmd::BigBrowser)
    } else if tile.clicked() {
        Some(Cmd::BigScreen)
    } else {
        None
    };
    (cmd, w)
}

/// The ribbon's groups of ready-made things to add (`PropKind::group`), each with its line in the Room menu.
const ADD_GROUPS: [(&str, &str); 7] = [
    ("Add to the room", "Add to the room"),
    ("Home", "Add home things"),
    ("Kitchen", "Add kitchen things"),
    ("Club & bar", "Add club and bar things"),
    ("Speakers", "Add speakers"),
    ("Plants", "Add plants"),
    ("Air con", "Add air conditioning"),
];

/// The ready-made things to add (`presets()`) in ribbon group `group`.
fn add_items(group: &str) -> Vec<Item<Cmd>> {
    mothdmx_core::props::presets()
        .iter()
        .enumerate()
        .filter(|(_, (name, _, q))| mothdmx_core::props::group_of(name, q) == group)
        .map(|(i, (name, tip, q))| Item::drawn(Cmd::Add(i), Picture::Draw(props::picture(q)), name, tip, false))
        .collect()
}

/// The order the 3D stage's ribbon folds in when the window is narrow: the views first (the room turns by dragging
/// anyway), then what this mode can do from the right, last what to do.
fn folding(n: usize) -> Folding {
    let context = (2..n).rev();
    Folding {
        steps: [(1, ribbon::Fold::Small), (1, ribbon::Fold::Shut)].into_iter().chain(context.clone().map(|g| (g, ribbon::Fold::Shut))).chain([(0, ribbon::Fold::Small)]).collect(),
        hide: context.chain([1]).collect(),
        keep: 0,
    }
}

/// The menu row: Room, Lights and View, like the main window's; what is picked on the right.
/// The menu row: the command picked, and whether one of its menus is open.
fn menu_row(ui: &mut Ui, e: &mut Engine, assets: &mut Assets, win: &StageWin, maxed: bool) -> (Option<Cmd>, bool) {
    let ctx = ui.ctx().clone();
    let mut cmd = None;
    let mut open = false;
    let slim = ribbon::is_slim(&ctx, RIBBON);
    ui.horizontal_centered(|ui| {
        ribbon::menu_titles(ui);
        open |= ui.menu_button("Room", |ui| {
            ribbon::menu_style(ui);
            ribbon::note(ui, "How big your room is");
            ui.horizontal(|ui| {
                // ordinary fields, not the menu's roomy rows
                *ui.style_mut() = (*ui.ctx().style()).clone();
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add_space(34.0);
                room_size(ui, e);
                ui.add_space(10.0);
            });
            ui.separator();
            let shape = Item::new(Cmd::Mode(Mode::Shape), Art::StageShape, "Room shape", MODES[2].2, win.mode == Mode::Shape);
            let raise = Item::new(Cmd::AddRaised, Art::StageRaise, "Add a raised part of the ceiling", "A roof lantern, a loft, an extension", false);
            let objects = Item::new(Cmd::Mode(Mode::Objects), Art::StageObjects, "Room objects", MODES[3].2, win.mode == Mode::Objects);
            ribbon::menu_rows(ui, assets, &[shape, raise, objects], &mut cmd);
            for (group, line) in ADD_GROUPS {
                ui.menu_button(line, |ui| {
                    ribbon::menu_style(ui);
                    ribbon::menu_rows(ui, assets, &add_items(group), &mut cmd);
                });
            }
            ui.separator();
            ribbon::menu_rows(ui, assets, &undo_redo(&ctx, false), &mut cmd);
        })
        .inner
        .is_some();
        open |= ui.menu_button("Lights", |ui| {
            ribbon::menu_style(ui);
            let p = picked_lights(e);
            let modes: Vec<Item<Cmd>> = MODES[..2].iter().map(|(m, label, tip, art)| Item::new(Cmd::Mode(*m), *art, label, tip, win.mode == *m)).collect();
            ribbon::menu_rows(ui, assets, &modes, &mut cmd);
            ui.separator();
            ribbon::menu_rows(ui, assets, &pick_items(e, &p), &mut cmd);
            ui.separator();
            if p.n == 0 {
                ribbon::note(ui, "Pick lights to say how they are mounted");
            } else {
                ribbon::menu_rows(ui, assets, &mount_items(&p), &mut cmd);
                if p.fixed > 0 {
                    ui.menu_button("Point them", |ui| {
                        ribbon::menu_style(ui);
                        ribbon::menu_rows(ui, assets, &point_items(&p), &mut cmd);
                    });
                }
            }
            ui.separator();
            ribbon::menu_rows(ui, assets, &undo_items(e, &ctx, &p), &mut cmd);
        })
        .inner
        .is_some();
        open |= ui.menu_button("View", |ui| {
            ribbon::menu_style(ui);
            let views: Vec<Item<Cmd>> = VIEWS.iter().enumerate().map(|(i, (label, tip, art, cam))| Item::new(Cmd::View(i), *art, label, tip, win.cam == *cam)).collect();
            ribbon::menu_rows(ui, assets, &views, &mut cmd);
            ui.separator();
            for (z, text) in [(1, "Closer"), (-1, "Further away"), (0, "The whole room")] {
                if ribbon::item(ui, text).clicked() {
                    cmd = Some(Cmd::Zoom(z));
                }
            }
            ribbon::note(ui, "In the room: right-drag to turn, Shift + right-drag to slide, scroll to zoom; or the buttons in its corner, or the arrow keys");
            ui.separator();
            if ribbon::check(ui, slim, "Slim ribbon").on_hover_text("One line of small buttons, more room for the stage").clicked() {
                cmd = Some(Cmd::Slim);
            }
            if ribbon::check(ui, maxed, "Fill MothDMX's window").clicked() {
                cmd = Some(Cmd::Maximise);
            }
            ui.separator();
            ribbon::menu_rows(ui, assets, &big_items(), &mut cmd);
        })
        .inner
        .is_some();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            let n = e.selected.len();
            let st = &e.show.stage;
            let text = format!(
                "{} × {} m room  ·  {} light{}{}",
                fmt_m(st.width),
                fmt_m(st.depth),
                e.show.patch.len(),
                if e.show.patch.len() == 1 { "" } else { "s" },
                if n > 0 { format!(", {n} picked") } else { String::new() }
            );
            ui.label(egui::RichText::new(text).size(12.0).color(muted()));
        });
    });
    (cmd, open)
}

/// A length for reading: "6", "2.5".
fn fmt_m(v: f32) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// The room's size: wide, deep and high (raised parts that reach a wall and lights on the ceiling follow it).
fn room_size(ui: &mut Ui, e: &mut Engine) {
    let old = e.show.stage.clone();
    let room = &mut e.show.stage;
    let mut changed = false;
    for (name, v, tip) in [
        ("wide", &mut room.width, "From the left wall to the right wall"),
        ("deep", &mut room.depth, "From the back wall to the front wall"),
        ("high", &mut room.height, "From the floor to the ceiling"),
    ] {
        changed |= ui.add(egui::DragValue::new(v).range(1.0..=60.0).speed(0.05).max_decimals(1).suffix(" m")).on_hover_text(tip).changed();
        ui.label(egui::RichText::new(name).font(m::font(12.0)).color(muted()));
    }
    if changed {
        keep_on_walls(room, &old);
        follow_ceiling(e, &old);
    }
}

/// Do what the ribbon or a menu asked; a note for the toast (what was undone).
fn run(cmd: Cmd, ctx: &egui::Context, e: &mut Engine, win: &mut StageWin) -> Option<String> {
    let room = e.show.stage.clone();
    match cmd {
        Cmd::Mode(mode) => {
            win.mode = mode;
            // shaping the ceiling: look down on it a little more, so its dots don't sit on top of each other
            if matches!(mode, Mode::Shape | Mode::Objects) {
                win.cam.pitch = win.cam.pitch.max(0.8);
            }
        }
        Cmd::View(i) => win.cam = VIEWS[i].3,
        Cmd::Floor => set_mounts(e, |m, b| hang(m, b, false, &room)),
        Cmd::Hang => set_mounts(e, |m, b| hang(m, b, true, &room)),
        Cmd::Turn(right) => set_mounts(e, |m, b| turn(m, b, if right { 45.0 } else { -45.0 })),
        Cmd::Swap => {
            let p = picked_lights(e);
            let on = p.swapped < p.heads;
            set_mounts(e, |m, b| {
                if b.moves() {
                    m.mirror = on;
                }
            });
        }
        Cmd::Point(k) => {
            let (_, _, up, round) = POINTS[k];
            set_mounts(e, |m, b| {
                if !b.moves() {
                    let round = round.unwrap_or_else(|| heading_of(fixed_aim(b, m)).0);
                    m.aim = Some(direction_of(round, up));
                }
            });
        }
        Cmd::OnSide => set_mounts(e, |m, b| {
            if !b.moves() {
                m.roll = wrap180(m.roll + 90.0);
            }
        }),
        Cmd::Undo => return undo_note(ctx, e, true),
        Cmd::Redo => return undo_note(ctx, e, false),
        Cmd::PutBack => {
            let sel = e.selected.clone();
            for f in e.show.patch.iter_mut().filter(|f| sel.contains(&f.id)) {
                f.mount.pos = None;
            }
        }
        Cmd::LetGo => {
            let held = e.held_heads();
            e.release_aim(&held);
        }
        Cmd::PickAll => e.selected = e.show.patch.iter().map(|f| f.id).collect(),
        Cmd::PickNone => {
            e.selected.clear();
            props::pick(ctx, None);
        }
        Cmd::AddRaised => {
            let (w, d, h) = (room.width / 2.0, room.depth / 2.0, room.height);
            e.show.stage.raised.push(Raised { left: -w, right: w, back: 0.0, front: d, height: h + 1.0, roof: None });
            follow_ceiling(e, &room);
            win.mode = Mode::Shape;
        }
        Cmd::Add(i) => {
            props::add_preset(ctx, e, i);
            win.mode = Mode::Objects;
        }
        Cmd::CopyThing => props::copy_picked(ctx, e),
        Cmd::RemoveThing => props::remove_picked(ctx, e),
        Cmd::Zoom(0) => nav::whole_room(&mut win.cam),
        Cmd::Zoom(z) => nav::zoom(&mut win.cam, if z > 0 { 0.8 } else { 1.25 }),
        Cmd::Slim => ribbon::set_slim(ctx, RIBBON, !ribbon::is_slim(ctx, RIBBON)),
        // the window's own state, the whole app's big screen: done by `show_window`
        Cmd::Maximise | Cmd::BigScreen | Cmd::BigBrowser => {}
    }
    None
}

/// The "3D stage" window: a menu row and a ribbon like the main window's, rows for what is picked, and the stage.
pub fn show_window(app: &mut App, ctx: &egui::Context) {
    if std::mem::take(&mut app.stage.forget_undo) {
        undo::forget(ctx);
    }
    if !app.w.stage.open {
        return;
    }
    let mut st = app.w.stage;
    let mut note = None;
    let mut e = app.rt.engine.lock().unwrap();
    let (s, win, assets) = (&mut app.st, &mut app.stage, &mut app.assets);
    if !win.separated {
        separate(&mut e);
        win.separated = true;
    }
    let maxed = st.maxed;
    let mut toggle_max = false;
    let mut big = None;
    w::tool_window_resizable(ctx, "stage", "3D stage", &mut st, vec2(1100.0, 680.0), vec2(600.0, 440.0), Vec2::ZERO, |_| {}, |ui| {
        escape(ui, &mut e);
        let area = ui.max_rect();
        let slim = ribbon::is_slim(ui.ctx(), RIBBON);
        // the menu row and the ribbon on grey, like the top of the main window
        let head = Rect::from_min_size(area.min, vec2(area.width(), MENU_H + ribbon::card_h(slim) + 8.0));
        ui.painter().rect_filled(head, 0.0, ribbon::head_bg());
        ui.painter().line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1.0_f32, card_border()));
        let cmd = {
            let row = Rect::from_min_size(head.min + vec2(6.0, 0.0), vec2(head.width() - 12.0, MENU_H));
            let mut mui = ui.new_child(UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
            menu_row(&mut mui, &mut e, assets, win, maxed)
        };
        let menus = cmd.1;
        let mut cmd = cmd.0;
        let gs = groups(&e, ui.ctx(), win);
        let card = Rect::from_min_max(pos2(head.left() + 6.0, head.top() + MENU_H), pos2(head.right() - 6.0, head.bottom() - 8.0));
        // the big screen, big at the right end; the ribbon folds into what is left
        let (tile, tile_w) = big_tile(ui, assets, card, slim, head.width() < WIDE_TILE);
        cmd = cmd.or(tile);
        let card = Rect::from_min_max(card.min, pos2(card.right() - tile_w - 8.0, card.bottom()));
        let mut rui = ui.new_child(UiBuilder::new().max_rect(card).layout(egui::Layout::top_down(egui::Align::Min)));
        if let Some(c) = ribbon::card(&mut rui, assets, RIBBON, &gs, &folding(gs.len())) {
            cmd = Some(c);
        }
        if let Some(c) = cmd {
            if c == Cmd::Maximise {
                toggle_max = true;
            }
            if matches!(c, Cmd::BigScreen | Cmd::BigBrowser) {
                big = Some(c);
            }
            note = run(c, ui.ctx(), &mut e, win).or(note.take());
        }
        note = undo_keys(ui, &mut e).or(note.take());
        note = delete_key(ui, &mut e).or(note.take());
        let rest = Rect::from_min_max(pos2(area.left(), head.bottom()), area.max).shrink(10.0);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(rest));
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        match win.mode {
            Mode::Shape => shape_rows(&mut ui, &mut e),
            Mode::Objects => props::rows(&mut ui, &mut e, assets),
            _ => light_rows(&mut ui, &mut e, assets),
        }
        held_notice(&mut ui, &mut e);
        let size = ui.available_size();
        view(&mut ui, size, &mut e, s, assets, &mut win.cam, win.mode, None);
        note_esc_busy(ui.ctx(), menus);
        // a change that has settled can be undone
        let busy = ui.input(|i| i.pointer.any_down()) || ui.ctx().wants_keyboard_input();
        undo::watch(ui.ctx(), &e, busy);
    });
    if toggle_max {
        w::set_maxed(ctx, "stage", &mut st, !maxed);
    }
    app.w.stage = st;
    drop(e);
    if let Some(n) = note {
        app.status = n;
    }
    match big {
        Some(Cmd::BigScreen) => app.big.open(),
        Some(_) => super::bigscreen::open_in_browser(app, ctx),
        None => {}
    }
}

/// Ctrl+Z undoes the last thing done in the 3D stage, Ctrl+Y (or Ctrl+Shift+Z) does it again: while the window is in
/// front or under the mouse, and not while typing in a field (that undoes the typing). What it did, for the toast.
fn undo_keys(ui: &Ui, e: &mut Engine) -> Option<String> {
    let ctx = ui.ctx();
    if ctx.wants_keyboard_input() || !in_front(ui) {
        return None;
    }
    // (consume_key doesn't mind Shift)
    let shift = ctx.input(|i| i.modifiers.shift);
    let (z, y) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z), i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)));
    if z || y {
        undo_note(ctx, e, z && !shift)
    } else {
        None
    }
}

/// Delete (or Backspace) takes the picked room object out of the room: while the window is in front or under the mouse,
/// not while typing in a field or with a menu or question open. What it did, for the toast.
fn delete_key(ui: &Ui, e: &mut Engine) -> Option<String> {
    let ctx = ui.ctx();
    if ctx.wants_keyboard_input() || !in_front(ui) || ctx.memory(|m| m.any_popup_open() || m.top_modal_layer().is_some()) {
        return None;
    }
    let i = props::picked(ctx, &e.show.stage)?;
    let key = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete) || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace));
    if !key {
        return None;
    }
    let name = e.show.stage.props[i].title().to_string();
    props::remove_picked(ctx, e);
    Some(format!("Removed {name}  ·  Ctrl+Z puts it back"))
}

/// Undo (`back`) or redo the last thing done in the 3D stage; what the toast says.
fn undo_note(ctx: &egui::Context, e: &mut Engine, back: bool) -> Option<String> {
    if back {
        undo::undo(ctx, e).map(|w| format!("Undone: {w}  ·  Ctrl+Y does it again"))
    } else {
        undo::redo(ctx, e).map(|w| format!("Done again: {w}"))
    }
}

/// The 3D stage's window is in front, or under the mouse.
fn in_front(ui: &Ui) -> bool {
    let ctx = ui.ctx();
    let ours = ui.layer_id();
    ctx.top_layer_id() == Some(ours) || ctx.pointer_hover_pos().and_then(|p| ctx.layer_id_at(p)) == Some(ours)
}

/// Height of the 3D stage's menu row.
const MENU_H: f32 = 30.0;

fn esc_busy_id() -> egui::Id {
    egui::Id::new("stage-esc-busy")
}

/// At the end of the frame: whether the next Esc goes to something else (a field being typed in, a menu, the right-click
/// menu, a question) instead of letting go of the picked things.
fn note_esc_busy(ctx: &egui::Context, menus: bool) {
    let busy = menus || ctx.is_context_menu_open() || ctx.memory(|m| m.focused().is_some() || m.any_popup_open() || m.top_modal_layer().is_some());
    ctx.data_mut(|d| d.insert_temp(esc_busy_id(), busy));
}

/// Esc in the 3D stage lets go of everything picked: the lights and the room object. Not when it closes a menu, the
/// right-click menu or a question, or leaves a field (what was open at the end of the last frame: egui has closed it
/// by now), and only while the window is in front or under the mouse.
fn escape(ui: &Ui, e: &mut Engine) {
    let ctx = ui.ctx();
    if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) || ctx.data(|d| d.get_temp::<bool>(esc_busy_id())).unwrap_or(false) {
        return;
    }
    if in_front(ui) {
        e.selected.clear();
        props::pick(ctx, None);
    }
}

/// Three fields for where something is, measured the way you would in the room: from the left wall, from the back wall
/// and `up` (how high, `up_tip` says how). `pos` is in the room's axes (from the middle of the floor); it changes in
/// place.
pub(super) fn place_fields(ui: &mut Ui, st: &Stage, pos: &mut Vec3, up: &str, up_tip: &str) -> [egui::Response; 3] {
    let small = |ui: &mut Ui, t: &str| {
        ui.label(egui::RichText::new(t).font(m::font(12.0)).color(muted()));
    };
    let (hw, hd) = (st.width / 2.0, st.depth / 2.0);
    let (mut x, mut y, mut z) = (pos[0] + hw, pos[1] + hd, pos[2]);
    let field = |ui: &mut Ui, v: &mut f32, tip: &str| ui.add(egui::DragValue::new(v).speed(0.02).max_decimals(2).suffix(" m")).on_hover_text(tip);
    let rx = field(ui, &mut x, "How far it is from the left wall (facing the front of the room)");
    small(ui, "from the left wall,");
    let ry = field(ui, &mut y, "How far it is from the back wall");
    small(ui, "from the back wall,");
    let rz = field(ui, &mut z, up_tip);
    small(ui, up);
    if rx.changed() {
        pos[0] = x - hw;
    }
    if ry.changed() {
        pos[1] = y - hd;
    }
    if rz.changed() {
        pos[2] = z;
    }
    [rx, ry, rz]
}

/// Under the ribbon in "Aim lights" and "Place lights": what to do when nothing is picked; where the one picked light
/// is (and how far it is turned, or which way it points); how many are picked.
fn light_rows(ui: &mut Ui, e: &mut Engine, assets: &mut Assets) {
    let small = |ui: &mut Ui, t: &str| {
        ui.label(egui::RichText::new(t).font(m::font(12.0)).color(muted()));
    };
    let sel: Vec<u32> = e.selected.iter().copied().collect();
    let [id] = sel[..] else {
        ui.horizontal_wrapped(|ui| {
            if sel.is_empty() {
                small(ui, "Click a light in the room (or pick lights on the left) to aim it, move it to where it really is, or say how it is mounted.");
            } else {
                ui.label(egui::RichText::new(format!("{} lights picked", sel.len())).font(bold(12.5)).color(ink()));
                small(ui, "· the ribbon above says how they hang and turns them all at once. Click one light to see where it is.");
            }
        });
        return;
    };
    let all = lights(e);
    let Some(l) = all.iter().find(|l| l.id == id) else { return };
    let st = e.show.stage.clone();
    ui.horizontal_wrapped(|ui| {
        let tex = assets.art(ui.ctx(), if l.body.moves() { Art::MovingHead } else { Art::LedPar });
        ui.add(egui::Image::new(&tex).fit_to_exact_size(vec2(20.0, 20.0)));
        ui.label(egui::RichText::new(&l.label).font(bold(12.5)).color(ink()));
        small(ui, if l.mount.hanging { "hangs" } else { "stands" });
        let mut pos = l.pos;
        let fields = place_fields(ui, &st, &mut pos, "off the floor", "How high it is: 0 = on the floor");
        if fields.iter().any(|r| r.changed()) {
            // across the room a light hanging from the ceiling stays on it
            if fields[0].changed() || fields[1].changed() {
                pos[2] = slide_height(&st, l.pos, l.mount.hanging, pos[0], pos[1]);
            }
            pin_all(e);
            place_light(e, id, pos);
        }
        ui.add_space(8.0);
        let Some(f) = e.show.patch.iter().find(|f| f.id == id) else { return };
        let (body, mount) = (e.show.def_of(f).body(), f.mount);
        if body.moves() {
            small(ui, "· turned");
            let mut t = mount.turned();
            let r = ui.add(egui::DragValue::new(&mut t).range(-180.0..=180.0).speed(1.0).max_decimals(0).suffix("°"));
            if r.on_hover_text("How far it is turned round (0 = its front, the side with the display, faces the front of the room)").changed() {
                set_mounts(e, |m, _| m.set_turned(t));
            }
        } else {
            let (mut round, mut up) = heading_of(fixed_aim(body, &mount));
            small(ui, "· points");
            let r1 = ui.add(egui::DragValue::new(&mut round).range(-180.0..=180.0).speed(1.0).max_decimals(0).suffix("°"));
            let r1 = r1.on_hover_text("Round from the front of the room: 90° = right, -90° = left, 180° = back");
            small(ui, "round,");
            let r2 = ui.add(egui::DragValue::new(&mut up).range(-90.0..=90.0).speed(1.0).max_decimals(0).suffix("°"));
            let r2 = r2.on_hover_text("Up from level: 90° = straight up, -90° = straight down");
            small(ui, "up");
            if r1.changed() || r2.changed() {
                set_mounts(e, |m, _| m.aim = Some(direction_of(round, up)));
            }
        }
    });
}

/// Raised parts that reached a wall still reach it when the room is made wider or deeper.
fn keep_on_walls(st: &mut Stage, old: &Stage) {
    let (ow, od, w, d) = (old.width / 2.0, old.depth / 2.0, st.width / 2.0, st.depth / 2.0);
    for r in st.raised.iter_mut() {
        let near = |v: f32, wall: f32| (v - wall).abs() < 1e-3;
        if near(r.left, -ow) {
            r.left = -w;
        }
        if near(r.right, ow) {
            r.right = w;
        }
        if near(r.back, -od) {
            r.back = -d;
        }
        if near(r.front, od) {
            r.front = d;
        }
    }
}

/// "Room shape": the raised parts of the ceiling, each with where it is and how high, and a button to add one.
fn shape_rows(ui: &mut Ui, e: &mut Engine) {
    let small = |ui: &mut Ui, t: &str| {
        ui.label(egui::RichText::new(t).font(m::font(12.0)).color(muted()));
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("Your room is").font(bold(12.5)).color(ink()));
        room_size(ui, e);
    });
    let old = e.show.stage.clone();
    let (w, d) = (old.width / 2.0, old.depth / 2.0);
    if old.raised.is_empty() {
        ui.horizontal_wrapped(|ui| {
            small(ui, "Part of the ceiling higher than the rest? A roof lantern with skylights, a loft, an extension with a sloping roof: \"Add a raised part\" above, drag its dots in the room to fit, then pick its roof. Lights hung up in it go up with it, and can't shine past the step down.");
        });
    }
    let mut remove = None;
    for (i, r) in old.parts().iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(format!("Raised part {}:", i + 1)).font(bold(12.0)).color(ink()));
            // in metres from the back and the left wall, the way you'd measure it
            let mut v = [r.back + d, r.front + d, r.left + w, r.right + w, r.height];
            let mut changed = false;
            let mut field = |ui: &mut Ui, x: &mut f32, max: f32, tip: &str| {
                changed |= ui.add(egui::DragValue::new(x).range(0.0..=max).speed(0.05).max_decimals(2).suffix(" m")).on_hover_text(tip).changed();
            };
            small(ui, "from");
            field(ui, &mut v[0], 2.0 * d, "Where it starts, from the back wall");
            small(ui, "to");
            field(ui, &mut v[1], 2.0 * d, "Where it ends, from the back wall");
            small(ui, "from the back wall,");
            field(ui, &mut v[2], 2.0 * w, "Where it starts, from the left wall");
            small(ui, "to");
            field(ui, &mut v[3], 2.0 * w, "Where it ends, from the left wall");
            small(ui, "from the left wall, ceiling");
            field(ui, &mut v[4], 30.0, "How high its ceiling is above the floor");
            small(ui, "high");
            if changed {
                e.show.stage.raised[i] = old.fit(&Raised { back: v[0] - d, front: v[1] - d, left: v[2] - w, right: v[3] - w, height: v[4], ..*r });
                follow_ceiling(e, &old);
            }
            if m::pill(ui, "Remove", false).on_hover_text("The ceiling is the same height here as the rest").clicked() {
                remove = Some(i);
            }
        });
        if let Some(roof) = roof_row(ui, r, &old) {
            e.show.stage.raised[i] = old.fit(&Raised { roof, ..*r });
            follow_ceiling(e, &old);
        }
    }
    if let Some(i) = remove {
        e.show.stage.raised.remove(i);
        follow_ceiling(e, &old);
    }
}

/// The roof of raised part `r` in room `st`: flat, sloping one way (up at the step, down to the other side:
/// an extension, a lean-to) or peaked, and how low its edges come down. Returns the new roof when it is changed.
fn roof_row(ui: &mut Ui, r: &Raised, st: &Stage) -> Option<Option<Roof>> {
    let h = st.height;
    let small = |ui: &mut Ui, t: &str| {
        ui.label(egui::RichText::new(t).font(m::font(12.0)).color(muted()));
    };
    let field = |ui: &mut Ui, x: &mut f32, lo: f32, hi: f32, tip: &str| {
        ui.add(egui::DragValue::new(x).range(lo..=hi).speed(0.05).max_decimals(2).suffix(" m")).on_hover_text(tip).changed()
    };
    let one_way = r.roof.is_some_and(|f| f.ridge <= 0.001 || f.ridge >= 0.999);
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        ui.add_space(14.0);
        small(ui, "Roof:");
        if m::pill(ui, "Flat", r.roof.is_none()).on_hover_text("The same height all over").clicked() && r.roof.is_some() {
            out = Some(None);
        }
        if m::pill(ui, "Slopes one way", one_way).on_hover_text("Up at the step, then sloping down to the other side, like the roof of an extension").clicked() && !one_way {
            out = Some(Some(Roof { across: false, ridge: 0.0, low: [r.height, h] }));
        }
        let peaked = r.roof.is_some() && !one_way;
        if m::pill(ui, "Peaked", peaked).on_hover_text("Up to a ridge, then down again on the other side").clicked() && !peaked {
            out = Some(Some(Roof { across: false, ridge: 0.5, low: [h, h] }));
        }
        let Some(f) = r.roof else { return };
        ui.add_space(8.0);
        if one_way {
            // which way it slopes down, and how low it gets
            small(ui, "down to the");
            let to_start = f.ridge >= 0.999;
            for (name, across, start) in [("front", false, false), ("back", false, true), ("left", true, true), ("right", true, false)] {
                if m::pill(ui, name, f.across == across && to_start == start).on_hover_text(format!("The low side is towards the {name} of the room")).clicked() {
                    let low = if to_start { f.low[0] } else { f.low[1] };
                    out = Some(Some(Roof { across, ridge: if start { 1.0 } else { 0.0 }, low: if start { [low, r.height] } else { [r.height, low] } }));
                }
            }
            let k = if to_start { 0 } else { 1 };
            let mut low = f.low[k];
            small(ui, "· low edge");
            if field(ui, &mut low, h, r.height, "How high the roof is at its low side (the room's ceiling height: it slopes right down to the ceiling)") {
                let mut g = f;
                g.low[k] = low;
                out = Some(Some(g));
            }
            small(ui, "high");
        } else {
            small(ui, "ridge");
            for (name, across) in [("left to right", false), ("back to front", true)] {
                if m::pill(ui, name, f.across == across).on_hover_text(format!("The top of the roof runs {name}")).clicked() && f.across != across {
                    out = Some(Some(Roof { across, ..f }));
                }
            }
            // where the ridge is, in metres from the back (left) wall, and how low the sides come down
            let ([u0, u1], wall, half) = if f.across { ([r.left, r.right], "from the left wall", st.width / 2.0) } else { ([r.back, r.front], "from the back wall", st.depth / 2.0) };
            let mut at = u0 + (u1 - u0) * f.ridge + half;
            small(ui, "at");
            if field(ui, &mut at, u0 + half, u1 + half, "Where the ridge (the top of the roof) is") {
                // kept off the edges: there it would be a roof sloping one way
                out = Some(Some(Roof { ridge: ((at - half - u0) / (u1 - u0)).clamp(0.02, 0.98), ..f }));
            }
            small(ui, wall);
            let mut low = f.low[0];
            small(ui, "· edges");
            if field(ui, &mut low, h, r.height, "How high the roof is at both low sides") {
                out = Some(Some(Roof { low: [low, low], ..f }));
            }
            small(ui, "high");
        }
    });
    out
}

/// While the Auto DJ plays: the moving heads the user's own pan / tilt values hold where they were aimed (it can't
/// move them), and a button to let them go.
pub(super) fn held_notice(ui: &mut Ui, e: &mut Engine) {
    if !e.autodj.playing() {
        return;
    }
    let held = e.held_heads();
    if held.is_empty() {
        return;
    }
    let names: Vec<String> = held.iter().filter_map(|id| e.show.fixture(*id)).map(|f| f.label.clone()).collect();
    let text = match &names[..] {
        [one] => format!("{one} stays where you aimed it, so the Auto DJ can't move it."),
        many => format!("{} moving heads stay where you aimed them, so the Auto DJ can't move them.", many.len()),
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(text).font(bold(12.5)).color(ink())).on_hover_text(names.join(", "));
        let go = if held.len() == 1 { "Let it go" } else { "Let them go" };
        if m::pill(ui, go, true).on_hover_text("Forget where you pointed them: the Auto DJ moves them again (colours and the rest you set stay)").clicked() {
            e.release_aim(&held);
        }
    });
}

// ----------------------------------------------------------------- how lights are mounted

/// Which way `d` points: degrees round from the front (clockwise seen from above) and degrees up from level.
fn heading_of(d: Vec3) -> (f32, f32) {
    let round = if d[0].hypot(d[1]) < 1e-4 { 0.0 } else { d[0].atan2(d[1]).to_degrees() };
    (round, d[2].clamp(-1.0, 1.0).asin().to_degrees())
}

/// The direction `round` degrees from the front (clockwise seen from above) and `up` degrees up from level.
fn direction_of(round: f32, up: f32) -> Vec3 {
    let (h, e) = (round.to_radians(), up.to_radians());
    [e.cos() * h.sin(), e.cos() * h.cos(), e.sin()]
}

/// Where a light that can't move points now.
fn fixed_aim(body: Body, m: &Mount) -> Vec3 {
    m.aim.map(norm).unwrap_or(models::default_aim(body, m))
}

/// Change how each selected light is mounted: `f(mount, body)`. Saved with the location (the rig saves itself).
fn set_mounts(e: &mut Engine, f: impl Fn(&mut Mount, Body)) {
    let sel = e.selected.clone();
    let bodies: Vec<Body> = e.show.patch.iter().map(|p| e.show.def_of(p).body()).collect();
    for (p, body) in e.show.patch.iter_mut().zip(bodies) {
        if sel.contains(&p.id) {
            f(&mut p.mount, body);
        }
    }
}

/// Stand the light on the floor or hang it: a light placed on the floor goes up to the ceiling (and back), a light that
/// can't move keeps pointing the same way round the room, turned over (up becomes down).
fn hang(m: &mut Mount, body: Body, on: bool, st: &Stage) {
    if m.hanging == on {
        return;
    }
    m.hanging = on;
    if let Some(p) = m.pos.as_mut() {
        let height = st.ceiling_at(p[0], p[1]);
        if on && p[2] < 0.4 {
            p[2] = height - 0.15;
        } else if !on && p[2] > height - 0.4 {
            p[2] = st.floor_at(p[0], p[1], None);
        }
    }
    if !body.moves() {
        if let Some(a) = m.aim.as_mut() {
            a[2] = -a[2];
        }
    }
}

/// Turn the light round by `deg` clockwise seen from above (its beam turns with it).
fn turn(m: &mut Mount, body: Body, deg: f32) {
    if body.moves() {
        m.turn(deg);
        return;
    }
    let d = fixed_aim(body, m);
    let (s, c) = deg.to_radians().sin_cos();
    // pointing straight up or down, it turns round its beam
    if d[2].abs() >= 0.98 {
        m.roll = wrap180(m.roll - deg * d[2].signum());
    }
    m.aim = Some([d[0] * c + d[1] * s, -d[0] * s + d[1] * c, d[2]]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::{ChannelDef, ChannelRole as R, FixtureDef};
    use mothdmx_core::room::{dist, MIN_GAP};
    use mothdmx_core::view3d::laser_colours as colours_of;

    fn laser_colours(model: &str) -> Vec<Color32> {
        colours_of(model).into_iter().map(|c| Color32::from_rgb(c[0], c[1], c[2])).collect()
    }
    use mothdmx_core::show::Show;

    pub(super) fn engine() -> (Engine, u32, u32) {
        let ch = |n: &str, r| ChannelDef { name: n.into(), role: r, ..Default::default() };
        let head = FixtureDef {
            model: "Head".into(),
            channels: vec![ch("Pan", R::Pan), ch("Pan fine", R::PanFine), ch("Tilt", R::Tilt), ch("Tilt fine", R::TiltFine), ch("Dimmer", R::Intensity)],
            intensity_range: (0, 255),
            ..Default::default()
        };
        let mut show = Show::default();
        let h = show.add_def(head);
        let p = show.add_def(FixtureDef::generic_rgb());
        let a = show.patch_fixtures(h, 1, 0, Some(1))[0];
        let b = show.patch_fixtures(p, 1, 0, Some(20))[0];
        (Engine::new(show), a, b)
    }

    #[test]
    fn aiming_in_the_room_points_the_beam_at_the_spot() {
        let (mut e, head, par) = engine();
        // the head hangs in the middle of the ceiling, its front set; the PAR stands in a corner
        for f in e.show.patch.iter_mut() {
            if f.id == head {
                f.mount = Mount { hanging: true, front: Some(40.0), pos: Some([0.0, 0.0, 2.6]), ..Mount::default() };
            } else {
                f.mount.pos = Some([2.5, 2.0, 0.0]);
            }
        }
        e.selected = [head, par].into_iter().collect();
        let target = [1.5, -2.0, 0.0];
        aim_at(&mut e, &WindowStates::default(), target);
        let ls = lights(&e);
        for l in &ls {
            let want = norm(sub(target, l.head));
            assert!(beam::angle_between(l.dir, want) < 1.0, "{} {:?} {:?}", l.label, l.dir, want);
        }
        // the PAR remembers where it points
        assert!(e.show.fixture(par).unwrap().mount.aim.is_some());
        // and the beam lands on the floor at the target
        let h = ls.iter().find(|l| l.id == head).unwrap();
        let hit = e.show.stage.exit(h.head, h.dir).unwrap();
        assert!(hit[2].abs() < 1e-3 && (hit[0] - 1.5).abs() < 0.05 && (hit[1] + 2.0).abs() < 0.05, "{hit:?}");
    }

    /// A head sent from one side to the other swings over at motor speed: the beam the stage draws is on its way
    /// after a moment, and arrives about a second later.
    /// The ribbon and the menus change the picked lights: walls point a PAR level at them, level keeps the way it
    /// faces, "Put back" lets go of dragged places, Swap only touches the heads, and the camera views are the presets.
    #[test]
    fn ribbon_commands_change_the_picked_lights() {
        let (mut e, head, par) = engine();
        let ctx = egui::Context::default();
        let mut win = StageWin::default();
        for f in e.show.patch.iter_mut() {
            f.mount.pos = Some([1.0, 1.0, 0.0]);
        }
        e.selected = [par].into_iter().collect();
        run(Cmd::Point(5), &ctx, &mut e, &mut win);
        let aim = e.show.fixture(par).unwrap().mount.aim.unwrap();
        assert!(beam::angle_between(aim, [1.0, 0.0, 0.0]) < 0.5, "at the right wall: {aim:?}");
        run(Cmd::Point(2), &ctx, &mut e, &mut win);
        let aim = e.show.fixture(par).unwrap().mount.aim.unwrap();
        assert!(aim[2] < -0.999, "straight down: {aim:?}");
        run(Cmd::Point(4), &ctx, &mut e, &mut win);
        run(Cmd::Point(1), &ctx, &mut e, &mut win);
        let aim = e.show.fixture(par).unwrap().mount.aim.unwrap();
        assert!(beam::angle_between(aim, [-1.0, 0.0, 0.0]) < 0.5, "level keeps facing the left wall: {aim:?}");
        run(Cmd::PutBack, &ctx, &mut e, &mut win);
        assert!(e.show.fixture(par).unwrap().mount.pos.is_none());
        assert!(e.show.fixture(head).unwrap().mount.pos.is_some(), "only the picked light goes back");
        e.selected = [head, par].into_iter().collect();
        run(Cmd::Swap, &ctx, &mut e, &mut win);
        assert!(e.show.fixture(head).unwrap().mount.mirror && !e.show.fixture(par).unwrap().mount.mirror);
        run(Cmd::Swap, &ctx, &mut e, &mut win);
        assert!(!e.show.fixture(head).unwrap().mount.mirror, "a second press swaps it back");
        run(Cmd::Hang, &ctx, &mut e, &mut win);
        assert_eq!(picked_lights(&e).hanging, 2);
        run(Cmd::View(1), &ctx, &mut e, &mut win);
        assert_eq!(win.cam, Cam::ABOVE);
        undo::watch(&ctx, &e, false);
        run(Cmd::Add(0), &ctx, &mut e, &mut win);
        assert_eq!((e.show.stage.props.len(), win.mode), (1, Mode::Objects), "adding a thing shows the room's objects");
        assert!(run(Cmd::Undo, &ctx, &mut e, &mut win).is_some_and(|n| n.starts_with("Undone: adding")));
        assert!(e.show.stage.props.is_empty());
        run(Cmd::Zoom(1), &ctx, &mut e, &mut win);
        assert!(win.cam.zoom < 1.0);
        run(Cmd::Zoom(0), &ctx, &mut e, &mut win);
        assert_eq!(win.cam, Cam::ABOVE);
    }

    /// A narrow 3D stage window folds the views first, then what this mode can do from the right; "What to do" stays
    /// (last as one button).
    #[test]
    fn the_ribbon_folds_the_views_first() {
        use ribbon::Fold::*;
        // what to do, look from, how it is mounted, undo: [big, small, shut]
        let w = [[270.0, 220.0, 62.0], [190.0, 115.0, 62.0], [240.0, 250.0, 70.0], [130.0, 120.0, 55.0]];
        let sep = 9.0;
        let all: f32 = w.iter().map(|g| g[0]).sum::<f32>() + 3.0 * sep;
        let fit = |room: f32| ribbon::fit(&w, room, 50.0, &folding(4));
        assert_eq!(fit(all), vec![Big; 4]);
        assert_eq!(fit(all - 50.0), vec![Big, Small, Big, Big]);
        assert_eq!(fit(all - 100.0), vec![Big, Shut, Big, Big]);
        assert_eq!(fit(all - 200.0), vec![Big, Shut, Big, Shut]);
        let tiny = fit(100.0);
        assert_eq!(tiny[0], Shut, "what to do is never hidden");
        assert!(tiny[1..].iter().all(|f| *f == More));
    }

    #[test]
    fn beams_follow_the_head_not_the_dmx() {
        let (mut e, head, _) = engine();
        let pan = |e: &Engine| beam::lean(lights(e).into_iter().find(|l| l.id == head).unwrap().dir);
        let d = e.show.def_of(e.show.fixture(head).unwrap()).clone();
        windows::write_aim(&mut e, head, &d, (0.5, 0.2));
        e.tick(0.025);
        let start = pan(&e);
        // the DMX jumps to the other side (no fade)
        windows::write_aim(&mut e, head, &d, (0.5, 0.8));
        e.tick(0.025);
        let l = lights(&e).into_iter().find(|l| l.id == head).unwrap();
        assert!(beam::angle_between(l.dir, l.goal) > 100.0, "the beam hasn't jumped");
        for _ in 0..8 {
            e.tick(0.025);
        }
        let partway = pan(&e);
        assert!((partway - start).abs() > 1.0, "it is moving: {start} -> {partway}");
        for _ in 0..80 {
            e.tick(0.025);
        }
        let l = lights(&e).into_iter().find(|l| l.id == head).unwrap();
        assert!(beam::angle_between(l.dir, l.goal) < 0.1, "it got there");
    }

    #[test]
    fn the_camera_puts_the_room_in_view() {
        let st = Stage::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        for cam in [Cam::BEHIND, Cam::ABOVE, Cam::SIDE] {
            let v = View::new(&st, &cam, rect);
            for c in [[-3.0, -2.5, 0.0], [3.0, 2.5, 2.6], [3.0, -2.5, 0.0], [-3.0, 2.5, 2.6]] {
                let q = v.screen(c).expect("in front of the camera");
                assert!(rect.expand(40.0).contains(q), "{cam:?} {c:?} {q:?}");
            }
            // a ray through the middle of the view lands inside the room
            assert!(st.exit(v.eye, v.ray(rect.center())).is_some());
        }
        // a raised part of the ceiling is in view too
        let st = Stage { raised: vec![Raised { height: 4.0, ..Raised::default() }], ..Stage::default() };
        for cam in [Cam::BEHIND, Cam::ABOVE, Cam::SIDE] {
            let v = View::new(&st, &cam, rect);
            for c in [[-3.0, 0.0, 4.0], [3.0, 2.5, 4.0]] {
                assert!(rect.expand(40.0).contains(v.screen(c).unwrap()), "{cam:?} {c:?}");
            }
        }
        let st = Stage::default();
        // the front wall is at the top of the view from behind
        let v = View::new(&st, &Cam::BEHIND, rect);
        assert!(v.screen([0.0, 2.5, 0.0]).unwrap().y < v.screen([0.0, -2.5, 0.0]).unwrap().y);
    }

    #[test]
    fn lights_never_sit_on_top_of_each_other() {
        let (mut e, head, par) = engine();
        // dropping the PAR right on the head moves it to a free spot next to it, and the head stays put
        place_light(&mut e, head, [1.0, 1.0, 0.0]);
        place_light(&mut e, par, [1.05, 1.0, 0.0]);
        let (a, b) = (place_of(&e, head), place_of(&e, par));
        assert!(dist(a, b) >= MIN_GAP - 0.01, "{a:?} {b:?}");
        assert_eq!(a, [1.0, 1.0, 0.0]);
        assert!(dist(b, [1.05, 1.0, 0.0]) < 0.75, "it stays close to where it was dropped");
        // places saved on top of each other (older files) are moved apart
        for f in e.show.patch.iter_mut() {
            f.mount.pos = Some([0.0, 0.0, 0.0]);
        }
        separate(&mut e);
        assert!(dist(place_of(&e, head), place_of(&e, par)) >= MIN_GAP - 0.01);
        // lights not placed yet avoid the placed ones
        e.show.patch[1].mount.pos = None;
        let auto = place_of(&e, par);
        assert!(dist(auto, place_of(&e, head)) >= MIN_GAP - 0.01);
        // placing a light pins the others where they are
        e.show.patch[0].mount.pos = None;
        let before = place_of(&e, head);
        pin_all(&mut e);
        place_light(&mut e, par, before);
        assert_eq!(place_of(&e, head), before, "the light under it doesn't move");
        assert!(dist(place_of(&e, par), before) >= MIN_GAP - 0.01);
    }

    #[test]
    fn hull_keeps_the_outline() {
        let h = hull(vec![pos2(0.0, 0.0), pos2(2.0, 0.0), pos2(1.0, 1.0), pos2(2.0, 2.0), pos2(0.0, 2.0)]);
        assert_eq!(h.len(), 4);
        assert!(!h.contains(&pos2(1.0, 1.0)));
    }

    /// A PAR has no pan or tilt: it is drawn as a PAR, points where it is set, and its beam leaves its can.
    #[test]
    fn lights_are_drawn_as_what_they_are() {
        let (e, head, par) = engine();
        let ls = lights(&e);
        let (h, p) = (ls.iter().find(|l| l.id == head).unwrap(), ls.iter().find(|l| l.id == par).unwrap());
        assert_eq!(h.body, Body::MovingHead);
        assert_eq!(p.body, Body::Par);
        assert!(h.moving && !p.moving);
        // straight up out of its can, and the can is just above the base
        assert!(beam::angle_between(p.dir, [0.0, 0.0, 1.0]) < 0.1);
        assert!((p.head[2] - p.pos[2] - 0.26).abs() < 0.01, "{:?} {:?}", p.head, p.pos);
        assert!(p.half > h.half, "a PAR's beam is wider than a head's");
    }

    /// Turning a light round turns its beam with it, clockwise seen from above for "Turn right", standing or hanging.
    #[test]
    fn turning_a_light_turns_its_beam() {
        let (mut e, head, par) = engine();
        let d = e.show.def_of(e.show.fixture(head).unwrap()).clone();
        // the head leans out a little towards somewhere off to the side
        windows::write_aim(&mut e, head, &d, (0.6, 0.65));
        e.tick(5.0);
        for hanging in [false, true] {
            for f in e.show.patch.iter_mut() {
                f.mount.hanging = hanging;
                f.mount.aim = Some(direction_of(30.0, 10.0));
            }
            let before: Vec<Vec3> = lights(&e).iter().map(|l| l.dir).collect();
            e.selected = [head, par].into_iter().collect();
            set_mounts(&mut e, |m, b| turn(m, b, 90.0));
            let after: Vec<Vec3> = lights(&e).iter().map(|l| l.dir).collect();
            for (a, b) in before.iter().zip(&after) {
                let ((r0, u0), (r1, u1)) = (heading_of(*a), heading_of(*b));
                assert!((wrap180(r1 - r0) - 90.0).abs() < 0.5, "hanging {hanging}: {r0} -> {r1}");
                assert!((u1 - u0).abs() < 0.5);
            }
            let m = e.show.fixture(head).unwrap().mount;
            assert!((m.turned() - 90.0).abs() < 0.5, "{m:?}");
            for f in e.show.patch.iter_mut() {
                f.mount = Mount::default();
            }
        }
    }

    /// Straight up or down, turning a light round turns it round its beam (an LED bar on the floor turns).
    #[test]
    fn a_light_pointing_up_turns_round_its_beam() {
        let mut m = Mount::default();
        turn(&mut m, Body::Bar, 90.0);
        assert!(beam::angle_between(fixed_aim(Body::Bar, &m), [0.0, 0.0, 1.0]) < 0.1);
        // the bar ran left to right; turned right it runs back to front (seen from above, clockwise)
        let s = models::side(fixed_aim(Body::Bar, &m), m.roll);
        assert!(beam::angle_between(s, [0.0, -1.0, 0.0]) < 0.5, "{s:?}");
    }

    /// Hung up, a PAR that lit a wall from the floor lights it from above, and goes up to the ceiling.
    #[test]
    fn hanging_a_par_turns_it_over() {
        let mut m = Mount { pos: Some([1.0, 1.0, 0.0]), aim: Some(direction_of(90.0, 40.0)), ..Mount::default() };
        hang(&mut m, Body::Par, true, &Stage { height: 3.0, ..Stage::default() });
        assert!(m.hanging);
        assert_eq!(m.pos, Some([1.0, 1.0, 2.85]));
        let (round, up) = heading_of(m.aim.unwrap());
        assert!((round - 90.0).abs() < 0.5 && (up + 40.0).abs() < 0.5);
        // a hanging PAR nobody aimed points at the floor
        assert!(beam::angle_between(fixed_aim(Body::Par, &Mount { hanging: true, ..Mount::default() }), [0.0, 0.0, -1.0]) < 0.1);
    }

    /// Shaping the room: a side dragged near a wall goes onto it, a light hanging from the ceiling goes up into a raised
    /// part put over it (and slides up into one when moved under it), and a part on a wall stays on it when the room grows.
    #[test]
    fn the_ceiling_can_be_raised_over_part_of_the_room() {
        let (mut e, head, _) = engine();
        e.show.stage = Stage { width: 6.0, depth: 6.0, height: 2.2, ..Stage::default() };
        for f in e.show.patch.iter_mut() {
            f.mount = Mount { hanging: f.id == head, pos: Some(if f.id == head { [0.0, 1.5, 2.05] } else { [2.0, 1.5, 0.0] }), ..Mount::default() };
        }
        let r = Raised { left: -2.0, right: 2.0, back: 0.0, front: 2.0, height: 3.4, roof: None };
        let r = grip_to(&e.show.stage, &r, Grip::Front, [0.0, 2.9, 3.4]);
        assert_eq!(r.front, 3.0, "onto the front wall");
        let r = grip_to(&e.show.stage, &r, Grip::Left, [-1.23, 0.0, 3.4]);
        assert!((r.left + 1.2).abs() < 1e-4, "to the nearest 10 cm: {r:?}");
        let old = e.show.stage.clone();
        e.show.stage.raised.push(r);
        follow_ceiling(&mut e, &old);
        assert!((place_of(&e, head)[2] - 3.25).abs() < 1e-4, "the hanging head went up into it");
        let par = e.show.patch.iter().find(|f| f.id != head).unwrap().mount.pos.unwrap();
        assert_eq!(par[2], 0.0, "a light on the floor stays there");
        // moved back past the step it comes down to the low ceiling; a light on a truss keeps its height
        let st = e.show.stage.clone();
        assert!((slide_height(&st, [0.0, 1.5, 3.25], true, 0.0, -2.0) - 2.05).abs() < 1e-4);
        assert_eq!(slide_height(&st, [0.0, 1.5, 2.6], true, 0.0, -2.0), 2.6);
        // its beam straight down still reaches the floor; at the back wall it stops at the step
        let l = lights(&e).into_iter().find(|l| l.id == head).unwrap();
        let hit = st.exit(l.head, norm([0.0, -1.0, -0.08])).unwrap();
        assert!(hit[1].abs() < 1e-3 && hit[2] > 2.2, "{hit:?}");
        // a wider, deeper room: the part still reaches the front wall
        let old = e.show.stage.clone();
        e.show.stage.width = 8.0;
        e.show.stage.depth = 7.0;
        keep_on_walls(&mut e.show.stage, &old);
        let r = e.show.stage.raised[0];
        assert_eq!((r.front, r.left), (3.5, -1.2));
    }

    /// Under a roof sloping down to the front, a head hung from it hangs lower the further forward it is, and the dots
    /// sit on the roof: the back one at the top of the step, the front one down at the room's ceiling.
    #[test]
    fn lights_hang_under_a_sloping_roof() {
        let (mut e, head, _) = engine();
        e.show.stage = Stage { width: 6.0, depth: 6.0, height: 2.2, ..Stage::default() };
        let roof = Roof { across: false, ridge: 0.0, low: [3.4, 2.2] };
        e.show.stage.raised.push(Raised { left: -3.0, right: 3.0, back: 0.0, front: 3.0, height: 3.4, roof: Some(roof) });
        let st = e.show.stage.clone();
        let r = st.parts()[0];
        assert!((Grip::Back.at(&r)[2] - 3.4).abs() < 1e-4 && (Grip::Front.at(&r)[2] - 2.2).abs() < 1e-4);
        assert_eq!(Grip::Top.at(&r), [0.0, 0.0, 3.4], "the ridge is along the step");
        let near = slide_height(&st, [0.0, -2.0, 2.05], true, 0.0, 0.5);
        let far = slide_height(&st, [0.0, -2.0, 2.05], true, 0.0, 2.5);
        assert!(near > far + 0.5 && (far - (2.2 + 1.2 * 0.5 / 3.0 - 0.15)).abs() < 1e-3, "{near} {far}");
        // a head moved there hangs under the roof
        place_light(&mut e, head, [0.0, 1.5, far + 9.0]);
        assert!((place_of(&e, head)[2] - st.ceiling_at(0.0, 1.5)).abs() < 1e-3, "kept under the roof");
    }

    #[test]
    fn laser_colours_come_from_the_name() {
        let g = Color32::from_rgb(0x30, 0xFF, 0x50);
        assert_eq!(laser_colours("CS-400RGB").len(), 3);
        assert_eq!(laser_colours("Clublaser30G vertical"), vec![g]);
        assert_eq!(laser_colours("LaserPhoto LP 12K SIngle Colour"), vec![g]);
        assert_eq!(laser_colours("RS200G-1"), vec![g]);
        assert_eq!(laser_colours("CS-200RGY")[2], Color32::from_rgb(0xFF, 0xE0, 0x20));
    }

    /// Aiming in the 3D stage holds a head where it points (above every show and the Auto DJ); "Let it go" frees only
    /// its pan / tilt.
    #[test]
    fn aimed_heads_are_held_until_let_go() {
        let (mut e, head, par) = engine();
        e.selected = [head, par].into_iter().collect();
        e.set_role_selected(R::Intensity, 200);
        aim_at(&mut e, &WindowStates::default(), [1.0, 2.0, 0.0]);
        assert_eq!(e.held_heads(), vec![head]);
        e.release_aim(&[head]);
        assert!(e.held_heads().is_empty());
        let f = e.show.fixture(head).unwrap();
        let dim = e.show.def_of(f).find(R::Intensity).unwrap();
        assert_eq!(e.programmer.get(&f.slot(dim)), Some(&200), "the dimmer it was given stays");
    }

    /// Undo puts a PAR back the way it pointed and lets go of a head that wasn't held before, one aim at a time.
    #[test]
    fn aiming_can_be_undone() {
        let (mut e, head, par) = engine();
        let ctx = egui::Context::default();
        e.selected = [head, par].into_iter().collect();
        assert!(!undo::can_undo(&ctx));
        undo::keep_aim(&ctx, &e);
        aim_at(&mut e, &WindowStates::default(), [1.0, 2.0, 0.0]);
        let first = e.programmer.clone();
        let par_aim = e.show.fixture(par).unwrap().mount.aim;
        undo::keep_aim(&ctx, &e);
        aim_at(&mut e, &WindowStates::default(), [-2.0, -1.0, 0.0]);
        assert_ne!(e.show.fixture(par).unwrap().mount.aim, par_aim);
        undo::undo(&ctx, &mut e);
        assert_eq!(e.show.fixture(par).unwrap().mount.aim, par_aim);
        assert_eq!(e.programmer, first);
        undo::undo(&ctx, &mut e);
        assert_eq!(e.show.fixture(par).unwrap().mount.aim, None);
        assert!(e.held_heads().is_empty());
        assert!(!undo::can_undo(&ctx));
    }

    /// Ctrl+Z undoes, Ctrl+Y and Ctrl+Shift+Z do it again; not while a field is being typed in.
    #[test]
    fn ctrl_z_undoes() {
        let (mut e, head, _) = engine();
        let ctx = egui::Context::default();
        undo::watch(&ctx, &e, false);
        e.show.patch.iter_mut().find(|f| f.id == head).unwrap().mount.hanging = true;
        undo::watch(&ctx, &e, false);
        let screen = Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)));
        // the mouse over the window first (it counts as in front when it is under the mouse)
        let mut input = egui::RawInput { screen_rect: screen, ..Default::default() };
        input.events.push(egui::Event::PointerMoved(pos2(400.0, 300.0)));
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |_| {});
        });
        let press = |e: &mut Engine, key: egui::Key, shift: bool| {
            let mut input = egui::RawInput { screen_rect: screen, ..Default::default() };
            let modifiers = egui::Modifiers { ctrl: true, command: true, shift, ..Default::default() };
            input.modifiers = modifiers;
            input.events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
            let mut note = None;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| note = undo_keys(ui, e));
            });
            note
        };
        let hanging = |e: &Engine| e.show.fixture(head).unwrap().mount.hanging;
        assert!(press(&mut e, egui::Key::Z, false).is_some_and(|n| n.starts_with("Undone: how ")));
        assert!(!hanging(&e));
        assert!(press(&mut e, egui::Key::Z, true).is_some());
        assert!(hanging(&e));
        press(&mut e, egui::Key::Z, false);
        press(&mut e, egui::Key::Y, false);
        assert!(hanging(&e));
        assert!(press(&mut e, egui::Key::Y, false).is_none(), "nothing left to do again");
    }

    /// One frame of the 3D stage's window (and a window "other" in front of it when `other`), the mouse at `mouse`, Esc
    /// pressed when `esc`; `field` adds a text field, typed in from the start.
    fn esc_frame(ctx: &egui::Context, e: &mut Engine, esc: bool, other: bool, mouse: Pos2, field: bool) {
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() };
        input.events.push(egui::Event::PointerMoved(mouse));
        if esc {
            input.events.push(egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
        }
        let _ = ctx.run(input, |ctx| {
            egui::Window::new("3D stage").fixed_pos(pos2(0.0, 0.0)).fixed_size(vec2(300.0, 300.0)).show(ctx, |ui| {
                escape(ui, e);
                if field {
                    let mut text = String::from("2.5");
                    let r = ui.text_edit_singleline(&mut text);
                    if !esc {
                        r.request_focus();
                    }
                }
                ui.allocate_space(ui.available_size());
                note_esc_busy(ui.ctx(), false);
            });
            if other {
                egui::Window::new("other").fixed_pos(pos2(600.0, 0.0)).fixed_size(vec2(300.0, 300.0)).show(ctx, |ui| {
                    ui.label("in front");
                });
            }
        });
    }

    #[test]
    fn delete_removes_the_picked_thing() {
        let (mut e, _, _) = engine();
        e.show.stage.props.push(mothdmx_core::props::presets()[0].2.clone());
        e.show.stage.props.push(mothdmx_core::props::presets()[1].2.clone());
        let ctx = egui::Context::default();
        // one frame of the window with Delete pressed (`field`: while typing in a field)
        let frame = |e: &mut Engine, del: bool, field: bool| {
            let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() };
            input.events.push(egui::Event::PointerMoved(pos2(150.0, 150.0)));
            if del {
                input.events.push(egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
            }
            let mut note = None;
            let _ = ctx.run(input, |ctx| {
                egui::Window::new("3D stage").fixed_pos(pos2(0.0, 0.0)).fixed_size(vec2(300.0, 300.0)).show(ctx, |ui| {
                    if field {
                        let mut text = String::from("2.5");
                        ui.text_edit_singleline(&mut text).request_focus();
                    }
                    note = delete_key(ui, e);
                    ui.allocate_space(ui.available_size());
                });
            });
            note
        };
        frame(&mut e, false, false);
        assert!(frame(&mut e, true, false).is_none(), "nothing picked: nothing goes");
        props::pick(&ctx, Some(1));
        frame(&mut e, false, true);
        frame(&mut e, true, true);
        assert_eq!(e.show.stage.props.len(), 2, "Delete while typing deletes text, not the thing");
        frame(&mut e, false, false);
        let note = frame(&mut e, true, false).unwrap();
        assert!(note.starts_with(&format!("Removed {}", mothdmx_core::props::presets()[1].0)), "{note}");
        assert_eq!(e.show.stage.props.len(), 1);
        assert_eq!(props::picked(&ctx, &e.show.stage), None);
    }

    #[test]
    fn esc_lets_go_of_everything_picked() {
        let in_window = pos2(150.0, 150.0);
        let elsewhere = pos2(1000.0, 700.0);
        let picked = |ctx: &egui::Context, e: &Engine| (e.selected.len(), props::picked(ctx, &e.show.stage));
        let start = |e: &mut Engine, ctx: &egui::Context, head: u32, par: u32| {
            e.selected = [head, par].into_iter().collect();
            props::pick(ctx, Some(0));
        };
        let (mut e, head, par) = engine();
        e.show.stage.props.push(mothdmx_core::props::presets()[0].2.clone());

        // the window in front: the lights and the room object let go, wherever the mouse is
        let ctx = egui::Context::default();
        esc_frame(&ctx, &mut e, false, false, elsewhere, false);
        start(&mut e, &ctx, head, par);
        esc_frame(&ctx, &mut e, false, false, elsewhere, false);
        assert_eq!(picked(&ctx, &e), (2, Some(0)));
        esc_frame(&ctx, &mut e, true, false, elsewhere, false);
        assert_eq!(picked(&ctx, &e), (0, None));

        // another window in front: only with the mouse over the 3D stage
        let ctx = egui::Context::default();
        esc_frame(&ctx, &mut e, false, true, elsewhere, false);
        start(&mut e, &ctx, head, par);
        esc_frame(&ctx, &mut e, true, true, elsewhere, false);
        assert_eq!(picked(&ctx, &e), (2, Some(0)), "Esc in another window");
        esc_frame(&ctx, &mut e, true, true, in_window, false);
        assert_eq!(picked(&ctx, &e), (0, None));

        // typing in a field: the first Esc leaves the field, the next one lets go
        let ctx = egui::Context::default();
        esc_frame(&ctx, &mut e, false, false, in_window, true);
        start(&mut e, &ctx, head, par);
        esc_frame(&ctx, &mut e, false, false, in_window, true);
        esc_frame(&ctx, &mut e, true, false, in_window, true);
        assert_eq!(picked(&ctx, &e), (2, Some(0)), "Esc only left the field");
        esc_frame(&ctx, &mut e, true, false, in_window, false);
        assert_eq!(picked(&ctx, &e), (0, None));
    }
}
