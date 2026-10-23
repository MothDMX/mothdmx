//! The room from above on the web remote: where each light is (drag it to move it), how it is mounted (hanging or
//! standing, turned, which way its front is, the walls it is up against) and where its beam lands; tap the floor to
//! point the picked lights there. The same rules as the desktop's 3D stage: lights never sit on top of each other
//! (`room::free_spot`), a light hanging from the ceiling stays on it, one standing on the floor or a table stands on
//! what is there, and everything is saved with the rig.

use mothdmx_core::beam::{self, Disc};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{wrap180, Body, ChannelRole as R, FixtureDef, Mount};
use mothdmx_core::moves::{self, Against, Preset};
use mothdmx_core::props::{presets, Prop};
use mothdmx_core::room;
use mothdmx_core::show::Stage;
use mothdmx_core::view3d::{self, norm, sub};
use serde_json::{json, Value};

type Vec3 = [f32; 3];

fn r2(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

fn p3(p: Vec3) -> [f32; 3] {
    [r2(p[0]), r2(p[1]), r2(p[2])]
}

const WALLS: [(&str, Preset); 4] = [("back", Preset::WallBehind), ("left", Preset::WallLeft), ("right", Preset::WallRight), ("front", Preset::WallInFront)];

fn wall_keys(a: Against) -> Vec<&'static str> {
    [(a.back, "back"), (a.left, "left"), (a.right, "right"), (a.front, "front")].into_iter().filter(|x| x.0).map(|x| x.1).collect()
}

/// The room, its things and every light with where its beam lands (GET /api/room, a few times a second while the
/// Room screen is open).
/// The channels that aim a head.
const AXES: [R; 4] = [R::Pan, R::PanFine, R::Tilt, R::TiltFine];

/// A head's aiming channels: [channel, role, name] each (the line-up wizard moves them one at a time).
fn axes(d: &FixtureDef) -> Vec<Value> {
    d.channels.iter().enumerate().filter(|(_, c)| AXES.contains(&c.role)).map(|(i, c)| json!([i, c.role, c.name])).collect()
}

/// The pad's rim, degrees from straight out of the top (its dashed ring is level), as on the desktop's Move card.
fn edge_of(r: beam::Range) -> f32 {
    (r.tilt / 2.0).max(90.0)
}

pub fn state(e: &Engine) -> Value {
    let st = &e.show.stage;
    let lights: Vec<Value> = view3d::lights(e)
        .into_iter()
        .map(|l| {
            let f = e.show.fixture(l.id);
            let against = f.map(|f| Against::of(&f.keep_out)).unwrap_or_default();
            let lands = if l.lit() || l.moving { st.hit(l.head, l.dir).map(p3) } else { None };
            // where the head is sent, on the line-up pad
            let disc = Disc::mounted(edge_of(l.range), &l.mount).point(beam::direction(l.at));
            json!({
                "id": l.id, "label": l.label, "pos": p3(l.pos), "head": p3(l.head), "lands": lands,
                "colour": format!("#{:02x}{:02x}{:02x}", l.colour[0], l.colour[1], l.colour[2]), "bright": r2(l.bright),
                "moves": l.moving, "hanging": l.mount.hanging, "front": l.mount.front.is_some(), "placed": f.is_some_and(|f| f.mount.pos.is_some()),
                "mirror": l.mount.mirror, "range": [l.range.pan, l.range.tilt], "kind": l.def,
                "edge": edge_of(l.range), "disc": [r2(disc.0), r2(disc.1)],
                "axes": if l.moving { e.show.library.get(l.def).map(axes).unwrap_or_default() } else { Vec::new() },
                "usual": l.moving && e.show.library.get(l.def).is_some_and(|d| d.pan_range.is_none() && d.tilt_range.is_none()),
                "walls": wall_keys(against), "selected": e.selected.contains(&l.id),
            })
        })
        .collect();
    let props: Vec<Value> = st
        .props
        .iter()
        .enumerate()
        .map(|(i, p)| {
            json!({"i": i, "name": p.title(), "pos": p3(p.pos), "size": p3(p.size), "turn": r2(p.turn), "wall": p.against_wall(), "words": p.words(),
                   "colour": format!("#{:02x}{:02x}{:02x}", p.colour[0], p.colour[1], p.colour[2])})
        })
        .collect();
    json!({"width": st.width, "depth": st.depth, "height": st.height, "props": props, "lights": lights,
           "presets": presets().into_iter().map(|(n, tip, _)| json!({"name": n, "tip": tip})).collect::<Vec<_>>(),
           "walls": WALLS.iter().map(|(k, p)| json!({"id": k, "name": p.wall_name()})).collect::<Vec<_>>()})
}

/// How high a light at `pos` is when it moves to `x`, `y`: hanging from the ceiling it stays on it, standing on the
/// floor or a thing it stands on whatever is there, any other keeps its height.
fn slide_height(st: &Stage, pos: Vec3, hanging: bool, x: f32, y: f32) -> f32 {
    if hanging && (pos[2] - (st.ceiling_at(pos[0], pos[1]) - 0.15)).abs() < 0.3 {
        st.ceiling_at(x, y) - 0.15
    } else if !hanging && room::standing_on(st, pos) {
        st.floor_at(x, y, None)
    } else {
        pos[2]
    }
}

