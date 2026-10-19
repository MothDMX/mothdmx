//! Tool windows: one frame for every floating window (title bar, lock, close, resizing) and a few small widgets.

use super::icons;
use super::theme::*;
use eframe::egui::{self, pos2, vec2, Color32, FontId, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

/// Height of a tool window's title bar.
pub const TITLE_H: f32 = 34.0;
/// Sizes given to `tool_window` count a 22 px title strip: the body keeps its size and the window grows by the
/// difference with the real bar.
const SIZED_TITLE_H: f32 = 22.0;
const RADIUS: u8 = 10;
/// The title bar, its line and the window outline are `theme::bar()`, `bar_line()`, `outline()`, `bar_icon()`.
pub const CLOSE_HOVER: Color32 = Color32::from_rgb(0xC4, 0x2B, 0x1C);

/// State kept per tool window.
#[derive(Clone, Copy)]
pub struct WinState {
    pub open: bool,
    pub locked: bool,
    /// Size the user dragged a resizable window to.
    pub size: Option<Vec2>,
    /// A resizable window filling MothDMX's window (its maximise button); `size` is what it goes back to.
    pub maxed: bool,
}

impl Default for WinState {
    fn default() -> Self {
        Self { open: false, locked: false, size: None, maxed: false }
    }
}

/// Room left round a window that fills MothDMX's window.
const MAX_MARGIN: f32 = 6.0;

/// A tool window: fixed size, blue title strip with lock and close
/// buttons, white body. `title_extra` may draw into the strip (Cue window).
pub fn tool_window(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    st: &mut WinState,
    size: Vec2,
    title_extra: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui),
) {
    window_impl(ctx, id, title, st, size, None, title_extra, body);
}

/// A tool window the user can resize by dragging any edge or corner (the left and top ones move the window too).
/// `size` is the starting size and `min` the smallest; `extra` is added on top (a side panel that comes and goes). The dragged
/// size is kept in `st.size` (without `extra`) and in egui's saved memory with whether it fills MothDMX's window, so it
/// opens that way next run too. The body lays itself out in `ui.max_rect()`.
#[allow(clippy::too_many_arguments)]
pub fn tool_window_resizable(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    st: &mut WinState,
    size: Vec2,
    min: Vec2,
    extra: Vec2,
    title_extra: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui),
) {
    if st.open && st.size.is_none() {
        // first time this run: the size it was left at last time
        let (kept, maxed) = ctx.data_mut(|d| (d.get_persisted::<[f32; 2]>(size_id(id)), d.get_persisted::<bool>(maxed_id(id))));
        st.size = Some(kept.map_or(size, |[x, y]| vec2(x, y)));
        st.maxed |= maxed.unwrap_or(false);
    }
    // never larger than the screen, never smaller than `min`; `st.size` keeps the size wanted for when MothDMX's window
    // is big enough again
    let screen = ctx.screen_rect().size() - vec2(16.0, 40.0 + TITLE_H - SIZED_TITLE_H);
    let base = st.size.unwrap_or(size).max(min).min((screen - extra).max(min));
    let size = if st.maxed { (ctx.screen_rect().size() - Vec2::splat(2.0 * MAX_MARGIN) - vec2(0.0, TITLE_H - SIZED_TITLE_H)).max(min + extra) } else { base + extra };
    window_impl(ctx, id, title, st, size, Some((min, extra)), title_extra, body);
}

/// The look of every floating window: white, rounded, a soft shadow.
pub fn window_frame() -> egui::Frame {
    egui::Frame::default()
        .fill(bg())
        .stroke(Stroke::new(1.0_f32, outline()))
        .corner_radius(RADIUS)
        .shadow(egui::Shadow { offset: [0, 6], blur: 22, spread: 0, color: Color32::from_black_alpha(if is_dark() { 140 } else { 48 }) })
}

