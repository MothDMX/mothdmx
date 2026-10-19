//! The lights' 3D models, shared by the desktop's 3D views (`ui/stage/models.rs`) and the web big screen
//! (`static/bigscreen.js`, sent once in the scene), so both draw the same lights.
//!
//! A model is smooth meshes (rounded boxes, turned shapes, prisms) in up to three parts that move apart (`Part`):
//! the base, the yoke turning with pan and the head tilting in it (for a light that can't move: its bracket and its
//! body). Each piece is one convex solid or a decal lying on the solid before it (a lens, LEDs, a display, vents),
//! which the desktop draws over its solid. Sizes are in metres; `frames` places each part in the room.

use crate::beam::{self, Vec3};
use crate::fixture::{Body, ChannelRole, FixtureDef, Mount};
use crate::view3d::{add, cross, dot, norm, pivot, scale, side, sub, up};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
use std::sync::{Arc, Mutex, OnceLock};

/// What a light looks like (more precise than `Body`: a spot head has one big lens, a wash head a face of LEDs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    SpotHead,
    WashHead,
    Scanner,
    /// An LED PAR: a short can with a face of LEDs.
    LedPar,
    /// A classic PAR can (a lamp behind one lens, a gel frame).
    CanPar,
    /// An LED bar with this many cells.
    Bar(u8),
    Strobe,
    Laser,
    Effect,
    Fog,
}

impl Kind {
    pub fn of(d: &FixtureDef) -> Kind {
        let reds = d.channels.iter().filter(|c| c.role == ChannelRole::Red).count();
        match d.body() {
            Body::MovingHead if d.gobo_wheels.is_empty() && d.has_rgb() => Kind::WashHead,
            Body::MovingHead => Kind::SpotHead,
            Body::Scanner => Kind::Scanner,
            Body::Par if d.has_rgb() || !d.color_wheels.is_empty() => Kind::LedPar,
            Body::Par => Kind::CanPar,
            Body::Bar => Kind::Bar(if reds >= 2 { reds.clamp(3, 24) as u8 } else { 8 }),
            Body::Strobe => Kind::Strobe,
            Body::Laser => Kind::Laser,
            Body::Effect => Kind::Effect,
            Body::Fog => Kind::Fog,
        }
    }

    /// Its name for the web (the scene's `models` are keyed by it).
    pub fn key(self) -> String {
        match self {
            Kind::SpotHead => "spot".into(),
            Kind::WashHead => "wash".into(),
            Kind::Scanner => "scanner".into(),
            Kind::LedPar => "ledpar".into(),
            Kind::CanPar => "canpar".into(),
            Kind::Bar(n) => format!("bar{n}"),
            Kind::Strobe => "strobe".into(),
            Kind::Laser => "laser".into(),
            Kind::Effect => "effect".into(),
            Kind::Fog => "fog".into(),
        }
    }

    pub fn body(self) -> Body {
        match self {
            Kind::SpotHead | Kind::WashHead => Body::MovingHead,
            Kind::Scanner => Body::Scanner,
            Kind::LedPar | Kind::CanPar => Body::Par,
            Kind::Bar(_) => Body::Bar,
            Kind::Strobe => Body::Strobe,
            Kind::Laser => Body::Laser,
            Kind::Effect => Body::Effect,
            Kind::Fog => Body::Fog,
        }
    }
}

/// Which part of the light a piece belongs to (how it moves).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// Stays with the mount: a head's base, a fixed light's bracket.
    Base,
    /// Turns with pan.
    Yoke,
    /// Points along the beam: a head's head, a scanner's mirror, a fixed light's body.
    Head,
}

impl Part {
    pub fn index(self) -> usize {
        self as usize
    }
}

/// What a piece is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mat {
    /// The housing: dark graphite, a little shiny.
    Body,
    /// Near black: bezels, brackets, vents, the faces round LEDs.
    Trim,
    /// Brushed aluminium.
    Metal,
    Chrome,
    Rubber,
    /// Dark smoked glass (an effect light's dome).
    Glass,
    Mirror,
    /// The menu display: glows blue.
    Display,
    /// A lens or LED: the light's colour when on (`lens_colours`), dark glass when off.
    Lens,
    /// The bright middle of a lens.
    Hot,
}

/// How a material looks: its colour, how strong and how tight its highlights are, and whether it glows (not shaded).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub rgb: [u8; 3],
    pub spec: f32,
    pub shine: f32,
    pub glow: bool,
}

impl Mat {
    pub const ALL: [Mat; 10] = [Mat::Body, Mat::Trim, Mat::Metal, Mat::Chrome, Mat::Rubber, Mat::Glass, Mat::Mirror, Mat::Display, Mat::Lens, Mat::Hot];

    pub fn key(self) -> &'static str {
        match self {
            Mat::Body => "body",
            Mat::Trim => "trim",
            Mat::Metal => "metal",
            Mat::Chrome => "chrome",
            Mat::Rubber => "rubber",
            Mat::Glass => "glass",
            Mat::Mirror => "mirror",
            Mat::Display => "display",
            Mat::Lens => "lens",
            Mat::Hot => "hot",
        }
    }

    /// The look (a lens's when the light is off).
    pub fn look(self) -> Look {
        let l = |r, g, b, spec, shine| Look { rgb: [r, g, b], spec, shine, glow: false };
        match self {
            Mat::Body => l(0x3C, 0x44, 0x4F, 0.35, 22.0),
            Mat::Trim => l(0x23, 0x28, 0x30, 0.28, 18.0),
            Mat::Metal => l(0x8C, 0x97, 0xA5, 0.55, 30.0),
            Mat::Chrome => l(0xC4, 0xCD, 0xD8, 0.9, 70.0),
            Mat::Rubber => l(0x19, 0x1C, 0x21, 0.06, 6.0),
            Mat::Glass => l(0x1C, 0x26, 0x34, 0.95, 80.0),
            Mat::Mirror => l(0xCC, 0xD6, 0xE2, 1.0, 90.0),
            Mat::Display => Look { rgb: [0x3A, 0x9C, 0xD8], spec: 0.0, shine: 1.0, glow: true },
            Mat::Lens => l(0x2A, 0x35, 0x46, 0.9, 80.0),
            Mat::Hot => l(0x3C, 0x49, 0x5C, 0.9, 80.0),
        }
    }
}

/// A lens's colour and its bright middle's for a light shining `colour` (None: off).
pub fn lens_colours(colour: Option<[u8; 3]>) -> Option<([u8; 3], [u8; 3])> {
    colour.map(|c| (c, c.map(|x| (x as f32 + (255.0 - x as f32) * 0.55) as u8)))
}

/// Where the models are shaded from (both renderers): a key light above, a little behind and to the left, a weaker
/// fill from the other side, and a cool rim round the edges (so dark bodies stand out on a dark room).
pub const KEY: Vec3 = [-0.32, -0.45, 0.83];
pub const FILL: Vec3 = [0.55, 0.6, 0.25];
pub const AMBIENT: f32 = 0.38;
pub const KEY_K: f32 = 0.72;
pub const FILL_K: f32 = 0.22;
pub const RIM: [u8; 3] = [0x7E, 0xA2, 0xCC];
pub const RIM_K: f32 = 0.32;

