//! The Auto DJ's "Party theme" card: pick a theme (Halloween, Christmas, summer...) and the show keeps to its colours,
//! gobos, looks and moments while it still follows the music. The theme playing can be changed (its colours, gobos,
//! looks, moments, strobe, rainbows, fog and snow) and kept as the user's own; or the user describes the party in a few
//! words and the AI makes a theme (`mothdmx_core::autodj::themes`, the song watcher asks).

use super::super::assets::{Art, Assets};
use super::super::modern as m;
use super::super::theme::*;
use super::{art, card_title, col, Act, DjPanel};
use eframe::egui::{self, pos2, vec2, Align2, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use mothdmx_core::autodj::themes::{self, GoboUse, Theme, MOMENT_KEYS, MOMENT_WORDS};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{GoboPic, GoboShape};

/// A built-in theme's picture (by its key).
pub(super) fn theme_art(key: &str) -> Option<Art> {
    Some(match key {
        "halloween" => Art::ThemeHalloween,
        "christmas" => Art::ThemeChristmas,
        "winter" => Art::ThemeWinter,
        "spring" => Art::ThemeSpring,
        "summer" => Art::ThemeSummer,
        "autumn" => Art::ThemeAutumn,
        "valentine" => Art::ThemeValentine,
        "newyear" => Art::ThemeNewYear,
        "easter" => Art::ThemeEaster,
        "birthday" => Art::ThemeBirthday,
        "disco" => Art::ThemeDisco,
        "tropical" => Art::ThemeTropical,
        "space" => Art::ThemeSpace,
        "bonfire" => Art::ThemeBonfire,
        _ => return None,
    })
}

/// What a theme tile shows: a picture, the theme's colours, or "no theme".
enum Pic {
    Art(Art),
    Colours(Vec<[u8; 3]>),
    None,
}

/// A small tile to choose a theme: its picture, its name and a line under it (accent when it says something is coming
/// up); outlined when chosen.
fn tile(ui: &mut Ui, assets: &mut Assets, pic: &Pic, name: &str, sub: &str, sub_accent: bool, on: bool, w: f32) -> Response {
    let ctx = ui.ctx().clone();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 94.0), Sense::click());
    let (fill, stroke) = if on {
        (accent_soft(), Stroke::new(2.5_f32, m::ACCENT))
    } else if resp.hovered() {
        (accent_soft(), Stroke::new(1.0_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    let p = ui.painter();
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    let pr = Rect::from_center_size(pos2(r.center().x, r.top() + 30.0), vec2(48.0, 46.0));
    match pic {
        Pic::Art(a) => art(p, pr, &assets.art(&ctx, *a)),
        Pic::Colours(cs) => {
            // the colours as overlapping spots of light
            let n = cs.len().clamp(1, 5);
            for (k, c) in cs.iter().take(5).enumerate() {
                let a = std::f32::consts::TAU * k as f32 / n as f32 - 1.5;
                let off = if n == 1 { vec2(0.0, 0.0) } else { vec2(a.cos(), a.sin()) * 10.0 };
                p.circle(pr.center() + off, 12.0, col(*c), Stroke::new(1.0_f32, card_border()));
            }
        }
        Pic::None => {
            // a circle with a line through it: no theme
            p.circle_stroke(pr.center(), 17.0, Stroke::new(3.0_f32, faint()));
            p.line_segment([pr.center() + vec2(-12.0, 12.0), pr.center() + vec2(12.0, -12.0)], Stroke::new(3.0_f32, faint()));
        }
    }
    if on {
        p.circle_filled(r.right_top() + vec2(-10.0, 10.0), 5.0, super::GO);
    }
    let g = m::clipped(ui, name, bold(12.0), ink(), r.width() - 8.0);
    ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.top() + 56.0), g, ink());
    if !sub.is_empty() {
        let c = if sub_accent { accent_dark() } else { muted() };
        let g = m::clipped(ui, sub, if sub_accent { bold(10.5) } else { m::font(10.5) }, c, r.width() - 8.0);
        ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.top() + 74.0), g, c);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A drawn gobo shape as the screens show it (a gobo of that shape).