/// Every light keeps the place it has now, so placing one never shifts the others.
fn pin_all(e: &mut Engine) {
    let places = room::places(&e.show);
    for (f, p) in e.show.patch.iter_mut().zip(places) {
        if f.mount.pos.is_none() {
            f.mount.pos = Some(p);
        }
    }
}

/// The ones given ({ids}), else the picked lights.
fn ids_of(e: &Engine, b: &Value) -> Vec<u32> {
    match b.get("ids").and_then(|v| v.as_array()) {
        Some(a) => a.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect(),
        None => e.selected.iter().copied().collect(),
    }
}

fn set_mounts(e: &mut Engine, ids: &[u32], f: impl Fn(&mut Mount, Body, &Stage)) {
    let st = e.show.stage.clone();
    let bodies: Vec<Body> = e.show.patch.iter().map(|p| e.show.def_of(p).body()).collect();
    for (p, body) in e.show.patch.iter_mut().zip(bodies) {
        if ids.contains(&p.id) {
            f(&mut p.mount, body, &st);
        }
    }
}

/// Stand the light on the floor or hang it: a placed light goes up to the ceiling (and back), one that can't move
/// keeps pointing the same way round the room, turned over.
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
    let d = m.aim.map(norm).unwrap_or(view3d::default_aim(body, m));
    let (s, c) = deg.to_radians().sin_cos();
    if d[2].abs() >= 0.98 {
        m.roll = wrap180(m.roll - deg * d[2].signum());
    }
    m.aim = Some([d[0] * c + d[1] * s, -d[0] * s + d[1] * c, d[2]]);
}

/// Set pan / tilt (0..1) with the fine channels.
fn write_aim(e: &mut Engine, id: u32, d: &FixtureDef, p: (f32, f32)) {
    for (pos, coarse, fine) in [(p.0, R::Pan, R::PanFine), (p.1, R::Tilt, R::TiltFine)] {
        let Some(c) = d.find(coarse) else { continue };
        let t = (pos.clamp(0.0, 1.0) * 65535.0).round() as u16;
        e.set_channel(id, c, (t >> 8) as u8);
        if let Some(fc) = d.find(fine) {
            e.set_channel(id, fc, (t & 0xFF) as u8);
        }
    }
}

/// Lining a head up with the room: "level" (flat out, at the middle of its pan), "half" (the same, half a turn round)
/// check how far it turns; "right" (level, to the right as you face the front) checks the front and left / right.
/// The angles each picked head goes to, None for one that doesn't move (or has no front yet, for "right").
fn check_angles(e: &Engine, id: u32, to: &str) -> Option<(FixtureDef, (f32, f32))> {
    let f = e.show.fixture(id)?;
    let d = e.show.def_of(f).clone();
    if !d.body().moves() {
        return None;
    }
    let r = beam::Range::of(&d);
    let a = match to {
        "level" => (0.0, 90.0),
        "half" => (180.0, 90.0),
        _ => {
            f.mount.front?;
            let cur = r.angles(view3d::pos_of16(view3d::aim16(e, id, &d)));
            let dir = Disc::mounted(90.0, &f.mount).direction((1.0, 0.0));
            moves::keep_out_angles(&f.mount, &f.keep_out, r, beam::aim(dir, r, cur))
        }
    };
    Some((d, r.positions(a)))
}

/// Point lights at `target` in the room: heads the nearest way they can reach, lights that can't move remember the
/// direction (`Mount::aim`, saved with the rig).
fn aim_at(e: &mut Engine, ids: &[u32], target: Vec3) {
    for l in view3d::lights(e).into_iter().filter(|l| ids.contains(&l.id)) {
        let from = if l.moving { l.head } else { view3d::origin(l.body, l.pos, &l.mount, [0.0; 3]) };
        let r = norm(sub(target, from));
        if l.moving {
            let d = beam::from_room(&l.mount, r);
            let a = beam::aim(d, l.range, l.at);
            let Some(f) = e.show.fixture(l.id) else { continue };
            let def = e.show.def_of(f).clone();
            write_aim(e, l.id, &def, l.range.positions(a));
        } else if let Some(p) = e.show.patch.iter_mut().find(|p| p.id == l.id) {
            p.mount.aim = Some(r);
        }
    }
}

// ----------------------------------------------------------------- things in the room (as the 3D stage moves them)

/// Thing `i` becomes `new` (kept to a sensible size inside the room); the lights on it go with it.
fn change_prop(e: &mut Engine, i: usize, new: Prop) {
    let Some(old) = e.show.stage.props.get(i).cloned() else { return };
    let new = e.show.stage.fit_prop(&new);
    if new == old {
        return;
    }
    e.show.stage.props[i] = new.clone();
    room::carry(&mut e.show, &old, Some(&new));
}

