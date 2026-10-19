//! The Auto DJ on a big screen: a full-screen page for a wall or a TV that people can watch while the Auto DJ plays.
//! The 3D stage fills most of it, filmed by a camera that glides between views (from the back, the dance floor, the
//! side, above...) and cuts to a close shot on the drop; round it, what the Auto DJ is doing: the look and its colours,
//! why it was chosen, the tempo with the bar's beats, the music's energy, the lows / mids / highs it hears, the song and
//! its parts with the next drop counting down, what the AI is doing, and the last minute of sound and light along the
//! bottom. Opened from the Auto DJ screen's "Show on a big screen" button, the 3D stage window's big tile or the Window
//! menu; Esc (or the Leave button that shows when the mouse moves) comes back. It only looks: nothing on it changes the show, except Start when the Auto DJ is off.
//!
//! What it shows comes from `mothdmx_core::bigscreen` (the camera's `Director`, the cards' `Board`) and
//! `mothdmx_core::view3d` (the lights), which the web big screen (`mothdmx-web`, `/bigscreen`) draws too: change the
//! content there and both follow; change only the drawing here and keep `static/bigscreen.js` in step.

use super::assets::Art;
use super::autodj;
use super::modern as m;
use super::stage;
use super::theme::bold;
use super::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder};
use mothdmx_core::bigscreen::{self as bs, colours as c, Board, Director, Moment, Pill, SHOTS};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

const fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

const PAGE: Color32 = rgb(c::PAGE);
const CARD: Color32 = rgb(c::CARD);
const EDGE: Color32 = rgb(c::EDGE);
const TEXT: Color32 = rgb(c::TEXT);
const DIM: Color32 = rgb(c::DIM);
const FAINT: Color32 = rgb(c::FAINT);
const TRACK: Color32 = rgb(c::TRACK);
const CYAN: Color32 = rgb(c::CYAN);
const PINK: Color32 = rgb(c::PINK);
const AMBER: Color32 = rgb(c::AMBER);
const GREEN: Color32 = rgb(c::GREEN);
const LIVE: Color32 = rgb(c::LIVE);
/// How long the Leave button and the pointer stay after the mouse moves.
const POINTER_SECS: f64 = 3.0;

/// The big screen's own state.
#[derive(Default)]
pub struct BigScreen {
    pub on: bool,
    /// The window went full screen for it (put back on the way out).
    full: bool,
    /// The camera (egui time).
    director: Director,
    /// The mouse last moved (egui time).
    moved: f64,
    /// Lows / mids / highs as drawn (they rise at once and fall slowly).
    bands: [f32; 3],
}

impl BigScreen {
    pub fn new(on: bool) -> Self {
        BigScreen { on, ..Default::default() }
    }

    pub fn open(&mut self) {
        *self = BigScreen { on: true, ..Default::default() };
    }
}

/// The same big screen in this computer's web browser (`/bigscreen` on the phone remote's port), for a TV with a browser
/// or another screen; without the phone remote running, Setup at its Remote control page says how to switch it on.
pub fn open_in_browser(app: &mut App, ctx: &egui::Context) {
    match super::ribbon::web_url(app) {
        Some(url) => {
            let url = format!("{url}/bigscreen");
            app.status = format!("Opening {url} in your web browser");
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
        None => {
            super::ribbon::open_remote_setup(app);
            app.status = "The big screen in a browser comes from the phone remote: switch it on here, Save and start MothDMX again".into();
        }
    }
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

// ----------------------------------------------------------------- drawing helpers

/// One line of text, cut short with … when it is wider than `max_w`.
fn fit(p: &Painter, text: &str, font: egui::FontId, col: Color32, max_w: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, col);
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    p.layout_job(job)
}

/// Text placed by `align` at `at`, cut short at `max_w`; the rectangle it took.
fn text(p: &Painter, at: Pos2, align: Align2, s: &str, font: egui::FontId, col: Color32, max_w: f32) -> Rect {
    let g = fit(p, s, font, col, max_w);
    let r = align.anchor_size(at, g.size());
    p.galley(r.min, g, col);
    r
}

/// A small spaced-out capital label ("NOW PLAYING").
fn caps(p: &Painter, at: Pos2, align: Align2, s: &str, size: f32, col: Color32) -> Rect {
    let mut job = egui::text::LayoutJob::default();
    job.append(&s.to_uppercase(), 0.0, egui::TextFormat { font_id: bold(size), color: col, extra_letter_spacing: size * 0.14, ..Default::default() });
    let g = p.layout_job(job);
    let r = align.anchor_size(at, g.size());
    p.galley(r.min, g, col);
    r
}

/// A soft round glow: `col` in the middle fading to nothing at `radius`.
fn glow(p: &Painter, c: Pos2, radius: f32, col: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, col);
    let n = 64;
    for i in 0..=n {
        let a = i as f32 / n as f32 * TAU;
        mesh.colored_vertex(c + vec2(a.cos(), a.sin()) * radius, Color32::TRANSPARENT);
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.add(mesh);
}

/// Dark at one edge of `r` (the top when `from_top`) fading to nothing at the other.
fn shade(p: &Painter, r: Rect, a: f32, from_top: bool) {
    let dark = Color32::from_rgb(0x03, 0x05, 0x0A).gamma_multiply(a);
    let (top, bottom) = if from_top { (dark, Color32::TRANSPARENT) } else { (Color32::TRANSPARENT, dark) };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), top);
    mesh.colored_vertex(r.right_top(), top);
    mesh.colored_vertex(r.left_bottom(), bottom);
    mesh.colored_vertex(r.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    p.add(mesh);
}

