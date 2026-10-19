//! Show file: everything the user builds (patch, sequences, cue, buttons).
//! Stored as JSON (one file per location).

use crate::fixture::{FixtureDef, PatchedFixture};
use crate::output::InterfaceConfig;
use crate::sequence::{Cue, OverrideButton, Sequence, OVERRIDE_BUTTONS};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// MothDMX 26 drives two universes (1024 channels: module `Version1024`).
    pub universes: usize,
    pub interface: InterfaceConfig,
    /// Output refresh rate in Hz.
    pub refresh_hz: u32,
    /// TCP remote port (3332).
    pub remote_port: u16,
    pub remote_enabled: bool,
    /// Built-in web server (REST API + web UI).
    #[serde(default = "default_web_port")]
    pub web_port: u16,
    #[serde(default = "default_true")]
    pub web_enabled: bool,
    /// Optional PIN required by the web UI / API ("" = open).
    #[serde(default)]
    pub web_pin: String,
    /// "Autosave location on exit".
    #[serde(default = "default_true")]
    pub autosave_on_exit: bool,
}

fn default_web_port() -> u16 {
    8080
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            universes: 2,
            interface: InterfaceConfig::Virtual,
            refresh_hz: 40,
            remote_port: 3332,
            remote_enabled: true,
            web_port: 8080,
            web_enabled: true,
            web_pin: String::new(),
            autosave_on_exit: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Group {
    pub name: String,
    pub fixtures: Vec<u32>,
}

/// A location: the show plus every setting, so each location remembers its own interface, ports and AI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Show {
    pub settings: Settings,
    /// AI provider, model and (encrypted) API keys. None in files saved before AI settings existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<crate::ai::AiSettings>,
    /// Fixture personalities used by this show.
    pub library: Vec<FixtureDef>,
    pub patch: Vec<PatchedFixture>,
    pub groups: Vec<Group>,
    pub sequences: Vec<Sequence>,
    pub cue: Cue,
    pub buttons: Vec<OverrideButton>,
    /// Cuelist buttons (Cue window "Page" grid): stored cues recalled with one click.
    #[serde(default)]
    pub cuelists: Vec<Option<Cue>>,
    /// Submaster lists: sequence indices per submaster (Submaster window).
    #[serde(default)]
    pub submasters: Vec<Vec<usize>>,
    /// The Auto DJ (sound to light): what it listens to and how it plays.
    #[serde(default)]
    pub autodj: crate::autodj::AutoDjSettings,
    /// "Save as favorite" snapshot (code 1 "Toggle favorite").
    #[serde(default)]
    pub favorite: Option<Vec<u8>>,
    pub next_fixture_id: u32,
    /// The room the 3D stage shows.
    #[serde(default)]
    pub stage: Stage,
    /// Shows: scenes laid out on a timeline in tracks (Shows tab).
    #[serde(default)]
    pub timelines: Vec<crate::timeline::Timeline>,
    /// Movement patterns drawn by the user (Moves tab).
    #[serde(default)]
    pub patterns: Vec<crate::moves::Pattern>,
    /// Touch mode's "My set": the scenes and override buttons it shows first, in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touch: Vec<TouchTile>,
}

/// A tile on touch mode's "My set" page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TouchTile {
    pub what: TouchItem,
    /// A colour to find it by in the dark (None = the tile as it is).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<[u8; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TouchItem {
    /// A scene (index into `sequences`, fixed by `remove_sequence`).
    Scene(usize),
    /// An override button (index into `buttons`).
    Button(usize),
}

/// Where a scene is used, for "are you sure" questions.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct SceneUses {
    /// Shows (timelines) and how many of their clips play it.
    pub shows: Vec<(String, usize)>,
    /// Override buttons (their labels).
    pub buttons: Vec<String>,
    /// Cue slots and stored cuelists that hold it.
    pub cue_slots: usize,
    pub submasters: usize,
}

impl SceneUses {
    pub fn is_empty(&self) -> bool {
        self.shows.is_empty() && self.buttons.is_empty() && self.cue_slots == 0 && self.submasters == 0
    }

    /// In words ("2 clips in Party set, button White flash, 1 cue slot").
    pub fn describe(&self) -> String {
        let mut w: Vec<String> = self.shows.iter().map(|(n, k)| format!("{k} clip{} in \"{n}\"", if *k == 1 { "" } else { "s" })).collect();
        match self.buttons.len() {
            0 => {}
            1 => w.push(format!("button \"{}\"", self.buttons[0])),
            n => w.push(format!("{n} buttons")),
        }
        if self.cue_slots > 0 {
            w.push(format!("{} cue slot{}", self.cue_slots, if self.cue_slots == 1 { "" } else { "s" }));
        }
        if self.submasters > 0 {
            w.push(format!("{} submaster{}", self.submasters, if self.submasters == 1 { "" } else { "s" }));
        }
        w.join(", ")
    }
}

/// The room of the 3D stage, in metres. Its middle of the floor is the origin: x to the right and y towards the front
/// as you face the front of the room, z up. Parts of the ceiling can be higher than the rest (`raised`), flat or under a
/// sloping roof: the room is then a box with those parts on top of it, and beams stop at the step where the ceiling goes
/// up and on the slopes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stage {
    pub width: f32,
    pub depth: f32,
    pub height: f32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub raised: Vec<Raised>,
    /// Things in the room (tables, a DJ booth, pillars...): lights stand on them, beams land on them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<crate::props::Prop>,
}

impl Default for Stage {
    fn default() -> Self {
        Stage { width: 6.0, depth: 5.0, height: 2.6, raised: Vec::new(), props: Vec::new() }
    }
}

/// A part of the ceiling higher than the rest (a roof lantern with skylights, a loft, an extension's roof): over
/// `left..right` across and `back..front` deep (room coordinates, metres), its ceiling up to `height` above the floor:
/// flat, or sloping (`roof`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Raised {
    pub left: f32,
    pub right: f32,
    pub back: f32,
    pub front: f32,
    pub height: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roof: Option<Roof>,
}

impl Default for Raised {
    fn default() -> Self {
        Raised { left: -3.0, right: 3.0, back: 0.0, front: 2.5, height: 3.6, roof: None }
    }
}

/// How a raised part's roof slopes: up from one edge to its highest line (the ridge, at the part's `height`) and down
/// to the other edge. A ridge on an edge is a roof sloping one way (up at the step, then down to the room's height,
/// like an extension); in the middle it is peaked.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Roof {
    /// It slopes across the room (left and right) instead of from the back to the front.
    pub across: bool,
    /// Where the ridge is: 0 = on the back (left) edge .. 1 = on the front (right) edge.
    pub ridge: f32,
    /// How high the roof is at the back (left) edge and at the front (right) edge.
    pub low: [f32; 2],
}

impl Default for Roof {
    fn default() -> Self {
        Roof { across: false, ridge: 0.0, low: [2.6, 2.6] }
    }
}

impl Raised {
    /// Where it goes along the slope (back to front, or left to right when the roof slopes across) and across it.
    fn spans(&self) -> ([f32; 2], [f32; 2]) {
        if self.roof.is_some_and(|r| r.across) {
            ([self.left, self.right], [self.back, self.front])
        } else {
            ([self.back, self.front], [self.left, self.right])
        }
    }

    /// A point given along the slope (`u`), across it (`v`) and up (`z`), in the room.
    fn xyz(&self, u: f32, v: f32, z: f32) -> [f32; 3] {
        if self.roof.is_some_and(|r| r.across) {
            [u, v, z]
        } else {
            [v, u, z]
        }
    }

    /// The roof's height along the slope: (where, how high) from one edge, over the ridge, to the other.
    pub fn profile(&self) -> Vec<(f32, f32)> {
        let ([u0, u1], _) = self.spans();
        let Some(r) = self.roof else { return vec![(u0, self.height), (u1, self.height)] };
        let mut v = Vec::new();
        if r.ridge > 0.001 {
            v.push((u0, r.low[0]));
        }
        v.push((u0 + (u1 - u0) * r.ridge, self.height));
        if r.ridge < 0.999 {
            v.push((u1, r.low[1]));
        }
        v
    }

    /// How high its ceiling is at `x`, `y` (inside it).
    pub fn height_at(&self, x: f32, y: f32) -> f32 {
        let u = if self.roof.is_some_and(|r| r.across) { x } else { y };
        let p = self.profile();
        for w in p.windows(2) {
            let ((a, za), (b, zb)) = (w[0], w[1]);
            if u <= b || w[1] == *p.last().unwrap() {
                let t = if b - a > 1e-6 { ((u - a) / (b - a)).clamp(0.0, 1.0) } else { 1.0 };
                return za + (zb - za) * t;
            }
        }
        self.height
    }

    /// The middle of its ridge (its highest line), or of its flat ceiling.
    pub fn ridge_mid(&self) -> [f32; 3] {
        let ([u0, u1], [v0, v1]) = self.spans();
        let u = self.roof.map(|r| u0 + (u1 - u0) * r.ridge).unwrap_or((u0 + u1) / 2.0);
        self.xyz(u, (v0 + v1) / 2.0, self.height)
    }

