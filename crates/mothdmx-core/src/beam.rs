//! Where a moving head points.
//!
//! A moving head's own frame: z goes straight out of the top of its base (up for a light standing on the
//! floor, down for one hanging from a truss). Pan turns the head about z, tilt leans it away from z. With pan
//! and tilt in the middle of their DMX range the beam points straight along z (fixture profiles usually
//! assume 540° pan and 270° tilt, centred).
//!
//! So the middle of a pan/tilt grid is a pole. There, pan only spins the beam on the spot, and a circle drawn
//! round the middle of the grid crosses the pole twice: it comes out as a figure 8 on the ceiling. The disc view
//! (`Disc`) has no such pole: its middle is straight up, the distance from the middle is how far the head leans
//! and the angle is which way, like a map of the room seen from above. Shapes are made in real angles round
//! where the light points (`Disc::around`), so a circle is a circle wherever the light is aimed.

use crate::fixture::{FixtureDef, Mount};

pub type Vec3 = [f32; 3];

/// The usual ranges, used when a fixture doesn't say.
pub const DEFAULT_PAN: u16 = 540;
pub const DEFAULT_TILT: u16 = 270;

/// How far a fixture turns (pan) and leans (tilt) over its whole DMX range, in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub pan: f32,
    pub tilt: f32,
}

impl Default for Range {
    fn default() -> Self {
        Range { pan: DEFAULT_PAN as f32, tilt: DEFAULT_TILT as f32 }
    }
}

impl Range {
    pub fn of(d: &FixtureDef) -> Range {
        Range {
            pan: d.pan_range.unwrap_or(DEFAULT_PAN).max(1) as f32,
            tilt: d.tilt_range.unwrap_or(DEFAULT_TILT).max(1) as f32,
        }
    }

    /// Pan/tilt angles (degrees from the middle) for DMX positions 0..1.
    pub fn angles(&self, pos: (f32, f32)) -> (f32, f32) {
        ((pos.0 - 0.5) * self.pan, (pos.1 - 0.5) * self.tilt)
    }

    /// DMX positions 0..1 for pan/tilt angles, clamped to what the fixture can do.
    pub fn positions(&self, a: (f32, f32)) -> (f32, f32) {
        ((a.0 / self.pan + 0.5).clamp(0.0, 1.0), (a.1 / self.tilt + 0.5).clamp(0.0, 1.0))
    }

    fn pan_ok(&self, pan: f32) -> bool {
        pan.abs() <= self.pan / 2.0 + 0.01
    }
}

/// Beam direction for pan/tilt angles in degrees.
pub fn direction(a: (f32, f32)) -> Vec3 {
    let (p, t) = (a.0.to_radians(), a.1.to_radians());
    [t.sin() * p.cos(), t.sin() * p.sin(), t.cos()]
}

/// How far `d` leans away from straight out of the top, in degrees (0..180).
pub fn lean(d: Vec3) -> f32 {
    d[2].clamp(-1.0, 1.0).acos().to_degrees()
}

/// Angle between two directions, in degrees.
pub fn angle_between(a: Vec3, b: Vec3) -> f32 {
    dot(a, b).clamp(-1.0, 1.0).acos().to_degrees()
}

/// The two ways of pointing along `d`: (pan, lean) and (pan + 180°, −lean), each moved by whole turns of pan to be
/// as close as it can to `near`.
fn candidates(d: Vec3, near: (f32, f32)) -> [(f32, f32); 2] {
    let t = lean(d);
    // straight along the axis: any pan will do, so keep it where it is
    let p = if d[0].hypot(d[1]) < 1e-5 { near.0 } else { d[1].atan2(d[0]).to_degrees() };
    let closest = |p: f32| p + 360.0 * ((near.0 - p) / 360.0).round();
    [(closest(p), t), (closest(p + 180.0), -t)]
}

fn cost(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs()
}

