//! Things in the room on the 3D stage (`mothdmx_core::props`): drawn from their shared meshes (`model3d::prop_pieces`,
//! the same the web big screen draws), and in "Room objects" picked, moved, sized with dots and changed in the rows
//! above the view. Lights standing on a thing go with it (`room::carry`). Every change can be undone.

use super::super::assets::{Art, Assets};
use super::super::modern as m;
use super::super::theme::*;
use super::{add, cross, dot, hull, norm, scale, sub, View, BG, SELECT};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui};
use mothdmx_core::beam::Vec3;
use mothdmx_core::engine::Engine;
use mothdmx_core::model3d;
use mothdmx_core::props::{presets, Prop, PropKind, COLOURS};
use mothdmx_core::room;
use mothdmx_core::show::Stage;

/// What a dot on the picked thing changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grip {
    /// One of its sides, in its own axes: 0 right, 1 left, 2 front, 3 back.
    Side(usize),
    /// How high it is.
    Top,
    /// Which way it faces: drag round it to turn it.
    Turn,
}

impl Grip {
    fn tip(self) -> &'static str {
        match self {
            Grip::Side(0 | 1) => "Drag: make it wider or narrower (the other side stays put)",
            Grip::Side(_) => "Drag: make it deeper or shallower (the other side stays put)",
            Grip::Top => "Drag up or down: how high it is",
            Grip::Turn => "Drag round: turn it to face another way (in 15° steps)",
        }
    }
}

/// The turn handle's colour (warm yellow, apart from the blue size dots).
const TURN: Color32 = Color32::from_rgb(0xFF, 0xC8, 0x3C);

/// A drag going on in the view.
#[derive(Clone, Copy, Debug)]
struct Drag {
    i: usize,
    what: What,
}

#[derive(Clone, Copy, Debug)]
enum What {
    /// Moving it over the floor: where it was grabbed (from its middle), at what height, and whether it stands on
    /// something (it then goes up onto whatever it is dragged over).
    Move { off: [f32; 2], plane: f32, rest: bool },
    Side(usize),
    /// Its height, before rounding.
    Top { raw: f32 },
    /// Turning it round its middle.
    Turn,
}

fn picked_id() -> egui::Id {
    egui::Id::new("stage-prop-picked")
}

/// The thing picked in "Room objects" (an index into `Stage::props`).
pub(super) fn picked(ctx: &egui::Context, st: &Stage) -> Option<usize> {
    ctx.data(|d| d.get_temp::<Option<usize>>(picked_id())).flatten().filter(|i| *i < st.props.len())
}

pub(super) fn pick(ctx: &egui::Context, i: Option<usize>) {
    ctx.data_mut(|d| d.insert_temp(picked_id(), i));
}

// ----------------------------------------------------------------- changing things

/// Thing `i` becomes `new` (kept to a sensible size inside the room); the lights on it go with it.
fn change(e: &mut Engine, i: usize, new: Prop) {
    let Some(old) = e.show.stage.props.get(i).cloned() else { return };
    let new = e.show.stage.fit_prop(&new);
    if new == old {
        return;
    }
    e.show.stage.props[i] = new.clone();
    room::carry(&mut e.show, &old, Some(&new));
}

/// Whether all of `p` is inside the room already (`Stage::fit_prop` would leave it as it is).
fn fits(st: &Stage, p: &Prop) -> bool {
    let f = st.fit_prop(p);
    (0..3).all(|k| (f.pos[k] - p.pos[k]).abs() < 1e-3 && (f.size[k] - p.size[k]).abs() < 1e-3)
}

/// The room changed size or shape (it was `old`): every thing stays inside it, a door, window or wall TV on its wall, and the
/// lights standing on a thing go with it.
pub(super) fn follow_room(e: &mut Engine, old: &Stage) {
    for i in 0..e.show.stage.props.len() {
        let before = e.show.stage.props[i].clone();
        let after = e.show.stage.follow_walls(old, &before);
        if after != before {
            e.show.stage.props[i] = after.clone();
            room::carry(&mut e.show, &before, Some(&after));
        }
    }
}

