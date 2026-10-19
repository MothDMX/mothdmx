//! The lights on the 3D stage, drawn from their shared models (`mothdmx_core::model3d`, the same the web big screen
//! draws): each convex piece's faces turned towards the camera, shaded smoothly per corner (a key light from above, a
//! fill, highlights and a cool rim), the pieces far ones first, decals (lenses, LEDs, displays, vents) over the piece
//! they lie on. Lenses and LEDs shine in the light's colour when it is on.

use super::{add, dot, hull, norm, scale, sub, Light, View, SELECT};
use eframe::egui::{self, pos2, Color32, Pos2, Stroke};
use mothdmx_core::beam::Vec3;
use mothdmx_core::fixture::Body;
use mothdmx_core::model3d::{self, Mat};

pub(super) use mothdmx_core::view3d::{default_aim, origin, side};

/// What a lens and its bright middle show: the light's colour when it is on (a strobe's flash white, a laser its first
/// beam's colour).
fn lens_colours(l: &Light) -> Option<([u8; 3], [u8; 3])> {
    let lit = l.bright > 0.04;
    let c = match l.body {
        Body::Strobe => [0xF4, 0xF8, 0xFF],
        Body::Laser => l.beams.first().copied().unwrap_or(l.colour).to_array()[..3].try_into().unwrap_or([0x30, 0xFF, 0x50]),
        _ => [l.colour.r(), l.colour.g(), l.colour.b()],
    };
    model3d::lens_colours(lit.then_some(c))
}

/// The colour of a corner facing `n`, seen along `view` (towards the eye).
fn shade(mat: Mat, n: Vec3, view: Vec3, lens: Option<([u8; 3], [u8; 3])>) -> Color32 {
    let look = mat.look();
    match (mat, lens) {
        (Mat::Lens, Some((c, _))) | (Mat::Hot, Some((_, c))) => return Color32::from_rgb(c[0], c[1], c[2]),
        _ if look.glow => return Color32::from_rgb(look.rgb[0], look.rgb[1], look.rgb[2]),
        _ => {}
    }
    let key = norm(model3d::KEY);
    let diffuse = model3d::AMBIENT + model3d::KEY_K * dot(n, key).max(0.0) + model3d::FILL_K * dot(n, norm(model3d::FILL)).max(0.0);
    let spec = look.spec * dot(n, norm(add(key, view))).max(0.0).powf(look.shine) * 255.0;
    let rim = model3d::RIM_K * (1.0 - dot(n, view).max(0.0)).powi(3);
    let c = |i: usize| (look.rgb[i] as f32 * diffuse + spec + model3d::RIM[i] as f32 * rim).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(c(0), c(1), c(2))
}

/// How much bigger than life a light is drawn, so a far one is still big enough to see and click (its base stays where
/// it is).
fn grow(v: &View, l: &Light) -> f32 {
    (34.0 / (0.45 * v.px(l.pos))).clamp(1.0, 1.8)
}

/// Where a light's beam starts as drawn (on its lens, with the light drawn bigger than life).
pub(super) fn apex(v: &View, l: &Light) -> Vec3 {
    add(l.pos, scale(sub(l.head, l.pos), grow(v, l)))
}

/// Draw light `l`: its pieces far ones first, each piece's faces turned towards the camera shaded per corner, decals
/// over the piece they lie on; a thin dark edge round each piece; an outline round the light when selected. Returns
/// where its name goes (under it).
pub(super) fn draw(p: &egui::Painter, v: &View, l: &Light) -> Option<Pos2> {
    let model = model3d::model(l.kind);
    let k = grow(v, l);
    let frames = model3d::frames(l.kind, l.pos, &l.mount, l.dir, l.now.0);
    let lens = lens_colours(l);
    // each solid with the decals after it, and how far its middle is
    struct Group {
        depth: f32,
        mesh: egui::Mesh,
        edge: Vec<Pos2>,
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut all: Vec<Pos2> = Vec::new();
    for piece in &model.pieces {
        let f = &frames[piece.part.index()];
        let pts: Vec<Vec3> = piece.pos.iter().map(|q| add(l.pos, scale(sub(f.point(*q), l.pos), k))).collect();
        let Some(screen) = v.screen_all(&pts) else { continue };
        if !piece.decal || groups.is_empty() {
            let mid = scale(pts.iter().fold([0.0; 3], |a, q| add(a, *q)), 1.0 / pts.len().max(1) as f32);
            groups.push(Group { depth: v.depth(mid), mesh: egui::Mesh::default(), edge: screen.clone() });
            all.extend(screen.iter().copied());
        }
        // only the corners of faces turned towards the camera are shaded and drawn
        let g = groups.last_mut().unwrap();
        let mut slot = vec![u32::MAX; pts.len()];
        for t in &piece.tri {
            let [a, b, c] = t.map(|i| pts[i as usize]);
            if dot(super::cross(sub(b, a), sub(c, a)), sub(v.eye, a)) <= 0.0 {
                continue;
            }
            for &i in t {
                let i = i as usize;
                if slot[i] == u32::MAX {
                    slot[i] = g.mesh.vertices.len() as u32;
                    g.mesh.colored_vertex(screen[i], shade(piece.mat, norm(f.dir(piece.nor[i])), norm(sub(v.eye, pts[i])), lens));
                }
                g.mesh.indices.push(slot[i]);
            }
        }
    }
    if all.is_empty() {
        return None;
    }
    groups.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    let edge = Stroke::new(0.7_f32, Color32::from_rgba_unmultiplied(0x08, 0x0C, 0x12, 110));
    for g in groups {
        if g.mesh.indices.is_empty() {
            continue;
        }
        p.add(egui::Shape::mesh(g.mesh));
        let ring = hull(g.edge);
        if ring.len() >= 3 {
            p.add(egui::Shape::closed_line(ring, edge));
        }
    }
    if l.selected {
        let outline = hull(all.clone());
        if outline.len() >= 3 {
            p.add(egui::Shape::closed_line(outline, Stroke::new(2.0_f32, SELECT)));
        }
    }
    let x = (all.iter().map(|q| q.x).fold(f32::MAX, f32::min) + all.iter().map(|q| q.x).fold(f32::MIN, f32::max)) / 2.0;
    let below = all.iter().map(|q| q.y).fold(f32::MIN, f32::max);
    Some(pos2(x, below + 4.0))
}