/// What thing `i` (as `p`) would stand on: the highest top under its middle or corners (not itself, nor what stands on
/// it), else the floor.
fn floor_under(st: &Stage, p: &Prop, i: usize) -> f32 {
    let mut at = vec![[p.pos[0], p.pos[1]]];
    at.extend(p.corners().iter().map(|c| [p.pos[0] + (c[0] - p.pos[0]) * 0.9, p.pos[1] + (c[1] - p.pos[1]) * 0.9]));
    let top = p.pos[2] + p.size[2];
    st.props
        .iter()
        .enumerate()
        .filter(|(j, o)| *j != i && o.pos[2] < top - 0.03 && o.holds(p))
        .flat_map(|(_, o)| at.iter().filter_map(move |c| o.top_at(c[0], c[1])))
        .fold(0.0, f32::max)
}

/// `p` moved so all of it is inside the room (when it fits), flush against a wall it comes within 8 cm of.
fn inside(st: &Stage, mut p: Prop) -> Prop {
    let (w, d) = (st.width / 2.0, st.depth / 2.0);
    let c = p.corners();
    for (axis, wall) in [(0, w), (1, d)] {
        let lo = c.iter().map(|q| q[axis] - p.pos[axis]).fold(f32::MAX, f32::min);
        let hi = c.iter().map(|q| q[axis] - p.pos[axis]).fold(f32::MIN, f32::max);
        if hi - lo >= 2.0 * wall {
            continue;
        }
        let mut x = p.pos[axis].clamp(-wall - lo, wall - hi);
        if (x + hi - wall).abs() < 0.08 {
            x = wall - hi;
        } else if (x + lo + wall).abs() < 0.08 {
            x = -wall - lo;
        }
        p.pos[axis] = x;
    }
    p
}

/// A door, window or wall TV against the wall nearest to (`x`, `y`), flat on it and kept within it.
fn on_wall(st: &Stage, mut p: Prop, x: f32, y: f32) -> Prop {
    let (w, d) = (st.width / 2.0, st.depth / 2.0);
    let (half, thick) = (p.size[0] / 2.0, p.size[1] / 2.0);
    let along = |v: f32, wall: f32| if half < wall { v.clamp(-wall + half, wall - half) } else { 0.0 };
    let walls = [(y + d, 0), (d - y, 1), (x + w, 2), (w - x, 3)];
    let (_, k) = walls.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let (turn, px, py) = match k {
        0 => (0.0, along(x, w), -d + thick),
        1 => (180.0, along(x, w), d - thick),
        2 => (90.0, -w + thick, along(y, d)),
        _ => (-90.0, w - thick, along(y, d)),
    };
    p.turn = turn;
    p.pos = [px, py, p.pos[2]];
    p
}

/// Add `q` on a free spot near the middle, on the floor (a pillar as high as the room; a door, window or wall TV on the back
/// wall beside the ones there).
fn add_prop(e: &mut Engine, mut q: Prop) -> usize {
    let st = e.show.stage.clone();
    let reach = |p: &Prop| (p.size[0].hypot(p.size[1])) / 2.0;
    let free = |x: f32, y: f32| st.props.iter().all(|o| ((o.pos[0] - x).hypot(o.pos[1] - y)) > reach(o) + reach(&q) - 0.05);
    let mut spot = (0.0, 0.0);
    'find: for ring in 0..30 {
        let r = ring as f32 * 0.25;
        let n = if ring == 0 { 1 } else { 8 + ring * 4 };
        for k in 0..n {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            let (x, y) = (r * a.sin(), r * a.cos());
            if x.abs() < st.width / 2.0 && y.abs() < st.depth / 2.0 && free(x, y) {
                spot = (x, y);
                break 'find;
            }
        }
    }
    // at the height it comes at (the floor; a window 90 cm up, a wall TV 1.1 m, a truss hung)
    q.pos = [spot.0, spot.1, q.pos[2]];
    // a kitchen thing goes on top of a box, the worktop
    let worktop = q.kind.kitchen().then(|| st.on_worktop(&q)).flatten();
    if q.name == "Pillar" {
        q.size[2] = st.ceiling_at(spot.0, spot.1);
    }
    let q = if let Some(q) = worktop {
        q
    } else if q.against_wall() {
        let y = -st.depth / 2.0;
        let taken = |x: f32| st.props.iter().any(|o| o.against_wall() && (o.pos[1] - y).abs() < 0.3 && (o.pos[0] - x).abs() < (o.size[0] + q.size[0]) / 2.0);
        let x = (0..40).map(|k| ((k + 1) / 2) as f32 * 0.25 * if k % 2 == 1 { 1.0 } else { -1.0 }).find(|x| !taken(*x)).unwrap_or(0.0);
        on_wall(&st, st.fit_prop(&q), x, y)
    } else {
        inside(&st, st.fit_prop(&q))
    };
    e.show.stage.props.push(q.clone());
    let empty = Prop { size: [0.0; 3], ..q.clone() };
    room::carry(&mut e.show, &empty, Some(&q));
    e.show.stage.props.len() - 1
}