/// Paint a window's title bar in `strip` (the window's top edge): light bar, title, lock and close buttons, and a
/// maximise / restore button when `maxed` is given (resizable windows). Returns (close clicked, lock clicked, maximise
/// clicked, the space left between the title and the buttons).
pub fn title_bar(ui: &mut Ui, id: &str, strip: Rect, title: &str, lock: Option<bool>, maxed: Option<bool>) -> (bool, bool, bool, Rect) {
    let p = ui.painter().clone();
    let top = egui::CornerRadius { nw: RADIUS - 1, ne: RADIUS - 1, sw: 0, se: 0 };
    p.rect_filled(strip, top, bar());
    p.line_segment([strip.left_bottom(), strip.right_bottom()], Stroke::new(1.0_f32, bar_line()));
    let mut left = strip.left() + 14.0;
    if !title.is_empty() {
        let g = p.layout_no_wrap(title.to_string(), bold(13.0), ink());
        p.galley(pos2(left, strip.center().y - g.size().y / 2.0), g.clone(), ink());
        left += g.size().x + 16.0;
    }
    // close: Windows-style red when hovered, in the window's corner
    let xr = Rect::from_min_max(pos2(strip.right() - 44.0, strip.top()), pos2(strip.right(), strip.bottom() - 1.0));
    let xresp = ui.interact(xr, Id::new(("x", id)), Sense::click()).on_hover_text("Close");
    if xresp.hovered() {
        p.rect_filled(xr, egui::CornerRadius { ne: RADIUS - 1, ..Default::default() }, CLOSE_HOVER);
    }
    icons::cross(&p, Rect::from_center_size(xr.center(), vec2(16.0, 16.0)), 1.5, if xresp.hovered() { Color32::WHITE } else { bar_icon() });
    let mut right = xr.left();
    let mut max_clicked = false;
    if let Some(maxed) = maxed {
        let mr = Rect::from_min_max(pos2(right - 40.0, strip.top()), pos2(right, strip.bottom() - 1.0));
        let mresp = ui
            .interact(mr, Id::new(("max", id)), Sense::click())
            .on_hover_text(if maxed { "Back to its own size" } else { "Fill MothDMX's window" });
        if mresp.hovered() {
            p.rect_filled(mr, 0.0, bar_hover());
        }
        // Windows' look: one square to fill, two to go back
        let col = if mresp.hovered() { ink() } else { bar_icon() };
        let c = mr.center();
        let s = Stroke::new(1.2_f32, col);
        if maxed {
            p.rect_stroke(Rect::from_center_size(c + vec2(-1.5, 1.5), vec2(8.0, 8.0)), 1.0, s, StrokeKind::Inside);
            p.line_segment([c + vec2(-2.5, -4.5), c + vec2(4.5, -4.5)], s);
            p.line_segment([c + vec2(4.5, -4.5), c + vec2(4.5, 2.5)], s);
        } else {
            p.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 1.0, s, StrokeKind::Inside);
        }
        max_clicked = mresp.clicked();
        right = mr.left();
    }
    let mut lock_clicked = false;
    if let Some(locked) = lock {
        let lr = Rect::from_center_size(pos2(right - 18.0, strip.center().y), vec2(28.0, 24.0));
        let lresp = ui
            .interact(lr, Id::new(("lock", id)), Sense::click())
            .on_hover_text(if locked { "Locked in place: click to move it again" } else { "Lock this window in place" });
        if locked || lresp.hovered() {
            p.rect_filled(lr, 6.0, if locked { accent_soft() } else { bar_hover() });
        }
        padlock(&p, lr, locked, if locked { accent_dark() } else { bar_icon() });
        lock_clicked = lresp.clicked();
        right = lr.left() - 4.0;
    }
    let free = Rect::from_min_max(pos2(left, strip.center().y - 10.0), pos2(right.max(left), strip.center().y + 10.0));
    (xresp.clicked(), lock_clicked, max_clicked, free)
}

