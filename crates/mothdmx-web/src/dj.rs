//! More of the Auto DJ on the web remote: what it sees of each light (and what to fix), the looks the AI designed for
//! the room and the fresh ones for what plays now, keeping or forgetting a party theme, and the timeline (the last
//! minute: tap a moment to keep it as a scene or put it on a button).

use mothdmx_core::autodj::looks::Cat;
use mothdmx_core::engine::Engine;
use mothdmx_core::sequence::OverrideButton;
use mothdmx_core::wave::Keep;
use serde_json::{json, Value};

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn cat_name(c: Cat) -> &'static str {
    match c {
        Cat::Calm => "calm parts",
        Cat::Groove => "groove",
        Cat::Peak => "peaks",
        Cat::Build => "build-ups",
        Cat::Drop => "drops",
        Cat::Breakdown => "breakdowns",
    }
}

/// Added to the Auto DJ's state: the rig as it sees it, the AI's looks for the room and for now.
pub fn state(e: &mut Engine) -> Value {
    let now = e.autodj.activity.now.as_ref().map(|(w, _)| w.clone()).unwrap_or_default();
    let rig = {
        let eng = &mut *e;
        eng.autodj.refresh_rig(&eng.show).clone()
    };
    let lights: serde_json::Map<String, Value> = e.show.patch.iter().filter_map(|f| rig.light(f.id).map(|l| (f.id.to_string(), json!(rig.describe(l))))).collect();
    let a = &e.autodj;
    let look = |(c, r): &(Cat, mothdmx_core::autodj::looks::Recipe)| json!({"name": r.name, "for": cat_name(*c), "palette": r.palette.iter().map(|c| hex(*c)).collect::<Vec<_>>()});
    json!({
        "rig_notes": rig.notes(),
        "rig_lights": lights,
        "room_looks": a.room_looks.iter().map(look).collect::<Vec<_>>(),
        "room_summary": a.room_summary,
        "room_notes": a.room_notes,
        "room_busy": now.starts_with("Designing looks"),
        "live_looks": a.live_looks.iter().map(look).collect::<Vec<_>>(),
        "live_note": a.live_note,
        "live_busy": now.starts_with("Designing fresh looks"),
    })
}

/// The timeline's slices after `after` (seconds on the engine's clock; all of them when None) and its marks.
pub fn wave(e: &Engine, after: Option<f64>) -> Value {
    let order = mothdmx_core::room::left_to_right(&e.show);
    crate::bigscreen::wave_json(e, after, &order)
}

/// Keep a moment of the timeline: still, or the bar round it moving; as a scene, or on the first free button.
fn keep(e: &mut Engine, b: &Value) -> Result<Value, String> {
    let at = b.get("at").and_then(|v| v.as_f64()).ok_or("missing 'at' (the moment, on the timeline's clock)")?;
    let bar = b.get("how").and_then(|v| v.as_str()) == Some("bar");
    let button = b.get("button").and_then(|v| v.as_bool()).unwrap_or(false);
    if bar && button {
        return Err("A button holds one still look: keep just the moment for a button".into());
    }
    let base: String = b.get("name").and_then(|v| v.as_str()).map(|n| n.trim().chars().take(80).collect()).filter(|n: &String| !n.is_empty()).unwrap_or_else(|| "Party moment".into());
    let how = if bar { Keep::Bar } else { Keep::Moment };
    let mut seq = e.wave.scene_at(at, &e.show, how, &base).ok_or(if bar { "There was no beat there: only the moment can be kept" } else { "That moment isn't on the timeline any more" })?;
    if button {
        if e.show.buttons.len() < crate::edit::BUTTONS {
            e.show.buttons.resize(crate::edit::BUTTONS, OverrideButton::default());
            e.resize();
        }
        let i = e.show.buttons.iter().position(|b| b.sequence.is_none() && b.label.trim().is_empty()).ok_or("Every override button is in use: clear one first")?;
        seq.name = format!("Button {}: {base}", i + 1);
        e.show.sequences.push(seq);
        e.show.buttons[i].sequence = Some(e.show.sequences.len() - 1);
        e.show.buttons[i].label = base.clone();
        return Ok(json!({"ok": true, "message": format!("\"{base}\" is on button {}: press it to bring that look back", i + 1)}));
    }
    let mut name = base.clone();
    let mut k = 2;
    while e.show.sequences.iter().any(|q| q.name == name) {
        name = format!("{base} {k}");
        k += 1;
    }
    seq.name = name.clone();
    e.show.sequences.push(seq);
    Ok(json!({"ok": true, "message": format!("Saved the scene \"{name}\": it is in Kept moments and Scenes")}))
}