    /// The roof in a few words, for the AI ("flat", "slopes down to the front, to 2.6 m").
    pub fn roof_words(&self) -> String {
        let Some(r) = self.roof else { return "flat".into() };
        let (a, b) = if r.across { ("left", "right") } else { ("back", "front") };
        if r.ridge <= 0.001 {
            format!("slopes down to the {b}, to {:.1} m", r.low[1])
        } else if r.ridge >= 0.999 {
            format!("slopes down to the {a}, to {:.1} m", r.low[0])
        } else {
            format!("peaked, the ridge running {}, down to {:.1} m at the {a} and {:.1} m at the {b}", if r.across { "back to front" } else { "left to right" }, r.low[0], r.low[1])
        }
    }
}

/// What a flat part of the room is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceKind {
    Floor,
    Ceiling,
    Front,
    Back,
    Left,
    Right,
    /// The wall up from the ceiling to a raised part's ceiling, inside the room.
    Step,
}

/// A flat piece of the room's floor, walls or ceiling with four corners in order (two can be the same point where a
/// sloping roof meets the ceiling), `normal` pointing into the room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    pub corners: [[f32; 3]; 4],
    pub normal: [f32; 3],
    pub kind: SurfaceKind,
}

impl Surface {
    pub fn centre(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| self.corners.iter().map(|c| c[i]).sum::<f32>() / 4.0)
    }

    /// The point `a` of the way along its first edge and `b` up its last (0..1 each).
    pub fn at(&self, a: f32, b: f32) -> [f32; 3] {
        let c = &self.corners;
        [0, 1, 2].map(|i| (c[0][i] * (1.0 - a) + c[1][i] * a) * (1.0 - b) + (c[3][i] * (1.0 - a) + c[2][i] * a) * b)
    }

    /// Its area in square metres.
    pub fn area(&self) -> f32 {
        let c = &self.corners;
        norm3(cross3(sub3(c[2], c[0]), sub3(c[3], c[1]))) / 2.0
    }
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm3(a: [f32; 3]) -> f32 {
    dot3(a, a).sqrt()
}

/// A solid as flat sides: a point `p` is inside when `n · p <= d` for every (n, d).
pub type Solid = Vec<([f32; 3], f32)>;

/// Smallest size a raised part keeps (metres across, deep and above the ceiling).
const MIN_PART: f32 = 0.3;
const ON_WALL: f32 = 1e-3;

impl Stage {
    /// Raised part `r` kept inside the room's floor plan and above its ceiling (its roof's edges between the ceiling
    /// and its ridge).
    pub fn fit(&self, r: &Raised) -> Raised {
        let (w, d) = (self.width / 2.0, self.depth / 2.0);
        let left = r.left.clamp(-w, w - MIN_PART);
        let back = r.back.clamp(-d, d - MIN_PART);
        let height = r.height.max(self.height + MIN_PART);
        Raised {
            left,
            right: r.right.clamp(left + MIN_PART, w),
            back,
            front: r.front.clamp(back + MIN_PART, d),
            height,
            roof: r.roof.map(|f| Roof { ridge: f.ridge.clamp(0.0, 1.0), low: f.low.map(|z| z.clamp(self.height, height)), ..f }),
        }
    }

    /// The raised parts as they are used (`fit`).
    pub fn parts(&self) -> Vec<Raised> {
        self.raised.iter().map(|r| self.fit(r)).collect()
    }

    /// The room as solids: the main box, then one per raised part on top of it (its sides, the ceiling under it and
    /// its roof's slopes).
    pub fn solids(&self) -> Vec<Solid> {
        let (w, d, h) = (self.width / 2.0, self.depth / 2.0, self.height);
        let mut v = vec![vec![([1.0, 0.0, 0.0], w), ([-1.0, 0.0, 0.0], w), ([0.0, 1.0, 0.0], d), ([0.0, -1.0, 0.0], d), ([0.0, 0.0, 1.0], h), ([0.0, 0.0, -1.0], 0.0)]];
        for r in self.parts() {
            let mut s: Solid = vec![([-1.0, 0.0, 0.0], -r.left), ([1.0, 0.0, 0.0], r.right), ([0.0, -1.0, 0.0], -r.back), ([0.0, 1.0, 0.0], r.front), ([0.0, 0.0, -1.0], -h)];
            let across = r.roof.is_some_and(|f| f.across);
            for p in r.profile().windows(2) {
                let ((a, za), (b, zb)) = (p[0], p[1]);
                if b - a < 1e-5 {
                    continue;
                }
                // under the slope: z - k u <= za - k a
                let k = (zb - za) / (b - a);
                s.push((if across { [-k, 0.0, 1.0] } else { [0.0, -k, 1.0] }, za - k * a));
            }
            v.push(s);
        }
        v
    }

    /// The highest point of the ceiling.
    pub fn top(&self) -> f32 {
        self.parts().iter().map(|r| r.height).fold(self.height, f32::max)
    }

    /// How high the ceiling is over the floor at `x`, `y`.
    pub fn ceiling_at(&self, x: f32, y: f32) -> f32 {
        self.parts()
            .iter()
            .filter(|r| x >= r.left - ON_WALL && x <= r.right + ON_WALL && y >= r.back - ON_WALL && y <= r.front + ON_WALL)
            .map(|r| r.height_at(x, y))
            .fold(self.height, f32::max)
    }

