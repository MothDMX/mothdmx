//! What the 3D views show: every light at its place in the room, where its beam goes, its colour and brightness, the
//! gobo in it. Shared by the desktop's 3D stage (`ui/stage.rs`), its Auto DJ big screen (`ui/bigscreen.rs`) and the
//! web big screen (`mothdmx-web`, `static/bigscreen.js`), so the three always agree.
//!
//! Room axes: x to the right and y towards the front as you face the front of the room, z up, from the middle of the
//! floor (`show::Stage`). `beam::to_room` turns a light's own direction into the room's through its mount.

use crate::beam::{self, Range, Vec3};
use crate::engine::Engine;
use crate::fixture::{Body, ChannelRole as R, FixtureDef, GoboShape, Mount, WheelSlot, LASER_BLUE, LASER_GREEN, LASER_RED};
use crate::room::{self, head_of};
use std::f32::consts::PI;

/// Where a camera looks at the room from: round it (`yaw`, 0 = from the back), how high (`pitch`), how far (`zoom`,
/// 1 = the whole room in view) and at what (`look`: metres across and along the floor from its middle; the 3D stage
/// slides it, the big screens always look at the middle).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Cam {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    #[serde(default)]
    pub look: [f32; 2],
}

impl Default for Cam {
    fn default() -> Self {
        Cam::BEHIND
    }
}

impl Cam {
    /// From the back of the room, looking at the front.
    pub const BEHIND: Cam = Cam { yaw: 0.0, pitch: 0.42, zoom: 1.0, look: [0.0; 2] };
    pub const ABOVE: Cam = Cam { yaw: 0.0, pitch: 1.45, zoom: 1.0, look: [0.0; 2] };
    pub const SIDE: Cam = Cam { yaw: -PI / 2.0, pitch: 0.3, zoom: 1.0, look: [0.0; 2] };
}

/// A light in the room, as the 3D views draw it.
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub id: u32,
    pub label: String,
    /// Its fixture type (index into `Show::library`).
    pub def: usize,
    pub pos: Vec3,
    /// Where the beam starts.
    pub head: Vec3,
    /// Which way the beam goes, in the room: where the head really is, turning at motor speed (`Engine::heads`).
    pub dir: Vec3,
    /// Where the DMX sends it (the same as `dir` once the head gets there).
    pub goal: Vec3,
    /// The light's colour at full brightness, and how bright it is (0..1).
    pub colour: [u8; 3],
    pub bright: f32,
    pub moving: bool,
    pub mount: Mount,
    pub range: Range,
    /// Pan/tilt angles it is sent to (moving heads).
    pub at: (f32, f32),
    /// The gobo in the beam (None: open, or one without a picture: the beam is drawn round and full) and where it is
    /// on the fixture's first gobo wheel (slot index).
    pub gobo: Option<WheelSlot>,
    pub gobo_slot: Option<usize>,
    /// What kind of light it is (how it is drawn).
    pub body: Body,
    /// Which model it is drawn as (`model3d`).
    pub kind: crate::model3d::Kind,
    /// Pan/tilt angles the head is at now (moving heads: the yoke turns with pan).
    pub now: (f32, f32),
    /// Half the beam's angle, in degrees.
    pub half: f32,
    /// A laser's beam colours (they take turns across the fan).
    pub beams: Vec<[u8; 3]>,
    /// How a laser's pattern sits and moves (where in its spread, how big, turned, rolled), from its channels.
    pub laser: LaserMove,
    /// How much fog it puts out (fog machines, 0..1).
    pub fog: f32,
}

impl Light {
    /// Lit enough to draw its beam.
    pub fn lit(&self) -> bool {
        self.bright > 0.04
    }
}

/// Where a light is aimed: 16-bit pan and tilt (the programmer's value over the output, so dragging shows at once;
/// 0x8000 = the middle when it has no such channel).
pub fn aim16(e: &Engine, id: u32, d: &FixtureDef) -> (u16, u16) {
    let v = |ch: Option<usize>| ch.and_then(|c| e.fixture_slot(id, c)).map(|s| e.programmer.get(&s).copied().unwrap_or_else(|| e.output()[s]));
    let axis = |coarse: R, fine: R| match v(d.find(coarse)) {
        Some(hi) => (hi as u16) << 8 | v(d.find(fine)).unwrap_or(0) as u16,
        None => 0x8000,
    };
    (axis(R::Pan, R::PanFine), axis(R::Tilt, R::TiltFine))
}

