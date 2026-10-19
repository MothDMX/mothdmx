//! Movement for moving heads: a library of patterns (built in, and drawn by the user), the settings that shape them
//! (`MoveFx`: size, stretch, rotation, speed, direction, spread over several lights, mirroring), keep-out areas a
//! light must never point into (`Zone`, enforced on the final output by `guard`), and baking a movement into a
//! scene (`bake`) so it can go into shows.
//!
//! Patterns are drawn in -1..1 with y down, like the "seen from above" disc (`beam::Disc`): the light goes round the
//! pattern in real angles round where it points (`beam::ShapeRun`), so it looks the same on a wall or the ceiling.
//! Keep-out areas live on each light's own disc at a fixed scale (`ZONE_EDGE`), front at the top, so an area drawn
//! once means the same part of the room for every light that shares it.

use crate::beam::{self, Disc, Range, ShapeRun, Vec3};
use crate::engine::Engine;
use crate::fixture::{ChannelRole, FixtureDef, Mount, PatchedFixture, Zone};
use crate::sequence::{ChannelMode, Sequence, Step, StepValue};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

/// Built-in patterns: (name, group). The first six are the classic shapes, in their usual order (the classic Pan/Tilt
/// window lists those).
pub const BUILTINS: [(&str, &str); 25] = [
    ("Square", "Classic"),
    ("Circle", "Classic"),
    ("Figure 8", "Classic"),
    ("Line ↔", "Classic"),
    ("Line ↕", "Classic"),
    ("Triangle", "Classic"),
    ("Infinity", "Classic"),
    ("Diamond", "Classic"),
    ("Ellipse", "Classic"),
    ("Bowtie", "Classic"),
    ("Star", "Fancy"),
    ("Spiral", "Fancy"),
    ("Flower", "Fancy"),
    ("Clover", "Fancy"),
    ("Heart", "Fancy"),
    ("Spirograph", "Fancy"),
    ("Hexagon", "Fancy"),
    ("Wave", "Sweeps"),
    ("Zigzag", "Sweeps"),
    ("Scan", "Sweeps"),
    ("Bounce", "Sweeps"),
    ("Pendulum", "Sweeps"),
    ("Searchlight", "Sweeps"),
    ("Nod", "Sweeps"),
    ("Wander", "Sweeps"),
];

/// -1 at 0, 1 at 0.5, -1 at 1 (a triangle wave over one round).
fn tri(u: f32) -> f32 {
    1.0 - 4.0 * (u.rem_euclid(1.0) - 0.5).abs()
}

/// The point `phase` (0..1) along a closed polygon.
fn polygon(pts: &[(f32, f32)], phase: f32) -> (f32, f32) {
    let n = pts.len();
    let q = phase.rem_euclid(1.0) * n as f32;
    let k = (q as usize).min(n - 1);
    let f = q - k as f32;
    let (a, b) = (pts[k], pts[(k + 1) % n]);
    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
}