/// One piece of a model: a convex solid, or (`decal`) something lying on the last solid before it.
#[derive(Debug, Clone)]
pub struct Piece {
    pub part: Part,
    pub mat: Mat,
    pub decal: bool,
    pub pos: Vec<Vec3>,
    pub nor: Vec<Vec3>,
    /// Triangles, counter-clockwise seen from outside.
    pub tri: Vec<[u32; 3]>,
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    pub pieces: Vec<Piece>,
}

/// The model of a kind of light (built once).
pub fn model(k: Kind) -> Arc<Model> {
    static CACHE: OnceLock<Mutex<HashMap<Kind, Arc<Model>>>> = OnceLock::new();
    let mut c = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    c.entry(k).or_insert_with(|| Arc::new(build(k))).clone()
}

// ----------------------------------------------------------------- placing the parts

/// Where a part is: its point (a, b, c) is at `o + x·a + y·b + z·c` (x, y, z at right angles, right-handed).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub o: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

impl Frame {
    pub const ID: Frame = Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] };

    pub fn at(o: Vec3) -> Frame {
        Frame { o, ..Frame::ID }
    }

    /// From `x` and `z` (made square to each other; y follows).
    pub fn xz(o: Vec3, x: Vec3, z: Vec3) -> Frame {
        let z = norm(z);
        let x = norm(sub(x, scale(z, dot(x, z))));
        Frame { o, x, y: cross(z, x), z }
    }

    /// From `x` and `y` (made square to each other; z follows).
    pub fn xy(o: Vec3, x: Vec3, y: Vec3) -> Frame {
        let y = norm(y);
        let x = norm(sub(x, scale(y, dot(x, y))));
        Frame { o, x, y, z: cross(x, y) }
    }

    /// With its z along `axis`.
    pub fn along(o: Vec3, axis: Vec3) -> Frame {
        let z = norm(axis);
        let other = if z[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
        Frame::xz(o, cross(other, z), z)
    }

    pub fn point(&self, p: Vec3) -> Vec3 {
        add(self.o, self.dir(p))
    }

    pub fn dir(&self, v: Vec3) -> Vec3 {
        add(add(scale(self.x, v[0]), scale(self.y, v[1])), scale(self.z, v[2]))
    }
}

/// Where the base, yoke and head of a light at `pos` are in the room (pointing along `dir`, a head's pan at `pan`
/// degrees). Before `ui/stage/models.rs` draws a far light bigger than life (round `pos`).
/// `static/bigscreen.js` (`frames`) works them out the same way.
pub fn frames(kind: Kind, pos: Vec3, m: &Mount, dir: Vec3, pan: f32) -> [Frame; 3] {
    let u = up(m);
    let (ph, _) = pivot(kind.body());
    let p = add(pos, scale(u, ph));
    match kind.body() {
        Body::MovingHead => {
            let (bx, _) = crate::view3d::base_axes(m);
            let h = crate::view3d::yoke_axes(m, pan).1;
            let t = norm(cross(h, u));
            let base = Frame::xz(pos, bx, u);
            let yoke = Frame::xz(pos, t, u);
            let head = if dot(t, dir).abs() > 0.999 { Frame { o: p, ..yoke } } else { Frame::xy(p, t, dir) };
            [base, yoke, head]
        }
        Body::Scanner => {
            let bx = beam::to_room(m, [1.0, 0.0, 0.0]);
            let base = Frame::xz(pos, bx, u);
            let n = sub(dir, u);
            let n = if dot(n, n) < 1e-3 { scale(u, -1.0) } else { norm(n) };
            let e = cross(u, n);
            let mirror = Frame::xz(p, if dot(e, e) < 1e-4 { bx } else { e }, n);
            [base, base, mirror]
        }
        _ => {
            let s = side(dir, m.roll);
            let flat = [s[0], s[1], 0.0];
            let flat = if dot(flat, flat) < 1e-4 { [1.0, 0.0, 0.0] } else { norm(flat) };
            let bracket = Frame::xz(pos, flat, u);
            [bracket, bracket, Frame::xy(p, s, dir)]
        }
    }
}

// ----------------------------------------------------------------- shapes

#[derive(Default)]
struct Mesh {
    pos: Vec<Vec3>,
    nor: Vec<Vec3>,
    tri: Vec<[u32; 3]>,
}

impl Mesh {
    fn vert(&mut self, p: Vec3, n: Vec3) -> u32 {
        self.pos.push(p);
        self.nor.push(n);
        (self.pos.len() - 1) as u32
    }

    /// A quad a-b-c-d (any winding: `fix` turns them all outwards).
    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.tri.push([a, b, c]);
        self.tri.push([a, c, d]);
    }

    fn placed(mut self, f: &Frame) -> Mesh {
        for p in self.pos.iter_mut() {
            *p = f.point(*p);
        }
        for n in self.nor.iter_mut() {
            *n = norm(f.dir(*n));
        }
        self
    }

    /// Every triangle counter-clockwise seen from where its normals point; slivers dropped.
    fn fix(mut self) -> Mesh {
        let (pos, nor) = (&self.pos, &self.nor);
        self.tri.retain_mut(|t| {
            let [a, b, c] = t.map(|i| pos[i as usize]);
            let f = cross(sub(b, a), sub(c, a));
            if dot(f, f) < 1e-14 {
                return false;
            }
            let n = add(add(nor[t[0] as usize], nor[t[1] as usize]), nor[t[2] as usize]);
            if dot(f, n) < 0.0 {
                t.swap(1, 2);
            }
            true
        });
        self
    }
}

/// A box with rounded edges and corners round `f.o`, half sizes `h` along the frame's axes, edges of radius `r`.
fn rbox(f: &Frame, h: Vec3, r: f32) -> Mesh {
    let r = r.min(h[0]).min(h[1]).min(h[2]).max(0.0);
    let m = if r > 1e-5 { 3 } else { 0 };
    // where the grid lines go along an axis: the flat middle, then the rounded edge in even steps of angle
    let lines = |hh: f32| -> Vec<f32> {
        let step = |k: usize| if m == 0 { 0.0 } else { (k as f32 / m as f32 * FRAC_PI_4).tan() };
        let mut v: Vec<f32> = (0..=m).rev().map(|k| -(hh - r) - r * step(k)).collect();
        v.extend((0..=m).map(|k| (hh - r) + r * step(k)));
        v
    };
    let mut mesh = Mesh::default();
    for i in 0..3 {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let (lj, lk) = (lines(h[j]), lines(h[k]));
        for s in [-1.0f32, 1.0] {
            let start = mesh.pos.len() as u32;
            for &a in &lj {
                for &b in &lk {
                    let mut p = [0.0; 3];
                    p[i] = s * h[i];
                    p[j] = a;
                    p[k] = b;
                    let inner: Vec3 = std::array::from_fn(|q| p[q].clamp(-(h[q] - r), h[q] - r));
                    let d = sub(p, inner);
                    let n = if dot(d, d) < 1e-12 {
                        let mut n = [0.0; 3];
                        n[i] = s;
                        n
                    } else {
                        norm(d)
                    };
                    mesh.vert(add(inner, scale(n, r)), n);
                }
            }
            let w = lk.len() as u32;
            for a in 0..lj.len() as u32 - 1 {
                for b in 0..w - 1 {
                    let q = start + a * w + b;
                    mesh.quad(q, q + w, q + w + 1, q + 1);
                }
            }
        }
    }
    mesh.placed(f).fix()
}