/// Pan/tilt (degrees) pointing along `d` that is closest to `near`, whatever the fixture's limits. Following a
/// moving target with it keeps pan and tilt continuous, also when the beam passes straight up.
pub fn follow(d: Vec3, near: (f32, f32)) -> (f32, f32) {
    let [a, b] = candidates(d, near);
    if cost(a, near) <= cost(b, near) {
        a
    } else {
        b
    }
}

/// Pan/tilt (degrees) within the fixture's range that points along `d`, or as close as it gets, nearest to `near`.
pub fn aim(d: Vec3, r: Range, near: (f32, f32)) -> (f32, f32) {
    let half_t = r.tilt / 2.0;
    let mut best: Option<(f32, f32)> = None;
    for (p, t) in candidates(d, near) {
        // leaning further than the tilt goes: as far as it can
        let t = t.clamp(-half_t, half_t);
        for k in -2..=2 {
            let c = (p + 360.0 * k as f32, t);
            if r.pan_ok(c.0) && best.map_or(true, |b| cost(c, near) < cost(b, near)) {
                best = Some(c);
            }
        }
    }
    // a pan range under 360° can't face every way
    best.unwrap_or_else(|| {
        let a = follow(d, near);
        (a.0.clamp(-r.pan / 2.0, r.pan / 2.0), a.1.clamp(-half_t, half_t))
    })
}

/// Tilt (degrees) that gets closest to `d` with pan held at `pan` (Lock pan).
pub fn tilt_towards(d: Vec3, pan: f32) -> f32 {
    let (s, c) = pan.to_radians().sin_cos();
    (d[0] * c + d[1] * s).atan2(d[2]).to_degrees()
}

/// Pan (degrees) within the range that gets closest to `d` with tilt held at `tilt` (Lock tilt), nearest to
/// `near`.
pub fn pan_towards(d: Vec3, tilt: f32, r: Range, near: f32) -> f32 {
    let p = d[1].atan2(d[0]).to_degrees() + if tilt < 0.0 { 180.0 } else { 0.0 };
    let p = p + 360.0 * ((near - p) / 360.0).round();
    [p, p - 360.0, p + 360.0].into_iter().filter(|c| r.pan_ok(*c)).min_by(|a, b| (a - near).abs().total_cmp(&(b - near).abs())).unwrap_or(near)
}

/// The direction in the room (x to the right and y towards the front as you face the front, z up) of direction `d`
/// of a light mounted as `m`. Matches the disc: its top is the front, its right is the room's right.
pub fn to_room(m: &Mount, d: Vec3) -> Vec3 {
    let l = lean(d).to_radians();
    let a = if d[0].hypot(d[1]) < 1e-6 { 0.0 } else { d[1].atan2(d[0]) };
    let mut s = a - m.front.unwrap_or(0.0).to_radians();
    if m.mirror != m.hanging {
        s = -s;
    }
    [l.sin() * s.sin(), l.sin() * s.cos(), if m.hanging { -l.cos() } else { l.cos() }]
}

/// The light's own direction (as `direction` gives it) for direction `r` in the room; the opposite of `to_room`.
pub fn from_room(m: &Mount, r: Vec3) -> Vec3 {
    let len = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt().max(1e-9);
    let z = if m.hanging { -r[2] } else { r[2] } / len;
    let l = z.clamp(-1.0, 1.0).acos();
    let mut s = if r[0].hypot(r[1]) < 1e-9 { 0.0 } else { r[0].atan2(r[1]) };
    if m.mirror != m.hanging {
        s = -s;
    }
    let a = s + m.front.unwrap_or(0.0).to_radians();
    [l.sin() * a.cos(), l.sin() * a.sin(), l.cos()]
}