/// A padlock, open when not `locked`.
fn padlock(p: &egui::Painter, r: Rect, locked: bool, col: Color32) {
    let c = r.center();
    let body = Rect::from_center_size(c + vec2(0.0, 2.5), vec2(10.0, 8.0));
    p.rect_filled(body, 1.5, col);
    let s = Stroke::new(1.5_f32, col);
    let (l, rgt, y0, y1) = (body.left() + 2.0, body.right() - 2.0, body.top(), c.y - 5.5);
    let rise = if locked { 0.0 } else { 2.5 };
    p.line_segment([pos2(l, y0), pos2(l, y1 + 2.0 - rise)], s);
    if locked {
        p.line_segment([pos2(rgt, y0), pos2(rgt, y1 + 2.0)], s);
    } else {
        p.line_segment([pos2(rgt, y0 - 2.0), pos2(rgt, y1 + 2.0 - rise)], s);
    }
    let mid = pos2((l + rgt) / 2.0, y1 + 2.0 - rise);
    let arc: Vec<Pos2> = (0..=8).map(|k| {
        let a = std::f32::consts::PI * (1.0 + k as f32 / 8.0);
        mid + vec2(a.cos(), a.sin()) * ((rgt - l) / 2.0)
    }).collect();
    p.add(egui::Shape::line(arc, s));
}

/// Where each window the user dragged was left (its top-left corner), by window id. Kept in egui's saved memory, so
/// it lasts from one run to the next.
type Places = std::collections::HashMap<String, [f32; 2]>;
const PLACES: &str = "window-places";

/// Where a floating window goes on the frame it opens: where the user last left it, else the middle of MothDMX's
/// window; always on the screen. None while it stays open (egui keeps it where it is). Call every frame the window
/// is shown, with its whole size.
pub fn opening_pos(ctx: &egui::Context, id: &str, size: Vec2) -> Option<Pos2> {
    let pass = ctx.cumulative_pass_nr();
    let seen = Id::new(("window-seen", id));
    let last = ctx.data_mut(|d| d.get_temp::<u64>(seen));
    ctx.data_mut(|d| d.insert_temp(seen, pass));
    if last.is_some_and(|p| p + 1 >= pass) {
        return None;
    }
    let screen = ctx.screen_rect();
    let left = ctx.data_mut(|d| d.get_persisted::<Places>(Id::new(PLACES))).and_then(|p| p.get(id).copied());
    let pos = left.map_or(screen.center() - size / 2.0, |[x, y]| pos2(x, y));
    Some(pos2(pos.x.min(screen.right() - size.x).max(screen.left()), pos.y.min(screen.bottom() - size.y).max(screen.top())))
}

/// Keeps where the user dragged a window to, so it opens there next time (`opening_pos`).
pub fn remember_pos(ctx: &egui::Context, id: &str, resp: &Response) {
    if resp.drag_stopped() {
        keep_place(ctx, id, resp.rect.min);
    }
}

fn keep_place(ctx: &egui::Context, id: &str, at: Pos2) {
    ctx.data_mut(|d| d.get_persisted_mut_or_default::<Places>(Id::new(PLACES)).insert(id.to_string(), [at.x, at.y]));
}

/// Where the size a resizable window was dragged to is kept in egui's saved memory.
fn size_id(id: &str) -> Id {
    Id::new(("window-size", id))
}

/// Where whether a resizable window fills MothDMX's window is kept in egui's saved memory.
fn maxed_id(id: &str) -> Id {
    Id::new(("window-maxed", id))
}

