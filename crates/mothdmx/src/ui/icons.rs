//! Small pictures for the control panel's section chips, card headers and menus (`Icon`, drawn from the built-in
//! art in `assets/art`), and a few plain glyphs (cross, arrow, chevron).

use super::assets::{self, Art, Assets};
use eframe::egui::{self, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, TextureHandle};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Lamp,
    Gobo,
    Color,
    PanTilt,
    Beam,
    Special,
    Framing,
    Sliders,
    Groups,
    CreateSeq,
    Sound,
    Dmx400,
    Master,
    /// LED PAR can (fixture fallback picture).
    Par,
}

impl Icon {
    const ALL: [Icon; 14] = [
        Icon::Lamp,
        Icon::Gobo,
        Icon::Color,
        Icon::PanTilt,
        Icon::Beam,
        Icon::Special,
        Icon::Framing,
        Icon::Sliders,
        Icon::Groups,
        Icon::CreateSeq,
        Icon::Sound,
        Icon::Dmx400,
        Icon::Master,
        Icon::Par,
    ];

    fn art(self) -> Art {
        match self {
            Icon::Lamp => Art::IconLight,
            Icon::Gobo => Art::QuickGobo,
            Icon::Color => Art::IconColour,
            Icon::PanTilt => Art::IconMove,
            Icon::Beam => Art::IconBeam,
            Icon::Special => Art::IconPrograms,
            Icon::Framing => Art::IconFraming,
            Icon::Sliders => Art::IconChannels,
            Icon::Groups => Art::RibbonGroups,
            Icon::CreateSeq => Art::SceneSteps,
            Icon::Sound => Art::QuickSound,
            Icon::Dmx400 => Art::IconEffects,
            Icon::Master => Art::RibbonMaster,
            Icon::Par => Art::LedPar,
        }
    }
}

/// Picture for a fixture without an image: a head when it pans, otherwise a PAR can.
pub fn fallback(def: &mothdmx_core::fixture::FixtureDef) -> Icon {
    if def.find(mothdmx_core::fixture::ChannelRole::Pan).is_some() {
        Icon::PanTilt
    } else {
        Icon::Par
    }
}

type Pictures = Arc<HashMap<Icon, TextureHandle>>;

fn key() -> egui::Id {
    egui::Id::new("icon pictures")
}

/// Make the icons' pictures available to `draw` (once a frame, before anything is drawn: `Assets` loads them again
/// in Show mode).
pub fn publish(ctx: &egui::Context, assets: &mut Assets) {
    let pics: HashMap<Icon, TextureHandle> = Icon::ALL.iter().map(|&i| (i, assets.art(ctx, i.art()))).collect();
    ctx.data_mut(|d| d.insert_temp::<Pictures>(key(), Arc::new(pics)));
}

/// Draw `icon` in `r`, faded when it isn't `enabled`.
pub fn draw(p: &Painter, r: Rect, icon: Icon, enabled: bool) {
    let Some(tex) = p.ctx().data(|d| d.get_temp::<Pictures>(key())).and_then(|m| m.get(&icon).cloned()) else { return };
    let fit = assets::fit_rect(r, &tex);
    let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(90) };
    p.image(tex.id(), fit, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), tint);
}

// ---- small glyphs used inside windows -------------------------------------

pub fn cross(p: &Painter, r: Rect, w: f32, col: Color32) {
    let ctr = r.center();
    let d = r.height().min(r.width()) * 0.28;
    p.line_segment([ctr + vec2(-d, -d), ctr + vec2(d, d)], Stroke::new(w, col));
    p.line_segment([ctr + vec2(-d, d), ctr + vec2(d, -d)], Stroke::new(w, col));
}

#[derive(Clone, Copy)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// A fat blue arrow.
pub fn arrow(p: &Painter, r: Rect, dir: Dir, col: Color32) {
    let ctr = r.center();
    let s = r.width().min(r.height()) * 0.38;
    let rot = |x: f32, y: f32| -> Pos2 {
        let v = match dir {
            Dir::Up => vec2(x, y),
            Dir::Down => vec2(-x, -y),
            Dir::Right => vec2(-y, x),
            Dir::Left => vec2(y, -x),
        };
        ctr + v * s
    };
    p.add(Shape::convex_polygon(vec![rot(0.0, -1.0), rot(0.95, 0.05), rot(-0.95, 0.05)], col, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![rot(-0.38, 0.0), rot(0.38, 0.0), rot(0.38, 0.95), rot(-0.38, 0.95)], col, Stroke::NONE));
}

/// Chevron used on the rails (^, v, >).
pub fn chevron(p: &Painter, r: Rect, dir: Dir, w: f32, col: Color32) {
    let ctr = r.center();
    let s = r.width().min(r.height()) * 0.4;
    let pts: [Pos2; 3] = match dir {
        Dir::Up => [ctr + vec2(-s, s * 0.5), ctr + vec2(0.0, -s * 0.5), ctr + vec2(s, s * 0.5)],
        Dir::Down => [ctr + vec2(-s, -s * 0.5), ctr + vec2(0.0, s * 0.5), ctr + vec2(s, -s * 0.5)],
        Dir::Right => [ctr + vec2(-s * 0.5, -s), ctr + vec2(s * 0.5, 0.0), ctr + vec2(-s * 0.5, s)],
        Dir::Left => [ctr + vec2(s * 0.5, -s), ctr + vec2(-s * 0.5, 0.0), ctr + vec2(s * 0.5, s)],
    };
    p.line_segment([pts[0], pts[1]], Stroke::new(w, col));
    p.line_segment([pts[1], pts[2]], Stroke::new(w, col));
}

