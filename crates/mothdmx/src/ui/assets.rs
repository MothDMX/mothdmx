//! Loads pictures from the user's fixture library (fixture GIFs, gobo/colour bitmaps) at run time. Nothing is
//! copied into MothDMX.
//!
//! MothDMX's own artwork (assets/art/*.png) is compiled into the binary; see [`Art`].

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Pictures are drawn much smaller than they are: mipmaps shrink them smoothly instead of skipping pixels (which
/// looks jagged).
const SMOOTH: TextureOptions = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));

/// Pictures made for MothDMX (cut out and resized).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Art {
    AppIcon,
    /// the moth with its name under it (About)
    Logo,
    MovingHead,
    LedPar,
    HaveChart,
    FindOut,
    DmxConnect,
    DmxAddress,
    AiHelper,
    AiConnect,
    // quick picks in the Fixture control panel
    QuickOff,
    QuickFull,
    QuickStrobe,
    QuickUp,
    QuickCircle,
    QuickFog,
    QuickSound,
    QuickGobo,
    // the ribbon at the top (ribbon.rs), the rail and the menus
    RibbonLights,
    RibbonLive,
    RibbonShows,
    RibbonButtons,
    RibbonMoves,
    RibbonSuper,
    RibbonSelectAll,
    RibbonSelectNone,
    RibbonControl,
    RibbonStage,
    RibbonGroups,
    RibbonCue,
    RibbonGo,
    RibbonSubmaster,
    RibbonMaster,
    RibbonFavorite,
    RibbonFreeze,
    RibbonOutput,
    RibbonBlackout,
    RibbonOpen,
    RibbonSave,
    AddLights,
    MakeFixture,
    // the Auto DJ screen (autodj.rs)
    RibbonAutoDj,
    DjBig,
    DjListenAuto,
    DjListenComputer,
    DjListenMic,
    DjStyleParty,
    DjStyleClub,
    DjStyleChilled,
    DjStyleAuto,
    DjMusic,
    DjTalk,
    DjQuiet,
    DjDrop,
    DjRoleCeiling,
    DjRoleTable,
    DjRoleWall,
    DjRoleOut,
    // party themes (autodj.rs Theme card): one per built-in theme, made with the AI, my own
    ThemeHalloween,
    ThemeChristmas,
    ThemeWinter,
    ThemeSpring,
    ThemeSummer,
    ThemeAutumn,
    ThemeValentine,
    ThemeNewYear,
    ThemeEaster,
    ThemeBirthday,
    ThemeDisco,
    ThemeTropical,
    ThemeSpace,
    ThemeBonfire,
    ThemeAi,
    ThemeMine,
    // tool windows (windows.rs): DMX interfaces, locations, the fixture library, scene steps, remote control
    IfaceUsb,
    IfacePro,
    IfaceNetwork,
    IfaceVirtual,
    Location,
    FixtureLibrary,
    SceneSteps,
    Remote,
    // the control panel's sections and the cards' headers (icons.rs)
    IconLight,
    IconColour,
    IconEffects,
    IconMove,
    IconBeam,
    IconPrograms,
    IconFraming,
    IconChannels,
    // the 3D stage window's ribbon (stage.rs)
    StageAim,
    StagePlace,
    StageShape,
    StageObjects,
    StageBehind,
    StageAbove,
    StageSide,
    StageTurn,
    StageSwap,
    StagePutBack,
    StageUndoAim,
    StageRaise,
    StagePointUp,
    StagePointLevel,
    StagePointDown,
    StageOnSide,
    /// The 3D stage window's "Show on a big screen" tile: a TV showing a light show.
    BigScreen,
}