/// What thing `i` (as `p`) would stand on: the highest top under its middle or corners (not itself, nor what stands
/// on it), else the floor.
fn floor_under(st: &Stage, p: &Prop, i: usize) -> f32 {
    let mut at = vec![[p.pos[0], p.pos[1]]];
    // the corners pulled in a little, so a thing next to another doesn't climb onto it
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

/// Door, window or wall TV `p` against the wall nearest to (`x`, `y`), lying flat on it (turned to run along it) and kept within it.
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

/// Add `q` to the room on a free spot near the middle, standing on the floor (a pillar as high as the room there; a
/// door or a wall TV against the back wall, beside the things already on it).
fn add_prop(ctx: &egui::Context, e: &mut Engine, mut q: Prop) {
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
    // at the height it comes at (the floor; a window 90 cm up, a wall TV 1.1 m, a truss hung); a kitchen thing goes on a
    // box or kitchen units
    q.pos = [spot.0, spot.1, q.pos[2]];
    let worktop = q.kind.kitchen().then(|| st.on_worktop(&q)).flatten();
    if q.name == "Pillar" {
        q.size[2] = st.ceiling_at(spot.0, spot.1);
    }
    let q = if let Some(q) = worktop {
        q
    } else if q.against_wall() {
        // along the back wall from the middle out, where nothing else is on it
        let y = -st.depth / 2.0;
        let taken = |x: f32| st.props.iter().any(|o| o.against_wall() && (o.pos[1] - y).abs() < 0.3 && (o.pos[0] - x).abs() < (o.size[0] + q.size[0]) / 2.0);
        let x = (0..40).map(|k| ((k + 1) / 2) as f32 * 0.25 * if k % 2 == 1 { 1.0 } else { -1.0 }).find(|x| !taken(*x)).unwrap_or(0.0);
        on_wall(&st, st.fit_prop(&q), x, y)
    } else {
        inside(&st, st.fit_prop(&q))
    };
    e.show.stage.props.push(q.clone());
    let i = e.show.stage.props.len() - 1;
    // lights it now covers go up onto it
    let empty = Prop { size: [0.0; 3], ..q.clone() };
    room::carry(&mut e.show, &empty, Some(&q));
    pick(ctx, Some(i));
}

/// Add preset `i` (`presets()`) to the room.
pub(super) fn add_preset(ctx: &egui::Context, e: &mut Engine, i: usize) {
    if let Some((_, _, q)) = presets().into_iter().nth(i) {
        add_prop(ctx, e, q);
    }
}

/// Another one the same as the picked thing, next to it.
pub(super) fn copy_picked(ctx: &egui::Context, e: &mut Engine) {
    let st = e.show.stage.clone();
    let Some(i) = picked(ctx, &st) else { return };
    let q = &st.props[i];
    let mut c = q.clone();
    let side = c.world([q.size[0] + 0.1, 0.0, 0.0]);
    c.pos = [side[0], side[1], q.pos[2]];
    let c = if c.against_wall() { on_wall(&st, st.fit_prop(&c), side[0], side[1]) } else { inside(&st, st.fit_prop(&c)) };
    e.show.stage.props.push(c);
    pick(ctx, Some(e.show.stage.props.len() - 1));
}

/// Take the picked thing out of the room (lights on it go down to the floor).
pub(super) fn remove_picked(ctx: &egui::Context, e: &mut Engine) {
    if let Some(i) = picked(ctx, &e.show.stage) {
        remove_prop(ctx, e, i);
    }
}

fn remove_prop(ctx: &egui::Context, e: &mut Engine, i: usize) {
    let old = e.show.stage.props.remove(i);
    room::carry(&mut e.show, &old, None);
    pick(ctx, None);
}

// ----------------------------------------------------------------- drawing

/// The colour of a corner facing `n` (lit as the lights' models are, without highlights: the web shades them the same).
fn shade(rgb: [u8; 3], n: Vec3) -> Color32 {
    let k = model3d::AMBIENT + model3d::KEY_K * dot(n, norm(model3d::KEY)).max(0.0) + model3d::FILL_K * dot(n, norm(model3d::FILL)).max(0.0);
    let c = |i: usize| (rgb[i] as f32 * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(c(0), c(1), c(2))
}

/// A small picture of thing `q`, drawn from its 3D model seen from the front, a little from the right and above, fitted
/// into the box it is given (the ribbon's buttons, the menus).
pub(super) fn picture(q: &Prop) -> std::rc::Rc<dyn Fn(&egui::Painter, Rect)> {
    let q = Prop { pos: [0.0, 0.0, 0.0], turn: 0.0, ..q.clone() };
    let pieces = model3d::prop_pieces(&q);
    std::rc::Rc::new(move |p: &egui::Painter, r: Rect| {
        let to_eye = norm([0.55, 1.0, 0.7]);
        let fwd = scale(to_eye, -1.0);
        let right = norm(cross(fwd, [0.0, 0.0, 1.0]));
        let up = cross(right, fwd);
        // seen from far off (nearly flat), then fitted into `r`
        let eye = scale(to_eye, 60.0);
        let flat = |v: Vec3| {
            let d = sub(v, eye);
            let z = dot(d, fwd);
            (pos2(dot(d, right) / z, -dot(d, up) / z), z)
        };
        let all: Vec<Pos2> = pieces.iter().flat_map(|(piece, _)| piece.pos.iter().map(|v| flat(*v).0)).collect();
        let Some(bounds) = all.iter().copied().map(|a| Rect::from_min_max(a, a)).reduce(|a, b| a.union(b)) else { return };
        let k = (r.width() / bounds.width().max(1e-6)).min(r.height() / bounds.height().max(1e-6));
        let at = |a: Pos2| r.center() + (a - bounds.center()) * k;
        let mut drawn: Vec<(f32, egui::Mesh, Vec<Pos2>)> = Vec::new();
        for (piece, rgb) in pieces.iter() {
            let mut mesh = egui::Mesh::default();
            let mut slot = vec![u32::MAX; piece.pos.len()];
            for t in &piece.tri {
                let [a, b, c] = t.map(|i| piece.pos[i as usize]);
                if dot(cross(sub(b, a), sub(c, a)), to_eye) <= 0.0 {
                    continue;
                }
                for &i in t {
                    let i = i as usize;
                    if slot[i] == u32::MAX {
                        slot[i] = mesh.vertices.len() as u32;
                        mesh.colored_vertex(at(flat(piece.pos[i]).0), shade(*rgb, piece.nor[i]));
                    }
                    mesh.indices.push(slot[i]);
                }
            }
            let n = piece.pos.len().max(1) as f32;
            let depth = piece.pos.iter().map(|v| flat(*v).1).sum::<f32>() / n;
            match drawn.last_mut() {
                Some(last) if piece.decal => last.1.append(mesh),
                _ => drawn.push((depth, mesh, piece.pos.iter().map(|v| at(flat(*v).0)).collect())),
            }
        }
        drawn.sort_by(|a, b| b.0.total_cmp(&a.0));
        let edge = Stroke::new(0.7_f32, Color32::from_rgba_unmultiplied(0x08, 0x0C, 0x12, 140));
        for (_, mesh, pts) in drawn {
            if mesh.indices.is_empty() {
                continue;
            }
            p.add(egui::Shape::mesh(mesh));
            let ring = hull(pts);
            if ring.len() >= 3 {
                p.add(egui::Shape::closed_line(ring, edge));
            }
        }
    })
}

/// Where the dots of thing `p` are.
pub(super) fn grips(p: &Prop) -> Vec<(Grip, Vec3)> {
    let [w, d, h] = p.size;
    vec![
        (Grip::Side(0), p.world([w / 2.0, 0.0, h])),
        (Grip::Side(1), p.world([-w / 2.0, 0.0, h])),
        (Grip::Side(2), p.world([0.0, d / 2.0, h])),
        (Grip::Side(3), p.world([0.0, -d / 2.0, h])),
        (Grip::Top, p.world([0.0, 0.0, h])),
    ]
    .into_iter()
    // the turn handle out past its front, level with its top (a door, window or wall TV turns by going onto another wall)
    .chain((!p.against_wall()).then(|| (Grip::Turn, p.world([0.0, d / 2.0 + turn_reach(p), h]))))
    .collect()
}

/// Corner sofa `q` mirrored where it stands (a left-hand one becomes right-hand): its sizes swapped and turned a
/// quarter back, which puts each side where the other's mirror image was.
fn swap_sides(q: &Prop) -> Prop {
    Prop { size: [q.size[1], q.size[0], q.size[2]], turn: q.turn - 90.0, ..q.clone() }
}

/// How far out past its front the turn handle is.
fn turn_reach(p: &Prop) -> f32 {
    (p.size[0].max(p.size[1]) * 0.25).clamp(0.25, 0.6)
}

/// Where dot `g` at `at` (in the room) is on screen: the height dot a little above the top, clear of the side dots.
fn grip_screen(v: &View, g: Grip, at: Vec3) -> Option<Pos2> {
    v.screen(at).map(|s| if g == Grip::Top { s - vec2(0.0, 24.0) } else { s })
}

/// Every thing in the room, its pieces far ones first. A thing flat on a wall the view leaves out (a near wall,
/// `Prop::seen_from`) is faint while `editing`, else left out. When `editing`: the picked one outlined, the hovered
/// one outlined faintly (`marks` draws the dots, over the lights).
pub(super) fn draw(p: &egui::Painter, v: &View, st: &Stage, editing: Option<(Option<usize>, Option<usize>)>) {
    struct Piece {
        depth: f32,
        mesh: egui::Mesh,
        edge: Vec<Pos2>,
        faint: bool,
    }
    let mut pieces: Vec<Piece> = Vec::new();
    let mut outlines: Vec<Vec<Pos2>> = vec![Vec::new(); st.props.len()];
    let mut last_thing = None;
    for (i, q) in st.props.iter().enumerate() {
        let faint = !q.seen_from(v.eye);
        if faint && editing.is_none() {
            continue;
        }
        for (piece, rgb) in model3d::prop_pieces(q).iter() {
            let Some(screen) = v.screen_all(&piece.pos) else { continue };
            let mid = scale(piece.pos.iter().fold([0.0; 3], |a, x| add(a, *x)), 1.0 / piece.pos.len().max(1) as f32);
            let mut mesh = egui::Mesh::default();
            let mut slot = vec![u32::MAX; piece.pos.len()];
            for t in &piece.tri {
                let [a, b, c] = t.map(|k| piece.pos[k as usize]);
                if dot(super::cross(sub(b, a), sub(c, a)), sub(v.eye, a)) <= 0.0 {
                    continue;
                }
                for &k in t {
                    let k = k as usize;
                    if slot[k] == u32::MAX {
                        slot[k] = mesh.vertices.len() as u32;
                        let c = shade(*rgb, piece.nor[k]);
                        mesh.colored_vertex(screen[k], if faint { c.gamma_multiply(0.18) } else { c });
                    }
                    mesh.indices.push(slot[k]);
                }
            }
            outlines[i].extend(screen.iter().copied());
            // a mark lying on the solid before it is drawn with it, over it
            match pieces.last_mut() {
                Some(last) if piece.decal && last_thing == Some(i) => last.mesh.append(mesh),
                _ => pieces.push(Piece { depth: v.depth(mid), mesh, edge: screen, faint }),
            }
            last_thing = Some(i);
        }
    }
    pieces.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    let edge = Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(0x08, 0x0C, 0x12, 120));
    for piece in pieces {
        if piece.mesh.indices.is_empty() {
            continue;
        }
        p.add(egui::Shape::mesh(piece.mesh));
        let ring = hull(piece.edge);
        if ring.len() >= 3 && !piece.faint {
            p.add(egui::Shape::closed_line(ring, edge));
        }
    }
    let Some((sel, hover)) = editing else { return };
    if let Some(i) = hover.filter(|h| Some(*h) != sel) {
        let ring = hull(outlines[i].clone());
        if ring.len() >= 3 {
            p.add(egui::Shape::closed_line(ring, Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(0x3F, 0xD0, 0xF0, 110))));
        }
    }
    let Some(i) = sel else { return };
    let ring = hull(outlines[i].clone());
    if ring.len() >= 3 {
        p.add(egui::Shape::closed_line(ring, Stroke::new(2.0_f32, SELECT)));
    }
}