    /// Where a ray from `p` along `r` leaves the room (a wall, the floor, the ceiling, the step up to a raised part or
    /// its roof), if it goes through it. From outside (the camera) it is where the ray leaves the room after first going in.
    pub fn exit(&self, p: [f32; 3], r: [f32; 3]) -> Option<[f32; 3]> {
        // the stretch of the ray inside each solid
        let mut spans: Vec<(f32, f32)> = self
            .solids()
            .iter()
            .filter_map(|sides| {
                let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
                for (n, d) in sides {
                    let (den, num) = (dot3(*n, r), d - dot3(*n, p));
                    if den.abs() < 1e-7 {
                        if num < -ON_WALL {
                            return None;
                        }
                        continue;
                    }
                    let t = num / den;
                    if den > 0.0 {
                        far = far.min(t);
                    } else {
                        near = near.max(t);
                    }
                }
                (near <= far && far > 0.0).then_some((near.max(0.0), far))
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        // from the first stretch on, while the next solid starts where this one ends, the ray is still inside
        let mut end = spans.first()?.1;
        for (near, far) in &spans[1..] {
            if *near <= end + 1e-4 {
                end = end.max(*far);
            }
        }
        Some([p[0] + r[0] * end, p[1] + r[1] * end, p[2] + r[2] * end])
    }

    /// Where a ray from `p` along `r` first lands: on a thing in the room (`props`), else where it leaves the room
    /// (`exit`). What beams and aiming in the 3D views use.
    pub fn hit(&self, p: [f32; 3], r: [f32; 3]) -> Option<[f32; 3]> {
        let out = self.exit(p, r)?;
        let far = dot3(sub3(out, p), r) / dot3(r, r).max(1e-12);
        match self.prop_hit(p, r) {
            Some((_, t)) if t < far => Some([p[0] + r[0] * t, p[1] + r[1] * t, p[2] + r[2] * t]),
            _ => Some(out),
        }
    }

    /// The first thing in the room a ray from `p` along `r` meets: (which, how far in lengths of `r`).
    pub fn prop_hit(&self, p: [f32; 3], r: [f32; 3]) -> Option<(usize, f32)> {
        self.props.iter().enumerate().filter_map(|(i, q)| q.hit(p, r).map(|t| (i, t))).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// `prop_hit` for a ray from the camera at `eye`: things flat on a wall it can't see (`Prop::seen_from`) are left
    /// out, as the wall is.
    pub fn prop_hit_seen(&self, eye: [f32; 3], r: [f32; 3]) -> Option<(usize, f32)> {
        self.props.iter().enumerate().filter(|(_, q)| q.seen_from(eye)).filter_map(|(i, q)| q.hit(eye, r).map(|t| (i, t))).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// `hit` for a ray from the camera at `eye` (`prop_hit_seen`): where clicking on the view lands.
    pub fn hit_seen(&self, eye: [f32; 3], r: [f32; 3]) -> Option<[f32; 3]> {
        let out = self.exit(eye, r)?;
        let far = dot3(sub3(out, eye), r) / dot3(r, r).max(1e-12);
        match self.prop_hit_seen(eye, r) {
            Some((_, t)) if t < far => Some([eye[0] + r[0] * t, eye[1] + r[1] * t, eye[2] + r[2] * t]),
            _ => Some(out),
        }
    }

    /// How high what something stands on is at `x`, `y`: the top of the highest thing there (not thing `skip`), else
    /// the floor.
    pub fn floor_at(&self, x: f32, y: f32, skip: Option<usize>) -> f32 {
        self.props
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != skip)
            .filter_map(|(_, q)| q.top_at(x, y))
            .fold(0.0, f32::max)
            .min(self.ceiling_at(x, y))
    }

    /// Thing `q` kept inside the room: all of it (turned as it is) within the walls, made smaller when it is bigger
    /// than the room, and between the floor and the ceiling over it. Every change to a thing goes through this.
    pub fn fit_prop(&self, q: &crate::props::Prop) -> crate::props::Prop {
        let (w, d) = (self.width / 2.0, self.depth / 2.0);
        let turn = crate::fixture::wrap180(q.turn);
        let (s, c) = turn.to_radians().sin_cos();
        let (s, c) = (s.abs(), c.abs());
        let mut size = q.size.map(|v| v.max(0.05));
        // how far it reaches from its middle across and deep, turned as it is
        let reach = |z: &[f32; 3]| (c * z[0] / 2.0 + s * z[1] / 2.0, s * z[0] / 2.0 + c * z[1] / 2.0);
        let (ex, ey) = reach(&size);
        let k = (w / ex).min(d / ey).min(1.0);
        if k < 1.0 {
            size[0] = (size[0] * k).max(0.05);
            size[1] = (size[1] * k).max(0.05);
        }
        let (ex, ey) = reach(&size);
        let x = if ex < w { q.pos[0].clamp(-w + ex, w - ex) } else { 0.0 };
        let y = if ey < d { q.pos[1].clamp(-d + ey, d - ey) } else { 0.0 };
        // the lowest ceiling over it (a raised part may cover only some of it)
        let ceiling = [(0.0, 0.0), (-ex, -ey), (ex, -ey), (ex, ey), (-ex, ey)]
            .iter()
            .map(|(dx, dy)| self.ceiling_at((x + dx * 0.999).clamp(-w, w), (y + dy * 0.999).clamp(-d, d)))
            .fold(f32::MAX, f32::min);
        size[2] = size[2].min(ceiling).max(0.05);
        // a ceiling air con stays up against the ceiling
        let z = if q.kind.on_ceiling() { (ceiling - size[2]).max(0.0) } else { q.pos[2].clamp(0.0, (ceiling - size[2]).max(0.0)) };
        self.clear_of_frames(crate::props::Prop { pos: [x, y, z], size, turn, ..q.clone() })
    }

    /// Thing `p` standing on a window's sill, moved out from the wall until it clears the window's frame and glass.
    fn clear_of_frames(&self, mut p: crate::props::Prop) -> crate::props::Prop {
        if p.against_wall() {
            return p;
        }
        for w in self.props.iter().filter(|o| o.kind == crate::props::PropKind::Window) {
            let l = w.local(p.pos);
            if (p.pos[2] - w.pos[2] - w.sill()).abs() > 0.01 || l[0].abs() > w.size[0] / 2.0 || l[1].abs() > w.size[1] / 2.0 {
                continue;
            }
            let back = p.corners().iter().map(|c| w.local(*c)[1]).fold(f32::MAX, f32::min);
            let need = -w.size[1] / 2.0 + w.frame_depth() + 0.005;
            if back < need {
                let n = w.inward();
                p.pos[0] += n[0] * (need - back);
                p.pos[1] += n[1] * (need - back);
            }
        }
        p
    }

    /// Where kitchen thing `q` goes when it is added: on top of kitchen units, a sideboard or a box (kitchen units first,
    /// the last one added that it fits on, else the last), turned like it, beside what already stands on it. None
    /// without one.
    pub fn on_worktop(&self, q: &crate::props::Prop) -> Option<crate::props::Prop> {
        use crate::props::PropKind;
        // kitchen units first, then sideboards and boxes
        let mut boxes: Vec<&crate::props::Prop> = self.props.iter().filter(|b| b.kind.worktop()).collect();
        boxes.sort_by_key(|b| b.kind == PropKind::KitchenUnits);
        let fits = boxes.iter().rev().find(|b| b.size[0] >= q.size[0] && b.size[1] >= q.size[1] - 0.02);
        let b = *fits.or(boxes.last())?;
        let top = b.pos[2] + b.size[2];
        // across the box from the middle out, clear of the things already on it
        let on: Vec<[f32; 3]> = self.props.iter().filter(|o| (o.pos[2] - top).abs() < 0.01).map(|o| [b.local(o.pos)[0], b.local(o.pos)[1], o.size[0]]).filter(|l| l[0].abs() <= b.size[0] / 2.0 && l[1].abs() <= b.size[1] / 2.0).collect();
        let room = ((b.size[0] - q.size[0]) / 2.0).max(0.0);
        let x = (0..200)
            .map(|k| ((k + 1) / 2) as f32 * 0.05 * if k % 2 == 1 { 1.0 } else { -1.0 })
            .take_while(|x| x.abs() <= room + 1e-4)
            .find(|x| on.iter().all(|o| (o[0] - x).abs() >= (o[2] + q.size[0]) / 2.0 - 0.01))
            .unwrap_or(0.0);
        let at = b.world([x, 0.0, b.size[2]]);
        Some(self.fit_prop(&crate::props::Prop { pos: at, turn: b.turn, ..q.clone() }))
    }

    /// Thing `q` as it was in room `old`, in this room (made another size or shape): a door, window or wall TV that was on a
    /// wall stays on it as the wall moves, and everything is kept inside (`fit_prop`).
    pub fn follow_walls(&self, old: &Stage, q: &crate::props::Prop) -> crate::props::Prop {
        let mut p = q.clone();
        if p.against_wall() {
            let (n, thick) = (p.inward(), p.size[1] / 2.0);
            let on = |at: f32, wall: f32| (at - wall).abs() < 0.03;
            for (axis, half_old, half_new) in [(0, old.width / 2.0, self.width / 2.0), (1, old.depth / 2.0, self.depth / 2.0)] {
                if n[axis] > 0.9 && on(p.pos[axis], -half_old + thick) {
                    p.pos[axis] = -half_new + thick;
                } else if n[axis] < -0.9 && on(p.pos[axis], half_old - thick) {
                    p.pos[axis] = half_new - thick;
                }
            }
        }
        self.fit_prop(&p)
    }

    /// `p` moved inside the room.
    pub fn clamp(&self, p: [f32; 3]) -> [f32; 3] {
        let (x, y) = (p[0].clamp(-self.width / 2.0, self.width / 2.0), p[1].clamp(-self.depth / 2.0, self.depth / 2.0));
        [x, y, p[2].clamp(0.0, self.ceiling_at(x, y))]
    }

    /// The walls of the room a raised part's four sides are on, if any: (at the start and end of its slope, then along
    /// its two sides).
    fn walls_of(&self, r: &Raised) -> [Option<SurfaceKind>; 4] {
        use SurfaceKind::*;
        let (w, d) = (self.width / 2.0, self.depth / 2.0);
        let (l, rt, b, f) =
            ((r.left <= -w + ON_WALL).then_some(Left), (r.right >= w - ON_WALL).then_some(Right), (r.back <= -d + ON_WALL).then_some(Back), (r.front >= d - ON_WALL).then_some(Front));
        if r.roof.is_some_and(|x| x.across) {
            [l, rt, b, f]
        } else {
            [b, f, l, rt]
        }
    }

    /// The floor, walls and ceiling as flat pieces (the ceiling cut round the raised parts; each raised part's walls,
    /// the slopes of its roof), for drawing and sampling.
    pub fn surfaces(&self) -> Vec<Surface> {
        let (w, d, h) = (self.width / 2.0, self.depth / 2.0, self.height);
        let parts = self.parts();
        let rect = |o: [f32; 3], eu: [f32; 3], ev: [f32; 3], normal, kind| {
            let at = |a: f32, b: f32| [0, 1, 2].map(|i| o[i] + eu[i] * a + ev[i] * b);
            Surface { corners: [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)], normal, kind }
        };
        let mut v = vec![
            rect([-w, -d, 0.0], [2.0 * w, 0.0, 0.0], [0.0, 2.0 * d, 0.0], [0.0, 0.0, 1.0], SurfaceKind::Floor),
            rect([-w, d, 0.0], [2.0 * w, 0.0, 0.0], [0.0, 0.0, h], [0.0, -1.0, 0.0], SurfaceKind::Front),
            rect([-w, -d, 0.0], [2.0 * w, 0.0, 0.0], [0.0, 0.0, h], [0.0, 1.0, 0.0], SurfaceKind::Back),
            rect([-w, -d, 0.0], [0.0, 2.0 * d, 0.0], [0.0, 0.0, h], [1.0, 0.0, 0.0], SurfaceKind::Left),
            rect([w, -d, 0.0], [0.0, 2.0 * d, 0.0], [0.0, 0.0, h], [-1.0, 0.0, 0.0], SurfaceKind::Right),
        ];
        // the ceiling in cells between every raised part's edges, leaving out the cells under them
        let cuts = |a: f32, b: f32, f: fn(&Raised) -> [f32; 2]| {
            let mut c: Vec<f32> = vec![a, b];
            c.extend(parts.iter().flat_map(f));
            c.sort_by(f32::total_cmp);
            c.dedup_by(|x, y| (*x - *y).abs() < ON_WALL);
            c
        };
        let xs = cuts(-w, w, |r| [r.left, r.right]);
        let ys = cuts(-d, d, |r| [r.back, r.front]);
        for xw in xs.windows(2) {
            for yw in ys.windows(2) {
                let (cx, cy) = ((xw[0] + xw[1]) / 2.0, (yw[0] + yw[1]) / 2.0);
                if parts.iter().any(|r| cx > r.left && cx < r.right && cy > r.back && cy < r.front) {
                    continue;
                }
                v.push(rect([xw[0], yw[0], h], [xw[1] - xw[0], 0.0, 0.0], [0.0, yw[1] - yw[0], 0.0], [0.0, 0.0, -1.0], SurfaceKind::Ceiling));
            }
        }
        for r in &parts {
            let ([u0, u1], [v0, v1]) = r.spans();
            let prof = r.profile();
            let (z0, z1) = (prof[0].1, prof[prof.len() - 1].1);
            let walls = self.walls_of(r);
            let inside = r.xyz((u0 + u1) / 2.0, (v0 + v1) / 2.0, h + 0.01);
            let mut piece = |c: [[f32; 3]; 4], kind: SurfaceKind| {
                let n = cross3(sub3(c[2], c[0]), sub3(c[3], c[1]));
                let len = norm3(n);
                if len < 1e-6 {
                    return;
                }
                let mut n = n.map(|x| x / len);
                if dot3(n, sub3(inside, c[0])) < 0.0 {
                    n = n.map(|x| -x);
                }
                v.push(Surface { corners: c, normal: n, kind });
            };
            for p in prof.windows(2) {
                let ((a, za), (b, zb)) = (p[0], p[1]);
                piece([r.xyz(a, v0, za), r.xyz(b, v0, zb), r.xyz(b, v1, zb), r.xyz(a, v1, za)], SurfaceKind::Ceiling);
                for (k, at) in [(2, v0), (3, v1)] {
                    piece([r.xyz(a, at, h), r.xyz(b, at, h), r.xyz(b, at, zb), r.xyz(a, at, za)], walls[k].unwrap_or(SurfaceKind::Step));
                }
            }
            piece([r.xyz(u0, v0, h), r.xyz(u0, v1, h), r.xyz(u0, v1, z0), r.xyz(u0, v0, z0)], walls[0].unwrap_or(SurfaceKind::Step));
            piece([r.xyz(u1, v0, h), r.xyz(u1, v1, h), r.xyz(u1, v1, z1), r.xyz(u1, v0, z1)], walls[1].unwrap_or(SurfaceKind::Step));
        }
        v
    }

    /// The room's edges (where its surfaces meet at a corner), to draw it as lines.
    pub fn edges(&self) -> Vec<([f32; 3], [f32; 3])> {
        let (w, d, h) = (self.width / 2.0, self.depth / 2.0, self.height);
        let parts = self.parts();
        let mut v = Vec::new();
        // the back, right, front and left walls, and whether a raised part reaches each
        let corners = [[-w, -d], [w, -d], [w, d], [-w, d]];
        let on_wall = |r: &Raised| [r.back <= -d + ON_WALL, r.right >= w - ON_WALL, r.front >= d - ON_WALL, r.left <= -w + ON_WALL];
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            v.push(([a[0], a[1], 0.0], [b[0], b[1], 0.0]));
            v.push(([a[0], a[1], 0.0], [a[0], a[1], self.ceiling_at(a[0], a[1])]));
            // the top of the wall, except where a raised part carries the wall on up
            let along = k % 2;
            let (lo, hi) = (a[along].min(b[along]), a[along].max(b[along]));
            let mut gaps: Vec<(f32, f32)> =
                parts.iter().filter(|r| on_wall(r)[k]).map(|r| if along == 1 { (r.back, r.front) } else { (r.left, r.right) }).collect();
            gaps.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut from = lo;
            let mut piece = |s: f32, e: f32| {
                if e - s > ON_WALL {
                    let mut p = [a[0], a[1], h];
                    let mut q = p;
                    p[along] = s;
                    q[along] = e;
                    v.push((p, q));
                }
            };
            for (s, e) in gaps {
                piece(from, s);
                from = from.max(e);
            }
            piece(from, hi);
        }
        for r in &parts {
            let ([u0, u1], [v0, v1]) = r.spans();
            let prof = r.profile();
            let walls = self.walls_of(r);
            // the roof: its outline down both sides, and a line across at each edge and the ridge
            for at in [v0, v1] {
                for p in prof.windows(2) {
                    v.push((r.xyz(p[0].0, at, p[0].1), r.xyz(p[1].0, at, p[1].1)));
                }
            }
            for (u, z) in &prof {
                v.push((r.xyz(*u, v0, *z), r.xyz(*u, v1, *z)));
            }
            // where it steps up from the ceiling (on a wall, the wall just goes on up)
            let sides = [(r.xyz(u0, v0, h), r.xyz(u0, v1, h)), (r.xyz(u1, v0, h), r.xyz(u1, v1, h)), (r.xyz(u0, v0, h), r.xyz(u1, v0, h)), (r.xyz(u0, v1, h), r.xyz(u1, v1, h))];
            for (k, s) in sides.into_iter().enumerate() {
                if walls[k].is_none() {
                    v.push(s);
                }
            }
            // its corners, except the room's own (drawn up to here already)
            for (u, z) in [prof[0], prof[prof.len() - 1]] {
                for at in [v0, v1] {
                    let c = r.xyz(u, at, h);
                    let room_corner = c[0].abs() >= w - ON_WALL && c[1].abs() >= d - ON_WALL;
                    if !room_corner && z > h + ON_WALL {
                        v.push((c, r.xyz(u, at, z)));
                    }
                }
            }
        }
        v
    }
}

impl Default for Show {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            ai: None,
            library: Vec::new(),
            patch: Vec::new(),
            groups: Vec::new(),
            sequences: Vec::new(),
            cue: Cue::default(),
            buttons: (0..OVERRIDE_BUTTONS).map(|_| OverrideButton::default()).collect(),
            cuelists: Vec::new(),
            submasters: Vec::new(),
            autodj: Default::default(),
            favorite: None,
            next_fixture_id: 1,
            stage: Stage::default(),
            timelines: Vec::new(),
            patterns: Vec::new(),
            touch: Vec::new(),
        }
    }
}