impl Art {
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Art::AppIcon => include_bytes!("../../assets/art/app-icon.png"),
            Art::Logo => include_bytes!("../../assets/art/logo.png"),
            Art::MovingHead => include_bytes!("../../assets/art/moving-head.png"),
            Art::LedPar => include_bytes!("../../assets/art/led-par.png"),
            Art::HaveChart => include_bytes!("../../assets/art/have-chart.png"),
            Art::FindOut => include_bytes!("../../assets/art/find-out.png"),
            Art::DmxConnect => include_bytes!("../../assets/art/dmx-connect.png"),
            Art::DmxAddress => include_bytes!("../../assets/art/dmx-address.png"),
            Art::AiHelper => include_bytes!("../../assets/art/ai-helper.png"),
            Art::AiConnect => include_bytes!("../../assets/art/ai-connect.png"),
            Art::QuickOff => include_bytes!("../../assets/art/quick-off.png"),
            Art::QuickFull => include_bytes!("../../assets/art/quick-full.png"),
            Art::QuickStrobe => include_bytes!("../../assets/art/quick-strobe.png"),
            Art::QuickUp => include_bytes!("../../assets/art/quick-up.png"),
            Art::QuickCircle => include_bytes!("../../assets/art/quick-circle.png"),
            Art::QuickFog => include_bytes!("../../assets/art/quick-fog.png"),
            Art::QuickSound => include_bytes!("../../assets/art/quick-sound.png"),
            Art::QuickGobo => include_bytes!("../../assets/art/quick-gobo.png"),
            Art::RibbonLights => include_bytes!("../../assets/art/ribbon-lights.png"),
            Art::RibbonLive => include_bytes!("../../assets/art/ribbon-live.png"),
            Art::RibbonShows => include_bytes!("../../assets/art/ribbon-shows.png"),
            Art::RibbonButtons => include_bytes!("../../assets/art/ribbon-buttons.png"),
            Art::RibbonMoves => include_bytes!("../../assets/art/ribbon-moves.png"),
            Art::RibbonSuper => include_bytes!("../../assets/art/ribbon-super.png"),
            Art::RibbonSelectAll => include_bytes!("../../assets/art/ribbon-select-all.png"),
            Art::RibbonSelectNone => include_bytes!("../../assets/art/ribbon-select-none.png"),
            Art::RibbonControl => include_bytes!("../../assets/art/ribbon-control.png"),
            Art::RibbonStage => include_bytes!("../../assets/art/ribbon-stage.png"),
            Art::RibbonGroups => include_bytes!("../../assets/art/ribbon-groups.png"),
            Art::RibbonCue => include_bytes!("../../assets/art/ribbon-cue.png"),
            Art::RibbonGo => include_bytes!("../../assets/art/ribbon-go.png"),
            Art::RibbonSubmaster => include_bytes!("../../assets/art/ribbon-submaster.png"),
            Art::RibbonMaster => include_bytes!("../../assets/art/ribbon-master.png"),
            Art::RibbonFavorite => include_bytes!("../../assets/art/ribbon-favorite.png"),
            Art::RibbonFreeze => include_bytes!("../../assets/art/ribbon-freeze.png"),
            Art::RibbonOutput => include_bytes!("../../assets/art/ribbon-output.png"),
            Art::RibbonBlackout => include_bytes!("../../assets/art/ribbon-blackout.png"),
            Art::RibbonOpen => include_bytes!("../../assets/art/ribbon-open.png"),
            Art::RibbonSave => include_bytes!("../../assets/art/ribbon-save.png"),
            Art::AddLights => include_bytes!("../../assets/art/add-lights.png"),
            Art::MakeFixture => include_bytes!("../../assets/art/make-fixture.png"),
            Art::RibbonAutoDj => include_bytes!("../../assets/art/ribbon-autodj.png"),
            Art::DjBig => include_bytes!("../../assets/art/dj-big.png"),
            Art::DjListenAuto => include_bytes!("../../assets/art/dj-listen-auto.png"),
            Art::DjListenComputer => include_bytes!("../../assets/art/dj-listen-computer.png"),
            Art::DjListenMic => include_bytes!("../../assets/art/dj-listen-mic.png"),
            Art::DjStyleParty => include_bytes!("../../assets/art/dj-style-party.png"),
            Art::DjStyleClub => include_bytes!("../../assets/art/dj-style-club.png"),
            Art::DjStyleChilled => include_bytes!("../../assets/art/dj-style-chilled.png"),
            Art::DjStyleAuto => include_bytes!("../../assets/art/dj-style-auto.png"),
            Art::DjMusic => include_bytes!("../../assets/art/dj-music.png"),
            Art::DjTalk => include_bytes!("../../assets/art/dj-talk.png"),
            Art::DjQuiet => include_bytes!("../../assets/art/dj-quiet.png"),
            Art::DjDrop => include_bytes!("../../assets/art/dj-drop.png"),
            Art::DjRoleCeiling => include_bytes!("../../assets/art/dj-role-ceiling.png"),
            Art::DjRoleTable => include_bytes!("../../assets/art/dj-role-table.png"),
            Art::DjRoleWall => include_bytes!("../../assets/art/dj-role-wall.png"),
            Art::DjRoleOut => include_bytes!("../../assets/art/dj-role-out.png"),
            Art::ThemeHalloween => include_bytes!("../../assets/art/theme-halloween.png"),
            Art::ThemeChristmas => include_bytes!("../../assets/art/theme-christmas.png"),
            Art::ThemeWinter => include_bytes!("../../assets/art/theme-winter.png"),
            Art::ThemeSpring => include_bytes!("../../assets/art/theme-spring.png"),
            Art::ThemeSummer => include_bytes!("../../assets/art/theme-summer.png"),
            Art::ThemeAutumn => include_bytes!("../../assets/art/theme-autumn.png"),
            Art::ThemeValentine => include_bytes!("../../assets/art/theme-valentine.png"),
            Art::ThemeNewYear => include_bytes!("../../assets/art/theme-newyear.png"),
            Art::ThemeEaster => include_bytes!("../../assets/art/theme-easter.png"),
            Art::ThemeBirthday => include_bytes!("../../assets/art/theme-birthday.png"),
            Art::ThemeDisco => include_bytes!("../../assets/art/theme-disco.png"),
            Art::ThemeTropical => include_bytes!("../../assets/art/theme-tropical.png"),
            Art::ThemeSpace => include_bytes!("../../assets/art/theme-space.png"),
            Art::ThemeBonfire => include_bytes!("../../assets/art/theme-bonfire.png"),
            Art::ThemeAi => include_bytes!("../../assets/art/theme-ai.png"),
            Art::ThemeMine => include_bytes!("../../assets/art/theme-mine.png"),
            Art::IfaceUsb => include_bytes!("../../assets/art/iface-usb.png"),
            Art::IfacePro => include_bytes!("../../assets/art/iface-pro.png"),
            Art::IfaceNetwork => include_bytes!("../../assets/art/iface-network.png"),
            Art::IfaceVirtual => include_bytes!("../../assets/art/iface-virtual.png"),
            Art::Location => include_bytes!("../../assets/art/location.png"),
            Art::FixtureLibrary => include_bytes!("../../assets/art/fixture-library.png"),
            Art::SceneSteps => include_bytes!("../../assets/art/scene-steps.png"),
            Art::Remote => include_bytes!("../../assets/art/remote.png"),
            Art::IconLight => include_bytes!("../../assets/art/icon-light.png"),
            Art::IconColour => include_bytes!("../../assets/art/icon-colour.png"),
            Art::IconEffects => include_bytes!("../../assets/art/icon-effects.png"),
            Art::IconMove => include_bytes!("../../assets/art/icon-move.png"),
            Art::IconBeam => include_bytes!("../../assets/art/icon-beam.png"),
            Art::IconPrograms => include_bytes!("../../assets/art/icon-programs.png"),
            Art::IconFraming => include_bytes!("../../assets/art/icon-framing.png"),
            Art::IconChannels => include_bytes!("../../assets/art/icon-channels.png"),
            Art::StageAim => include_bytes!("../../assets/art/stage-aim.png"),
            Art::StagePlace => include_bytes!("../../assets/art/stage-place.png"),
            Art::StageShape => include_bytes!("../../assets/art/stage-shape.png"),
            Art::StageObjects => include_bytes!("../../assets/art/stage-objects.png"),
            Art::StageBehind => include_bytes!("../../assets/art/stage-behind.png"),
            Art::StageAbove => include_bytes!("../../assets/art/stage-above.png"),
            Art::StageSide => include_bytes!("../../assets/art/stage-side.png"),
            Art::StageTurn => include_bytes!("../../assets/art/stage-turn.png"),
            Art::StageSwap => include_bytes!("../../assets/art/stage-swap.png"),
            Art::StagePutBack => include_bytes!("../../assets/art/stage-put-back.png"),
            Art::StageUndoAim => include_bytes!("../../assets/art/stage-undo-aim.png"),
            Art::StageRaise => include_bytes!("../../assets/art/stage-raise.png"),
            Art::StagePointUp => include_bytes!("../../assets/art/stage-point-up.png"),
            Art::StagePointLevel => include_bytes!("../../assets/art/stage-point-level.png"),
            Art::StagePointDown => include_bytes!("../../assets/art/stage-point-down.png"),
            Art::StageOnSide => include_bytes!("../../assets/art/stage-on-side.png"),
            Art::BigScreen => include_bytes!("../../assets/art/big-screen.png"),
        }
    }
}