/// The stretches of things another thing hides, dashed over it (`outlines::hidden`), so nothing in the room is ever out
/// of sight. Drawn after the things, under the lights and beams; the web big screen draws the same dashes.
pub(super) fn hidden(p: &egui::Painter, v: &View, st: &Stage) {
    use mothdmx_core::outlines;
    for h in outlines::hidden(&st.props, v.eye, 5.0 / v.focal) {
        let (Some(a), Some(b)) = (v.screen(h.from), v.screen(h.to)) else { continue };
        let [r, g, bl] = outlines::colour(st.props[h.thing].colour);
        p.extend(egui::Shape::dashed_line(&[a, b], Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(r, g, bl, 200)), 5.0, 3.5));
    }
}

/// The picked thing's dots, and its name and size over it (drawn last, over the lights and beams).
pub(super) fn marks(p: &egui::Painter, v: &View, st: &Stage, sel: Option<usize>, hot: Option<Grip>) {
    let Some(q) = sel.and_then(|i| st.props.get(i)) else { return };
    if let (Some(a), Some(b)) = (v.screen(q.world([0.0, 0.0, q.size[2]])), grip_screen(v, Grip::Top, q.world([0.0, 0.0, q.size[2]]))) {
        p.line_segment([a, b], Stroke::new(1.5_f32, Color32::WHITE));
    }
    for (g, at) in grips(q) {
        let Some(at) = grip_screen(v, g, at) else { continue };
        let r = if hot == Some(g) { 7.5 } else { 5.5 };
        if g == Grip::Turn {
            // a yellow dot on a dashed stem from its middle, with a curved arrow round it
            if let Some(mid) = v.screen(q.world([0.0, 0.0, q.size[2]])) {
                p.extend(egui::Shape::dashed_line(&[mid, at], Stroke::new(1.2_f32, TURN.gamma_multiply(0.8)), 4.0, 3.0));
            }
            let ring = r + 5.0;
            let arc: Vec<Pos2> = (0..=16).map(|k| {
                let a = (-200.0 + k as f32 * 13.0_f32).to_radians();
                at + vec2(a.cos(), a.sin()) * ring
            }).collect();
            let (end, before) = (arc[arc.len() - 1], arc[arc.len() - 3]);
            let dir = (end - before).normalized();
            let side = vec2(-dir.y, dir.x);
            p.add(egui::Shape::line(arc, Stroke::new(2.0_f32, TURN)));
            p.add(egui::Shape::convex_polygon(vec![end + dir * 5.0, end - dir * 2.0 + side * 4.0, end - dir * 2.0 - side * 4.0], TURN, Stroke::NONE));
            p.circle(at, r, TURN, Stroke::new(1.5_f32, BG));
            continue;
        }
        p.circle(at, r, if g == Grip::Top { Color32::WHITE } else { SELECT }, Stroke::new(1.5_f32, BG));
        if g == Grip::Top {
            for k in [-1.0f32, 1.0] {
                let tip = at + vec2(0.0, k * (r + 7.0));
                p.add(egui::Shape::convex_polygon(vec![tip, tip + vec2(-4.0, -k * 5.0), tip + vec2(4.0, -k * 5.0)], Color32::WHITE, Stroke::NONE));
            }
            // its name and size over it
            let text = format!("{}  ·  {:.2} × {:.2} m, {:.2} m high", q.title(), q.size[0], q.size[1], q.size[2]);
            p.text(at - vec2(0.0, r + 16.0), Align2::CENTER_BOTTOM, text, m::font(11.0), Color32::WHITE);
        }
    }
}

