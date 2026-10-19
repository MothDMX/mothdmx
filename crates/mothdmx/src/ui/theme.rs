//! MothDMX's look: colours (light, dark, show mode) and fonts (Windows' Segoe UI when available).

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, TextStyle};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

/// Tool-window title bars; the app's accent blue (the same in both themes).
pub const TITLE: Color32 = Color32::from_rgb(0x24, 0xA0, 0xCD);
/// Pressed / active buttons and value-bar fills.
pub const TEAL: Color32 = Color32::from_rgb(0x1D, 0x74, 0x93);
pub const RED: Color32 = Color32::from_rgb(0xD0, 0x1C, 0x1C);
pub const YELLOW: Color32 = Color32::from_rgb(0xFF, 0xD2, 0x00);
/// Near-black text on a fill that stays light in both themes (a yellow badge, a colour swatch, `modern::text_on`).
/// Normal text is [`ink`].
pub const DARK_TEXT: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x1E);

// ------------------------------------------------------------- light / dark / automatic / show mode

/// How the app looks, picked with the button left of Minimise (`titlebar.rs`). Kept per computer in `mothdmx.json`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Light,
    Dark,
    /// Light or dark as Windows is set (Settings → Personalisation → Colours), following it when it changes.
    Auto,
    /// For a dark room: the dark theme seen through a red filter, dimmed, so the screen doesn't glare (`night_filter`).
    Show,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Light, Mode::Dark, Mode::Auto, Mode::Show];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Light => "Light",
            Mode::Dark => "Dark",
            Mode::Auto => "Automatic",
            Mode::Show => "Show mode",
        }
    }

    /// One line under the name in the menu.
    pub fn note(self) -> &'static str {
        match self {
            Mode::Light => "Bright, for daytime",
            Mode::Dark => "Easy on the eyes",
            Mode::Auto => "Light or dark like Windows",
            Mode::Show => "Dim red on black, for a dark room",
        }
    }

    fn code(self) -> u8 {
        self as u8
    }

    fn from_code(c: u8) -> Mode {
        Mode::ALL.get(c as usize).copied().unwrap_or_default()
    }
}

static MODE: AtomicU8 = AtomicU8::new(0);
static DARK: AtomicBool = AtomicBool::new(false);
static NIGHT: AtomicBool = AtomicBool::new(false);

/// The dark colours are in use (Dark, Show mode, or Automatic while Windows is dark).
pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// Show mode: everything goes through the red filter at the end of the frame.
pub fn is_night() -> bool {
    NIGHT.load(Ordering::Relaxed)
}

pub fn mode() -> Mode {
    Mode::from_code(MODE.load(Ordering::Relaxed))
}

/// Windows is set to dark (as far as the window system tells; unknown counts as light).
fn system_dark(ctx: &egui::Context) -> bool {
    ctx.system_theme() == Some(egui::Theme::Dark)
}

/// Switch the look: every colour follows from the next frame, egui's own visuals now.
pub fn set_mode(ctx: &egui::Context, m: Mode) {
    MODE.store(m.code(), Ordering::Relaxed);
    let dark = match m {
        Mode::Light => false,
        Mode::Dark | Mode::Show => true,
        Mode::Auto => system_dark(ctx),
    };
    DARK.store(dark, Ordering::Relaxed);
    NIGHT.store(m == Mode::Show, Ordering::Relaxed);
    apply_style(ctx);
    ctx.request_repaint();
}

/// Automatic: follow Windows when it switches between light and dark. Call it every frame.
pub fn follow_system(ctx: &egui::Context) {
    if mode() == Mode::Auto && system_dark(ctx) != is_dark() {
        set_mode(ctx, Mode::Auto);
    }
}

/// A colour seen through Show mode's red filter: its brightness becomes a dim red (pictures are turned grey when they
/// load, `assets.rs`, so their tint does the same to them). Alpha is kept.
pub fn night(c: Color32) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 0 {
        return c;
    }
    let l = (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0;
    Color32::from_rgba_unmultiplied((NIGHT_RED * l).round() as u8, (18.0 * l * l).round() as u8, 0, a)
}

/// How bright white is in Show mode.
const NIGHT_RED: f32 = 205.0;

/// Show mode: put everything painted this frame (every window, menu and tooltip) through [`night`]. Call it last in
/// the frame.
pub fn night_filter(ctx: &egui::Context) {
    if !is_night() {
        return;
    }
    let order: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
    #[allow(deprecated)]
    let to_global: egui::ahash::HashMap<egui::LayerId, egui::emath::TSTransform> =
        order.iter().filter_map(|l| ctx.layer_transform_to_global(*l).map(|t| (*l, t))).collect();
    ctx.graphics_mut(|g| {
        // everything in painting order, back to front, into one layer
        let mut all = g.drain(&order, &to_global);
        for cs in &mut all {
            recolour(&mut cs.shape);
        }
        let list = g.entry(egui::LayerId::new(egui::Order::Background, egui::Id::new("night_filter")));
        for cs in all {
            list.add(cs.clip_rect, cs.shape);
        }
    });
}