pub fn apply(e: &mut Engine, seg: &[&str], b: &Value) -> Option<Result<Value, String>> {
    let ai_ready = e.show.ai.as_ref().is_some_and(|a| a.ready());
    Some(match seg {
        ["autodj", "room", "design"] => {
            if !ai_ready {
                return Some(Err("Set up AI first (Setup → AI Settings in the desktop app)".into()));
            }
            e.autodj_design_room();
            Ok(json!({"ok": true, "message": "Designing looks for your room…"}))
        }
        ["autodj", "live", "design"] => {
            if !ai_ready {
                return Some(Err("Set up AI first (Setup → AI Settings in the desktop app)".into()));
            }
            if !e.autodj.on {
                return Some(Err("Start the Auto DJ first".into()));
            }
            e.autodj.activity.design_live = true;
            Ok(json!({"ok": true, "message": "Asking the AI for fresh looks…"}))
        }
        ["autodj", "theme", "keep"] => (|| {
            let mut t = e.show.autodj.theme.clone().ok_or("No theme is playing")?;
            if let Some(n) = b.get("name").and_then(|v| v.as_str()).map(|n| n.trim().chars().take(30).collect::<String>()).filter(|n| !n.is_empty()) {
                t.name = n;
            }
            let name = t.name.clone();
            e.autodj_keep_theme(t.clone());
            e.autodj_set_theme(Some(t));
            Ok(json!({"ok": true, "message": format!("\"{name}\" is one of your themes now")}))
        })(),
        ["autodj", "theme", "forget"] => (|| {
            let name = b.get("name").and_then(|v| v.as_str()).ok_or("missing 'name'")?.to_string();
            let before = e.show.autodj.my_themes.len();
            e.show.autodj.my_themes.retain(|x| !x.name.eq_ignore_ascii_case(&name));
            if e.show.autodj.my_themes.len() == before {
                return Err("You have no theme of that name".into());
            }
            if e.show.autodj.theme.as_ref().is_some_and(|t| t.name.eq_ignore_ascii_case(&name)) {
                e.autodj_set_theme(None);
            }
            Ok(json!({"ok": true}))
        })(),
        ["autodj", "keep"] => keep(e, b),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::FixtureDef;
    use mothdmx_core::music::WaveCol;
    use mothdmx_core::show::Show;

    /// A moment of the timeline kept from the phone, as a scene and on a button; themes kept and forgotten.
    #[test]
    fn the_auto_dj_extras() {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_rgb());
        show.patch_fixtures(d, 2, 0, Some(1));
        let mut e = Engine::new(show);
        e.start_autodj();
        for _ in 0..20 {
            e.tick(0.05);
            e.hear_wave(&[WaveCol { peak: 0.5, rms: 0.2, low: 0.4, mid: 0.3, high: 0.3, ..Default::default() }]);
        }
        let w = wave(&e, None);
        let slices = w["wave"]["slices"].as_array().unwrap();
        assert!(!slices.is_empty());
        let at = slices[slices.len() / 2][0].as_f64().unwrap();
        let post = |e: &mut Engine, p: &str, b: Value| apply(e, &p.split('/').collect::<Vec<_>>(), &b).unwrap();
        post(&mut e, "autodj/keep", json!({"at": at, "name": "Glow"})).unwrap();
        assert!(e.show.sequences.iter().any(|q| q.name == "Glow" && q.kept));
        post(&mut e, "autodj/keep", json!({"at": at, "name": "Glow", "button": true})).unwrap();
        assert!(e.show.buttons[0].sequence.is_some() && e.show.buttons[0].label == "Glow");
        assert!(post(&mut e, "autodj/keep", json!({"at": at, "how": "bar", "button": true})).is_err());
        assert!(post(&mut e, "autodj/keep", json!({"at": -999.0})).is_err());
        assert!(post(&mut e, "autodj/room/design", json!({})).is_err(), "no AI");
        assert!(post(&mut e, "autodj/theme/keep", json!({})).is_err(), "no theme playing");
        e.autodj_set_theme(mothdmx_core::autodj::themes::built_in("halloween"));
        post(&mut e, "autodj/theme/keep", json!({"name": "Spooky"})).unwrap();
        assert!(e.show.autodj.my_themes.iter().any(|t| t.name == "Spooky"));
        post(&mut e, "autodj/theme/forget", json!({"name": "spooky"})).unwrap();
        assert!(e.show.autodj.my_themes.is_empty() && e.show.autodj.theme.is_none());
        let s = state(&mut e);
        assert_eq!(s["rig_lights"].as_object().unwrap().len(), 2);
    }
}