// ----------------------------------------------------------------- the view's input

/// Whether a thing or one of its dots is being dragged in the view `view` (a drag on the room slides the view instead).
pub(super) fn holding(ctx: &egui::Context, view: egui::Id) -> bool {
    ctx.data(|m| m.get_temp::<Option<Drag>>(view.with("prop-drag"))).flatten().is_some()
}

/// "Room objects" in the view: click a thing to pick it (the room: none), drag it to move it, drag its dots to size it.
/// Returns what to draw (picked, hovered, the dot under the mouse) and a hint for what is under the mouse.
pub(super) fn input(ui: &Ui, resp: &egui::Response, v: &View, e: &mut Engine) -> ((Option<usize>, Option<usize>, Option<Grip>), Option<&'static str>) {
    let ctx = ui.ctx().clone();
    let st = e.show.stage.clone();
    let sel = picked(&ctx, &st);
    let drag_id = resp.id.with("prop-drag");
    let grip_under = |at: Pos2| -> Option<Grip> {
        let i = sel?;
        grips(&st.props[i])
            .into_iter()
            .filter_map(|(g, q)| grip_screen(v, g, q).map(|s| (g, s.distance(at))))
            .filter(|(_, d)| *d < 14.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
    };
    let prop_under = |at: Pos2| st.prop_hit_seen(v.eye, v.ray(at));
    let pointer = resp.interact_pointer_pos();
    if resp.clicked() {
        if let Some(at) = pointer {
            if grip_under(at).is_none() {
                pick(&ctx, prop_under(at).map(|x| x.0));
            }
        }
    }
    if resp.drag_started_by(egui::PointerButton::Primary) {
        let origin = ui.input(|i| i.pointer.press_origin()).or(pointer);
        let d = origin.and_then(|at| {
            if let (Some(i), Some(g)) = (sel, grip_under(at)) {
                let what = match g {
                    Grip::Side(k) => What::Side(k),
                    Grip::Top => What::Top { raw: st.props[i].size[2] },
                    Grip::Turn => What::Turn,
                };
                return Some(Drag { i, what });
            }
            let (i, t) = prop_under(at)?;
            let q = add(v.eye, scale(v.ray(at), t));
            let p = &st.props[i];
            let rest = (p.pos[2] - floor_under(&st, p, i)).abs() < 0.03;
            Some(Drag { i, what: What::Move { off: [q[0] - p.pos[0], q[1] - p.pos[1]], plane: q[2], rest } })
        });
        if let Some(d) = d {
            pick(&ctx, Some(d.i));
        }
        ctx.data_mut(|m| m.insert_temp(drag_id, d));
    }
    let held: Option<Drag> = ctx.data(|m| m.get_temp::<Option<Drag>>(drag_id)).flatten();
    if resp.dragged_by(egui::PointerButton::Primary) {
        if let (Some(mut d), Some(at)) = (held, pointer) {
            if let Some(p) = st.props.get(d.i) {
                // where the mouse ray crosses the level `z`
                let on_level = |z: f32| -> Option<Vec3> {
                    let r = v.ray(at);
                    let t = if r[2].abs() > 1e-4 { (z - v.eye[2]) / r[2] } else { -1.0 };
                    (t > 0.0).then(|| add(v.eye, scale(r, t)))
                };
                let cm = |x: f32| (x * 100.0).round() / 100.0;
                let mut n = p.clone();
                match &mut d.what {
                    What::Move { off, plane, rest } => {
                        if let Some(q) = on_level(*plane) {
                            n.pos[0] = cm(q[0] - off[0]);
                            n.pos[1] = cm(q[1] - off[1]);
                            // a door slides along the walls, onto the nearest one
                            n = if p.against_wall() { on_wall(&st, n.clone(), n.pos[0], n.pos[1]) } else { inside(&st, n) };
                            if *rest {
                                n.pos[2] = floor_under(&st, &n, d.i);
                            }
                        }
                    }
                    What::Side(k) => {
                        if let Some(q) = on_level(p.pos[2] + p.size[2]) {
                            let (axis, sign) = [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)][*k];
                            let l = p.local(q);
                            // the other side stays where it is; sizes go in 5 cm steps, up to a wall
                            let sized = |size: f32| {
                                let mut shift = [0.0; 3];
                                shift[axis] = sign * (size - p.size[axis]) / 2.0;
                                let at = p.world(shift);
                                let mut n = p.clone();
                                n.pos = [at[0], at[1], p.pos[2]];
                                n.size[axis] = size;
                                n
                            };
                            let want = (((sign * l[axis] + p.size[axis] / 2.0) * 20.0).round() / 20.0).max(0.05);
                            n = sized(want);
                            if !fits(&st, &n) && fits(&st, p) && want > p.size[axis] {
                                let (mut lo, mut hi) = (p.size[axis], want);
                                for _ in 0..14 {
                                    let mid = (lo + hi) / 2.0;
                                    if fits(&st, &sized(mid)) {
                                        lo = mid;
                                    } else {
                                        hi = mid;
                                    }
                                }
                                n = sized((lo * 100.0).floor() / 100.0);
                            }
                        }
                    }
                    What::Top { raw } => {
                        let top = p.world([0.0, 0.0, p.size[2]]);
                        *raw = (*raw - resp.drag_delta().y / v.px(top)).max(0.05);
                        n.size[2] = cm(*raw);
                    }
                    What::Turn => {
                        // its front turns towards the mouse, round its middle, in 15° steps
                        if let Some(q) = on_level(p.pos[2] + p.size[2]) {
                            let (dx, dy) = (q[0] - p.pos[0], q[1] - p.pos[1]);
                            if dx.hypot(dy) > 0.05 {
                                n.turn = (dx.atan2(dy).to_degrees() / 15.0).round() * 15.0;
                                n = inside(&st, n);
                            }
                        }
                    }
                }
                change(e, d.i, n);
                ctx.data_mut(|m| m.insert_temp(drag_id, Some(d)));
            }
        }
    }
    if resp.drag_stopped() {
        ctx.data_mut(|m| m.remove::<Option<Drag>>(drag_id));
    }
    let hot = held.and_then(|d| match d.what {
        What::Side(k) => Some(Grip::Side(k)),
        What::Top { .. } => Some(Grip::Top),
        What::Turn => Some(Grip::Turn),
        What::Move { .. } => None,
    });
    let hover_grip = resp.hover_pos().and_then(grip_under);
    let hover = resp.hover_pos().and_then(|at| prop_under(at).map(|x| x.0));
    let tip = match (held, hover_grip, hover) {
        (Some(_), _, _) => None,
        (None, Some(g), _) => Some(g.tip()),
        (None, None, Some(_)) => Some("Click to pick it, drag to move it (it goes up onto what you drag it over)"),
        _ => None,
    };
    ((picked(&ctx, &e.show.stage), hover, hot.or(hover_grip)), tip)
}