/// "Seen from above": a disc whose middle is straight out of the top of the light, whose distance from the middle
/// is how far the head leans (`edge` degrees at the rim) and whose angle is the way it leans. x goes right and y
/// down, as on screen; pan 0 leans towards the top, more pan goes clockwise. `turn` rotates the view clockwise
/// (degrees) and `mirror` flips it left to right, so it can match the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub edge: f32,
    pub turn: f32,
    pub mirror: bool,
}

impl Default for Disc {
    fn default() -> Self {
        Disc { edge: DEFAULT_TILT as f32 / 2.0, turn: 0.0, mirror: false }
    }
}

impl Disc {
    /// The disc for a light mounted as `m`: its front at the top, and turned over when it hangs (seen from above,
    /// a hanging light's pan goes round the other way).
    pub fn mounted(edge: f32, m: &Mount) -> Disc {
        Disc { edge, turn: -m.front.unwrap_or(0.0), mirror: m.mirror != m.hanging }
    }

    /// Which way `d` faces, as the light's own pan angle in degrees (None when it points straight along its axis).
    pub fn facing(d: Vec3) -> Option<f32> {
        (lean(d) > 10.0 && lean(d) < 170.0).then(|| d[1].atan2(d[0]).to_degrees())
    }

    /// Where direction `d` is on the disc (radius 1 = `edge`).
    pub fn point(&self, d: Vec3) -> (f32, f32) {
        let r = lean(d) / self.edge;
        let a = if d[0].hypot(d[1]) < 1e-6 { 0.0 } else { d[1].atan2(d[0]) } + self.turn.to_radians();
        let x = r * a.sin();
        (if self.mirror { -x } else { x }, -r * a.cos())
    }

    /// The direction at point `p` of the disc.
    pub fn direction(&self, p: (f32, f32)) -> Vec3 {
        let x = if self.mirror { -p.0 } else { p.0 };
        let r = x.hypot(p.1);
        if r < 1e-9 {
            return [0.0, 0.0, 1.0];
        }
        let a = x.atan2(-p.1) - self.turn.to_radians();
        let t = (r * self.edge).to_radians();
        [t.sin() * a.cos(), t.sin() * a.sin(), t.cos()]
    }

    /// The direction `size` degrees from `centre` towards shape point `s` (x right, y down, the shape's edge at 1).
    /// Shapes keep their real form wherever the light points, and line up with the disc.
    pub fn around(&self, centre: Vec3, s: (f32, f32), size: f32) -> Vec3 {
        let len = s.0.hypot(s.1);
        if len < 1e-6 {
            return centre;
        }
        let (u, v) = self.axes(centre);
        let w = norm(add(scale(u, s.0), scale(v, s.1)));
        let b = (size * len).to_radians();
        norm(add(scale(centre, b.cos()), scale(w, b.sin())))
    }

    /// Unit directions at `c` that go right and down on the disc, square to each other and to `c`.
    fn axes(&self, c: Vec3) -> (Vec3, Vec3) {
        let p = self.point(c);
        let e = 1e-3;
        let flat = |a: Vec3| sub(a, scale(c, dot(a, c)));
        let u = norm(flat(sub(self.direction((p.0 + e, p.1)), self.direction((p.0 - e, p.1)))));
        let v = flat(sub(self.direction((p.0, p.1 + e)), self.direction((p.0, p.1 - e))));
        (u, norm(sub(v, scale(u, dot(v, u)))))
    }
}

/// The six classic shapes, in their usual order.
pub const SHAPE_COUNT: usize = 6;

