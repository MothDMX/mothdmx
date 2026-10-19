//! What of the things in the room another thing hides: the 3D views draw those stretches of their outlines dashed over
//! what is in front, so a table behind a tall cupboard can still be seen. The desktop and the web big screen
//! (`hiddenOutlines` in bigscreen.js) work it out the same way.
//!
//! A thing's outline is the edges of its convex parts that would be seen with nothing else there (`edges`): a box's
//! edges next to a side facing the eye, a round shape's rims and its sides' edges as seen, a ball's rim. A stretch of it
//! is hidden when another thing is in front of it and none of its own other parts is (a table's legs under its top
//! stay out of sight). Things the views leave out (flat on a wall the eye can't see, `Prop::seen_from`) neither hide
//! anything nor show.

use crate::beam::Vec3;
use crate::props::{Part, Prop, Unit};
use crate::view3d::{add, cross, dot, norm, scale, sub};
use std::f32::consts::TAU;

/// How many straight pieces a round rim is made of.
const ROUND: usize = 32;
/// How far in front of a point something has to be to hide it (metres): a thing standing on another isn't hidden by
/// it where they touch.
const CLEAR: f32 = 0.01;
/// How many times the end of a hidden stretch is looked for between two looks along the edge.
const FIND: usize = 4;

/// A stretch of a thing's outline another thing hides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hidden {
    /// Which thing (an index into the things given).
    pub thing: usize,
    pub from: Vec3,
    pub to: Vec3,
}

/// The colour its dashes are drawn in on a thing of colour `rgb`: its own colour, much lighter, so it shows on the dark
/// room and on what hides it.
pub fn colour(rgb: [u8; 3]) -> [u8; 3] {
    const LIGHT: [u8; 3] = [0xDC, 0xE6, 0xF2];
    std::array::from_fn(|i| (rgb[i] as f32 * 0.4 + LIGHT[i] as f32 * 0.6).round() as u8)
}

fn len(v: Vec3) -> f32 {
    dot(v, v).sqrt()
}