// ----------------------------------------------------------------- the rows above the view

/// "Room objects": buttons to add things, and the picked thing's name, shape, size, place, turn and colour.
pub(super) fn rows(ui: &mut Ui, e: &mut Engine, assets: &mut Assets) {
    let ctx = ui.ctx().clone();
    let small = |ui: &mut Ui, t: &str| {
        ui.label(egui::RichText::new(t).font(m::font(12.0)).color(muted()));
    };
    let st = e.show.stage.clone();
    let Some(i) = picked(&ctx, &st) else {
        ui.horizontal_wrapped(|ui| {
            small(
                ui,
                if st.props.is_empty() {
                    "Build up your room: pick furniture, the DJ booth, speakers, plants and more in the groups above, then drag it to where it really is. Lights put on top of it in \"Place lights\" stand on it."
                } else {
                    "Click a thing in the room to change it: drag it to move it, drag its blue dots to size it, the white dot to make it higher, the yellow one round to turn it, Delete to remove it. Lights on top of it move with it. Add more with \"Add to the room\" above."
                },
            );
        });
        return;
    };
    let q = st.props[i].clone();
    ui.horizontal_wrapped(|ui| {
        let mut name = q.name.clone();
        let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(120.0).hint_text(q.kind.label()));
        if r.changed() {
            e.show.stage.props[i].name = name;
        }
        for &k in q.kind.family().iter().filter(|_| q.kind.family().len() > 1) {
            if m::pill(ui, k.label(), q.kind == k).on_hover_text(kind_tip(k)).clicked() && q.kind != k {
                let mut n = Prop { kind: k, ..q.clone() };
                // a speaker, plant or kitchen thing becomes the size that kind usually is (a sub the size of a column
                // speaker looks wrong), and takes its name unless the user named it
                if k.sized() {
                    let ready = presets();
                    if let Some((_, _, like)) = ready.iter().find(|p| p.2.kind == k) {
                        n.size = like.size;
                        if q.name.trim().is_empty() || ready.iter().any(|p| p.0 == q.name.trim()) {
                            n.name = like.name.clone();
                        }
                    }
                    n = inside(&st, n);
                }
                change(e, i, n);
            }
        }
        if q.kind == PropKind::Tv {
            for (wall, name, tip) in [(false, "On its stand", "Standing on its stand: drag it onto a sideboard or a table"), (true, "On the wall", "Flat on the nearest wall, its bottom 1.1 m up")] {
                if m::pill(ui, name, q.wall == wall).on_hover_text(tip).clicked() && q.wall != wall {
                    let screen = q.size[0] * 9.0 / 16.0 + 0.03;
                    let mut n = Prop { wall, ..q.clone() };
                    if wall {
                        n.size = [q.size[0], 0.06, screen];
                        n.pos[2] = q.pos[2].max(1.1);
                        n = on_wall(&st, n, q.pos[0], q.pos[1]);
                    } else {
                        n.size = [q.size[0], 0.25, screen + 0.08];
                        n.pos[2] = 0.0;
                        n.pos[2] = floor_under(&st, &n, i);
                        n = inside(&st, n);
                    }
                    change(e, i, n);
                }
            }
        }
        if q.kind == PropKind::Door {
            for (glass, name, tip) in [(false, "Wooden", "Solid wooden doors"), (true, "Glass", "Glass panes in slim frames: patio, garden or French doors")] {
                if m::pill(ui, name, q.glass == glass).on_hover_text(tip).clicked() && q.glass != glass {
                    change(e, i, Prop { glass, ..q.clone() });
                }
            }
        }
        if q.kind == PropKind::Sink {
            for (left, name) in [(true, "Bowl on the left"), (false, "Bowl on the right")] {
                let tip = if left { "The bowl on the left and the drainer on the right, as you stand at the sink" } else { "The bowl on the right and the drainer on the left, as you stand at the sink" };
                if m::pill(ui, name, q.bowl_left() == left).on_hover_text(tip).clicked() && q.bowl_left() != left {
                    change(e, i, Prop { flip: left, ..q.clone() });
                }
            }
        }
        let leaves = match q.kind {
            PropKind::Door => Some([(1, "Single", "One door"), (2, "Double", "A pair of doors meeting in the middle"), (3, "Triple", "Three doors side by side")]),
            PropKind::Window => Some([(1, "Single", "One pane of glass"), (2, "Double", "Two panes side by side"), (3, "Triple", "Three panes side by side")]),
            _ => None,
        };
        if let Some(leaves) = leaves {
            for (n, name, tip) in leaves {
                if m::pill(ui, name, q.leaf_count() == n).on_hover_text(tip).clicked() && q.leaf_count() != n {
                    change(e, i, Prop { leaves: n as u8, ..q.clone() });
                }
            }
        }
        ui.add_space(8.0);
        let mut size = q.size;
        let mut changed = false;
        for (k, name) in [(0, "wide"), (1, "deep"), (2, "high")] {
            let r = ui.add(egui::DragValue::new(&mut size[k]).range(0.05..=30.0).speed(0.01).max_decimals(2).suffix(" m"));
            changed |= r.changed();
            small(ui, name);
        }
        if changed {
            change(e, i, Prop { size, ..q.clone() });
        }
        if q.kind == PropKind::CornerSofa {
            let mut seat = q.seat_depth();
            let r = ui.add(egui::DragValue::new(&mut seat).range(0.3..=2.0).speed(0.01).max_decimals(2).suffix(" m"));
            let r = r.on_hover_text("How deep its seats are, from the back to the front edge of the cushions");
            if r.changed() {
                change(e, i, Prop { seat, ..q.clone() });
            }
            small(ui, "seats");
            if m::pill(ui, "Swap sides", false).on_hover_text("Mirror it: the long side and the short side swap ends (a left-hand or right-hand corner sofa), in the same place").clicked() {
                change(e, i, swap_sides(&q));
            }
        }
        ui.add_space(8.0);
        if m::pill(ui, "Remove", false).on_hover_text("Take it out of the room (or press Delete); lights on it go down to the floor. Ctrl+Z puts it back").clicked() {
            remove_picked(&ctx, e);
        }
    });
    if picked(&ctx, &e.show.stage) != Some(i) {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        small(ui, "Its middle is");
        let mut pos = q.pos;
        let fields = super::place_fields(ui, &st, &mut pos, "off the floor", "How high its bottom is (0 = on the floor)");
        let mut changed = false;
        for r in &fields {
            changed |= r.changed();
        }
        if changed {
            change(e, i, Prop { pos, ..q.clone() });
        }
        let under = floor_under(&st, &q, i);
        if q.pos[2] > under + 0.01 && m::pill(ui, "Put it down", false).on_hover_text("Down onto the floor (or what is under it)").clicked() {
            change(e, i, Prop { pos: [q.pos[0], q.pos[1], under], ..q.clone() });
        }
        let ceiling = st.ceiling_at(q.pos[0], q.pos[1]) - q.size[2];
        if q.kind == PropKind::Ball && (q.pos[2] - ceiling).abs() > 0.01 && m::pill(ui, "Hang it up", false).on_hover_text("Up under the ceiling, like a mirror ball").clicked() {
            change(e, i, Prop { pos: [q.pos[0], q.pos[1], ceiling - 0.3], ..q.clone() });
        }
        ui.add_space(8.0);
        if q.against_wall() {
            small(ui, "Drag it onto another wall to turn it.");
        } else {
            let tex = assets.art(&ctx, Art::StageTurn);
            for (name, deg) in [("Turn left", -15.0), ("Turn right", 15.0)] {
                if m::pill_pic(ui, &tex, deg > 0.0, name, false).on_hover_text("Turn it round 15° (seen from above); or drag the yellow turn handle in the room").clicked() {
                    change(e, i, inside(&st, Prop { turn: q.turn + deg, ..q.clone() }));
                }
            }
            let mut turn = q.turn;
            let r = ui.add(egui::DragValue::new(&mut turn).range(-180.0..=180.0).speed(1.0).max_decimals(0).suffix("°")).on_hover_text("How far it is turned round, clockwise seen from above");
            if r.changed() {
                change(e, i, inside(&st, Prop { turn, ..q.clone() }));
            }
            small(ui, "turned");
        }
        ui.add_space(8.0);
        for (name, c) in COLOURS {
            let (rect, r) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
            let on = q.colour == c;
            ui.painter().rect_filled(rect.shrink(if on { 1.0 } else { 2.0 }), 4.0, Color32::from_rgb(c[0], c[1], c[2]));
            if on || r.hovered() {
                ui.painter().rect_stroke(rect, 5.0, Stroke::new(if on { 2.0_f32 } else { 1.0_f32 }, accent_dark()), egui::StrokeKind::Inside);
            }
            if r.on_hover_text(name).clicked() && !on {
                e.show.stage.props[i].colour = c;
            }
        }
    });
}