fn shape_pic(s: GoboShape) -> GoboPic {
    let count = match s {
        GoboShape::Star => 5,
        GoboShape::Dots | GoboShape::Petals => 6,
        GoboShape::Rays => 8,
        GoboShape::Lines | GoboShape::Polygon => 5,
        GoboShape::Spiral | GoboShape::Rings => 3,
        GoboShape::Breakup => 7,
        _ => 1,
    };
    GoboPic { shape: s, count, size: if s == GoboShape::Dots { 40 } else { 80 }, turn: 0, invert: false }
}

/// The gobo shapes a theme can pick, in the order shown.
const SHAPES: [GoboShape; 12] = [
    GoboShape::Star,
    GoboShape::Dots,
    GoboShape::Rays,
    GoboShape::Petals,
    GoboShape::Spiral,
    GoboShape::Breakup,
    GoboShape::Cross,
    GoboShape::Rings,
    GoboShape::Ring,
    GoboShape::Spot,
    GoboShape::Polygon,
    GoboShape::Lines,
];

/// A moment's name for the screens.
fn moment_name(key: &str) -> &'static str {
    match key {
        "lightning" => "Lightning",
        "blackout" => "Blackout hits",
        "blinder" => "Crowd blinders",
        "fireworks" => "Fireworks",
        _ => "Wall wash",
    }
}

/// How often, in words, for weight `w`.
fn often(w: f32) -> &'static str {
    MOMENT_WORDS.iter().min_by(|a, b| (a.1 - w).abs().total_cmp(&(b.1 - w).abs())).map(|x| x.0).unwrap_or("usual")
}

