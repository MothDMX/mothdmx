//! Gobo pictures for the web big screen (`mothdmx_web::set_gobo_pictures`): each gobo slot as a small grey PNG, light
//! where the beam goes through, made the same way as the masks the 3D stage projects (`assets::mask_image` for
//! pictures, `wheels::gobo_shapes` for drawn gobos), so the web shows the same patterns.

use super::assets::{mask_image, Assets};
use eframe::egui::{self, pos2, vec2, Color32, Rect};
use mothdmx_core::fixture::{GoboPic, WheelSlot};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// How big the pictures are (pixels a side).
const SIZE: u32 = 128;

/// Makes the pictures from the fixture library at `root` (the folder holding "Gobos").
pub fn pictures(root: PathBuf) -> mothdmx_web::GoboPictures {
    let assets = Mutex::new(Assets::new(root));
    Arc::new(move |slot: &WheelSlot| {
        let grey = match (slot.image.trim(), slot.gobo) {
            (file, _) if !file.is_empty() && safe_name(file) => {
                let path = assets.lock().ok()?.resolve("Gobos", file)?;
                let img = image::open(&path).ok()?.to_rgba8();
                let bmp = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bmp"));
                let m = mask_image(&img, bmp);
                let (w, h) = (m.size[0] as u32, m.size[1] as u32);
                image::GrayImage::from_raw(w, h, m.pixels.iter().map(|p| p.a()).collect())?
            }
            (_, Some(g)) => drawn(&g),
            _ => return None,
        };
        let mut png = Vec::new();
        grey.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
        Some(png)
    })
}

/// A picture name from a fixture: a name in the library's Gobos folder (or a sub-folder of it), never a way out of it.
fn safe_name(file: &str) -> bool {
    !file.contains(':') && !file.starts_with(['/', '\\']) && file.split(['/', '\\']).all(|p| p != "..")
}

