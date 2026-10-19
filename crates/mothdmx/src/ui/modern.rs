//! Modern widgets for the new screens (the Fixture control panel first): rounded cards, wide faders with the name
//! and value inside, pill buttons and hold-to-confirm buttons. Every widget has a clear disabled look: put it in
//! `ui.add_enabled_ui(false, ..)` and it turns grey and stops reacting.
//!

use super::icons::{self, Dir, Icon};
use super::theme::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use std::time::{Duration, Instant};

/// Main accent (the app's title blue), the same in both themes. Outlines and accent text on a surface use
/// `theme::accent_dark()`, which is lighter in the dark theme.
pub const ACCENT: Color32 = TITLE;
/// A deep accent for filled buttons with white text (pressed), the same in both themes.
pub const ACCENT_DEEP: Color32 = Color32::from_rgb(0x13, 0x7C, 0xA8);
/// "You changed this" (values held in the programmer).
pub const CHANGED: Color32 = Color32::from_rgb(0xF0, 0x8A, 0x00);

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Dark or white text, whichever reads better on `bg`.
pub fn text_on(bg: Color32) -> Color32 {
    let l = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if l > 165.0 {
        DARK_TEXT
    } else {
        Color32::WHITE
    }
}

/// One line of text cut with "…" to `max_w`.
pub fn clipped(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(8.0));
    ui.painter().layout_job(job)
}

/// White rounded card (a pale one for sections that are not available).
pub fn card<R>(ui: &mut Ui, available: bool, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    card_lit(ui, available, false, add)
}

/// A card outlined in the accent colour while what it controls is on (`lit`).
pub fn card_lit<R>(ui: &mut Ui, available: bool, lit: bool, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let shadow = if available {
        egui::Shadow { offset: [0, 1], blur: 4, spread: 0, color: Color32::from_black_alpha(16) }
    } else {
        egui::Shadow::NONE
    };
    egui::Frame::default()
        .fill(if available { bg() } else { off_card() })
        .stroke(if lit { Stroke::new(2.0_f32, ACCENT) } else { Stroke::new(1.0_f32, card_border()) })
        .corner_radius(10)
        .inner_margin(egui::Margin::same(12))
        .shadow(shadow)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            // plain top-down: inside `ui.columns` (justified) wrapped text would be stretched to the full width
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), add).inner
        })
}

/// Card title row: icon, title, a note on the right and (when `collapsed` is given) a chevron. Clicking a
/// collapsible header toggles it.
pub fn card_header(ui: &mut Ui, icon: Icon, title: &str, note: &str, available: bool, collapsed: Option<bool>) -> Response {
    let w = ui.available_width();
    let sense = if collapsed.is_some() { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 24.0), sense);
    let p = ui.painter();
    icons::draw(p, Rect::from_min_size(rect.min + vec2(0.0, 1.0), vec2(22.0, 22.0)), icon, available);
    let title_col = if available { ink() } else { faint() };
    let g = clipped(ui, title, bold(15.0), title_col, w * 0.6);
    let tw = g.size().x;
    ui.painter().galley(pos2(rect.left() + 30.0, rect.center().y - g.size().y / 2.0), g, title_col);
    let mut right = rect.right();
    if let Some(c) = collapsed {
        let r = Rect::from_center_size(pos2(rect.right() - 9.0, rect.center().y), vec2(14.0, 14.0));
        icons::chevron(ui.painter(), r, if c { Dir::Down } else { Dir::Up }, 1.6, if resp.hovered() { accent_dark() } else { muted() });
        right -= 24.0;
    }
    if !note.is_empty() {
        let max = (right - (rect.left() + 30.0 + tw + 12.0)).max(20.0);
        let g = clipped(ui, note, font(12.0), muted(), max);
        ui.painter().galley(pos2(right - g.size().x, rect.center().y - g.size().y / 2.0), g, muted());
    }
    if collapsed.is_some() {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Small grey heading inside a card ("Strobe", "Colour presets").
pub fn sub_heading(ui: &mut Ui, text: &str) {
    let col = if ui.is_enabled() { muted() } else { faint() };
    ui.add_space(2.0);
    ui.label(egui::RichText::new(text).font(bold(12.0)).color(col));
}

/// Explanation text, wraps.
pub fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(12.0).color(muted())).wrap());
}

pub struct FaderOut {
    /// New value when the user dragged or clicked the bar.
    pub set: Option<u8>,
    /// The orange "changed" dot was clicked: let go of the value.
    pub release: bool,
}