/// The party theme card.
pub(super) fn theme_card(ui: &mut Ui, e: &mut Engine, assets: &mut Assets, dp: &mut DjPanel, ai_ready: bool, act: &mut Act) {
    let suggestion = themes::coming_up(themes::today());
    let mut pick: Option<Option<Theme>> = None;
    m::card(ui, true, |ui| {
        card_title(ui, "Party theme", &suggestion.text);
        m::hint(
            ui,
            "Pick a theme and the whole show keeps to it: only its colours, its gobos and the looks that suit it, while the Auto DJ still follows the music, the build-ups and the drops.",
        );
        let cur = e.show.autodj.theme.clone();
        let mine = e.show.autodj.my_themes.clone();
        let is_mine = |t: &Theme| mine.iter().any(|x| x.name == t.name);
        // (as many tiles of about 100 points as fit across, the row filled)
        let avail = ui.available_width() + 8.0;
        let w = (avail / (avail / 106.0).floor().max(1.0) - 8.5).clamp(92.0, 124.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if tile(ui, assets, &Pic::None, "No theme", "anything goes", false, cur.is_none(), w).on_hover_text("No theme: every colour, look and gobo").clicked() {
                pick = Some(None);
            }
            // the one coming up first, then the others
            let mut order: Vec<&themes::BuiltIn> = themes::BUILT_IN.iter().collect();
            order.sort_by_key(|b| b.key != suggestion.key);
            for b in order {
                let on = cur.as_ref().is_some_and(|t| t.art == b.key && !is_mine(t));
                let sub = if b.key == suggestion.key {
                    match suggestion.days {
                        Some(0) => "today!".to_string(),
                        Some(1) => "tomorrow".to_string(),
                        Some(n) => format!("in {n} days"),
                        None => "now".to_string(),
                    }
                } else {
                    String::new()
                };
                let pic = theme_art(b.key).map(Pic::Art).unwrap_or(Pic::None);
                if tile(ui, assets, &pic, b.name, &sub, !sub.is_empty(), on, w).on_hover_text(b.note).clicked() {
                    pick = Some(Some(b.theme()));
                }
            }
            for t in &mine {
                let on = cur.as_ref().is_some_and(|c| c.name == t.name);
                let pic = match theme_art(&t.art) {
                    Some(a) => Pic::Art(a),
                    None => Pic::Colours(t.usable()),
                };
                let sub = if t.asked.is_empty() { "yours" } else { "made by the AI" };
                let tip = if t.note.is_empty() { t.name.clone() } else { t.note.clone() };
                if tile(ui, assets, &pic, &t.name, sub, false, on, w).on_hover_text(tip).clicked() {
                    pick = Some(Some(t.clone()));
                }
            }
            if tile(ui, assets, &Pic::Art(Art::ThemeMine), "Make your own", "your colours", false, false, w)
                .on_hover_text("Start a theme of your own from the colours playing now: change its colours, gobos and looks below, then keep it")
                .clicked()
            {
                let mut colours: Vec<[u8; 3]> = Vec::new();
                for c in e.autodj.look.palette.iter().chain(cur.as_ref().map(|t| t.colours.as_slice()).unwrap_or(&[])) {
                    if !colours.contains(c) && colours.len() < 4 {
                        colours.push(*c);
                    }
                }
                if colours.len() < 2 {
                    colours = vec![[255, 0, 170], [0, 220, 255], [255, 210, 0]];
                }
                let n = (1..).find(|k| !mine.iter().any(|t| t.name == format!("My theme {k}"))).unwrap_or(1);
                let t = Theme { name: format!("My theme {n}"), colours, ..Theme::default() };
                dp.theme_name = t.name.clone();
                pick = Some(Some(t));
            }
            if tile(ui, assets, &Pic::Art(Art::ThemeAi), "Describe it", "the AI makes it", false, false, w)
                .on_hover_text("Describe your party in a few words and the AI makes a theme for it (below)")
                .clicked()
            {
                dp.theme_focus = true;
            }
        });
        if let Some(t) = cur {
            ui.add_space(4.0);
            editor(ui, e, assets, dp, t, is_mine(e.show.autodj.theme.as_ref().unwrap()));
        }
        ui.add_space(6.0);
        ai_box(ui, e, dp, ai_ready, act);
    });
    if let Some(t) = pick {
        if let Some(t) = &t {
            dp.theme_name = if t.art.is_empty() || e.show.autodj.my_themes.iter().any(|x| x.name == t.name) { t.name.clone() } else { format!("My {}", t.name) };
        }
        e.autodj_set_theme(t);
    }
}

