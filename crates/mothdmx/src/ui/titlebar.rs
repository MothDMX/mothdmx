//! The window draws its own title bar (like Windows 11 apps): the menu row is the title bar, with the look button (a sun,
//! moon, half disc or red moon for light, dark, automatic and show mode) next to Minimise, Maximise and Close on the
//! right; it opens a small menu of the four (`theme_choices`, also in Window → Light, dark or show mode). Dragging the
//! empty part of the row moves the window (Windows still snaps it), double-clicking it maximises, and the window's
//! edges resize it while it isn't maximised (`edges`).

use super::theme::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui};

/// Windows' caption buttons are 46 px wide.
const BUTTON_W: f32 = 46.0;
const CLOSE_HOVER: Color32 = Color32::from_rgb(0xC4, 0x2B, 0x1C);
const SUN: Color32 = Color32::from_rgb(0xF5, 0xB0, 0x0C);
const SHOW_RED: Color32 = Color32::from_rgb(0xE0, 0x3A, 0x2F);
/// How far in from the window's edge a drag resizes it.
const EDGE: f32 = 5.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Caption {
    Theme,
    Minimise,
    Maximise,
    Close,
}

fn maximised(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false))
}

/// Close, Maximise / Restore, Minimise and the look button, right to left (call it in a right-to-left layout).
/// Returns the look picked in the look button's menu.
pub fn buttons(ui: &mut Ui) -> Option<Mode> {
    let h = ui.available_height();
    let ctx = ui.ctx().clone();
    let max = maximised(&ctx);
    let menu_id = Id::new("theme_menu");
    let menu_open = ctx.memory(|m| m.is_popup_open(menu_id));
    let mut picked = None;
    for which in [Caption::Close, Caption::Maximise, Caption::Minimise, Caption::Theme] {
        let (r, resp) = ui.allocate_exact_size(vec2(BUTTON_W, h), Sense::click());
        let tip = match which {
            Caption::Theme => "Light, dark or show mode",
            Caption::Minimise => "Minimise",
            Caption::Maximise if max => "Restore down",
            Caption::Maximise => "Maximise",
            Caption::Close => "Close",
        };
        let resp = if which == Caption::Theme && menu_open { resp } else { resp.on_hover_text(tip) };
        let p = ui.painter();
        let down = resp.is_pointer_button_down_on();
        let fill = match which {
            Caption::Close if down => Color32::from_rgb(0x94, 0x1E, 0x13),
            Caption::Close if resp.hovered() => CLOSE_HOVER,
            _ if down => track(),
            Caption::Theme if menu_open => bar_hover(),
            _ if resp.hovered() => bar_hover(),
            _ => Color32::TRANSPARENT,
        };
        p.rect_filled(r, 0.0, fill);
        let col = if which == Caption::Close && resp.hovered() { Color32::WHITE } else { ink() };
        let s = Stroke::new(1.0_f32, col);
        let c = r.center();
        // Windows' glyphs are 10 px boxes drawn with a 1 px line
        match which {
            Caption::Minimise => {
                p.line_segment([pos2(c.x - 5.0, c.y + 0.5), pos2(c.x + 5.0, c.y + 0.5)], s);
            }
            Caption::Maximise if max => {
                let back = Rect::from_min_size(pos2(c.x - 3.0, c.y - 5.0), vec2(8.0, 8.0));
                let front = Rect::from_min_size(pos2(c.x - 5.0, c.y - 3.0), vec2(8.0, 8.0));
                p.line_segment([back.left_top(), back.right_top()], s);
                p.line_segment([back.right_top(), back.right_bottom()], s);
                p.rect_stroke(front, 1.0, s, egui::StrokeKind::Inside);
            }
            Caption::Maximise => {
                p.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 1.0, s, egui::StrokeKind::Inside);
            }
            Caption::Close => {
                p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s);
                p.line_segment([c + vec2(5.0, -5.0), c + vec2(-5.0, 5.0)], s);
            }
            Caption::Theme => {
                let behind = if fill == Color32::TRANSPARENT { super::ribbon::head_bg() } else { fill };
                mode_icon(p, c, mode(), behind);
            }
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::Default);
        if resp.clicked() {
            match which {
                Caption::Theme => ctx.memory_mut(|m| m.toggle_popup(menu_id)),
                Caption::Minimise => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                Caption::Maximise => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max)),
                // the same as the system close: App::on_close asks about unsaved changes
                Caption::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
        if which == Caption::Theme && ctx.memory(|m| m.is_popup_open(menu_id)) {
            // the menu hangs under the button, lined up with its right edge (it is near the window's corner)
            let area = egui::Area::new(menu_id)
                .kind(egui::UiKind::Popup)
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(r.right(), r.bottom() + 2.0))
                .pivot(Align2::RIGHT_TOP)
                .show(&ctx, |ui| {
                    egui::Frame::menu(ui.style()).show(ui, |ui| {
                        super::ribbon::menu_style(ui);
                        theme_choices(ui)
                    })
                });
            if let Some(m) = area.inner.inner {
                picked = Some(m);
                ctx.memory_mut(|mem| mem.close_popup());
            } else if !resp.clicked() && ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer() {
                ctx.memory_mut(|mem| mem.close_popup());
            }
        }
    }
    picked
}

