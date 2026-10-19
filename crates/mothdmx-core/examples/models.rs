//! Pictures of every light's 3D model (`model3d`), off and on, from three sides, for working on the models:
//! `cargo run --release --example models -- out.ppm [pixels per cell]` (a PPM picture; `convert out.ppm out.png`).

use mothdmx_core::fixture::Mount;
use mothdmx_core::model3d::{self, frames, Kind, Mat};
use mothdmx_core::view3d::{add, cross, dot, norm, scale, sub};

type V = [f32; 3];

fn shade(mat: Mat, n: V, view: V, lens: Option<([u8; 3], [u8; 3])>) -> [u8; 3] {
    let look = mat.look();
    match (mat, lens) {
        (Mat::Lens, Some((c, _))) | (Mat::Hot, Some((_, c))) => return c,
        _ if look.glow => return look.rgb,
        _ => {}
    }
    let key = norm(model3d::KEY);
    let d = model3d::AMBIENT + model3d::KEY_K * dot(n, key).max(0.0) + model3d::FILL_K * dot(n, norm(model3d::FILL)).max(0.0);
    let spec = look.spec * dot(n, norm(add(key, view))).max(0.0).powf(look.shine) * 255.0;
    let rim = model3d::RIM_K * (1.0 - dot(n, view).max(0.0)).powi(3);
    std::array::from_fn(|i| (look.rgb[i] as f32 * d + spec + model3d::RIM[i] as f32 * rim).clamp(0.0, 255.0) as u8)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned().unwrap_or("models.ppm".into());
    let cell: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(300);
    let kinds = [Kind::SpotHead, Kind::WashHead, Kind::Scanner, Kind::LedPar, Kind::CanPar, Kind::Bar(8), Kind::Strobe, Kind::Laser, Kind::Effect, Kind::Fog];
    // columns: off from the front-left, on from the front-right, on from behind
    let views: [(f32, f32, bool); 3] = [(-0.6, 0.35, false), (0.7, 0.3, true), (2.6, 0.35, true)];
    let (w, h) = (cell * views.len(), cell * kinds.len());
    let mut img = vec![[0x1C_u8, 0x26, 0x33]; w * h];
    let mut zb = vec![f32::MAX; w * h];
    for (row, &k) in kinds.iter().enumerate() {
        for (col, &(yaw, pitch, lit)) in views.iter().enumerate() {
            let m = Mount::default();
            let moving = matches!(k, Kind::SpotHead | Kind::WashHead | Kind::Scanner);
            let dir = if moving { norm([0.35, 0.8, 0.45]) } else if matches!(k, Kind::Fog | Kind::Laser) { [0.0, 1.0, 0.0] } else { norm([0.0, 0.55, 0.85]) };
            let fr = frames(k, [0.0; 3], &m, dir, 25.0);
            let size = if matches!(k, Kind::Bar(_)) { 1.25 } else { 0.62 };
            let target = [0.0, 0.0, 0.15];
            let eye = add(target, scale([yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()], 3.0));
            let fwd = norm(sub(target, eye));
            let right = norm(cross(fwd, [0.0, 0.0, 1.0]));
            let upv = cross(right, fwd);
            let focal = cell as f32 * 3.0 / size;
            let lens = lit.then(|| model3d::lens_colours(Some([0x30, 0xB0, 0xFF]))).flatten();
            let (ox, oy) = ((col * cell) as f32 + cell as f32 / 2.0, (row * cell) as f32 + cell as f32 / 2.0);
            let model = model3d::model(k);
            for p in &model.pieces {
                let f = &fr[p.part.index()];
                let pts: Vec<V> = p.pos.iter().map(|q| f.point(*q)).collect();
                let proj: Vec<(f32, f32, f32)> = pts
                    .iter()
                    .map(|q| {
                        let v = sub(*q, eye);
                        let z = dot(v, fwd);
                        (ox + dot(v, right) / z * focal, oy - dot(v, upv) / z * focal, z - if p.decal { 0.002 } else { 0.0 })
                    })
                    .collect();
                let cols: Vec<[u8; 3]> = pts.iter().enumerate().map(|(i, q)| shade(p.mat, norm(f.dir(p.nor[i])), norm(sub(eye, *q)), lens)).collect();
                for t in &p.tri {
                    let [a, b, c] = t.map(|i| i as usize);
                    let n = cross(sub(pts[b], pts[a]), sub(pts[c], pts[a]));
                    if dot(n, sub(eye, pts[a])) <= 0.0 {
                        continue;
                    }
                    let (pa, pb, pc) = (proj[a], proj[b], proj[c]);
                    let area = (pb.0 - pa.0) * (pc.1 - pa.1) - (pb.1 - pa.1) * (pc.0 - pa.0);
                    if area.abs() < 1e-9 {
                        continue;
                    }
                    let x0 = pa.0.min(pb.0).min(pc.0).floor().max((col * cell) as f32) as usize;
                    let x1 = pa.0.max(pb.0).max(pc.0).ceil().min(((col + 1) * cell - 1) as f32) as usize;
                    let y0 = pa.1.min(pb.1).min(pc.1).floor().max((row * cell) as f32) as usize;
                    let y1 = pa.1.max(pb.1).max(pc.1).ceil().min(((row + 1) * cell - 1) as f32) as usize;
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                            let w0 = ((pb.0 - px) * (pc.1 - py) - (pb.1 - py) * (pc.0 - px)) / area;
                            let w1 = ((pc.0 - px) * (pa.1 - py) - (pc.1 - py) * (pa.0 - px)) / area;
                            let w2 = 1.0 - w0 - w1;
                            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                                continue;
                            }
                            let z = w0 * pa.2 + w1 * pb.2 + w2 * pc.2;
                            let i = y * w + x;
                            if z < zb[i] {
                                zb[i] = z;
                                img[i] = std::array::from_fn(|ch| (w0 * cols[a][ch] as f32 + w1 * cols[b][ch] as f32 + w2 * cols[c][ch] as f32) as u8);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut bytes = format!("P6\n{w} {h}\n255\n").into_bytes();
    bytes.extend(img.iter().flatten());
    std::fs::write(&out, bytes).expect("write the picture");
    let count: Vec<String> = kinds.iter().map(|k| format!("{}: {}", k.key(), model3d::model(*k).pieces.iter().map(|p| p.tri.len()).sum::<usize>())).collect();
    println!("triangles: {}", count.join(", "));
}