/// One point of a turned shape's outline: how far along the axis, how far out, and whether the surface bends sharply
/// there (an edge) or smoothly.
#[derive(Clone, Copy)]
struct P(f32, f32, bool);

/// A shape turned round the frame's z axis (`seg` steps round), its outline from the bottom up along the outside
/// (a point with radius 0 closes an end).
fn lathe(f: &Frame, outline: &[P], seg: usize) -> Mesh {
    let mut mesh = Mesh::default();
    // the outward normal of each step of the outline, in (out, along)
    let seg_n: Vec<(f32, f32)> = outline
        .windows(2)
        .map(|w| {
            let (dz, dr) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            let l = (dz * dz + dr * dr).sqrt().max(1e-9);
            (dz / l, -dr / l)
        })
        .collect();
    for (i, n) in seg_n.iter().enumerate() {
        let ends = [&outline[i], &outline[i + 1]];
        let normal_at = |e: usize| -> (f32, f32) {
            let k = i + e;
            let pt = ends[e];
            let other = if e == 0 { i.checked_sub(1) } else { (i + 1 < seg_n.len()).then_some(i + 1) };
            if !pt.2 && outline[k].1 < 1e-6 {
                return (0.0, if n.1 < 0.0 { -1.0 } else { 1.0 });
            }
            match other {
                Some(o) if !pt.2 => {
                    let (a, b) = (seg_n[o].0 + n.0, seg_n[o].1 + n.1);
                    let l = (a * a + b * b).sqrt().max(1e-9);
                    (a / l, b / l)
                }
                _ => *n,
            }
        };
        let (n0, n1) = (normal_at(0), normal_at(1));
        let start = mesh.pos.len() as u32;
        for j in 0..=seg {
            let t = j as f32 / seg as f32 * TAU;
            let (c, s) = (t.cos(), t.sin());
            for (pt, nn) in [(ends[0], n0), (ends[1], n1)] {
                mesh.vert([pt.1 * c, pt.1 * s, pt.0], [nn.0 * c, nn.0 * s, nn.1]);
            }
        }
        for j in 0..seg as u32 {
            let q = start + j * 2;
            mesh.quad(q, q + 2, q + 3, q + 1);
        }
    }
    mesh.placed(f).fix()
}

/// A prism: the convex outline `poly` (in the frame's x, y) from z0 to z1, its sides smooth where they bend less than
/// 35°.
fn prism(f: &Frame, poly: &[(f32, f32)], z0: f32, z1: f32) -> Mesh {
    let poly = hull2(poly);
    let n = poly.len();
    let mut mesh = Mesh::default();
    let edge_n: Vec<(f32, f32)> = (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = (dx * dx + dy * dy).sqrt().max(1e-9);
            (dy / l, -dx / l)
        })
        .collect();
    for i in 0..n {
        let e = edge_n[i];
        let at = |other: (f32, f32)| {
            if e.0 * other.0 + e.1 * other.1 > 0.82 {
                let (a, b) = (e.0 + other.0, e.1 + other.1);
                let l = (a * a + b * b).sqrt();
                (a / l, b / l)
            } else {
                e
            }
        };
        let na = at(edge_n[(i + n - 1) % n]);
        let nb = at(edge_n[(i + 1) % n]);
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let v0 = mesh.vert([a.0, a.1, z0], [na.0, na.1, 0.0]);
        let v1 = mesh.vert([b.0, b.1, z0], [nb.0, nb.1, 0.0]);
        let v2 = mesh.vert([b.0, b.1, z1], [nb.0, nb.1, 0.0]);
        let v3 = mesh.vert([a.0, a.1, z1], [na.0, na.1, 0.0]);
        mesh.quad(v0, v1, v2, v3);
    }
    for (z, nz) in [(z0, -1.0), (z1, 1.0)] {
        let c = poly.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n as f32, s.1 + p.1 / n as f32));
        let mid = mesh.vert([c.0, c.1, z], [0.0, 0.0, nz]);
        let first = mesh.pos.len() as u32;
        for p in &poly {
            mesh.vert([p.0, p.1, z], [0.0, 0.0, nz]);
        }
        for i in 0..n as u32 {
            mesh.tri.push([mid, first + i, first + (i + 1) % n as u32]);
        }
    }
    mesh.placed(f).fix()
}