/// The four looks as menu rows (a picture, the name, a line saying what it's for, a tick on the one in use).
/// Returns the one clicked.
pub fn theme_choices(ui: &mut Ui) -> Option<Mode> {
    let mut picked = None;
    let now = mode();
    for m in Mode::ALL {
        let resp = ui.allocate_response(vec2(270.0, 40.0), Sense::click());
        let r = resp.rect;
        let p = ui.painter();
        let fill = if resp.is_pointer_button_down_on() {
            accent_press()
        } else if resp.hovered() {
            accent_soft()
        } else {
            Color32::TRANSPARENT
        };
        p.rect_filled(r, 5.0, fill);
        let behind = if fill == Color32::TRANSPARENT { bg() } else { fill };
        mode_icon(p, pos2(r.left() + 20.0, r.center().y), m, behind);
        p.text(pos2(r.left() + 42.0, r.top() + 12.0), Align2::LEFT_CENTER, m.name(), bold(12.5), ink());
        let note = match (m, now) {
            (Mode::Auto, Mode::Auto) => format!("{} (now {})", m.note(), if is_dark() { "dark" } else { "light" }),
            _ => m.note().to_string(),
        };
        p.text(pos2(r.left() + 42.0, r.top() + 28.0), Align2::LEFT_CENTER, note, egui::FontId::proportional(11.5), muted());
        if m == now {
            super::modern::tick(p, pos2(r.right() - 16.0, r.center().y), 12.0, accent_dark());
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            picked = Some(m);
        }
    }
    picked
}

/// The picture of a look: a sun (light), a moon (dark), a half-filled disc (automatic), a red moon (show mode).
pub fn mode_icon(p: &egui::Painter, c: Pos2, m: Mode, behind: Color32) {
    match m {
        Mode::Light => sun(p, c, SUN),
        Mode::Dark => moon(p, c, if is_dark() { Color32::from_rgb(0xD8, 0xDE, 0xE9) } else { Color32::from_rgb(0x4A, 0x55, 0x68) }, behind),
        Mode::Auto => {
            let col = ink();
            p.circle_stroke(c, 7.0, Stroke::new(1.4_f32, col));
            let half: Vec<Pos2> = (0..=16)
                .map(|k| {
                    let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / 16.0;
                    c + vec2(a.cos(), a.sin()) * 7.0
                })
                .collect();
            p.add(egui::Shape::convex_polygon(half, col, Stroke::NONE));
        }
        // in Show mode it goes through the red filter: a pale red stays bright there
        Mode::Show => moon(p, c, if is_night() { Color32::from_rgb(0xFF, 0xB0, 0xA8) } else { SHOW_RED }, behind),
    }
}

/// A sun: a disc and eight short rays.
pub fn sun(p: &egui::Painter, c: Pos2, col: Color32) {
    p.circle_filled(c, 4.0, col);
    let s = Stroke::new(1.6_f32, col);
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::TAU / 8.0;
        let d = vec2(a.cos(), a.sin());
        p.line_segment([c + d * 6.5, c + d * 9.0], s);
    }
}

/// A crescent moon: a disc with a bite of the background taken out of its top right.
pub fn moon(p: &egui::Painter, c: Pos2, col: Color32, behind: Color32) {
    p.circle_filled(c, 7.0, col);
    p.circle_filled(c + vec2(3.6, -3.0), 6.0, behind);
}

/// The empty part of the title bar: drag to move the window, double-click to maximise / restore.
pub fn drag_area(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    if r.width() <= 0.0 {
        return;
    }
    let resp = ui.interact(r, Id::new("title_drag"), Sense::click_and_drag());
    let ctx = ui.ctx();
    if resp.double_clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximised(ctx)));
    } else if resp.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// Resize handles round the window's edges and a thin outline while it isn't maximised (the window has no system
/// frame). Call it every frame, first.
pub fn edges(ctx: &egui::Context) {
    if maximised(ctx) {
        return;
    }
    use egui::ResizeDirection as D;
    let w = ctx.screen_rect();
    let corner = 14.0;
    let strips = [
        Rect::from_min_max(w.min, pos2(w.max.x, w.min.y + EDGE)),
        Rect::from_min_max(pos2(w.min.x, w.max.y - EDGE), w.max),
        Rect::from_min_max(w.min, pos2(w.min.x + EDGE, w.max.y)),
        Rect::from_min_max(pos2(w.max.x - EDGE, w.min.y), w.max),
    ];
    // which way a drag at `p` resizes: corners near the ends of each strip
    let dir = |p: Pos2| {
        let (l, r) = (p.x < w.min.x + corner, p.x > w.max.x - corner);
        let (t, b) = (p.y < w.min.y + corner, p.y > w.max.y - corner);
        match (l, r, t, b) {
            (true, _, true, _) => D::NorthWest,
            (_, true, true, _) => D::NorthEast,
            (true, _, _, true) => D::SouthWest,
            (_, true, _, true) => D::SouthEast,
            (_, _, true, _) => D::North,
            (_, _, _, true) => D::South,
            (true, _, _, _) => D::West,
            _ => D::East,
        }
    };
    for (i, r) in strips.iter().enumerate() {
        egui::Area::new(Id::new(("resize_edge", i)))
            .order(egui::Order::Foreground)
            .fixed_pos(r.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(r.size(), Sense::drag());
                if let Some(p) = resp.hover_pos().or(resp.interact_pointer_pos()) {
                    let d = dir(p);
                    ui.ctx().set_cursor_icon(match d {
                        D::North | D::South => egui::CursorIcon::ResizeVertical,
                        D::East | D::West => egui::CursorIcon::ResizeHorizontal,
                        D::NorthWest | D::SouthEast => egui::CursorIcon::ResizeNwSe,
                        D::NorthEast | D::SouthWest => egui::CursorIcon::ResizeNeSw,
                    });
                    // the system resizes from the press on (as on a framed window)
                    if ui.input(|i| i.pointer.primary_pressed()) {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
                    }
                }
            });
    }
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("window_outline")));
    p.rect_stroke(w, 0.0, Stroke::new(1.0_f32, outline()), egui::StrokeKind::Inside);
}
