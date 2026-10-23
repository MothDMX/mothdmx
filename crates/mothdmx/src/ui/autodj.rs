//! Auto DJ: MothDMX's sound to light, for a party at home. One big Start button: it listens to the music (this
//! computer's own sound, or a microphone for music that plays somewhere else), finds the beat and plays a light show on
//! every light — moving heads hanging from the ceiling or standing on tables, PARs washing the walls. It goes big on
//! the drops, calms down when someone talks and glows softly when the music stops. With AI set up it asks, from the
//! song's name only, how to light each song. Underneath: `mothdmx_core::autodj` (the show), `music` (listening),
//! `sound` (the audio), `songs` (what the AI says).

use super::assets::Art;
use super::modern as m;
use super::theme::*;
use super::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle, Ui};
use mothdmx_core::autodj::{self as dj, Colours, HeadSpeed, LookKind, MachineUse, Mode, MusicType, Role, StrobeUse, Style, WhenQuiet, WhenTalk};
use mothdmx_core::engine::Engine;
use mothdmx_core::music::Heard;
use mothdmx_core::sequence::Sequence;
use mothdmx_core::sound::Listen;
use mothdmx_core::wave::Keep;
use std::time::Duration;

mod sound;
mod theme;

/// Behind the lights in the pictures.
const STAGE: Color32 = Color32::from_rgb(0x1A, 0x23, 0x36);
const GO: Color32 = Color32::from_rgb(0x2E, 0xA0, 0x5A);
const STOP: Color32 = Color32::from_rgb(0xE0, 0x3A, 0x2F);
/// Two columns of cards from this width.
const TWO_COLUMNS: f32 = 860.0;

/// The screen's own state.
#[derive(Default)]
pub struct DjPanel {
    /// Why it can't listen (from the last start).
    pub error: Option<String>,
    /// The microphones (looked up once).
    mics: Option<Vec<String>>,
    /// The song being typed in.
    song: String,
    /// A moment picked on the timeline, to keep as a scene or a button.
    keep: Option<Kept>,
    /// The party theme card: the words for the AI, the name to keep a changed theme under, the colour picker open, and
    /// the words box to be focused.
    theme_words: String,
    theme_name: String,
    theme_add: bool,
    theme_focus: bool,
    /// The sound check in "What it listens to".
    check: sound::CheckPanel,
}

/// A moment picked on the timeline.
struct Kept {
    /// When (engine clock).
    at: f64,
    how: Keep,
    name: String,
    /// The name was typed (picking another moment keeps it).
    typed: bool,
}

/// What the cards asked for that needs the whole app.
#[derive(Default)]
struct Act {
    start: bool,
    stop: bool,
    relisten: bool,
    open_ai: bool,
    open_stage: bool,
    add_lights: bool,
    /// A moment kept from the timeline: the scene, and whether it goes on a button.
    save: Option<(Sequence, bool)>,
}

pub fn panel(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    ctx.request_repaint_after(Duration::from_millis(33));
    let t = ctx.input(|i| i.time);
    let mut big = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Auto DJ").font(bold(22.0)).color(ink()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            big = big_screen_button(ui)
                .on_hover_text("Full screen for a TV or a wall people can watch: the 3D stage filmed from moving angles, the music, the song and what the Auto DJ does. Press Esc to come back.")
                .clicked();
        });
    });
    m::hint(
        ui,
        "Plays a light show to whatever music is on: it listens, finds the beat and changes the lights with the song. Big on the drops, calm when someone talks, a soft glow when the music stops.",
    );
    ui.add_space(6.0);
    if big {
        app.big.open();
    }
    if app.dj.mics.is_none() {
        app.dj.mics = Some(mothdmx_core::sound::input_devices());
    }
    let ai_ready = app.ai.settings.ready();
    let listening_err = app.rt.sound.last_error.lock().unwrap().clone();
    let sources = app.rt.sound.check();
    let mut act = Act::default();
    {
        let mut e = app.rt.engine.lock().unwrap();
        if app.dj.check.tick(!sources.is_empty(), &e.show.autodj.listen) {
            app.dj.mics = None;
        }
        let start_err = app.dj.error.clone().or(listening_err.clone());
        let dp = &mut app.dj;
        let assets = &mut app.assets;
        if e.show.patch.is_empty() {
            m::card(ui, true, |ui| {
                m::hint(ui, "No lights yet. Add your lights first; then the Auto DJ plays its show on all of them.");
                act.add_lights = m::action(ui, "Add lights…", true).clicked();
            });
        }
        let error = dp.error.clone().or(listening_err).filter(|_| e.autodj.on);
        super::stage::held_notice(ui, &mut e);
        status(ui, &mut e, assets, dp, error.as_deref(), t, &mut act);
        ui.add_space(4.0);
        theme::theme_card(ui, &mut e, assets, dp, ai_ready, &mut act);
        ui.add_space(4.0);
        kept_card(ui, &mut e);
        ui.add_space(4.0);
        effects_card(ui, &mut e);
        ui.add_space(4.0);
        ai_card(ui, &mut e, ai_ready, &mut act);
        ui.add_space(4.0);
        if ui.available_width() >= TWO_COLUMNS {
            ui.columns(2, |c| {
                for col in c.iter_mut() {
                    col.spacing_mut().item_spacing = vec2(8.0, 10.0);
                }
                listen_card(&mut c[0], &mut e, assets, dp, &sources, start_err.as_deref(), &mut act);
                music_card(&mut c[0], &mut e);
                song_card(&mut c[0], &mut e, dp, ai_ready, &mut act);
                quiet_card(&mut c[0], &mut e, assets);
                style_card(&mut c[1], &mut e, assets);
                colours_card(&mut c[1], &mut e);
                lights_card(&mut c[1], &mut e, assets, ai_ready, &mut act);
            });
        } else {
            ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
            listen_card(ui, &mut e, assets, dp, &sources, start_err.as_deref(), &mut act);
            music_card(ui, &mut e);
            style_card(ui, &mut e, assets);
            song_card(ui, &mut e, dp, ai_ready, &mut act);
            quiet_card(ui, &mut e, assets);
            colours_card(ui, &mut e);
            lights_card(ui, &mut e, assets, ai_ready, &mut act);
        }
    }
    if act.start {
        app.start_autodj();
    }
    if act.stop {
        app.stop_autodj();
    }
    if act.relisten && app.rt.sound.running() {
        app.dj.error = app.rt.sound.restart(&app.rt.engine).err();
    }
    if act.open_ai {
        app.w.ai.open = true;
    }
    if act.open_stage {
        app.w.stage.open = true;
    }
    if act.add_lights {
        app.w.addfix.open = true;
    }
    if let Some((seq, to_button)) = act.save.take() {
        let mut e = app.rt.engine.lock().unwrap();
        let said = keep_scene(&mut e, &mut app.st, seq, to_button);
        drop(e);
        app.status = said;
    }
}

/// Puts a moment kept from the timeline in the show: a scene, or a free override button (the button's own scene
/// "Button n: name", as "Record what's set now" makes it). What happened, for the status line.
fn keep_scene(e: &mut Engine, st: &mut super::windows::WindowStates, mut seq: Sequence, to_button: bool) -> String {
    let base = if seq.name.trim().is_empty() { "Party moment".to_string() } else { seq.name.trim().to_string() };
    if to_button {
        super::overrides::ensure_buttons(e, st);
        let Some(i) = e.show.buttons.iter().position(|b| b.sequence.is_none() && b.label.trim().is_empty()) else {
            return "Every override button is in use: clear one on the Buttons screen first.".into();
        };
        seq.name = format!("Button {}: {base}", i + 1);
        e.show.sequences.push(seq);
        e.show.buttons[i].sequence = Some(e.show.sequences.len() - 1);
        e.show.buttons[i].label = base.clone();
        let page = i / super::overrides::PER_PAGE + 1;
        format!("\"{base}\" is on button {} (Buttons screen, page {page}): press it to bring that look back.", i + 1)
    } else {
        // a name of its own
        let mut name = base.clone();
        let mut k = 2;
        while e.show.sequences.iter().any(|q| q.name == name) {
            name = format!("{base} {k}");
            k += 1;
        }
        seq.name = name.clone();
        e.show.sequences.push(seq);
        format!("Saved the scene \"{name}\": tap it on the Live screen, or put it in a show.")
    }
}

// ----------------------------------------------------------------- drawing helpers

/// A built-in picture, scaled into `r`.
fn art(p: &egui::Painter, r: Rect, tex: &TextureHandle) {
    let [w, h] = tex.size();
    let k = (r.width() / w as f32).min(r.height() / h as f32);
    p.image(tex.id(), Rect::from_center_size(r.center(), vec2(w as f32 * k, h as f32 * k)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

fn col(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// A picture tile to choose something: picture, name and a line under it; outlined when chosen.
fn pic_tile(ui: &mut Ui, tex: &TextureHandle, label: &str, sub: &str, on: bool, w: f32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 112.0), Sense::click());
    let (fill, stroke) = if on {
        (accent_soft(), Stroke::new(2.5_f32, m::ACCENT))
    } else if resp.hovered() {
        (accent_soft(), Stroke::new(1.0_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    let p = ui.painter();
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    art(p, Rect::from_min_max(r.min + vec2(8.0, 7.0), pos2(r.right() - 8.0, r.top() + 58.0)), tex);
    if on {
        p.circle_filled(r.right_top() + vec2(-10.0, 10.0), 5.0, GO);
    }
    p.text(pos2(r.center().x, r.top() + 70.0), Align2::CENTER_CENTER, label, bold(13.0), ink());
    let g = p.layout(sub.to_string(), m::font(10.5), muted(), r.width() - 12.0);
    let rows = g.rows.len();
    if rows <= 2 {
        ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.top() + 80.0), g, muted());
    } else {
        let g = m::clipped(ui, sub, m::font(10.5), muted(), r.width() - 12.0);
        ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.top() + 82.0), g, muted());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The width of `n` tiles side by side across the card, or fewer to a row (they wrap) when it is narrow.
fn tile_w(ui: &Ui, n: usize) -> f32 {
    let avail = ui.available_width();
    let per_row = n.min((((avail + 8.0) / (112.0 + 8.0)) as usize).max(1));
    ((avail - 8.0 * (per_row as f32 - 1.0)) / per_row as f32 - 0.5).max(96.0)
}

/// A level bar (0-1) with a name on the left.
fn meter(ui: &mut Ui, name: &str, v: f32, from: Color32, to: Color32) {
    ui.horizontal(|ui| {
        ui.add_sized(vec2(56.0, 18.0), egui::Label::new(egui::RichText::new(name).size(12.0).color(muted())));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(260.0), 12.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 6.0, track());
        let v = v.clamp(0.0, 1.0);
        if v > 0.0 {
            let fill = Rect::from_min_max(r.min, pos2(r.left() + r.width() * v, r.bottom()));
            let c = lerp_col(from, to, v);
            p.rect_filled(fill, 6.0, c);
        }
    });
}

fn lerp_col(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Round colour swatches in a row.
fn swatches(ui: &mut Ui, colours: &[[u8; 3]], size: f32) {
    if colours.is_empty() {
        return;
    }
    let (r, _) = ui.allocate_exact_size(vec2(colours.len() as f32 * (size + 4.0), size), Sense::hover());
    for (i, c) in colours.iter().enumerate() {
        let ctr = pos2(r.left() + size / 2.0 + i as f32 * (size + 4.0), r.center().y);
        ui.painter().circle(ctr, size / 2.0, col(*c), Stroke::new(1.0_f32, card_border()));
    }
}

/// A small status chip with a picture: lit when on.
fn chip(ui: &mut Ui, tex: &TextureHandle, text: &str, on: bool) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), bold(12.0), ink());
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 44.0, 30.0), Sense::hover());
    let p = ui.painter();
    let (fill, stroke, fg) = if on { (m::ACCENT, m::ACCENT, Color32::WHITE) } else { (track_off(), card_border(), faint()) };
    p.rect(r, 15.0, fill, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
    let pic = Rect::from_center_size(pos2(r.left() + 17.0, r.center().y), vec2(22.0, 22.0));
    if on {
        p.circle_filled(pic.center(), 12.0, Color32::WHITE);
    }
    art(p, pic, tex);
    p.text(pos2(r.left() + 33.0, r.center().y), Align2::LEFT_CENTER, text, bold(12.0), fg);
    resp
}

// ----------------------------------------------------------------- the status bar