/// Built-in pattern `i` at `phase` (one round = 0..1), in -1..1 with y down.
pub fn builtin_point(i: usize, phase: f32) -> (f32, f32) {
    let p = phase.rem_euclid(1.0);
    let a = p * TAU;
    let regular = |n: usize, step: usize| -> Vec<(f32, f32)> {
        (0..n).map(|k| {
            let t = (k * step) as f32 / n as f32 * TAU - PI / 2.0;
            (t.cos(), t.sin())
        })
        .collect()
    };
    match i {
        0..=5 => beam::shape_point(i, p),
        6 => {
            let s = a.sin();
            (a.cos() / (1.0 + s * s), 1.4 * s * a.cos() / (1.0 + s * s))
        }
        7 => polygon(&[(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)], p),
        8 => (a.cos(), 0.55 * a.sin()),
        9 => polygon(&[(-1.0, -1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, 1.0)], p),
        10 => polygon(&regular(5, 2), p),
        11 => {
            let r = 1.0 - (2.0 * p - 1.0).abs();
            (r * (4.0 * a).cos(), r * (4.0 * a).sin())
        }
        12 => ((5.0 * a).cos() * a.cos(), (5.0 * a).cos() * a.sin()),
        13 => ((2.0 * a).cos() * a.cos(), (2.0 * a).cos() * a.sin()),
        14 => {
            let s = a.sin();
            let y = 13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos();
            (s * s * s, -(y + 2.54) / 14.47)
        }
        15 => {
            let t = a * 3.0;
            ((2.0 * t.cos() + 5.0 * (2.0 / 3.0 * t).cos()) / 7.0, (2.0 * t.sin() - 5.0 * (2.0 / 3.0 * t).sin()) / 7.0)
        }
        16 => polygon(&regular(6, 1), p),
        17 => (a.sin(), 0.45 * (5.0 * a).sin()),
        18 => (tri(p), 0.6 * tri(6.0 * p)),
        19 => ((5.0 * a).sin(), 0.9 * tri(p)),
        20 => (tri(p), 0.8 - 1.6 * (6.0 * PI * p).sin().abs()),
        21 => {
            let swing = 0.9f32;
            let ang = swing * a.sin();
            (ang.sin() / swing.sin(), 1.0 - 2.0 * (1.0 - ang.cos()) / (1.0 - swing.cos()))
        }
        22 => (a.sin(), 0.15 * (2.0 * a).cos()),
        23 => (0.15 * (2.0 * a).sin(), a.sin()),
        _ => (
            0.6 * (a + 0.5).sin() + 0.3 * (3.0 * a + 1.3).sin() + 0.1 * (5.0 * a + 2.1).sin(),
            0.55 * (2.0 * a + 2.2).sin() + 0.35 * (3.0 * a + 0.4).sin() + 0.1 * (7.0 * a + 1.0).sin(),
        ),
    }
}

/// A pattern drawn by the user: points in -1..1 (y down), gone round in a loop or (open) there and back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub name: String,
    pub points: Vec<[f32; 2]>,
    #[serde(default = "yes")]
    pub closed: bool,
    /// Rounded corners (a smooth curve through the points).
    #[serde(default)]
    pub smooth: bool,
}

fn yes() -> bool {
    true
}

impl Pattern {
    /// A pattern from a drawing (any scale): centred, scaled to -1..1, evened out to `n` points along its length.
    pub fn from_drawing(name: &str, raw: &[[f32; 2]], closed: bool, smooth: bool) -> Option<Pattern> {
        if raw.len() < 2 {
            return None;
        }
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in raw {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let half = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / 2.0).max(1e-6);
        let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let norm: Vec<[f32; 2]> = raw.iter().map(|p| [(p[0] - mid[0]) / half, (p[1] - mid[1]) / half]).collect();
        let draft = Pattern { name: name.into(), points: norm, closed, smooth: false };
        // even spacing makes the speed even all the way round; a few clicked points stay as they are
        let n = if raw.len() <= 12 { raw.len() } else { 48 };
        let points = if raw.len() <= 12 {
            draft.points.clone()
        } else {
            (0..n).map(|k| {
                let (x, y) = draft.walk(k as f32 / if closed { n as f32 } else { (n - 1) as f32 });
                [x, y]
            })
            .collect()
        };
        Some(Pattern { name: name.into(), points, closed, smooth })
    }

    /// The point `u` (0..1) of the way along the path (by length).
    fn walk(&self, u: f32) -> (f32, f32) {
        let mut pts: Vec<[f32; 2]> = self.points.clone();
        if self.closed {
            pts.push(self.points[0]);
        }
        let seg: Vec<f32> = pts.windows(2).map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt()).collect();
        let total: f32 = seg.iter().sum::<f32>().max(1e-6);
        let mut d = u.clamp(0.0, 1.0) * total;
        for (k, &l) in seg.iter().enumerate() {
            if d <= l || k == seg.len() - 1 {
                let f = if l > 0.0 { (d / l).clamp(0.0, 1.0) } else { 0.0 };
                if self.smooth {
                    // Catmull-Rom through the neighbours
                    let at = |j: isize| -> [f32; 2] {
                        let m = pts.len() as isize - if self.closed { 1 } else { 0 };
                        let j = if self.closed { j.rem_euclid(m) } else { j.clamp(0, pts.len() as isize - 1) };
                        pts[j as usize]
                    };
                    let (p0, p1, p2, p3) = (at(k as isize - 1), at(k as isize), at(k as isize + 1), at(k as isize + 2));
                    let t = f;
                    let c = |i: usize| {
                        0.5 * (2.0 * p1[i] + (-p0[i] + p2[i]) * t + (2.0 * p0[i] - 5.0 * p1[i] + 4.0 * p2[i] - p3[i]) * t * t + (-p0[i] + 3.0 * p1[i] - 3.0 * p2[i] + p3[i]) * t * t * t)
                    };
                    return (c(0), c(1));
                }
                let (a, b) = (pts[k], pts[k + 1]);
                return (a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f);
            }
            d -= l;
        }
        (pts[0][0], pts[0][1])
    }

    /// The point `phase` rounds in: round the loop, or there and back along an open path.
    pub fn point(&self, phase: f32) -> (f32, f32) {
        if self.points.is_empty() {
            return (0.0, 0.0);
        }
        if self.points.len() == 1 {
            return (self.points[0][0], self.points[0][1]);
        }
        let p = phase.rem_euclid(1.0);
        self.walk(if self.closed { p } else { 1.0 - (2.0 * p - 1.0).abs() })
    }
}