/// The theme playing: what it is, and changing its colours, gobos, looks, moments and the rest. Edits go into the
/// theme playing, and into the user's own copy when it is one of theirs.
fn editor(ui: &mut Ui, e: &mut Engine, assets: &mut Assets, dp: &mut DjPanel, before: Theme, mine: bool) {
    let ctx = ui.ctx().clone();
    let mut t = before.clone();
    let mut play_look: Option<String> = None;
    let mut keep = false;
    let mut forget = false;
    egui::Frame::default().fill(off_card()).corner_radius(8).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
            match theme_art(&t.art) {
                Some(a) => art(ui.painter(), r, &assets.art(&ctx, a)),
                None => super::swatches(ui, &t.usable(), 14.0),
            }
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(format!("{} is on", t.name)).font(bold(15.0)).color(ink()));
                if !t.note.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(&t.note).size(12.5).color(muted())).wrap());
                }
                if !t.asked.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(format!("Made by the AI from \"{}\"", t.asked)).size(12.0).color(muted())).wrap());
                }
            });
        });
        // its colours: click one to take it out, + to add
        m::sub_heading(ui, "Its colours (the only ones the lights use)");
        let colours = t.usable();
        let mut remove: Option<[u8; 3]> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for c in &colours {
                let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                let p = ui.painter();
                p.circle(r.center(), 13.0, col(*c), Stroke::new(1.0_f32, card_border()));
                if resp.hovered() && colours.len() > 1 {
                    let x = Stroke::new(2.0_f32, m::text_on(col(*c)));
                    p.line_segment([r.center() + vec2(-5.0, -5.0), r.center() + vec2(5.0, 5.0)], x);
                    p.line_segment([r.center() + vec2(-5.0, 5.0), r.center() + vec2(5.0, -5.0)], x);
                }
                let tip = if colours.len() > 1 { "Click to take this colour out" } else { "A theme needs at least one colour" };
                if resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && colours.len() > 1 {
                    remove = Some(*c);
                }
            }
            let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
            let p = ui.painter();
            let s = Stroke::new(1.5_f32, if dp.theme_add { m::ACCENT } else { muted() });
            p.circle_stroke(r.center(), 13.0, s);
            p.line_segment([r.center() + vec2(-6.0, 0.0), r.center() + vec2(6.0, 0.0)], s);
            p.line_segment([r.center() + vec2(0.0, -6.0), r.center() + vec2(0.0, 6.0)], s);
            if resp.on_hover_text("Add a colour").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                dp.theme_add = !dp.theme_add;
            }
        });
        if let Some(c) = remove {
            t.set_colours(colours.iter().copied().filter(|x| *x != c).collect());
        }
        if dp.theme_add {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                ui.label(egui::RichText::new("Add:").size(12.0).color(muted()));
                for (name, c) in mothdmx_core::super_override::COLOURS {
                    let have = t.colours.contains(&c);
                    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                    ui.painter().circle(r.center(), 11.0, col(c), Stroke::new(1.0_f32, card_border()));
                    if have {
                        m::tick(ui.painter(), r.center(), 8.0, m::text_on(col(c)));
                    }
                    if resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !have && t.colours.len() < 8 {
                        let mut v = t.colours.clone();
                        v.push(c);
                        t.set_colours(v);
                    }
                }
            });
        }
        // gobos
        m::sub_heading(ui, "Gobos");
        ui.horizontal_wrapped(|ui| {
            for g in GoboUse::ALL {
                if m::pill(ui, g.name(), t.gobos == g).clicked() {
                    t.gobos = g;
                }
            }
        });
        let gobo_lights: Vec<_> = e.show.patch.iter().map(|f| e.show.def_of(f)).filter(|d| d.gobo_wheels.first().is_some_and(|w| w.slots.len() > 1)).collect();
        if t.gobos != GoboUse::Never {
            if gobo_lights.is_empty() {
                m::hint(ui, "None of your lights has gobos.");
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for s in SHAPES {
                        let on = t.gobo_shapes.contains(&s);
                        let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                        let p = ui.painter();
                        super::super::wheels::paint_gobo(p, r.shrink(3.0), &shape_pic(s));
                        if on {
                            p.circle_stroke(r.center(), 16.5, Stroke::new(2.5_f32, m::ACCENT));
                        } else if resp.hovered() {
                            p.circle_stroke(r.center(), 16.5, Stroke::new(1.0_f32, m::ACCENT));
                        }
                        let tip = format!("{} {}", if on { "Using gobos with" } else { "Use gobos with" }, themes::shape_name(s));
                        if resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            if on {
                                t.gobo_shapes.retain(|x| *x != s);
                            } else {
                                t.gobo_shapes.push(s);
                            }
                        }
                    }
                });
                // which of the lights' gobos suit it
                let mut fits: Vec<String> = Vec::new();
                for d in &gobo_lights {
                    for k in t.gobo_slots(d) {
                        let n = d.gobo_wheels[0].slots[k].name();
                        if !fits.contains(&n) {
                            fits.push(n);
                        }
                    }
                }
                let line = if fits.is_empty() {
                    "None of your lights' gobos is one of these shapes (drawn in the gobo maker) or has a name that suits the theme, so any of them plays.".to_string()
                } else {
                    format!("Your gobos that suit it: {}.", fits.iter().take(8).cloned().collect::<Vec<_>>().join(", "))
                };
                m::hint(ui, &line);
            }
        }
        // the looks it plays
        let looks: Vec<String> = t.looks.iter().cloned().chain(t.own_looks.iter().map(|l| l.recipe.name.clone())).collect();
        m::sub_heading(ui, &if looks.is_empty() { "Looks: any".to_string() } else { format!("The {} looks it plays (click one to see it now)", looks.len()) });
        if !looks.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                let now = e.autodj.look.name();
                let playing = e.autodj.playing();
                for name in &looks {
                    let own = t.own_looks.iter().any(|l| &l.recipe.name == name);
                    let tip = mothdmx_core::autodj::looks::TEMPLATES.iter().find(|x| &x.name == name).map(|x| x.describe()).unwrap_or_else(|| "Designed by the AI for this theme".into());
                    let resp = m::pill_on(ui, name, playing && now == *name, 0.0, playing)
                        .on_hover_text(if own { format!("{tip} (made for this theme)") } else { tip })
                        .on_disabled_hover_text("Start the Auto DJ to see it");
                    if resp.clicked() {
                        play_look = Some(name.clone());
                    }
                }
            });
        }
        // moments: click to change how often
        m::sub_heading(ui, "Moments (click to change how often)");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for k in MOMENT_KEYS {
                let w = t.moment_weight(k) as f32;
                let word = often(w);
                let lit = w > 1.0;
                if m::pill(ui, &format!("{}: {word}", moment_name(k)), lit)
                    .on_hover_text("Never → less → usual → more → lots")
                    .clicked()
                {
                    let i = MOMENT_WORDS.iter().position(|x| x.0 == word).unwrap_or(2);
                    t.moments.insert(k.to_string(), MOMENT_WORDS[(i + 1) % MOMENT_WORDS.len()].1);
                }
            }
        });
        m::sub_heading(ui, "Also");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let flag = |ui: &mut Ui, v: &mut bool, name: &str, tip: &str| {
                if m::pill(ui, name, *v).on_hover_text(tip).clicked() {
                    *v = !*v;
                }
            };
            flag(ui, &mut t.strobe, "Strobe", "The strobe may flash (as the Style card allows: on the drops, or lots)");
            flag(ui, &mut t.rainbow, "Rainbows", "Rainbow looks show every colour; off, they play the theme's colours blended");
            flag(ui, &mut t.fog, "More fog", "Fog bursts in more looks (with a fog machine, as the Style card allows)");
            flag(ui, &mut t.foam, "More snow, foam, bubbles", "The snow, foam and bubble machines run in more looks (as the Style card allows)");
        });
        // keep it as the user's own, or forget it
        ui.add_space(4.0);
        if mine {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("One of your themes: changes are kept.").size(12.0).color(muted()));
                let id = ui.id().with("dj-forget-theme");
                let now = ui.ctx().input(|i| i.time);
                let armed = ui.ctx().data(|d| d.get_temp::<f64>(id)).is_some_and(|x| now - x < 3.0);
                if m::pill(ui, if armed { "Click again to forget it" } else { "Forget this theme" }, armed).clicked() {
                    if armed {
                        forget = true;
                        ui.ctx().data_mut(|d| d.remove::<f64>(id));
                    } else {
                        ui.ctx().data_mut(|d| d.insert_temp(id, now));
                    }
                }
            });
        } else if !t.as_built() {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 260.0).max(120.0);
                ui.add(egui::TextEdit::singleline(&mut dp.theme_name).hint_text("Its name").desired_width(w));
                keep = m::action_on(ui, "Keep as my theme", true, !dp.theme_name.trim().is_empty()).on_hover_text("Keep it with your themes to pick again").clicked();
                if let Some(b) = t.built_in() {
                    if m::action(ui, "Put it back", false).on_hover_text(format!("{} as it was", b.name)).clicked() {
                        t = b.theme();
                    }
                }
            });
        }
    });
    let colours_changed = t.colours != before.colours;
    if keep {
        t.name = dp.theme_name.trim().chars().take(30).collect();
        e.autodj_keep_theme(t.clone());
    }
    if forget {
        e.show.autodj.my_themes.retain(|x| x.name != t.name);
        e.autodj_set_theme(None);
        return;
    }
    if t != before {
        if mine {
            e.autodj_keep_theme(t.clone());
        }
        if colours_changed {
            // (the new colours show at once)
            e.autodj_set_theme(Some(t));
        } else {
            e.show.autodj.theme = Some(t);
        }
    }
    if let Some(name) = play_look {
        e.autodj_play_look(&name);
    }
}