/// The big Start / Stop button: the Auto DJ's picture, what it does.
fn start_button(ui: &mut Ui, tex: &TextureHandle, on: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(190.0, 156.0), Sense::click());
    let base = if on { STOP } else { GO };
    let fill = if resp.is_pointer_button_down_on() {
        lerp_col(base, Color32::BLACK, 0.2)
    } else if resp.hovered() {
        lerp_col(base, Color32::WHITE, 0.12)
    } else {
        base
    };
    let p = ui.painter();
    p.add(egui::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 80) }.as_shape(r, 16.0));
    p.rect(r, 16.0, fill, Stroke::new(1.0_f32, fill), StrokeKind::Inside);
    let pic = Rect::from_min_max(r.min + vec2(14.0, 10.0), pos2(r.right() - 14.0, r.top() + 104.0));
    p.circle_filled(pic.center(), 50.0, Color32::from_rgba_unmultiplied(255, 255, 255, 230));
    art(p, pic.shrink(6.0), tex);
    p.text(pos2(r.center().x, r.top() + 122.0), Align2::CENTER_CENTER, if on { "Stop Auto DJ" } else { "Start Auto DJ" }, bold(17.0), Color32::WHITE);
    p.text(pos2(r.center().x, r.top() + 142.0), Align2::CENTER_CENTER, if on { "back to the show" } else { "listens and plays" }, m::font(11.5), Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// "Show on a big screen": a dark button with a full-screen sign, glowing in the stage's colours.
fn big_screen_button(ui: &mut Ui) -> Response {
    let font = bold(13.5);
    let g = ui.painter().layout_no_wrap("Show on a big screen".to_string(), font, Color32::WHITE);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 56.0, 36.0), Sense::click());
    let p = ui.painter();
    let fill = if resp.is_pointer_button_down_on() {
        lerp_col(STAGE, Color32::BLACK, 0.3)
    } else if resp.hovered() {
        lerp_col(STAGE, m::ACCENT, 0.25)
    } else {
        STAGE
    };
    p.rect(r, 18.0, fill, Stroke::new(1.5_f32, m::ACCENT), StrokeKind::Inside);
    // four corners: full screen
    let c = pos2(r.left() + 22.0, r.center().y);
    let (h, k) = (7.0, 4.0);
    let s = Stroke::new(2.0_f32, Color32::from_rgb(0x6F, 0xD6, 0xF5));
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let corner = c + vec2(dx * h, dy * h);
        p.line_segment([corner, corner - vec2(dx * k, 0.0)], s);
        p.line_segment([corner, corner - vec2(0.0, dy * k)], s);
    }
    p.galley(pos2(r.left() + 40.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What the Auto DJ does now, in a big line.
fn headline(e: &Engine) -> String {
    let a = &e.autodj;
    if !a.on {
        return "Press Start, then play some music".into();
    }
    if a.paused {
        return "Paused: your lights follow the show".into();
    }
    match a.mode {
        Mode::Music if e.show.autodj.music.set() => format!("Dancing to {} · {} BPM", e.show.autodj.music.name(), a.bpm.round()),
        Mode::Music => format!("Dancing to the music · {} BPM", a.bpm.round()),
        Mode::Talk => "Someone's talking: calm light".into(),
        Mode::Quiet => "The music stopped: soft light".into(),
        Mode::Waiting => "Not listening: soft light (tap the beat to play)".into(),
    }
}

fn status(ui: &mut Ui, e: &mut Engine, assets: &mut super::assets::Assets, dp: &mut DjPanel, error: Option<&str>, t: f64, act: &mut Act) {
    let ctx = ui.ctx().clone();
    let on = e.autodj.on;
    let playing = e.autodj.playing();
    m::card_lit(ui, true, playing, |ui| {
        let narrow = ui.available_width() < 600.0;
        let mut body = |ui: &mut Ui| {
            let big = assets.art(&ctx, Art::DjBig);
            if start_button(ui, &big, on).clicked() {
                if on {
                    act.stop = true;
                } else {
                    act.start = true;
                }
            }
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(headline(e)).font(bold(18.0)).color(ink())).wrap());
                    if playing {
                        // the beat: a dot that flashes on every beat
                        let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                        let k = (-6.0 * (e.autodj.beats - e.autodj.beats.floor())).exp() as f32;
                        ui.painter().circle_filled(r.center(), 6.0 + 3.0 * k, lerp_col(track(), m::ACCENT, k));
                    }
                });
                if on {
                    let clock = e.clock();
                    let part = e.autodj.section_now(clock).map(|x| x.1.to_string());
                    let look = &e.autodj.look;
                    let kept = e.autodj.kept_now().and_then(|(q, _)| e.show.sequences.get(q)).map(|q| q.name.clone());
                    ui.horizontal_wrapped(|ui| {
                        if let Some(name) = kept {
                            ui.label(egui::RichText::new(format!("Now: your kept moment \"{name}\", until the end of the phrase")).size(13.0).color(muted()));
                            return;
                        }
                        if look.kind == LookKind::Blast {
                            chip(ui, &assets.art(&ctx, Art::DjDrop), "Drop!", (t * 6.0).sin() > -0.3);
                        } else {
                            let mut txt = format!("Now: {}", look.name());
                            if !look.colours_text().is_empty() {
                                txt.push_str(&format!(" · {}", look.colours_text()));
                            }
                            ui.label(egui::RichText::new(txt).size(13.0).color(muted()));
                        }
                        swatches(ui, &look.palette, 18.0);
                        if let Some(th) = &e.show.autodj.theme {
                            theme::theme_chip(ui, assets, th);
                        }
                        if look.from_ai {
                            badge(ui, "AI look").on_hover_text("The AI designed this look for this song");
                        }
                        if let Some(at) = look.remembered {
                            badge(ui, "Your moment").on_hover_text(format!(
                                "You loved this look at {} in this song, so it came back at the same moment",
                                dj::memory::mmss(at)
                            ));
                        }
                        if let Some(p) = part {
                            ui.label(egui::RichText::new(format!("· {p}")).size(12.0).color(muted()));
                        }
                    });
                }
                // what it hears
                let listening = e.hearing_live();
                let heard = e.hearing.heard;
                ui.horizontal_wrapped(|ui| {
                    chip(ui, &assets.art(&ctx, Art::DjMusic), "Music", listening && heard == Heard::Music);
                    chip(ui, &assets.art(&ctx, Art::DjTalk), "Talking", listening && heard == Heard::Talk);
                    chip(ui, &assets.art(&ctx, Art::DjQuiet), "Quiet", listening && heard == Heard::Quiet);
                    let src = match &e.listening {
                        Some(s) if listening => format!("Listening to {s}"),
                        _ if on => "Not listening".into(),
                        _ => "Off".into(),
                    };
                    ui.label(egui::RichText::new(src).size(12.0).color(muted()));
                });
                meter(ui, "Sound", if listening { e.hearing.level } else { 0.0 }, Color32::from_rgb(0x2E, 0xA0, 0x5A), Color32::from_rgb(0xF0, 0x8A, 0x00));
                meter(ui, "Energy", if on { e.autodj.energy } else { 0.0 }, Color32::from_rgb(0x2B, 0xA8, 0xD8), Color32::from_rgb(0xFF, 0x3D, 0x8B));
                if let Some(err) = error {
                    let tip = if err.to_lowercase().contains("microphone") || err.to_lowercase().contains("line-in") {
                        " Plug a microphone in, or choose This computer below."
                    } else {
                        " Choose another source below, or tap the beat."
                    };
                    ui.add(egui::Label::new(egui::RichText::new(format!("{err}.{tip}")).size(12.0).color(m::CHANGED)).wrap());
                }
            });
        };
        if narrow {
            ui.vertical(|ui| body(ui));
        } else {
            ui.horizontal_top(|ui| body(ui));
        }
        if let Some(at) = timeline(ui, e, dp.keep.as_ref()) {
            match &mut dp.keep {
                Some(k) => {
                    k.at = at;
                    if !k.typed {
                        k.name = moment_name(e, at);
                    }
                }
                None => dp.keep = Some(Kept { at, how: Keep::Moment, name: moment_name(e, at), typed: false }),
            }
        }
        keep_panel(ui, e, dp, act);
        lights_now(ui, e);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            // teach it what you like: more of what is loved, less of what isn't
            let can_vote = !e.autodj.vote_keys().is_empty();
            if vote_button(ui, true, can_vote).on_hover_text("Love it: more like this from now on (this look also stays a bit longer)").clicked() {
                let _ = e.autodj_vote(true);
            }
            if vote_button(ui, false, can_vote).on_hover_text("Not this one: something else now, and less like it from now on").clicked() {
                let _ = e.autodj_vote(false);
            }
            ui.add_space(6.0);
            if m::action_on(ui, "Change it up", true, on).on_hover_text("A new look and new colours now (without learning anything)").clicked() {
                e.autodj_next();
            }
            if m::action_on(ui, "Tap the beat", false, on)
                .on_hover_text("Tap along to the music: three taps set the tempo (for music it can't hear), and every tap puts the beat back in place")
                .clicked()
            {
                e.manual_beat();
            }
            ui.add_space(6.0);
            for (txt, mul, tip) in [
                ("½ speed", 0.5, "It hears the beat twice as fast as it is: go at half"),
                ("Normal", 1.0, "The beat as it hears it"),
                ("2× speed", 2.0, "It hears the beat half as fast as it is: go at double"),
            ] {
                if m::pill_on(ui, txt, e.autodj.tempo_mul == mul, 0.0, on).on_hover_text(tip).clicked() {
                    e.autodj.tempo_mul = mul;
                }
            }
            ui.add_space(6.0);
            let paused = e.autodj.paused;
            if m::pill_on(ui, if paused { "Paused" } else { "Pause" }, paused, 0.0, on)
                .on_hover_text("Let the lights follow your show for a moment; the Auto DJ keeps listening")
                .clicked()
            {
                e.autodj.paused = !paused;
            }
        });
        if let Some((msg, at)) = &e.autodj.vote_note {
            if e.clock() - at < 5.0 {
                ui.label(egui::RichText::new(msg).size(12.5).color(accent_dark()));
            }
        }
    });
}

// ----------------------------------------------------------------- the timeline

/// The waveform's colours: lows (kick, bass), mids (voices, instruments), highs (hats).
const LOWS: [f32; 3] = [255.0, 50.0, 140.0];
const MIDS: [f32; 3] = [255.0, 196.0, 60.0];
const HIGHS: [f32; 3] = [40.0, 214.0, 255.0];
/// A light that is off, in the light rows.
const LIGHT_OFF: Color32 = Color32::from_rgb(0x26, 0x30, 0x45);
const SOFT: Color32 = Color32::from_rgb(0x8E, 0x9A, 0xB4);

/// The columns of the waveform: the slices that fall in each, added up.
#[derive(Clone, Copy, Default)]
struct Bucket {
    n: u32,
    /// The loudest slice's loudness (RMS), and all of them added up (the average is drawn).
    loud: f32,
    rms: f32,
    colour: [f32; 3],
    beat: Option<u8>,
    drop: bool,
    talk: u32,
    quiet: u32,
    /// The last slice in it (for the light rows).
    last: usize,
}

/// Adds the quad a-b-c-d (a, b on one side, c, d on the other) with a colour at each corner.
fn quad(mesh: &mut egui::Mesh, v: [(egui::Pos2, Color32); 4]) {
    let i = mesh.vertices.len() as u32;
    for (p, c) in v {
        mesh.colored_vertex(p, c);
    }
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i + 1, i + 2, i + 3);
}

/// A band mirrored round `mid` through the columns (x, half height, colour), one piece per run of columns, with a soft
/// edge `feather` wide. One continuous shape scrolls smoothly; separate bars snap between pixels and flicker.
fn ribbon(mesh: &mut egui::Mesh, mid: f32, cols: &[Option<(f32, f32, Color32)>], pitch: f32, feather: f32) {
    let clear = Color32::TRANSPARENT;
    let mut piece = |a: (f32, f32, Color32), b: (f32, f32, Color32)| {
        let (xa, ha, ca) = a;
        let (xb, hb, cb) = b;
        quad(mesh, [(pos2(xa, mid - ha), ca), (pos2(xa, mid + ha), ca), (pos2(xb, mid - hb), cb), (pos2(xb, mid + hb), cb)]);
        for s in [-1.0, 1.0].into_iter().filter(|_| feather > 0.0) {
            let (ya, yb) = (mid + s * ha, mid + s * hb);
            quad(mesh, [(pos2(xa, ya), ca), (pos2(xa, ya + s * feather), clear), (pos2(xb, yb), cb), (pos2(xb, yb + s * feather), clear)]);
        }
    };
    for (k, c) in cols.iter().enumerate() {
        let Some(a) = *c else { continue };
        let prev = k.checked_sub(1).and_then(|j| cols[j]);
        match cols.get(k + 1).copied().flatten() {
            Some(b) => piece(a, b),
            // a column on its own: as wide as a column
            None if prev.is_none() => piece((a.0 - pitch / 2.0, a.1, a.2), (a.0 + pitch / 2.0, a.1, a.2)),
            None => {}
        }
    }
}

/// The last minute of sound and light: the waveform of what it heard (coloured by lows / mids / highs, beats and the
/// drops marked), what the Auto DJ did (the looks, the songs) and a row per light with the colour it showed.
fn timeline(ui: &mut Ui, e: &Engine, kept: Option<&Kept>) -> Option<f64> {
    timeline_sized(ui, e, kept, 1.0, true)
}

/// The timeline on the show page on a big screen: nothing to pick, the waveform and the light rows `big` times as tall.
pub(super) fn wave_board(ui: &mut Ui, e: &Engine, big: f32) {
    timeline_sized(ui, e, None, big, false);
}

/// How tall `wave_board` is.
pub(super) fn wave_board_height(e: &Engine, big: f32) -> f32 {
    let (_, _, height) = timeline_rows(e, big);
    height
}

/// The timeline's light rows (each row's height, all of them) and the whole height.
fn timeline_rows(e: &Engine, big: f32) -> (f32, f32, f32) {
    let n_lights = e.show.patch.len();
    let row_h = if n_lights == 0 { 0.0 } else { (26.0 * big / n_lights as f32).clamp(2.0, 6.0 * big).floor() };
    let lights_h = row_h * n_lights as f32;
    let height = 6.0 + 18.0 + 58.0 * big + 7.0 + if n_lights > 0 { lights_h + 5.0 } else { 0.0 } + 14.0;
    (row_h, lights_h, height)
}

