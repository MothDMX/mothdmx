//! Right-click menus for the things people make (scenes, shows, movement patterns, override buttons), the same on
//! every screen: play, edit, rename, duplicate, delete. Menus change names and copies straight away; everything that
//! needs another screen (editing) or a question (deleting) goes through a queue (`request`) that the app handles after
//! drawing (`App::handle_manage`), so a menu can be opened from anywhere without borrowing the whole app.
//! Deleting asks first, saying what else uses it (`Show::scene_uses`).

use super::control;
use super::modern as m;
use super::theme::*;
use eframe::egui::{self, Id, RichText, Ui};
use mothdmx_core::engine::Engine;
use mothdmx_core::moves::{self as mv, PatternRef};
use mothdmx_core::sequence::Repeat;
use mothdmx_core::timeline::Clip;

/// Something that can be deleted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Scene(usize),
    Show(usize),
    Pattern(usize),
    Button(usize),
}

/// What a menu asks the app to do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    /// Open the scene in "Save this look" (Fixture control) to change its steps.
    EditScene(usize),
    /// Open the show in the Shows tab.
    EditShow(usize),
    /// Use a pattern in the Moves tab.
    UsePattern(PatternRef),
    /// Open the pattern in the Moves tab's drawing area (a built-in one: a copy).
    EditPattern(PatternRef),
    /// Open the button in the Buttons tab's editor.
    EditButton(usize),
    /// Ask before deleting.
    Delete(Target),
}

fn queue_id() -> Id {
    Id::new("manage-acts")
}

/// Ask the app to do `act` after this frame.
pub fn request(ctx: &egui::Context, act: Act) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<Act>>(queue_id()).push(act));
}

/// What was asked this frame.
pub fn take(ctx: &egui::Context) -> Vec<Act> {
    ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Vec<Act>>(queue_id())))
}

fn title(ui: &mut Ui, kind: &str, name: &str) {
    ui.label(RichText::new(kind).size(11.0).color(muted()));
    ui.label(RichText::new(name).font(bold(13.5)).color(ink()));
    ui.add_space(2.0);
}

fn rename(ui: &mut Ui, name: &mut String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Name").size(12.0).color(muted()));
        name_field(ui, name, 180.0);
    });
}

/// A menu line that is on or off: a tick and a highlight when on. Returns true when clicked.
fn option(ui: &mut Ui, on: bool, text: &str) -> bool {
    // (Segoe UI has no tick character: it is drawn)
    let b = egui::Button::new(RichText::new(format!("      {text}")).color(if on { accent_dark() } else { ink() }));
    let r = ui.add(if on { b.fill(accent_soft()) } else { b });
    if on {
        m::tick(ui.painter(), r.rect.left_center() + egui::vec2(11.0, 0.0), 9.0, accent_dark());
    }
    r.clicked()
}

/// One of a few choices in a row: light highlight when chosen. Returns true when clicked.
pub fn choice(ui: &mut Ui, on: bool, text: &str) -> bool {
    let b = egui::Button::new(RichText::new(text).color(if on { accent_dark() } else { ink() }));
    ui.add(if on { b.fill(accent_soft()).stroke(egui::Stroke::new(1.0_f32, m::ACCENT)) } else { b }).clicked()
}

/// A name box inside a menu (looks like a field).
pub fn name_field(ui: &mut Ui, name: &mut String, width: f32) {
    ui.add(egui::TextEdit::singleline(name).desired_width(width).background_color(themed(egui::Color32::from_rgb(0xF2, 0xF5, 0xF8))));
}

fn delete_item(ui: &mut Ui, text: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(text).color(RED))).clicked()
}

