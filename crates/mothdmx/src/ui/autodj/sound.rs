//! The sound check in the Auto DJ's "What it listens to" card: whether sound arrives from the source it listens to,
//! how loud, and when it doesn't, what to do about it (Remote Desktop's own settings included). "Test every source"
//! listens to this computer's sound and every microphone for a few seconds and says which one hears the music, with
//! "Use this one". "Copy a report" puts it all on the clipboard. Underneath: `mothdmx_core::soundcheck`.

use super::super::modern as m;
use super::super::theme::*;
use super::{Act, DjPanel};
use eframe::egui::{self, vec2, Color32, Rect, Sense, Ui};
use mothdmx_core::engine::Engine;
use mothdmx_core::sound::{self, Capture, Listen, SoundInput};
use mothdmx_core::soundcheck::{self as sc, Health, SourceCheck};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// Seconds each source is listened to in "Test every source".
const TEST_SECS: f32 = 3.0;
/// Listening only to check (the Auto DJ off) stops after this.
const TRIAL_FOR: Duration = Duration::from_secs(120);

/// The sound check's own state.
#[derive(Default)]
pub struct CheckPanel {
    /// "Test every source" running: its answer comes here.
    testing: Option<(Receiver<Vec<SourceCheck>>, Instant)>,
    tested: Vec<SourceCheck>,
    tested_at: Option<Instant>,
    /// Listening just to check while the Auto DJ is off, to what, since when.
    trial: Option<(Vec<SoundInput>, Listen, Instant)>,
    copied: Option<Instant>,
    /// The fixes shown for a problem.
    show_fixes: bool,
}

impl CheckPanel {
    /// Before the cards are drawn: the test's answer (true when it just came: the microphones may have changed), and
    /// the trial let go of when it isn't needed any more.
    pub fn tick(&mut self, listening: bool, listen: &Listen) -> bool {
        let mut came = false;
        if let Some((rx, _)) = &self.testing {
            if let Ok(r) = rx.try_recv() {
                self.tested = r;
                self.tested_at = Some(Instant::now());
                self.testing = None;
                came = true;
            }
        }
        let stale = self.trial.as_ref().is_some_and(|(_, l, t)| listening || l != listen || t.elapsed() > TRIAL_FOR);
        if stale {
            self.trial = None;
        }
        came
    }

    fn start_trial(&mut self, listen: &Listen) {
        let wanted = match listen {
            Listen::Auto => vec![Capture::Loopback, Capture::Input(String::new())],
            Listen::ThisComputer => vec![Capture::Loopback],
            Listen::Microphone(d) => vec![Capture::Input(d.clone())],
        };
        let mut inputs = Vec::new();
        let mut failed = Vec::new();
        for w in wanted {
            match sound::start_capture(w.clone(), |_, _| {}) {
                Ok(i) => inputs.push(i),
                Err(e) => failed.push(SourceCheck::failed(&sound::label(&w), None, w == Capture::Loopback, &e)),
            }
        }
        if !failed.is_empty() && inputs.is_empty() {
            // nothing opened: say why as a test result
            self.tested = failed;
            self.tested_at = Some(Instant::now());
            return;
        }
        self.trial = Some((inputs, listen.clone(), Instant::now()));
    }

    fn start_test(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("sound-test".into()).spawn(move || {
            let _ = tx.send(sound::test_all(TEST_SECS));
        });
        self.testing = Some((rx, Instant::now()));
    }
}

fn health_colour(h: Health) -> Color32 {
    match h {
        Health::Good => super::GO,
        Health::Waiting => faint(),
        Health::Quiet => Color32::from_rgb(0xF0, 0x8A, 0x00),
        Health::Problem => super::STOP,
    }
}

/// A level bar from -70 dB (empty) to 0 dB (full).
fn level_bar(ui: &mut Ui, db: f32, w: f32, colour: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 10.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 5.0, track());
    let v = ((db + 70.0) / 70.0).clamp(0.0, 1.0);
    if v > 0.0 {
        p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * v, r.height())), 5.0, colour);
    }
}

/// A source's line: dot, name, level bar and dB.
fn source_line(ui: &mut Ui, c: &SourceCheck, h: Health) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 5.0, health_colour(h));
        let mut name = c.name.clone();
        if c.default {
            name += " · default";
        }
        ui.label(egui::RichText::new(name).size(12.5).color(ink()));
        let db = if c.opened && !c.no_sound() { c.peak_db } else { sc::SILENT_DB };
        let w = (ui.available_width() - 60.0).clamp(40.0, 160.0);
        level_bar(ui, db, w, health_colour(h));
        let said = if db <= sc::SILENT_DB { "—".to_string() } else { format!("{db:.0} dB") };
        ui.label(egui::RichText::new(said).size(12.0).color(muted()));
    });
}