pub struct Assets {
    root: PathBuf,
    /// Gobo pictures made with AI (`gobo_ai::FOLDER` in MothDMX's data folder).
    user_gobos: PathBuf,
    /// lower-case file name -> real path, per folder
    index: HashMap<String, HashMap<String, PathBuf>>,
    cache: HashMap<String, Option<TextureHandle>>,
    art: HashMap<Art, TextureHandle>,
    /// The points lasers draw for pattern pictures (`laser_points`).
    points: HashMap<String, Option<std::sync::Arc<Vec<[f32; 2]>>>>,
    /// The pictures were loaded grey for Show mode (`theme::night_filter` then tints them red).
    night: bool,
}

impl Assets {
    pub fn new(root: PathBuf) -> Self {
        Self { root, user_gobos: super::gobo_ai::dir(), index: HashMap::new(), cache: HashMap::new(), art: HashMap::new(), points: HashMap::new(), night: false }
    }

    pub(super) fn resolve(&mut self, folder: &str, file: &str) -> Option<PathBuf> {
        let file = file.trim();
        if file.is_empty() {
            return None;
        }
        let root = self.root.clone();
        // a picture in a sub-folder ("Filters\warm_pink_12.bmp"): follow it, ignoring case as Windows does
        let parts: Vec<&str> = file.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
        // a gobo picture made with AI ("My_Gobos\name.png") is in MothDMX's own folder
        if folder == "Gobos" && parts.len() == 2 && parts[0].eq_ignore_ascii_case(super::gobo_ai::FOLDER) {
            let p = self.user_gobos.join(parts[1]);
            return p.is_file().then_some(p);
        }
        if parts.len() > 1 {
            let mut p = root.join(folder);
            let mut found = true;
            for part in &parts {
                let direct = p.join(part);
                p = if direct.exists() {
                    direct
                } else {
                    match std::fs::read_dir(&p).ok().and_then(|rd| rd.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))) {
                        Some(e) => e.path(),
                        None => {
                            found = false;
                            break;
                        }
                    }
                };
            }
            if found && p.is_file() {
                return Some(p);
            }
        }
        let idx = self.index.entry(folder.to_string()).or_insert_with(|| {
            let mut m = HashMap::new();
            if let Ok(rd) = std::fs::read_dir(root.join(folder)) {
                for e in rd.flatten() {
                    m.insert(e.file_name().to_string_lossy().to_lowercase(), e.path());
                }
            }
            m
        });
        let name = Path::new(file).file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
        idx.get(&name).cloned()
    }

    /// A folder of the fixture library ("Gobos", "Colors").
    pub fn dir(&self, folder: &str) -> PathBuf {
        self.root.join(folder)
    }

    /// Show mode turned on or off: load every picture again (grey for Show mode).
    fn follow_night(&mut self) {
        let night = super::theme::is_night();
        if night != self.night {
            self.night = night;
            self.cache.clear();
            self.art.clear();
        }
    }

    /// Texture for `folder/file` (case-insensitive), cached. None when missing or undecodable.
    pub fn get(&mut self, ctx: &egui::Context, folder: &str, file: &str) -> Option<TextureHandle> {
        self.follow_night();
        let key = format!("{folder}/{}", file.to_lowercase());
        if let Some(t) = self.cache.get(&key) {
            return t.clone();
        }
        let tex = self.resolve(folder, file).and_then(|p| {
            let img = image::open(&p).ok()?.to_rgba8();
            let (w, h) = img.dimensions();
            let mut ci = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
            // library bitmaps use magenta or pure white corners as "transparent"; GIFs carry real alpha.
            let lower = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if lower == "bmp" {
                for px in ci.pixels.iter_mut() {
                    if px.r() == 255 && px.g() == 0 && px.b() == 255 {
                        *px = egui::Color32::TRANSPARENT;
                    }
                }
            }
            if self.night {
                grey(&mut ci);
            }
            Some(ctx.load_texture(key.clone(), ci, SMOOTH))
        });
        self.cache.insert(key, tex.clone());
        tex
    }
}