/// The timeline with the waveform and the light rows `big` times as tall; `pick`: point at it and click to keep a moment.
fn timeline_sized(ui: &mut Ui, e: &Engine, kept: Option<&Kept>, big: f32, pick: bool) -> Option<f64> {
    use mothdmx_core::wave::{Mark, SPAN};
    let order = mothdmx_core::room::left_to_right(&e.show);
    let n_lights = order.len();
    let (row_h, lights_h, height) = timeline_rows(e, big);
    let (marks_h, wave_h, ticks_h, times_h) = (18.0, 58.0 * big, 7.0, 14.0);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), if pick { Sense::click() } else { Sense::hover() });
    let p = ui.painter_at(r);
    p.rect_filled(r, 8.0, STAGE);
    let now = e.clock();
    let w = &e.wave;
    let inner = r.shrink2(vec2(10.0, 0.0));
    let x_of = |t: f64| inner.right() - ((now - t) / SPAN) as f32 * inner.width();
    let t_of = |x: f32| now - ((inner.right() - x) / inner.width()) as f64 * SPAN;
    let marks_r = Rect::from_min_size(pos2(inner.left(), r.top() + 6.0), vec2(inner.width(), marks_h));
    let wave_r = Rect::from_min_size(pos2(inner.left(), marks_r.bottom()), vec2(inner.width(), wave_h));
    let ticks_r = Rect::from_min_size(pos2(inner.left(), wave_r.bottom()), vec2(inner.width(), ticks_h));
    let lights_r = Rect::from_min_size(pos2(inner.left(), ticks_r.bottom() + 2.0), vec2(inner.width(), lights_h));
    let times_y = r.bottom() - times_h / 2.0 - 1.0;
    let mid = wave_r.center().y;

    if !w.recent(now, SPAN) {
        p.text(wave_r.center(), Align2::CENTER_CENTER, "The last minute of music shows here while the Auto DJ listens", m::font(12.5), SOFT);
        return None;
    }
    // it moves a few pixels a second: smooth needs every frame
    ui.ctx().request_repaint_after(Duration::from_millis(16));
    let feather = 1.0 / ui.ctx().pixels_per_point();

    // the looks: each tints the time it played, in its first colour
    let looks: Vec<(f64, &[[u8; 3]])> = w
        .marks
        .iter()
        .filter_map(|(at, mk)| match mk {
            Mark::Look { palette, .. } => Some((*at, palette.as_slice())),
            _ => None,
        })
        .collect();
    for (i, (at, pal)) in looks.iter().enumerate() {
        let end = looks.get(i + 1).map_or(now, |l| l.0);
        let (x0, x1) = (x_of(*at).max(inner.left()), x_of(end));
        if let (Some(c), true) = (pal.first(), x1 > x0) {
            // (gamma_multiply: `from_rgba_unmultiplied` blends in linear light and comes out far brighter)
            let tint = Color32::from_rgb(c[0], c[1], c[2]).gamma_multiply(0.09);
            p.rect_filled(Rect::from_x_y_ranges(x0..=x1, wave_r.top()..=ticks_r.bottom()), 0.0, tint);
        }
    }
    // a faint line every 15 s
    for k in 1..4 {
        let x = x_of(now - SPAN * k as f64 / 4.0);
        p.line_segment([pos2(x, wave_r.top()), pos2(x, ticks_r.bottom())], Stroke::new(1.0_f32, Color32::WHITE.gamma_multiply(0.05)));
    }
    p.line_segment([pos2(inner.left(), mid), pos2(inner.right(), mid)], Stroke::new(1.0_f32, Color32::WHITE.gamma_multiply(0.07)));

    // add the slices up into columns 2 px apart, by their own time so the columns don't shimmer as they scroll
    let pitch = 2.0;
    let cols = (inner.width() / pitch).max(1.0) as usize;
    let dt = SPAN / cols as f64;
    let first = ((now - SPAN) / dt).floor() as i64;
    let mut buckets = vec![Bucket::default(); cols + 2];
    for (i, s) in w.slices.iter().enumerate() {
        let k = (s.at / dt).floor() as i64 - first;
        let Some(b) = usize::try_from(k).ok().and_then(|k| buckets.get_mut(k)) else { continue };
        let c = &s.col;
        b.n += 1;
        b.loud = b.loud.max(c.rms);
        b.rms += c.rms;
        // the strongest band sets the colour (an even mix of all three would be white)
        let shares = [c.low, c.mid, c.high].map(|v| v * v * v);
        let sum = shares.iter().sum::<f32>().max(1e-9);
        for ch in 0..3 {
            b.colour[ch] += (shares[0] * LOWS[ch] + shares[1] * MIDS[ch] + shares[2] * HIGHS[ch]) / sum;
        }
        if c.beat.is_some() {
            b.beat = Some(b.beat.unwrap_or(9).min(c.beat.unwrap()));
        }
        b.drop |= c.drop;
        match c.heard {
            Heard::Talk => b.talk += 1,
            Heard::Quiet => b.quiet += 1,
            Heard::Music => {}
        }
        b.last = i;
    }
    let col_x = |k: usize| x_of((first + k as i64) as f64 * dt + dt / 2.0);

    // talking: a band behind the wave (gaps under a second joined)
    let mut bands: Vec<(f32, f32)> = Vec::new();
    for (k, b) in buckets.iter().enumerate() {
        if b.n == 0 || b.talk * 2 <= b.n {
            continue;
        }
        let x = col_x(k);
        match bands.last_mut() {
            Some(last) if x - last.1 < inner.width() / SPAN as f32 => last.1 = x + pitch / 2.0,
            _ => bands.push((x - pitch / 2.0, x + pitch / 2.0)),
        }
    }
    for (x0, x1) in bands {
        let band = Rect::from_x_y_ranges(x0.max(inner.left())..=x1.min(inner.right()), wave_r.top()..=wave_r.bottom());
        p.rect_filled(band, 4.0, Color32::from_rgb(150, 120, 255).gamma_multiply(0.12));
        if band.width() > 60.0 {
            p.text(band.left_bottom() + vec2(5.0, -3.0), Align2::LEFT_BOTTOM, "talking", m::font(10.5), SOFT);
        }
    }

    // the waveform, mirrored round the middle: the average loudness bright, the loudest moment (a kick) soft round it.
    // The loudest column on it nearly fills it (peaks aren't drawn: mastered music and speech both peak near full); when
    // it scrolls off, the scale eases down over a few seconds instead of jumping.
    let mut mesh = egui::Mesh::default();
    let half = wave_h / 2.0 - 2.0;
    let scale_id = resp.id.with("scale");
    let loudest_now = buckets.iter().map(|b| b.loud).fold(0.02f32, f32::max) * 1.05;
    let frame_dt = ui.ctx().input(|i| i.stable_dt).min(0.1);
    let loudest = ui.ctx().data_mut(|d| {
        let s = d.get_temp_mut_or(scale_id, loudest_now);
        *s = loudest_now.max(*s * (-frame_dt / 3.0).exp());
        *s
    });
    let mut halo = Vec::with_capacity(buckets.len());
    let mut core = Vec::with_capacity(buckets.len());
    for (k, b) in buckets.iter().enumerate() {
        if b.n == 0 {
            halo.push(None);
            core.push(None);
            continue;
        }
        let c = b.colour.map(|v| v / b.n as f32);
        // as bright as it can be in that colour
        let top = c[0].max(c[1]).max(c[2]).max(1.0);
        let rgb = c.map(|v| (v / top * 255.0) as u8);
        let rms = b.rms / b.n as f32;
        let hp = ((b.loud / loudest).clamp(0.0, 1.0) * half).max(0.5);
        let hr = ((rms / loudest).clamp(0.0, 1.0) * half).clamp(0.5, hp);
        let bright = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let x = col_x(k);
        halo.push(Some((x, hp, bright.gamma_multiply(0.4))));
        core.push(Some((x, hr, bright)));
    }
    ribbon(&mut mesh, mid, &halo, pitch, feather);
    ribbon(&mut mesh, mid, &core, pitch, feather);
    // the light rows: each light's colour at the time, left to right in the room top to bottom, blended from column
    // to column (smooth as it scrolls)
    for (row, id) in order.iter().enumerate() {
        let y0 = lights_r.top() + row as f32 * row_h;
        let y1 = y0 + row_h - if row_h >= 4.0 { 1.0 } else { 0.0 };
        let cols: Vec<Option<(f32, f32, Color32)>> = buckets
            .iter()
            .enumerate()
            .map(|(k, b)| {
                let c = w.slices.get(b.last).filter(|_| b.n > 0)?.lights.iter().find(|l| l.id == *id)?.colour;
                let lit = c[0].max(c[1]).max(c[2]);
                // its colour at full, faded towards "off" as it dims (a dim light still shows its colour)
                let colour = if lit < 8 {
                    LIGHT_OFF
                } else {
                    let full = c.map(|v| (v as f32 * 255.0 / lit as f32) as u8);
                    lerp_col(LIGHT_OFF, Color32::from_rgb(full[0], full[1], full[2]), (lit as f32 / 255.0).sqrt())
                };
                Some((col_x(k), (y1 - y0) / 2.0, colour))
            })
            .collect();
        ribbon(&mut mesh, (y0 + y1) / 2.0, &cols, pitch, 0.0);
    }
    p.add(mesh);
    // the beats under it (antialiased lines glide; thin rectangles flicker between one pixel and two): the first of
    // each bar taller
    for (k, b) in buckets.iter().enumerate() {
        if let Some(bb) = b.beat {
            let (h, a) = if bb == 0 { (ticks_h - 1.0, 0.85) } else { (3.0, 0.45) };
            let x = col_x(k);
            p.line_segment([pos2(x, ticks_r.top() + 1.0), pos2(x, ticks_r.top() + 1.0 + h)], Stroke::new(1.5_f32, Color32::WHITE.gamma_multiply(a)));
        }
    }

    // the drops, the looks and the songs: a line where each came in, and a label (the newest win when they crowd)
    let mut placed: Vec<(f32, f32)> = Vec::new();
    let mut label = |x: f32, text: &str, colour: Color32, font: egui::FontId, dots: &[[u8; 3]], sticky: bool| {
        let g = p.layout_no_wrap(text.to_string(), font, colour);
        let dots_w = dots.len().min(3) as f32 * 9.0;
        let wdt = g.size().x + dots_w + 4.0;
        let x0 = if sticky { x.max(inner.left()) } else { x } + 4.0;
        let x0 = x0.min(inner.right() - wdt - 2.0);
        if placed.iter().any(|&(a, b)| x0 < b + 6.0 && x0 + wdt > a - 6.0) || x0 < inner.left() {
            return;
        }
        placed.push((x0, x0 + wdt));
        for (i, d) in dots.iter().take(3).enumerate() {
            p.circle_filled(pos2(x0 + 4.0 + i as f32 * 9.0, marks_r.center().y), 3.5, Color32::from_rgb(d[0], d[1], d[2]));
        }
        p.galley(pos2(x0 + dots_w + 2.0, marks_r.center().y - g.size().y / 2.0), g, colour);
    };
    for (k, b) in buckets.iter().enumerate().rev() {
        if b.drop {
            let x = col_x(k);
            p.line_segment([pos2(x, marks_r.bottom() - 2.0), pos2(x, ticks_r.bottom())], Stroke::new(2.0_f32, Color32::WHITE));
            label(x, "Drop!", Color32::WHITE, bold(11.5), &[], false);
        }
    }
    for (at, mk) in w.marks.iter().rev() {
        if let Mark::Song(name) = mk {
            let x = x_of(*at);
            if x >= inner.left() {
                p.line_segment([pos2(x, marks_r.top() + 2.0), pos2(x, ticks_r.bottom())], Stroke::new(1.5_f32, m::ACCENT));
            }
            label(x, &format!("▶ {name}"), Color32::from_rgb(0x6F, 0xD6, 0xF5), bold(11.0), &[], true);
        }
    }
    for (at, mk) in w.marks.iter().rev() {
        if let Mark::Look { name, palette } = mk {
            let x = x_of(*at);
            if x >= inner.left() {
                p.line_segment([pos2(x, marks_r.bottom() - 3.0), pos2(x, wave_r.bottom())], Stroke::new(1.0_f32, Color32::WHITE.gamma_multiply(0.2)));
            }
            label(x, name, SOFT, m::font(10.5), palette, true);
        }
    }

    // now: a line at the right that flashes on the beat
    let k = if e.autodj.playing() { (-6.0 * (e.autodj.beats - e.autodj.beats.floor())).exp() as f32 } else { 0.0 };
    let now_x = inner.right();
    p.line_segment([pos2(now_x, wave_r.top()), pos2(now_x, ticks_r.bottom())], Stroke::new(1.5_f32 + 1.5 * k, lerp_col(m::ACCENT, Color32::WHITE, k)));
    // older is fainter: fade the left edge into the background
    let fade = 48.0;
    let mut shade = egui::Mesh::default();
    let (a, b) = (r.left(), r.left() + 10.0 + fade);
    let clear = Color32::TRANSPARENT;
    let idx = shade.vertices.len() as u32;
    for (x, c) in [(a, STAGE), (b, clear)] {
        shade.colored_vertex(pos2(x, marks_r.bottom()), c);
        shade.colored_vertex(pos2(x, lights_r.bottom().max(ticks_r.bottom())), c);
    }
    shade.add_triangle(idx, idx + 1, idx + 2);
    shade.add_triangle(idx + 1, idx + 2, idx + 3);
    p.add(shade);
    // what is what, and how long ago
    p.text(pos2(inner.left(), mid), Align2::LEFT_CENTER, "Sound", m::font(10.5), SOFT);
    if n_lights > 0 {
        p.text(pos2(inner.left(), lights_r.center().y), Align2::LEFT_CENTER, "Lights", m::font(10.5), SOFT);
    }
    // (in a narrow card the ones in between are left out rather than run into each other)
    let mut taken: Vec<Rect> = Vec::new();
    for (secs, txt, align) in [(SPAN, "1 min ago", Align2::LEFT_CENTER), (0.0, "now", Align2::RIGHT_CENTER), (30.0, "30 s", Align2::CENTER_CENTER), (45.0, "45 s", Align2::CENTER_CENTER), (15.0, "15 s", Align2::CENTER_CENTER)] {
        let g = p.layout_no_wrap(txt.to_string(), m::font(10.0), SOFT);
        let at = align.anchor_size(pos2(x_of(now - secs), times_y), g.size());
        if taken.iter().any(|t| t.expand2(vec2(8.0, 0.0)).intersects(at)) {
            continue;
        }
        taken.push(at);
        p.galley(at.min, g, SOFT);
    }

    // the moment picked to keep (and its bar, when it moves): a pin
    if let Some(k) = kept {
        let bottom = lights_r.bottom().max(ticks_r.bottom());
        if let Some((a, b)) = w.bar_at(k.at).filter(|_| k.how == Keep::Bar) {
            let band = Rect::from_x_y_ranges(x_of(a).max(inner.left())..=x_of(b), wave_r.top()..=bottom);
            p.rect_filled(band, 3.0, Color32::WHITE.gamma_multiply(0.12));
            p.rect_stroke(band, 3.0, Stroke::new(1.0_f32, Color32::WHITE.gamma_multiply(0.6)), StrokeKind::Inside);
        }
        let x = x_of(k.at);
        if x >= inner.left() {
            p.line_segment([pos2(x, marks_r.bottom()), pos2(x, bottom)], Stroke::new(2.0_f32, Color32::WHITE));
            p.circle(pos2(x, marks_r.bottom()), 5.0, m::ACCENT, Stroke::new(2.0_f32, Color32::WHITE));
        }
    }

    // pointing at it: when, what it heard and the look; a click keeps that moment
    let mut clicked = None;
    if let Some(pos) = resp.hover_pos().filter(|p| pick && p.x >= inner.left() && p.x <= inner.right()) {
        let t = t_of(pos.x);
        p.line_segment([pos2(pos.x, marks_r.bottom()), pos2(pos.x, lights_r.bottom().max(ticks_r.bottom()))], Stroke::new(1.0_f32, Color32::WHITE.gamma_multiply(0.5)));
        let ago = (now - t).max(0.0).round() as i64;
        let mut tip = if ago == 0 { "Now".to_string() } else { format!("{ago} s ago") };
        if let Some(s) = w.slice_at(t) {
            tip.push_str(match s.col.heard {
                Heard::Music => ": music",
                Heard::Talk => ": someone talking",
                Heard::Quiet => ": quiet",
            });
        }
        if let Some((name, _)) = w.look_at(t) {
            tip.push_str(&format!(" · look: {name}"));
        }
        let has = w.slice_at(t).is_some();
        if has {
            tip.push_str("\nClick to keep the lights as they were then");
        }
        if resp.clicked() && has {
            clicked = Some(t);
        }
        resp.on_hover_cursor(if has { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default }).on_hover_text_at_pointer(tip);
    }
    clicked
}