/// Which pattern: built in, or one of the location's own (`Show::patterns`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatternRef {
    Builtin(usize),
    Custom(usize),
}

impl PatternRef {
    pub fn name(self, customs: &[Pattern]) -> String {
        match self {
            PatternRef::Builtin(i) => BUILTINS.get(i).map(|b| b.0).unwrap_or("?").to_string(),
            PatternRef::Custom(i) => customs.get(i).map(|p| p.name.clone()).unwrap_or_else(|| "(gone)".into()),
        }
    }

    pub fn point(self, customs: &[Pattern], phase: f32) -> (f32, f32) {
        match self {
            PatternRef::Builtin(i) => builtin_point(i, phase),
            PatternRef::Custom(i) => customs.get(i).map(|p| p.point(phase)).unwrap_or((0.0, 0.0)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Forward,
    Backward,
    BackAndForth,
}

/// A movement: a pattern and how it goes round.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveFx {
    pub pattern: PatternRef,
    /// Degrees from the middle of the pattern to its edge.
    pub size: f32,
    /// One round, in ms.
    pub round_ms: u32,
    /// Stretch left-right and up-down (1 = as drawn).
    pub width: f32,
    pub height: f32,
    /// Turn the pattern, degrees clockwise.
    pub rotate: f32,
    pub dir: Direction,
    /// 0: every light at the same point; 1: spread evenly round the pattern.
    pub spread: f32,
    /// Every other light goes the mirror way (left-right).
    pub mirror: bool,
}

impl Default for MoveFx {
    fn default() -> Self {
        MoveFx { pattern: PatternRef::Builtin(1), size: 30.0, round_ms: 4000, width: 1.0, height: 1.0, rotate: 0.0, dir: Direction::Forward, spread: 0.0, mirror: false }
    }
}

impl MoveFx {
    /// Rounds a "back and forth" movement needs to come back to where it started.
    pub fn cycle(&self) -> f32 {
        if self.dir == Direction::BackAndForth {
            2.0
        } else {
            1.0
        }
    }

    /// Light `i` of `n`'s point of the pattern, `rounds` in: direction, spread, stretch, rotation, mirror.
    pub fn point(&self, customs: &[Pattern], i: usize, n: usize, rounds: f32) -> (f32, f32) {
        let ph = match self.dir {
            Direction::Forward => rounds,
            Direction::Backward => -rounds,
            Direction::BackAndForth => {
                let u = rounds.rem_euclid(2.0);
                if u > 1.0 {
                    2.0 - u
                } else {
                    u
                }
            }
        };
        let offset = if n > 1 { self.spread * i as f32 / n as f32 } else { 0.0 };
        let (x, y) = self.pattern.point(customs, ph + offset);
        let (x, y) = (x * self.width, y * self.height);
        let (s, c) = self.rotate.to_radians().sin_cos();
        let (x, y) = (x * c - y * s, x * s + y * c);
        if self.mirror && i % 2 == 1 {
            (-x, y)
        } else {
            (x, y)
        }
    }
}

// ----------------------------------------------------------------- keep-out areas

/// Keep-out areas are drawn on a light's disc with 180° at the rim (straight out of the top in the middle, level at
/// 0.5, straight down / up at the rim).
pub const ZONE_EDGE: f32 = 180.0;

/// The keep-out presets: the half of the room a wall takes, or "not past level".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    WallBehind,
    WallLeft,
    WallRight,
    WallInFront,
    PastLevel,
}

impl Preset {
    pub const ALL: [Preset; 5] = [Preset::WallBehind, Preset::WallLeft, Preset::WallRight, Preset::WallInFront, Preset::PastLevel];