/// 16-bit pan / tilt as 0..1.
pub fn pos_of16(a: (u16, u16)) -> (f32, f32) {
    (a.0 as f32 / 65535.0, a.1 as f32 / 65535.0)
}

/// An open slot (no pattern in the beam).
pub fn is_open(slot: &WheelSlot) -> bool {
    match slot.gobo {
        Some(g) => g.shape == GoboShape::Open,
        None => slot.image.trim().is_empty() || slot.name().to_lowercase().contains("open"),
    }
}

/// Every patched light in patch order: place, beam, colour, gobo.
pub fn lights(e: &Engine) -> Vec<Light> {
    let st = &e.show.stage;
    let places = room::places(&e.show);
    e.show
        .patch
        .iter()
        .enumerate()
        .map(|(k, f)| {
            let d = e.show.def_of(f);
            let mount = f.mount;
            let pos = places[k];
            let body = d.body();
            let moving = body.moves();
            let range = Range::of(d);
            let at = range.angles(pos_of16(aim16(e, f.id, d)));
            let goal = if moving { beam::to_room(&mount, beam::direction(at)) } else { mount.aim.map(norm).unwrap_or(default_aim(body, &mount)) };
            // a real head can't jump: drawn where its motors have got to
            let now = e.head_angles(f.id).filter(|_| moving).unwrap_or(at);
            let dir = if moving { beam::to_room(&mount, beam::direction(now)) } else { goal };
            let out = |ch: usize| e.fixture_slot(f.id, ch).map(|s| e.output()[s]).unwrap_or(0);
            // only heads and scanners have a gobo in the beam (a PAR's "gobo" channel is its programs); a laser's
            // wheel is its patterns
            let laser = body == Body::Laser;
            let gobo = d.gobo_wheels.first().filter(|_| moving || laser).and_then(|w| {
                let v = e.output()[e.fixture_slot(f.id, w.channel)?];
                let s = if laser { pattern_slot(d, w, v) } else { d.wheel_slot(w, v) }.filter(|s| !is_open(s))?;
                Some((w.slots.iter().position(|x| std::ptr::eq(x, s)), s.clone()))
            });
            // fixture_color includes the dimmer: split it into the colour and how bright it is
            let (r, g, b) = e.fixture_color(f.id);
            let mut peak = r.max(g).max(b) as f32;
            // no dimmer, shutter or colour channels to say how bright (most lasers): on when anything is sent
            let says = [R::Intensity, R::Shutter, R::Red, R::Green, R::Blue, R::White, R::Cyan].iter().any(|r| d.find(*r).is_some())
                || !d.color_wheels.is_empty();
            if !says && !(0..d.channel_count()).any(|c| out(c) > 0) {
                peak = 0.0;
            }
            let k = if peak > 0.0 { 255.0 / peak } else { 0.0 };
            let mut colour = [(r as f32 * k) as u8, (g as f32 * k) as u8, (b as f32 * k) as u8];
            // a laser whose colours switch on and off: the beams of each colour that is on, at full (unless a dimmer
            // says otherwise), the glow their mix
            let switches = if body == Body::Laser { d.laser_switches() } else { Vec::new() };
            let lit: Vec<[u8; 3]> = switches.iter().filter(|(c, _)| d.switched_on(*c, out(*c))).map(|s| s.1).collect();
            if !switches.is_empty() {
                peak = if lit.is_empty() { 0.0 } else { d.find(R::Intensity).map_or(255.0, |c| out(c) as f32) };
                colour = mix_of(&lit).unwrap_or(switches[0].1);
            }
            let beams = if !switches.is_empty() {
                if lit.is_empty() {
                    switches.iter().map(|s| s.1).collect()
                } else {
                    lit
                }
            } else if body == Body::Laser && !d.has_rgb() && d.color_wheels.is_empty() {
                laser_colours(&d.model)
            } else if let Some(many) = d.color_wheels.first().filter(|_| laser).and_then(|w| d.wheel_slot(w, out(w.channel))).and_then(|s| several_colours(&s.name())) {
                many
            } else {
                vec![colour]
            };
            let laser = if laser { LaserMove::of(d, &out) } else { LaserMove::default() };
            let fog = d.find(R::Fog).map(|c| out(c) as f32 / 255.0).unwrap_or(if body == Body::Fog { peak / 255.0 } else { 0.0 });
            Light {
                id: f.id,
                label: f.label.clone(),
                def: f.def,
                pos,
                head: if moving { head_of(st, pos, &mount) } else { st.clamp(origin(body, pos, &mount, dir)) },
                dir,
                goal,
                colour,
                bright: peak / 255.0,
                moving,
                mount,
                range,
                at,
                gobo_slot: gobo.as_ref().and_then(|g| g.0),
                gobo: gobo.map(|g| g.1),
                body,
                kind: crate::model3d::Kind::of(d),
                now,
                half: half_angle(body),
                beams,
                laser,
                fog,
            }
        })
        .collect()
}