fn prop(e: &mut Engine, i: usize, rest: &[&str], b: &Value) -> Result<Value, String> {
    let st = e.show.stage.clone();
    let mut q = st.props[i].clone();
    let num = |k: &str| b.get(k).and_then(|v| v.as_f64()).map(|v| v as f32).filter(|v| v.is_finite());
    match rest {
        ["remove"] => {
            let old = e.show.stage.props.remove(i);
            room::carry(&mut e.show, &old, None);
            return Ok(json!({"ok": true}));
        }
        ["copy"] => {
            let mut c = q.clone();
            let side = c.world([q.size[0] + 0.1, 0.0, 0.0]);
            c.pos = [side[0], side[1], q.pos[2]];
            let c = if c.against_wall() { on_wall(&st, st.fit_prop(&c), side[0], side[1]) } else { inside(&st, st.fit_prop(&c)) };
            e.show.stage.props.push(c);
            return Ok(json!({"ok": true, "prop": e.show.stage.props.len() - 1}));
        }
        [] => {}
        _ => return Err("unknown action for a thing in the room".into()),
    }
    if let (Some(x), Some(y)) = (num("x"), num("y")) {
        if q.against_wall() {
            q = on_wall(&st, q, x, y);
        } else {
            q.pos = [x, y, q.pos[2]];
            q = inside(&st, q);
            // dragged over another thing it goes on top; off it, back down
            q.pos[2] = floor_under(&st, &q, i);
        }
    }
    if let Some(t) = num("turn").filter(|_| !q.against_wall()) {
        q.turn = wrap180(t);
    }
    if let Some(sz) = b.get("size").and_then(|v| v.as_array()) {
        for k in 0..3 {
            if let Some(v) = sz.get(k).and_then(|v| v.as_f64()).filter(|v| v.is_finite()) {
                q.size[k] = (v as f32).clamp(0.05, 30.0);
            }
        }
    }
    if let Some(h) = num("z") {
        q.pos[2] = h.clamp(0.0, st.ceiling_at(q.pos[0], q.pos[1]));
    }
    if let Some(n) = b.get("name").and_then(|v| v.as_str()) {
        q.name = n.trim().chars().take(40).collect();
    }
    if let Some(c) = b.get("colour").and_then(|v| v.as_str()).and_then(crate::parse_hex) {
        q.colour = c;
    }
    change_prop(e, i, q);
    Ok(json!({"ok": true}))
}