/// The convex hull of points in a plane, counter-clockwise.
fn hull2(pts: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut p = pts.to_vec();
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    p.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-7 && (a.1 - b.1).abs() < 1e-7);
    if p.len() < 3 {
        return p;
    }
    let turn = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let mut h: Vec<(f32, f32)> = Vec::new();
    for pass in 0..2 {
        let start = h.len();
        let it: Box<dyn Iterator<Item = &(f32, f32)>> = if pass == 0 { Box::new(p.iter()) } else { Box::new(p.iter().rev()) };
        for &q in it {
            while h.len() >= start + 2 && turn(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
    }
    h
}

/// A disc of radius `r` in the frame's x-y plane, facing z, lifted a hair off the surface under it.
fn disc(f: &Frame, r: f32, seg: usize) -> Mesh {
    ring(f, 0.0, r, seg)
}

/// A flat ring from radius `r0` to `r1` (a disc when `r0` is 0).
fn ring(f: &Frame, r0: f32, r1: f32, seg: usize) -> Mesh {
    let mut mesh = Mesh::default();
    let n = [0.0, 0.0, 1.0];
    let z = LIFT;
    if r0 <= 0.0 {
        let mid = mesh.vert([0.0, 0.0, z], n);
        for j in 0..seg {
            let t = j as f32 / seg as f32 * TAU;
            mesh.vert([r1 * t.cos(), r1 * t.sin(), z], n);
        }
        for j in 0..seg as u32 {
            mesh.tri.push([mid, 1 + j, 1 + (j + 1) % seg as u32]);
        }
    } else {
        for j in 0..seg {
            let t = j as f32 / seg as f32 * TAU;
            mesh.vert([r0 * t.cos(), r0 * t.sin(), z], n);
            mesh.vert([r1 * t.cos(), r1 * t.sin(), z], n);
        }
        for j in 0..seg as u32 {
            let k = (j + 1) % seg as u32;
            mesh.quad(2 * j, 2 * j + 1, 2 * k + 1, 2 * k);
        }
    }
    mesh.placed(f).fix()
}

/// A flat rectangle (corners rounded by `r`) in the frame's x-y plane, half sizes `hx`, `hy`, facing z.
fn rect(f: &Frame, hx: f32, hy: f32, r: f32) -> Mesh {
    let r = r.min(hx).min(hy);
    let mut pts = Vec::new();
    for (cx, cy, a0) in [(hx - r, hy - r, 0.0), (-(hx - r), hy - r, FRAC_PI_2), (-(hx - r), -(hy - r), 2.0 * FRAC_PI_2), (hx - r, -(hy - r), 3.0 * FRAC_PI_2)] {
        let steps = if r > 1e-5 { 4 } else { 0 };
        for k in 0..=steps {
            let a = a0 + if steps == 0 { 0.0 } else { k as f32 / steps as f32 * FRAC_PI_2 };
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    let mut mesh = Mesh::default();
    let n = [0.0, 0.0, 1.0];
    let mid = mesh.vert([0.0, 0.0, LIFT], n);
    for p in &pts {
        mesh.vert([p.0, p.1, LIFT], n);
    }
    let k = pts.len() as u32;
    for i in 0..k {
        mesh.tri.push([mid, 1 + i, 1 + (i + 1) % k]);
    }
    mesh.placed(f).fix()
}

/// How far a decal sits off the surface it lies on.
const LIFT: f32 = 0.0012;

// ----------------------------------------------------------------- building the models

struct Builder {
    model: Model,
    part: Part,
}

impl Builder {
    fn put(&mut self, mat: Mat, decal: bool, mesh: Mesh) {
        if mesh.tri.is_empty() {
            return;
        }
        // decals of the same material lying on the same solid share a piece
        if decal {
            if let Some(last) = self.model.pieces.last_mut().filter(|p| p.decal && p.mat == mat && p.part == self.part) {
                let base = last.pos.len() as u32;
                last.pos.extend(mesh.pos);
                last.nor.extend(mesh.nor);
                last.tri.extend(mesh.tri.iter().map(|t| t.map(|i| i + base)));
                return;
            }
        }
        self.model.pieces.push(Piece { part: self.part, mat, decal, pos: mesh.pos, nor: mesh.nor, tri: mesh.tri });
    }

    fn solid(&mut self, mat: Mat, mesh: Mesh) {
        self.put(mat, false, mesh);
    }

    fn decal(&mut self, mat: Mat, mesh: Mesh) {
        self.put(mat, true, mesh);
    }

    /// A lens: a chrome ring round dark glass (or the light's colour) with a bright middle, facing the frame's z.
    fn lens(&mut self, f: &Frame, r: f32, rim: Option<f32>, seg: usize) {
        if let Some(w) = rim {
            self.decal(Mat::Chrome, ring(f, r, r + w, seg));
        }
        self.decal(Mat::Lens, disc(f, r, seg));
        let hot = Frame { o: add(f.o, scale(f.z, LIFT)), ..*f };
        self.decal(Mat::Hot, disc(&hot, r * 0.48, seg.min(20)));
    }

    /// LEDs at `spots` (in the frame's x-y plane), each a small lens in a metal cup.
    fn leds(&mut self, f: &Frame, spots: &[(f32, f32)], r: f32) {
        let at = |&(x, y): &(f32, f32), lift: f32| Frame { o: add(f.point([x, y, 0.0]), scale(f.z, lift)), ..*f };
        for s in spots {
            self.decal(Mat::Metal, ring(&at(s, 0.0), r, r * 1.3, 14));
        }
        for s in spots {
            self.decal(Mat::Lens, disc(&at(s, 0.0), r, 14));
        }
        for s in spots {
            self.decal(Mat::Hot, disc(&at(s, LIFT), r * 0.45, 10));
        }
    }

    /// Slats across a flat face (vents, cooling fins): `n` dark strips `w` wide and `len` long, `gap` apart along x.
    fn slats(&mut self, f: &Frame, n: usize, w: f32, len: f32, gap: f32) {
        for i in 0..n {
            let x = (i as f32 - (n as f32 - 1.0) / 2.0) * gap;
            self.decal(Mat::Trim, rect(&Frame { o: f.point([x, 0.0, 0.0]), ..*f }, w / 2.0, len / 2.0, w / 2.0));
        }
    }

    /// A U bracket in the base frame: a foot plate and two arms up to the body's pivot at `ph`, `half` either side,
    /// with knobs on the outside.
    fn bracket(&mut self, half: f32, ph: f32) {
        self.part = Part::Base;
        let w = 0.024;
        self.solid(Mat::Trim, rbox(&Frame::at([0.0, 0.0, 0.005]), [half + 0.012, 0.045, 0.005], 0.004));
        for s in [-1.0f32, 1.0] {
            let arm = Frame { o: [s * half, 0.0, 0.0], x: [0.0, 1.0, 0.0], y: [0.0, 0.0, 1.0], z: [1.0, 0.0, 0.0] };
            let mut poly = vec![(-w * 1.6, 0.0), (w * 1.6, 0.0)];
            poly.extend((0..16).map(|k| {
                let a = k as f32 / 16.0 * TAU;
                (w * a.cos(), ph + w * a.sin())
            }));
            self.solid(Mat::Trim, prism(&arm, &poly, -0.0035, 0.0035));
            let knob = Frame::along([s * (half + 0.0035), 0.0, ph], [s, 0.0, 0.0]);
            self.solid(Mat::Rubber, lathe(&knob, &[P(0.0, 0.0, true), P(0.0, 0.021, true), P(0.004, 0.023, false), P(0.014, 0.021, false), P(0.019, 0.013, false), P(0.02, 0.0, false)], 18));
        }
    }

    /// Where the body turns in its bracket: hubs from the body's sides (`from`) out to the arms (`to`), on the frame's x.
    fn hubs(&mut self, from: f32, to: f32, r: f32) {
        for s in [-1.0f32, 1.0] {
            let f = Frame::along([s * from, 0.0, 0.0], [s, 0.0, 0.0]);
            self.solid(Mat::Metal, lathe(&f, &[P(0.0, 0.0, true), P(0.0, r, true), P(to - from - 0.003, r, false), P(to - from, r - 0.003, false), P(to - from, 0.0, false)], 18));
        }
    }
}

/// A face on frame `f`'s side `axis` (0 = x, 1 = y, 2 = z) at `sign`: a frame on that face (its z out of it), at
/// distance `d` from the middle, moved by `(a, b)` across it.
fn face(f: &Frame, axis: usize, sign: f32, d: f32, a: f32, b: f32) -> Frame {
    let ax = [f.x, f.y, f.z];
    let n = scale(ax[axis], sign);
    let (u, v) = match axis {
        0 => (ax[1], ax[2]),
        1 => (ax[0], ax[2]),
        _ => (ax[0], ax[1]),
    };
    let u = if dot(cross(u, v), n) < 0.0 { scale(u, -1.0) } else { u };
    Frame { o: add(add(add(f.o, scale(n, d)), scale(u, a)), scale(v, b)), x: u, y: v, z: n }
}

/// LEDs in rings round the middle: 1, then 6, 12... out to `rings` rings `pitch` apart (a hexagonal grid).
fn hex_spots(rings: i32, pitch: f32) -> Vec<(f32, f32)> {
    let mut v = Vec::new();
    for q in -rings..=rings {
        for r in -rings..=rings {
            let s = -q - r;
            if s.abs() > rings {
                continue;
            }
            let x = pitch * (q as f32 + r as f32 / 2.0);
            let y = pitch * (r as f32 * 3f32.sqrt() / 2.0);
            v.push((x, y));
        }
    }
    v
}

fn build(k: Kind) -> Model {
    let mut b = Builder { model: Model::default(), part: Part::Base };
    let (ph, front) = pivot(k.body());
    match k {
        Kind::SpotHead | Kind::WashHead => {
            head_base(&mut b);
            head_yoke(&mut b, ph);
            b.part = Part::Head;
            // the head turns round x, its beam along y; turned shapes go round the beam
            let beam = Frame { o: [0.0; 3], x: [0.0, 0.0, 1.0], y: [1.0, 0.0, 0.0], z: [0.0, 1.0, 0.0] };
            let wash = k == Kind::WashHead;
            let (back, r, fr) = if wash { (0.10, 0.104, 0.104) } else { (0.125, 0.096, 0.13) };
            let mut outline = vec![P(-back, 0.0, false)];
            outline.extend((1..=7).map(|a| {
                let t = a as f32 / 7.0 * FRAC_PI_2;
                P(-back + 0.06 * (1.0 - t.cos()), (r - 0.008) * t.sin(), false)
            }));
            outline.extend([P(0.0, r - 0.002, false), P(fr - 0.035, r, true), P(fr - 0.035, 0.0, true)]);
            b.solid(Mat::Body, lathe(&beam, &outline, 40));
            // a seam round the head
            let seam = Frame { o: [0.0, 0.03, 0.0], ..beam };
            b.decal(Mat::Trim, lathe(&seam, &[P(0.0, r - 0.0015 + LIFT, true), P(0.008, r - 0.0012 + LIFT, true)], 40));
            // the bezel round the front
            let br = r + 0.007;
            b.solid(Mat::Trim, lathe(&beam, &[P(fr - 0.045, 0.0, true), P(fr - 0.045, br - 0.003, true), P(fr - 0.016, br, false), P(fr - 0.005, br - 0.003, false), P(fr, br - 0.012, true), P(fr, 0.0, true)], 40));
            let lens = Frame { o: [0.0, fr, 0.0], ..beam };
            if wash {
                b.leds(&lens, &hex_spots(2, 0.036), 0.0125);
            } else {
                b.lens(&lens, 0.074, Some(0.012), 40);
            }
            b.hubs(r - 0.006, 0.125, 0.028);
        }
        Kind::Scanner => {
            b.part = Part::Base;
            let tower = Frame::at([0.0, 0.0, 0.115]);
            b.solid(Mat::Body, rbox(&tower, [0.095, 0.115, 0.105], 0.018));
            for s in [-1.0, 1.0] {
                b.slats(&face(&tower, 1, s, 0.115, 0.0, 0.0), 6, 0.007, 0.13, 0.022);
            }
            let fr = face(&tower, 0, 1.0, 0.095, 0.0, 0.03);
            b.decal(Mat::Trim, rect(&fr, 0.08, 0.035, 0.008));
            b.decal(Mat::Display, rect(&Frame { o: add(fr.o, scale(fr.z, LIFT)), ..fr }, 0.035, 0.015, 0.003));
            feet(&mut b, 0.07, 0.09, 0.0);
            b.solid(Mat::Trim, rbox(&Frame::at([0.0, 0.0, 0.226]), [0.08, 0.1, 0.006], 0.005));
            let tube = Frame::at([0.0, 0.0, 0.232]);
            b.solid(Mat::Trim, lathe(&tube, &[P(0.0, 0.0, true), P(0.0, 0.034, true), P(0.012, 0.034, false), P(0.014, 0.031, true), P(0.014, 0.0, true)], 28));
            b.lens(&Frame::at([0.0, 0.0, 0.246]), 0.024, None, 28);
            // the fork holding the mirror
            for s in [-1.0f32, 1.0] {
                b.solid(Mat::Metal, rbox(&Frame::at([0.0, s * 0.098, 0.265]), [0.014, 0.006, 0.04], 0.004));
                b.solid(Mat::Trim, lathe(&Frame::along([0.0, s * 0.104, 0.30], [0.0, s, 0.0]), &[P(0.0, 0.0, true), P(0.0, 0.016, true), P(0.012, 0.016, false), P(0.014, 0.012, false), P(0.014, 0.0, true)], 16));
            }
            b.part = Part::Head;
            b.solid(Mat::Trim, rbox(&Frame::at([0.0, 0.0, -0.004]), [0.064, 0.064, 0.004], 0.003));
            b.decal(Mat::Mirror, rect(&Frame::ID, 0.06, 0.06, 0.004));
        }
        Kind::LedPar | Kind::CanPar => {
            let half = 0.135;
            b.bracket(half, ph);
            b.part = Part::Head;
            let beam = Frame { o: [0.0; 3], x: [0.0, 0.0, 1.0], y: [1.0, 0.0, 0.0], z: [0.0, 1.0, 0.0] };
            if k == Kind::LedPar {
                b.solid(Mat::Body, lathe(&beam, &[P(-0.1, 0.0, true), P(-0.1, 0.082, false), P(-0.094, 0.094, false), P(-0.08, 0.101, false), P(0.0, 0.104, false), P(0.07, 0.106, true), P(0.07, 0.0, true)], 40));
                // the heat sink behind, its fins as dark rings
                b.solid(Mat::Body, lathe(&beam, &[P(-0.135, 0.0, true), P(-0.135, 0.07, false), P(-0.131, 0.078, false), P(-0.12, 0.08, false), P(-0.095, 0.08, true), P(-0.095, 0.0, true)], 32));
                for i in 0..4 {
                    let z = -0.127 + i as f32 * 0.008;
                    b.decal(Mat::Trim, lathe(&Frame { o: [0.0, z, 0.0], ..beam }, &[P(0.0, 0.08 + LIFT, true), P(0.0035, 0.08 + LIFT, true)], 32));
                }
                b.solid(Mat::Trim, lathe(&beam, &[P(0.06, 0.0, true), P(0.06, 0.108, true), P(0.086, 0.113, false), P(0.095, 0.111, false), P(front, 0.102, true), P(front, 0.0, true)], 40));
                let face = Frame { o: [0.0, front, 0.0], ..beam };
                b.decal(Mat::Rubber, disc(&face, 0.1, 40));
                b.leds(&Frame { o: [0.0, front + LIFT, 0.0], ..beam }, &hex_spots(2, 0.033), 0.0115);
            } else {
                b.solid(Mat::Body, lathe(&beam, &[P(-0.13, 0.0, true), P(-0.13, 0.07, false), P(-0.122, 0.086, false), P(-0.105, 0.096, false), P(0.0, 0.1, false), P(0.085, 0.1, true), P(0.085, 0.0, true)], 40));
                // the lamp socket behind
                b.solid(Mat::Trim, lathe(&beam, &[P(-0.148, 0.0, true), P(-0.148, 0.032, false), P(-0.14, 0.04, false), P(-0.125, 0.04, true), P(-0.125, 0.0, true)], 24));
                // the gel frame across the front, the lens through it
                b.solid(Mat::Trim, rbox(&Frame::at([0.0, front - 0.007, 0.0]), [0.122, 0.0045, 0.122], 0.006));
                b.lens(&Frame { o: [0.0, front - 0.0025, 0.0], ..beam }, 0.085, Some(0.008), 40);
            }
            b.hubs(0.104, half - 0.0035, 0.024);
        }
        Kind::Bar(n) => {
            b.part = Part::Base;
            for x in [-0.38f32, 0.38] {
                b.solid(Mat::Trim, rbox(&Frame::at([x, 0.0, 0.004]), [0.022, 0.078, 0.004], 0.003));
                for s in [-1.0f32, 1.0] {
                    b.solid(Mat::Trim, rbox(&Frame::at([x, s * 0.071, ph / 2.0 + 0.012]), [0.018, 0.0035, ph / 2.0 + 0.006], 0.003));
                    b.solid(Mat::Rubber, lathe(&Frame::along([x, s * 0.0745, ph], [0.0, s, 0.0]), &[P(0.0, 0.0, true), P(0.0, 0.016, true), P(0.004, 0.018, false), P(0.012, 0.016, false), P(0.015, 0.0, false)], 16));
                }
            }
            b.part = Part::Head;
            let body = Frame::ID;
            b.solid(Mat::Body, rbox(&body, [0.49, 0.045, 0.04], 0.012));
            let fr = face(&body, 1, 1.0, 0.045, 0.0, 0.0);
            b.decal(Mat::Trim, rect(&fr, 0.47, 0.031, 0.01));
            let pitch = 0.92 / n as f32;
            let r = (pitch * 0.36).min(0.022);
            let spots: Vec<(f32, f32)> = (0..n).map(|i| ((i as f32 - (n as f32 - 1.0) / 2.0) * pitch, 0.0)).collect();
            b.leds(&Frame { o: add(fr.o, scale(fr.z, LIFT)), ..fr }, &spots, r);
            b.slats(&face(&body, 1, -1.0, 0.045, 0.0, 0.0), 24, 0.006, 0.05, 0.038);
            for s in [-1.0f32, 1.0] {
                b.solid(Mat::Trim, rbox(&Frame::at([s * 0.494, 0.0, 0.0]), [0.008, 0.047, 0.042], 0.008));
            }
        }
        Kind::Strobe => {
            let half = 0.23;
            b.bracket(half, ph);
            b.part = Part::Head;
            let body = Frame::ID;
            b.solid(Mat::Body, rbox(&body, [0.2, 0.07, 0.1], 0.02));
            let fr = face(&body, 1, 1.0, 0.07, 0.0, 0.0);
            b.decal(Mat::Trim, rect(&fr, 0.184, 0.086, 0.012));
            b.decal(Mat::Lens, rect(&Frame { o: add(fr.o, scale(fr.z, LIFT)), ..fr }, 0.168, 0.066, 0.006));
            b.decal(Mat::Hot, rect(&Frame { o: add(fr.o, scale(fr.z, 2.0 * LIFT)), ..fr }, 0.15, 0.011, 0.011));
            b.slats(&face(&body, 1, -1.0, 0.07, 0.0, 0.0), 9, 0.008, 0.13, 0.03);
            b.hubs(0.2, half - 0.0035, 0.026);
        }
        Kind::Laser => {
            b.bracket(0.115, ph);
            b.part = Part::Head;
            let body = Frame::ID;
            b.solid(Mat::Body, rbox(&body, [0.1, front, 0.055], 0.014));
            let fr = face(&body, 1, 1.0, front, 0.0, 0.0);
            b.decal(Mat::Trim, rect(&fr, 0.085, 0.042, 0.008));
            b.decal(Mat::Lens, rect(&Frame { o: add(fr.o, scale(fr.z, LIFT)), ..fr }, 0.032, 0.013, 0.004));
            b.decal(Mat::Hot, rect(&Frame { o: add(fr.o, scale(fr.z, 2.0 * LIFT)), ..fr }, 0.016, 0.005, 0.004));
            let top = face(&body, 2, 1.0, 0.055, 0.0, 0.0);
            b.slats(&Frame { x: top.y, y: scale(top.x, -1.0), ..top }, 9, 0.008, 0.14, 0.022);
            let back = face(&body, 1, -1.0, front, 0.0, 0.0);
            b.decal(Mat::Trim, rect(&back, 0.075, 0.035, 0.006));
            b.decal(Mat::Display, rect(&face(&body, 1, -1.0, front + LIFT, 0.03, 0.012), 0.02, 0.01, 0.002));
            b.decal(Mat::Chrome, disc(&face(&body, 1, -1.0, front + LIFT, -0.035, 0.0), 0.009, 16));
            b.hubs(0.1, 0.115 - 0.0035, 0.02);
        }
        Kind::Effect => {
            let half = 0.15;
            b.bracket(half, ph);
            b.part = Part::Head;
            let beam = Frame { o: [0.0; 3], x: [0.0, 0.0, 1.0], y: [1.0, 0.0, 0.0], z: [0.0, 1.0, 0.0] };
            b.solid(Mat::Body, lathe(&beam, &[P(-0.07, 0.0, false), P(-0.07, 0.1, false), P(-0.064, 0.118, false), P(-0.05, 0.128, false), P(0.0, 0.13, true), P(0.0, 0.0, true)], 40));
            // the dome of lenses
            let (rr, hh) = (0.118, 0.085);
            let mut dome = vec![P(-0.002, 0.0, true), P(-0.002, rr, true)];
            dome.extend((1..=10).map(|a| {
                let t = a as f32 / 10.0 * FRAC_PI_2;
                P(hh * t.sin(), rr * t.cos(), false)
            }));
            b.solid(Mat::Glass, lathe(&beam, &dome, 40));
            let mut spots = vec![(0.0f32, 0.0f32)];
            spots.extend((0..6).map(|i| (50f32.to_radians(), i as f32 / 6.0 * TAU)));
            spots.extend((0..10).map(|i| (80f32.to_radians(), (i as f32 + 0.5) / 10.0 * TAU)));
            let place = |&(phi, th): &(f32, f32), lift: f32| {
                let (s, c) = (phi.sin(), phi.cos());
                let p = [rr * s * th.cos(), rr * s * th.sin(), hh * c];
                let n = norm([s * th.cos() / rr, s * th.sin() / rr, c / hh]);
                let f = Frame::along(add(p, scale(n, lift)), n);
                Frame { o: beam.point(f.o), x: beam.dir(f.x), y: beam.dir(f.y), z: beam.dir(f.z) }
            };
            for s in &spots {
                b.decal(Mat::Lens, disc(&place(s, 0.0), 0.017, 14));
            }
            for s in &spots {
                b.decal(Mat::Hot, disc(&place(s, LIFT), 0.008, 10));
            }
            b.hubs(0.13, half - 0.0035, 0.024);
        }
        Kind::Fog => {
            b.part = Part::Head;
            let body = Frame::ID;
            b.solid(Mat::Body, rbox(&body, [0.12, 0.2, 0.095], 0.022));
            let fr = face(&body, 1, 1.0, 0.2, 0.0, 0.0);
            b.decal(Mat::Trim, rect(&fr, 0.09, 0.07, 0.01));
            let side = face(&body, 0, 1.0, 0.12, -0.02, 0.0);
            b.decal(Mat::Trim, rect(&side, 0.11, 0.055, 0.012));
            b.decal(Mat::Glass, rect(&Frame { o: add(side.o, scale(side.z, LIFT)), ..side }, 0.1, 0.045, 0.008));
            b.slats(&face(&body, 0, -1.0, 0.12, 0.0, 0.0), 10, 0.008, 0.11, 0.025);
            let back = face(&body, 1, -1.0, 0.2, 0.0, 0.02);
            b.decal(Mat::Trim, rect(&back, 0.06, 0.03, 0.006));
            b.decal(Mat::Display, rect(&Frame { o: add(back.o, scale(back.z, LIFT)), ..back }, 0.025, 0.012, 0.002));
            for x in [-0.085f32, 0.085] {
                for y in [-0.15f32, 0.15] {
                    let f = Frame { o: [x, y, -0.095], x: [1.0, 0.0, 0.0], y: [0.0, -1.0, 0.0], z: [0.0, 0.0, -1.0] };
                    b.solid(Mat::Rubber, lathe(&f, &[P(0.0, 0.0, true), P(0.0, 0.018, true), P(0.012, 0.016, false), P(0.015, 0.0, true)], 14));
                }
            }
            // the handle
            for s in [-1.0f32, 1.0] {
                b.solid(Mat::Trim, rbox(&Frame::at([0.0, s * 0.1, 0.112]), [0.012, 0.01, 0.02], 0.005));
            }
            b.solid(Mat::Trim, rbox(&Frame::at([0.0, 0.0, 0.135]), [0.014, 0.112, 0.008], 0.007));
            // the nozzle
            let beam = Frame { o: [0.0; 3], x: [0.0, 0.0, 1.0], y: [1.0, 0.0, 0.0], z: [0.0, 1.0, 0.0] };
            b.solid(Mat::Metal, lathe(&beam, &[P(0.2, 0.0, true), P(0.2, 0.034, true), P(0.214, 0.034, false), P(0.226, 0.024, false), P(front, 0.019, true), P(front, 0.0, true)], 24));
            b.decal(Mat::Rubber, disc(&Frame { o: [0.0, front, 0.0], ..beam }, 0.011, 16));
        }
    }
    b.model
}

/// Rubber feet under a base, at (±x, ±y), from height `z`.
fn feet(b: &mut Builder, x: f32, y: f32, z: f32) {
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            b.solid(Mat::Rubber, lathe(&Frame::at([sx * x, sy * y, z]), &[P(0.0, 0.0, true), P(0.0, 0.016, true), P(0.008, 0.015, false), P(0.01, 0.0, true)], 14));
        }
    }
}

/// A moving head's base: x towards its front (the display), y across, z up.
fn head_base(b: &mut Builder) {
    b.part = Part::Base;
    let body = Frame::at([0.0, 0.0, 0.062]);
    b.solid(Mat::Body, rbox(&body, [0.125, 0.165, 0.054], 0.024));
    let fr = face(&body, 0, 1.0, 0.125, -0.005, 0.002);
    b.decal(Mat::Trim, rect(&fr, 0.1, 0.028, 0.008));
    let on = |a: f32, bb: f32| face(&body, 0, 1.0, 0.125 + LIFT, a, bb);
    b.decal(Mat::Display, rect(&on(0.035, 0.002), 0.042, 0.017, 0.003));
    for i in 0..4 {
        b.decal(Mat::Chrome, disc(&on(-0.03 - i as f32 * 0.018, 0.002), 0.0055, 14));
    }
    // handles in the sides, vents in the back
    for s in [-1.0, 1.0] {
        b.decal(Mat::Trim, rect(&face(&body, 1, s, 0.165, 0.0, 0.004), 0.065, 0.013, 0.013));
    }
    b.slats(&face(&body, 0, -1.0, 0.125, 0.0, 0.0), 11, 0.007, 0.05, 0.022);
    feet(b, 0.095, 0.13, 0.0);
    // the top, where the yoke turns
    b.solid(Mat::Trim, rbox(&Frame::at([0.0, 0.0, 0.118]), [0.108, 0.148, 0.004], 0.004));
    b.solid(Mat::Trim, lathe(&Frame::at([0.0, 0.0, 0.12]), &[P(0.0, 0.0, true), P(0.0, 0.082, true), P(0.009, 0.078, true), P(0.009, 0.0, true)], 36));
}

/// A moving head's yoke: arms either side (x) up to the tilt axis at `ph`.
fn head_yoke(b: &mut Builder, ph: f32) {
    b.part = Part::Yoke;
    b.solid(Mat::Body, rbox(&Frame::at([0.0, 0.0, 0.147]), [0.158, 0.056, 0.018], 0.014));
    for s in [-1.0f32, 1.0] {
        let x = s * 0.141;
        let arm = Frame { o: [x, 0.0, 0.0], x: [0.0, 1.0, 0.0], y: [0.0, 0.0, 1.0], z: [1.0, 0.0, 0.0] };
        let mut poly = vec![(-0.056, 0.132), (0.056, 0.132)];
        poly.extend((0..24).map(|k| {
            let a = k as f32 / 24.0 * TAU;
            (0.046 * a.cos(), ph + 0.046 * a.sin())
        }));
        b.solid(Mat::Body, prism(&arm, &poly, -0.016, 0.016));
        // the tilt motor's cover outside the arm
        let cap = Frame::along([x + s * 0.016, 0.0, ph], [s, 0.0, 0.0]);
        b.solid(Mat::Trim, lathe(&cap, &[P(0.0, 0.0, true), P(0.0, 0.034, true), P(0.004, 0.034, false), P(0.007, 0.031, false), P(0.008, 0.0, true)], 28));
        b.decal(Mat::Chrome, ring(&Frame { o: add(cap.o, scale(cap.z, 0.008)), ..cap }, 0.012, 0.02, 24));
    }
}

// ----------------------------------------------------------------- things in the room

/// The meshes of a thing in the room (`props::Prop`), in the room's coordinates: one convex piece per part (a table's
/// top and legs, a sofa's cushions), each with its colour (`Finish::colour` of `Prop::colour`; `mat` is unused).
/// Upholstered parts (`Finish::Soft`) get rounder edges. Both 3D views draw these; kept for the things drawn lately.
pub fn prop_pieces(p: &crate::props::Prop) -> Arc<Vec<(Piece, [u8; 3])>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Vec<(Piece, [u8; 3])>>>>> = OnceLock::new();
    let key = format!("{p:?}");
    let mut c = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = c.get(&key) {
        return v.clone();
    }
    // (a thing being dragged or sized makes a new one every frame)
    if c.len() > 200 {
        c.clear();
    }
    let v = Arc::new(build_prop(p));
    c.insert(key, v.clone());
    v
}