/// Where the last good copy of the location at `path` is kept ("default.json" → "default.json.bak").
pub fn backup_path(path: &Path) -> std::path::PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".bak");
    path.with_file_name(name)
}

/// Write to a temporary file, read it back to check the disk kept exactly that (a damaged location can't be opened
/// again), keep the file being replaced as the backup when it is a good one (`backup_path`), then rename the new one
/// over it, so a crash never leaves half a location.
fn write_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(d) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("json.tmp");
    let mut tries = 0;
    loop {
        std::fs::write(&tmp, bytes)?;
        if std::fs::read(&tmp)? == bytes {
            break;
        }
        tries += 1;
        if tries == 3 {
            let _ = std::fs::remove_file(&tmp);
            anyhow::bail!("the disk didn't keep what was written to {} (checked three times)", tmp.display());
        }
    }
    // only a file that still reads as JSON becomes the backup: a damaged one never replaces a good backup
    if let Ok(old) = std::fs::read(path) {
        if old != bytes && serde_json::from_slice::<serde::de::IgnoredAny>(&old).is_ok() {
            std::fs::write(backup_path(path), &old)?;
        }
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

impl Show {

    /// Where scene `i` is used.
    pub fn scene_uses(&self, i: usize) -> SceneUses {
        let in_cue = |c: &crate::sequence::Cue| c.slots.iter().filter(|s| s.sequence == Some(i)).count();
        SceneUses {
            shows: self
                .timelines
                .iter()
                .map(|t| (t.name.clone(), t.tracks.iter().flat_map(|tr| &tr.clips).filter(|c| c.scene == i).count()))
                .filter(|(_, k)| *k > 0)
                .collect(),
            buttons: self
                .buttons
                .iter()
                .enumerate()
                .filter(|(_, b)| b.sequence == Some(i))
                .map(|(k, b)| if b.label.trim().is_empty() { format!("{}", k + 1) } else { b.label.clone() })
                .collect(),
            cue_slots: in_cue(&self.cue) + self.cuelists.iter().flatten().map(in_cue).sum::<usize>(),
            submasters: self.submasters.iter().filter(|l| l.contains(&i)).count(),
        }
    }

    /// Delete scene `i`, and everything that played it: its clips in shows, the buttons, cue slots and submasters
    /// let go of it; references to later scenes move down by one.
    pub fn remove_sequence(&mut self, i: usize) {
        if i >= self.sequences.len() {
            return;
        }
        self.sequences.remove(i);
        let fix = |s: &mut Option<usize>| match *s {
            Some(q) if q == i => *s = None,
            Some(q) if q > i => *s = Some(q - 1),
            _ => {}
        };
        for slot in self.cue.slots.iter_mut().chain(self.cuelists.iter_mut().flatten().flat_map(|c| c.slots.iter_mut())) {
            fix(&mut slot.sequence);
        }
        for b in &mut self.buttons {
            fix(&mut b.sequence);
        }
        for l in &mut self.submasters {
            l.retain(|&q| q != i);
            for q in l.iter_mut() {
                if *q > i {
                    *q -= 1;
                }
            }
        }
        for t in &mut self.timelines {
            t.scene_removed(i);
        }
        for q in &mut self.sequences {
            fix(&mut q.then);
        }
        self.touch.retain(|t| t.what != TouchItem::Scene(i));
        for t in &mut self.touch {
            if let TouchItem::Scene(q) = &mut t.what {
                if *q > i {
                    *q -= 1;
                }
            }
        }
    }

    /// Is it on touch mode's "My set" page?
    pub fn on_touch(&self, what: TouchItem) -> bool {
        self.touch.iter().any(|t| t.what == what)
    }

    /// Put it on "My set" (at the end) or take it off.
    pub fn toggle_touch(&mut self, what: TouchItem) {
        if self.on_touch(what) {
            self.touch.retain(|t| t.what != what);
        } else {
            self.touch.push(TouchTile { what, colour: None });
        }
    }

    /// The Auto DJ's old "keep beams off the wall behind hanging heads" (`AutoDjSettings::keep_off_wall`, one switch for
    /// every head) becomes each light's own: a hanging head placed by the back wall is up against it (the back-wall
    /// keep-out area, `moves::Against`), the others shine all round. Once: the switch is then off.
    pub fn walls_from_old_setting(&mut self) {
        if !self.autodj.keep_off_wall {
            return;
        }
        self.autodj.keep_off_wall = false;
        let back = -self.stage.depth / 2.0 + 0.6;
        for k in 0..self.patch.len() {
            let f = &self.patch[k];
            let by_wall = f.mount.hanging && f.mount.pos.is_some_and(|p| p[1] <= back) && crate::super_override::moves(self.def_of(f));
            if by_wall && !crate::moves::Against::of(&f.keep_out).any() {
                crate::moves::set_against(&mut self.patch[k].keep_out, crate::moves::Preset::WallBehind, true);
            }
        }
    }

    /// Wheels, gobos, strobe, modes... in scenes switch instead of fading (`FixtureDef::snaps`), also in scenes
    /// recorded before that was the rule.
    pub fn snap_switch_channels(&mut self) {
        let snaps: std::collections::HashSet<(u32, usize)> = self
            .patch
            .iter()
            .flat_map(|f| {
                let d = self.def_of(f);
                (0..d.channel_count()).filter(|&c| d.snaps(c)).map(move |c| (f.id, c))
            })
            .collect();
        for v in self.sequences.iter_mut().flat_map(|q| q.steps.iter_mut()).flat_map(|st| st.values.iter_mut()) {
            if v.mode == crate::sequence::ChannelMode::Fade && snaps.contains(&(v.fixture, v.channel)) {
                v.mode = crate::sequence::ChannelMode::Snap;
            }
        }
    }

    /// The lights scene `q` uses (in its values and its effects).
    pub fn scene_fixtures(&self, q: usize) -> std::collections::BTreeSet<u32> {
        let Some(seq) = self.sequences.get(q) else { return Default::default() };
        seq.steps.iter().flat_map(|st| st.values.iter().map(|v| v.fixture).chain(st.effects.iter().flat_map(|fx| fx.fixtures.iter().copied()))).collect()
    }

    /// The lights show `i` uses: those of the scenes on its tracks.
    pub fn show_fixtures(&self, i: usize) -> std::collections::BTreeSet<u32> {
        let Some(t) = self.timelines.get(i) else { return Default::default() };
        let scenes: std::collections::BTreeSet<usize> = t.tracks.iter().flat_map(|tr| tr.clips.iter().map(|c| c.scene)).collect();
        scenes.into_iter().flat_map(|q| self.scene_fixtures(q)).collect()
    }

    /// A name for a new scene no other scene has: "Scene 3" (`prefix` 3), the first number not taken.
    pub fn free_scene_name(&self, prefix: &str) -> String {
        (1..).map(|k| format!("{prefix} {k}")).find(|n| !self.sequences.iter().any(|q| q.name == *n)).unwrap_or_default()
    }

    /// A copy of scene `i` right after the last scene, named "… (copy)". Returns its index.
    pub fn duplicate_sequence(&mut self, i: usize) -> Option<usize> {
        let mut q = self.sequences.get(i)?.clone();
        q.name = format!("{} (copy)", q.name);
        self.sequences.push(q);
        Some(self.sequences.len() - 1)
    }
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let mut show: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        // fixtures patched before mode channels were saved
        for d in show.library.iter_mut().filter(|d| d.mode_channel.is_none() && !d.mode_checked) {
            d.mode_channel = crate::fixture::ModeChannel::detect(&d.channels);
        }
        Ok(show)
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    /// Write only the settings (and AI settings) into the location file, leaving the rest of it as last
    /// saved. Creates the file with the whole show when it doesn't exist yet.
    pub fn save_settings_into(&self, path: &Path) -> anyhow::Result<()> {
        let Ok(bytes) = std::fs::read(path) else { return self.save(path) };
        let mut file: serde_json::Value = serde_json::from_slice(&bytes)?;
        let obj = file.as_object_mut().ok_or_else(|| anyhow::anyhow!("{} is not a location file", path.display()))?;
        obj.insert("settings".into(), serde_json::to_value(&self.settings)?);
        match &self.ai {
            Some(ai) => obj.insert("ai".into(), serde_json::to_value(ai)?),
            None => obj.remove("ai"),
        };
        write_atomic(path, &serde_json::to_vec_pretty(&file)?)
    }

    /// The physical setup (each light's mount, keep-out areas and place on the Lights screen, and the room) as text,
    /// to notice changes.
    pub fn rig_key(&self) -> String {
        type Light<'a> = (u32, &'a crate::fixture::Mount, &'a Vec<crate::fixture::Zone>, Option<(f32, f32)>);
        let lights: Vec<Light> = self.patch.iter().map(|f| (f.id, &f.mount, &f.keep_out, f.pos)).collect();
        // the song memory by its change count (it can be big; every change counts up)
        serde_json::to_string(&(lights, &self.stage, &self.autodj.taste, self.autodj.memory.stamp)).unwrap_or_default()
    }

    /// Write the physical setup (each light's mount, keep-out areas and place on the Lights screen, the room) and what the
    /// Auto DJ learned of the user's taste (and the looks loved in each song) into the location file at `path` right away, leaving the rest of the file as it
    /// is: where the lights are is part of the room, not of the show being made, and a "Love it" shouldn't wait for
    /// "Save" either. Lights not in the file yet are skipped. Returns false when there is no file yet.
    pub fn save_rig_into(&self, path: &Path) -> anyhow::Result<bool> {
        let Ok(bytes) = std::fs::read(path) else { return Ok(false) };
        let mut file: serde_json::Value = serde_json::from_slice(&bytes)?;
        let obj = file.as_object_mut().ok_or_else(|| anyhow::anyhow!("{} is not a location file", path.display()))?;
        if let Some(patch) = obj.get_mut("patch").and_then(|p| p.as_array_mut()) {
            for entry in patch.iter_mut() {
                let Some(id) = entry.get("id").and_then(|v| v.as_u64()) else { continue };
                // the same light: its number and its name (an old file of another rig can share numbers)
                let label = entry.get("label").and_then(|v| v.as_str()).unwrap_or_default();
                let Some(f) = self.fixture(id as u32).filter(|f| f.label == label) else { continue };
                let Some(e) = entry.as_object_mut() else { continue };
                if f.mount.is_default() {
                    e.remove("mount");
                } else {
                    e.insert("mount".into(), serde_json::to_value(f.mount)?);
                }
                if f.keep_out.is_empty() {
                    e.remove("keep_out");
                } else {
                    e.insert("keep_out".into(), serde_json::to_value(&f.keep_out)?);
                }
                e.insert("pos".into(), serde_json::to_value(f.pos)?);
            }
        }
        obj.insert("stage".into(), serde_json::to_value(&self.stage)?);
        let taste = serde_json::to_value(&self.autodj.taste)?;
        let memory = serde_json::to_value(&self.autodj.memory)?;
        match obj.get_mut("autodj").and_then(|a| a.as_object_mut()) {
            Some(a) => {
                a.insert("taste".into(), taste);
                a.insert("memory".into(), memory);
                // turned into each light's walls (`walls_from_old_setting`)
                a.insert("keep_off_wall".into(), self.autodj.keep_off_wall.into());
            }
            None => {
                obj.insert("autodj".into(), serde_json::json!({ "taste": taste, "memory": memory, "keep_off_wall": self.autodj.keep_off_wall }));
            }
        }
        write_atomic(path, &serde_json::to_vec_pretty(&file)?)?;
        Ok(true)
    }

    pub fn fixture(&self, id: u32) -> Option<&PatchedFixture> {
        self.patch.iter().find(|f| f.id == id)
    }

    pub fn def_of(&self, f: &PatchedFixture) -> &FixtureDef {
        &self.library[f.def]
    }

    /// Add a personality to the library (dedup by manufacturer+model) and return its index.
    pub fn add_def(&mut self, def: FixtureDef) -> usize {
        if let Some(i) = self.library.iter().position(|d| d.manufacturer == def.manufacturer && d.model == def.model) {
            return i;
        }
        self.library.push(def);
        self.library.len() - 1
    }

    /// Put `def` in the library in place of the same fixture (same file, else same manufacturer and model), so the
    /// lights of that type use it too, or add it. Returns its index. (The Fixture Creator patches what it shows.)
    pub fn put_def(&mut self, def: FixtureDef) -> usize {
        let same = |d: &FixtureDef| match (&d.source, &def.source) {
            (Some(a), Some(b)) if a == b => true,
            _ => d.manufacturer == def.manufacturer && d.model == def.model,
        };
        match self.library.iter().position(same) {
            Some(i) => {
                self.library[i] = def;
                i
            }
            None => {
                self.library.push(def);
                self.library.len() - 1
            }
        }
    }

    /// First free address with room for `channels` in `universe`, like the
    /// "Auto address" option of the Add lights window.
    pub fn next_free_address(&self, universe: usize, channels: usize) -> Option<u16> {
        let mut used = [false; 512];
        for f in self.patch.iter().filter(|f| f.universe == universe) {
            let n = self.library[f.def].channel_count();
            for c in 0..n {
                let s = f.address as usize - 1 + c;
                if s < 512 {
                    used[s] = true;
                }
            }
        }
        (0..=512usize.saturating_sub(channels)).find(|&s| used[s..s + channels].iter().all(|u| !u)).map(|s| s as u16 + 1)
    }

    /// Patch `count` fixtures of personality `def` starting at `address` (auto-addressing when None).
    pub fn patch_fixtures(&mut self, def: usize, count: usize, universe: usize, address: Option<u16>) -> Vec<u32> {
        let n = self.library[def].channel_count().max(1);
        let mut ids = Vec::new();
        let mut addr = address;
        for _ in 0..count {
            let a = match addr {
                Some(a) => a,
                None => match self.next_free_address(universe, n) {
                    Some(a) => a,
                    None => break,
                },
            };
            if a as usize + n - 1 > 512 {
                break;
            }
            let id = self.next_fixture_id;
            self.next_fixture_id += 1;
            let label = format!("{} {}", self.library[def].model, id);
            self.patch.push(PatchedFixture {
                id,
                label,
                def,
                universe,
                address: a,
                options: Default::default(),
                mount: Default::default(),
                keep_out: Vec::new(),
                groups: Vec::new(),
                pos: None,
            });
            ids.push(id);
            addr = addr.map(|a| a + n as u16);
        }
        ids
    }

    /// "Add another": one more light like `id` (same fixture, options, how it is mounted and its keep-out areas, its
    /// Auto DJ role) at the first free address of its universe. It gets its own place on the Lights screen and in the
    /// room. The new light's id, or why there is no room.
    pub fn add_another(&mut self, id: u32) -> Result<u32, String> {
        let f = self.fixture(id).ok_or("That light is gone")?.clone();
        let model = self.library[f.def].model.clone();
        let Some(new) = self.patch_fixtures(f.def, 1, f.universe, None).first().copied() else {
            return Err(format!("There is no room for another {} in universe {}", model, f.universe + 1));
        };
        let n = self.patch.iter_mut().find(|p| p.id == new).unwrap();
        n.options = f.options.clone();
        n.mount = crate::fixture::Mount { pos: None, ..f.mount.clone() };
        n.keep_out = f.keep_out.clone();
        if let Some(role) = self.autodj.roles.get(&id).cloned() {
            self.autodj.roles.insert(new, role);
        }
        Ok(new)
    }
}

#[cfg(test)]
mod tests {

    /// "Add another" patches the same fixture at the next free address and keeps how the first one is set up.
    #[test]
    fn things_never_leave_the_room() {
        use crate::props::{presets, Prop, PropKind};
        let st = Stage::default();
        let inside = |p: &Prop| p.corners().iter().all(|c| c[0].abs() <= 3.0 + 1e-3 && c[1].abs() <= 2.5 + 1e-3) && p.pos[2] + p.size[2] <= 2.6 + 1e-3;
        for (_, _, q) in presets() {
            for (pos, turn) in [([5.0, 9.0, 0.0], 0.0), ([-2.9, -2.4, 3.0], 45.0), ([0.0, 0.0, 0.0], 90.0), ([2.95, 0.0, 0.0], 30.0)] {
                let p = st.fit_prop(&Prop { pos, turn, ..q.clone() });
                assert!(inside(&p), "{} at {pos:?} turned {turn}: {:?} {:?}", q.name, p.pos, p.size);
            }
        }
        // bigger than the room: made smaller, still all inside
        let huge = st.fit_prop(&Prop { kind: PropKind::Block, size: [9.0, 9.0, 9.0], turn: 30.0, ..Default::default() });
        assert!(inside(&huge) && huge.size[2] <= 2.6 + 1e-3);
        // a door on the back wall stays on it when the room gets deeper
        let door = Prop { kind: PropKind::Door, pos: [0.0, -2.45, 0.0], size: [0.9, 0.1, 2.05], ..Default::default() };
        let deeper = Stage { depth: 7.0, ..Stage::default() };
        assert!((deeper.follow_walls(&st, &door).pos[1] + 3.45).abs() < 1e-4);
    }

    #[test]
    fn a_plant_on_a_sill_clears_the_glass() {
        use crate::props::presets;
        let get = |n: &str| presets().into_iter().find(|p| p.0 == n).unwrap().2;
        let mut st = Stage::default();
        // a window on the back wall, its sill 25 cm deep into the room
        let mut w = get("Window");
        w.pos = [0.0, -2.5 + w.size[1] / 2.0, 0.9];
        st.props.push(w.clone());
        // a cactus pushed up against the wall on the sill comes forward off the frame, still on the sill
        let mut c = get("Cactus");
        c.pos = [0.1, -2.5 + c.size[1] / 2.0, 0.9 + w.sill()];
        let c = st.fit_prop(&c);
        let back = c.pos[1] - c.size[1] / 2.0;
        assert!(back >= -2.5 + w.frame_depth() - 1e-3, "{back}");
        assert!(w.top_at(c.pos[0], c.pos[1]).is_some(), "still over the sill");
        // on the floor under it nothing moves
        let mut f = get("Cactus");
        f.pos = [0.1, -2.5 + f.size[1] / 2.0, 0.0];
        assert_eq!(st.fit_prop(&f).pos, f.pos);
    }

    #[test]
    fn a_ceiling_air_con_stays_in_the_ceiling() {
        use crate::props::presets;
        let get = |n: &str| presets().into_iter().find(|p| p.0 == n).unwrap().2;
        let st = Stage::default();
        let ac = st.fit_prop(&get("Ceiling air con"));
        assert!((ac.pos[2] + ac.size[2] - st.height).abs() < 1e-4, "{:?}", ac.pos);
        // a taller room: it goes up with the ceiling
        let taller = Stage { height: 3.2, ..st.clone() };
        let up = taller.follow_walls(&st, &ac);
        assert!((up.pos[2] + up.size[2] - 3.2).abs() < 1e-4);
        // kitchen units take the sink before a box does
        let mut st = Stage::default();
        let mut b = get("Box");
        b.size = [1.2, 0.6, 0.9];
        st.props.push(b);
        let mut u = get("Kitchen units");
        u.pos = [0.0, 1.5, 0.0];
        st.props.push(u);
        let sink = st.on_worktop(&get("Kitchen sink")).unwrap();
        assert!((sink.pos[1] - 1.5).abs() < 1e-3 && (sink.pos[2] - 0.9).abs() < 1e-4, "{:?}", sink.pos);
    }

    #[test]
    fn kitchen_things_go_on_a_box() {
        use crate::props::{presets, PropKind};
        let get = |n: &str| presets().into_iter().find(|p| p.0 == n).unwrap().2;
        let mut st = Stage::default();
        assert!(st.on_worktop(&get("Kitchen sink")).is_none(), "no box: nowhere");
        // a worktop 2.4 m long, 90 cm high, turned along the left wall
        let mut top = get("Box");
        top.size = [2.4, 0.6, 0.9];
        top.pos = [-2.7, 0.0, 0.0];
        top.turn = 90.0;
        st.props.push(top.clone());
        let sink = st.on_worktop(&get("Kitchen sink")).unwrap();
        assert!((sink.pos[2] - 0.9).abs() < 1e-4 && sink.turn == 90.0, "{:?}", sink.pos);
        st.props.push(sink.clone());
        // the hob goes beside the sink, on the same worktop
        let hob = st.on_worktop(&get("Induction hob")).unwrap();
        assert!((hob.pos[2] - 0.9).abs() < 1e-4);
        let (a, b) = (top.local(sink.pos), top.local(hob.pos));
        assert!((a[0] - b[0]).abs() >= (sink.size[0] + hob.size[0]) / 2.0 - 0.011, "{a:?} {b:?}");
        assert!(b[0].abs() <= (top.size[0] - hob.size[0]) / 2.0 + 1e-3, "on the worktop");
        assert!(PropKind::Sink.kitchen() && !PropKind::Block.kitchen());
    }

    #[test]
    fn add_another_goes_at_the_next_free_address() {
        use super::*;
        let mut s = Show::default();
        let def = FixtureDef { model: "Head".into(), channels: vec![Default::default(); 4], ..Default::default() };
        s.library.push(def);
        let a = s.patch_fixtures(0, 1, 0, Some(1))[0];
        s.patch_fixtures(0, 1, 0, Some(9));
        {
            let f = s.patch.iter_mut().find(|f| f.id == a).unwrap();
            f.options.invert_pan = true;
            f.mount.hanging = true;
            f.mount.pos = Some([1.0, 2.0, 3.0]);
            f.pos = Some((10.0, 10.0));
        }
        s.autodj.roles.insert(a, crate::autodj::Role::Out);
        let b = s.add_another(a).unwrap();
        let nb = s.fixture(b).unwrap();
        assert_eq!((nb.address, nb.universe, nb.def), (5, 0, 0));
        assert!(nb.options.invert_pan && nb.mount.hanging);
        assert_eq!((nb.mount.pos, nb.pos), (None, None));
        assert_eq!(s.autodj.roles.get(&b), Some(&crate::autodj::Role::Out));
        // the next one skips the light at 9..12
        let c = s.add_another(a).unwrap();
        assert_eq!(s.fixture(c).unwrap().address, 13);
        // a full universe says so
        s.patch_fixtures(0, 200, 0, None);
        assert!(s.add_another(a).unwrap_err().contains("no room"));
    }

    /// Deleting a scene takes it off touch mode's "My set" and keeps the others pointing at the same scenes.
    #[test]
    fn touch_set_follows_deleted_scenes() {
        use super::*;
        let mut s = Show::default();
        for n in ["a", "b", "c"] {
            s.sequences.push(crate::sequence::Sequence { name: n.into(), ..Default::default() });
        }
        s.toggle_touch(TouchItem::Scene(2));
        s.toggle_touch(TouchItem::Button(4));
        s.toggle_touch(TouchItem::Scene(1));
        s.touch[0].colour = Some([255, 0, 0]);
        s.remove_sequence(1);
        assert_eq!(s.touch.iter().map(|t| t.what).collect::<Vec<_>>(), [TouchItem::Scene(1), TouchItem::Button(4)]);
        assert_eq!(s.sequences[1].name, "c");
        assert_eq!(s.touch[0].colour, Some([255, 0, 0]));
        s.toggle_touch(TouchItem::Button(4));
        assert!(!s.on_touch(TouchItem::Button(4)));
        // old files without it, and files that never use it, stay as they were
        let json = serde_json::to_string(&Show::default()).unwrap();
        assert!(!json.contains("\"touch\""));
    }

    /// Saving keeps the file it replaces as the backup, but never a damaged one over a good backup.
    #[test]
    fn saving_keeps_the_last_good_copy_as_a_backup() {
        let d = std::env::temp_dir().join(format!("mothdmx-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("home.json");
        let bak = backup_path(&p);
        assert_eq!(bak, d.join("home.json.bak"));
        let mut s = Show::default();
        s.save(&p).unwrap();
        assert!(!bak.exists(), "nothing to keep the first time");
        let first = std::fs::read(&p).unwrap();
        s.next_fixture_id = 7;
        s.save(&p).unwrap();
        assert_eq!(std::fs::read(&bak).unwrap(), first, "the file before the save is the backup");
        assert_eq!(Show::load(&p).unwrap().next_fixture_id, 7);
        // the location gets damaged: the next save doesn't make the damaged file the backup
        let mut damaged = std::fs::read(&p).unwrap();
        let k = damaged.iter().position(|b| b.is_ascii_digit()).unwrap();
        damaged[k] = b':';
        std::fs::write(&p, &damaged).unwrap();
        assert!(Show::load(&p).is_err());
        s.next_fixture_id = 9;
        s.save(&p).unwrap();
        assert_eq!(std::fs::read(&bak).unwrap(), first, "the good backup stays");
        assert_eq!(Show::load(&p).unwrap().next_fixture_id, 9);
        assert!(!d.join("home.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_rig_is_saved_without_the_rest() {
        let dir = std::env::temp_dir().join(format!("mothdmx-rig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("loc.json");
        let mut s = Show::default();
        let d = s.add_def(crate::fixture::FixtureDef::generic_rgb());
        let ids = s.patch_fixtures(d, 2, 0, Some(1));
        assert!(!s.save_rig_into(&path).unwrap(), "no file yet: nothing written");
        s.save(&path).unwrap();
        // unsaved show edits, and a light placed in the room
        s.sequences.push(crate::sequence::Sequence::new("Not saved yet", Vec::new()));
        s.patch[1].mount.pos = Some([1.0, 2.0, 0.0]);
        s.patch[1].mount.front = Some(30.0);
        s.stage.width = 9.0;
        s.patch[0].pos = Some((120.0, 40.0));
        // and a "Love it" for the Auto DJ
        s.autodj.taste.vote(&[("look:Crossfire".into(), 1.0)], true);
        let before = s.rig_key();
        s.autodj.memory.love("the killers|mr brightside", "Mr Brightside · The Killers", crate::autodj::memory::Loved { at: 61.0, ..Default::default() });
        assert_ne!(s.rig_key(), before, "a loved moment of a song is noticed");
        assert!(s.save_rig_into(&path).unwrap());
        let back = Show::load(&path).unwrap();
        assert_eq!(back.fixture(ids[1]).unwrap().mount.pos, Some([1.0, 2.0, 0.0]));
        assert_eq!(back.stage.width, 9.0);
        assert_eq!(back.fixture(ids[0]).unwrap().pos, Some((120.0, 40.0)), "its place on the Lights screen too");
        assert_eq!(back.autodj.taste.score("look:Crossfire"), 1.0, "what the Auto DJ learned saves itself");
        assert_eq!(back.autodj.memory.looks("the killers|mr brightside")[0].at, 61.0, "and the song memory");
        assert!(back.sequences.is_empty(), "the scene waits for Save");
        assert_ne!(s.rig_key(), Show::default().rig_key());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rays_leave_the_room_at_the_far_side() {
        let st = Stage::default();
        // from a light on the floor straight up: the ceiling
        assert_eq!(st.exit([1.0, 2.0, 0.2], [0.0, 0.0, 1.0]), Some([1.0, 2.0, 2.6]));
        // level towards the front: the front wall
        let p = st.exit([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]).unwrap();
        assert!((p[1] - 2.5).abs() < 1e-5 && (p[2] - 1.0).abs() < 1e-5);
        // a camera outside, behind the back wall, looking in: the far (front) wall, not the near one
        let p = st.exit([0.0, -10.0, 1.0], [0.0, 1.0, 0.0]).unwrap();
        assert!((p[1] - 2.5).abs() < 1e-5);
        // missing the room
        assert_eq!(st.exit([0.0, -10.0, 5.0], [0.0, 1.0, 0.0]), None);
        assert_eq!(st.clamp([9.0, -9.0, -1.0]), [3.0, -2.5, 0.0]);
    }

    /// The front half of the ceiling raised (a roof lantern): beams go on up into it, and stop at the step from behind.
    #[test]
    fn a_raised_ceiling_is_part_of_the_room() {
        let st = Stage { width: 6.0, depth: 6.0, height: 2.2, raised: vec![Raised { left: -3.0, right: 3.0, back: 0.0, front: 3.0, height: 3.5, roof: None }], ..Stage::default() };
        assert_eq!(st.top(), 3.5);
        assert_eq!(st.ceiling_at(0.0, 1.0), 3.5);
        assert_eq!(st.ceiling_at(0.0, -1.0), 2.2);
        // straight up in the raised part: its ceiling; behind it: the low ceiling
        assert_eq!(st.exit([0.0, 1.0, 0.2], [0.0, 0.0, 1.0]), Some([0.0, 1.0, 3.5]));
        assert_eq!(st.exit([0.0, -1.0, 0.2], [0.0, 0.0, 1.0]), Some([0.0, -1.0, 2.2]));
        // a light hanging high in it, pointing at the back wall: it hits the step (y = 0, above the low ceiling)
        let p = st.exit([0.0, 1.0, 3.3], [0.0, -1.0, -0.1]).unwrap();
        assert!(p[1].abs() < 1e-4 && p[2] > 2.2, "{p:?}");
        // pointing down and back steeply enough it passes under the step and lands on the floor
        let p = st.exit([0.0, 1.0, 3.3], [0.0, -1.0, -1.5]).unwrap();
        assert!(p[2].abs() < 1e-4 && p[1] < 0.0, "{p:?}");
        // the camera behind the room sees the front wall right up to the raised ceiling
        let p = st.exit([0.0, -10.0, 3.0], [0.0, 1.0, 0.0]).unwrap();
        assert!((p[1] - 3.0).abs() < 1e-4, "{p:?}");
        // a light can hang up in it, not above the low ceiling
        assert_eq!(st.clamp([0.0, 1.0, 9.0])[2], 3.5);
        assert_eq!(st.clamp([0.0, -1.0, 9.0])[2], 2.2);
        // the low ceiling is only the back half, the step faces the front
        let s = st.surfaces();
        let low: f32 = s.iter().filter(|x| x.kind == SurfaceKind::Ceiling && x.corners.iter().all(|c| c[2] == 2.2)).map(|x| x.area()).sum();
        assert!((low - 18.0).abs() < 1e-3, "{low}");
        assert_eq!(s.iter().filter(|x| x.kind == SurfaceKind::Step).count(), 1);
        // no edge along the top of the front wall at the low height: the wall goes on up
        assert!(!st.edges().iter().any(|(a, b)| a[1] == 3.0 && b[1] == 3.0 && a[2] == 2.2 && b[2] == 2.2));
        // a part bigger than the room, or lower than the ceiling, is kept inside / above it
        let big = st.fit(&Raised { left: -9.0, right: 9.0, back: -9.0, front: 9.0, height: 1.0, roof: None });
        assert_eq!((big.left, big.right, big.back, big.front), (-3.0, 3.0, -3.0, 3.0));
        assert!(big.height > 2.2);
    }

    /// An extension's roof: up at the step to 3.5 m, then sloping down to the room's height at the front wall. Beams
    /// stop on the slope, lights hang under it, and the front wall doesn't go up at all.
    #[test]
    fn a_raised_roof_can_slope() {
        let lean = Roof { across: false, ridge: 0.0, low: [3.5, 2.2] };
        let mut st = Stage { width: 6.0, depth: 6.0, height: 2.2, raised: vec![Raised { left: -3.0, right: 3.0, back: 0.0, front: 3.0, height: 3.5, roof: Some(lean) }], ..Stage::default() };
        assert!((st.ceiling_at(0.0, 0.0) - 3.5).abs() < 1e-4);
        assert!((st.ceiling_at(0.0, 1.5) - 2.85).abs() < 1e-4, "half way down the slope");
        assert!((st.ceiling_at(0.0, 3.0) - 2.2).abs() < 1e-4);
        // straight up half way: the slope; level towards the front from up high: the slope too, not the front wall
        let p = st.exit([0.0, 1.5, 0.2], [0.0, 0.0, 1.0]).unwrap();
        assert!((p[2] - 2.85).abs() < 1e-4, "{p:?}");
        let p = st.exit([0.0, 0.5, 3.0], [0.0, 1.0, 0.0]).unwrap();
        assert!(p[1] < 3.0 && (p[2] - 3.0).abs() < 1e-4 && (st.ceiling_at(0.0, p[1]) - 3.0).abs() < 1e-3, "{p:?}");
        assert!((st.clamp([0.0, 2.0, 9.0])[2] - (3.5 - 1.3 * 2.0 / 3.0)).abs() < 1e-3);
        // drawn: a sloping ceiling, the step behind it, two end walls with a slope; no front wall piece above 2.2
        let s = st.surfaces();
        assert!(s.iter().any(|x| x.kind == SurfaceKind::Ceiling && x.normal[1] < -0.1 && x.normal[2] < 0.0), "the slope faces down into the room");
        assert!(!s.iter().any(|x| x.kind == SurfaceKind::Front && x.corners.iter().any(|c| c[2] > 2.2 + 1e-3)));
        let left: f32 = s.iter().filter(|x| x.kind == SurfaceKind::Left && x.corners.iter().all(|c| c[2] >= 2.2 - 1e-3)).map(|x| x.area()).sum();
        assert!((left - 0.5 * 3.0 * 1.3).abs() < 1e-3, "a triangle on the left wall: {left}");
        // peaked across the room: highest along the middle, down to 2.6 m at both sides
        st.raised[0].roof = Some(Roof { across: true, ridge: 0.5, low: [2.6, 2.6] });
        assert!((st.ceiling_at(0.0, 1.0) - 3.5).abs() < 1e-4);
        assert!((st.ceiling_at(-3.0, 1.0) - 2.6).abs() < 1e-4 && (st.ceiling_at(1.5, 1.0) - 3.05).abs() < 1e-4);
        assert!(st.parts()[0].roof_words().starts_with("peaked"));
        // edges a roof can't have are kept between the ceiling and its ridge
        st.raised[0].roof = Some(Roof { across: false, ridge: 3.0, low: [9.0, 0.0] });
        let f = st.parts()[0].roof.unwrap();
        assert_eq!((f.ridge, f.low), (1.0, [3.5, 2.2]));
        // old files (no roof) still read as flat
        let old: Raised = serde_json::from_str(r#"{"left":-1,"right":1,"back":0,"front":1,"height":3}"#).unwrap();
        assert_eq!(old.roof, None);
    }
    use super::*;
    use crate::ai::{AiSettings, Provider};

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mothdmx-show-test-{}", std::process::id()));
        crate::secret::set_key_dir(d.clone());
        d.join(name)
    }

    #[test]
    fn settings_are_written_into_the_location_without_touching_the_show() {
        let path = tmp("loc.json");
        let mut saved = Show::default();
        saved.groups.push(Group { name: "Front".into(), fixtures: vec![] });
        saved.save(&path).unwrap();
        // later: unsaved show edits plus new settings; only the settings may reach the file
        let mut live = saved.clone();
        live.groups.push(Group { name: "unsaved".into(), fixtures: vec![] });
        live.settings.web_port = 9000;
        live.settings.autosave_on_exit = false;
        let mut ai = AiSettings { provider: Provider::OpenAi, ..Default::default() };
        ai.openai.api_key = "sk-proj-topsecret".into();
        ai.openai.model = "gpt-x".into();
        ai.openai.verified = true;
        live.ai = Some(ai.clone());
        live.save_settings_into(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("topsecret"), "API key must be encrypted in the file");
        let back = Show::load(&path).unwrap();
        assert_eq!(back.groups.len(), 1, "unsaved show edits stay unsaved");
        assert_eq!(back.settings.web_port, 9000);
        assert!(!back.settings.autosave_on_exit);
        assert_eq!(back.ai, Some(ai));
        // a location that doesn't exist yet is created whole
        let fresh = tmp("new.json");
        live.save_settings_into(&fresh).unwrap();
        assert_eq!(Show::load(&fresh).unwrap().groups.len(), 2);
    }

    #[test]
    fn old_location_files_load_with_defaults() {
        let path = tmp("old.json");
        let mut v = serde_json::to_value(Show::default()).unwrap();
        v.as_object_mut().unwrap().remove("ai");
        v["settings"].as_object_mut().unwrap().remove("autosave_on_exit");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, v.to_string()).unwrap();
        let s = Show::load(&path).unwrap();
        assert!(s.ai.is_none());
        assert!(s.settings.autosave_on_exit);
    }

    /// Colour wheels, gobos, strobe and shutter switch between steps instead of sweeping through every slot in between,
    /// also in scenes recorded before that was the rule; dimmers and positions still fade.
    #[test]
    fn wheels_and_gobos_switch_in_scenes() {
        use crate::fixture::{ChannelDef, ChannelRole as R, FixtureDef};
        use crate::sequence::{ChannelMode, Sequence, Step};
        let ch = |n: &str, r| ChannelDef { name: n.into(), role: r, ..Default::default() };
        let def = FixtureDef { model: "Spot".into(), channels: vec![ch("Dimmer", R::Intensity), ch("Colour", R::Color1), ch("Gobo", R::Gobo1), ch("Pan", R::Pan)], ..Default::default() };
        let mut s = super::Show::default();
        let d = s.add_def(def);
        let id = s.patch_fixtures(d, 1, 0, Some(1))[0];
        let mut st = Step::default();
        for c in 0..4 {
            st.set(id, c, 40, ChannelMode::Fade);
        }
        s.sequences.push(Sequence::new("old", vec![st]));
        s.snap_switch_channels();
        let modes: Vec<ChannelMode> = s.sequences[0].steps[0].values.iter().map(|v| v.mode).collect();
        assert_eq!(modes, [ChannelMode::Fade, ChannelMode::Snap, ChannelMode::Snap, ChannelMode::Fade]);
    }
}