/// A laser's pattern at value `v` of its pattern wheel: the slot it says, else the last slot at or below it (charts
/// list one value a pattern).
fn pattern_slot<'a>(d: &FixtureDef, w: &'a crate::fixture::Wheel, v: u8) -> Option<&'a WheelSlot> {
    d.wheel_slot(w, v).or_else(|| w.slots.iter().filter(|s| s.value <= v).max_by_key(|s| s.value))
}

/// A laser colour-wheel slot that shows several colours at once ("RGB", "CMY", "Rainbow"): its colours.
fn several_colours(name: &str) -> Option<Vec<[u8; 3]>> {
    let n = name.to_lowercase();
    if n.contains("rainbow") {
        Some(vec![[0xFF, 0x20, 0x20], [0xFF, 0xA0, 0x10], [0xFF, 0xF0, 0x20], [0x30, 0xFF, 0x50], [0x40, 0x60, 0xFF], [0xB0, 0x40, 0xFF]])
    } else if n.contains("rgb") {
        Some(vec![LASER_RED, LASER_GREEN, LASER_BLUE])
    } else if n.contains("cmy") {
        Some(vec![[0x20, 0xF0, 0xFF], [0xFF, 0x30, 0xF0], [0xFF, 0xF0, 0x20]])
    } else {
        None
    }
}

/// How much of a laser's spread its pattern fills at full size: half its angle, degrees.
pub const LASER_SPREAD: f32 = 25.0;

/// One thing a laser's channel does to its pattern: a fixed amount (`at`, 0..1) or moving by itself (`speed`, rounds a
/// second; minus = the other way; 0 = still at `at`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    pub at: f32,
    pub speed: f32,
}

impl Motion {
    /// From value `v` of channel `c`: its chart's range ("Position", "Auto movement slow-fast", "Rotation speed"),
    /// else the usual laser split: 0-127 a fixed amount, 128-255 moving by itself, faster up the range (`two_ways`:
    /// 128-191 one way, 192-255 the other).
    fn of(d: &FixtureDef, c: usize, v: u8, two_ways: bool) -> Motion {
        let ch = &d.channels[c];
        if let Some(r) = ch.ranges.iter().find(|r| (r.from..=r.to).contains(&v)) {
            let l = r.label.to_lowercase();
            let t = if r.to > r.from { (v - r.from) as f32 / (r.to - r.from) as f32 } else { 0.5 };
            let moving = ["auto", "speed", "move", "moving", "turn", "spin", "clockwise", "rotat", "flow", "wave"].iter().any(|w| l.contains(w))
                && !["no ", "stop", "position", "index", "angle", "static", "manual"].iter().any(|w| l.contains(w));
            if !moving {
                return Motion { at: t, speed: 0.0 };
            }
            let back = l.contains("counter") || l.contains("anti") || l.contains("ccw") || l.contains("reverse");
            let t = match (l.find("fast"), l.find("slow")) {
                (Some(f), Some(s)) if f < s => 1.0 - t,
                _ => t,
            };
            return Motion { at: 0.0, speed: (0.08 + 0.9 * t) * if back { -1.0 } else { 1.0 } };
        }
        if v < 128 {
            return Motion { at: v as f32 / 127.0, speed: 0.0 };
        }
        let (t, sign) = match two_ways {
            true if v >= 192 => ((v - 192) as f32 / 63.0, -1.0),
            true => ((v - 128) as f32 / 63.0, 1.0),
            false => ((v - 128) as f32 / 127.0, 1.0),
        };
        Motion { at: 0.0, speed: (0.08 + 0.9 * t) * sign }
    }
}