    /// The room's wall it is (the wall presets), as you face the front of the room.
    pub fn wall_name(self) -> &'static str {
        match self {
            Preset::WallBehind => "back wall",
            Preset::WallLeft => "left wall",
            Preset::WallRight => "right wall",
            Preset::WallInFront => "front wall",
            Preset::PastLevel => "",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Preset::WallBehind => "Wall behind it",
            Preset::WallLeft => "Wall on its left",
            Preset::WallRight => "Wall on its right",
            Preset::WallInFront => "Wall in front",
            Preset::PastLevel => "Not past level",
        }
    }

    pub fn zone(self) -> Zone {
        let half = |a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]| Zone::Area(vec![a, b, c, d]);
        match self {
            Preset::WallBehind => half([-1.2, 0.0], [1.2, 0.0], [1.2, 1.2], [-1.2, 1.2]),
            Preset::WallInFront => half([-1.2, -1.2], [1.2, -1.2], [1.2, 0.0], [-1.2, 0.0]),
            Preset::WallLeft => half([-1.2, -1.2], [0.0, -1.2], [0.0, 1.2], [-1.2, 1.2]),
            Preset::WallRight => half([0.0, -1.2], [1.2, -1.2], [1.2, 1.2], [0.0, 1.2]),
            Preset::PastLevel => Zone::Beyond(90.0),
        }
    }
}

/// The room's walls a light is up against: the wall presets on its keep-out list. It never shines at them (nor along
/// the floor or ceiling past itself towards them).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Against {
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub front: bool,
}

impl Against {
    pub const WALLS: [Preset; 4] = [Preset::WallBehind, Preset::WallLeft, Preset::WallRight, Preset::WallInFront];

    pub fn of(zones: &[Zone]) -> Against {
        let has = |p: Preset| zones.contains(&p.zone());
        Against { back: has(Preset::WallBehind), left: has(Preset::WallLeft), right: has(Preset::WallRight), front: has(Preset::WallInFront) }
    }

    pub fn any(self) -> bool {
        self.back || self.left || self.right || self.front
    }

    /// Whether room point `p` is past a light at `head` towards a wall it is up against (with half a metre to spare).
    pub fn cuts(self, head: [f32; 3], p: [f32; 3]) -> bool {
        (self.back && p[1] < head[1] + 0.5)
            || (self.front && p[1] > head[1] - 0.5)
            || (self.left && p[0] < head[0] + 0.5)
            || (self.right && p[0] > head[0] - 0.5)
    }
}

/// The room's wall nearest to `pos` (as the wall preset) and how far it is, in metres.
pub fn nearest_wall(st: &crate::show::Stage, pos: [f32; 3]) -> (Preset, f32) {
    let (w, d) = (st.width / 2.0, st.depth / 2.0);
    let all = [(Preset::WallBehind, pos[1] + d), (Preset::WallInFront, d - pos[1]), (Preset::WallLeft, pos[0] + w), (Preset::WallRight, w - pos[0])];
    all.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).map(|(p, m)| (p, m.max(0.0))).unwrap_or((Preset::WallBehind, 0.0))
}

/// Turn a light being up against `wall` on or off (`on`).
pub fn set_against(zones: &mut Vec<Zone>, wall: Preset, on: bool) {
    let z = wall.zone();
    zones.retain(|x| *x != z);
    if on {
        zones.push(z);
    }
}