#[allow(clippy::too_many_arguments)]
fn window_impl(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    st: &mut WinState,
    size: Vec2,
    resize: Option<(Vec2, Vec2)>,
    title_extra: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui),
) {
    if !st.open {
        return;
    }
    // `size` counts a 22 px title strip: the body keeps its size under the taller bar
    let grow = TITLE_H - SIZED_TITLE_H;
    let full = size + vec2(0.0, grow);
    let mut new_size = None;
    // dragging the left or top side moves the window's corner too: by `shift`, applied on the next frame with its size
    let mut shift = Vec2::ZERO;
    let mut resized = false;
    let moved = Id::new(("window-moved", id));
    let mut close = false;
    let mut toggle_lock = false;
    let mut toggle_max = false;
    let maxed = st.maxed && resize.is_some();
    let mut win = egui::Window::new(id)
        .id(Id::new(("fswin", id)))
        .title_bar(false)
        .resizable(false)
        .movable(!st.locked && !maxed)
        .fixed_size(full)
        .frame(window_frame());
    let pending = ctx.data_mut(|d| d.remove_temp::<Pos2>(moved));
    if let Some(pos) = opening_pos(ctx, id, full).or(pending) {
        win = win.current_pos(pos);
    }
    if pending.is_some() {
        // egui keeps a window on the screen by its size on the last frame: coming back from filling MothDMX's window,
        // that would push it into the corner
        win = win.constrain(false);
    }
    if maxed {
        win = win.current_pos(ctx.screen_rect().min + Vec2::splat(MAX_MARGIN));
    }
    let shown = win.show(ctx, |ui| {
            ui.set_min_size(full);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let (strip, _) = ui.allocate_exact_size(vec2(full.x, TITLE_H), Sense::hover());
            let (x, l, m, free) = title_bar(ui, id, strip, title, Some(st.locked), resize.map(|_| maxed));
            close = x;
            toggle_lock = l;
            toggle_max = m;
            if resize.is_some() && !maxed {
                // where it goes back to after filling MothDMX's window
                ui.ctx().data_mut(|d| d.insert_temp(Id::new(("window-unmax", id)), strip.min));
            }
            // optional widgets in the bar, after the title
            let mut eui = ui.new_child(egui::UiBuilder::new().max_rect(free).layout(egui::Layout::left_to_right(egui::Align::Center)));
            title_extra(&mut eui);
            let body_rect = Rect::from_min_size(pos2(strip.left(), strip.bottom()), vec2(full.x, full.y - TITLE_H));
            let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(body_rect).layout(egui::Layout::top_down(egui::Align::Min)));
            bui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            body(&mut bui);
            ui.allocate_rect(body_rect, Sense::hover());
            if let Some((min, extra)) = resize.filter(|_| !maxed) {
                // grips on every edge and corner (on top of the body); the top edge is thin so the title bar still
                // moves the window, the bottom-right corner is the big one with the dots
                let win = Rect::from_min_size(strip.min, full);
                let smallest = min + extra + vec2(0.0, grow);
                let (edge, top, corner, big) = (6.0, 4.0, 12.0, 18.0);
                let (l, t, r, b) = (win.left(), win.top(), win.right(), win.bottom());
                let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
                use egui::CursorIcon as C;
                // (where, key, cursor, the sides it moves: left, top, right, bottom)
                let grips = [
                    (rect(l + corner, t, r - corner, t + top), "n", C::ResizeVertical, [false, true, false, false]),
                    (rect(l + corner, b - edge, r - big, b), "s", C::ResizeVertical, [false, false, false, true]),
                    (rect(l, t + corner, l + edge, b - corner), "w", C::ResizeHorizontal, [true, false, false, false]),
                    (rect(r - edge, t + corner, r, b - big), "e", C::ResizeHorizontal, [false, false, true, false]),
                    (rect(l, t, l + corner, t + corner), "nw", C::ResizeNwSe, [true, true, false, false]),
                    (rect(r - corner, t, r, t + corner), "ne", C::ResizeNeSw, [false, true, true, false]),
                    (rect(l, b - corner, l + corner, b), "sw", C::ResizeNeSw, [true, false, false, true]),
                    (rect(r - big, b - big, r, b), "se", C::ResizeNwSe, [false, false, true, true]),
                ];
                let screen = ui.ctx().screen_rect();
                let mut to = win;
                for (at, key, cursor, [ml, mt, mr, mb]) in grips {
                    let resp = ui.interact(at, Id::new(("resize", id, key)), Sense::drag());
                    if resp.hovered() || resp.dragged() {
                        ui.ctx().set_cursor_icon(cursor);
                    }
                    if resp.dragged() {
                        // the opposite side stays put; never smaller than `min`, never off the top or left of the screen
                        let d = resp.drag_delta();
                        if ml {
                            to.min.x = (to.min.x + d.x).min(to.max.x - smallest.x).max(screen.left());
                        }
                        if mt {
                            to.min.y = (to.min.y + d.y).min(to.max.y - smallest.y).max(screen.top());
                        }
                        if mr {
                            to.max.x = (to.max.x + d.x).max(to.min.x + smallest.x);
                        }
                        if mb {
                            to.max.y = (to.max.y + d.y).max(to.min.y + smallest.y);
                        }
                    }
                    resized |= resp.drag_stopped();
                }
                if to != win {
                    new_size = Some(to.size() - vec2(0.0, grow));
                }
                shift = to.min - win.min;
                // a triangle of dots in the corner
                let p = ui.painter();
                for (i, j) in [(0, 0), (1, 0), (0, 1), (2, 0), (1, 1), (0, 2)] {
                    p.circle_filled(win.max - vec2(5.0 + i as f32 * 4.0, 5.0 + j as f32 * 4.0), 1.1, themed(Color32::from_gray(160)));
                }
            }
        });
    if let Some(r) = shown {
        // (filling MothDMX's window isn't a place: a click in it would count as a drag)
        if !maxed {
            remember_pos(ctx, id, &r.response);
        }
        let at = r.response.rect.min + shift;
        if shift != Vec2::ZERO {
            ctx.data_mut(|d| d.insert_temp(moved, at));
        }
        if resized {
            keep_place(ctx, id, at);
        }
    }
    if let Some((min, extra)) = resize {
        if let Some(new_size) = new_size {
            let kept = (new_size - extra).max(min);
            st.size = Some(kept);
            ctx.data_mut(|d| d.insert_persisted(size_id(id), [kept.x, kept.y]));
            ctx.request_repaint();
        }
    }
    if close {
        st.open = false;
    }
    if toggle_lock {
        st.locked = !st.locked;
    }
    if toggle_max {
        set_maxed(ctx, id, st, !maxed);
    }
}

