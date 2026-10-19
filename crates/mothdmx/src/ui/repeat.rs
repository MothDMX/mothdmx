//! "How often it plays, then what": the same rows for a scene ("Save this look") and a show (Shows tab), for
//! `sequence::Repeat` and what plays after it.

use super::modern as m;
use eframe::egui::{self, vec2, Ui};
use mothdmx_core::sequence::{clock, Repeat};

/// Pills for how often it plays (forever, once, a number of times, for a time) and, when it ends, what plays next:
/// nothing or one of `others` (index, name). `what` is "scene" or "show". Returns true when something changed.
pub fn rows(ui: &mut Ui, salt: &str, repeat: &mut Repeat, then: &mut Option<usize>, others: &[(usize, String)], what: &str) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        label(ui, "Plays");
        let r = *repeat;
        let mut pick = |ui: &mut Ui, name: &str, on: bool, tip: &str, to: Repeat| {
            if m::pill(ui, name, on).on_hover_text(tip).clicked() && !on {
                *repeat = to;
                changed = true;
            }
        };
        pick(ui, "Forever", r == Repeat::Forever, "Over and over until you stop it", Repeat::Forever);
        pick(ui, "Once", r == Repeat::Once, "Once through, then what you pick below", Repeat::Once);
        pick(ui, "Times", matches!(r, Repeat::Times(_)), "A number of times through, then what you pick below", Repeat::Times(3));
        pick(ui, "For a time", matches!(r, Repeat::For(_)), "Over and over for as long as you set (like 0:20 or 5:00), then what you pick below", Repeat::For(20_000));
        match *repeat {
            Repeat::Times(mut n) => {
                if ui.add(egui::DragValue::new(&mut n).range(2..=999).suffix(" times")).changed() {
                    *repeat = Repeat::Times(n);
                    changed = true;
                }
            }
            Repeat::For(ms) => {
                let mut secs = ms as f64 / 1000.0;
                let r = ui
                    .add(
                        egui::DragValue::new(&mut secs)
                            .range(1.0..=36_000.0)
                            .speed(1.0)
                            .custom_formatter(|v, _| clock((v * 1000.0) as u32))
                            .custom_parser(parse_clock),
                    )
                    .on_hover_text("Minutes:seconds. Drag, or click and type (\"0:20\", \"5:00\", or seconds)");
                if r.changed() {
                    *repeat = Repeat::For((secs * 1000.0).round() as u32);
                    changed = true;
                }
            }
            _ => {}
        }
    });
    if *repeat == Repeat::Forever {
        return changed;
    }
    ui.horizontal(|ui| {
        label(ui, "Then");
        let name = |j: usize| others.iter().find(|o| o.0 == j).map(|o| o.1.clone());
        let current = then.and_then(name).map(|n| format!("play \"{n}\"")).unwrap_or_else(|| "stop".into());
        egui::ComboBox::from_id_salt(salt).selected_text(current).width(220.0).show_ui(ui, |ui| {
            if ui.selectable_label(then.is_none(), "stop").clicked() {
                *then = None;
                changed = true;
            }
            for (j, n) in others {
                if ui.selectable_label(*then == Some(*j), format!("play \"{n}\"")).clicked() {
                    *then = Some(*j);
                    changed = true;
                }
            }
        })
        .response
        .on_hover_text(format!("What plays when this {what} has finished"));
    });
    changed
}

fn label(ui: &mut Ui, text: &str) {
    ui.add_sized(vec2(40.0, 28.0), egui::Label::new(egui::RichText::new(text).font(m::font(12.0)).color(super::theme::muted())));
}

/// "1:30" or "90" (seconds) to seconds.
fn parse_clock(s: &str) -> Option<f64> {
    match s.trim().split_once(':') {
        Some((mins, secs)) => Some(mins.trim().parse::<f64>().ok()? * 60.0 + secs.trim().parse::<f64>().ok()?),
        None => s.trim().trim_end_matches('s').trim().parse().ok(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn times_are_read_as_minutes_and_seconds() {
        assert_eq!(super::parse_clock("1:30"), Some(90.0));
        assert_eq!(super::parse_clock(" 20 s"), Some(20.0));
        assert_eq!(super::parse_clock("x"), None);
    }
}