/// A full-width fader with the name inside on the left and the value on the right. `centred` fills from the middle
/// (for values that go both ways). `changed` shows the orange dot that releases the value when clicked.
pub fn fader(ui: &mut Ui, id: impl std::hash::Hash, label: &str, value: u8, value_text: &str, accent: Color32, changed: bool, centred: bool) -> FaderOut {
    let enabled = ui.is_enabled();
    let h = 28.0;
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let dot = Rect::from_min_size(row.min, vec2(14.0, h));
    let bar = Rect::from_min_max(pos2(row.left() + 16.0, row.top() + 2.0), pos2(row.right(), row.bottom() - 2.0));
    let id = ui.id().with(("fader", id));
    let resp = ui.interact(bar, id, if enabled { Sense::click_and_drag() } else { Sense::hover() });
    let p = ui.painter();
    let radius = 7.0;
    p.rect_filled(bar, radius, if enabled { track() } else { track_off() });
    let x_of = |v: u8| bar.left() + bar.width() * v as f32 / 255.0;
    let fill = if centred {
        let (a, b) = (x_of(128).min(x_of(value)), x_of(128).max(x_of(value)));
        Rect::from_min_max(pos2(a, bar.top()), pos2(b.max(a + 2.0), bar.bottom()))
    } else {
        Rect::from_min_max(bar.min, pos2(x_of(value), bar.bottom()))
    };
    if enabled && fill.width() > 0.5 {
        p.with_clip_rect(fill).rect_filled(bar, radius, accent);
        // a thin handle at the end so the position is easy to see on pale colours
        let hx = if centred && value < 128 { fill.left() } else { fill.right() };
        p.line_segment([pos2(hx, bar.top() + 4.0), pos2(hx, bar.bottom() - 4.0)], Stroke::new(2.0_f32, Color32::from_black_alpha(70)));
    }
    if enabled && (resp.hovered() || resp.dragged()) {
        p.rect_stroke(bar, radius, Stroke::new(1.0_f32, accent_dark()), StrokeKind::Inside);
    }
    // text: dark over the track, contrasting colour over the fill
    let dark = if enabled { ink() } else { faint() };
    let vt = clipped(ui, value_text, font(12.5), dark, bar.width() * 0.5);
    let lt = clipped(ui, label, font(12.5), dark, (bar.width() - vt.size().x - 30.0).max(20.0));
    let lpos = pos2(bar.left() + 10.0, bar.center().y - lt.size().y / 2.0);
    let vpos = pos2(bar.right() - 10.0 - vt.size().x, bar.center().y - vt.size().y / 2.0);
    let filled = enabled && fill.width() > 0.5;
    let on_fill = if filled { text_on(accent) } else { dark };
    let parts = if filled {
        vec![
            (Rect::from_min_max(bar.min, pos2(fill.left(), bar.bottom())), dark),
            (Rect::from_min_max(pos2(fill.right(), bar.top()), bar.max), dark),
            (fill, on_fill),
        ]
    } else {
        vec![(bar, dark)]
    };
    for (clip, col) in parts {
        if clip.width() <= 0.0 {
            continue;
        }
        let cp = p.with_clip_rect(clip);
        cp.galley(lpos, lt.clone(), col);
        cp.galley(vpos, vt.clone(), col);
    }
    let mut out = FaderOut { set: None, release: false };
    if enabled {
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on() {
                let v = (((pos.x - bar.left()) / bar.width()).clamp(0.0, 1.0) * 255.0).round() as u8;
                out.set = (v != value).then_some(v);
            }
        }
    }
    if changed && enabled {
        let dr = ui.interact(dot, id.with("dot"), Sense::click());
        let c = dot.center();
        ui.painter().circle_filled(c, if dr.hovered() { 5.5 } else { 4.5 }, CHANGED);
        out.release = dr
            .on_hover_text("You changed this. Click to let it go, so the cue or scene that is playing controls it again.")
            .clicked();
    }
    out
}

/// Rounded pill button; `selected` fills it with the accent colour.
pub fn pill(ui: &mut Ui, text: &str, selected: bool) -> Response {
    pill_sized(ui, text, selected, 0.0)
}

pub fn pill_sized(ui: &mut Ui, text: &str, selected: bool, min_w: f32) -> Response {
    pill_on(ui, text, selected, min_w, true)
}

/// A pill that is greyed out when `enabled` is false. Use this inside wrapping rows: a row of
/// `add_enabled_ui` scopes doesn't wrap.
pub fn pill_on(ui: &mut Ui, text: &str, selected: bool, min_w: f32, enabled: bool) -> Response {
    pill_impl(ui, None, text, selected, min_w, enabled)
}

/// A pill with a small picture before its name (`mirror`: the picture flipped left to right).
pub fn pill_pic(ui: &mut Ui, tex: &egui::TextureHandle, mirror: bool, text: &str, selected: bool) -> Response {
    pill_impl(ui, Some((tex, mirror)), text, selected, 0.0, true)
}