/// The name a kept moment starts with: the look playing then.
fn moment_name(e: &Engine, at: f64) -> String {
    e.wave.look_at(at).map(|(n, _)| n.to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Party moment".into())
}

/// Under the timeline, once a moment is picked: the lights as they were, still or the whole bar moving, a name, and
/// save it as a scene or put it on a button.
fn keep_panel(ui: &mut Ui, e: &Engine, dp: &mut DjPanel, act: &mut Act) {
    let Some(k) = &mut dp.keep else { return };
    let w = &e.wave;
    let Some(slice) = w.slice_at(k.at) else {
        // it went off the left edge
        dp.keep = None;
        return;
    };
    let bar = w.bar_at(k.at);
    if bar.is_none() {
        k.how = Keep::Moment;
    }
    let mut close = false;
    egui::Frame::default()
        .fill(m::ACCENT.gamma_multiply(0.1))
        .stroke(Stroke::new(1.0_f32, m::ACCENT))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Keep this moment").font(bold(15.0)).color(ink()));
                let ago = (e.clock() - k.at).max(0.0).round() as i64;
                let when = match w.look_at(k.at) {
                    Some((look, _)) => format!("{ago} s ago, while \"{look}\" played"),
                    None => format!("{ago} s ago"),
                };
                ui.label(egui::RichText::new(when).size(12.5).color(muted()));
                // the lights then, left to right in the room
                let order = mothdmx_core::room::left_to_right(&e.show);
                let cols: Vec<[u8; 3]> = order.iter().filter_map(|id| slice.lights.iter().find(|l| l.id == *id)).map(|l| l.colour).collect();
                let (r, _) = ui.allocate_exact_size(vec2(cols.len() as f32 * 18.0 + 12.0, 24.0), Sense::hover());
                ui.painter().rect_filled(r, 12.0, STAGE);
                for (i, c) in cols.iter().enumerate() {
                    let ctr = pos2(r.left() + 15.0 + i as f32 * 18.0, r.center().y);
                    let lit = c[0].max(c[1]).max(c[2]);
                    ui.painter().circle_filled(ctr, 6.0, if lit < 8 { LIGHT_OFF } else { col(*c) });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = m::pill_on(ui, "Cancel", false, 0.0, true).clicked();
                });
            });
            ui.horizontal_wrapped(|ui| {
                if m::pill_on(ui, "Just this moment", k.how == Keep::Moment, 0.0, true).on_hover_text("The lights exactly as they were then, standing still").clicked() {
                    k.how = Keep::Moment;
                }
                let r = m::pill_on(ui, "The whole bar, moving", k.how == Keep::Bar, 0.0, bar.is_some()).on_hover_text(if bar.is_some() {
                    "Four beats of the show, from the first beat of the bar: colours and flashes switch, the heads glide. Plays at that tempo."
                } else {
                    "There was no beat there (someone talking, or quiet): only the moment can be kept"
                });
                if r.clicked() {
                    k.how = Keep::Bar;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Name").size(12.5).color(muted()));
                if ui.add(egui::TextEdit::singleline(&mut k.name).desired_width(180.0)).changed() {
                    k.typed = true;
                }
                if m::action(ui, "Save as a scene", true).on_hover_text("A scene you can tap on the Live screen and use in your shows").clicked() {
                    if let Some(seq) = w.scene_at(k.at, &e.show, k.how, &k.name) {
                        act.save = Some((seq, false));
                        close = true;
                    }
                }
                let still = k.how == Keep::Moment;
                let r = m::action_on(ui, "Put it on a button", false, still).on_hover_text(if still {
                    "An override button on the Buttons screen: press it any time to bring this look back over everything"
                } else {
                    "A button holds one still look: choose \"Just this moment\" for a button"
                });
                if r.clicked() && still {
                    if let Some(seq) = w.scene_at(k.at, &e.show, Keep::Moment, &k.name) {
                        act.save = Some((seq, true));
                        close = true;
                    }
                }
            });
        });
    if close {
        dp.keep = None;
    }
}

/// Every light as it is now, left to right in the room, on a dark strip.
fn lights_now(ui: &mut Ui, e: &Engine) {
    let order = mothdmx_core::room::left_to_right(&e.show);
    if order.is_empty() {
        return;
    }
    let n = order.len();
    let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(strip, 8.0, STAGE);
    let inner = strip.shrink2(vec2(12.0, 0.0));
    let gap = inner.width() / n as f32;
    let rad = (gap * 0.3).clamp(3.0, 10.0);
    for (k, id) in order.iter().enumerate() {
        let c = pos2(inner.left() + gap * (k as f32 + 0.5), strip.center().y);
        let (r, g, b) = e.fixture_color(*id);
        let lit = r.max(g).max(b) as f32 / 255.0;
        p.circle_filled(c, rad, Color32::from_gray(55));
        if lit > 0.03 {
            p.circle_filled(c, rad * (1.0 + lit * 0.7), Color32::from_rgba_unmultiplied(r, g, b, (lit * 70.0) as u8));
            p.circle_filled(c, rad, Color32::from_rgb(r, g, b));
        }
    }
}

/// A small filled label ("AI look").
fn badge(ui: &mut Ui, text: &str) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), bold(10.5), Color32::WHITE);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 14.0, 18.0), Sense::hover());
    ui.painter().rect_filled(r, 9.0, m::ACCENT);
    ui.painter().galley(pos2(r.left() + 7.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
    resp
}

fn cat_name(c: dj::looks::Cat) -> &'static str {
    use dj::looks::Cat;
    match c {
        Cat::Calm => "calm parts",
        Cat::Groove => "groove",
        Cat::Peak => "peaks",
        Cat::Build => "build-ups",
        Cat::Drop => "drops",
        Cat::Breakdown => "breakdowns",
    }
}

fn move_name(mv: dj::looks::Movement) -> &'static str {
    use dj::looks::Movement as M;
    match mv {
        M::Still => "heads still",
        M::Circle => "circles",
        M::Eight => "figure eights",
        M::Sweep => "side to side",
        M::Nod => "near and far",
        M::Wave => "waves",
        M::Ballyhoo => "big sweeps",
        M::Swing => "swinging",
        M::Breathe => "fanning in and out",
        M::Step => "jumping to new spots",
        M::Path => "a path drawn for the song",
        M::FlyOut => "flying out up the wall",
        M::Hits => "snapping to positions on the beat",
        M::Zigzag => "scanner zigzags",
        M::Around => "going round the room",
        M::Spiral => "spirals",
        M::Flower => "flowers",
        M::Bounce => "bouncing",
        M::Knot => "knots",
        M::Pendulum => "a pendulum wave",
        M::Fall => "falling like rain",
        M::Wander => "wandering",
        M::Dive => "climbing and diving onto the crowd",
        M::Twist => "twisting",
        M::Bump => "bumping on the beat",
        M::Spokes => "drawing a spider's web",
        M::Star => "drawing stars",
        M::Heart => "drawing hearts",
        M::Snowflake => "drawing snowflakes",
        M::Leaf => "falling like leaves",
        M::Gust => "blown by gusts of wind",
        M::Flutter => "fluttering like butterflies",
        M::Volley => "bouncing a ball round the room",
        M::Rocket => "launching like rockets",
        M::Orbit => "orbiting like planets",
        M::Pinwheel => "spinning like a Catherine wheel",
        M::Hop => "hopping like bunnies",
        M::Hula => "swaying like a hula",
        M::Strut => "doing the disco point",
        M::Rise => "rising like bubbles",
        M::Warp => "streaking out at warp speed",
        M::Arrow => "flying in like arrows",
    }
}

/// Every effect the Auto DJ knows, by where it fits, and the moments: click one to play it now (it is designed for
/// your lights there and then; the show carries on from it at the end of the phrase).
fn effects_card(ui: &mut Ui, e: &mut Engine) {
    use dj::looks::TEMPLATES;
    let id = egui::Id::new("dj-effects-open");
    let open = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let playing = e.autodj.playing();
    let mut play = None;
    m::card(ui, true, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Effects").font(bold(15.0)).color(ink()));
            ui.label(egui::RichText::new(format!("{} looks and {} moments", TEMPLATES.len(), dj::MOMENTS.len())).size(12.0).color(muted()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if m::action(ui, if open { "Show fewer" } else { "Show all" }, false).clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(id, !open));
                }
            });
        });
        m::hint(
            ui,
            if playing {
                "The Auto DJ picks these by itself as the music changes. Click one to play it now: it is made for your lights, then the show carries on."
            } else {
                "The Auto DJ picks these by itself as the music changes. Start it, then click one to play it now."
            },
        );
        let now = (e.autodj.look.kind, e.autodj.look.name());
        let mut row = |ui: &mut Ui, title: &str, names: Vec<(String, String, bool)>| {
            m::sub_heading(ui, title);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (name, tip, on) in names {
                    let resp = m::pill_on(ui, &name, on && playing, 0.0, playing).on_hover_text(&tip).on_disabled_hover_text(format!("{tip}\nStart the Auto DJ to play it"));
                    if resp.clicked() {
                        play = Some(name);
                    }
                }
            });
        };
        let looks = |group: &str| {
            TEMPLATES
                .iter()
                .filter(|t| t.group() == group)
                .map(|t| (t.name.to_string(), t.describe(), now.0 == LookKind::Show && now.1 == t.name))
                .collect::<Vec<_>>()
        };
        let moments: Vec<(String, String, bool)> = dj::MOMENTS.iter().map(|k| (k.name().to_string(), k.tip().to_string(), now.0 == *k)).collect();
        row(ui, "Moments (a few beats, then back to the show)", moments);
        if open {
            row(ui, "Calm and dreamy", looks("calm"));
            row(ui, "The groove", looks("groove"));
            row(ui, "Peaks and drops", looks("big"));
        }
    });
    if let Some(name) = play {
        e.autodj_play_look(&name);
    }
}