/// A picture in shades of grey (Show mode: its tint then turns it red like everything else).
fn grey(ci: &mut ColorImage) {
    for px in ci.pixels.iter_mut() {
        let [r, g, b, a] = px.to_srgba_unmultiplied();
        let l = (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32).round() as u8;
        *px = egui::Color32::from_rgba_unmultiplied(l, l, l, a);
    }
}

impl Assets {
    /// A gobo picture as the light it lets through, for projecting (`mask_image`), cached. None when missing or
    /// undecodable.
    pub fn gobo_mask(&mut self, ctx: &egui::Context, file: &str) -> Option<TextureHandle> {
        self.follow_night();
        let key = format!("mask:Gobos/{}", file.to_lowercase());
        if let Some(t) = self.cache.get(&key) {
            return t.clone();
        }
        let tex = self.resolve("Gobos", file).and_then(|p| {
            let img = image::open(&p).ok()?.to_rgba8();
            let bmp = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bmp"));
            Some(ctx.load_texture(key.clone(), mask_image(&img, bmp), SMOOTH))
        });
        self.cache.insert(key, tex.clone());
        tex
    }

    /// The points a laser draws for pattern picture `file` (`view3d::pattern_points` of its gobo mask), read once.
    pub fn laser_points(&mut self, file: &str) -> Option<std::sync::Arc<Vec<[f32; 2]>>> {
        let key = file.to_lowercase();
        if let Some(p) = self.points.get(&key) {
            return p.clone();
        }
        let pts = self.resolve("Gobos", file).and_then(|p| {
            let img = image::open(&p).ok()?.to_rgba8();
            let bmp = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bmp"));
            let m = mask_image(&img, bmp);
            let grey: Vec<u8> = m.pixels.iter().map(|p| p.a()).collect();
            let pts = mothdmx_core::view3d::pattern_points(&grey, m.size[0]);
            (!pts.is_empty()).then(|| std::sync::Arc::new(pts))
        });
        self.points.insert(key, pts.clone());
        pts
    }

