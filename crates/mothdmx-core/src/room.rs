//! Where the lights are in the room (the 3D stage's layout), for everything that needs it: the 3D stage itself,
//! patterns that go left to right, and the Auto DJ aiming beams at the floor, the walls and the ceiling.
//!
//! Room axes: x to the right and y towards the front as you face the front of the room, z up, from the middle of the
//! floor (`Show::stage` is its size). A light's place is `Mount::pos`; lights that haven't been placed stand in a row
//! across the middle, each on a free spot so no two cover each other.

use crate::beam::Vec3;
use crate::fixture::Mount;
use crate::props::Prop;
use crate::show::{Show, Stage};
use std::f32::consts::TAU;

/// Lights closer than this (metres, base to base) would cover each other.
pub const MIN_GAP: f32 = 0.55;

/// Where light number `k` of `n` is when it hasn't been placed: in a row across the middle of the room.
pub fn auto_pos(st: &Stage, k: usize, n: usize, hanging: bool) -> Vec3 {
    let (x, y) = (st.width * 0.8 * ((k as f32 + 0.5) / n.max(1) as f32 - 0.5), -st.depth * 0.1);
    [x, y, if hanging { st.ceiling_at(x, y) - 0.15 } else { st.floor_at(x, y, None) }]
}

/// How close (metres) a light's base is to the top of a thing for it to stand on it.
const ON_TOP: f32 = 0.03;

/// Thing `old` in the room changed to `new` (None: taken away; `show.stage` already has it): the lights standing on
/// it go with it (kept on its top, moved and turned with it), or down to what is under them; a light it now covers
/// goes up onto its top.
pub fn carry(show: &mut Show, old: &Prop, new: Option<&Prop>) {
    let st = show.stage.clone();
    for f in show.patch.iter_mut().filter(|f| !f.mount.hanging) {
        let Some(p) = f.mount.pos.as_mut() else { continue };
        let on_it = old.top_at(p[0], p[1]).is_some_and(|z| (z - p[2]).abs() < ON_TOP);
        if on_it {
            let mut at = [p[0], p[1]];
            if let Some(n) = new {
                // the same place on its top, kept on it when it got smaller
                let l = old.local(*p);
                let (hw, hd) = ((n.size[0] / 2.0 - 0.05).max(0.0), (n.size[1] / 2.0 - 0.05).max(0.0));
                let q = n.world([l[0].clamp(-hw, hw), l[1].clamp(-hd, hd), 0.0]);
                at = [q[0], q[1]];
            }
            *p = [at[0], at[1], st.floor_at(at[0], at[1], None)];
        } else {
            // never inside a thing
            let z = st.floor_at(p[0], p[1], None);
            if p[2] < z - ON_TOP && new.is_some_and(|n| n.top_at(p[0], p[1]).is_some()) {
                p[2] = z;
            }
        }
    }
}

/// Whether a standing light at `p` stands on the floor or on a thing (rather than up on a stand or a truss).
pub fn standing_on(st: &Stage, p: Vec3) -> bool {
    (p[2] - st.floor_at(p[0], p[1], None)).abs() < ON_TOP
}

pub fn dist(a: Vec3, b: Vec3) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// `want`, or the nearest spot round it (at the same height, inside the room) that is at least `MIN_GAP` from every
/// place in `others`, so no two lights cover each other.
pub fn free_spot(st: &Stage, want: Vec3, others: &[Vec3]) -> Vec3 {
    let clear = |p: Vec3| others.iter().all(|o| dist(*o, p) >= MIN_GAP - 1e-3);
    let margin = 0.15;
    let inside = |p: Vec3| p[0].abs() <= st.width / 2.0 - margin && p[1].abs() <= st.depth / 2.0 - margin;
    if clear(want) {
        return want;
    }
    for ring in 1..=60 {
        let r = ring as f32 * 0.12;
        let n = 8 + ring * 4;
        // sideways first: from the usual view (behind the room) lights in a row stay easy to tell apart
        let mut angles: Vec<f32> = (0..n).map(|i| i as f32 / n as f32 * TAU).collect();
        angles.sort_by(|a, b| a.sin().abs().total_cmp(&b.sin().abs()));
        for a in angles {
            let p = [want[0] + r * a.cos(), want[1] + r * a.sin(), want[2]];
            if inside(p) && clear(p) {
                return p;
            }
        }
    }
    want
}

/// Every patched light's place in the room, in patch order: saved places as they are, the others in a row across
/// the middle, each moved to the nearest free spot.
pub fn places(show: &Show) -> Vec<Vec3> {
    let st = &show.stage;
    let n = show.patch.len();
    let mut taken: Vec<Vec3> = show.patch.iter().filter_map(|f| f.mount.pos).collect();
    show.patch
        .iter()
        .enumerate()
        .map(|(k, f)| match f.mount.pos {
            // a room made smaller keeps its lights inside
            Some(p) => st.clamp(p),
            None => {
                let p = free_spot(st, auto_pos(st, k, n, f.mount.hanging), &taken);
                taken.push(p);
                p
            }
        })
        .collect()
}

/// Every light, left to right in the room as you face the front: the order effects and patterns go through them.
pub fn left_to_right(show: &Show) -> Vec<u32> {
    let places = places(show);
    let mut ids: Vec<(f32, u32)> = show.patch.iter().zip(&places).map(|(f, p)| (p[0], f.id)).collect();
    ids.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    ids.into_iter().map(|x| x.1).collect()
}

/// Where light `id` is in the room (its saved place, else where it is put automatically).
pub fn place_of(show: &Show, id: u32) -> Vec3 {
    let places = places(show);
    show.patch.iter().position(|f| f.id == id).map(|k| places[k]).unwrap_or([0.0, 0.0, 0.0])
}

/// The base is at `pos`; the beam starts this far out of the top (down when the light hangs).
pub fn head_of(st: &Stage, pos: Vec3, m: &Mount) -> Vec3 {
    st.clamp([pos[0], pos[1], pos[2] + if m.hanging { -0.3 } else { 0.3 }])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::FixtureDef;
    use crate::props::PropKind;

    #[test]
    fn lights_ride_on_what_they_stand_on() {
        let mut show = Show::default();
        show.library.push(FixtureDef { model: "Par".into(), ..Default::default() });
        let table = Prop { kind: PropKind::Table, pos: [1.0, 0.0, 0.0], size: [1.2, 0.7, 0.75], ..Default::default() };
        show.stage.props.push(table.clone());
        show.patch_fixtures(0, 1, 0, Some(1));
        show.patch[0].mount.pos = Some([1.2, 0.0, 0.75]);
        assert!(standing_on(&show.stage, [1.2, 0.0, 0.75]));
        // moved a metre to the left and turned round: the light goes with it, on its top
        let moved = Prop { pos: [0.0, 0.0, 0.0], turn: 180.0, ..table.clone() };
        show.stage.props[0] = moved.clone();
        carry(&mut show, &table, Some(&moved));
        let p = show.patch[0].mount.pos.unwrap();
        assert!((p[0] + 0.2).abs() < 1e-3 && p[1].abs() < 1e-3 && (p[2] - 0.75).abs() < 1e-3, "{p:?}");
        // taken away: down onto the floor
        show.stage.props.clear();
        carry(&mut show, &moved, None);
        assert_eq!(show.patch[0].mount.pos.unwrap()[2], 0.0);
    }
}