fn mmss(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The song's parts on a strip (bigger parts brighter), with a line where the song is now.
fn parts_strip(ui: &mut Ui, parts: &[mothdmx_core::songs::SongSection], at: Option<f64>, length: Option<f32>, from: &str) {
    let end = length.map(|l| l as f64).unwrap_or(0.0).max(parts.last().map(|p| p.at as f64 + 30.0).unwrap_or(60.0));
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let p = ui.painter();
    let x = |t: f64| r.left() + r.width() * (t / end).clamp(0.0, 1.0) as f32;
    let calm = Color32::from_rgb(0x2B, 0x5C, 0xD8);
    let peak = Color32::from_rgb(0xFF, 0x3D, 0x8B);
    for (k, part) in parts.iter().enumerate() {
        let next = parts.get(k + 1).map(|n| n.at as f64).unwrap_or(end);
        let seg = Rect::from_min_max(pos2(x(part.at as f64) + 1.0, r.top()), pos2(x(next) - 1.0, r.bottom()));
        if seg.width() < 1.0 {
            continue;
        }
        p.rect_filled(seg, 4.0, lerp_col(calm, peak, part.energy));
        let g = m::clipped(ui, &part.part, m::font(10.5), Color32::WHITE, seg.width() - 6.0);
        if g.size().x < seg.width() - 4.0 {
            ui.painter().galley(pos2(seg.left() + 3.0, seg.center().y - g.size().y / 2.0), g, Color32::WHITE);
        }
    }
    if let Some(t) = at {
        let px = x(t);
        ui.painter().line_segment([pos2(px, r.top() - 3.0), pos2(px, r.bottom() + 3.0)], Stroke::new(2.5_f32, ink()));
    }
    let tip = match (at, length) {
        (Some(t), Some(l)) => format!("The song's parts ({from}): {} of {}", mmss(t), mmss(l as f64)),
        (Some(t), None) => format!("The song's parts ({from}): {} in", mmss(t)),
        _ => format!("The song's parts ({from})"),
    };
    resp.on_hover_text(tip);
}

// ----------------------------------------------------------------- kept moments

/// The Auto DJ's kept moments (scenes kept from the timeline) as picture tiles: tap one and the Auto DJ plays it for the
/// next phrase, then carries on by itself.
fn kept_card(ui: &mut Ui, e: &mut Engine) {
    let kept: Vec<usize> = (0..e.show.sequences.len()).filter(|&q| e.show.sequences[q].kept).collect();
    let playing = e.autodj.playing();
    m::card(ui, true, |ui| {
        let note = if kept.is_empty() {
            ""
        } else if playing {
            "Tap one: the Auto DJ plays it for a phrase, then carries on"
        } else {
            "Start the Auto DJ, then tap one to play it"
        };
        card_title(ui, "Kept moments", note);
        if kept.is_empty() {
            m::hint(ui, "Your best moments of the party go here. Click a great moment on the timeline above, then \"Save as a scene\".");
            return;
        }
        let now = e.autodj.kept_now();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for &q in &kept {
                let on = now.filter(|(s, _)| *s == q);
                let r = kept_tile(ui, e, q, on.map(|(_, done)| done));
                let tip = if !playing {
                    "Start the Auto DJ first: then this plays for a phrase, in time with the music"
                } else if on.is_some() {
                    "Playing: the Auto DJ carries on by itself at the end of the phrase. Tap again to play it from now for a whole phrase."
                } else {
                    "Play this for the next phrase (about 32 beats), in time with the music; then the Auto DJ carries on"
                };
                let r = r.on_hover_text(tip);
                if r.clicked() && playing {
                    e.autodj_play_kept(q);
                }
                r.context_menu(|ui| {
                    super::ribbon::menu_style(ui);
                    super::manage::scene_menu(ui, e, q);
                });
            }
        });
    });
}

/// A kept moment's tile: its lights in their colours (a moving one goes round its steps in time with the beat), its
/// name, still or moving; outlined with how far through its phrase it is while it plays.
fn kept_tile(ui: &mut Ui, e: &Engine, q: usize, done: Option<f32>) -> Response {
    let seq = &e.show.sequences[q];
    let (r, resp) = ui.allocate_exact_size(vec2(150.0, 100.0), Sense::click());
    let p = ui.painter();
    let (stroke, fill) = if done.is_some() {
        (Stroke::new(2.5_f32, m::ACCENT), accent_soft())
    } else if resp.hovered() {
        (Stroke::new(1.5_f32, m::ACCENT), accent_soft())
    } else {
        (Stroke::new(1.0_f32, card_border()), bg())
    };
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    // the lights
    let pic = Rect::from_min_max(r.min + vec2(6.0, 6.0), pos2(r.right() - 6.0, r.top() + 58.0));
    p.rect_filled(pic, 7.0, STAGE);
    let n = seq.steps.len().max(1);
    let k = if n > 1 { ((e.autodj.beats.rem_euclid(4.0) / 4.0) * n as f64) as usize % n } else { 0 };
    if let Some(step) = seq.steps.get(k) {
        let lights = e.step_colours(step);
        let m_ = lights.len().max(1);
        let gap = (pic.width() - 12.0) / m_ as f32;
        let rad = (gap * 0.32).clamp(3.0, 9.0);
        for (i, (_, [cr, cg, cb])) in lights.iter().copied().enumerate() {
            let c = pos2(pic.left() + 6.0 + gap * (i as f32 + 0.5), pic.center().y);
            let lit = cr.max(cg).max(cb);
            if lit < 8 {
                p.circle_filled(c, rad, LIGHT_OFF);
            } else {
                p.circle_filled(c, rad * 1.6, Color32::from_rgb(cr, cg, cb).gamma_multiply(0.25));
                p.circle_filled(c, rad, Color32::from_rgb(cr, cg, cb));
            }
        }
    }
    if n > 1 {
        p.text(pic.right_top() + vec2(-6.0, 5.0), Align2::RIGHT_TOP, "moving", m::font(10.0), SOFT);
    }
    let name = m::clipped(ui, &seq.name, bold(12.5), ink(), r.width() - 14.0);
    ui.painter().galley(pos2(r.left() + 8.0, r.top() + 63.0), name, ink());
    let sub = match done {
        Some(_) => "Playing now".to_string(),
        None if n > 1 => "A bar, moving".to_string(),
        None => "A still look".to_string(),
    };
    let p = ui.painter();
    p.text(pos2(r.left() + 8.0, r.top() + 85.0), Align2::LEFT_CENTER, sub, m::font(11.0), if done.is_some() { m::ACCENT } else { muted() });
    // how far through its phrase
    if let Some(d) = done {
        let bar = Rect::from_min_size(pos2(r.left() + 8.0, r.bottom() - 6.0), vec2(r.width() - 16.0, 3.0));
        p.rect_filled(bar, 1.5, track());
        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * d, 3.0)), 1.5, m::ACCENT);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ----------------------------------------------------------------- the cards

// ----------------------------------------------------------------- the AI at work

/// 1234 → "1.2k".
fn tokens(n: u64) -> String {
    if n >= 10_000 {
        format!("{}k", n / 1000)
    } else if n >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

/// "just now", "12 s ago", "3 min ago".
fn ago(secs: f64) -> String {
    let s = secs.max(0.0);
    if s < 3.0 {
        "just now".into()
    } else if s < 90.0 {
        format!("{} s ago", s.round())
    } else if s < 5400.0 {
        format!("{} min ago", (s / 60.0).round())
    } else {
        format!("{} h ago", (s / 3600.0).round())
    }
}

/// The colour of a step's dot.
fn kind_colour(k: dj::activity::Kind) -> Color32 {
    use dj::activity::Kind;
    match k {
        Kind::Listen | Kind::Recognise => themed(Color32::from_rgb(0x00, 0xA8, 0xD8)),
        Kind::Plan => themed(Color32::from_rgb(0x8E, 0x4D, 0xE0)),
        Kind::Show => themed(Color32::from_rgb(0x2E, 0xA0, 0x5A)),
        Kind::Shape => themed(Color32::from_rgb(0xF0, 0x9A, 0x1A)),
        Kind::Problem => themed(RED),
        Kind::Info => muted(),
    }
}

/// What the AI does for the show: what it is doing now (recognising the song, planning it), why the look playing was
/// chosen and what the plan has coming, every step it took with its tokens, and recognising songs from the sound.
fn ai_card(ui: &mut Ui, e: &mut Engine, ai_ready: bool, act: &mut Act) {
    let now = mothdmx_core::ai::now_secs();
    let clock = e.clock();
    let mut forget_shape = false;
    m::card(ui, true, |ui| {
        let a = &e.autodj.activity;
        let note = if a.calls == 0 {
            "no AI calls yet".to_string()
        } else {
            let cost = if a.cost > 0.0 { format!(" · ${:.3}", a.cost) } else { String::new() };
            let calls = if a.calls == 1 { "1 call".to_string() } else { format!("{} calls", a.calls) };
            format!("{calls} · {} tokens in · {} out{cost}", tokens(a.tokens_in), tokens(a.tokens_out))
        };
        card_title(ui, "AI and AudD at work", &note);
        // what it is doing right now
        ui.horizontal_wrapped(|ui| match &a.now {
            Some((what, since)) => {
                ui.spinner();
                ui.label(egui::RichText::new(what).font(bold(13.0)).color(ink()));
                ui.label(egui::RichText::new(format!("{:.0} s", (now - since).max(0.0))).size(12.0).color(muted()));
            }
            None => {
                let idle = if !e.autodj.on {
                    "Waiting for the Auto DJ to start"
                } else if e.autodj.plan.is_some() {
                    "Ready: the song's show is planned"
                } else if e.autodj.song.is_some() {
                    "Waiting a few seconds to be sure of the song, then it plans its show"
                } else if e.show.autodj.recognise {
                    "Listening: when music plays and nothing says its name, it recognises the song"
                } else {
                    "Waiting for a song's name (from this PC's player, or typed in)"
                };
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, if e.autodj.on { kind_colour(dj::activity::Kind::Show) } else { faint() });
                ui.label(egui::RichText::new(idle).size(13.0).color(muted()));
            }
        });
        // why this look, and what the plan has coming
        if e.autodj.playing() && !e.autodj.why_note.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Why this look:").size(12.0).color(muted()));
                ui.label(egui::RichText::new(&e.autodj.why_note).size(12.0).color(ink()));
            });
        }
        if let Some((dt, s)) = e.autodj.section_next(clock) {
            let exact = e.autodj.pos_exact;
            let mut text = format!("{} in {}", s.part, mmss(dt as f64));
            if !s.look.is_empty() {
                text.push_str(&format!(" → \"{}\"", s.look));
            }
            if dj::part_cat(&s.part, s.energy) == Some(dj::looks::Cat::Drop) {
                text.push_str(if exact { " · it builds up for 4 bars and hits on the drop" } else { " · it waits to hear the drop (where the song is isn't exact)" });
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Coming up:").size(12.0).color(muted()));
                ui.label(egui::RichText::new(text).size(12.0).color(ink()));
            });
        }
        // the song's shape, learned by listening to it before (or being learned now)
        let at = e.autodj.song_seconds(clock).filter(|_| e.autodj.pos_exact);
        if let Some(m) = e.autodj.map.clone() {
            let mut forget = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Song shape:").size(12.0).color(muted()));
                ui.label(egui::RichText::new(m.summary()).size(12.0).color(ink()));
                forget = ui
                    .add(egui::Label::new(egui::RichText::new("Forget it").size(12.0).color(accent_dark())).sense(Sense::click()))
                    .on_hover_text("Forget what it learned of this song (it learns it again while it plays)")
                    .clicked();
            });
            if m.useful() {
                let length = m.duration.or(e.autodj.song.as_ref().and_then(|s| s.duration)).or(Some(m.energy.len() as f32));
                parts_strip(ui, &m.parts, at, length, "learned by listening to it before");
            }
            forget_shape = forget;
        } else if let Some(secs) = e.autodj.learning() {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Song shape:").size(12.0).color(muted()));
                let text = if secs < mothdmx_core::songmap::MIN_HEARD {
                    "learning it while it plays: next time it knows when the drops and breakdowns come".to_string()
                } else {
                    format!("learning it while it plays ({} heard): next time it knows when the drops and breakdowns come", mmss(secs as f64))
                };
                ui.label(egui::RichText::new(text).size(12.0).color(ink()));
            });
        } else if e.autodj.on && e.autodj.song.is_some() && !e.autodj.pos_exact {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Song shape:").size(12.0).color(muted()));
                ui.label(egui::RichText::new("it learns a song's shape when the player says where the song is (Spotify, YouTube in a browser) or the song is recognised").size(12.0).color(muted()));
            });
        }
        // the steps it took, newest first
        let id = ui.id().with("ai-log-all");
        let all = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let events: Vec<_> = a.events.iter().rev().take(if all { 60 } else { 5 }).cloned().collect();
        if !events.is_empty() {
            egui::Frame::default().fill(off_card()).corner_radius(8).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().id_salt("ai-log").max_height(if all { 320.0 } else { f32::INFINITY }).auto_shrink([false, true]).show(ui, |ui| {
                    for ev in &events {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (r, _) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::hover());
                            ui.painter().circle_filled(pos2(r.center().x, r.top() + 8.0), 4.0, kind_colour(ev.kind));
                            ui.vertical(|ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(egui::RichText::new(&ev.text).font(bold(13.0)).color(ink()));
                                    ui.label(egui::RichText::new(ago(now - ev.at)).size(11.0).color(faint()));
                                });
                                if !ev.why.is_empty() {
                                    ui.add(egui::Label::new(egui::RichText::new(&ev.why).size(12.0).color(muted())).wrap());
                                }
                                if !ev.sent.is_empty() {
                                    ui.add(egui::Label::new(egui::RichText::new(format!("Sent: {}", ev.sent)).size(11.5).color(muted())).wrap());
                                }
                                let mut cost: Vec<String> = Vec::new();
                                if ev.tokens_in + ev.tokens_out > 0 {
                                    cost.push(format!("{} tokens in · {} out", tokens(ev.tokens_in), tokens(ev.tokens_out)));
                                }
                                if let Some(c) = ev.cost {
                                    cost.push(format!("${c:.4}"));
                                }
                                if ev.ms > 0 {
                                    cost.push(format!("{:.1} s", ev.ms as f64 / 1000.0));
                                }
                                if !ev.services.is_empty() {
                                    cost.push(ev.services.join(", "));
                                }
                                if !cost.is_empty() {
                                    ui.label(egui::RichText::new(cost.join(" · ")).size(11.0).color(accent_dark()));
                                }
                            });
                        });
                        ui.add_space(2.0);
                    }
                });
                if a.events.len() > 5 {
                    let label = if all { "Show fewer".to_string() } else { format!("Show all {} steps", a.events.len()) };
                    if ui.add(egui::Label::new(egui::RichText::new(label).size(12.0).color(accent_dark())).sense(Sense::click())).clicked() {
                        ui.ctx().data_mut(|d| d.insert_temp(id, !all));
                    }
                }
            });
        }
        live_looks(ui, e, ai_ready, act);
        // recognising songs from the sound
        let on = e.show.autodj.recognise;
        if m::switch(
            ui,
            on,
            "Recognise songs with AudD: it finds music playing on a phone, a speaker or the TV and the songs inside DJ mixes, and gets each song's genre, year and tempo (once per song, also for songs the player names). About 12 seconds of the sound go to AudD (or OpenAI's speech-to-text without an AudD token)",
            true,
        )
        .clicked()
        {
            e.show.autodj.recognise = !on;
        }
        let set = e.show.ai.clone().unwrap_or_default();
        let audd = !set.audd_key.trim().is_empty();
        let words = mothdmx_core::ai::speech_endpoint(&set).is_some() && ai_ready;
        ui.horizontal_wrapped(|ui| {
            let can = on && e.autodj.on && (audd || words) && a_idle(e);
            if m::action_on(ui, "Listen for the song now", true, can)
                .on_hover_text("Send the last 12 seconds heard to recognise the song")
                .on_disabled_hover_text(if !on { "Switch on recognising songs first" } else if !e.autodj.on { "Start the Auto DJ first" } else { "Add an AudD token or an OpenAI key first" })
                .clicked()
            {
                e.autodj.activity.listen_now = true;
            }
            let how = match (audd, words) {
                (true, true) => "Uses AudD, then the words (OpenAI) when AudD doesn't know it",
                (true, false) => "Uses AudD (music recognition)",
                (false, true) => "Uses the words sung (OpenAI speech-to-text, then your AI). Add an AudD token to recognise any song, words or not",
                (false, false) => "Needs an AudD token (recognises any song) or a tested OpenAI key (listens to the words)",
            };
            ui.label(egui::RichText::new(how).size(12.0).color(muted()));
            if !audd && m::action(ui, "Set up…", false).clicked() {
                act.open_ai = true;
            }
        });
    });
    if forget_shape {
        e.autodj.activity.forget_map = true;
    }
}