    /// Built-in artwork, decoded once.
    pub fn art(&mut self, ctx: &egui::Context, a: Art) -> TextureHandle {
        self.follow_night();
        let night = self.night;
        self.art
            .entry(a)
            .or_insert_with(|| {
                let img = image::load_from_memory(a.bytes()).expect("built-in art is a valid PNG").to_rgba8();
                let (w, h) = img.dimensions();
                let mut ci = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
                if night {
                    grey(&mut ci);
                }
                ctx.load_texture(format!("art/{a:?}"), ci, SMOOTH)
            })
            .clone()
    }

    /// Fixture picture from the fixture library, else the built-in Moving Head / LED PAR art.
    pub fn fixture(&mut self, ctx: &egui::Context, image: &str, moving: bool) -> TextureHandle {
        match self.get(ctx, "Fixtures", image) {
            Some(t) => t,
            None => self.art(ctx, if moving { Art::MovingHead } else { Art::LedPar }),
        }
    }
}

/// Side of a projected gobo mask, in pixels.
const MASK: u32 = 64;

/// A gobo picture as the light it lets through: white, as opaque as the picture is bright, round. A picture drawn dark
/// on light is turned round. Library gobo icons draw the gobo's rim as a bright ring round a faint pattern: only
/// what is inside the ring is kept, and the pattern's contrast is stretched so its dark parts are shadow.
pub fn mask_image(img: &image::RgbaImage, bmp: bool) -> ColorImage {
    let (w, h) = img.dimensions();
    let light = image::GrayImage::from_fn(w, h, |x, y| {
        let [r, g, b, a] = img.get_pixel(x, y).0;
        let v = if bmp && (r, g, b) == (255, 0, 255) { 0.0 } else { (0.3 * r as f32 + 0.59 * g as f32 + 0.11 * b as f32) * a as f32 / 255.0 };
        image::Luma([v.round() as u8])
    });
    let mean = |vals: &mut dyn Iterator<Item = u8>| {
        let (n, sum) = vals.fold((0u32, 0u32), |(n, s), v| (n + 1, s + v as u32));
        sum as f32 / n.max(1) as f32 / 255.0
    };
    let edge = mean(&mut light.enumerate_pixels().filter(|(x, y, _)| *x == 0 || *y == 0 || *x + 1 == w || *y + 1 == h).map(|(_, _, p)| p.0[0]));
    let invert = edge > 0.5;
    let half = w.min(h) as f32 / 2.0;
    let ring = |x: u32, y: u32| ((x as f32 + 0.5 - w as f32 / 2.0).powi(2) + (y as f32 + 0.5 - h as f32 / 2.0).powi(2)).sqrt() / half;
    let band = |lo: f32, hi: f32| mean(&mut light.enumerate_pixels().filter(|(x, y, _)| (lo..hi).contains(&ring(*x, *y))).map(|(_, _, p)| p.0[0]));
    // the rim of library icons starts about two thirds of the way out
    let rim = !invert && band(0.72, 0.92) > 0.85 && band(0.72, 0.92) > band(0.0, 0.6) + 0.12;
    let side = (((w.min(h) as f32) * if rim { 0.64 } else { 1.0 }).round() as u32).max(1);
    let inner = image::imageops::crop_imm(&light, (w - side) / 2, (h - side) / 2, side, side).to_image();
    let m = image::imageops::resize(&inner, MASK, MASK, image::imageops::FilterType::Triangle);
    let c = MASK as f32 / 2.0;
    let r = |x: u32, y: u32| ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt() / c;
    let lum = |p: &image::Luma<u8>| if invert { 255 - p.0[0] } else { p.0[0] };
    let mut inside: Vec<u8> = m.enumerate_pixels().filter(|(x, y, _)| r(*x, *y) < 0.95).map(|(_, _, p)| lum(p)).collect();
    inside.sort_unstable();
    let q = |f: f32| inside.get(((inside.len().max(1) - 1) as f32 * f) as usize).copied().unwrap_or(0) as f32;
    let (lo, hi) = (q(0.1), q(0.85));
    let mut out = ColorImage::new([MASK as usize, MASK as usize], egui::Color32::TRANSPARENT);
    for (x, y, p) in m.enumerate_pixels() {
        let v = lum(p) as f32;
        // stretched, and the middle greys darker, so the pattern reads as light and shadow
        let v = if hi - lo > 38.0 { ((v - lo) / (hi - lo)).clamp(0.0, 1.0).powf(1.4) } else { v / 255.0 };
        let edge = ((1.0 - r(x, y)) * c).clamp(0.0, 1.0);
        out.pixels[(y * MASK + x) as usize] = egui::Color32::from_white_alpha((v * edge * 255.0).round() as u8);
    }
    out
}