fn kind_tip(k: PropKind) -> &'static str {
    match k {
        PropKind::Block => "A box: a DJ booth, a stage riser, a cupboard",
        PropKind::Table => "A top on four legs: beams go under it",
        PropKind::Ball => "A ball, stretched to the size you give it",
        PropKind::Round => "Round and upright: a pillar, a drum, a round table",
        PropKind::Sofa => "A sofa: drag its ends to make it longer (it gets more cushions)",
        PropKind::CornerSofa => "An L-shaped sofa: drag the end of either side to stretch that side",
        PropKind::Stool => "A bar stool: a padded seat on a metal pole",
        PropKind::Door => "A door in its frame, against a wall",
        PropKind::Window => "A window in its frame on a wall, a sill under it",
        PropKind::Tv => "A flatscreen TV, on its stand or on a wall",
        PropKind::Speaker => "A speaker cabinet: its cones and horn fill its front whatever size you make it",
        PropKind::Sub => "A subwoofer: big cones across its front, more as you make it wider",
        PropKind::PoleSpeaker => "A speaker up on a pole: on the floor it has a round base, on a subwoofer the pole goes into it",
        PropKind::Column => "A slim column of small speakers, as column PAs have: stand it on a subwoofer",
        PropKind::DragonTree => "A tall dragon tree in a big pot: three trunks, each with a tuft of narrow leaves",
        PropKind::SnakePlant => "A snake plant: upright sword leaves out of a pot",
        PropKind::SpiderPlant => "A small spider plant: narrow leaves arching over its pot (fits on a window's sill)",
        PropKind::Cactus => "A little cactus with two arms (fits on a window's sill)",
        PropKind::Sink => "A kitchen sink with a drainer and a mixer tap: drag it onto a box, your worktop",
        PropKind::Hob => "An induction hob with four zones: drag it onto a box, your worktop",
        PropKind::Fridge => "A tall fridge freezer",
        PropKind::Bookcase => "A bookcase full of books: more shelves as it gets taller",
        PropKind::Cabinet => "A sideboard or cupboard: doors along its front (more as it gets longer)",
        PropKind::KitchenUnits => "Kitchen base units under a dark worktop: sinks and hobs go on top",
        PropKind::FloorLamp => "A floor lamp with a fabric shade",
        PropKind::Rug => "A rug on the floor",
        PropKind::Bar => "A bar counter: its front is the customers' side, with a foot rail",
        PropKind::BackBar => "Shelves of bottles over a cupboard, a mirror behind: against the wall behind the bar",
        PropKind::DjBooth => "A DJ booth with two decks and a mixer: the DJ stands behind it",
        PropKind::PoserTable => "A tall round table to stand at",
        PropKind::Truss => "Box truss along its length: raise it with its white dot, make it longer with its end dots",
        PropKind::AcWall => "A split air conditioner high on a wall",
        PropKind::AcCeiling => "A ceiling cassette air conditioner: it stays up in the ceiling",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_stay_in_the_room_and_snap_to_walls() {
        let st = Stage::default();
        let q = Prop { pos: [2.85, 0.0, 0.0], size: [0.5, 0.5, 1.0], ..Default::default() };
        // 2.85 + 0.25 is past the right wall (3 m): pulled in flush against it
        let p = inside(&st, q.clone());
        assert!((p.pos[0] - 2.75).abs() < 1e-4, "{:?}", p.pos);
        let p = inside(&st, Prop { pos: [2.7, 0.0, 0.0], ..q });
        assert!((p.pos[0] - 2.75).abs() < 1e-4, "within 8 cm: flush with the wall");
    }

    #[test]
    fn doors_go_flat_against_the_nearest_wall() {
        let st = Stage::default();
        let d = presets().into_iter().find(|p| p.0 == "Double door").unwrap().2;
        // near the right wall: turned to run along it, flush against it
        let p = on_wall(&st, d.clone(), 2.6, 0.4);
        assert_eq!(p.turn, -90.0);
        assert!((p.pos[0] - (3.0 - 0.05)).abs() < 1e-4 && (p.pos[1] - 0.4).abs() < 1e-4, "{:?}", p.pos);
        assert!(p.corners().iter().all(|c| c[0] <= 3.0 + 1e-4));
        // near the back wall, past its end: slid back so all of it is on the wall
        let p = on_wall(&st, d, 2.5, -2.4);
        assert_eq!(p.turn, 0.0);
        assert!((p.pos[0] - (3.0 - 0.8)).abs() < 1e-4 && (p.pos[1] + 2.45).abs() < 1e-4, "{:?}", p.pos);
    }

    #[test]
    fn swap_sides_mirrors_a_corner_sofa_in_place() {
        for turn in [0.0, 30.0, -90.0] {
            let c = Prop { kind: PropKind::CornerSofa, pos: [0.4, -0.2, 0.0], size: [2.6, 2.0, 0.85], seat: 0.9, turn, ..Default::default() };
            let m = swap_sides(&c);
            // the same shape seen in a mirror across its own middle line (front to back)
            let mut checked = 0;
            for i in -12..=12 {
                for j in -10..=10 {
                    let l = [i as f32 * 0.1 + 0.03, j as f32 * 0.1 + 0.03, 0.0];
                    let (a, b) = (c.world(l), c.world([-l[0], l[1], 0.0]));
                    let (ta, tb) = (c.top_at(a[0], a[1]), m.top_at(b[0], b[1]));
                    assert_eq!(ta.is_some(), tb.is_some(), "turned {turn}, at {l:?}");
                    checked += ta.is_some() as usize;
                }
            }
            assert!(checked > 100);
        }
    }

    #[test]
    fn a_thing_dragged_onto_another_goes_on_top() {
        let mut st = Stage::default();
        st.props.push(Prop { kind: PropKind::Table, pos: [0.0, 0.0, 0.0], size: [1.2, 0.7, 0.75], ..Default::default() });
        st.props.push(Prop { pos: [0.1, 0.0, 0.0], size: [0.3, 0.3, 0.3], ..Default::default() });
        assert!((floor_under(&st, &st.props[1], 1) - 0.75).abs() < 1e-3);
        st.props[1].pos[2] = 0.75;
        assert_eq!(floor_under(&st, &st.props[0], 0), 0.0, "not onto what stands on it");
    }
}