/// Fresh looks the AI designs live for what is playing (`livelooks`): the switch, what it is going for, its looks (with
/// their colours; click one to play it now) and "New looks now".
fn live_looks(ui: &mut Ui, e: &mut Engine, ai_ready: bool, act: &mut Act) {
    ui.add_space(6.0);
    m::sub_heading(ui, "Fresh looks from the AI");
    let on = e.show.autodj.live_ai;
    if m::switch(
        ui,
        on,
        "Every few minutes of music the AI designs new looks for what is playing, in colours not used lately, with your lights' gobos, prism and zoom (needs \"Plan each song with AI\"). It gets the song's name, the tempo, energy and part heard, the looks and colours just played, what you loved and your lights; never the sound",
        true,
    )
    .clicked()
    {
        e.show.autodj.live_ai = !on;
    }
    let busy = e.autodj.activity.now.as_ref().is_some_and(|(w, _)| w.starts_with("Designing fresh looks"));
    let mut play = None;
    if !e.autodj.live_looks.is_empty() {
        if !e.autodj.live_note.is_empty() {
            ui.label(egui::RichText::new(format!("\"{}\"", e.autodj.live_note)).font(bold(12.5)).color(ink()));
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let now = e.autodj.look.recipe.name.clone();
            for (cat, r) in &e.autodj.live_looks {
                let resp = m::pill_on(ui, &r.name, now == r.name && e.autodj.playing(), 0.0, e.autodj.playing())
                    .on_hover_text(format!("For {} · {} · click to play it now", cat_name(*cat), move_name(r.movement)))
                    .on_disabled_hover_text("Start the Auto DJ to play it");
                if resp.clicked() {
                    play = Some(r.name.clone());
                }
                // its colours
                let (rect, _) = ui.allocate_exact_size(vec2(10.0 * r.palette.len() as f32, 20.0), Sense::hover());
                for (k, c) in r.palette.iter().enumerate() {
                    ui.painter().circle_filled(egui::pos2(rect.left() + 5.0 + 10.0 * k as f32, rect.center().y), 4.0, egui::Color32::from_rgb(c[0], c[1], c[2]));
                }
                ui.add_space(6.0);
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        if busy {
            ui.spinner();
            ui.label(egui::RichText::new("Designing…").size(12.0).color(muted()));
        } else if m::action_on(ui, "New looks now", false, ai_ready && e.autodj.on)
            .on_hover_text("Ask the AI for fresh looks for what is playing now")
            .on_disabled_hover_text(if ai_ready { "Start the Auto DJ first" } else { "Set up AI first (Setup → AI Settings)" })
            .clicked()
        {
            e.autodj.activity.design_live = true;
        }
        if !ai_ready && m::action(ui, "Set up AI…", false).clicked() {
            act.open_ai = true;
        }
    });
    if let Some(name) = play {
        e.autodj_play_look(&name);
    }
}

/// Nothing being recognised or planned right now.
fn a_idle(e: &Engine) -> bool {
    e.autodj.activity.now.is_none()
}

fn card_title(ui: &mut Ui, title: &str, note: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).font(bold(15.0)).color(ink()));
        if !note.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(note).size(12.0).color(muted()));
            });
        }
    });
}

fn listen_card(ui: &mut Ui, e: &mut Engine, assets: &mut super::assets::Assets, dp: &mut DjPanel, sources: &[mothdmx_core::soundcheck::SourceCheck], error: Option<&str>, act: &mut Act) {
    let ctx = ui.ctx().clone();
    m::card(ui, true, |ui| {
        card_title(ui, "What it listens to", "");
        let cur = e.show.autodj.listen.clone();
        let w = tile_w(ui, 3);
        let mut pick: Option<Listen> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let tiles = [
                (Art::DjListenAuto, "Automatic", "This PC's sound, else the microphone", Listen::Auto),
                (Art::DjListenComputer, "This computer", "Spotify, YouTube, BBC Sounds on this PC", Listen::ThisComputer),
                (Art::DjListenMic, "Microphone", "Music from a phone, speaker or TV", Listen::Microphone(String::new())),
            ];
            for (a, label, sub, l) in tiles {
                let on = std::mem::discriminant(&cur) == std::mem::discriminant(&l);
                let tip = match l {
                    Listen::Auto => "This computer's sound while something plays on it (Spotify, YouTube, BBC Sounds), else the microphone",
                    Listen::ThisComputer => "Exactly what this PC plays: no microphone needed, and room noise doesn't get in the way",
                    Listen::Microphone(_) => "For music playing somewhere else: a phone on a Bluetooth speaker, the TV, a party speaker",
                };
                if pic_tile(ui, &assets.art(&ctx, a), label, sub, on, w).on_hover_text(tip).clicked() && !on {
                    pick = Some(l);
                }
            }
        });
        if let Listen::Microphone(dev) = &cur {
            let mics = dp.mics.clone().unwrap_or_default();
            let name = |d: &str| if d.is_empty() { "The default microphone".to_string() } else { d.to_string() };
            let mut chosen = dev.clone();
            egui::ComboBox::from_id_salt("dj-mic").selected_text(name(dev)).width(ui.available_width().min(320.0)).show_ui(ui, |ui| {
                for d in &mics {
                    ui.selectable_value(&mut chosen, d.clone(), name(d));
                }
            });
            if chosen != *dev {
                pick = Some(Listen::Microphone(chosen));
            }
        }
        if let Some(l) = pick {
            e.show.autodj.listen = l;
            act.relisten = true;
        }
        let hint = match &e.show.autodj.listen {
            Listen::Auto => "Best of both: music playing on this PC is heard perfectly (no microphone needed); when nothing plays here it uses the microphone.",
            Listen::ThisComputer => "It hears exactly what this PC plays, whatever the volume, and room noise or people talking don't get in the way.",
            Listen::Microphone(_) => "Point the microphone at a speaker. It works at any volume and keeps to the beat while people talk; move it closer if the Sound meter hardly moves. If the music keeps cutting out, turn off the microphone's noise suppression in Windows' sound settings.",
        };
        m::hint(ui, hint);
        sound::check(ui, e, dp, sources, error, act);
    });
}

/// What kind of music plays: worked out by listening, or set by the user (the show then keeps to its tempo and feel),
/// and with it a tempo it follows within that music's range or keeps exactly.
fn music_card(ui: &mut Ui, e: &mut Engine) {
    m::card(ui, true, |ui| {
        let cur = e.show.autodj.music;
        let note = if cur.set() && e.autodj.on { format!("Playing at {} BPM", e.autodj.bpm.round()) } else { String::new() };
        card_title(ui, "What music is playing", &note);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for t in MusicType::ALL {
                if m::pill(ui, t.name(), cur == t).on_hover_text(t.tip()).clicked() && t != cur {
                    e.show.autodj.music = t;
                    // (an exact tempo is for one kind of music)
                    e.show.autodj.music_bpm = None;
                }
            }
        });
        if !cur.set() {
            m::hint(
                ui,
                "It listens and works out the tempo and how big the music is by itself. If it gets it wrong (drum & bass at half speed, a slow R&B song played too fast), pick the kind of music: the show then always keeps to that music's tempo, and carries on when it can't make out the beat.",
            );
            return;
        }
        let f = cur.feel();
        m::hint(
            ui,
            &format!(
                "Always plays {}: {:.0}-{:.0} BPM. It follows the beat it hears within that (half or double speed is put right), keeps going at the same tempo when it loses the beat, and the singing never makes it go calm. It only goes quiet after a few seconds of silence.",
                cur.name(),
                f.from,
                f.to
            ),
        );
        m::sub_heading(ui, "Tempo");
        let exact = e.show.autodj.music_bpm;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if m::pill(ui, "Follow the beat", exact.is_none()).on_hover_text(format!("Any tempo from {:.0} to {:.0} BPM, as it hears it", f.from, f.to)).clicked() {
                e.show.autodj.music_bpm = None;
            }
            let keep = match exact {
                Some(b) => format!("Exactly {b:.0} BPM"),
                None => "Keep one tempo".into(),
            };
            let tip = "The same tempo all the time, whatever it hears (it still lands on the beats it hears at that tempo)";
            if m::pill(ui, &keep, exact.is_some()).on_hover_text(tip).clicked() && exact.is_none() {
                // (from the tempo playing now, else the music's usual one)
                let now = if e.autodj.on { cur.fold(e.autodj.bpm / e.autodj.tempo_mul.max(0.25)) } else { None };
                e.show.autodj.music_bpm = Some(now.unwrap_or(f.usual).round());
            }
            if let Some(b) = exact {
                for (txt, d, tip) in [("−", -1.0, "1 BPM slower"), ("+", 1.0, "1 BPM faster")] {
                    if m::pill_sized(ui, txt, false, 32.0).on_hover_text(tip).clicked() {
                        e.show.autodj.music_bpm = Some((b + d).clamp(40.0, 250.0));
                    }
                }
            }
        });
    });
}

fn song_card(ui: &mut Ui, e: &mut Engine, dp: &mut DjPanel, ai_ready: bool, act: &mut Act) {
    let mut play: Option<String> = None;
    let mut play_moment: Option<f32> = None;
    m::card(ui, true, |ui| {
        card_title(ui, "Now playing", "");
        match &e.autodj.song {
            Some(s) => {
                ui.horizontal_wrapped(|ui| {
                    if !s.app.is_empty() {
                        let _ = m::pill_on(ui, &s.app, false, 0.0, false);
                    }
                    ui.label(egui::RichText::new(s.label()).font(bold(14.0)).color(ink()));
                });
            }
            None => {
                m::hint(ui, "Nothing playing on this computer. Play music in Spotify, YouTube or BBC Sounds on this PC and its name shows here.");
            }
        }
        // what AudD (and Deezer) said about it
        if let Some(i) = &e.autodj.info {
            let words = i.words();
            if !words.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(words).size(12.0).color(ink()));
                    ui.label(egui::RichText::new(format!("from {}", i.how)).size(11.5).color(muted())).on_hover_text(
                        "What the music services (AudD, Deezer) and the AI said about the song: the Auto DJ plays at its tempo (the AI settles it when the tempo heard is half or double), and uses the genre to pick a style when no AI plan says",
                    );
                });
            }
        }
        if let Some(p) = &e.autodj.plan {
            egui::Frame::default().fill(off_card()).corner_radius(8).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let summary = if p.summary.is_empty() { p.genre.clone() } else { p.summary.clone() };
                    ui.label(egui::RichText::new(summary).font(bold(13.0)).color(ink()));
                    swatches(ui, &p.colours, 16.0);
                });
                let mut bits: Vec<String> = Vec::new();
                for x in [&p.genre, &p.mood] {
                    if !x.is_empty() {
                        bits.push(x.clone());
                    }
                }
                if let Some(b) = p.bpm {
                    bits.push(format!("{} BPM", b.round()));
                }
                bits.push(format!("energy {}%", (p.energy * 100.0).round()));
                if !p.known {
                    bits.push("guessed from the name".into());
                }
                ui.label(egui::RichText::new(bits.join(" · ")).size(12.0).color(muted()));
                // its colours for the quiet parts, the groove and the peaks
                let pals = [("Calm", &p.palettes.calm), ("Groove", &p.palettes.groove), ("Peak", &p.palettes.peak)];
                if pals.iter().any(|(_, v)| v.len() >= 2) {
                    ui.horizontal_wrapped(|ui| {
                        for (name, pal) in pals {
                            if pal.len() >= 2 {
                                ui.label(egui::RichText::new(name).size(12.0).color(muted()));
                                swatches(ui, pal, 14.0);
                                ui.add_space(6.0);
                            }
                        }
                    });
                }
                if !p.looks.is_empty() {
                    ui.label(egui::RichText::new("Looks designed for this song (click one to play it now)").size(12.0).color(muted()));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                        for l in &p.looks {
                            let on = e.autodj.look.kind == LookKind::Show && e.autodj.look.recipe.name == l.recipe.name;
                            let tip = format!("For its {} · {} · {}", cat_name(l.cat), l.recipe.scheme.name(), move_name(l.recipe.movement));
                            if m::pill(ui, &l.recipe.name, on).on_hover_text(tip).clicked() {
                                play = Some(l.recipe.name.clone());
                            }
                        }
                    });
                }
                // (the parts learned by listening are in "AI at work" and win over these)
                if p.known && !p.sections.is_empty() && !e.autodj.parts_learned() {
                    let at = e.autodj.song_seconds(e.clock());
                    let length = e.autodj.song.as_ref().and_then(|s| s.duration);
                    parts_strip(ui, &p.sections, at, length, "as the AI knows it");
                }
            });
        }
        if e.autodj.song.is_some() {
            play_moment = song_moments(ui, e);
        }
        if !e.autodj.ai_note.is_empty() {
            ui.label(egui::RichText::new(&e.autodj.ai_note).size(12.0).color(muted()));
        }
        if ai_ready {
            let use_ai = e.show.autodj.use_ai;
            if m::switch(ui, use_ai, "Plan each song with AI: its name is sent to your AI service (never the sound), which says what colours, energy and tempo suit it", true).clicked() {
                e.show.autodj.use_ai = !use_ai;
            }
        } else {
            m::hint(ui, "With AI set up, the Auto DJ asks it how to light each song (colours that suit it, how big it is, its tempo).");
            if m::action(ui, "Set up AI…", false).clicked() {
                act.open_ai = true;
            }
        }
        m::sub_heading(ui, "Music playing on a phone or a speaker? Type the song");
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 150.0).max(120.0);
            ui.add(egui::TextEdit::singleline(&mut dp.song).hint_text("Song - Artist").desired_width(w));
            if m::action_on(ui, "Use", true, !dp.song.trim().is_empty()).clicked() {
                e.autodj.typed = mothdmx_core::nowplaying::NowPlaying::typed(&dp.song);
            }
            if m::action_on(ui, "Clear", false, e.autodj.typed.is_some()).clicked() {
                e.autodj.typed = None;
                dp.song.clear();
            }
        });
    });
    if let Some(name) = play {
        e.autodj_play_look(&name);
    }
    if let Some(at) = play_moment {
        e.autodj_play_remembered(at);
    }
}