fn recolour(shape: &mut egui::Shape) {
    use egui::epaint::{ColorMode, PathStroke};
    use egui::Shape;
    let path = |s: &mut PathStroke| {
        if let ColorMode::Solid(c) = s.color {
            s.color = ColorMode::Solid(night(c));
        }
    };
    match shape {
        Shape::Noop | Shape::Callback(_) => {}
        Shape::Vec(v) => v.iter_mut().for_each(recolour),
        Shape::Circle(c) => {
            c.fill = night(c.fill);
            c.stroke.color = night(c.stroke.color);
        }
        Shape::Ellipse(e) => {
            e.fill = night(e.fill);
            e.stroke.color = night(e.stroke.color);
        }
        Shape::LineSegment { stroke, .. } => stroke.color = night(stroke.color),
        Shape::Path(p) => {
            p.fill = night(p.fill);
            path(&mut p.stroke);
        }
        Shape::Rect(r) => {
            r.fill = night(r.fill);
            r.stroke.color = night(r.stroke.color);
        }
        Shape::Text(t) => {
            t.fallback_color = night(t.fallback_color);
            t.underline.color = night(t.underline.color);
            match t.override_text_color {
                Some(c) => t.override_text_color = Some(night(c)),
                None => {
                    let mut g = (*t.galley).clone();
                    for row in &mut g.rows {
                        for v in &mut row.visuals.mesh.vertices {
                            if v.color != Color32::PLACEHOLDER {
                                v.color = night(v.color);
                            }
                        }
                    }
                    t.galley = Arc::new(g);
                }
            }
        }
        Shape::Mesh(m) => {
            for v in &mut Arc::make_mut(m).vertices {
                v.color = night(v.color);
            }
        }
        Shape::QuadraticBezier(q) => {
            q.fill = night(q.fill);
            path(&mut q.stroke);
        }
        Shape::CubicBezier(c) => {
            c.fill = night(c.fill);
            path(&mut c.stroke);
        }
    }
}