fn build_prop(p: &crate::props::Prop) -> Vec<(Piece, [u8; 3])> {
    use crate::props::{Finish, Unit};
    p.parts()
        .iter()
        .map(|q| {
            let small = q.half.iter().copied().fold(f32::MAX, f32::min);
            let soft = q.finish == Finish::Soft;
            let mesh = match q.unit {
                Unit::Cube => {
                    let f = Frame { o: q.mid, x: q.turned([1.0, 0.0, 0.0]), y: q.turned([0.0, 1.0, 0.0]), z: q.turned([0.0, 0.0, 1.0]) };
                    // books are many: sharp boxes
                    let r = if soft {
                        (small * 0.5).min(0.05)
                    } else if matches!(q.finish, Finish::Book(_)) {
                        0.0
                    } else {
                        (small * 0.3).min(0.012)
                    };
                    rbox(&f, q.half, r)
                }
                Unit::Ball | Unit::Tube | Unit::Disc => {
                    // leaves are many and small: fewer steps round them
                    let leaf = matches!(q.finish, Finish::Leaf | Finish::DarkLeaf) && q.unit == Unit::Ball;
                    let steps = if leaf { 6 } else { 14 };
                    let outline: Vec<P> = if q.unit == Unit::Ball {
                        (0..=steps)
                            .map(|k| {
                                let a = k as f32 / steps as f32 * std::f32::consts::PI;
                                P(-a.cos(), a.sin(), false)
                            })
                            .collect()
                    } else if soft {
                        // a padded top: its rim rounded over about 2 cm (worked out in the unit shape's own scale)
                        let r = (q.half[2] * 0.8).min(0.02);
                        let (rz, rr) = ((r / q.half[2].max(1e-4)).min(1.0), (r / q.half[0].min(q.half[1]).max(1e-4)).min(0.5));
                        let mut v = vec![P(-1.0, 0.0, true), P(-1.0, 1.0, true)];
                        v.extend((0..=4).map(|k| {
                            let a = k as f32 / 4.0 * std::f32::consts::FRAC_PI_2;
                            P(1.0 - rz + rz * a.sin(), 1.0 - rr + rr * a.cos(), false)
                        }));
                        v.push(P(1.0, 0.0, false));
                        v
                    } else {
                        vec![P(-1.0, 0.0, true), P(-1.0, 1.0, true), P(1.0, 1.0, true), P(1.0, 0.0, true)]
                    };
                    // a disc is a tube turned to face its own front: the lathe's axis along y
                    let axis = if q.unit == Unit::Disc { Frame { y: [0.0, 0.0, 1.0], z: [0.0, 1.0, 0.0], ..Frame::ID } } else { Frame::ID };
                    let mut m = lathe(&axis, &outline, if leaf { 8 } else if small < 0.05 { 16 } else { 32 });
                    // stretched to the part's size and turned with it
                    for v in m.pos.iter_mut() {
                        *v = q.point(*v);
                    }
                    for n in m.nor.iter_mut() {
                        *n = norm(q.turned([n[0] / q.half[0].max(1e-4), n[1] / q.half[1].max(1e-4), n[2] / q.half[2].max(1e-4)]));
                    }
                    m.fix()
                }
            };
            (Piece { part: Part::Base, mat: Mat::Body, decal: q.decal(), pos: mesh.pos, nor: mesh.nor, tri: mesh.tri }, q.finish.colour(p.colour))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [Kind; 10] = [Kind::SpotHead, Kind::WashHead, Kind::Scanner, Kind::LedPar, Kind::CanPar, Kind::Bar(8), Kind::Strobe, Kind::Laser, Kind::Effect, Kind::Fog];

    #[test]
    fn every_model_is_whole() {
        for k in KINDS {
            let m = model(k);
            assert!(!m.pieces.is_empty(), "{k:?}");
            assert!(!m.pieces[0].decal, "{k:?}: a decal needs a solid under it");
            for p in &m.pieces {
                assert_eq!(p.pos.len(), p.nor.len());
                assert!(p.tri.iter().all(|t| t.iter().all(|&i| (i as usize) < p.pos.len())), "{k:?}");
                assert!(p.nor.iter().all(|n| (dot(*n, *n) - 1.0).abs() < 1e-3), "{k:?}: unit normals");
                assert!(p.pos.iter().all(|q| q.iter().all(|c| c.is_finite() && c.abs() < 0.6)), "{k:?}: within a metre");
            }
        }
    }

    #[test]
    fn solids_face_outwards() {
        // every solid's triangles turn away from its middle (they are convex)
        for k in KINDS {
            for p in model(k).pieces.iter().filter(|p| !p.decal) {
                let mid = scale(p.pos.iter().fold([0.0; 3], |a, q| add(a, *q)), 1.0 / p.pos.len() as f32);
                for t in &p.tri {
                    let [a, b, c] = t.map(|i| p.pos[i as usize]);
                    let n = cross(sub(b, a), sub(c, a));
                    let centre = scale(add(add(a, b), c), 1.0 / 3.0);
                    assert!(dot(n, sub(centre, mid)) >= -1e-9, "{k:?} {:?}", p.mat);
                }
            }
        }
    }

    #[test]
    fn things_in_the_room_are_whole_and_face_outwards() {
        for (_, _, mut q) in crate::props::presets() {
            q.pos = [1.0, -0.5, 0.2];
            q.turn = 30.0;
            let pieces = prop_pieces(&q);
            assert_eq!(pieces.len(), q.parts().len());
            for (p, _) in pieces.iter() {
                assert!(p.nor.iter().all(|n| (dot(*n, *n) - 1.0).abs() < 1e-3), "{}: unit normals", q.name);
                let mid = scale(p.pos.iter().fold([0.0; 3], |a, v| add(a, *v)), 1.0 / p.pos.len() as f32);
                for t in &p.tri {
                    let [a, b, c] = t.map(|i| p.pos[i as usize]);
                    let centre = scale(add(add(a, b), c), 1.0 / 3.0);
                    assert!(dot(cross(sub(b, a), sub(c, a)), sub(centre, mid)) >= -1e-9, "{}", q.name);
                }
                // inside the thing's own box
                assert!(p.pos.iter().all(|v| v[2] >= 0.2 - 1e-3 && v[2] <= 0.2 + q.size[2] + 1e-3), "{}", q.name);
            }
        }
    }

    #[test]
    fn the_lens_is_where_the_beam_starts() {
        // a fixed light's lens is at the front of its body (`pivot`), where the beam is drawn from
        for k in [Kind::LedPar, Kind::CanPar, Kind::Bar(8), Kind::Strobe, Kind::Laser, Kind::Fog] {
            let front = pivot(k.body()).1;
            let m = model(k);
            let far = m.pieces.iter().filter(|p| p.part == Part::Head).flat_map(|p| p.pos.iter()).map(|q| q[1]).fold(f32::MIN, f32::max);
            assert!((far - front).abs() < 0.006, "{k:?}: front {far} vs {front}");
        }
    }

    #[test]
    fn frames_are_square() {
        let m = Mount::default();
        for k in KINDS {
            for f in frames(k, [0.5, 0.2, 0.0], &m, norm([0.3, 0.6, 0.5]), 40.0) {
                for (a, b) in [(f.x, f.y), (f.y, f.z), (f.x, f.z)] {
                    assert!(dot(a, b).abs() < 1e-4, "{k:?}");
                }
                assert!(dot(cross(f.x, f.y), f.z) > 0.999, "{k:?}: right-handed");
            }
        }
    }

    #[test]
    fn kinds_from_the_fixture() {
        use crate::fixture::ChannelDef;
        let ch = |role| ChannelDef { role, ..Default::default() };
        let mut d = FixtureDef { model: "LED Bar".into(), ..Default::default() };
        d.channels = (0..6).map(|i| ch([ChannelRole::Red, ChannelRole::Green, ChannelRole::Blue][i % 3])).collect();
        assert_eq!(Kind::of(&d), Kind::Bar(3));
        d.model = "Par 64".into();
        assert_eq!(Kind::of(&d), Kind::LedPar);
        d.channels = vec![ch(ChannelRole::Intensity)];
        assert_eq!(Kind::of(&d), Kind::CanPar);
        d.channels = vec![ch(ChannelRole::Pan), ch(ChannelRole::Tilt), ch(ChannelRole::Red), ch(ChannelRole::Green), ch(ChannelRole::Blue)];
        assert_eq!(Kind::of(&d), Kind::WashHead);
    }
}