fn pill_impl(ui: &mut Ui, pic: Option<(&egui::TextureHandle, bool)>, text: &str, selected: bool, min_w: f32, enabled: bool) -> Response {
    let enabled = enabled && ui.is_enabled();
    let g = ui.painter().layout_no_wrap(text.to_string(), font(12.5), ink());
    let pic_w = if pic.is_some() { 22.0 } else { 0.0 };
    let size = vec2((g.size().x + 24.0 + pic_w).max(min_w), 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let (fill, stroke, fg) = if !enabled {
        (track_off(), themed(Color32::from_rgb(0xE3, 0xE7, 0xEB)), faint())
    } else if selected {
        (ACCENT, ACCENT, Color32::WHITE)
    } else if resp.is_pointer_button_down_on() {
        (themed(Color32::from_rgb(0xC8, 0xE7, 0xF5)), accent_dark(), ink())
    } else if resp.hovered() {
        (accent_soft(), ACCENT, ink())
    } else {
        (bg(), pill_border(), ink())
    };
    ui.painter().rect(rect, 14.0, fill, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
    match pic {
        Some((tex, mirror)) => {
            let slot = Rect::from_center_size(pos2(rect.left() + 10.0 + 9.0, rect.center().y), vec2(20.0, 20.0));
            let (u0, u1) = if mirror { (1.0, 0.0) } else { (0.0, 1.0) };
            let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(90) };
            ui.painter().image(tex.id(), super::assets::fit_rect(slot, tex), Rect::from_min_max(pos2(u0, 0.0), pos2(u1, 1.0)), tint);
            ui.painter().text(pos2(slot.right() + 5.0, rect.center().y), Align2::LEFT_CENTER, text, font(12.5), fg);
        }
        None => {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font(12.5), fg);
        }
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A bigger rounded button for the main actions; `primary` is filled.
pub fn action(ui: &mut Ui, text: &str, primary: bool) -> Response {
    action_on(ui, text, primary, true)
}

pub fn action_on(ui: &mut Ui, text: &str, primary: bool, enabled: bool) -> Response {
    let enabled = enabled && ui.is_enabled();
    let g = ui.painter().layout_no_wrap(text.to_string(), bold(12.5), ink());
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 28.0, 32.0), if enabled { Sense::click() } else { Sense::hover() });
    let (fill, stroke, fg) = match (enabled, primary) {
        (false, _) => (track_off(), themed(Color32::from_rgb(0xE3, 0xE7, 0xEB)), faint()),
        (true, true) if resp.is_pointer_button_down_on() => (ACCENT_DEEP, ACCENT_DEEP, Color32::WHITE),
        (true, true) if resp.hovered() => (Color32::from_rgb(0x1C, 0x93, 0xC2), ACCENT_DEEP, Color32::WHITE),
        (true, true) => (ACCENT, ACCENT, Color32::WHITE),
        (true, false) if resp.hovered() => (accent_soft(), ACCENT, ink()),
        (true, false) => (bg(), pill_border(), ink()),
    };
    ui.painter().rect(rect, 8.0, fill, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, bold(12.5), fg);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// An on / off switch with its label beside it (wraps when long); the response covers both.
pub fn switch(ui: &mut Ui, on: bool, label: &str, enabled: bool) -> Response {
    let enabled = enabled && ui.is_enabled();
    let w = ui.available_width().max(120.0);
    let col = if enabled { ink() } else { faint() };
    let g = ui.painter().layout(label.to_string(), font(12.5), col, w - 50.0);
    let h = g.size().y.max(22.0) + 4.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), if enabled { Sense::click() } else { Sense::hover() });
    let sw = Rect::from_min_size(pos2(rect.left(), rect.center().y - 10.0), vec2(38.0, 20.0));
    let fill = match (enabled, on) {
        (false, _) => track_off(),
        (true, true) => ACCENT,
        (true, false) if resp.hovered() => themed(Color32::from_rgb(0xD2, 0xD9, 0xE1)),
        (true, false) => track(),
    };
    let p = ui.painter();
    p.rect(sw, 10.0, fill, Stroke::new(1.0_f32, if on && enabled { ACCENT } else { pill_border() }), StrokeKind::Inside);
    let knob = if on { sw.right() - 10.0 } else { sw.left() + 10.0 };
    p.circle(pos2(knob, sw.center().y), 7.5, Color32::WHITE, Stroke::new(1.0_f32, pill_border()));
    p.galley(pos2(sw.right() + 10.0, rect.center().y - g.size().y / 2.0), g, col);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Remembers which hold-to-confirm button is being held.
#[derive(Default)]
pub struct Hold {
    held: Option<(Id, Instant)>,
    fired: bool,
}

/// A pill that only acts after being held down for `secs` (lamp on/off, reset): it fills up while held.
/// Returns true once, when the time is reached.
pub fn hold_pill(ui: &mut Ui, hold: &mut Hold, text: &str, secs: f32, enabled: bool) -> bool {
    hold_pill_sized(ui, hold, text, secs, enabled, 28.0)
}