/// A point of `shape` (0 rectangle, 1 circle, 2 figure eight, 3 line left-right, 4 line up-down, 5 triangle) at
/// `phase` 0..1, in -1..1 with y down.
pub fn shape_point(shape: usize, phase: f32) -> (f32, f32) {
    let phase = phase.rem_euclid(1.0);
    let a = phase * std::f32::consts::TAU;
    match shape {
        0 => {
            let q = phase * 4.0;
            let f = q.fract();
            match q as u32 {
                0 => (-1.0 + 2.0 * f, -1.0),
                1 => (1.0, -1.0 + 2.0 * f),
                2 => (1.0 - 2.0 * f, 1.0),
                _ => (-1.0, 1.0 - 2.0 * f),
            }
        }
        1 => (a.cos(), a.sin()),
        2 => (a.sin(), (2.0 * a).sin() / 1.5),
        3 => (a.sin(), 0.0),
        4 => (0.0, a.sin()),
        _ => {
            let q = phase * 3.0;
            let pts = [(0.0f32, -1.0f32), (1.0, 1.0), (-1.0, 1.0), (0.0, -1.0)];
            let k = (q as usize).min(2);
            let f = q - k as f32;
            (pts[k].0 + (pts[k + 1].0 - pts[k].0) * f, pts[k].1 + (pts[k + 1].1 - pts[k].1) * f)
        }
    }
}

/// One fixture going round a shape.
#[derive(Clone, Debug)]
pub struct ShapeRun {
    /// The shape goes round this direction (where the light pointed when it started, or was aimed since).
    pub centre: Vec3,
    /// Rounds gone (counts down again while the shape runs backwards).
    pub phase: f32,
    /// 1 forwards, -1 backwards (after reaching the end of the pan range).
    pub dir: f32,
    /// Pan/tilt sent last, in degrees.
    pub last: (f32, f32),
}

impl ShapeRun {
    /// Start round the direction pan/tilt `at` (degrees) points.
    pub fn new(at: (f32, f32)) -> Self {
        ShapeRun { centre: direction(at), phase: 0.0, dir: 1.0, last: at }
    }

    /// Go on by `rounds` and return the pan/tilt (degrees) to send. A shape round the straight-up point needs pan
    /// to keep turning; at the end of the pan range it goes back the other way instead of swinging all the way
    /// round.
    pub fn step(&mut self, disc: &Disc, shape: usize, size: f32, offset: f32, rounds: f32, r: Range) -> (f32, f32) {
        self.step_with(disc, &|ph| shape_point(shape, ph + offset), size, rounds, r)
    }