/// "Describe your party": the AI makes a theme from the user's words.
fn ai_box(ui: &mut Ui, e: &mut Engine, dp: &mut DjPanel, ai_ready: bool, act: &mut Act) {
    m::sub_heading(ui, "Describe your party and the AI makes a theme for it");
    let busy = e.autodj.activity.theme_busy || e.autodj.activity.make_theme.is_some();
    let mut go = false;
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 110.0).max(140.0);
        let resp = ui.add_enabled(
            ai_ready && !busy,
            egui::TextEdit::singleline(&mut dp.theme_words).hint_text("e.g. a spooky graveyard with green fog · Ibiza sunset · a unicorn birthday").desired_width(w),
        );
        if dp.theme_focus {
            resp.request_focus();
            dp.theme_focus = false;
        }
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            go = true;
        }
        go |= m::action_on(ui, "Make it", true, ai_ready && !busy && !dp.theme_words.trim().is_empty())
            .on_hover_text("Sends your words, the looks to choose from and your lights' gobos to your AI service (nothing about the music)")
            .on_disabled_hover_text(if ai_ready { "Type a few words about the party first" } else { "Set up AI first (Setup → AI Settings)" })
            .clicked();
    });
    if go && ai_ready && !dp.theme_words.trim().is_empty() {
        e.autodj_make_theme(&dp.theme_words);
    }
    if busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(egui::RichText::new("Making your theme…").size(12.5).color(muted()));
        });
    } else if let Some((ok, said)) = &e.autodj.activity.theme_said {
        let c = if *ok { super::GO } else { m::CHANGED };
        ui.add(egui::Label::new(egui::RichText::new(said).size(12.5).color(c)).wrap());
    }
    if !ai_ready {
        ui.horizontal_wrapped(|ui| {
            m::hint(ui, "Needs AI: set it up once and describe any party (a film night, a football final, a tropical birthday).");
            if m::action(ui, "Set up AI…", false).clicked() {
                act.open_ai = true;
            }
        });
    }
}

/// The theme playing as a chip with its picture (the status card).
pub(super) fn theme_chip(ui: &mut Ui, assets: &mut Assets, t: &Theme) {
    let ctx = ui.ctx().clone();
    let g = ui.painter().layout_no_wrap(t.name.clone(), bold(12.0), ink());
    let (r, _) = ui.allocate_exact_size(vec2(g.size().x + 40.0, 26.0), Sense::hover());
    let p = ui.painter();
    p.rect(r, 13.0, accent_soft(), Stroke::new(1.0_f32, m::ACCENT), StrokeKind::Inside);
    let pic = Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), vec2(20.0, 20.0));
    match theme_art(&t.art) {
        Some(a) => art(p, pic, &assets.art(&ctx, a)),
        None => {
            for (k, c) in t.usable().iter().take(3).enumerate() {
                p.circle_filled(pic.center() + vec2(-5.0 + 5.0 * k as f32, 0.0), 5.0, col(*c));
            }
        }
    }
    p.text(pos2(r.left() + 30.0, r.center().y), Align2::LEFT_CENTER, &t.name, bold(12.0), ink());
}