/// A card: dark glass with a thin edge, and its title.
fn card(p: &Painter, r: Rect, title: &str, u: f32) -> Rect {
    p.rect(r, 14.0 * u, CARD, Stroke::new(1.0_f32, EDGE), StrokeKind::Inside);
    caps(p, r.left_top() + vec2(16.0 * u, 14.0 * u), Align2::LEFT_TOP, title, 11.5 * u, DIM);
    Rect::from_min_max(r.min + vec2(16.0 * u, 36.0 * u), r.max - vec2(16.0 * u, 14.0 * u))
}

/// A rounded label with a coloured dot.
fn pill(p: &Painter, at: Pos2, align: Align2, s: &str, col: Color32, lit: bool, u: f32) -> Rect {
    let font = bold(13.0 * u);
    let g = p.layout_no_wrap(s.to_string(), font, if lit { TEXT } else { FAINT });
    let size = vec2(g.size().x + 34.0 * u, 28.0 * u);
    let r = align.anchor_size(at, size);
    let fill = if lit { col.gamma_multiply(0.22) } else { Color32::from_rgb(0x10, 0x18, 0x28) };
    p.rect(r, size.y / 2.0, fill, Stroke::new(1.0_f32, if lit { col.gamma_multiply(0.8) } else { EDGE }), StrokeKind::Inside);
    p.circle_filled(pos2(r.left() + 14.0 * u, r.center().y), 4.5 * u, if lit { col } else { FAINT });
    p.galley(pos2(r.left() + 24.0 * u, r.center().y - g.size().y / 2.0), g, TEXT);
    r
}

fn pill_of(p: &Painter, at: Pos2, align: Align2, x: &Pill, u: f32) -> Rect {
    pill(p, at, align, &x.text, rgb(x.colour), x.lit, u)
}

/// An arc round `c` from `a0` turning `sweep` (radians, clockwise on screen from the right).
fn arc(c: Pos2, r: f32, a0: f32, sweep: f32) -> Vec<Pos2> {
    let n = ((sweep.abs() / TAU * 96.0).ceil() as usize).max(2);
    (0..=n).map(|i| a0 + sweep * i as f32 / n as f32).map(|a| c + vec2(a.cos(), a.sin()) * r).collect()
}

// ----------------------------------------------------------------- the page