/// The same `height` tall (touch mode's are bigger; the text grows with it).
pub fn hold_pill_sized(ui: &mut Ui, hold: &mut Hold, text: &str, secs: f32, enabled: bool, height: f32) -> bool {
    let enabled = enabled && ui.is_enabled();
    let k = height / 28.0;
    let size = (12.5 * k).min(16.0);
    let g = ui.painter().layout_no_wrap(text.to_string(), font(size), ink());
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 28.0 * k, height), if enabled { Sense::click_and_drag() } else { Sense::hover() });
    let id = resp.id;
    let down = enabled && resp.is_pointer_button_down_on();
    let mut fire = false;
    let mut progress = 0.0;
    if down {
        match hold.held {
            Some((h, t)) if h == id => {
                progress = (t.elapsed().as_secs_f32() / secs).min(1.0);
                if progress >= 1.0 && !hold.fired {
                    hold.fired = true;
                    fire = true;
                }
            }
            _ => {
                hold.held = Some((id, Instant::now()));
                hold.fired = false;
            }
        }
        ui.ctx().request_repaint_after(Duration::from_millis(30));
    } else if hold.held.map(|h| h.0) == Some(id) {
        hold.held = None;
        hold.fired = false;
    }
    let (fill, stroke, fg) = if !enabled {
        (track_off(), themed(Color32::from_rgb(0xE3, 0xE7, 0xEB)), faint())
    } else if resp.hovered() || down {
        (accent_soft(), ACCENT, ink())
    } else {
        (bg(), pill_border(), ink())
    };
    let p = ui.painter();
    p.rect(rect, height / 2.0, fill, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
    if progress > 0.0 {
        let done = Rect::from_min_max(rect.min, pos2(rect.left() + rect.width() * progress, rect.bottom()));
        p.with_clip_rect(done).rect_filled(rect, height / 2.0, if hold.fired { Color32::from_rgb(0x2C, 0xA8, 0x5C) } else { ACCENT });
    }
    p.text(rect.center(), Align2::CENTER_CENTER, text, font(size), if progress > 0.5 { Color32::WHITE } else { fg });
    fire
}

/// A tick mark (for done steps).
pub fn tick(p: &egui::Painter, c: Pos2, size: f32, col: Color32) {
    let s = size / 2.0;
    p.line(vec![c + vec2(-s * 0.8, 0.0), c + vec2(-s * 0.2, s * 0.6), c + vec2(s * 0.9, -s * 0.7)], Stroke::new(2.2_f32, col));
}

/// One step of a workflow: what to do, a hint, whether it's done.
pub struct WorkStep<'a> {
    pub title: &'a str,
    pub hint: &'a str,
    pub done: bool,
}

/// Steps to follow, side by side (stacked when narrow): a number (a tick when done), the title and a hint. The first
/// step that isn't done is highlighted as "next". Returns the step that was clicked.
pub fn workflow(ui: &mut Ui, steps: &[WorkStep]) -> Option<usize> {
    let n = steps.len().max(1);
    let gap = 8.0;
    let avail = ui.available_width();
    let per_row = if avail >= n as f32 * 190.0 { n } else { (avail / 190.0).floor().max(1.0) as usize };
    let w = ((avail - gap * (per_row as f32 - 1.0)) / per_row as f32).floor();
    let next = steps.iter().position(|s| !s.done);
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for (i, s) in steps.iter().enumerate() {
            let hint = ui.painter().layout(s.hint.to_string(), font(11.5), muted(), w - 46.0);
            let h = (30.0 + hint.size().y + 8.0).max(52.0);
            let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
            let p = ui.painter();
            let current = next == Some(i);
            let (fill, stroke) = if current {
                (accent_soft(), Stroke::new(2.0_f32, ACCENT))
            } else if resp.hovered() {
                (bg(), Stroke::new(1.0_f32, ACCENT))
            } else {
                (bg(), Stroke::new(1.0_f32, card_border()))
            };
            p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
            let c = r.left_top() + vec2(20.0, 20.0);
            if s.done {
                p.circle_filled(c, 11.0, Color32::from_rgb(0x2E, 0xA0, 0x5A));
                tick(p, c, 11.0, Color32::WHITE);
            } else {
                p.circle_filled(c, 11.0, if current { ACCENT } else { track() });
                p.text(c, Align2::CENTER_CENTER, format!("{}", i + 1), bold(12.0), if current { Color32::WHITE } else { ink() });
            }
            let g = clipped(ui, s.title, bold(13.0), ink(), w - 46.0);
            p.galley(r.left_top() + vec2(38.0, 11.0), g, ink());
            p.galley(r.left_top() + vec2(38.0, 30.0), hint, muted());
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}
