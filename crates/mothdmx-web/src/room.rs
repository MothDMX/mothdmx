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
pub fn state(e: &Engine) -> Value {
    let st = &e.show.stage;
    let lights: Vec<Value> = view3d::lights(e)
        .into_iter()
        .map(|l| {
            let f = e.show.fixture(l.id);
            let against = f.map(|f| Against::of(&f.keep_out)).unwrap_or_default();
            let lands = if l.lit() || l.moving { st.hit(l.head, l.dir).map(p3) } else { None };
            json!({
                "id": l.id, "label": l.label, "pos": p3(l.pos), "head": p3(l.head), "lands": lands,
                "colour": format!("#{:02x}{:02x}{:02x}", l.colour[0], l.colour[1], l.colour[2]), "bright": r2(l.bright),
                "moves": l.moving, "hanging": l.mount.hanging, "front": l.mount.front.is_some(), "placed": f.is_some_and(|f| f.mount.pos.is_some()),
                "mirror": l.mount.mirror, "range": [l.range.pan, l.range.tilt], "kind": l.def,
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

/// The line-up wizard's sums, from where the user pointed head `id` with the pan / tilt pad (0..1 each): `front` level
/// at the front wall (the spot at the light's own height), `back` level at the back wall turned by pan only, `right`
/// at the right wall. Level is 90° from straight out of its top, so the front mark gives how far it tilts; front to
/// back is half a turn, so the two give how far it turns (both for its kind of light, kept with the user's own fixtures
/// by the caller: `keep_ranges`); then the front of the room in its own pan, and whether right is mirrored.
fn calibrate(e: &mut Engine, id: Option<u32>, front: Option<(f32, f32)>, back: Option<(f32, f32)>, right: Option<(f32, f32)>) -> Result<Value, String> {
    let id = id.ok_or("Pick a moving head first")?;
    let front = front.ok_or("missing 'front': [pan, tilt] where it pointed level at the front wall")?;
    let f = e.show.fixture(id).ok_or("no such light")?;
    let (di, d) = (f.def, e.show.def_of(f).clone());
    if !d.body().moves() {
        return Err("That light doesn't move".into());
    }
    let mut changed = Vec::new();
    if let Some(back) = back {
        let lean = front.1 - 0.5;
        if lean.abs() < 0.08 {
            return Err("At the front wall it pointed nearly straight down (or up), not level: point it straight across, the spot at the light's own height".into());
        }
        if (back.1 - 0.5).signum() != lean.signum() {
            return Err("For the back wall slide only left or right on the pad (it tipped over the other way)".into());
        }
        let turned = (back.0 - front.0).abs();
        if turned < 0.05 {
            return Err("It hardly turned between the front and the back wall: slide left or right until it points at the back wall".into());
        }
        let tilt = (90.0 / lean.abs()).round().clamp(90.0, 360.0) as u16;
        let pan = (180.0 / turned).round().clamp(180.0, 720.0) as u16;
        let src = d.source.clone();
        for (i, x) in e.show.library.iter_mut().enumerate() {
            if i == di || (src.is_some() && x.source == src) {
                x.pan_range = Some(pan);
                x.tilt_range = Some(tilt);
                if i == di {
                    changed.push(serde_json::to_value(&*x).unwrap_or(Value::Null));
                }
            }
        }
    }
    let r = beam::Range::of(&e.show.library[di]);
    let facing = |p: (f32, f32)| Disc::facing(beam::direction(r.angles(p)));
    let ahead = facing(front).ok_or("At the front wall it pointed straight down (or up): point it straight across at the wall")?;
    let mut mount = e.show.fixture(id).map(|f| f.mount).unwrap_or_default();
    mount.set_front(ahead);
    if let Some(right) = right {
        let seen = facing(right).ok_or("At the right wall it pointed straight down (or up): point it across at the wall")?;
        // where its right is when left and right aren't swapped
        let plain = Mount { mirror: false, ..mount };
        let want = Disc::facing(Disc::mounted(90.0, &plain).direction((1.0, 0.0))).unwrap_or(ahead);
        if (wrap180(seen - ahead).abs() - 90.0).abs() > 50.0 {
            return Err("The right wall should be a quarter turn from the front: point it at the wall on your right as you face the front".into());
        }
        mount.mirror = wrap180(seen - want).abs() > 90.0;
    }
    if let Some(p) = e.show.patch.iter_mut().find(|p| p.id == id) {
        p.mount = mount;
    }
    let r = beam::Range::of(&e.show.library[di]);
    let mut said = vec!["Front saved".to_string()];
    if back.is_some() {
        said.push(format!("it turns {}° and tilts {}°", r.pan, r.tilt));
    }
    if right.is_some() {
        said.push(if mount.mirror { "left and right swapped".into() } else { "left and right as they are".into() });
    }
    Ok(json!({"ok": true, "message": said.join(", "), "keep_ranges": changed, "pan": r.pan, "tilt": r.tilt, "mirror": mount.mirror}))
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
        ["room", "lining"] => {
            // the head being lined up (null: none): its keep-out areas let it point at the wall it is up against, for
            // ten minutes at most
            let id = b.get("id").and_then(|v| v.as_u64()).map(|v| v as u32);
            e.lining_up = id.map(|id| (id, e.clock() + 600.0));
            ok
        }
        ["room", "mark"] => (|| {
            // where the head is sent now (pan, tilt 0..1 with the fine channels): one of the line-up wizard's marks
            let id = *ids_of(e, b).first().ok_or("Pick a moving head first")?;
            let f = e.show.fixture(id).ok_or("no such light")?;
            let d = e.show.def_of(f);
            let (pan, tilt) = view3d::pos_of16(view3d::aim16(e, id, d));
            Ok(json!({"ok": true, "pan": pan, "tilt": tilt}))
        })(),
        ["room", "calibrate"] => {
            let mark = |k: &str| b.get(k).and_then(|v| v.as_array()).and_then(|a| Some((a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32)));
            let id = num("id").map(|v| v as u32).or_else(|| ids_of(e, b).first().copied());
            calibrate(e, id, mark("front"), mark("back"), mark("right"))
        }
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

    /// The line-up wizard: the user points a head with the pan / tilt pad at the front wall (level), the back wall and
    /// the right wall; afterwards the room's front and right send the head exactly there, whatever the real head's
    /// tilt range (180° here, the usual guess is 270°) and whether its left and right are swapped.
    #[test]
    fn lining_a_head_up_by_pointing_it_at_the_walls() {
        for (hanging, mirror) in [(false, false), (true, false), (false, true), (true, true)] {
            let (mut e, head, _) = engine();
            // the real head: turns 540°, tilts 180°, its front 30° round in its own pan
            let real = beam::Range { pan: 540.0, tilt: 180.0 };
            let truth = Mount { hanging, mirror, front: Some(30.0), ..Mount::default() };
            e.show.patch.iter_mut().find(|p| p.id == head).unwrap().mount.hanging = hanging;
            let at = |p: (f32, f32)| Disc::mounted(90.0, &truth).direction(p);
            let mark = |dir: Vec3| {
                let a = beam::aim(dir, real, (0.0, 0.0));
                let p = real.positions(a);
                json!([p.0, p.1])
            };
            let front = mark(at((0.0, -1.0)));
            let mut back = mark(at((0.0, 1.0)));
            // the back wall reached by pan only: same lean as at the front
            if (back[1].as_f64().unwrap() - 0.5).signum() != (front[1].as_f64().unwrap() - 0.5).signum() {
                let f = real.angles((front[0].as_f64().unwrap() as f32, front[1].as_f64().unwrap() as f32));
                let a = (if f.0 > 0.0 { f.0 - 180.0 } else { f.0 + 180.0 }, f.1);
                let p = real.positions(a);
                back = json!([p.0, p.1]);
            }
            let right = mark(at((1.0, 0.0)));
            let r = apply(&mut e, &["room", "calibrate"], &json!({"id": head, "front": front, "back": back, "right": right})).unwrap().unwrap();
            let d = e.show.def_of(e.show.fixture(head).unwrap());
            assert_eq!((d.pan_range, d.tilt_range), (Some(540), Some(180)), "{r}");
            assert_eq!(r["keep_ranges"].as_array().unwrap().len(), 1);
            let m = e.show.fixture(head).unwrap().mount;
            assert_eq!(m.mirror, mirror, "hanging {hanging}: {r}");
            // MothDMX's front and right now send it where the user pointed it
            let r = beam::Range::of(d);
            for (p, want) in [((0.0, -1.0), &front), ((1.0, 0.0), &right)] {
                let dir = Disc::mounted(90.0, &m).direction(p);
                let want = beam::direction(real.angles((want[0].as_f64().unwrap() as f32, want[1].as_f64().unwrap() as f32)));
                let got = beam::direction(r.angles(r.positions(beam::aim(dir, r, (0.0, 0.0)))));
                assert!(beam::angle_between(got, want) < 1.0, "hanging {hanging} mirror {mirror}: {p:?} off by {}", beam::angle_between(got, want));
            }
        }
        // the front not level, the back wall reached by tipping over, nothing turned: said, nothing changed
        let (mut e, head, _) = engine();
        let post = |e: &mut Engine, b: Value| apply(e, &["room", "calibrate"], &b).unwrap();
        assert!(post(&mut e, json!({"id": head, "front": [0.5, 0.52], "back": [0.8, 0.52]})).is_err());
        assert!(post(&mut e, json!({"id": head, "front": [0.5, 0.9], "back": [0.8, 0.1]})).is_err());
        assert!(post(&mut e, json!({"id": head, "front": [0.5, 0.9], "back": [0.52, 0.9]})).is_err());
        assert!(e.show.def_of(e.show.fixture(head).unwrap()).tilt_range.is_none());
        // a mark is where the head is sent now
        e.selected = [head].into_iter().collect();
        let m = apply(&mut e, &["room", "mark"], &json!({})).unwrap().unwrap();
        assert!(m["pan"].as_f64().is_some() && m["tilt"].as_f64().is_some());
    }

    /// A head up against the back wall never points at it, except while the wizard lines it up (for a while).
    #[test]
    fn a_head_by_the_back_wall_can_point_at_it_while_it_is_lined_up() {
        let (mut e, head, _) = engine();
        let post = |e: &mut Engine, p: &str, b: Value| apply(e, &p.split('/').collect::<Vec<_>>(), &b).unwrap().unwrap();
        post(&mut e, "room/hang", json!({"ids": [head], "on": true}));
        post(&mut e, "room/wall", json!({"ids": [head], "wall": "back", "on": true}));
        let (mount, def) = { let f = e.show.fixture(head).unwrap(); (f.mount, e.show.def_of(f).clone()) };
        let r = beam::Range::of(&def);
        // level, straight at the back wall
        let want = beam::aim(beam::from_room(&mount, [0.0, -1.0, 0.0]), r, (0.0, 0.0));
        write_aim(&mut e, head, &def, r.positions(want));
        let sent = |e: &mut Engine| {
            let out = e.tick(0.025).to_vec();
            let f = e.show.fixture(head).unwrap();
            let v = |c: usize| out[f.slot(c)] as f32;
            beam::to_room(&f.mount, beam::direction(r.angles(((v(0) * 256.0 + v(1)) / 65535.0, (v(2) * 256.0 + v(3)) / 65535.0))))
        };
        assert!(beam::angle_between(sent(&mut e), [0.0, -1.0, 0.0]) > 10.0, "held off the wall");
        post(&mut e, "room/lining", json!({"id": head}));
        assert!(beam::angle_between(sent(&mut e), [0.0, -1.0, 0.0]) < 1.0, "while it is lined up");
        post(&mut e, "room/lining", json!({"id": null}));
        assert!(beam::angle_between(sent(&mut e), [0.0, -1.0, 0.0]) > 10.0, "held off again");
    }
}