/// The menu of scene `q`: play / stop, edit its steps, rename, duplicate, add to a show, delete.
pub fn scene_menu(ui: &mut Ui, e: &mut Engine, q: usize) {
    let Some(seq) = e.show.sequences.get(q) else {
        ui.close_menu();
        return;
    };
    ui.set_min_width(240.0);
    let kind = if control::is_button_scene(&seq.name) { "Button scene" } else if seq.name.starts_with("Moves: ") { "Movement scene" } else { "Scene" };
    title(ui, kind, &seq.name.clone());
    let uses = e.show.scene_uses(q);
    if !uses.is_empty() {
        ui.label(RichText::new(format!("Used in: {}", uses.describe())).size(11.5).color(muted()));
    }
    let playing = e.scene_slot(q);
    if ui.button(if playing.is_some() { "■ Stop" } else { "▶ Play" }).clicked() {
        match playing {
            Some(_) => {
                e.stop_scene(q);
            }
            None => {
                e.play_scene(q);
            }
        }
        ui.close_menu();
    }
    if ui.button("Edit its steps…").on_hover_text("Opens it in Fixture control → Save this look").clicked() {
        request(ui.ctx(), Act::EditScene(q));
        ui.close_menu();
    }
    rename(ui, &mut e.show.sequences[q].name);
    if ui.button("Duplicate").clicked() {
        e.show.duplicate_sequence(q);
        ui.close_menu();
    }
    let touch = mothdmx_core::show::TouchItem::Scene(q);
    // touch mode's "My set": the scenes and buttons used during a set
    if kind != "Button scene" && option(ui, e.show.on_touch(touch), "On the touch page") {
        e.show.toggle_touch(touch);
    }
    if e.show.sequences[q].kept && ui.button("Take out of Kept moments").on_hover_text("It stays a scene; the Auto DJ screen stops showing it").clicked() {
        e.show.sequences[q].kept = false;
        ui.close_menu();
    }
    if !e.show.timelines.is_empty() {
        ui.menu_button("Add to a show", |ui| {
            for t in 0..e.show.timelines.len() {
                let name = e.show.timelines[t].name.clone();
                if ui.button(&name).on_hover_text("At the end of its top track").clicked() {
                    let len = mothdmx_core::timeline::scene_ms(&e.show.sequences[q]).max(1000);
                    let tl = &mut e.show.timelines[t];
                    if tl.tracks.is_empty() {
                        tl.tracks.push(mothdmx_core::timeline::Track::named("Track 1"));
                    }
                    let start = tl.tracks[0].clips.iter().map(|c| c.end_ms()).max().unwrap_or(0);
                    tl.tracks[0].clips.push(Clip::new(q, start, len));
                    ui.close_menu();
                }
            }
        });
    }
    ui.separator();
    if delete_item(ui, "Delete scene…") {
        request(ui.ctx(), Act::Delete(Target::Scene(q)));
        ui.close_menu();
    }
}

/// The menu of show `i`: play / stop, edit, rename, duplicate, loop, delete.
pub fn show_menu(ui: &mut Ui, e: &mut Engine, i: usize) {
    let Some(tl) = e.show.timelines.get(i) else {
        ui.close_menu();
        return;
    };
    ui.set_min_width(220.0);
    title(ui, "Show", &tl.name.clone());
    let playing = e.show_state(i).is_some_and(|p| p.running);
    if ui.button(if playing { "■ Stop" } else { "▶ Play" }).clicked() {
        if playing {
            e.stop_show(i);
        } else {
            // a paused show carries on where it is
            let len = e.show.timelines.get(i).map(|t| t.length_ms() as f64 / 1000.0).unwrap_or(0.0);
            let from = e.show_state(i).map(|p| p.pos).filter(|&p| p < len).unwrap_or(0.0);
            e.start_show(i, from);
        }
        ui.close_menu();
    }
    if ui.button("Edit it…").on_hover_text("Opens it in the Shows tab").clicked() {
        request(ui.ctx(), Act::EditShow(i));
        ui.close_menu();
    }
    rename(ui, &mut e.show.timelines[i].name);
    let lp = e.show.timelines[i].repeat() == Repeat::Forever;
    if option(ui, lp, "Repeat forever") {
        e.show.timelines[i].set_repeat(if lp { Repeat::Once } else { Repeat::Forever });
    }
    if ui.button("Duplicate").clicked() {
        let mut copy = e.show.timelines[i].clone();
        copy.name = format!("{} (copy)", copy.name);
        e.show.timelines.push(copy);
        ui.close_menu();
    }
    ui.separator();
    if delete_item(ui, "Delete show…") {
        request(ui.ctx(), Act::Delete(Target::Show(i)));
        ui.close_menu();
    }
}

/// The menu of a movement pattern: use it, change it (a copy for a built-in one), rename, duplicate, delete.
pub fn pattern_menu(ui: &mut Ui, e: &mut Engine, r: PatternRef) {
    ui.set_min_width(220.0);
    title(ui, if matches!(r, PatternRef::Custom(_)) { "Your pattern" } else { "Built-in pattern" }, &r.name(&e.show.patterns));
    if ui.button("Use it").clicked() {
        request(ui.ctx(), Act::UsePattern(r));
        ui.close_menu();
    }
    match r {
        PatternRef::Builtin(_) => {
            if ui.button("Change a copy…").on_hover_text("Opens a copy in the drawing area, to change and save as your own").clicked() {
                request(ui.ctx(), Act::EditPattern(r));
                ui.close_menu();
            }
        }
        PatternRef::Custom(k) => {
            if k >= e.show.patterns.len() {
                return;
            }
            if ui.button("Change the drawing…").clicked() {
                request(ui.ctx(), Act::EditPattern(r));
                ui.close_menu();
            }
            rename(ui, &mut e.show.patterns[k].name);
            let smooth = e.show.patterns[k].smooth;
            if option(ui, smooth, "Smooth corners") {
                e.show.patterns[k].smooth = !smooth;
            }
            if ui.button("Duplicate").clicked() {
                let mut copy = e.show.patterns[k].clone();
                copy.name = format!("{} (copy)", copy.name);
                e.show.patterns.push(copy);
                ui.close_menu();
            }
            ui.separator();
            if delete_item(ui, "Delete pattern…") {
                request(ui.ctx(), Act::Delete(Target::Pattern(k)));
                ui.close_menu();
            }
        }
    }
}