fn inside(poly: &[[f32; 2]], p: (f32, f32)) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > p.1) != (b[1] > p.1) && p.0 < (b[0] - a[0]) * (p.1 - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

fn nearest_edge(poly: &[[f32; 2]], p: (f32, f32)) -> (f32, f32) {
    let n = poly.len();
    let mut best = (p, f32::MAX);
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx * dx + dy * dy;
        let t = if l > 0.0 { (((p.0 - a[0]) * dx + (p.1 - a[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
        let q = (a[0] + dx * t, a[1] + dy * t);
        let d = (q.0 - p.0).powi(2) + (q.1 - p.1).powi(2);
        if d < best.1 {
            best = (q, d);
        }
    }
    best.0
}

/// Whether disc point `p` (`ZONE_EDGE` scale) is in a keep-out area.
pub fn in_zones(zones: &[Zone], p: (f32, f32)) -> bool {
    zones.iter().any(|z| match z {
        Zone::Area(poly) => poly.len() >= 3 && inside(poly, p),
        Zone::Beyond(deg) => p.0.hypot(p.1) * ZONE_EDGE > *deg,
    })
}

/// Disc point `p` moved out of the keep-out areas, onto the nearest edge (None when it was fine).
pub fn clear_of(zones: &[Zone], p: (f32, f32)) -> Option<(f32, f32)> {
    if !in_zones(zones, p) {
        return None;
    }
    let mut q = p;
    for _ in 0..6 {
        let Some(z) = zones.iter().find(|z| in_zones(std::slice::from_ref(*z), q)) else { break };
        q = match z {
            Zone::Area(poly) => {
                let e = nearest_edge(poly, q);
                // a little past the edge, so it is clearly out
                let (dx, dy) = (e.0 - q.0, e.1 - q.1);
                let l = dx.hypot(dy).max(1e-6);
                (e.0 + dx / l * 0.004, e.1 + dy / l * 0.004)
            }
            Zone::Beyond(deg) => {
                let r = q.0.hypot(q.1).max(1e-6);
                let k = (deg / ZONE_EDGE - 0.002) / r;
                (q.0 * k, q.1 * k)
            }
        };
    }
    Some(q)
}

/// A light's direction `d` moved out of its keep-out areas onto the nearest edge (None when it was fine).
pub fn keep_out(m: &Mount, zones: &[Zone], d: Vec3) -> Option<Vec3> {
    if zones.is_empty() {
        return None;
    }
    let disc = Disc::mounted(ZONE_EDGE, m);
    let p = disc.point(d);
    clear_of(zones, p).map(|q| {
        let r = q.0.hypot(q.1);
        let q = if r > 1.0 { (q.0 / r, q.1 / r) } else { q };
        disc.direction(q)
    })
}

/// Pan/tilt angles `a` of a light, kept out of its areas (the nearest way it can reach).
pub fn keep_out_angles(m: &Mount, zones: &[Zone], r: Range, a: (f32, f32)) -> (f32, f32) {
    match keep_out(m, zones, beam::direction(a)) {
        Some(d) => beam::aim(d, r, a),
        None => a,
    }
}

/// The engine's last word on a fixture with keep-out areas: its pan and tilt in `out` moved out of them.
pub fn guard(f: &PatchedFixture, def: &FixtureDef, out: &mut [u8]) {
    let (Some(pc), Some(tc)) = (def.find(ChannelRole::Pan), def.find(ChannelRole::Tilt)) else { return };
    let (pf, tf) = (def.find(ChannelRole::PanFine), def.find(ChannelRole::TiltFine));
    let get = |c: usize, fine: Option<usize>| ((out[f.slot(c)] as u32) << 8 | fine.map(|x| out[f.slot(x)] as u32).unwrap_or(0)) as f32 / 65535.0;
    let r = Range::of(def);
    let a = r.angles((get(pc, pf), get(tc, tf)));
    let b = keep_out_angles(&f.mount, &f.keep_out, r, a);
    if b == a {
        return;
    }
    let pos = r.positions(b);
    for (v, c, fine) in [(pos.0, pc, pf), (pos.1, tc, tf)] {
        let t = (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
        out[f.slot(c)] = (t >> 8) as u8;
        if let Some(x) = fine {
            out[f.slot(x)] = (t & 0xFF) as u8;
        }
    }
}

// ----------------------------------------------------------------- baking into a scene

/// The movement of lights `ids` (in this order: spread and mirror follow it) as a scene: `steps` per round (twice
/// for "back and forth"), each fading into the next so they glide. Only pan and tilt are recorded, so the scene can
/// go over colour scenes (a "Moves" track in a show). Each light goes round where it points now, staying out of its
/// keep-out areas. `centre(id)` can say where a light's pattern goes round (pan/tilt 0..1) when that isn't where it
/// points now (a pattern is running).
pub fn bake(e: &Engine, ids: &[u32], fx: &MoveFx, steps: usize, name: &str, centre: &dyn Fn(u32) -> Option<(f32, f32)>) -> Sequence {
    let customs = &e.show.patterns;
    let n_steps = ((steps.max(4) as f32) * fx.cycle()) as usize;
    let step_ms = ((fx.round_ms as f32 * fx.cycle()) / n_steps as f32).round().max(20.0) as u32;
    let mut seq = Sequence::new(name, (0..n_steps).map(|_| Step { scene_ms: step_ms, fade_ms: step_ms, ..Default::default() }).collect());
    let lights: Vec<&PatchedFixture> = ids.iter().filter_map(|id| e.show.fixture(*id)).collect();
    let n = lights.len();
    for (i, f) in lights.iter().enumerate() {
        let def = e.show.def_of(f);
        let (Some(pc), Some(tc)) = (def.find(ChannelRole::Pan), def.find(ChannelRole::Tilt)) else { continue };
        let r = Range::of(def);
        let Some(pos) = centre(f.id).or_else(|| e.pan_tilt(f.id)) else { continue };
        let mut run = ShapeRun::new(r.angles(pos));
        let disc = Disc::mounted(90.0, &f.mount);
        let point = |ph: f32| fx.point(customs, i, n, ph);
        for st in seq.steps.iter_mut() {
            let a = run.step_with(&disc, &point, fx.size, 1.0 / steps.max(4) as f32, r);
            let a = keep_out_angles(&f.mount, &f.keep_out, r, a);
            run.last = a;
            let p = r.positions(a);
            for (v, c) in [(p.0, pc), (p.1, tc)] {
                st.values.push(StepValue { fixture: f.id, channel: c, value: (v * 255.0).round().clamp(0.0, 255.0) as u8, mode: ChannelMode::Fade });
            }
        }
    }
    seq
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::ChannelDef;
    use crate::show::Show;

    #[test]
    fn every_builtin_pattern_stays_in_bounds_and_loops() {
        for i in 0..BUILTINS.len() {
            for k in 0..=200 {
                let (x, y) = builtin_point(i, k as f32 / 200.0);
                assert!(x.abs() <= 1.05 && y.abs() <= 1.05, "{} at {k}: {x} {y}", BUILTINS[i].0);
            }
            let (a, b) = (builtin_point(i, 0.0), builtin_point(i, 1.0));
            assert!((a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3, "{} doesn't close", BUILTINS[i].0);
        }
    }

    #[test]
    fn drawn_patterns_are_evened_out_and_scaled() {
        // a square drawn at any size and place
        let raw: Vec<[f32; 2]> = (0..40)
            .map(|k| {
                let (x, y) = builtin_point(0, k as f32 / 40.0);
                [x * 50.0 + 200.0, y * 50.0 + 100.0]
            })
            .collect();
        let p = Pattern::from_drawing("Box", &raw, true, false).unwrap();
        assert_eq!(p.points.len(), 48);
        for k in 0..=20 {
            let (x, y) = p.point(k as f32 / 20.0);
            assert!(x.abs() <= 1.001 && y.abs() <= 1.001);
        }
        // open: there and back
        let line = Pattern::from_drawing("Line", &[[0.0, 0.0], [10.0, 0.0]], false, false).unwrap();
        assert!((line.point(0.0).0 + 1.0).abs() < 1e-4 && (line.point(0.5).0 - 1.0).abs() < 1e-4 && (line.point(0.75).0).abs() < 1e-4);
    }

    #[test]
    fn spread_and_mirror() {
        let fx = MoveFx { pattern: PatternRef::Builtin(1), spread: 1.0, mirror: true, ..MoveFx::default() };
        let a = fx.point(&[], 0, 4, 0.0);
        let b = fx.point(&[], 1, 4, 0.0);
        // light 1 is a quarter round on (circle: (cos, sin)) and mirrored
        assert!((a.0 - 1.0).abs() < 1e-4 && a.1.abs() < 1e-4);
        assert!(b.0.abs() < 1e-4 && (b.1 - 1.0).abs() < 1e-4);
        let c = fx.point(&[], 2, 4, 0.0);
        assert!((c.0 + 1.0).abs() < 1e-4, "light 2 isn't mirrored: {c:?}");
        let back = MoveFx { dir: Direction::BackAndForth, ..MoveFx::default() };
        assert_eq!(back.point(&[], 0, 1, 0.25), back.point(&[], 0, 1, 1.75));
    }

    #[test]
    fn keep_out_areas_hold_the_beam_on_their_edge() {
        let m = Mount::default();
        let zones = vec![Preset::WallBehind.zone()];
        let disc = Disc::mounted(ZONE_EDGE, &m);
        // leaning back (towards y > 0 on the disc) is not allowed: it ends on the level line through the middle
        let back = disc.direction((0.1, 0.3));
        let d = keep_out(&m, &zones, back).expect("moved");
        let q = disc.point(d);
        assert!(q.1 <= 0.0 && q.1 > -0.01 && (q.0 - 0.1).abs() < 0.01, "{q:?}");
        // leaning forward is fine
        assert!(keep_out(&m, &zones, disc.direction((0.1, -0.3))).is_none());
        // not past level
        let lvl = vec![Preset::PastLevel.zone()];
        let d = keep_out(&m, &lvl, disc.direction((0.7, 0.0))).unwrap();
        assert!((beam::lean(d) - 90.0).abs() < 1.0);
    }

    fn head() -> FixtureDef {
        let ch = |n: &str, r| ChannelDef { name: n.into(), role: r, ..Default::default() };
        FixtureDef {
            model: "Head".into(),
            channels: vec![ch("Pan", ChannelRole::Pan), ch("Pan fine", ChannelRole::PanFine), ch("Tilt", ChannelRole::Tilt), ch("Tilt fine", ChannelRole::TiltFine), ch("Dimmer", ChannelRole::Intensity)],
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    #[test]
    fn the_engine_never_points_into_a_keep_out_area() {
        let mut show = Show::default();
        let d = show.add_def(head());
        let id = show.patch_fixtures(d, 1, 0, Some(1))[0];
        show.patch[0].keep_out = vec![Preset::WallBehind.zone()];
        let mut e = Engine::new(show);
        // ask it to lean back 45° (pan 180° from pan 0's front, tilt 45°)
        let r = Range::default();
        let disc = Disc::mounted(90.0, &Mount::default());
        let want = disc.direction((0.0, 0.5));
        let a = beam::aim(want, r, (0.0, 0.0));
        let p = r.positions(a);
        let t = |v: f32| (v * 65535.0).round() as u16;
        e.set_channels(id, &[(0, (t(p.0) >> 8) as u8), (1, (t(p.0) & 0xFF) as u8), (2, (t(p.1) >> 8) as u8), (3, (t(p.1) & 0xFF) as u8)]);
        let out = e.tick(0.02).to_vec();
        let got = r.angles((((out[0] as u32) << 8 | out[1] as u32) as f32 / 65535.0, ((out[2] as u32) << 8 | out[3] as u32) as f32 / 65535.0));
        let q = Disc::mounted(ZONE_EDGE, &Mount::default()).point(beam::direction(got));
        assert!(q.1 <= 0.01, "it points behind: {q:?}");
    }

    #[test]
    fn baking_a_movement_makes_a_gliding_scene() {
        let mut show = Show::default();
        let d = show.add_def(head());
        let ids = show.patch_fixtures(d, 2, 0, Some(1));
        let mut e = Engine::new(show);
        // both straight up
        for id in &ids {
            e.set_channels(*id, &[(0, 128), (1, 0), (2, 128), (3, 0)]);
        }
        let fx = MoveFx { spread: 0.5, round_ms: 2000, ..MoveFx::default() };
        let seq = bake(&e, &ids, &fx, 16, "Moves: Circle", &|_| None);
        assert_eq!(seq.steps.len(), 16);
        assert_eq!((seq.steps[0].scene_ms, seq.steps[0].fade_ms), (125, 125));
        // pan and tilt of both lights, nothing else
        assert_eq!(seq.steps[0].values.len(), 4);
        // a circle round straight up: every step is the same lean from vertical
        let r = Range::default();
        for st in &seq.steps {
            let v = |c: usize| st.values.iter().find(|v| v.fixture == ids[0] && v.channel == c).unwrap().value as f32 / 255.0;
            let lean = beam::lean(beam::direction(r.angles((v(0), v(2)))));
            assert!((lean - 30.0).abs() < 2.5, "{lean}");
        }
        let both = MoveFx { dir: Direction::BackAndForth, ..fx };
        assert_eq!(bake(&e, &ids, &both, 16, "x", &|_| None).steps.len(), 32);
    }
}