/// Make a resizable window fill MothDMX's window, or go back to its own size and place.
pub fn set_maxed(ctx: &egui::Context, id: &str, st: &mut WinState, on: bool) {
    if on == st.maxed {
        return;
    }
    st.maxed = on;
    ctx.data_mut(|d| d.insert_persisted(maxed_id(id), on));
    if !on {
        // where it was before filling MothDMX's window; opened filling it, where the user last left it
        let back = ctx.data_mut(|d| {
            d.get_temp::<Pos2>(Id::new(("window-unmax", id)))
                .or_else(|| d.get_persisted::<Places>(Id::new(PLACES)).and_then(|p| p.get(id).map(|&[x, y]| pos2(x, y))))
        });
        if let Some(at) = back {
            ctx.data_mut(|d| d.insert_temp(Id::new(("window-moved", id)), at));
        }
    }
    ctx.request_repaint();
}

/// Rounded white button; `active` renders the dark teal pressed state.
pub fn button(ui: &mut Ui, rect: Rect, text: &str, active: bool) -> Response {
    let id = ui.id().with(("btn", rect.min.x as i32, rect.min.y as i32, text));
    let r = ui.interact(rect, id, Sense::click());
    let (fill, fg) = if active {
        (TEAL, Color32::WHITE)
    } else if r.is_pointer_button_down_on() {
        (themed(Color32::from_rgb(0xCC, 0xE4, 0xF7)), ink())
    } else if r.hovered() {
        (btn_hover(), ink())
    } else {
        (bg(), ink())
    };
    let stroke = Stroke::new(1.0_f32, if active { TEAL } else { themed(Color32::from_rgb(0x8F, 0x8F, 0x8F)) });
    ui.painter().rect(rect, 4.0, fill, stroke, StrokeKind::Inside);
    if !text.is_empty() {
        let small = rect.height() < 22.0 || rect.width() < 64.0 || text.contains('\n');
        let font = FontId::proportional(if small { 10.5 } else { 12.5 });
        let galley = ui.painter().layout(text.to_string(), font, fg, rect.width() - 4.0);
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, fg);
    }
    r
}