    /// `step` for any pattern: `point(phase)` gives the pattern's point `phase` rounds in (x right, y down, -1..1).
    pub fn step_with(&mut self, disc: &Disc, point: &dyn Fn(f32) -> (f32, f32), size: f32, rounds: f32, r: Range) -> (f32, f32) {
        let half_t = r.tilt / 2.0;
        for _ in 0..2 {
            let ph = self.phase + self.dir * rounds;
            let d = disc.around(self.centre, point(ph), size);
            let a = follow(d, self.last);
            if r.pan_ok(a.0) {
                self.phase = ph;
                self.last = (a.0, a.1.clamp(-half_t, half_t));
                return self.last;
            }
            self.dir = -self.dir;
        }
        // neither way fits (a pan range under 360°): as close as it gets
        let d = disc.around(self.centre, point(self.phase), size);
        self.last = aim(d, r, self.last);
        self.last
    }
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: Vec3, k: f32) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn norm(a: Vec3) -> Vec3 {
    let l = dot(a, a).sqrt();
    if l < 1e-12 {
        [0.0, 0.0, 1.0]
    } else {
        scale(a, 1.0 / l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn middle_of_pan_and_tilt_points_straight_up() {
        let r = Range::default();
        let d = direction(r.angles((0.5, 0.5)));
        assert!(close(lean(d), 0.0, 0.01));
        // tilt a third of the way up a 270° range: 45° off vertical
        assert!(close(lean(direction(r.angles((0.3, 2.0 / 3.0)))), 45.0, 0.1));
        assert_eq!(r.positions(r.angles((0.25, 0.8))), (0.25, 0.8));
    }

    #[test]
    fn a_circle_round_the_middle_of_the_grid_is_a_figure_8_on_the_ceiling() {
        // what the old shapes did: a circle in pan/tilt numbers round DMX 128/128
        let r = Range::default();
        let passes = (0..200)
            .map(|i| {
                let a = i as f32 / 200.0 * std::f32::consts::TAU;
                lean(direction(r.angles((0.5 + 0.125 * a.cos(), 0.5 + 0.125 * a.sin()))))
            })
            .filter(|l| *l < 2.0)
            .count();
        assert!(passes >= 2, "the beam goes through straight up twice a round");
    }

    #[test]
    fn a_circle_round_straight_up_stays_a_circle() {
        let r = Range::default();
        let disc = Disc::default();
        let mut run = ShapeRun::new((0.0, 0.0));
        for _ in 0..1000 {
            let a = run.step(&disc, 1, 25.0, 0.0, 0.01, r);
            // every point is 25° from vertical: a circle on the ceiling
            assert!(close(lean(direction(a)), 25.0, 0.2), "{a:?}");
        }
    }

    #[test]
    fn going_round_straight_up_turns_back_at_the_end_of_the_pan_range() {
        let r = Range::default();
        let disc = Disc::default();
        let mut run = ShapeRun::new((0.0, 0.0));
        // the first step moves out from the middle onto the circle
        let mut prev = run.step(&disc, 1, 20.0, 0.0, 0.01, r);
        let mut turned = false;
        for _ in 0..2000 {
            let a = run.step(&disc, 1, 20.0, 0.0, 0.01, r);
            assert!(a.0.abs() <= 270.01, "pan stays in range: {a:?}");
            assert!(cost(a, prev) < 20.0, "no swing round: {prev:?} -> {a:?}");
            turned |= run.dir < 0.0;
            prev = a;
        }
        assert!(turned);
    }

    #[test]
    fn shapes_keep_their_size_wherever_the_light_points() {
        let r = Range::default();
        let disc = Disc::default();
        // pointing at a wall, and half way up
        for at in [(30.0, 90.0), (-100.0, 45.0), (0.0, -60.0)] {
            let mut run = ShapeRun::new(at);
            let centre = run.centre;
            for _ in 0..100 {
                let a = run.step(&disc, 1, 15.0, 0.0, 0.01, r);
                assert!(close(angle_between(direction(a), centre), 15.0, 0.2), "{at:?} {a:?}");
            }
        }
    }

    #[test]
    fn passing_straight_up_keeps_pan_still() {
        // a line through the middle of the disc tilts through vertical instead of spinning pan round
        let r = Range::default();
        let disc = Disc::default();
        let mut run = ShapeRun::new((40.0, 0.0));
        // the first step turns the head to face along the line
        let mut prev = run.step(&disc, 3, 30.0, 0.0, 0.01, r);
        for _ in 0..300 {
            let a = run.step(&disc, 3, 30.0, 0.0, 0.01, r);
            assert!(cost(a, prev) < 10.0, "{prev:?} -> {a:?}");
            prev = a;
        }
    }

    #[test]
    fn disc_points_and_directions_match() {
        for disc in [Disc::default(), Disc { edge: 90.0, turn: 90.0, mirror: true }, Disc { edge: 135.0, turn: 225.0, mirror: false }] {
            for p in [(0.0, 0.0), (0.3, -0.2), (-0.5, 0.5), (0.0, 0.66)] {
                let q = disc.point(disc.direction(p));
                assert!(close(q.0, p.0, 1e-4) && close(q.1, p.1, 1e-4), "{disc:?} {p:?} {q:?}");
            }
        }
        // pan 0 leaning forward is at the top, pan 90 on the right
        let disc = Disc::default();
        let up = disc.point(direction((0.0, 45.0)));
        assert!(close(up.0, 0.0, 1e-4) && up.1 < 0.0);
        let right = disc.point(direction((90.0, 45.0)));
        assert!(right.0 > 0.0 && close(right.1, 0.0, 1e-4));
    }

    #[test]
    fn the_front_goes_to_the_top_and_hanging_turns_the_disc_over() {
        // the light faces the front of the room at pan 120°
        let d = direction((120.0, 60.0));
        let m = Mount { front: Disc::facing(d), ..Mount::default() };
        let p = Disc::mounted(135.0, &m).point(d);
        assert!(close(p.0, 0.0, 1e-4) && p.1 < 0.0, "{p:?}");
        // pan a bit more goes one way round; the same light hanging goes the other way
        let more = direction((150.0, 60.0));
        let standing = Disc::mounted(135.0, &m).point(more);
        let hanging = Disc::mounted(135.0, &Mount { hanging: true, ..m }).point(more);
        assert!(standing.0 * hanging.0 < 0.0, "{standing:?} {hanging:?}");
        let mirrored = Disc::mounted(135.0, &Mount { hanging: true, mirror: true, ..m }).point(more);
        assert!(close(mirrored.0, standing.0, 1e-4));
        // straight up has no direction to call the front
        assert_eq!(Disc::facing([0.0, 0.0, 1.0]), None);
    }

    #[test]
    fn room_directions_match_the_disc() {
        for m in [
            Mount::default(),
            Mount { front: Some(-60.0), ..Mount::default() },
            Mount { front: Some(120.0), hanging: true, ..Mount::default() },
            Mount { front: Some(30.0), mirror: true, ..Mount::default() },
        ] {
            let disc = Disc::mounted(135.0, &m);
            for d in [direction((10.0, 40.0)), direction((-100.0, 90.0)), direction((200.0, 120.0))] {
                let r = to_room(&m, d);
                assert!(angle_between(from_room(&m, r), d) < 0.05, "{m:?} {d:?}");
                // the disc's top is the front (+y) and its right is the room's right (+x)
                let p = disc.point(d);
                let flat = r[0].hypot(r[1]);
                if flat > 1e-3 {
                    assert!((p.0 / p.0.hypot(p.1) - r[0] / flat).abs() < 1e-3, "{m:?} {p:?} {r:?}");
                    assert!((-p.1 / p.0.hypot(p.1) - r[1] / flat).abs() < 1e-3, "{m:?} {p:?} {r:?}");
                }
                // straight out of the top is up when standing, down when hanging
                assert!((r[2] - if m.hanging { -d[2] } else { d[2] }).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn shapes_line_up_with_the_disc() {
        let disc = Disc { edge: 135.0, turn: 30.0, mirror: true };
        for centre in [[0.0, 0.0, 1.0], direction((70.0, 50.0))] {
            let c = disc.point(centre);
            let right = disc.point(disc.around(centre, (1.0, 0.0), 10.0));
            let down = disc.point(disc.around(centre, (0.0, 1.0), 10.0));
            assert!(right.0 > c.0 + 0.03 && close(right.1, c.1, 0.02), "{c:?} {right:?}");
            assert!(down.1 > c.1 + 0.03 && close(down.0, c.0, 0.02), "{c:?} {down:?}");
        }
    }

    #[test]
    fn aiming_picks_the_nearest_way_the_fixture_can_reach() {
        let r = Range::default();
        // already at pan 200: stays round there instead of swinging back to 20 with the tilt flipped
        let a = aim(direction((200.0, 30.0)), r, (190.0, 25.0));
        assert!(close(a.0, 200.0, 0.01) && close(a.1, 30.0, 0.01), "{a:?}");
        // pan 300 is past the end of a 540° range: the other way round
        let a = aim(direction((300.0, 30.0)), r, (250.0, 30.0));
        assert!(r.pan_ok(a.0) && close(angle_between(direction(a), direction((300.0, 30.0))), 0.0, 0.05), "{a:?}");
        // a 180° tilt can't lean past level
        let a = aim(direction((0.0, 120.0)), Range { pan: 540.0, tilt: 180.0 }, (0.0, 0.0));
        assert!(close(a.1.abs(), 90.0, 0.01), "{a:?}");
    }
}