/// Colours of the app's own surfaces, text and lines: `name() -> (light, dark)`. Use these, not hard-coded greys.
macro_rules! tokens {
    ($( $(#[$m:meta])* $name:ident = $light:expr, $dark:expr; )*) => {
        $( $(#[$m])* pub fn $name() -> Color32 { if is_dark() { $dark } else { $light } } )*
        /// Every token's light colour and its dark one (`themed` maps them exactly).
        const TOKENS: &[(Color32, Color32)] = &[$( ($light, $dark), )*];
    };
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

tokens! {
    /// Windows, cards, menus, text boxes, the ribbon: the white of the light theme.
    bg = rgb(0xFF, 0xFF, 0xFF), rgb(0x27, 0x2A, 0x30);
    /// Normal text.
    ink = rgb(0x1E, 0x1E, 0x1E), rgb(0xE6, 0xE8, 0xEB);
    /// Behind the cards: the menu row, round the ribbon, the rail, the modern screens.
    page = rgb(0xEE, 0xF1, 0xF5), rgb(0x1B, 0x1D, 0x21);
    /// Secondary text.
    muted = rgb(0x5C, 0x67, 0x75), rgb(0xA3, 0xAC, 0xB8);
    /// Text of things that are not available.
    faint = rgb(0xA6, 0xAE, 0xB8), rgb(0x6C, 0x74, 0x80);
    /// Card outlines.
    card_border = rgb(0xDA, 0xDF, 0xE6), rgb(0x38, 0x3C, 0x44);
    /// Cards of sections the selection can't use.
    off_card = rgb(0xF5, 0xF6, 0xF8), rgb(0x21, 0x23, 0x28);
    /// Pill outlines.
    pill_border = rgb(0xC9, 0xD1, 0xDA), rgb(0x47, 0x4C, 0x55);
    /// Fader tracks (and their off look).
    track = rgb(0xE2, 0xE7, 0xEC), rgb(0x3A, 0x3F, 0x47);
    track_off = rgb(0xF0, 0xF2, 0xF4), rgb(0x2D, 0x30, 0x36);
    /// Pale accent for hovered and "on" backgrounds.
    accent_soft = rgb(0xE0, 0xF2, 0xFA), rgb(0x1E, 0x3B, 0x4A);
    /// Pressed rows (a little stronger than `accent_soft`).
    accent_press = rgb(0xCF, 0xEA, 0xF6), rgb(0x24, 0x4A, 0x5D);
    /// Accent for outlines, ticks and accent text on a surface (lighter in the dark theme so it reads).
    accent_dark = rgb(0x13, 0x7C, 0xA8), rgb(0x5B, 0xC4, 0xEC);
    /// Plain buttons: outlines.
    border = rgb(0xAD, 0xAD, 0xAD), rgb(0x55, 0x5A, 0x63);
    /// Plain buttons: hovered.
    btn_hover = rgb(0xE5, 0xF1, 0xFB), rgb(0x32, 0x3A, 0x44);
    /// Selected row in a list.
    row_sel = rgb(0xD7, 0xED, 0xF5), rgb(0x1F, 0x42, 0x52);
    /// Floating windows: title bar, its bottom line, the outline, icons in the bar.
    bar = rgb(0xF4, 0xF6, 0xF9), rgb(0x2E, 0x31, 0x38);
    bar_line = rgb(0xE3, 0xE7, 0xEC), rgb(0x3A, 0x3E, 0x46);
    outline = rgb(0xC6, 0xCD, 0xD5), rgb(0x45, 0x4A, 0x52);
    bar_icon = rgb(0x5C, 0x67, 0x75), rgb(0xA3, 0xAC, 0xB8);
    /// Hovered title-bar button (lock, minimise, maximise).
    bar_hover = rgb(0xE6, 0xEA, 0xEF), rgb(0x3A, 0x3E, 0x46);
    /// Text boxes and other sunken fields.
    field = rgb(0xFF, 0xFF, 0xFF), rgb(0x1F, 0x21, 0x26);
}

/// A colour of the light design as it shows in the current theme: unchanged in the light theme; in the dark theme
/// light surfaces turn dark, dark text and lines turn light, and the hue stays (a pale blue tint becomes a deep
/// blue one, red text a lighter red). The tokens above map exactly to their dark colours.
///
/// Use it for the app's own hard-coded greys and tints. Never for colours that mean something: a light's colour, a
/// colour wheel slot, a picture's tint, white text on an accent fill.
pub fn themed(c: Color32) -> Color32 {
    if !is_dark() {
        return c;
    }
    to_dark(c)
}

/// The dark-theme colour of a light-theme colour (see [`themed`]).
pub fn to_dark(c: Color32) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 0 {
        return c;
    }
    if let Some((_, d)) = TOKENS.iter().find(|(l, _)| l.r() == r && l.g() == g && l.b() == b) {
        return Color32::from_rgba_unmultiplied(d.r(), d.g(), d.b(), a);
    }
    let (h, s, l) = hsl(r, g, b);
    // lightness flipped and squeezed: white -> a dark surface, near-black -> soft white, the middle stays
    const MAP: [(f32, f32); 9] = [(0.0, 0.93), (0.15, 0.88), (0.3, 0.76), (0.45, 0.62), (0.6, 0.47), (0.75, 0.34), (0.85, 0.26), (0.93, 0.2), (1.0, 0.16)];
    let mut l2 = MAP[MAP.len() - 1].1;
    for w in MAP.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if l <= x1 {
            l2 = y0 + (y1 - y0) * ((l - x0) / (x1 - x0)).clamp(0.0, 1.0);
            break;
        }
    }
    // pale tints would turn into loud dark colours at the same saturation
    let s2 = if l > 0.85 { s * 0.45 } else if l > 0.7 { s * 0.7 } else { s };
    let (r, g, b) = from_hsl(h, s2, l2);
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    (h, s.min(1.0), l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let u = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (u(r), u(g), u(b))
}

fn windows_font(name: &str) -> Option<Vec<u8>> {
    for dir in ["C:\\Windows\\Fonts", "/mnt/c/Windows/Fonts"] {
        if let Ok(b) = std::fs::read(std::path::Path::new(dir).join(name)) {
            return Some(b);
        }
    }
    None
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (key, file) in [("segoe", "segoeui.ttf"), ("segoe-bold", "segoeuib.ttf")] {
        if let Some(bytes) = windows_font(file) {
            fonts.font_data.insert(key.into(), Arc::new(FontData::from_owned(bytes)));
        }
    }
    if fonts.font_data.contains_key("segoe") {
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "segoe".into());
    }
    if fonts.font_data.contains_key("segoe-bold") {
        // Segoe UI Bold, then the normal fallbacks (symbols like ▶ ■ come from egui's built-in fonts)
        let mut bold = vec!["segoe-bold".to_string()];
        bold.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
        fonts.families.insert(FontFamily::Name("bold".into()), bold);
    } else {
        let p = fonts.families[&FontFamily::Proportional].clone();
        fonts.families.insert(FontFamily::Name("bold".into()), p);
    }
    ctx.set_fonts(fonts);
    apply_style(ctx);
}

/// egui's own look (buttons, text boxes, menus, windows, tooltips) for the current theme. Both of egui's theme
/// slots get it, so the system switching light / dark never changes the app; only `set_dark` does.
pub fn apply_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let dark = is_dark();
    style.visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(10.0)),
        (TextStyle::Body, FontId::proportional(12.0)),
        (TextStyle::Button, FontId::proportional(12.0)),
        (TextStyle::Heading, FontId::proportional(16.0)),
        (TextStyle::Monospace, FontId::monospace(11.0)),
    ]
    .into();
    let v = &mut style.visuals;
    // floating windows and questions: the same frame as the tool windows (widgets::window_frame)
    let frame = super::widgets::window_frame();
    v.window_corner_radius = frame.corner_radius;
    v.window_shadow = frame.shadow;
    v.window_stroke = frame.stroke;
    v.window_fill = frame.fill;
    // menus, right-click menus and tooltips: rounded, with a soft shadow (ribbon::menu_style does the rows)
    v.menu_corner_radius = 8.into();
    v.popup_shadow = egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(if dark { 110 } else { 36 }) };
    v.panel_fill = bg();
    v.extreme_bg_color = field();
    v.faint_bg_color = themed(Color32::from_rgb(0xF6, 0xF7, 0xF9));
    v.code_bg_color = themed(Color32::from_rgb(0xF0, 0xF2, 0xF4));
    v.selection.bg_fill = Color32::from_rgb(0x00, 0x78, 0xD7);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = accent_dark();
    v.override_text_color = Some(ink());
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] {
        w.corner_radius = 2.into();
    }
    v.widgets.noninteractive.bg_fill = bg();
    v.widgets.noninteractive.weak_bg_fill = bg();
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, card_border());
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, ink());
    v.widgets.inactive.weak_bg_fill = bg();
    v.widgets.inactive.bg_fill = bg();
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, border());
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, ink());
    v.widgets.hovered.weak_bg_fill = btn_hover();
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0x78, 0xD7));
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.5_f32, ink());
    if dark {
        v.widgets.hovered.bg_fill = btn_hover();
        v.widgets.active.weak_bg_fill = accent_press();
        v.widgets.active.bg_fill = accent_press();
        v.widgets.active.fg_stroke = egui::Stroke::new(2.0_f32, ink());
        v.widgets.open.weak_bg_fill = accent_soft();
        v.widgets.open.bg_fill = accent_soft();
        v.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, ink());
        v.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, border());
    }
    style.spacing.item_spacing = egui::vec2(4.0, 3.0);
    style.spacing.menu_margin = egui::Margin::same(5);
    style.spacing.menu_width = 210.0;
    style.spacing.button_padding = egui::vec2(6.0, 2.0);
    let style = Arc::new(style);
    ctx.set_style_of(egui::Theme::Light, style.clone());
    ctx.set_style_of(egui::Theme::Dark, style);
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_colours_flip_lightness_and_keep_hue() {
        // tokens map exactly
        assert_eq!(to_dark(Color32::WHITE), rgb(0x27, 0x2A, 0x30));
        assert_eq!(to_dark(DARK_TEXT), rgb(0xE6, 0xE8, 0xEB));
        // greys turn round: light surfaces dark, dark text light
        let pale = to_dark(Color32::from_gray(235));
        assert!(pale.r() < 70, "{pale:?}");
        let text = to_dark(Color32::from_gray(90));
        assert!(text.r() > 150, "{text:?}");
        // a pale blue tint stays blue, now dark
        let tint = to_dark(rgb(0xE4, 0xF5, 0xFB));
        assert!(tint.b() > tint.r() && tint.b() < 110, "{tint:?}");
        // alpha is kept
        assert_eq!(to_dark(Color32::from_rgba_unmultiplied(255, 255, 255, 80)).a(), 80);
        assert_eq!(to_dark(Color32::TRANSPARENT), Color32::TRANSPARENT);
    }

    #[test]
    fn show_mode_turns_brightness_into_dim_red() {
        let w = night(Color32::WHITE);
        assert!(w.r() > 180 && w.g() < 25 && w.b() == 0, "{w:?}");
        let k = night(Color32::BLACK);
        assert_eq!((k.r(), k.g(), k.b()), (0, 0, 0));
        // a blue accent stays visible, as a darker red than white text
        let accent = night(TITLE);
        assert!(accent.r() > 60 && accent.r() < w.r(), "{accent:?}");
        assert_eq!(night(Color32::from_rgba_unmultiplied(255, 255, 255, 100)).a(), 100);
    }
}