/// Where a texture fitted (aspect preserved) into `rect` goes.
pub fn fit_rect(rect: egui::Rect, tex: &TextureHandle) -> egui::Rect {
    let [w, h] = tex.size();
    let (w, h) = (w as f32, h as f32);
    let scale = (rect.width() / w).min(rect.height() / h);
    egui::Rect::from_center_size(rect.center(), egui::vec2(w * scale, h * scale))
}

/// Paint a texture fitted (aspect preserved) into `rect`.
pub fn paint_fit(p: &egui::Painter, rect: egui::Rect, tex: &TextureHandle) {
    p.image(tex.id(), fit_rect(rect, tex), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Library gobo icons (a bright rim round a faint pattern) lose the rim and get their contrast; an AI picture
    /// (white shapes in a black disc) keeps its shapes; a picture drawn dark on light is turned round.
    #[test]
    fn gobo_pictures_become_light_masks() {
        let alpha = |m: &ColorImage, x: u32, y: u32| m.pixels[(y * MASK + x) as usize].a();
        let disc = |x: u32, y: u32, n: u32| ((x as f32 + 0.5 - n as f32 / 2.0).powi(2) + (y as f32 + 0.5 - n as f32 / 2.0).powi(2)).sqrt() / (n as f32 / 2.0);
        // 30 px icon: white rim, light grey inside with a darker left half
        let icon = image::RgbaImage::from_fn(30, 30, |x, y| {
            let r = disc(x, y, 30);
            let v = if r > 1.0 { 20 } else if r > 0.68 { 250 } else if x < 15 { 120 } else { 200 };
            image::Rgba([v, v, v, 255])
        });
        let m = mask_image(&icon, false);
        assert!(alpha(&m, 12, 32) < 40, "the darker half is shadow: {}", alpha(&m, 12, 32));
        assert!(alpha(&m, 52, 32) > 200, "the lighter half is light: {}", alpha(&m, 52, 32));
        assert_eq!(alpha(&m, 0, 0), 0, "round");
        // a white bar in a black disc (an AI picture): kept as it is
        let ai = image::RgbaImage::from_fn(256, 256, |x, y| {
            let v = if (100..156).contains(&x) && (40..216).contains(&y) { 255 } else { 0 };
            image::Rgba([v, v, v, if disc(x, y, 256) > 1.0 { 0 } else { 255 }])
        });
        let m = mask_image(&ai, false);
        assert!(alpha(&m, 32, 32) > 240 && alpha(&m, 10, 32) < 10);
        assert!(alpha(&m, 32, 4) < 10 && alpha(&m, 32, 12) > 200, "not cropped: the bar still reaches near the edge");
        // black shapes on white paper
        let paper = image::RgbaImage::from_fn(40, 40, |x, _| {
            let v = if (15..25).contains(&x) { 0 } else { 255 };
            image::Rgba([v, v, v, 255])
        });
        let m = mask_image(&paper, false);
        assert!(alpha(&m, 32, 32) > 200 && alpha(&m, 10, 32) < 30, "turned round: the black bar lets light through");
    }

    /// "My_Gobos\name.png" is a gobo picture made with AI, in MothDMX's own folder, not the library's.
    #[test]
    fn ai_gobo_pictures_are_found_in_mothdmxs_folder() {
        let d = std::env::temp_dir().join(format!("mothdmx-assets-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("Swoosh 1.png"), b"x").unwrap();
        let mut a = Assets::new(PathBuf::from("/nonexistent"));
        a.user_gobos = d.clone();
        assert_eq!(a.resolve("Gobos", "My_Gobos\\Swoosh 1.png"), Some(d.join("Swoosh 1.png")));
        assert_eq!(a.resolve("Gobos", "My_Gobos\\Missing.png"), None);
        assert_eq!(a.resolve("Colors", "My_Gobos\\Swoosh 1.png"), None, "only gobos");
        let _ = std::fs::remove_dir_all(&d);
    }
}