/// The edges of `part` an eye at `eye` would see with nothing else in the way (not those behind the part itself).
pub fn edges(part: &Part, eye: Vec3) -> Vec<(Vec3, Vec3)> {
    let mut out = Vec::new();
    match part.unit {
        Unit::Cube => {
            // whether the side across axis `ax` at end `s` (-1 or 1) faces the eye
            let side = |ax: usize, s: f32| {
                let mut u = [0.0; 3];
                u[ax] = s;
                dot(part.turned(u), sub(eye, part.point(u))) > 0.0
            };
            for i in 0..3 {
                let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                for sj in [-1.0, 1.0] {
                    for sk in [-1.0, 1.0] {
                        if !side(j, sj) && !side(k, sk) {
                            continue;
                        }
                        let mut a = [0.0; 3];
                        a[i] = -1.0;
                        a[j] = sj;
                        a[k] = sk;
                        let mut b = a;
                        b[i] = 1.0;
                        out.push((part.point(a), part.point(b)));
                    }
                }
            }
        }
        Unit::Tube | Unit::Disc => {
            // round in axes `i`, `j` round its axis `a` (z for a tube, its own y for a disc)
            let (a, i, j) = part.unit.axes().unwrap_or((2, 0, 1));
            let own = part.unturn(sub(eye, part.mid));
            let top = own[a] > part.half[a];
            let bottom = own[a] < -part.half[a];
            let unit = |t: f32, z: f32| {
                let mut u = [0.0; 3];
                (u[i], u[j], u[a]) = (t.cos(), t.sin(), z);
                u
            };
            let ring = |t: f32, z: f32| part.point(unit(t, z));
            // how much the side at angle `t` faces the eye (above 0: it does)
            let facing = |t: f32| {
                let (s, c) = t.sin_cos();
                let mut n = [0.0; 3];
                (n[i], n[j]) = (c / part.half[i].max(1e-4), s / part.half[j].max(1e-4));
                dot(part.turned(n), sub(eye, ring(t, 0.0)))
            };
            for m in 0..ROUND {
                let (t0, t1) = (TAU * m as f32 / ROUND as f32, TAU * (m + 1) as f32 / ROUND as f32);
                let seen = facing((t0 + t1) / 2.0) > 0.0;
                if seen || top {
                    out.push((ring(t0, 1.0), ring(t1, 1.0)));
                }
                if seen || bottom {
                    out.push((ring(t0, -1.0), ring(t1, -1.0)));
                }
                // where the side turns away: an edge as seen, from the bottom to the top
                let (f0, f1) = (facing(t0), facing(t1));
                if (f0 > 0.0) != (f1 > 0.0) {
                    let t = t0 + (t1 - t0) * f0 / (f0 - f1);
                    out.push((ring(t, -1.0), ring(t, 1.0)));
                }
            }
        }
        Unit::Ball => {
            // in the unit ball's own space, the rim seen from `e` is the circle of the points p with p·e = 1
            let own = part.unturn(sub(eye, part.mid));
            let e: Vec3 = std::array::from_fn(|i| own[i] / part.half[i].max(1e-4));
            let l2 = dot(e, e);
            if l2 <= 1.0 {
                return out;
            }
            let mid = scale(e, 1.0 / l2);
            let r = (1.0 - 1.0 / l2).sqrt();
            let other = if e[2].abs() < 0.9 * l2.sqrt() { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
            let u = norm(cross(e, other));
            let w = cross(norm(e), u);
            let at = |m: usize| {
                let (s, c) = (TAU * m as f32 / ROUND as f32).sin_cos();
                part.point(add(mid, add(scale(u, r * c), scale(w, r * s))))
            };
            for m in 0..ROUND {
                out.push((at(m), at(m + 1)));
            }
        }
    }
    out
}

/// The stretches of the things' outlines that another of them hides from an eye at `eye`. `step` is how finely to look
/// along them (an angle seen from the eye, in radians: a few pixels' worth).
pub fn hidden(things: &[Prop], eye: Vec3, step: f32) -> Vec<Hidden> {
    let parts: Vec<(usize, Vec<Part>)> = things.iter().enumerate().filter(|(_, q)| q.seen_from(eye)).map(|(i, q)| (i, q.parts())).collect();
    if parts.len() < 2 {
        return Vec::new();
    }
    // whether part `q` is in front of a point `dist` along the ray from the eye along `r` (unit)
    let before = |q: &Part, r: Vec3, dist: f32| {
        // the ball round it first: most parts are nowhere near the ray
        let (to, reach) = (sub(q.mid, eye), len(q.half));
        let along = dot(to, r);
        if along + reach < 0.0 || along - reach > dist || dot(to, to) - along * along > reach * reach {
            return false;
        }
        q.hit(eye, r).is_some_and(|t| t < dist - CLEAR)
    };
    let mut out = Vec::new();
    for (n, (i, ps)) in parts.iter().enumerate() {
        for (k, part) in ps.iter().enumerate().filter(|(_, p)| p.outlined()) {
            for (a, b) in edges(part, eye) {
                // the parts that could be in front of some of it: near the flat through the eye and the edge, and
                // not wholly beyond it (most edges have none from another thing: nothing to look for)
                let (da, db) = (sub(a, eye), sub(b, eye));
                let far = len(da).max(len(db));
                let flat = cross(da, db);
                let wide = len(flat);
                let near = |q: &&Part| {
                    let (to, reach) = (sub(q.mid, eye), len(q.half));
                    len(to) - reach < far && (wide < 1e-9 || dot(to, flat).abs() / wide <= reach)
                };
                let others: Vec<&Part> = parts.iter().enumerate().filter(|(m, _)| *m != n).flat_map(|(_, (_, q))| q).filter(near).collect();
                if others.is_empty() {
                    continue;
                }
                let own: Vec<&Part> = ps.iter().enumerate().filter(|(m, _)| *m != k).map(|(_, q)| q).filter(near).collect();
                // whether its point `p` is hidden: behind another thing, not behind its own other parts
                let hides = |p: Vec3| {
                    let d = sub(p, eye);
                    let dist = len(d);
                    if dist < 1e-4 {
                        return false;
                    }
                    let r = scale(d, 1.0 / dist);
                    others.iter().any(|q| before(q, r, dist)) && !own.iter().any(|q| before(q, r, dist))
                };
                let at = |f: f32| add(a, scale(sub(b, a), f));
                let cos = dot(da, db) / (len(da) * len(db)).max(1e-9);
                let n = (cos.clamp(-1.0, 1.0).acos() / step.max(1e-4)).ceil().clamp(1.0, 256.0) as usize;
                // where along the edge it goes from seen to hidden (or back) between `seen` and `hid`
                let find = |mut seen: f32, mut hid: f32| {
                    for _ in 0..FIND {
                        let f = (seen + hid) / 2.0;
                        if hides(at(f)) {
                            hid = f;
                        } else {
                            seen = f;
                        }
                    }
                    (seen + hid) / 2.0
                };
                let mut start: Option<f32> = None;
                let mut was = false;
                for m in 0..=n {
                    let f = m as f32 / n as f32;
                    let now = hides(at(f));
                    let last = (m as f32 - 1.0) / n as f32;
                    match (was, now) {
                        (false, true) => start = Some(if m == 0 { 0.0 } else { find(last, f) }),
                        (true, false) => {
                            let s = start.take().unwrap_or(0.0);
                            out.push(Hidden { thing: *i, from: at(s), to: at(find(f, last)) });
                        }
                        _ => {}
                    }
                    was = now;
                }
                if let Some(s) = start {
                    out.push(Hidden { thing: *i, from: at(s), to: b });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::PropKind;

    fn block(pos: Vec3, size: Vec3) -> Prop {
        Prop { kind: PropKind::Block, pos, size, ..Default::default() }
    }

    /// How long the hidden stretches of thing `i` are in all.
    fn hidden_len(h: &[Hidden], i: usize) -> f32 {
        h.iter().filter(|s| s.thing == i).map(|s| len(sub(s.to, s.from))).sum()
    }

    #[test]
    fn a_box_shows_the_edges_next_to_the_sides_it_turns_to_the_eye() {
        let b = block([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let part = b.parts()[0];
        // from in front, level with its middle: only the front side faces the eye
        assert_eq!(edges(&part, [0.0, -5.0, 0.5]).len(), 4);
        // from above a corner: three sides, nine edges
        assert_eq!(edges(&part, [4.0, -4.0, 4.0]).len(), 9);
    }

    #[test]
    fn round_shapes_have_their_rims_and_the_edges_of_their_sides() {
        let tube = Prop { kind: PropKind::Round, size: [0.6, 0.6, 1.0], ..Default::default() }.parts()[0];
        let e = edges(&tube, [0.0, -5.0, 2.0]);
        // two upright edges where the side turns away, both from the bottom to the top
        let upright: Vec<_> = e.iter().filter(|(a, b)| (b[2] - a[2]).abs() > 0.9).collect();
        assert_eq!(upright.len(), 2);
        assert!(upright[0].0[0] * upright[1].0[0] < 0.0, "one on each side");
        // seen from above: the whole top rim, the near half of the bottom one
        let rims = e.len() - 2;
        assert!(rims > ROUND && rims < 2 * ROUND, "{rims}");
        // a ball's rim, every point of it as far from the eye's line through its middle
        let ball = Prop { kind: PropKind::Ball, pos: [0.0, 0.0, 0.0], size: [1.0, 1.0, 1.0], ..Default::default() }.parts()[0];
        let rim = edges(&ball, [0.0, -6.0, 0.5]);
        assert_eq!(rim.len(), ROUND);
        for (a, _) in &rim {
            let off = sub(*a, ball.mid);
            assert!(((off[0] * off[0] + off[2] * off[2]).sqrt() - 0.5).abs() < 0.01 && off[1] < 0.0, "{a:?}");
        }
    }

    #[test]
    fn a_thing_behind_another_shows_through_it() {
        // a tall cupboard right in front of a table, seen from the front
        let cupboard = block([0.0, -1.0, 0.0], [2.0, 0.4, 2.0]);
        let table = Prop { kind: PropKind::Table, pos: [0.0, 0.0, 0.0], size: [1.2, 0.8, 0.75], ..Default::default() };
        let eye = [0.5, -6.0, 1.6];
        let h = hidden(&[cupboard.clone(), table], eye, 0.003);
        assert!(hidden_len(&h, 1) > 3.0, "the table's outline shows: {}", hidden_len(&h, 1));
        assert_eq!(hidden_len(&h, 0), 0.0, "nothing hides the cupboard");
        // every hidden stretch really is behind the cupboard
        for s in &h {
            for p in [s.from, s.to, scale(add(s.from, s.to), 0.5)] {
                let d = sub(p, eye);
                let t = cupboard.hit(eye, norm(d)).expect("behind the cupboard");
                assert!(t < len(d), "{p:?}");
            }
        }
    }

    #[test]
    fn nothing_shows_through_where_nothing_is_in_front() {
        let a = block([-1.5, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let b = block([1.5, 0.0, 0.0], [1.0, 1.0, 1.0]);
        assert!(hidden(&[a, b], [0.0, -6.0, 2.0], 0.003).is_empty());
        // a box standing on a riser isn't hidden by it where they touch, from above or level with the riser's top
        let riser = block([0.0, 0.0, 0.0], [3.0, 1.0, 0.5]);
        let speaker = block([0.0, 0.0, 0.5], [0.5, 0.4, 0.8]);
        for eye in [[2.0, -5.0, 3.0], [0.0, -5.0, 0.6], [-3.0, -4.0, 1.0]] {
            let h = hidden(&[riser.clone(), speaker.clone()], eye, 0.003);
            assert!(hidden_len(&h, 1) < 0.02, "{eye:?}: {h:?}");
        }
    }

    #[test]
    fn a_things_own_parts_never_show_through_it() {
        // a table seen from above: its legs under its top stay hidden, nothing in front
        let table = Prop { kind: PropKind::Table, pos: [0.0, 0.0, 0.0], size: [1.2, 0.8, 0.75], ..Default::default() };
        assert!(hidden(&[table.clone()], [0.3, -0.5, 4.0], 0.003).is_empty());
        // with a ball in front, its legs show where the ball hides them but the top does not
        let ball = Prop { kind: PropKind::Ball, pos: [0.0, -1.2, 0.0], size: [0.9, 0.9, 0.9], ..Default::default() };
        let eye = [0.0, -6.0, 0.6];
        let h = hidden(&[table.clone(), ball], eye, 0.003);
        assert!(hidden_len(&h, 0) > 0.1);
        let parts = table.parts();
        for s in h.iter().filter(|s| s.thing == 0) {
            let p = scale(add(s.from, s.to), 0.5);
            let d = sub(p, eye);
            let own = parts.iter().filter_map(|q| q.hit(eye, norm(d))).fold(f32::INFINITY, f32::min);
            assert!(own > len(d) - CLEAR - 0.02, "nothing of the table is in front of {p:?}");
        }
    }

    #[test]
    fn a_thing_on_a_wall_the_view_leaves_out_neither_hides_nor_shows() {
        // a door on the back wall, a table in front of it
        let door = Prop { kind: PropKind::Door, pos: [0.0, -3.0, 0.0], size: [0.9, 0.1, 2.05], ..Default::default() };
        let table = Prop { kind: PropKind::Table, pos: [0.0, -2.0, 0.0], size: [1.2, 0.8, 0.75], ..Default::default() };
        let things = [door, table];
        // from behind the back wall: the door isn't drawn, so it hides nothing
        assert!(hidden(&things, [0.0, -8.0, 1.0], 0.003).is_empty());
        // from in the room the table hides the bottom of the door
        let h = hidden(&things, [0.0, 4.0, 1.0], 0.003);
        assert!(hidden_len(&h, 0) > 0.5 && hidden_len(&h, 1) == 0.0, "{h:?}");
    }
}