/// The whole window while the big screen is on.
pub fn show(app: &mut App, ctx: &egui::Context) {
    let t = ctx.input(|i| i.time);
    let dt = ctx.input(|i| i.stable_dt);
    let b = &mut app.big;
    if !b.full && b.moved == 0.0 {
        // (a size given for screenshots keeps the window as it is)
        if std::env::var_os("MOTHDMX_SIZE").is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            b.full = true;
        }
        b.moved = t.max(1e-3);
    }
    let (esc, moved, left, right) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::Escape),
            i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed(),
            i.key_pressed(egui::Key::ArrowLeft),
            i.key_pressed(egui::Key::ArrowRight),
        )
    });
    if esc {
        leave(app, ctx);
        return;
    }
    if moved {
        b.moved = t;
    }
    if left || right {
        // the arrow keys change the view by hand
        b.director.step(t, if right { 1 } else { -1 });
    }
    let pointer = t - b.moved < POINTER_SECS;
    if !pointer {
        ctx.set_cursor_icon(egui::CursorIcon::None);
    }
    ctx.request_repaint();
    let mut start = false;
    let mut quit = false;
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(PAGE)).show(ctx, |ui| {
        let rect = ui.max_rect();
        let p = ui.painter_at(rect);
        let u = (rect.height() / 1000.0).min(rect.width() / 1700.0).clamp(0.55, 2.4);
        let pad = 22.0 * u;
        let e = app.rt.engine.lock().unwrap();
        let b = &mut app.big;
        let board = Board::of(&e);
        let flash = bs::beat_flash(&e);
        let palette: Vec<Color32> = board.palette.iter().map(|c| rgb(*c)).collect();

        // where everything goes
        let top = Rect::from_min_size(rect.min + vec2(pad, pad * 0.8), vec2(rect.width() - 2.0 * pad, 64.0 * u));
        let big = 1.5 * u;
        let board_h = autodj::wave_board_height(&e, big);
        let board_r = Rect::from_min_max(pos2(rect.left() + pad, rect.bottom() - pad - board_h), pos2(rect.right() - pad, rect.bottom() - pad));
        let mid = Rect::from_min_max(pos2(rect.left() + pad, top.bottom() + pad * 0.8), pos2(rect.right() - pad, board_r.top() - pad * 0.8));
        let side_w = (mid.width() * 0.27).clamp(300.0 * u, 520.0 * u);
        let stage_r = Rect::from_min_max(mid.min, pos2(mid.right() - side_w - pad, mid.bottom()));
        let side = Rect::from_min_max(pos2(stage_r.right() + pad, mid.top()), mid.max);

        // the room behind it all glows in the look's colours, a little brighter on the beat
        let energy = board.energy;
        let lift = 0.10 + 0.10 * energy + 0.08 * flash * energy;
        glow(&p, pos2(stage_r.center().x, stage_r.bottom()), stage_r.width() * 0.75, palette[0].gamma_multiply(lift));
        glow(&p, pos2(side.right(), side.top()), side.width() * 1.6, palette[1 % palette.len()].gamma_multiply(lift * 0.8));
        // a line along the top in the look's colours, flashing on the beat
        let mut mesh = egui::Mesh::default();
        let n = palette.len().max(2);
        let h = 3.0 * u;
        let bright = if board.playing { 0.35 + 0.65 * flash } else { 0.25 };
        for i in 0..n {
            let x = rect.left() + rect.width() * i as f32 / (n - 1) as f32;
            let c = palette[i % palette.len()].gamma_multiply(bright);
            let k = mesh.vertices.len() as u32;
            mesh.colored_vertex(pos2(x, rect.top()), c);
            mesh.colored_vertex(pos2(x, rect.top() + h), c);
            if i > 0 {
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(mesh);

        top_bar(&p, top, &board, &app.assets.art(ui.ctx(), Art::AppIcon), u, flash);

        // the stage, filmed by the camera
        let cam = b.director.direct(&e, t);
        p.rect_filled(stage_r, 14.0 * u, Color32::from_rgb(0x0A, 0x10, 0x1C));
        let sp = p.with_clip_rect(stage_r.shrink(1.0));
        stage::show_off(&sp, stage_r, &e, &mut app.assets, ui.ctx(), &cam, t as f32);
        let edge = if board.playing { lerp(EDGE, palette[0], 0.25 + 0.5 * flash * energy) } else { EDGE };
        p.rect_stroke(stage_r, 14.0 * u, Stroke::new(1.5_f32 * u.max(1.0), edge), StrokeKind::Inside);
        stage_overlay(&sp, stage_r, &board, SHOTS[b.director.shot].name, u, t);
        if !board.on {
            start = off_card(ui, stage_r, u);
        }

        // what it is doing, down the side
        b.bands = bs::smooth_levels(b.bands, board.listen.levels, dt);
        let mut y = side.top();
        let gap = 14.0 * u;
        let room = |y: f32, h: f32| y + h <= side.bottom() + 0.5;
        if room(y, 150.0 * u) {
            beat_card(&p, Rect::from_min_size(pos2(side.left(), y), vec2(side.width(), 150.0 * u)), &board, u, flash);
            y += 150.0 * u + gap;
        }
        if room(y, 140.0 * u) {
            listen_card(&p, Rect::from_min_size(pos2(side.left(), y), vec2(side.width(), 140.0 * u)), &board, b.bands, u);
            y += 140.0 * u + gap;
        }
        if room(y, 150.0 * u) {
            song_card(&p, Rect::from_min_size(pos2(side.left(), y), vec2(side.width(), 150.0 * u)), &board, u, t);
            y += 150.0 * u + gap;
        }
        if side.bottom() - y >= 110.0 * u {
            ai_card(&p, Rect::from_min_max(pos2(side.left(), y), side.max), &board, u, t);
        }

        // the last minute of sound and light
        let mut child = ui.new_child(UiBuilder::new().max_rect(board_r));
        autodj::wave_board(&mut child, &e, big);
        drop(e);

        if pointer {
            let r = Rect::from_min_size(pos2(rect.right() - pad - 230.0 * u, top.top() + 8.0 * u), vec2(230.0 * u, 46.0 * u));
            let resp = ui.interact(r, ui.id().with("leave-big-screen"), Sense::click());
            let fill = if resp.hovered() { Color32::from_rgb(0x24, 0x33, 0x4C) } else { Color32::from_rgb(0x16, 0x20, 0x33) };
            p.rect(r, r.height() / 2.0, fill, Stroke::new(1.0_f32, EDGE), StrokeKind::Inside);
            p.text(r.center(), Align2::CENTER_CENTER, "Leave full screen  ·  Esc", bold(14.0 * u), TEXT);
            quit = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        }
    });
    if start {
        app.start_autodj();
    }
    if quit {
        leave(app, ctx);
    }
}

/// Back to the Auto DJ screen, out of full screen.
fn leave(app: &mut App, ctx: &egui::Context) {
    if app.big.full {
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }
    app.big = BigScreen::default();
}

/// MothDMX and the location on the left, the song in the middle, the tempo and how long it has been on air on the
/// right.
fn top_bar(p: &Painter, r: Rect, b: &Board, icon: &egui::TextureHandle, u: f32, flash: f32) {
    let top = &b.top;
    let ic = Rect::from_min_size(pos2(r.left(), r.center().y - 24.0 * u), vec2(48.0 * u, 48.0 * u));
    p.image(icon.id(), ic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    let x = ic.right() + 14.0 * u;
    p.text(pos2(x, r.center().y - 2.0 * u), Align2::LEFT_BOTTOM, "MothDMX", bold(24.0 * u), TEXT);
    text(p, pos2(x, r.center().y + 2.0 * u), Align2::LEFT_TOP, &top.line, m::font(14.0 * u), DIM, r.width() * 0.22);

    // on air: a red dot that beats, and for how long
    let right = r.right();
    if let Some(secs) = top.on_air {
        let dot = pos2(right - 8.0 * u, r.center().y);
        let k = if b.playing { flash } else { 0.0 };
        p.circle_filled(dot, (6.0 + 3.0 * k) * u, LIVE.gamma_multiply(0.25 + 0.3 * k));
        p.circle_filled(dot, 5.0 * u, LIVE);
        let label = caps(p, pos2(dot.x - 16.0 * u, r.center().y - 2.0 * u), Align2::RIGHT_BOTTOM, top.air, 12.0 * u, LIVE);
        p.text(pos2(label.right(), r.center().y + 2.0 * u), Align2::RIGHT_TOP, bs::mmss(secs), bold(16.0 * u), TEXT);
    } else {
        caps(p, pos2(right, r.center().y), Align2::RIGHT_CENTER, "Auto DJ off", 12.0 * u, DIM);
    }

    // the song
    let c = r.center();
    let w = r.width() * 0.46;
    match &top.song {
        Some(s) => {
            caps(p, pos2(c.x, r.top() - 2.0 * u), Align2::CENTER_TOP, s.caption, 10.5 * u, CYAN);
            text(p, pos2(c.x, r.top() + 14.0 * u), Align2::CENTER_TOP, &s.title, bold(26.0 * u), TEXT, w);
            text(p, pos2(c.x, r.top() + 48.0 * u), Align2::CENTER_TOP, &s.sub, m::font(15.0 * u), DIM, w);
        }
        None => {
            text(p, pos2(c.x, c.y), Align2::CENTER_CENTER, top.idle, bold(24.0 * u), TEXT, w);
        }
    }
}

/// Over the stage: the look playing (name, colours, why), what is happening (drop, build-up, someone talking...) and,
/// small, where the camera is and the totals.
fn stage_overlay(p: &Painter, r: Rect, b: &Board, shot: &str, u: f32, t: f64) {
    let inner = r.shrink(22.0 * u);
    // the stage darkened behind the words, top and bottom, so they read over any look
    shade(p, Rect::from_min_max(r.min, pos2(r.right(), r.top() + 170.0 * u)), 0.72, true);
    shade(p, Rect::from_min_max(pos2(r.left(), r.bottom() - 60.0 * u), r.max), 0.65, false);
    if let Some(look) = &b.look {
        caps(p, inner.left_top(), Align2::LEFT_TOP, "The look", 11.0 * u, DIM);
        let nr = text(p, inner.left_top() + vec2(0.0, 18.0 * u), Align2::LEFT_TOP, &look.name, bold(34.0 * u), TEXT, inner.width() * 0.6);
        // its colours, and what is special about it
        let mut x = inner.left();
        let y = nr.bottom() + 16.0 * u;
        for c in &look.palette {
            p.circle_filled(pos2(x + 10.0 * u, y), 13.0 * u, rgb(*c).gamma_multiply(0.25));
            p.circle_filled(pos2(x + 10.0 * u, y), 9.0 * u, rgb(*c));
            x += 26.0 * u;
        }
        if !look.colours.is_empty() {
            x = text(p, pos2(x + 6.0 * u, y), Align2::LEFT_CENTER, &look.colours, m::font(14.0 * u), DIM, 260.0 * u).right() + 12.0 * u;
        }
        for tag in &look.tags {
            x = pill_of(p, pos2(x, y), Align2::LEFT_CENTER, tag, u).right() + 8.0 * u;
        }
        // why it was chosen
        if !look.why.is_empty() {
            text(p, pos2(inner.left(), y + 22.0 * u), Align2::LEFT_TOP, &look.why, m::font(13.5 * u), DIM, inner.width() * 0.6);
        }
    }
    // what it hears, at the top right
    if let Some(h) = &b.hears {
        let pr = pill_of(p, inner.right_top(), Align2::RIGHT_TOP, h, u);
        if let Some(s) = &b.section {
            pill_of(p, pos2(pr.left() - 8.0 * u, pr.top()), Align2::RIGHT_TOP, s, u);
        }
    }
    if let Some(mo) = &b.moment {
        moment(p, r, mo, u, t);
    }
    // small, along the bottom: the camera, and the totals
    text(p, inner.left_bottom(), Align2::LEFT_BOTTOM, &format!("3D view  ·  {shot}"), m::font(12.5 * u), DIM, inner.width() * 0.4);
    text(p, inner.right_bottom(), Align2::RIGHT_BOTTOM, &b.totals, m::font(12.5 * u), DIM, inner.width() * 0.55);
}

/// The big moments in the middle of the stage: the drop (a white flash and "DROP"), getting ready for it, the build-up.
fn moment(p: &Painter, r: Rect, mo: &Moment, u: f32, t: f64) {
    let c = r.center();
    match *mo {
        Moment::Drop { since } => {
            p.rect_filled(r, 14.0 * u, Color32::WHITE.gamma_multiply(0.30 * (-2.5 * since).exp()));
            let grow = 1.0 + 0.25 * (1.0 - since / 4.0);
            let fade = (1.0 - since / 4.0).clamp(0.0, 1.0);
            let shadow = Color32::BLACK.gamma_multiply(0.5 * fade);
            p.text(c + vec2(0.0, 4.0 * u), Align2::CENTER_CENTER, "DROP", bold(120.0 * u * grow), shadow);
            p.text(c, Align2::CENTER_CENTER, "DROP", bold(120.0 * u * grow), Color32::WHITE.gamma_multiply(fade));
        }
        Moment::Ready { beat } => {
            let k = 0.6 + 0.4 * ((t * 8.0).sin() as f32 * 0.5 + 0.5);
            caps(p, c, Align2::CENTER_CENTER, "Get ready", 44.0 * u, Color32::WHITE.gamma_multiply(k));
            for i in 0..4u8 {
                let at = c + vec2((i as f32 - 1.5) * 26.0 * u, 48.0 * u);
                p.circle_filled(at, 7.0 * u, if i <= beat { Color32::WHITE } else { Color32::WHITE.gamma_multiply(0.2) });
            }
        }
        Moment::Riser { fill } => {
            caps(p, c - vec2(0.0, 10.0 * u), Align2::CENTER_BOTTOM, "Building up", 30.0 * u, AMBER);
            let bar = Rect::from_center_size(c + vec2(0.0, 10.0 * u), vec2(260.0 * u, 8.0 * u));
            p.rect_filled(bar, 4.0 * u, Color32::WHITE.gamma_multiply(0.12));
            p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * fill, bar.height())), 4.0 * u, AMBER);
        }
        Moment::Flash { name, k } => {
            caps(p, pos2(c.x, r.top() + 30.0 * u), Align2::CENTER_TOP, name, 16.0 * u, Color32::WHITE.gamma_multiply(0.4 + 0.6 * k));
        }
    }
}