/// A drawn gobo as a light mask: its shapes cut into triangles (as the 3D stage projects them) and filled, 4 × 4 samples
/// a pixel.
fn drawn(g: &GoboPic) -> image::GrayImage {
    const SS: u32 = 4;
    let n = SIZE * SS;
    let r = n as f32 / 2.0;
    let rect = Rect::from_center_size(pos2(r, r), vec2(2.0 * r, 2.0 * r));
    let (bg, fg) = if g.invert { (Color32::WHITE, Color32::from_black_alpha(210)) } else { (Color32::TRANSPARENT, Color32::WHITE) };
    let opts = egui::epaint::TessellationOptions { feathering: false, prerasterized_discs: false, ..Default::default() };
    let mut tess = egui::epaint::Tessellator::new(1.0, opts, [1, 1], Vec::new());
    let mut mesh = egui::Mesh::default();
    for s in super::wheels::gobo_shapes(rect, g, bg, fg) {
        tess.tessellate_shape(s, &mut mesh);
    }
    // light (0..1) at every sample, the shapes laid over each other in order (premultiplied colours)
    let mut buf = vec![0f32; (n * n) as usize];
    for tri in mesh.indices.chunks_exact(3) {
        let v = [0, 1, 2].map(|k| &mesh.vertices[tri[k] as usize]);
        let (light, alpha) = (v[0].color.r() as f32 / 255.0, v[0].color.a() as f32 / 255.0);
        if alpha <= 0.0 {
            continue;
        }
        let p = v.map(|q| q.pos);
        let edge = |a: egui::Pos2, b: egui::Pos2, c: egui::Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        let area = edge(p[0], p[1], p[2]);
        if area.abs() < 1e-6 {
            continue;
        }
        let (x0, x1) = (p.iter().map(|q| q.x).fold(f32::MAX, f32::min).max(0.0) as u32, p.iter().map(|q| q.x).fold(f32::MIN, f32::max).min(n as f32 - 1.0) as u32);
        let (y0, y1) = (p.iter().map(|q| q.y).fold(f32::MAX, f32::min).max(0.0) as u32, p.iter().map(|q| q.y).fold(f32::MIN, f32::max).min(n as f32 - 1.0) as u32);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let c = pos2(x as f32 + 0.5, y as f32 + 0.5);
                let (w0, w1, w2) = (edge(p[1], p[2], c), edge(p[2], p[0], c), edge(p[0], p[1], c));
                let inside = if area > 0.0 { w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 } else { w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0 };
                if inside {
                    let s = &mut buf[(y * n + x) as usize];
                    *s = light + *s * (1.0 - alpha);
                }
            }
        }
    }
    image::GrayImage::from_fn(SIZE, SIZE, |x, y| {
        let mut sum = 0.0;
        for j in 0..SS {
            for i in 0..SS {
                sum += buf[((y * SS + j) * n + x * SS + i) as usize];
            }
        }
        image::Luma([(sum / (SS * SS) as f32 * 255.0).round().clamp(0.0, 255.0) as u8])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::GoboShape;

    #[test]
    fn picture_names_stay_in_the_library() {
        assert!(safe_name("Generic\\dots.gif"));
        assert!(safe_name("My_Gobos/star.png"));
        assert!(!safe_name("..\\..\\Windows\\win.ini"));
        assert!(!safe_name("C:\\secret.png"));
        assert!(!safe_name("/etc/passwd"));
    }

    /// A drawn spot is light in the middle and dark at the corners; inverted, the other way round.
    #[test]
    fn drawn_gobos_become_masks() {
        let g = GoboPic { shape: GoboShape::Spot, count: 1, size: 50, turn: 0, invert: false };
        let m = drawn(&g);
        assert_eq!(m.dimensions(), (SIZE, SIZE));
        assert!(m.get_pixel(SIZE / 2, SIZE / 2).0[0] > 240);
        assert_eq!(m.get_pixel(1, 1).0[0], 0);
        assert!(m.get_pixel(SIZE / 2, SIZE / 8).0[0] < 10, "outside the spot");
        let inv = drawn(&GoboPic { invert: true, ..g });
        assert!(inv.get_pixel(SIZE / 2, SIZE / 8).0[0] > 240, "the disc round it is lit");
        assert!(inv.get_pixel(SIZE / 2, SIZE / 2).0[0] < 60, "the spot is in shadow");
    }
}

/// The built-in pictures for the web remote (`mothdmx_web::set_art`, served as /art/<name>.png), by their file names.
pub fn art() -> Vec<(&'static str, &'static [u8])> {
    use super::assets::Art;
    [
        ("app-icon", Art::AppIcon),
        ("logo", Art::Logo),
        ("moving-head", Art::MovingHead),
        ("led-par", Art::LedPar),
        ("have-chart", Art::HaveChart),
        ("find-out", Art::FindOut),
        ("dmx-connect", Art::DmxConnect),
        ("dmx-address", Art::DmxAddress),
        ("ai-helper", Art::AiHelper),
        ("ai-connect", Art::AiConnect),
        ("quick-off", Art::QuickOff),
        ("quick-full", Art::QuickFull),
        ("quick-strobe", Art::QuickStrobe),
        ("quick-up", Art::QuickUp),
        ("quick-circle", Art::QuickCircle),
        ("quick-fog", Art::QuickFog),
        ("quick-sound", Art::QuickSound),
        ("quick-gobo", Art::QuickGobo),
        ("ribbon-lights", Art::RibbonLights),
        ("ribbon-live", Art::RibbonLive),
        ("ribbon-shows", Art::RibbonShows),
        ("ribbon-buttons", Art::RibbonButtons),
        ("ribbon-moves", Art::RibbonMoves),
        ("ribbon-super", Art::RibbonSuper),
        ("ribbon-select-all", Art::RibbonSelectAll),
        ("ribbon-select-none", Art::RibbonSelectNone),
        ("ribbon-control", Art::RibbonControl),
        ("ribbon-stage", Art::RibbonStage),
        ("ribbon-groups", Art::RibbonGroups),
        ("ribbon-cue", Art::RibbonCue),
        ("ribbon-go", Art::RibbonGo),
        ("ribbon-submaster", Art::RibbonSubmaster),
        ("ribbon-master", Art::RibbonMaster),
        ("ribbon-favorite", Art::RibbonFavorite),
        ("ribbon-freeze", Art::RibbonFreeze),
        ("ribbon-output", Art::RibbonOutput),
        ("ribbon-blackout", Art::RibbonBlackout),
        ("ribbon-open", Art::RibbonOpen),
        ("ribbon-save", Art::RibbonSave),
        ("add-lights", Art::AddLights),
        ("make-fixture", Art::MakeFixture),
        ("ribbon-autodj", Art::RibbonAutoDj),
        ("dj-big", Art::DjBig),
        ("dj-listen-auto", Art::DjListenAuto),
        ("dj-listen-computer", Art::DjListenComputer),
        ("dj-listen-mic", Art::DjListenMic),
        ("dj-style-party", Art::DjStyleParty),
        ("dj-style-club", Art::DjStyleClub),
        ("dj-style-chilled", Art::DjStyleChilled),
        ("dj-style-auto", Art::DjStyleAuto),
        ("dj-music", Art::DjMusic),
        ("dj-talk", Art::DjTalk),
        ("dj-quiet", Art::DjQuiet),
        ("dj-drop", Art::DjDrop),
        ("dj-role-ceiling", Art::DjRoleCeiling),
        ("dj-role-table", Art::DjRoleTable),
        ("dj-role-wall", Art::DjRoleWall),
        ("dj-role-out", Art::DjRoleOut),
        ("theme-halloween", Art::ThemeHalloween),
        ("theme-christmas", Art::ThemeChristmas),
        ("theme-winter", Art::ThemeWinter),
        ("theme-spring", Art::ThemeSpring),
        ("theme-summer", Art::ThemeSummer),
        ("theme-autumn", Art::ThemeAutumn),
        ("theme-valentine", Art::ThemeValentine),
        ("theme-newyear", Art::ThemeNewYear),
        ("theme-easter", Art::ThemeEaster),
        ("theme-birthday", Art::ThemeBirthday),
        ("theme-disco", Art::ThemeDisco),
        ("theme-tropical", Art::ThemeTropical),
        ("theme-space", Art::ThemeSpace),
        ("theme-bonfire", Art::ThemeBonfire),
        ("theme-ai", Art::ThemeAi),
        ("theme-mine", Art::ThemeMine),
        ("iface-usb", Art::IfaceUsb),
        ("iface-pro", Art::IfacePro),
        ("iface-network", Art::IfaceNetwork),
        ("iface-virtual", Art::IfaceVirtual),
        ("location", Art::Location),
        ("fixture-library", Art::FixtureLibrary),
        ("scene-steps", Art::SceneSteps),
        ("remote", Art::Remote),
        ("icon-light", Art::IconLight),
        ("icon-colour", Art::IconColour),
        ("icon-effects", Art::IconEffects),
        ("icon-move", Art::IconMove),
        ("icon-beam", Art::IconBeam),
        ("icon-programs", Art::IconPrograms),
        ("icon-framing", Art::IconFraming),
        ("icon-channels", Art::IconChannels),
        ("stage-aim", Art::StageAim),
        ("stage-place", Art::StagePlace),
        ("stage-shape", Art::StageShape),
        ("stage-objects", Art::StageObjects),
        ("stage-behind", Art::StageBehind),
        ("stage-above", Art::StageAbove),
        ("stage-side", Art::StageSide),
        ("stage-turn", Art::StageTurn),
        ("stage-swap", Art::StageSwap),
        ("stage-put-back", Art::StagePutBack),
        ("stage-undo-aim", Art::StageUndoAim),
        ("stage-raise", Art::StageRaise),
        ("stage-point-up", Art::StagePointUp),
        ("stage-point-level", Art::StagePointLevel),
        ("stage-point-down", Art::StagePointDown),
        ("stage-on-side", Art::StageOnSide),
        ("big-screen", Art::BigScreen),
    ]
    .into_iter()
    .map(|(n, a)| (n, a.bytes()))
    .collect()
}

/// A fixture's own picture from the fixture library at `root` (the folder holding "Fixtures"), as a PNG at most 128
/// pixels across, for the web remote's light cards (`mothdmx_web::set_fixture_pictures`).
pub fn fixture_pictures(root: PathBuf) -> mothdmx_web::FixturePictures {
    let assets = Mutex::new(Assets::new(root));
    Arc::new(move |file: &str| {
        if file.trim().is_empty() || !safe_name(file) {
            return None;
        }
        let path = assets.lock().ok()?.resolve("Fixtures", file)?;
        let img = image::open(&path).ok()?.thumbnail(128, 128);
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
        Some(png)
    })
}