/// The song memory for the song playing: the looks loved in it, at their moments (click one to play it now), and
/// forgetting them. Gives the moment clicked.
fn song_moments(ui: &mut Ui, e: &mut Engine) -> Option<f32> {
    let key = e.autodj.song_key()?;
    let looks = e.show.autodj.memory.looks(&key).to_vec();
    if looks.is_empty() {
        m::hint(ui, "Love a look while this song plays: the next time it plays, that look comes back at the same moment.");
        return None;
    }
    let mut clicked = None;
    ui.label(
        egui::RichText::new("Your moments in this song: they come back at the same time when it plays again (click one to play it now)")
            .size(12.0)
            .color(muted()),
    );
    let now = e.autodj.song_seconds(e.clock()).map(|t| t as f32);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for l in &looks {
            let mut text = dj::memory::mmss(l.at);
            if !l.part.is_empty() {
                text.push_str(&format!(" · {}", l.part));
            }
            text.push_str(&format!(" · {}", l.name()));
            let on = e.autodj.look.remembered == Some(l.at);
            let mut tip = if l.loves > 1 { format!("Loved {} times", l.loves) } else { "Loved once".to_string() };
            if l.after_drop {
                tip.push_str(" · right after the drop: it waits for the drop");
            }
            if now.is_some_and(|t| t > l.at + 8.0) {
                tip.push_str(" · played already this time");
            }
            if m::pill(ui, &text, on).on_hover_text(tip).clicked() {
                clicked = Some(l.at);
            }
        }
        // two clicks, so they aren't forgotten by accident
        let id = ui.id().with("dj-forget-song");
        let t = ui.ctx().input(|i| i.time);
        let armed = ui.ctx().data(|d| d.get_temp::<f64>(id)).is_some_and(|t0| t - t0 < 3.0);
        let text = if armed { "Click again to forget them" } else { "Forget this song's moments" };
        if m::pill(ui, text, armed).on_hover_text("Its loved looks stop coming back (Not this one forgets one at a time)").clicked() {
            if armed {
                e.autodj_forget_song(None);
                ui.ctx().data_mut(|d| d.remove::<f64>(id));
            } else {
                ui.ctx().data_mut(|d| d.insert_temp(id, t));
            }
        }
    });
    clicked
}

fn style_card(ui: &mut Ui, e: &mut Engine, assets: &mut super::assets::Assets) {
    let ctx = ui.ctx().clone();
    m::card(ui, true, |ui| {
        card_title(ui, "Style", "");
        let cur = e.show.autodj.style;
        let w = tile_w(ui, 4);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let tiles = [
                (Style::Party, Art::DjStyleParty, "A bit of everything"),
                (Style::Club, Art::DjStyleClub, "Bigger, faster, strobes"),
                (Style::Chilled, Art::DjStyleChilled, "Slow fades, gentle moves"),
                (Style::Auto, Art::DjStyleAuto, "The AI picks per song"),
            ];
            for (s, a, short) in tiles {
                if pic_tile(ui, &assets.art(&ctx, a), s.name(), short, cur == s, w).on_hover_text(s.tip()).clicked() {
                    e.show.autodj.style = s;
                }
            }
        });
        let wild = e.show.autodj.wild;
        let txt = if wild < 80 {
            "Calm"
        } else if wild < 170 {
            "Lively"
        } else {
            "Wild"
        };
        let f = m::fader(ui, "dj-wild", "How wild", wild, txt, Color32::from_rgb(0xFF, 0x3D, 0x8B), false, false);
        if let Some(v) = f.set {
            e.show.autodj.wild = v;
        }
        m::hint(ui, "How far and fast the moving heads go, and how often the look changes.");
        m::sub_heading(ui, "Strobe");
        ui.horizontal_wrapped(|ui| {
            for s in StrobeUse::ALL {
                if m::pill(ui, s.name(), e.show.autodj.strobe == s).clicked() {
                    e.show.autodj.strobe = s;
                }
            }
        });
        let machines = e.show.autodj.machines;
        m::sub_heading(ui, "Fog, haze, foam, snow and bubbles");
        ui.horizontal_wrapped(|ui| {
            for s in MachineUse::ALL {
                if m::pill(ui, s.name(), machines == s).on_hover_text(s.tip()).clicked() {
                    e.show.autodj.machines = s;
                }
            }
        });
        if machines != MachineUse::Never {
            m::hint(ui, "Fog machines burst for a few seconds and then rest, so the room never fills up. Flame, spark and confetti machines are never set off by the Auto DJ.");
        }
        m::sub_heading(ui, "How fast your moving heads turn");
        ui.horizontal_wrapped(|ui| {
            for s in HeadSpeed::ALL {
                if m::pill(ui, s.name(), e.show.autodj.head_speed == s).on_hover_text(s.tip()).clicked() {
                    e.show.autodj.head_speed = s;
                }
            }
        });
        m::hint(ui, "Heads lagging behind the 3D stage, or never finishing a move before the next one starts? Pick a slower one: the moves get slower and smoother.");
        ui.add_space(4.0);
        let ready = e.show.autodj.ready_for_drop;
        if m::switch(ui, ready, "Get ready for the drop: in the last two bars before it everything goes dark but one beam, so the drop hits harder", true).clicked() {
            e.show.autodj.ready_for_drop = !ready;
        }
        after_drop_part(ui, e);
        let moving = e.show.autodj.always_moving;
        if m::switch(ui, moving, "Always moving: the room never sits still. Heads keep moving, colours and gobos keep changing; only a few seconds of silence makes it go quiet", true).clicked() {
            e.show.autodj.always_moving = !moving;
        }
        taste_part(ui, e);
    });
}

/// How long the lights may stay big and fast after a drop while the music still sounds big.
fn after_drop_part(ui: &mut Ui, e: &mut Engine) {
    m::sub_heading(ui, "After the drop");
    let cur = e.show.autodj.after_drop;
    ui.horizontal_wrapped(|ui| {
        for bars in dj::AFTER_DROP_BARS {
            if m::pill(ui, &dj::after_drop_name(bars), cur == bars).clicked() {
                e.show.autodj.after_drop = bars;
            }
        }
    });
    let hint = if cur == 0 {
        "Off: after the drop the lights simply follow how big the music sounds.".to_string()
    } else {
        // (how long that is at the tempo playing, else a usual dance tempo)
        let bpm = if e.autodj.on { e.autodj.bpm } else { 128.0 };
        let secs = (cur as f32 * 4.0 * 60.0 / bpm.max(30.0)).round() as u32;
        let time = if secs >= 90 { format!("about {} minutes", (secs as f32 / 60.0 * 2.0).round() / 2.0) } else if secs >= 55 { "about a minute".into() } else { format!("about {secs} seconds") };
        format!(
            "The music usually stays big after a drop. For up to {cur} bars ({time} at {bpm:.0} BPM) the lights stay big and fast and change look every 4 bars, as long as it still sounds big; if the music calms down sooner, so do the lights."
        )
    };
    m::hint(ui, &hint);
}

/// What it has learned of the user's taste here (from Love it / Not this one), and a way to start over.
fn taste_part(ui: &mut Ui, e: &mut Engine) {
    m::sub_heading(ui, "What it has learned of your taste");
    let taste = &e.show.autodj.taste;
    if taste.votes == 0 {
        m::hint(ui, "Press Love it or Not this one while it plays: it learns what you like in this room and does more of it.");
        return;
    }
    let (loved, not) = taste.summary();
    if !loved.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(format!("Loves {}", loved.join(", "))).size(12.5).color(ink())).wrap());
    }
    if !not.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(format!("Not keen on {}", not.join(", "))).size(12.5).color(muted())).wrap());
    }
    let votes = taste.votes;
    let songs = e.show.autodj.memory.songs.len();
    ui.horizontal_wrapped(|ui| {
        let mut text = format!("{votes} vote{} so far", if votes == 1 { "" } else { "s" });
        if songs > 0 {
            text.push_str(&format!(" · remembers loved moments in {songs} song{}", if songs == 1 { "" } else { "s" }));
        }
        ui.label(egui::RichText::new(text).size(12.0).color(muted()));
        // two clicks, so it isn't forgotten by accident
        let id = ui.id().with("dj-forget-taste");
        let now = ui.ctx().input(|i| i.time);
        let armed = ui.ctx().data(|d| d.get_temp::<f64>(id)).is_some_and(|t| now - t < 3.0);
        let text = if armed { "Click again to forget it" } else { "Forget what it learned" };
        if m::pill(ui, text, armed).on_hover_text("Start learning your taste again from nothing (the loved moments of songs stay: forget those under Now playing)").clicked() {
            if armed {
                e.autodj_forget_taste();
                ui.ctx().data_mut(|d| d.remove::<f64>(id));
            } else {
                ui.ctx().data_mut(|d| d.insert_temp(id, now));
            }
        }
    });
}

/// "Love it" (a pink button with a heart) or "Not this one" (a skip sign).
fn vote_button(ui: &mut Ui, love: bool, enabled: bool) -> Response {
    let text = if love { "Love it" } else { "Not this one" };
    let g = ui.painter().layout_no_wrap(text.to_string(), bold(12.5), ink());
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 46.0, 32.0), if enabled { Sense::click() } else { Sense::hover() });
    let pink = Color32::from_rgb(0xFF, 0x3D, 0x8B);
    let (fill, stroke, fg) = match (enabled, love) {
        (false, _) => (track_off(), card_border(), faint()),
        (true, true) if resp.is_pointer_button_down_on() => (lerp_col(pink, Color32::BLACK, 0.2), pink, Color32::WHITE),
        (true, true) if resp.hovered() => (lerp_col(pink, Color32::WHITE, 0.12), pink, Color32::WHITE),
        (true, true) => (pink, pink, Color32::WHITE),
        (true, false) if resp.hovered() => (accent_soft(), m::ACCENT, ink()),
        (true, false) => (bg(), card_border(), ink()),
    };
    let p = ui.painter();
    p.rect(r, 8.0, fill, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
    let c = pos2(r.left() + 19.0, r.center().y);
    if love {
        // a heart: two round tops and a point
        let s = 6.0;
        p.circle_filled(pos2(c.x - s * 0.5, c.y - s * 0.3), s * 0.58, fg);
        p.circle_filled(pos2(c.x + s * 0.5, c.y - s * 0.3), s * 0.58, fg);
        p.add(egui::Shape::convex_polygon(vec![pos2(c.x - s * 1.05, c.y - s * 0.1), pos2(c.x + s * 1.05, c.y - s * 0.1), pos2(c.x, c.y + s * 1.05)], fg, Stroke::NONE));
    } else {
        // skip: two arrows and a bar
        let col = if enabled { muted() } else { faint() };
        for dx in [-6.0, 0.0] {
            p.add(egui::Shape::convex_polygon(vec![pos2(c.x + dx - 2.0, c.y - 5.0), pos2(c.x + dx + 4.0, c.y), pos2(c.x + dx - 2.0, c.y + 5.0)], col, Stroke::NONE));
        }
        p.rect_filled(Rect::from_min_size(pos2(c.x + 5.0, c.y - 5.0), vec2(2.0, 10.0)), 1.0, col);
    }
    p.galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, fg);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp.on_hover_text("Vote while the Auto DJ plays to the music")
    }
}

fn quiet_card(ui: &mut Ui, e: &mut Engine, assets: &mut super::assets::Assets) {
    let ctx = ui.ctx().clone();
    m::card(ui, true, |ui| {
        card_title(ui, "When it goes quiet", "");
        let row = |ui: &mut Ui, tex: &TextureHandle, title: &str, add: &mut dyn FnMut(&mut Ui)| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                art(ui.painter(), r, tex);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(title).font(bold(13.0)).color(ink()));
                    ui.horizontal_wrapped(|ui| add(ui));
                });
            });
        };
        let stop_tex = assets.art(&ctx, Art::DjQuiet);
        row(ui, &stop_tex, "When the music stops", &mut |ui: &mut Ui| {
            for q in WhenQuiet::ALL {
                if m::pill(ui, q.name(), e.show.autodj.when_quiet == q).clicked() {
                    e.show.autodj.when_quiet = q;
                }
            }
        });
        let talk_tex = assets.art(&ctx, Art::DjTalk);
        row(ui, &talk_tex, "When someone talks (a DJ between songs, people chatting)", &mut |ui: &mut Ui| {
            for q in WhenTalk::ALL {
                if m::pill(ui, q.name(), e.show.autodj.when_talk == q).clicked() {
                    e.show.autodj.when_talk = q;
                }
            }
        });
    });
}