/// While the Auto DJ is off: a card in the middle of the stage with a Start button. True when it is pressed.
fn off_card(ui: &mut egui::Ui, stage_r: Rect, u: f32) -> bool {
    let p = ui.painter();
    let r = Rect::from_center_size(stage_r.center(), vec2(420.0 * u, 190.0 * u));
    p.rect(r, 18.0 * u, CARD.gamma_multiply(0.94), Stroke::new(1.0_f32, EDGE), StrokeKind::Inside);
    p.text(pos2(r.center().x, r.top() + 36.0 * u), Align2::CENTER_CENTER, "The Auto DJ is off", bold(24.0 * u), TEXT);
    p.text(pos2(r.center().x, r.top() + 66.0 * u), Align2::CENTER_CENTER, "Start it, then play some music", m::font(15.0 * u), DIM);
    let br = Rect::from_center_size(pos2(r.center().x, r.bottom() - 50.0 * u), vec2(220.0 * u, 54.0 * u));
    let resp = ui.interact(br, ui.id().with("big-screen-start"), Sense::click());
    let fill = if resp.hovered() { lerp(GREEN, Color32::WHITE, 0.12) } else { GREEN };
    ui.painter().rect_filled(br, br.height() / 2.0, fill);
    ui.painter().text(br.center(), Align2::CENTER_CENTER, "▶  Start Auto DJ", bold(18.0 * u), Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The tempo (big), the four beats of the bar, and the music's energy as a dial.
fn beat_card(p: &Painter, r: Rect, b: &Board, u: f32, flash: f32) {
    let tp = &b.tempo;
    let body = card(p, r, "Tempo & energy", u);
    let half = body.width() * 0.52;
    let nr = p.text(pos2(body.left(), body.top() + 2.0 * u), Align2::LEFT_TOP, &tp.bpm, bold(54.0 * u), TEXT);
    p.text(pos2(nr.right() + 6.0 * u, nr.bottom() - 10.0 * u), Align2::LEFT_BOTTOM, "BPM", bold(15.0 * u), DIM);
    // the bar: the beat it is on lit, the first beat bigger
    for i in 0..4u8 {
        let at = pos2(body.left() + 9.0 * u + i as f32 * 28.0 * u, body.bottom() - 12.0 * u);
        let on = b.playing && i == tp.beat;
        let size = if i == 0 { 9.0 } else { 7.0 } * u;
        if on {
            p.circle_filled(at, size + 6.0 * u * flash, CYAN.gamma_multiply(0.3 * flash));
        }
        p.circle_filled(at, size, if on { lerp(CYAN, Color32::WHITE, flash * 0.6) } else { TRACK });
    }
    if !tp.note.is_empty() {
        p.text(pos2(body.left() + 124.0 * u, body.bottom() - 12.0 * u), Align2::LEFT_CENTER, tp.note, m::font(12.0 * u), DIM);
    }
    // the energy dial
    let dial = Rect::from_min_max(pos2(body.left() + half, body.top() - 4.0 * u), body.max);
    let rad = (dial.width().min(dial.height() * 1.25) / 2.0 - 8.0 * u).max(10.0);
    let c = pos2(dial.center().x, dial.top() + rad + 8.0 * u);
    let (a0, sweep) = (PI * 0.75, PI * 1.5);
    let w = 10.0 * u;
    p.add(egui::Shape::line(arc(c, rad, a0, sweep), Stroke::new(w, TRACK)));
    let v = tp.energy;
    // in pieces from cyan to pink
    let n = (v * 40.0).ceil() as usize;
    for i in 0..n {
        let f0 = i as f32 / 40.0;
        let f1 = ((i + 1) as f32 / 40.0).min(v);
        let col = lerp(CYAN, PINK, (f0 + f1) / 2.0);
        p.add(egui::Shape::line(arc(c, rad, a0 + sweep * f0, sweep * (f1 - f0) + 0.01), Stroke::new(w, col)));
    }
    if v > 0.0 {
        let tip = a0 + sweep * v;
        let at = c + vec2(tip.cos(), tip.sin()) * rad;
        p.circle_filled(at, w * 0.5 + 3.0 * u * flash, lerp(CYAN, PINK, v));
    }
    p.text(c, Align2::CENTER_CENTER, format!("{}", (v * 100.0).round()), bold(28.0 * u), TEXT);
    caps(p, c + vec2(0.0, rad * 0.62), Align2::CENTER_CENTER, tp.word, 10.5 * u, DIM);
}

/// What it listens to and what it hears: music / talking / quiet, and the lows, mids and highs as bars.
fn listen_card(p: &Painter, r: Rect, b: &Board, bands: [f32; 3], u: f32) {
    let body = card(p, r, "Listening", u);
    text(p, pos2(r.right() - 16.0 * u, r.top() + 14.0 * u), Align2::RIGHT_TOP, &b.listen.source, m::font(12.0 * u), DIM, r.width() * 0.55);
    let mut x = body.left();
    for h in &b.listen.heard {
        x = pill_of(p, pos2(x, body.top() + 2.0 * u), Align2::LEFT_TOP, h, u).right() + 8.0 * u;
    }
    let y0 = body.top() + 42.0 * u;
    let row = ((body.bottom() - y0) / 3.0).max(8.0);
    for (i, (name, col)) in c::BANDS.iter().enumerate() {
        let col = rgb(*col);
        let y = y0 + row * (i as f32 + 0.5);
        p.text(pos2(body.left(), y), Align2::LEFT_CENTER, *name, m::font(12.5 * u), DIM);
        let bar = Rect::from_min_max(pos2(body.left() + 54.0 * u, y - 4.0 * u), pos2(body.right(), y + 4.0 * u));
        p.rect_filled(bar, 4.0 * u, TRACK);
        let v = bands[i].clamp(0.0, 1.0);
        if v > 0.005 {
            let fill = Rect::from_min_size(bar.min, vec2(bar.width() * v, bar.height()));
            p.rect_filled(fill.expand(3.0 * u), 7.0 * u, col.gamma_multiply(0.18));
            p.rect_filled(fill, 4.0 * u, col);
        }
    }
}

/// The song's parts on a strip with where it is now, and what comes next (the drop counting down).
fn song_card(p: &Painter, r: Rect, b: &Board, u: f32, t: f64) {
    let s = &b.song;
    let body = card(p, r, "The song", u);
    if !s.time.is_empty() {
        p.text(pos2(r.right() - 16.0 * u, r.top() + 14.0 * u), Align2::RIGHT_TOP, &s.time, m::font(12.0 * u), DIM);
    }
    if s.parts.is_empty() {
        let g = p.layout(s.line.to_string(), m::font(14.0 * u), DIM, body.width());
        let below = body.top() + 4.0 * u + g.size().y + 12.0 * u;
        p.galley(body.left_top() + vec2(0.0, 4.0 * u), g, DIM);
        // where it is in the music by ear: the part it hears and for how long
        if let Some(h) = &s.heard {
            let pr = pill_of(p, pos2(body.left(), below), Align2::LEFT_TOP, h, u);
            if !s.heard_for.is_empty() {
                p.text(pos2(pr.right() + 10.0 * u, pr.center().y), Align2::LEFT_CENTER, &s.heard_for, m::font(13.5 * u), DIM);
            }
            if !s.drops.is_empty() {
                p.text(pos2(body.right(), pr.center().y), Align2::RIGHT_CENTER, &s.drops, bold(13.5 * u), PINK);
            }
        }
        if !s.summary.is_empty() {
            text(p, pos2(body.left(), body.bottom()), Align2::LEFT_BOTTOM, &s.summary, m::font(12.5 * u), FAINT, body.width());
        }
        return;
    }
    let strip = Rect::from_min_size(body.left_top() + vec2(0.0, 4.0 * u), vec2(body.width(), 34.0 * u));
    let x = |at: f64| strip.left() + strip.width() * (at / s.length).clamp(0.0, 1.0) as f32;
    for part in &s.parts {
        let seg = Rect::from_x_y_ranges(x(part.at) + 1.0..=x(part.end) - 1.0, strip.y_range());
        if seg.width() <= 0.0 {
            continue;
        }
        let col = lerp(rgb(c::CALM_PART), PINK, part.energy);
        p.rect_filled(seg, 5.0 * u, col.gamma_multiply(if part.now { 0.95 } else { 0.4 }));
        let g = p.layout_no_wrap(part.name.clone(), bold(11.5 * u), Color32::WHITE);
        if g.size().x + 8.0 * u < seg.width() {
            p.galley(seg.center() - g.size() / 2.0, g, Color32::WHITE);
        }
    }
    if let Some(at) = s.at {
        let nx = x(at);
        p.line_segment([pos2(nx, strip.top() - 4.0 * u), pos2(nx, strip.bottom() + 4.0 * u)], Stroke::new(2.5_f32 * u, Color32::WHITE));
    }
    // what is now, and next
    let y = strip.bottom() + 14.0 * u;
    if !s.now.is_empty() {
        p.text(pos2(body.left(), y), Align2::LEFT_TOP, &s.now, bold(15.0 * u), TEXT);
    }
    if s.next_is_drop {
        let k = if s.drop_soon { 0.6 + 0.4 * ((t * 6.0).sin() as f32 * 0.5 + 0.5) } else { 1.0 };
        p.text(pos2(body.right(), y), Align2::RIGHT_TOP, &s.next, bold(15.0 * u), PINK.gamma_multiply(k));
    } else if !s.next.is_empty() {
        p.text(pos2(body.right(), y), Align2::RIGHT_TOP, &s.next, m::font(14.0 * u), DIM);
    }
    text(p, pos2(body.left(), body.bottom()), Align2::LEFT_BOTTOM, s.from, m::font(12.0 * u), FAINT, body.width());
}

/// What the AI does for the show: now, and its last steps.
fn ai_card(p: &Painter, r: Rect, b: &Board, u: f32, t: f64) {
    let ai = &b.ai;
    let body = card(p, r, "AI at work", u);
    if !ai.totals.is_empty() {
        p.text(pos2(r.right() - 16.0 * u, r.top() + 14.0 * u), Align2::RIGHT_TOP, &ai.totals, m::font(12.0 * u), DIM);
    }
    let mut y = body.top() + 2.0 * u;
    match &ai.now {
        Some(what) => {
            // three dots taking turns
            for i in 0..3 {
                let k = ((t * 4.0 - i as f64 * 0.7).sin() * 0.5 + 0.5) as f32;
                p.circle_filled(pos2(body.left() + 6.0 * u + i as f32 * 12.0 * u, y + 10.0 * u), 4.0 * u, lerp(TRACK, CYAN, k));
            }
            text(p, pos2(body.left() + 44.0 * u, y + 10.0 * u), Align2::LEFT_CENTER, what, bold(15.0 * u), TEXT, body.width() - 44.0 * u);
        }
        None if ai.none => {
            let g = p.layout("No AI set up: every look is designed right here, live, from what it hears.".to_string(), m::font(14.0 * u), DIM, body.width());
            p.galley(pos2(body.left(), y), g, DIM);
            return;
        }
        None => {
            text(p, pos2(body.left(), y + 10.0 * u), Align2::LEFT_CENTER, &ai.idle, m::font(14.0 * u), DIM, body.width());
        }
    }
    y += 34.0 * u;
    for ev in &ai.steps {
        if y + 40.0 * u > body.bottom() {
            break;
        }
        p.circle_filled(pos2(body.left() + 5.0 * u, y + 9.0 * u), 4.5 * u, rgb(ev.colour));
        let ar = p.text(pos2(body.right(), y + 9.0 * u), Align2::RIGHT_CENTER, &ev.ago, m::font(11.5 * u), FAINT);
        text(p, pos2(body.left() + 18.0 * u, y + 9.0 * u), Align2::LEFT_CENTER, &ev.text, bold(13.5 * u), TEXT, ar.left() - body.left() - 28.0 * u);
        if !ev.why.is_empty() {
            text(p, pos2(body.left() + 18.0 * u, y + 20.0 * u), Align2::LEFT_TOP, &ev.why, m::font(12.0 * u), DIM, body.width() - 18.0 * u);
        }
        y += 44.0 * u;
    }
}