/// How a laser's pattern sits and moves, from its channels: where it is in its spread (`x` across, `y` up), how big
/// (`size`), turned round its beam (`turn`) and rolled round its two axes (`roll_x`, `roll_y`: a mirror flips it).
/// Both 3D views draw `pose` (the web big screen the same maths in bigscreen.js `laserPose`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LaserMove {
    pub x: Motion,
    pub y: Motion,
    pub size: Motion,
    pub turn: Motion,
    pub roll_x: Motion,
    pub roll_y: Motion,
}

/// Where a laser's pattern is at a moment: offset (in pattern sizes), size (1 = the whole spread), turned (radians),
/// squashed by its rolls (-1..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub turn: f32,
    pub sx: f32,
    pub sy: f32,
}

impl LaserMove {
    /// What a laser's channels (`out`: the value each sends) do to its pattern. Channels are found by their job
    /// (zoom, gobo rotation) or, on lasers, by their name: "X / Y position", "Pan / Tilt", "Size", "Rotation",
    /// "Mirror X / Y", "X / Y roll".
    pub fn of(d: &FixtureDef, out: &dyn Fn(usize) -> u8) -> LaserMove {
        let mut m = LaserMove::default();
        for (c, ch) in d.channels.iter().enumerate() {
            let n = ch.name.to_lowercase();
            let has = |w: &[&str]| w.iter().any(|x| n.contains(x));
            let axis_x = has(&["x-", "x ", " x", "mirrorx", "rollx", "x_"]) || n.ends_with('x');
            let axis_y = has(&["y-", "y ", " y", "mirrory", "rolly", "y_"]) || n.ends_with('y');
            let v = out(c);
            let slot = if has(&["mirror", "roll", "flip"]) || (has(&["rot"]) && (axis_x || axis_y) && !has(&["z"])) {
                if axis_x {
                    &mut m.roll_x
                } else if axis_y {
                    &mut m.roll_y
                } else {
                    continue;
                }
            } else if ch.role == R::GoboRot1 || has(&["rotat", "z-rot", "z rot", "spin"]) {
                m.turn = if ch.ranges.is_empty() { Motion::of(d, c, v, true) } else { Motion { at: 0.0, speed: spin_of(d, c, v) } };
                continue;
            } else if ch.role == R::Zoom || has(&["zoom", "size", "scale"]) {
                &mut m.size
            } else if ch.role == R::Pan || has(&["pan"]) || (axis_x && has(&["pos", "move", "offset", "axis", "shift"])) {
                &mut m.x
            } else if ch.role == R::Tilt || has(&["tilt"]) || (axis_y && has(&["pos", "move", "offset", "axis", "shift"])) {
                &mut m.y
            } else {
                continue;
            };
            *slot = Motion::of(d, c, v, false);
        }
        m
    }

    /// Where the pattern is at `time` (seconds).
    pub fn pose(&self, time: f32) -> Pose {
        use std::f32::consts::TAU;
        let swing = |m: &Motion| if m.speed != 0.0 { (time * m.speed.abs() * TAU).sin() * 0.6 } else { m.at * 0.6 };
        let roll = |m: &Motion| (m.at * PI + time * m.speed * TAU).cos();
        Pose {
            x: swing(&self.x),
            y: swing(&self.y),
            size: if self.size.speed != 0.0 { 0.6 + 0.4 * (time * self.size.speed.abs() * TAU).sin() } else { 1.0 - 0.75 * self.size.at },
            turn: self.turn.at * TAU + time * self.turn.speed * TAU,
            sx: roll(&self.roll_x),
            sy: roll(&self.roll_y),
        }
    }