fn colours_card(ui: &mut Ui, e: &mut Engine) {
    m::card(ui, true, |ui| {
        card_title(ui, "Colours", "");
        // (a party theme picks the colours)
        let themed = e.show.autodj.theme.as_ref().map(|t| t.name.clone());
        if let Some(name) = &themed {
            m::hint(ui, &format!("The {name} theme picks the colours now (Party theme card). Choose No theme there to use these again."));
        }
        ui.horizontal_wrapped(|ui| {
            for c in Colours::ALL {
                let tip = match c {
                    Colours::Song => "The song's own colours when the AI knows them; otherwise colours that look good together",
                    Colours::Mix => "Colours that look good together, a new set every few looks",
                    Colours::Mine => "Only the colours you pick below",
                };
                if m::pill_on(ui, c.name(), e.show.autodj.colours == c, 0.0, themed.is_none())
                    .on_hover_text(tip)
                    .on_disabled_hover_text("A party theme picks the colours while it is on")
                    .clicked()
                {
                    e.show.autodj.colours = c;
                }
            }
        });
        if e.show.autodj.colours == Colours::Mine {
            m::hint(ui, "Pick up to four:");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (name, c) in mothdmx_core::super_override::COLOURS {
                    let on = e.show.autodj.my_colours.contains(&c);
                    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                    let p = ui.painter();
                    p.circle(r.center(), 13.0, col(c), Stroke::new(1.0_f32, card_border()));
                    if on {
                        p.circle_stroke(r.center(), 15.0, Stroke::new(2.5_f32, m::ACCENT));
                        m::tick(p, r.center(), 10.0, m::text_on(col(c)));
                    }
                    if resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        let mine = &mut e.show.autodj.my_colours;
                        if on {
                            mine.retain(|x| *x != c);
                        } else {
                            mine.push(c);
                            if mine.len() > 4 {
                                mine.remove(0);
                            }
                        }
                    }
                }
            });
        }
    });
}

/// Light `id` does `role` in the Auto DJ. A moving head hanging or standing is how it is mounted (the 3D stage and the
/// Move card's pad show it that way too), so that is set on the light itself.
fn dj_role(e: &mut Engine, id: u32, role: Role) {
    match role {
        Role::Ceiling | Role::Table => {
            if let Some(f) = e.show.patch.iter_mut().find(|f| f.id == id) {
                f.mount.hanging = role == Role::Ceiling;
            }
            e.show.autodj.roles.remove(&id);
        }
        _ => {
            // (a machine taking part again while the machines are switched off: switch them on)
            if role == Role::Machine && e.show.autodj.machines == MachineUse::Never {
                e.show.autodj.machines = MachineUse::Moments;
            }
            let auto = e.show.fixture(id).and_then(|f| dj::auto_role(e.show.def_of(f), f));
            if auto == Some(role) {
                e.show.autodj.roles.remove(&id);
            } else {
                e.show.autodj.roles.insert(id, role);
            }
        }
    }
}

fn lights_card(ui: &mut Ui, e: &mut Engine, assets: &mut super::assets::Assets, ai_ready: bool, act: &mut Act) {
    let ctx = ui.ctx().clone();
    m::card(ui, true, |ui| {
        let order = mothdmx_core::room::left_to_right(&e.show);
        // the lights that can take part (not flame, spark or confetti machines), left to right
        let rows: Vec<(u32, String, String, Role, bool)> = order
            .iter()
            .filter_map(|id| e.show.fixture(*id))
            .filter(|f| dj::auto_role(e.show.def_of(f), f).is_some())
            .map(|f| {
                let d = e.show.def_of(f);
                let role = dj::role_of(&e.show.autodj, d, f).unwrap_or(Role::Out);
                (f.id, f.label.clone(), d.display_name(), role, mothdmx_core::super_override::moves(d))
            })
            .collect();
        let count = |r: Role| rows.iter().filter(|x| x.3 == r).count();
        let mut bits = Vec::new();
        for (r, one, many) in [
            (Role::Ceiling, "hanging head", "hanging heads"),
            (Role::Table, "standing head", "standing heads"),
            (Role::Wall, "wall light", "wall lights"),
            (Role::Laser, "laser", "lasers"),
            (Role::Machine, "effect machine", "effect machines"),
            (Role::Out, "left out", "left out"),
        ] {
            let n = count(r);
            if n > 0 {
                bits.push(format!("{n} {}", if n == 1 { one } else { many }));
            }
        }
        card_title(ui, "Your lights", &bits.join(" · "));
        m::hint(ui, "The Auto DJ lights the room as one show: it looks at where each light is in the 3D stage, what it can do and where its beam can reach, and gives the lights parts that work together. Moving heads: say whether each one hangs from the ceiling or stands on a table.");
        // what it sees: one line a light, and what to fix
        let rig = {
            let eng = &mut *e;
            eng.autodj.refresh_rig(&eng.show).clone()
        };
        for note in rig.notes() {
            egui::Frame::default().fill(themed(Color32::from_rgb(0xFF, 0xF4, 0xE0))).corner_radius(6).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(&note).size(12.0).color(themed(Color32::from_rgb(0x8A, 0x4B, 0x00))));
                    if note.contains("3D stage") && m::action(ui, "Open the 3D stage…", false).clicked() {
                        act.open_stage = true;
                    }
                });
            });
        }
        for (id, label, kind, role, moves) in rows {
            ui.horizontal(|ui| {
                let a = match role {
                    Role::Ceiling => Art::DjRoleCeiling,
                    Role::Table => Art::DjRoleTable,
                    Role::Wall => Art::DjRoleWall,
                    Role::Laser => Art::DjDrop,
                    Role::Machine => Art::QuickFog,
                    Role::Out => Art::DjRoleOut,
                };
                let (r, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                art(ui.painter(), r, &assets.art(&ctx, a));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
                    let g = m::clipped(ui, &format!("{label}  ·  {kind}"), bold(12.0), ink(), ui.available_width());
                    let (lr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
                    ui.painter().galley(lr.left_top(), g, ink());
                    if let Some(l) = rig.light(id) {
                        ui.add(egui::Label::new(egui::RichText::new(rig.describe(l)).size(11.5).color(muted())).wrap());
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                        let auto = e.show.fixture(id).and_then(|f| dj::auto_role(e.show.def_of(f), f));
                        let choices: &[Role] = match auto {
                            Some(Role::Laser) => &[Role::Laser, Role::Out],
                            Some(Role::Machine) => &[Role::Machine, Role::Out],
                            _ if moves => &[Role::Ceiling, Role::Table, Role::Wall, Role::Out],
                            _ => &[Role::Wall, Role::Out],
                        };
                        for &c in choices {
                            let tip = match c {
                                Role::Ceiling => "It hangs upside down from the ceiling or a bar (the 3D stage shows it that way too): its beams go to the floor and the walls in front",
                                Role::Table => "It stands on a table or the floor (the 3D stage shows it that way too): its beams go to the ceiling and the walls",
                                Role::Wall => "It stays still and lights up with colour, like a PAR on a wall",
                                Role::Laser => "A laser: the Auto DJ switches it on and off with its looks (on the beat, taking turns) and changes its pattern",
                                Role::Machine => "An effect machine: fog bursts on the drops, haze while the music plays, foam / snow / bubbles in big moments (Style → Fog, haze, foam…)",
                                Role::Out => "Left out: it keeps doing what plays underneath",
                            };
                            if m::pill(ui, c.name(), role == c).on_hover_text(tip).clicked() {
                                dj_role(e, id, c);
                            }
                        }
                    });
                });
            });
        }
        room_looks(ui, e, ai_ready, act);
        ui.add_space(4.0);
        m::hint(ui, &walls_line(e));
        let auto_start = e.show.autodj.start_with_app;
        if m::switch(ui, auto_start, "Start the Auto DJ when MothDMX opens this location", true).clicked() {
            e.show.autodj.start_with_app = !auto_start;
        }
        ui.horizontal_wrapped(|ui| {
            if m::action(ui, "Place your lights in the 3D stage…", false).clicked() {
                act.open_stage = true;
            }
            ui.label(egui::RichText::new("so it knows where the floor, the walls and the ceiling are").size(12.0).color(muted()));
        });
    });
}

/// The looks the AI designed for the lights in this room: what it said each light does, the looks (click one to play it
/// now), and designing them (again).
fn room_looks(ui: &mut Ui, e: &mut Engine, ai_ready: bool, act: &mut Act) {
    ui.add_space(6.0);
    m::sub_heading(ui, "Looks made for your room");
    let busy = e.autodj.activity.now.as_ref().is_some_and(|(w, _)| w.starts_with("Designing looks"));
    let mut play = None;
    if e.autodj.room_looks.is_empty() {
        m::hint(ui, "The AI can design looks for these lights: where each one is, what it can do and where its beam reaches go to your AI service (nothing about the music), and it makes looks that use them together. The Auto DJ plays them now and then with every song.");
    } else {
        if !e.autodj.room_summary.is_empty() {
            ui.label(egui::RichText::new(format!("\"{}\"", e.autodj.room_summary)).font(bold(12.5)).color(ink()));
        }
        for part in &e.autodj.room_notes {
            ui.add(egui::Label::new(egui::RichText::new(format!("•  {part}")).size(12.0).color(muted())).wrap());
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let now = e.autodj.look.recipe.name.clone();
            for (cat, r) in &e.autodj.room_looks {
                let resp = m::pill_on(ui, &r.name, now == r.name && e.autodj.playing(), 0.0, e.autodj.playing())
                    .on_hover_text(format!("For {} · {} · click to play it now", cat_name(*cat), move_name(r.movement)))
                    .on_disabled_hover_text("Start the Auto DJ to play it");
                if resp.clicked() {
                    play = Some(r.name.clone());
                }
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        let label = if e.autodj.room_looks.is_empty() { "Design looks for my room" } else { "Design them again" };
        if busy {
            ui.spinner();
            ui.label(egui::RichText::new("Designing…").size(12.0).color(muted()));
        } else if m::action_on(ui, label, e.autodj.room_looks.is_empty(), ai_ready)
            .on_hover_text("Sends where your lights are, what they can do and reach to your AI service, and gets looks for them")
            .on_disabled_hover_text("Set up AI first (Setup → AI Settings)")
            .clicked()
        {
            e.autodj_design_room();
        }
        if !ai_ready && m::action(ui, "Set up AI…", false).clicked() {
            act.open_ai = true;
        }
    });
    if let Some(name) = play {
        e.autodj_play_look(&name);
    }
}

/// Which heads are up against a wall (they never shine at it), and how to change it.
fn walls_line(e: &Engine) -> String {
    use mothdmx_core::moves::{Against, Preset};
    let against: Vec<String> = e
        .show
        .patch
        .iter()
        .filter(|f| e.show.def_of(f).body().moves())
        .filter_map(|f| {
            let a = Against::of(&f.keep_out);
            let walls: Vec<&str> = Against::WALLS
                .iter()
                .zip([a.back, a.left, a.right, a.front])
                .filter(|(_, on)| *on)
                .map(|(w, _): (&Preset, bool)| w.wall_name())
                .collect();
            (!walls.is_empty()).then(|| format!("{} ({})", f.label, walls.join(", ")))
        })
        .collect();
    if against.is_empty() {
        "Every head shines all round. One right up against a wall? Right-click it in the 3D stage so it never shines at the wall.".into()
    } else {
        format!("Up against a wall (never shines at it): {}. Right-click a head in the 3D stage to change it.", against.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::FixtureDef;
    use mothdmx_core::sequence::Step;
    use mothdmx_core::show::Show;

    #[test]
    fn a_kept_moment_becomes_a_scene_or_goes_on_the_first_free_button() {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_rgb());
        show.patch_fixtures(d, 2, 0, Some(1));
        let mut e = Engine::new(show);
        let mut st = super::super::windows::WindowStates::default();
        let scene = |name: &str| Sequence::new(name, vec![Step::default()]);
        let said = keep_scene(&mut e, &mut st, scene("Big swing"), false);
        assert!(said.contains("\"Big swing\""), "{said}");
        // the same name again gets a number
        keep_scene(&mut e, &mut st, scene("Big swing"), false);
        let names: Vec<&str> = e.show.sequences.iter().map(|q| q.name.as_str()).collect();
        assert_eq!(names, ["Big swing", "Big swing 2"]);
        // a button: the first free one, its own scene named like a recorded button
        e.show.buttons.resize(1, Default::default());
        e.show.buttons[0].label = "Taken".into();
        let said = keep_scene(&mut e, &mut st, scene("  "), true);
        assert!(said.contains("button 2") && said.contains("page 1"), "{said}");
        let b = &e.show.buttons[1];
        assert_eq!(b.label, "Party moment");
        assert_eq!(e.show.sequences[b.sequence.unwrap()].name, "Button 2: Party moment");
        assert!(super::super::control::is_button_scene(&e.show.sequences[b.sequence.unwrap()].name), "kept out of the scene lists");
        // every button taken
        for b in e.show.buttons.iter_mut() {
            b.label = "x".into();
        }
        let n = e.show.sequences.len();
        assert!(keep_scene(&mut e, &mut st, scene("y"), true).contains("in use"));
        assert_eq!(e.show.sequences.len(), n);
    }
}