/// The format and how the sound arrives, small.
fn details(ui: &mut Ui, c: &SourceCheck) {
    if !c.opened {
        return;
    }
    let since = match c.since_audio {
        None => "no sound yet".to_string(),
        Some(s) if s < 0.5 => "sound arriving now".to_string(),
        Some(s) => format!("last sound {s:.0} s ago"),
    };
    let mut t = format!("{} · {:.0} samples a second · {since}", c.format, c.per_sec);
    if c.reopened > 0 {
        t += &format!(" · opened again {}×", c.reopened);
    }
    ui.label(egui::RichText::new(t).size(11.0).color(faint()));
}

/// The sound check, under the source tiles. `listening`: the Auto DJ's own sources (empty: not listening).
pub fn check(ui: &mut Ui, e: &mut Engine, dp: &mut DjPanel, listening: &[SourceCheck], error: Option<&str>, act: &mut Act) {
    let remote = sc::remote_session();
    let mics = dp.mics.clone().unwrap_or_default();
    let mut look_again = false;
    let ck = &mut dp.check;
    let listen = e.show.autodj.listen.clone();
    let trial: Vec<SourceCheck> = ck.trial.as_ref().map(|(i, _, _)| i.iter().map(|i| i.meter.check()).collect()).unwrap_or_default();
    let now: &[SourceCheck] = if listening.is_empty() { &trial } else { listening };
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        m::sub_heading(ui, "Sound check");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let copied = ck.copied.is_some_and(|t| t.elapsed() < Duration::from_secs(2));
            if m::action(ui, if copied { "Copied" } else { "Copy a report" }, false)
                .on_hover_text("Everything the sound check knows, as text, to paste into a message when asking for help")
                .clicked()
            {
                ui.ctx().copy_text(sc::report(now, &ck.tested, &mics, error, remote));
                ck.copied = Some(Instant::now());
            }
            let busy = ck.testing.is_some();
            let label = if busy { "Testing…" } else { "Test every source" };
            if m::action_on(ui, label, false, !busy)
                .on_hover_text("Listens to this computer's sound and every microphone for a few seconds and says which ones hear something")
                .clicked()
            {
                ck.start_test();
            }
        });
    });
    if now.is_empty() {
        ui.horizontal_wrapped(|ui| {
            m::hint(ui, "Not listening now (the Auto DJ is off).");
            if m::action(ui, "Check the sound", true).on_hover_text("Listens to the source picked above without starting the Auto DJ").clicked() {
                ck.start_trial(&listen);
            }
        });
    }
    let mut worst: Option<sc::Verdict> = None;
    for c in now {
        let v = sc::verdict(c, remote);
        source_line(ui, c, v.health);
        let col = if v.health == Health::Problem { super::STOP } else { muted() };
        ui.label(egui::RichText::new(&v.said).size(12.0).color(col));
        details(ui, c);
        if matches!(v.health, Health::Problem | Health::Quiet) && worst.as_ref().is_none_or(|w| w.health != Health::Problem) {
            worst = Some(v);
        }
    }
    if let Some(w) = worst.filter(|w| !w.fixes.is_empty()) {
        let label = if ck.show_fixes { "Hide what to try" } else { "What to try…" };
        if m::pill(ui, label, ck.show_fixes).clicked() {
            ck.show_fixes = !ck.show_fixes;
        }
        if ck.show_fixes {
            for (i, f) in w.fixes.iter().enumerate() {
                ui.add(egui::Label::new(egui::RichText::new(format!("{}. {f}", i + 1)).size(12.0).color(ink())).wrap());
            }
        }
    } else if remote {
        m::hint(ui, "This is a Remote Desktop session: the microphones it gets depend on Remote Desktop's audio settings (Test every source shows which ones hear something).");
    }
    if ck.testing.is_some() || !ck.tested.is_empty() {
        ui.add_space(4.0);
        let when = match (&ck.testing, ck.tested_at) {
            (Some(_), _) => format!("Testing every source for {TEST_SECS:.0} seconds: play some music…"),
            (None, Some(t)) => format!("Tested {:.0} s ago", t.elapsed().as_secs_f32()),
            _ => String::new(),
        };
        m::sub_heading(ui, &when);
        let mut use_it: Option<Listen> = None;
        for c in &ck.tested {
            let v = sc::verdict(c, remote);
            source_line(ui, c, v.health);
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(&v.said).size(12.0).color(muted()));
                let this = if c.loopback { Listen::ThisComputer } else { Listen::Microphone(c.device.clone().unwrap_or_default()) };
                if v.health == Health::Good && this != listen && m::action(ui, "Use this one", true).clicked() {
                    use_it = Some(this);
                }
            });
        }
        if let Some(l) = use_it {
            e.show.autodj.listen = l;
            act.relisten = true;
            look_again = true;
        }
    }
    if ck.testing.is_some() || ck.trial.is_some() {
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
    if look_again {
        // (the list may have changed: Remote Desktop adds and removes devices)
        dp.mics = None;
    }
}