/// The menu of override button `i`: edit, rename, how it works, clear.
pub fn button_menu(ui: &mut Ui, e: &mut Engine, i: usize) {
    let Some(b) = e.show.buttons.get(i).cloned() else {
        ui.close_menu();
        return;
    };
    ui.set_min_width(220.0);
    let name = if b.label.trim().is_empty() { format!("Button {}", i + 1) } else { b.label.clone() };
    title(ui, "Override button", &name);
    if b.sequence.is_none() {
        if ui.button("Make a button here…").clicked() {
            request(ui.ctx(), Act::EditButton(i));
            ui.close_menu();
        }
        return;
    }
    if ui.button("Edit it…").on_hover_text("Opens it in the Buttons tab").clicked() {
        request(ui.ctx(), Act::EditButton(i));
        ui.close_menu();
    }
    let mut label = b.label.clone();
    rename(ui, &mut label);
    if label != b.label {
        super::overrides::rename(e, i, label);
    }
    let touch = mothdmx_core::show::TouchItem::Button(i);
    if option(ui, e.show.on_touch(touch), "On the touch page") {
        e.show.toggle_touch(touch);
    }
    if option(ui, !b.flash, "On until I tap again") {
        e.show.buttons[i].flash = false;
    }
    if option(ui, b.flash, "Only while I hold it") {
        e.show.buttons[i].flash = true;
    }
    if option(ui, b.exclusive, "Turns the other buttons off") {
        e.show.buttons[i].exclusive = !b.exclusive;
    }
    if let Some(q) = b.sequence {
        if ui.button("Edit its look (scene)…").clicked() {
            request(ui.ctx(), Act::EditScene(q));
            ui.close_menu();
        }
    }
    ui.separator();
    if delete_item(ui, "Clear button…") {
        request(ui.ctx(), Act::Delete(Target::Button(i)));
        ui.close_menu();
    }
}

/// What deleting `t` means, in words, for the question.
fn consequences(e: &Engine, t: Target) -> (String, String) {
    match t {
        Target::Scene(q) => {
            let name = e.show.sequences.get(q).map(|s| s.name.clone()).unwrap_or_default();
            let uses = e.show.scene_uses(q);
            let more = if uses.is_empty() {
                "Nothing else uses it.".to_string()
            } else {
                format!("It is used in {}. Those let go of it (its clips are taken out of the shows).", uses.describe())
            };
            (format!("Delete the scene \"{name}\"?"), more)
        }
        Target::Show(i) => {
            let name = e.show.timelines.get(i).map(|t| t.name.clone()).unwrap_or_default();
            (format!("Delete the show \"{name}\"?"), "Its scenes stay: only the timeline goes.".into())
        }
        Target::Pattern(k) => {
            let name = e.show.patterns.get(k).map(|p| p.name.clone()).unwrap_or_default();
            (format!("Delete the pattern \"{name}\"?"), "Scenes already saved from it keep their movement.".into())
        }
        Target::Button(i) => {
            let name = e.show.buttons.get(i).map(|b| if b.label.trim().is_empty() { format!("Button {}", i + 1) } else { b.label.clone() }).unwrap_or_default();
            (format!("Clear the button \"{name}\"?"), "The button becomes empty. A look recorded just for it is deleted too.".into())
        }
    }
}

/// The "are you sure" question for deleting `t`. Returns Some(true) when confirmed, Some(false) when cancelled.
pub fn confirm(ctx: &egui::Context, e: &Engine, t: Target) -> Option<bool> {
    let (question, more) = consequences(e, t);
    let mut answer = None;
    let resp = egui::Modal::new(Id::new("manage-confirm")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
        ui.label(RichText::new(question).font(bold(16.0)).color(ink()));
        m::hint(ui, &more);
        m::hint(ui, "This can't be undone (until you open the location again without saving).");
        ui.horizontal(|ui| {
            let del = ui.add(egui::Button::new(RichText::new("Delete").color(egui::Color32::WHITE).strong()).fill(RED).min_size(egui::vec2(90.0, 30.0)));
            if del.clicked() {
                answer = Some(true);
            }
            if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(90.0, 30.0))).clicked() {
                answer = Some(false);
            }
        });
    });
    if resp.should_close() && answer.is_none() {
        answer = Some(false);
    }
    answer
}

/// Sample a built-in pattern as points for the drawing area.
pub fn builtin_points(i: usize) -> Vec<[f32; 2]> {
    (0..48)
        .map(|k| {
            let (x, y) = mv::builtin_point(i, k as f32 / 48.0);
            [x, y]
        })
        .collect()
}