/// POST room/... requests; None when the path isn't one of them.
pub fn apply(e: &mut Engine, seg: &[&str], b: &Value) -> Option<Result<Value, String>> {
    let ok = Ok(json!({"ok": true}));
    let num = |k: &str| b.get(k).and_then(|v| v.as_f64()).map(|v| v as f32).filter(|v| v.is_finite());
    Some(match seg {
        ["room", "place"] => (|| {
            let id = b.get("id").and_then(|v| v.as_u64()).ok_or("missing 'id'")? as u32;
            let (x, y) = (num("x").ok_or("missing 'x'")?, num("y").ok_or("missing 'y'")?);
            let k = e.show.patch.iter().position(|f| f.id == id).ok_or("no such light")?;
            pin_all(e);
            let st = e.show.stage.clone();
            let places = room::places(&e.show);
            let (cur, hanging) = (places[k], e.show.patch[k].mount.hanging);
            let others: Vec<Vec3> = places.iter().enumerate().filter(|(j, _)| *j != k).map(|(_, p)| *p).collect();
            let want = st.clamp([x, y, slide_height(&st, cur, hanging, x, y)]);
            let p = room::free_spot(&st, want, &others);
            e.show.patch[k].mount.pos = Some(p);
            Ok(json!({"ok": true, "pos": p3(p)}))
        })(),
        ["room", "hang"] => {
            let on = b.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
            let ids = ids_of(e, b);
            set_mounts(e, &ids, |m, body, st| hang(m, body, on, st));
            ok
        }
        ["room", "turn"] => {
            let deg = num("deg").unwrap_or(45.0).clamp(-180.0, 180.0);
            let ids = ids_of(e, b);
            set_mounts(e, &ids, |m, body, _| turn(m, body, deg));
            ok
        }
        ["room", "front"] => (|| {
            // "This is the front": each picked head remembers the way it points now as the front of the room
            let mut done = 0;
            for id in ids_of(e, b) {
                let Some(f) = e.show.fixture(id) else { continue };
                let d = e.show.def_of(f);
                if !d.body().moves() {
                    continue;
                }
                let r = beam::Range::of(d);
                let dir = beam::direction(r.angles(view3d::pos_of16(view3d::aim16(e, id, d))));
                if let (Some(front), Some(p)) = (Disc::facing(dir), e.show.patch.iter_mut().find(|p| p.id == id)) {
                    p.mount.set_front(front);
                    done += 1;
                }
            }
            if done == 0 {
                return Err("Point the head at the front wall first (lean it away from straight up), then press this".into());
            }
            Ok(json!({"ok": true, "message": format!("{done} light{} know{} where the front is", if done == 1 { "" } else { "s" }, if done == 1 { "s" } else { "" })}))
        })(),
        ["room", "disc"] => {
            // the pad seen from above, as on the desktop's Move card: x right, y down (towards the back once the front
            // is set), radius 1 = `edge_of`; the picked heads go the nearest way there
            let (x, y) = (num("x").unwrap_or(0.0), num("y").unwrap_or(0.0));
            let k = x.hypot(y).max(1.0);
            for id in ids_of(e, b) {
                let Some(f) = e.show.fixture(id) else { continue };
                let d = e.show.def_of(f).clone();
                if !d.body().moves() {
                    continue;
                }
                let r = beam::Range::of(&d);
                let dir = Disc::mounted(edge_of(r), &f.mount).direction((x / k, y / k));
                let a = beam::aim(dir, r, r.angles(view3d::pos_of16(view3d::aim16(e, id, &d))));
                write_aim(e, id, &d, r.positions(a));
            }
            ok
        }
        ["room", "axes"] => (|| {
            // which channel really turns the arm (pan), tips the head (tilt) or fine-tunes them, as the user saw it: the
            // picked heads' kind of light changes, kept in the user's own fixture file by the caller
            let list = b.get("roles").and_then(|v| v.as_array()).ok_or("missing 'roles': [[channel, Pan|PanFine|Tilt|TiltFine|Generic], ..]")?;
            let mut want: Vec<(usize, R)> = Vec::new();
            for x in list {
                let ch = x.get(0).and_then(|v| v.as_u64()).ok_or("each role is [channel, role]")? as usize;
                let role: R = x.get(1).cloned().and_then(|v| serde_json::from_value(v).ok()).ok_or("a role is Pan, PanFine, Tilt, TiltFine or Generic")?;
                if role != R::Generic && !AXES.contains(&role) {
                    return Err("a role is Pan, PanFine, Tilt, TiltFine or Generic".into());
                }
                want.push((ch, role));
            }
            for r in AXES {
                if want.iter().filter(|w| w.1 == r).count() > 1 {
                    return Err(format!("only one channel can be {r:?}"));
                }
            }
            if !want.iter().any(|w| matches!(w.1, R::Pan | R::Tilt)) {
                return Err("Nothing turned the arm or tipped the head: watch it again".into());
            }
            let ids = ids_of(e, b);
            let mut kinds: Vec<usize> = e.show.patch.iter().filter(|f| ids.contains(&f.id) && e.show.def_of(f).body().moves()).map(|f| f.def).collect();
            kinds.sort_unstable();
            kinds.dedup();
            let Some(&first) = kinds.first() else { return Err("Pick a moving head first".into()) };
            // only the channels that aim it now, on one kind of light
            if kinds.len() > 1 {
                return Err("Pick heads of one kind".into());
            }
            let d = &e.show.library[first];
            if want.iter().any(|(ch, _)| d.channels.get(*ch).is_none_or(|c| !AXES.contains(&c.role))) {
                return Err("those aren't the channels that aim it".into());
            }
            let same = want.iter().all(|(ch, r)| d.channels[*ch].role == *r);
            let src = d.source.clone();
            let mut changed = Vec::new();
            if !same {
                for (i, d) in e.show.library.iter_mut().enumerate() {
                    if i == first || (src.is_some() && d.source == src) {
                        for (ch, r) in &want {
                            if let Some(c) = d.channels.get_mut(*ch) {
                                c.role = *r;
                            }
                        }
                        if i == first {
                            changed.push(serde_json::to_value(&*d).unwrap_or(Value::Null));
                        }
                    }
                }
            }
            let message = if same { "Its channels were right" } else { "Channels changed: it moves the right way now" };
            Ok(json!({"ok": true, "message": message, "changed": !same, "keep_ranges": changed}))
        })(),
        ["room", "nudge"] => {
            // turn the picked heads a little by their own pan / tilt (to point one at the front wall by eye)
            let (dp, dt) = (num("pan").unwrap_or(0.0).clamp(-180.0, 180.0), num("tilt").unwrap_or(0.0).clamp(-180.0, 180.0));
            for id in ids_of(e, b) {
                let Some(f) = e.show.fixture(id) else { continue };
                let d = e.show.def_of(f).clone();
                if !d.body().moves() {
                    continue;
                }
                let r = beam::Range::of(&d);
                let a = r.angles(view3d::pos_of16(view3d::aim16(e, id, &d)));
                let a = ((a.0 + dp).clamp(-r.pan / 2.0, r.pan / 2.0), (a.1 + dt).clamp(-r.tilt / 2.0, r.tilt / 2.0));
                write_aim(e, id, &d, r.positions(a));
            }
            ok
        }
        ["room", "point"] => (|| {
            let to = b.get("to").and_then(|v| v.as_str()).unwrap_or("");
            if !["level", "half", "right"].contains(&to) {
                return Err("'to' is level, half or right".into());
            }
            let mut done = 0;
            for id in ids_of(e, b) {
                if let Some((d, p)) = check_angles(e, id, to) {
                    write_aim(e, id, &d, p);
                    done += 1;
                }
            }
            if done == 0 {
                return Err(if to == "right" { "Set the front first: point the head at the front wall and press \"This is the front\"" } else { "Pick a moving head first" }.into());
            }
            Ok(json!({"ok": true}))
        })(),
        ["room", "range"] => (|| {
            // how far the picked heads' kind of light turns (pan) and tilts, degrees: in this location and in the
            // user's own fixture file (`keep_ranges`, done by the caller outside the engine lock)
            let pan = num("pan").map(|v| v.round() as u16);
            let tilt = num("tilt").map(|v| v.round() as u16);
            if pan.is_some_and(|p| !(90..=720).contains(&p)) || tilt.is_some_and(|t| !(90..=360).contains(&t)) || (pan.is_none() && tilt.is_none()) {
                return Err("give 'pan' (90-720) and / or 'tilt' (90-360) in degrees".into());
            }
            let ids = ids_of(e, b);
            let mut kinds: Vec<usize> = e.show.patch.iter().filter(|f| ids.contains(&f.id) && e.show.def_of(f).body().moves()).map(|f| f.def).collect();
            kinds.sort_unstable();
            kinds.dedup();
            if kinds.is_empty() {
                return Err("Pick a moving head first".into());
            }
            let sources: Vec<Option<String>> = kinds.iter().map(|&di| e.show.library.get(di).and_then(|d| d.source.clone())).collect();
            let mut changed = Vec::new();
            for (i, d) in e.show.library.iter_mut().enumerate() {
                if kinds.contains(&i) || (d.source.is_some() && sources.contains(&d.source)) {
                    d.pan_range = pan.or(d.pan_range);
                    d.tilt_range = tilt.or(d.tilt_range);
                    if kinds.contains(&i) {
                        changed.push(serde_json::to_value(&*d).unwrap_or(Value::Null));
                    }
                }
            }
            // the check that was showing goes again with the new numbers
            if let Some(to) = b.get("check").and_then(|v| v.as_str()).filter(|t| ["level", "half"].contains(t)) {
                for id in ids {
                    if let Some((d, p)) = check_angles(e, id, to) {
                        write_aim(e, id, &d, p);
                    }
                }
            }
            Ok(json!({"ok": true, "keep_ranges": changed}))
        })(),
        ["room", "swap"] => {
            let ids = ids_of(e, b);
            set_mounts(e, &ids, |m, body, _| {
                if body.moves() {
                    m.mirror = !m.mirror;
                }
            });
            ok
        }
        ["room", "wall"] => (|| {
            let key = b.get("wall").and_then(|v| v.as_str()).unwrap_or("");
            let wall = WALLS.iter().find(|(k, _)| *k == key).map(|(_, p)| *p).ok_or("wall must be back, left, right or front")?;
            let on = b.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
            let ids = ids_of(e, b);
            for p in e.show.patch.iter_mut().filter(|p| ids.contains(&p.id)) {
                moves::set_against(&mut p.keep_out, wall, on);
            }
            Ok(json!({"ok": true}))
        })(),
        ["room", "aim"] => (|| {
            let (x, y) = (num("x").ok_or("missing 'x'")?, num("y").ok_or("missing 'y'")?);
            let ids = ids_of(e, b);
            if ids.is_empty() {
                return Err("Pick the lights to point first".into());
            }
            let z = num("z").unwrap_or_else(|| e.show.stage.floor_at(x, y, None));
            aim_at(e, &ids, [x, y, z]);
            Ok(json!({"ok": true}))
        })(),
        ["room", "release"] => {
            // let go of where the heads were aimed (the show / Auto DJ takes them again)
            let ids = ids_of(e, b);
            e.release_aim(&ids);
            ok
        }
        ["room", "prop", "add"] => (|| {
            let k = b.get("preset").and_then(|v| v.as_u64()).ok_or("missing 'preset'")? as usize;
            let (_, _, q) = presets().into_iter().nth(k).ok_or("no such thing")?;
            Ok(json!({"ok": true, "prop": add_prop(e, q)}))
        })(),
        ["room", "prop", i, rest @ ..] => match i.parse::<usize>().ok().filter(|i| *i < e.show.stage.props.len()) {
            Some(i) => prop(e, i, rest, b),
            None => Err("no such thing in the room".into()),
        },
        ["room", "size"] => {
            let old = e.show.stage.clone();
            let mut st = old.clone();
            if let Some(v) = num("width") {
                st.width = v.clamp(1.0, 100.0);
            }
            if let Some(v) = num("depth") {
                st.depth = v.clamp(1.0, 100.0);
            }
            if let Some(v) = num("height") {
                st.height = v.clamp(1.5, 30.0);
            }
            st.props = old.props.iter().map(|q| st.follow_walls(&old, q)).collect();
            for f in e.show.patch.iter_mut() {
                if let Some(p) = f.mount.pos.as_mut() {
                    let on_ceiling = f.mount.hanging && (p[2] - (old.ceiling_at(p[0], p[1]) - 0.15)).abs() < 0.3;
                    *p = st.clamp(*p);
                    if on_ceiling {
                        p[2] = st.ceiling_at(p[0], p[1]) - 0.15;
                    }
                }
            }
            e.show.stage = st;
            ok
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::ChannelDef;
    use mothdmx_core::show::Show;

    fn engine() -> (Engine, u32, u32) {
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
        let b = show.patch_fixtures(p, 1, 0, Some(10))[0];
        (Engine::new(show), a, b)
    }

    /// From the phone: a light dragged to a place (never on top of another), hung, put against a wall, aimed at a
    /// spot on the floor, turned; the room made bigger.
    #[test]
    fn the_room_from_above() {
        let (mut e, head, par) = engine();
        let post = |e: &mut Engine, p: &str, b: Value| apply(e, &p.split('/').collect::<Vec<_>>(), &b).unwrap();
        let r = post(&mut e, "room/place", json!({"id": head, "x": 1.0, "y": -1.0})).unwrap();
        assert!((r["pos"][0].as_f64().unwrap() - 1.0).abs() < 0.3, "{r}");
        let r = post(&mut e, "room/place", json!({"id": par, "x": 1.0, "y": -1.0})).unwrap();
        let h = e.show.fixture(head).unwrap().mount.pos.unwrap();
        assert!(room::dist(h, [r["pos"][0].as_f64().unwrap() as f32, r["pos"][1].as_f64().unwrap() as f32, h[2]]) > 0.2, "not on top of the head");
        assert!(post(&mut e, "room/place", json!({"id": 99, "x": 0, "y": 0})).is_err());
        post(&mut e, "room/hang", json!({"ids": [head], "on": true})).unwrap();
        let h = e.show.fixture(head).unwrap().mount;
        assert!(h.hanging && h.pos.unwrap()[2] > 2.0, "up on the ceiling");
        post(&mut e, "room/wall", json!({"ids": [head], "wall": "back"})).unwrap();
        let s = state(&e);
        let l = s["lights"].as_array().unwrap().iter().find(|l| l["id"] == head).unwrap().clone();
        assert_eq!(l["walls"], json!(["back"]));
        assert_eq!(l["hanging"], true);
        // pointed at the floor in front of it, its beam lands near there
        e.selected = [head].into_iter().collect();
        post(&mut e, "room/aim", json!({"x": 1.0, "y": 0.5})).unwrap();
        e.tick(5.0);
        let s = state(&e);
        let l = s["lights"].as_array().unwrap().iter().find(|l| l["id"] == head).unwrap().clone();
        let lands = l["lands"].as_array().unwrap();
        assert!((lands[0].as_f64().unwrap() - 1.0).abs() < 0.25 && (lands[1].as_f64().unwrap() - 0.5).abs() < 0.25, "{lands:?}");
        post(&mut e, "room/turn", json!({"ids": [par], "deg": 90})).unwrap();
        assert!(e.show.fixture(par).unwrap().mount.aim.is_some());
        post(&mut e, "room/size", json!({"width": 10, "height": 4})).unwrap();
        assert_eq!(e.show.stage.width, 10.0);
        assert!((e.show.fixture(head).unwrap().mount.pos.unwrap()[2] - 3.85).abs() < 0.01, "the hanging head went up with the ceiling");
        assert!(post(&mut e, "room/wall", json!({"wall": "up"})).is_err());
        post(&mut e, "room/release", json!({})).unwrap();
        // things in the room: a table added, the par moved onto it stands on it, the table moved carries it
        let t = post(&mut e, "room/prop/add", json!({"preset": 0})).unwrap()["prop"].as_u64().unwrap();
        let tp = e.show.stage.props[t as usize].pos;
        post(&mut e, "room/place", json!({"id": par, "x": tp[0], "y": tp[1]})).unwrap();
        assert!((e.show.fixture(par).unwrap().mount.pos.unwrap()[2] - 0.75).abs() < 0.05, "on the table");
        post(&mut e, &format!("room/prop/{t}"), json!({"x": tp[0] + 1.0, "y": tp[1], "turn": 30})).unwrap();
        assert!((e.show.fixture(par).unwrap().mount.pos.unwrap()[0] - (tp[0] + 1.0)).abs() < 0.2, "went with the table");
        post(&mut e, &format!("room/prop/{t}/copy"), json!({})).unwrap();
        assert_eq!(e.show.stage.props.len(), 2);
        post(&mut e, &format!("room/prop/{t}/remove"), json!({})).unwrap();
        assert!(state(&e)["presets"].as_array().unwrap().len() > 10);
        // a window or a wall TV goes onto the back wall at its own height, not on the floor
        for name in ["Window", "Wall TV"] {
            let k = mothdmx_core::props::presets().iter().position(|p| p.0 == name).unwrap();
            let w = post(&mut e, "room/prop/add", json!({"preset": k})).unwrap()["prop"].as_u64().unwrap() as usize;
            let q = &e.show.stage.props[w];
            assert!(q.pos[2] > 0.8 && (q.pos[1] + e.show.stage.depth / 2.0 - q.size[1] / 2.0).abs() < 0.01, "{name}: {:?}", q.pos);
        }
        assert!(post(&mut e, "room/prop/9", json!({})).is_err());
        assert!(e.programmer.is_empty());
    }

    /// Lining a head up from the phone, standing by it: turned by its own pan until it faces the front wall, "This is
    /// the front", "Point right" turns it a quarter round from there (the other way when swapped), "Lean level" and
    /// "Half turn" check how far it turns, and a new number changes the kind of light and sends the check again.
    #[test]
    fn lining_a_head_up_from_the_phone() {
        let (mut e, head, par) = engine();
        let post = |e: &mut Engine, p: &str, b: Value| apply(e, &p.split('/').collect::<Vec<_>>(), &b).unwrap();
        let angles = |e: &Engine| {
            let f = e.show.fixture(head).unwrap();
            let d = e.show.def_of(f);
            beam::Range::of(d).angles(view3d::pos_of16(view3d::aim16(e, head, d)))
        };
        e.selected = [head, par].into_iter().collect();
        assert!(post(&mut e, "room/point", json!({"to": "right"})).is_err(), "no front yet");
        // the real light faces the front wall at pan +90° of its own, leaning out
        post(&mut e, "room/point", json!({"to": "level"})).unwrap();
        post(&mut e, "room/nudge", json!({"pan": 45, "tilt": -30})).unwrap();
        post(&mut e, "room/nudge", json!({"pan": 45})).unwrap();
        let a = angles(&e);
        assert!((a.0 - 90.0).abs() < 0.1 && (a.1 - 60.0).abs() < 0.1, "{a:?}");
        post(&mut e, "room/front", json!({})).unwrap();
        assert!(state(&e)["lights"][0]["front"] == true);
        post(&mut e, "room/point", json!({"to": "right"})).unwrap();
        let right = angles(&e);
        assert!((right.1.abs() - 90.0).abs() < 0.5, "level: {right:?}");
        post(&mut e, "room/swap", json!({})).unwrap();
        post(&mut e, "room/point", json!({"to": "right"})).unwrap();
        let left = angles(&e);
        let gap = wrap180(left.0 - right.0).abs();
        assert!((gap - 180.0).abs() < 1.0 || ((left.1 + right.1).abs() < 1.0 && wrap180(left.0 - right.0).abs() < 1.0), "swapped turns the other way: {right:?} {left:?}");
        // how far it moves
        post(&mut e, "room/point", json!({"to": "half"})).unwrap();
        assert!((angles(&e).0 - 180.0).abs() < 0.1);
        let r = post(&mut e, "room/range", json!({"pan": 450, "check": "half"})).unwrap();
        assert_eq!(r["keep_ranges"].as_array().unwrap().len(), 1, "the head's kind, not the PAR's");
        assert_eq!(e.show.def_of(e.show.fixture(head).unwrap()).pan_range, Some(450));
        assert!((angles(&e).0 - 180.0).abs() < 0.1, "the check went again with the new range");
        assert_eq!(state(&e)["lights"][0]["range"][0], 450.0);
        assert_eq!(state(&e)["lights"][0]["kind"], json!(e.show.fixture(head).unwrap().def), "the wizard checks each kind once");
        assert!(post(&mut e, "room/range", json!({"pan": 20})).is_err());
        assert!(post(&mut e, "room/point", json!({"to": "up"})).is_err());
    }

    /// The wizard's pad points a head as the desktop's does (middle = straight out of its top, the dashed ring level),
    /// and "Which part moves?" puts right a head whose chart had its channels the wrong way round.
    #[test]
    fn the_wizard_pad_and_the_channels_it_finds() {
        let (mut e, head, _) = engine();
        let post = |e: &mut Engine, p: &str, b: Value| apply(e, &p.split('/').collect::<Vec<_>>(), &b);
        let lean = |e: &Engine| {
            let f = e.show.fixture(head).unwrap();
            let d = e.show.def_of(f);
            let a = beam::Range::of(d).angles(view3d::pos_of16(view3d::aim16(e, head, d)));
            beam::direction(a)[2].clamp(-1.0, 1.0).acos().to_degrees()
        };
        let edge = state(&e)["lights"][0]["edge"].as_f64().unwrap() as f32;
        post(&mut e, "room/disc", json!({"ids": [head], "x": 0.0, "y": 0.0})).unwrap().unwrap();
        assert!(lean(&e) < 1.0, "the middle: straight out of its top");
        post(&mut e, "room/disc", json!({"ids": [head], "x": 90.0 / edge, "y": 0.0})).unwrap().unwrap();
        assert!((lean(&e) - 90.0).abs() < 1.0, "the dashed ring: level ({})", lean(&e));
        let p = state(&e)["lights"][0]["disc"].clone();
        assert!((p[0].as_f64().unwrap() - 90.0 / edge as f64).abs() < 0.02, "the pad shows where it is sent: {p}");
        // the real head is Pan, Tilt, Pan fine, Tilt fine
        let roles = json!([[0, "Pan"], [1, "Tilt"], [2, "PanFine"], [3, "TiltFine"]]);
        let r = post(&mut e, "room/axes", json!({"ids": [head], "roles": roles})).unwrap().unwrap();
        assert_eq!(r["changed"], true);
        assert_eq!(r["keep_ranges"].as_array().unwrap().len(), 1, "kept with the user's own fixtures");
        let d = e.show.def_of(e.show.fixture(head).unwrap());
        assert_eq!((d.find(R::Pan), d.find(R::Tilt), d.find(R::PanFine), d.find(R::TiltFine)), (Some(0), Some(1), Some(2), Some(3)));
        assert_eq!(state(&e)["lights"][0]["axes"][1][1], "Tilt");
        let r = post(&mut e, "room/axes", json!({"ids": [head], "roles": roles})).unwrap().unwrap();
        assert_eq!(r["changed"], false, "the same again changes nothing");
        assert!(post(&mut e, "room/axes", json!({"ids": [head], "roles": [[0, "Pan"], [1, "Pan"]]})).unwrap().is_err(), "two arms");
        assert!(post(&mut e, "room/axes", json!({"ids": [head], "roles": [[0, "Generic"], [1, "Generic"]]})).unwrap().is_err(), "nothing moved");
        assert!(post(&mut e, "room/axes", json!({"ids": [head], "roles": [[4, "Pan"]]})).unwrap().is_err(), "the dimmer doesn't aim it");
    }
}