    /// Direction of a point `p` of the pattern (-1..1, x right, y down) for a laser pointing along `dir` with `side`
    /// across its fan, posed `pose`.
    pub fn ray(dir: Vec3, side: Vec3, pose: &Pose, p: [f32; 2]) -> Vec3 {
        let (x, y) = (p[0] * pose.sx * pose.size, p[1] * pose.sy * pose.size);
        let (c, s) = (pose.turn.cos(), pose.turn.sin());
        let (x, y) = (x * c - y * s + pose.x, x * s + y * c - pose.y);
        let k = LASER_SPREAD.to_radians().tan();
        let up = cross3(dir, side);
        norm3([dir[0] + k * (x * side[0] - y * up[0]), dir[1] + k * (x * side[1] - y * up[1]), dir[2] + k * (x * side[2] - y * up[2])])
    }
}

fn cross3(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norm3(v: Vec3) -> Vec3 {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
    [v[0] / l, v[1] / l, v[2] / l]
}

/// How fine a pattern picture is sampled, and the most points a pattern is drawn with.
pub const PATTERN_GRID: usize = 48;
pub const PATTERN_POINTS: usize = 240;

/// The points a laser draws for a pattern picture: `mask` is `size` × `size` grey (light where it draws; the gobo masks
/// the 3D views use); every cell of a `PATTERN_GRID` grid with light in it, -1..1 (x right, y down), thinned evenly to
/// `PATTERN_POINTS`. The web big screen does the same with the same mask (bigscreen.js `patternPoints`).
pub fn pattern_points(mask: &[u8], size: usize) -> Vec<[f32; 2]> {
    let g = PATTERN_GRID;
    let mut pts = Vec::new();
    if size == 0 || mask.len() < size * size {
        return pts;
    }
    for gy in 0..g {
        for gx in 0..g {
            let (x0, x1) = (gx * size / g, ((gx + 1) * size / g).max(gx * size / g + 1));
            let (y0, y1) = (gy * size / g, ((gy + 1) * size / g).max(gy * size / g + 1));
            let lit = (y0..y1).any(|y| (x0..x1).any(|x| mask[y * size + x] > 110));
            if lit {
                pts.push([(gx as f32 + 0.5) / g as f32 * 2.0 - 1.0, (gy as f32 + 0.5) / g as f32 * 2.0 - 1.0]);
            }
        }
    }
    if pts.len() > PATTERN_POINTS {
        let n = pts.len();
        pts = (0..PATTERN_POINTS).map(|i| pts[i * n / PATTERN_POINTS]).collect();
    }
    pts
}

/// Which of a laser's `n` colours point `p` of its pattern is drawn in: the colours go round the pattern, a slice each.
pub fn pattern_colour(p: [f32; 2], n: usize) -> usize {
    let t = p[1].atan2(p[0]) / (2.0 * PI) + 0.5;
    ((t * n as f32) as usize).min(n.max(1) - 1)
}

/// The colour of beams `cols` together (their colours added, the brightest part at 255); None for none.
fn mix_of(cols: &[[u8; 3]]) -> Option<[u8; 3]> {
    let sum = cols.iter().fold([0u32; 3], |a, c| [a[0] + c[0] as u32, a[1] + c[1] as u32, a[2] + c[2] as u32]);
    let top = sum.iter().copied().max().filter(|t| *t > 0)?;
    Some(sum.map(|v| (v * 255 / top) as u8))
}

/// How fast a laser's pattern turns at value `v` of its rotation channel `c`, turns a second (+ clockwise, - the other
/// way, 0 still): from the chart's range it is in ("Clockwise rotation fast-slow", "No rotation"); a channel without a
/// chart turns slowly when it is up.
pub fn spin_of(d: &FixtureDef, c: usize, v: u8) -> f32 {
    let Some(ch) = d.channels.get(c) else { return 0.0 };
    let Some(r) = ch.ranges.iter().find(|r| (r.from..=r.to).contains(&v)) else {
        return if v > 0 && ch.ranges.is_empty() { 0.3 } else { 0.0 };
    };
    let l = r.label.to_lowercase();
    let turns = ["rot", "spin", "turn", "clockwise", "cw"].iter().any(|w| l.contains(w));
    if !turns || ["no rot", "stop", "index", "position", "no function"].iter().any(|w| l.contains(w)) {
        return 0.0;
    }
    let back = l.contains("counter") || l.contains("anti") || l.contains("ccw");
    // how far into the range from its slow end ("fast-slow" charts run the other way)
    let t = if r.to > r.from { (v - r.from) as f32 / (r.to - r.from) as f32 } else { 0.5 };
    let t = match (l.find("fast"), l.find("slow")) {
        (Some(f), Some(s)) if f < s => 1.0 - t,
        _ => t,
    };
    (0.08 + 0.9 * t) * if back { -1.0 } else { 1.0 }
}

/// A laser's colours from its model name when it has no colour channels ("CS-400RGB", "Clublaser30G"): the letters
/// after the last number. Green when the name doesn't say.
pub fn laser_colours(model: &str) -> Vec<[u8; 3]> {
    let word = |w: &str| -> Option<Vec<[u8; 3]>> {
        let tail: String = w.chars().rev().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().chars().rev().collect();
        let digits = w.len() > tail.len();
        (digits && !tail.is_empty() && tail.len() <= 4)
            .then(|| {
                tail.chars()
                    .map(|c| match c {
                        'r' => Some(LASER_RED),
                        'g' => Some(LASER_GREEN),
                        'b' => Some(LASER_BLUE),
                        'y' => Some([0xFF, 0xE0, 0x20]),
                        'v' => Some([0xA0, 0x40, 0xFF]),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()
            })
            .flatten()
    };
    let lower = model.to_lowercase();
    lower.split(|c: char| !c.is_ascii_alphanumeric()).find_map(word).unwrap_or_else(|| vec![LASER_GREEN])
}

// ----------------------------------------------------------------- the bodies

/// Straight up out of the base: up for a light on the floor, down for one hanging.
pub fn up(m: &Mount) -> Vec3 {
    [0.0, 0.0, if m.hanging { -1.0 } else { 1.0 }]
}

/// Where a light that can't move points when nobody has set it: out of the top, except fog machines and lasers,
/// which sit flat facing the front.
pub fn default_aim(body: Body, m: &Mount) -> Vec3 {
    match body {
        Body::Fog | Body::Laser => [0.0, 1.0, 0.0],
        _ => up(m),
    }
}

/// How far above the base (towards `up`) the body's pivot is, and how far in front of the pivot the light leaves.
pub fn pivot(body: Body) -> (f32, f32) {
    match body {
        Body::Par => (0.16, 0.10),
        Body::Bar => (0.09, 0.05),
        Body::Strobe => (0.13, 0.07),
        Body::Laser => (0.12, 0.13),
        Body::Effect => (0.10, 0.08),
        Body::Fog => (0.11, 0.28),
        Body::MovingHead | Body::Scanner => (0.30, 0.0),
    }
}

/// Where the light of a fixed light (one that can't move) leaves its body, pointing along `d`.
pub fn origin(body: Body, pos: Vec3, m: &Mount, d: Vec3) -> Vec3 {
    let (h, f) = pivot(body);
    add(add(pos, scale(up(m), h)), scale(d, f))
}

/// Half the angle of the beam each kind of light gives, in degrees.
pub fn half_angle(body: Body) -> f32 {
    match body {
        Body::MovingHead => 8.0,
        Body::Scanner => 6.0,
        Body::Par => 12.0,
        Body::Bar => 15.0,
        Body::Strobe => 35.0,
        Body::Effect => 3.0,
        Body::Laser | Body::Fog => 1.0,
    }
}

/// The body's long side for a light pointing along `d`, turned round it by `roll` degrees: level and across the way
/// it points when `roll` is 0 (left to right for a light pointing at the front or straight up / down).
pub fn side(d: Vec3, roll: f32) -> Vec3 {
    let s0 = if d[2].abs() < 0.98 { norm(cross(d, [0.0, 0.0, 1.0])) } else { [1.0, 0.0, 0.0] };
    let r = roll.to_radians();
    norm(add(scale(s0, r.cos()), scale(cross(d, s0), r.sin())))
}

/// A moving head's base: which way its front (the display) and its side face in the room.
pub fn base_axes(m: &Mount) -> (Vec3, Vec3) {
    let f = m.display_angle().to_radians();
    (beam::to_room(m, [f.cos(), f.sin(), 0.0]), beam::to_room(m, [-f.sin(), f.cos(), 0.0]))
}

/// A moving head's yoke at pan `pan` (degrees): across it (the arms are at its ends) and along it.
pub fn yoke_axes(m: &Mount, pan: f32) -> (Vec3, Vec3) {
    let p = pan.to_radians();
    (beam::to_room(m, [-p.sin(), p.cos(), 0.0]), beam::to_room(m, [p.cos(), p.sin(), 0.0]))
}

/// The name of a kind of light for the web (`static/bigscreen.js` places its model's parts and draws its beam by it).
pub fn body_key(b: Body) -> &'static str {
    match b {
        Body::MovingHead => "head",
        Body::Scanner => "scanner",
        Body::Par => "par",
        Body::Bar => "bar",
        Body::Strobe => "strobe",
        Body::Laser => "laser",
        Body::Effect => "effect",
        Body::Fog => "fog",
    }
}

// ----------------------------------------------------------------- vectors

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: Vec3, k: f32) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn norm(a: Vec3) -> Vec3 {
    let l = dot(a, a).sqrt();
    if l < 1e-9 {
        [0.0, 0.0, 1.0]
    } else {
        scale(a, 1.0 / l)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn laser_colours_from_the_name() {
        assert_eq!(laser_colours("CS-400RGB"), vec![[0xFF, 0x20, 0x20], [0x30, 0xFF, 0x50], [0x40, 0x60, 0xFF]]);
        assert_eq!(laser_colours("Clublaser30G"), vec![[0x30, 0xFF, 0x50]]);
        assert_eq!(laser_colours("Laser"), vec![[0x30, 0xFF, 0x50]]);
    }

    /// A made-up laser with a red and a green laser switched on and off, and a pattern that turns either way.
    pub(crate) fn red_green_laser() -> FixtureDef {
        use crate::fixture::{ChannelDef, ChannelRange};
        let ch = |name: &str, role, ranges: Vec<ChannelRange>| ChannelDef { name: name.into(), role, ranges, ..Default::default() };
        let switch = || vec![ChannelRange::new(0, 127, "Off"), ChannelRange::new(128, 255, "On")];
        let turns = vec![
            ChannelRange::new(0, 9, "No rotation"),
            ChannelRange::new(10, 120, "Clockwise rotation fast-slow"),
            ChannelRange::new(121, 134, "No rotation"),
            ChannelRange::new(135, 245, "Counter-clockwise rotation slow-fast"),
            ChannelRange::new(246, 255, "No rotation"),
        ];
        FixtureDef {
            manufacturer: "Made up".into(),
            model: "Party laser".into(),
            channels: vec![ch("Red laser", R::Red, switch()), ch("Green laser", R::Green, switch()), ch("Rotation", R::GoboRot1, turns)],
            ..Default::default()
        }
    }

    #[test]
    fn a_laser_switches_its_colours_and_turns() {
        let d = red_green_laser();
        assert_eq!(d.laser_switches(), vec![(0, LASER_RED), (1, LASER_GREEN)]);
        assert!(!d.switched_on(0, 100) && d.switched_on(0, 128) && d.switched_on(1, 255));
        assert_eq!((d.switch_value(0, true), d.switch_value(0, false)), (255, 0));
        assert_eq!(spin_of(&d, 2, 0), 0.0);
        assert!(LaserMove::of(&d, &|c| if c == 2 { 12 } else { 0 }).turn.speed > 0.8, "its rotation channel turns the pattern");
        assert_eq!(spin_of(&d, 2, 128), 0.0);
        assert!(spin_of(&d, 2, 12) > 0.8, "fast clockwise near the start of a fast-slow range");
        assert!((0.0..0.2).contains(&spin_of(&d, 2, 118)));
        assert!(spin_of(&d, 2, 240) < -0.8 && spin_of(&d, 2, 140) > -0.2);
        assert_eq!(mix_of(&[LASER_RED, LASER_GREEN]).map(|c| c[0] > 200 && c[1] > 200), Some(true));
        // a light with red and green LEDs that isn't a laser: nothing switches
        let mut spot = d.clone();
        spot.model = "Spot".into();
        assert!(spot.laser_switches().is_empty());
    }

    /// A pattern laser without a chart: channels found by name, 0-127 a fixed amount, 128-255 moving.
    #[test]
    fn a_pattern_lasers_channels_move_its_pattern() {
        use crate::fixture::ChannelDef;
        let names = ["Shutter", "Pattern", "Pan", "Tilt", "Zoom", "MirrorY", "MirrorX", "Rotation", "Blanking"];
        let d = FixtureDef { model: "Show laser".into(), channels: names.iter().map(|n| ChannelDef { name: (*n).into(), ..Default::default() }).collect(), ..Default::default() };
        let still = LaserMove::of(&d, &|_| 0);
        assert_eq!(still, LaserMove::default());
        let p = still.pose(3.0);
        assert_eq!((p.x, p.y, p.size, p.turn, p.sx, p.sy), (0.0, 0.0, 1.0, 0.0, 1.0, 1.0), "all at 0: the whole pattern, straight");
        let vals = [255, 0, 127, 0, 127, 0, 64, 160, 0];
        let m = LaserMove::of(&d, &|c| vals[c]);
        assert_eq!(m.x.at, 1.0);
        assert!(m.size.at == 1.0 && m.pose(0.0).size < 0.3, "small");
        assert!(m.roll_x.at > 0.49 && m.pose(0.0).sx.abs() < 0.02, "rolled side on");
        assert!(m.turn.speed > 0.0 && m.turn.speed < 0.6, "turning one way, slowly");
        assert_eq!(LaserMove::of(&d, &|c| if c == 7 { 250 } else { 0 }).turn.speed.signum(), -1.0, "the other way up the range");
        // a point of the pattern lands off the beam's line, and the middle on it
        let fwd = [0.0, 1.0, 0.0];
        let mid = LaserMove::ray(fwd, [1.0, 0.0, 0.0], &still.pose(0.0), [0.0, 0.0]);
        assert!((mid[1] - 1.0).abs() < 1e-6);
        let right = LaserMove::ray(fwd, [1.0, 0.0, 0.0], &still.pose(0.0), [1.0, 0.0]);
        assert!(right[0] > 0.4 && right[2].abs() < 1e-6);
    }

    /// A pattern picture's light cells become points; an empty one none; many are thinned.
    #[test]
    fn pattern_points_from_a_picture() {
        let size = 96;
        let mut mask = vec![0u8; size * size];
        for x in 0..size {
            mask[(size / 2) * size + x] = 255;
        }
        let pts = pattern_points(&mask, size);
        assert_eq!(pts.len(), PATTERN_GRID);
        assert!(pts.iter().all(|p| p[1].abs() < 0.05 && p[0].abs() < 1.0));
        assert!(pattern_points(&vec![0; size * size], size).is_empty());
        assert_eq!(pattern_points(&vec![255; size * size], size).len(), PATTERN_POINTS);
    }

    #[test]
    fn the_yoke_turns_with_pan() {
        let m = Mount::default();
        let (t0, h0) = yoke_axes(&m, 0.0);
        let (t9, h9) = yoke_axes(&m, 90.0);
        assert!(dot(t0, h0).abs() < 1e-5 && dot(t9, h9).abs() < 1e-5);
        assert!((dot(h0, t9).abs() - 1.0).abs() < 1e-5, "a quarter turn");
    }
}
