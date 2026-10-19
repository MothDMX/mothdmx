//! Making and changing the show from the web remote: scenes (tap them on and off, record the look on the lights as a
//! scene or a step, change their steps), shows (play, pause, jump, change the timeline), live effects on the picked
//! lights, override buttons (record a look into one), groups, and "My set" for touch mode.
//!
//! Everything goes through the same engine calls as the desktop's screens, so a change made here is the same change
//! made there (and shows up there as an unsaved change of the location).

use mothdmx_core::effects::{Effect, FxKind, FxStyle};
use mothdmx_core::engine::Engine;
use mothdmx_core::sequence::{ChannelMode, OverrideButton, Repeat, Sequence};
use mothdmx_core::show::{Group, TouchItem};
use mothdmx_core::timeline::{scene_ms, Timeline};
use serde_json::{json, Value};

/// Override buttons: 6 pages of 30, as on the desktop's Buttons tab.
pub const BUTTONS: usize = 180;
/// Longest name kept for a scene, show, group or button.
const NAME_MAX: usize = 80;

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Scenes made for override buttons ("Button 5: Red") are the buttons' own: not listed with the other scenes.
pub fn is_button_scene(name: &str) -> bool {
    name.strip_prefix("Button ").and_then(|r| r.split_once(':')).is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// A name typed in: trimmed, not empty, not too long.
fn name_of(b: &Value) -> Result<String, String> {
    let n = b.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
    if n.is_empty() {
        return Err("missing 'name'".into());
    }
    Ok(n.chars().take(NAME_MAX).collect())
}

fn index(s: &str, len: usize, what: &str) -> Result<usize, String> {
    s.parse::<usize>().ok().filter(|i| *i < len).ok_or_else(|| if len == 0 { format!("there is no {what} yet") } else { format!("no such {what}") })
}

/// The colour of each light in step `k` of scene `q` (left to right as patched), or none.
fn step_colours(e: &Engine, q: usize, k: usize) -> Vec<String> {
    e.show.sequences.get(q).and_then(|s| s.steps.get(k)).map(|st| e.step_colours(st).into_iter().map(|(_, c)| hex(c)).collect()).unwrap_or_default()
}

/// One colour for scene `q`: the average of its first step's lit lights (dark grey when none is lit).
fn scene_colour(e: &Engine, q: usize) -> String {
    let lit: Vec<[u8; 3]> = e
        .show
        .sequences
        .get(q)
        .and_then(|s| s.steps.first())
        .map(|st| e.step_colours(st).into_iter().map(|(_, c)| c).filter(|c| c.iter().any(|v| *v > 20)).collect())
        .unwrap_or_default();
    if lit.is_empty() {
        return "#4a5563".into();
    }
    let n = lit.len() as u32;
    let sum = lit.iter().fold([0u32; 3], |a, c| [a[0] + c[0] as u32, a[1] + c[1] as u32, a[2] + c[2] as u32]);
    hex([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8])
}

/// Some channels scene `q` sets are held by the user's own values, which sit above scenes.
fn held_by_user(e: &Engine, q: usize) -> bool {
    e.show.sequences.get(q).is_some_and(|seq| {
        seq.steps.iter().flat_map(|st| st.values.iter()).any(|v| e.fixture_slot(v.fixture, v.channel).is_some_and(|s| e.programmer.contains_key(&s)))
    })
}

/// "plays 3 times, then Party": how often it plays and what comes after it ("" when it simply repeats).
fn repeat_words(r: Repeat, then: Option<&str>) -> String {
    let next = then.map(|n| format!(", then {n}")).unwrap_or_default();
    match r {
        Repeat::Forever if next.is_empty() => String::new(),
        r => format!("{}{next}", r.describe()),
    }
}

/// The live part of the state: every scene and show with what plays, the live effects, "My set".
pub fn state(e: &Engine) -> Value {
    let scenes: Vec<Value> = e
        .show
        .sequences
        .iter()
        .enumerate()
        .map(|(q, s)| {
            let slot = e.scene_slot(q);
            let step = slot.map(|i| e.playbacks[i].step).unwrap_or(0);
            let then = s.then.and_then(|j| e.show.sequences.get(j)).map(|x| x.name.as_str());
            json!({
                "i": q,
                "name": s.name,
                "steps": s.steps.len(),
                "secs": scene_ms(s) as f32 / 1000.0,
                "repeat": repeat_words(s.repeat, then),
                "playing": slot.is_some(),
                "step": step + 1,
                "progress": slot.map(|i| e.step_progress(i)).unwrap_or(0.0),
                "colours": step_colours(e, q, if slot.is_some() { step } else { 0 }),
                "effects": s.steps.iter().map(|st| st.effects.len()).sum::<usize>(),
                "kept": s.kept,
                "button": is_button_scene(&s.name),
                "touch": e.show.on_touch(TouchItem::Scene(q)),
            })
        })
        .collect();
    let shows: Vec<Value> = e
        .show
        .timelines
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let play = e.show_state(i);
            let len = t.length_ms();
            let then = t.then.and_then(|j| e.show.timelines.get(j)).map(|x| x.name.as_str());
            let next = then.map(|n| format!(", then {n}")).unwrap_or_default();
            let repeat = match t.repeat() {
                Repeat::Once if next.is_empty() => String::new(),
                Repeat::Forever => "plays over and over".to_string(),
                r => format!("{}{next}", r.describe()),
            };
            // a small picture of the timeline: each clip as [track, start, length] (0..1 of the show) and its colour
            let n = t.tracks.len().max(1);
            let mini: Vec<Value> = t
                .tracks
                .iter()
                .enumerate()
                .flat_map(|(k, tr)| tr.clips.iter().map(move |c| (k, c)))
                .filter(|_| len > 0)
                .map(|(k, c)| json!([k as f32 / n as f32, c.start_ms as f32 / len as f32, c.len_ms as f32 / len as f32, scene_colour(e, c.scene)]))
                .collect();
            json!({
                "i": i,
                "name": t.name,
                "len": len as f64 / 1000.0,
                "pos": play.map(|p| p.pos).unwrap_or(0.0),
                "running": play.is_some_and(|p| p.running),
                "paused": play.is_some_and(|p| !p.running),
                "repeat": repeat,
                "bpm": t.bpm,
                "tracks": n,
                "clips": t.tracks.iter().map(|tr| tr.clips.len()).sum::<usize>(),
                "mini": mini,
            })
        })
        .collect();
    let live: Vec<Value> = e
        .fx
        .iter()
        .enumerate()
        .map(|(n, f)| {
            json!({"n": n, "kind": f.kind, "name": f.kind.name(), "style": f.style, "style_name": f.style.name(), "lights": f.fixtures.len(),
                   "bpm": f.bpm, "length": f.length, "amount": f.amount, "reverse": f.reverse, "fixtures": f.fixtures})
        })
        .collect();
    let touch: Vec<Value> = e
        .show
        .touch
        .iter()
        .filter_map(|t| match t.what {
            TouchItem::Scene(q) => e.show.sequences.get(q).map(|s| json!({"scene": q, "name": s.name, "colour": t.colour.map(hex)})),
            TouchItem::Button(i) => e.show.buttons.get(i).map(|b| json!({"button": i, "name": button_label(e, i, b), "colour": t.colour.map(hex)})),
        })
        .collect();
    json!({
        "scenes": scenes,
        "shows": shows,
        "layer_shows": e.layer_shows,
        "live_fx": {
            "live": live,
            "kinds": FxKind::ALL.iter().map(|k| json!({"id": k, "name": k.name(), "group": format!("{:?}", k.group())})).collect::<Vec<_>>(),
            "styles": FxStyle::ALL.iter().map(|s| json!({"id": s, "name": s.name()})).collect::<Vec<_>>(),
        },
        "touch": touch,
    })
}

/// A button's name: its label, else its scene's, else "Button n".
pub fn button_label(e: &Engine, i: usize, b: &OverrideButton) -> String {
    if !b.label.trim().is_empty() {
        return b.label.clone();
    }
    match b.sequence.and_then(|q| e.show.sequences.get(q)) {
        Some(s) => s.name.split_once(':').filter(|_| is_button_scene(&s.name)).map(|(_, n)| n.trim().to_string()).unwrap_or_else(|| s.name.clone()),
        None => format!("Button {}", i + 1),
    }
}

/// GET requests: a scene's steps, a show's whole timeline, what uses a scene.
pub fn get(e: &Engine, seg: &[&str]) -> Option<Result<Value, String>> {
    Some(match seg {
        ["scenes", q] => (|| {
            let q = index(q, e.show.sequences.len(), "scene")?;
            let s = &e.show.sequences[q];
            let steps: Vec<Value> = s
                .steps
                .iter()
                .enumerate()
                .map(|(k, st)| {
                    json!({"k": k, "scene_ms": st.scene_ms, "fade_ms": st.fade_ms, "colours": step_colours(e, q, k), "values": st.values.len(),
                       "lights": st.values.iter().map(|v| v.fixture).collect::<std::collections::BTreeSet<_>>().len(),
                       "effects": st.effects.iter().map(|f| format!("{} · {}", f.kind.name(), f.style.name())).collect::<Vec<_>>()})
                })
                .collect();
            Ok(json!({"i": q, "name": s.name, "repeat": s.repeat, "then": s.then, "steps": steps, "uses": e.show.scene_uses(q).describe(), "kept": s.kept}))
        })(),
        ["shows", i] => (|| {
            let i = index(i, e.show.timelines.len(), "show")?;
            let scenes: Vec<Value> = e
                .show
                .sequences
                .iter()
                .enumerate()
                .filter(|(_, s)| !is_button_scene(&s.name))
                .map(|(q, s)| json!({"i": q, "name": s.name, "ms": scene_ms(s), "colour": scene_colour(e, q)}))
                .collect();
            Ok(json!({"i": i, "timeline": e.show.timelines[i], "scenes": scenes, "len_ms": e.show.timelines[i].length_ms()}))
        })(),
        _ => return None,
    })
}

/// POST requests for what this module makes and changes; None when the path isn't one of them.
pub fn apply(e: &mut Engine, seg: &[&str], b: &Value) -> Option<Result<Value, String>> {
    let ok = || Ok(json!({"ok": true}));
    Some(match seg {
        // ---------------------------------------------------------------- scenes
        ["scenes", "new"] => record_scene(e, b),
        ["scenes", "stop-all"] => {
            e.stop_all();
            ok()
        }
        ["scenes", q, rest @ ..] => match index(q, e.show.sequences.len(), "scene") {
            Err(x) => Err(x),
            Ok(q) => scene(e, q, rest, b),
        },
        // ---------------------------------------------------------------- shows
        ["shows", "new"] => {
            let name = name_of(b).unwrap_or_else(|_| (1..).map(|k| format!("Show {k}")).find(|n| !e.show.timelines.iter().any(|t| t.name == *n)).unwrap_or_default());
            e.show.timelines.push(Timeline::named(&name));
            Ok(json!({"ok": true, "show": e.show.timelines.len() - 1}))
        }
        ["shows", "layer"] => {
            e.layer_shows = b.get("on").and_then(|v| v.as_bool()).unwrap_or(!e.layer_shows);
            ok()
        }
        ["shows", "stop-all"] => {
            e.stop_shows();
            ok()
        }
        ["shows", i, rest @ ..] => match index(i, e.show.timelines.len(), "show") {
            Err(x) => Err(x),
            Ok(i) => show(e, i, rest, b),
        },
        // ---------------------------------------------------------------- live effects
        ["fx"] => start_fx(e, b),
        ["fx", "stop"] => {
            stop_fx(e, b);
            ok()
        }
        ["fx", n] => (|| {
            let n = index(n, e.fx.len(), "effect")?;
            let f = &mut e.fx[n];
            if let Some(v) = b.get("bpm").and_then(|v| v.as_f64()) {
                f.bpm = (v as f32).clamp(10.0, 600.0);
            }
            if let Some(v) = b.get("length").and_then(|v| v.as_f64()) {
                f.length = (v as f32).clamp(0.05, 16.0);
            }
            if let Some(v) = b.get("amount").and_then(|v| v.as_u64()) {
                f.amount = v.min(255) as u8;
            }
            if let Some(v) = b.get("reverse").and_then(|v| v.as_bool()) {
                f.reverse = v;
            }
            if let Some(v) = b.get("style") {
                f.style = serde_json::from_value(v.clone()).map_err(|_| "unknown style")?;
            }
            ok()
        })(),
        // ---------------------------------------------------------------- override buttons
        ["buttons", "release-all"] => {
            e.disable_all_buttons();
            ok()
        }
        ["buttons", i, act @ ("record" | "edit" | "clear" | "touch")] => (|| {
            let i = i.parse::<usize>().ok().filter(|i| *i < BUTTONS).ok_or("button must be 0-179")?;
            ensure_buttons(e, i);
            match *act {
                "record" => record_button(e, i, b),
                "edit" => edit_button(e, i, b),
                "clear" => {
                    clear_button(e, i);
                    ok()
                }
                _ => {
                    e.show.toggle_touch(TouchItem::Button(i));
                    ok()
                }
            }
        })(),
        // ---------------------------------------------------------------- groups
        ["groups", "new"] => (|| {
            let name = name_of(b)?;
            let fixtures = selected_in_order(e);
            if fixtures.is_empty() {
                return Err("Pick the lights for the group first".into());
            }
            e.show.groups.push(Group { name, fixtures });
            Ok(json!({"ok": true, "group": e.show.groups.len() - 1}))
        })(),
        ["groups", i, act @ ("rename" | "delete" | "set")] => (|| {
            let i = index(i, e.show.groups.len(), "group")?;
            match *act {
                "rename" => e.show.groups[i].name = name_of(b)?,
                "set" => {
                    let f = selected_in_order(e);
                    if f.is_empty() {
                        return Err("Pick the lights for the group first".into());
                    }
                    e.show.groups[i].fixtures = f;
                }
                _ => {
                    e.show.groups.remove(i);
                    // the groups after it move down one: so do their blackouts
                    e.group_blackout = e.group_blackout.iter().filter(|&&g| g != i).map(|&g| if g > i { g - 1 } else { g }).collect();
                }
            }
            ok()
        })(),
        _ => return None,
    })
}

/// The picked lights, in the order they are patched.
fn selected_in_order(e: &Engine) -> Vec<u32> {
    e.show.patch.iter().filter(|f| e.selected.contains(&f.id)).map(|f| f.id).collect()
}

/// "Save this look as a new scene": what the user set on the lights (and the live effects) becomes a one-step scene.
fn record_scene(e: &mut Engine, b: &Value) -> Result<Value, String> {
    let st = e.capture_step(true, 1000, 0);
    if st.is_empty() {
        return Err("Nothing is set on the lights yet: pick lights and set a colour, brightness or effect first".into());
    }
    let name = name_of(b).unwrap_or_else(|_| e.show.free_scene_name("Scene"));
    e.show.sequences.push(Sequence::new(name, vec![st]));
    Ok(json!({"ok": true, "scene": e.show.sequences.len() - 1}))
}

fn scene(e: &mut Engine, q: usize, rest: &[&str], b: &Value) -> Result<Value, String> {
    let ok = Ok(json!({"ok": true}));
    match rest {
        ["toggle"] => {
            if e.scene_slot(q).is_some() {
                e.stop_scene(q);
                return ok;
            }
            if b.get("solo").and_then(|v| v.as_bool()).unwrap_or(false) {
                for i in 0..e.playbacks.len().saturating_sub(1) {
                    e.stop_slot(i);
                }
            }
            play_scene(e, q)
        }
        ["play"] => play_scene(e, q),
        ["stop"] => {
            e.stop_scene(q);
            ok
        }
        ["rename"] => {
            e.show.sequences[q].name = name_of(b)?;
            ok
        }
        ["duplicate"] => Ok(json!({"ok": true, "scene": e.show.duplicate_sequence(q)})),
        ["delete"] => {
            e.remove_scene(q);
            ok
        }
        ["repeat"] => {
            if let Some(r) = b.get("repeat") {
                e.show.sequences[q].repeat = serde_json::from_value(r.clone()).map_err(|_| "repeat must be \"Forever\", \"Once\", {\"Times\": n} or {\"For\": ms}")?;
            }
            if let Some(t) = b.get("then") {
                let t = t.as_u64().map(|t| t as usize);
                if t.is_some_and(|t| t >= e.show.sequences.len()) {
                    return Err("no such scene to play next".into());
                }
                e.show.sequences[q].then = t;
            }
            ok
        }
        ["cue"] => {
            let slot = b.get("slot").and_then(|v| v.as_u64()).map(|v| v as usize).or_else(|| e.show.cue.slots.iter().position(|s| s.sequence.is_none()));
            let slot = slot.filter(|&s| s < e.show.cue.slots.len()).ok_or("the cue is full: pick a slot")?;
            e.stop_slot(slot);
            e.show.cue.slots[slot].sequence = Some(q);
            Ok(json!({"ok": true, "slot": slot}))
        }
        ["touch"] => {
            e.show.toggle_touch(TouchItem::Scene(q));
            ok
        }
        ["steps", "add"] => {
            let seq = &e.show.sequences[q];
            let at = b.get("at").and_then(|v| v.as_u64()).map(|v| v as usize).unwrap_or(seq.steps.len()).min(seq.steps.len());
            let like = seq.steps.get(at.saturating_sub(1)).map(|s| (s.scene_ms, s.fade_ms)).unwrap_or((1000, 0));
            let st = e.capture_step(true, like.0, like.1);
            if st.is_empty() {
                return Err("Nothing is set on the lights yet: set the look for the new step first".into());
            }
            e.show.sequences[q].steps.insert(at, st);
            Ok(json!({"ok": true, "step": at}))
        }
        ["steps", k, act @ ..] => {
            let k = index(k, e.show.sequences[q].steps.len(), "step")?;
            match act {
                ["record"] => {
                    let old = &e.show.sequences[q].steps[k];
                    let st = e.capture_step(true, old.scene_ms, old.fade_ms);
                    if st.is_empty() {
                        return Err("Nothing is set on the lights: set the look first".into());
                    }
                    e.show.sequences[q].steps[k] = st;
                }
                ["show"] => show_step(e, q, k),
                ["delete"] => {
                    if e.show.sequences[q].steps.len() == 1 {
                        return Err("A scene needs a step: delete the scene instead".into());
                    }
                    e.show.sequences[q].steps.remove(k);
                }
                ["move"] => {
                    let n = e.show.sequences[q].steps.len();
                    let to = b.get("to").and_then(|v| v.as_u64()).ok_or("missing 'to'")?.min(n as u64 - 1) as usize;
                    let st = e.show.sequences[q].steps.remove(k);
                    e.show.sequences[q].steps.insert(to, st);
                }
                [] => {
                    let st = &mut e.show.sequences[q].steps[k];
                    if let Some(v) = b.get("scene_ms").and_then(|v| v.as_u64()) {
                        st.scene_ms = v.clamp(20, 3_600_000) as u32;
                    }
                    if let Some(v) = b.get("fade_ms").and_then(|v| v.as_u64()) {
                        st.fade_ms = v.min(600_000) as u32;
                    }
                }
                _ => return Err("unknown step action".into()),
            }
            ok
        }
        _ => Err("unknown scene action".into()),
    }
}

fn play_scene(e: &mut Engine, q: usize) -> Result<Value, String> {
    let name = e.show.sequences[q].name.clone();
    match e.play_scene(q) {
        None => Err("Can't play more scenes at once: stop one first".into()),
        Some(_) if held_by_user(e, q) => Ok(json!({"ok": true, "message": format!("\"{name}\" plays, but some of its lights keep what you set by hand. \"Undo my changes\" lets the scene take over.")})),
        Some(_) => Ok(json!({"ok": true})),
    }
}

/// Put step `k` of scene `q` on the lights as the user's own values (to change it and record it again), with its
/// effects live, and pick the lights the scene uses.
fn show_step(e: &mut Engine, q: usize, k: usize) {
    e.programmer.clear();
    e.fx.clear();
    let st = e.show.sequences[q].steps[k].clone();
    let ids: std::collections::BTreeSet<u32> = st.values.iter().map(|v| v.fixture).collect();
    for id in ids {
        let vals: Vec<(usize, u8)> = st.values.iter().filter(|v| v.fixture == id && v.mode != ChannelMode::Off).map(|v| (v.channel, v.value)).collect();
        e.set_channels(id, &vals);
    }
    e.fx = st.effects.clone();
    let used: std::collections::BTreeSet<u32> = e.show.scene_fixtures(q).into_iter().filter(|id| e.show.fixture(*id).is_some()).collect();
    if !used.is_empty() {
        e.selected = used;
    }
}

fn show(e: &mut Engine, i: usize, rest: &[&str], b: &Value) -> Result<Value, String> {
    let ok = Ok(json!({"ok": true}));
    let len = e.show.timelines[i].length_ms() as f64 / 1000.0;
    match rest {
        ["play"] => {
            if len <= 0.0 {
                return Err("This show is empty: put scenes on its timeline first".into());
            }
            let from = b.get("from").and_then(|v| v.as_f64()).or_else(|| e.show_state(i).map(|p| p.pos)).filter(|p| *p < len).unwrap_or(0.0);
            e.start_show(i, from);
            ok
        }
        ["toggle"] => {
            match e.show_state(i) {
                Some(p) if p.running => e.pause_show(i),
                _ => return show(e, i, &["play"], b),
            }
            ok
        }
        ["pause"] => {
            e.pause_show(i);
            ok
        }
        ["stop"] => {
            e.stop_show(i);
            ok
        }
        ["seek"] => {
            let pos = b.get("pos").and_then(|v| v.as_f64()).ok_or("missing 'pos' (seconds)")?;
            e.seek_show(i, pos.clamp(0.0, len));
            ok
        }
        ["rename"] => {
            e.show.timelines[i].name = name_of(b)?;
            ok
        }
        ["duplicate"] => {
            let mut t = e.show.timelines[i].clone();
            t.name = format!("{} (copy)", t.name);
            t.then = None;
            e.show.timelines.push(t);
            Ok(json!({"ok": true, "show": e.show.timelines.len() - 1}))
        }
        ["delete"] => {
            e.remove_show(i);
            ok
        }
        ["repeat"] => {
            if let Some(r) = b.get("repeat") {
                let r: Repeat = serde_json::from_value(r.clone()).map_err(|_| "repeat must be \"Forever\", \"Once\", {\"Times\": n} or {\"For\": ms}")?;
                e.show.timelines[i].set_repeat(r);
            }
            if let Some(t) = b.get("then") {
                let t = t.as_u64().map(|t| t as usize);
                if t.is_some_and(|t| t >= e.show.timelines.len()) {
                    return Err("no such show to play next".into());
                }
                e.show.timelines[i].then = t;
            }
            ok
        }
        ["timeline"] => {
            let mut t: Timeline = serde_json::from_value(b.get("timeline").cloned().unwrap_or(Value::Null)).map_err(|x| format!("timeline: {x}"))?;
            let scenes = e.show.sequences.len();
            if t.tracks.is_empty() {
                return Err("a show needs a track".into());
            }
            for c in t.tracks.iter_mut().flat_map(|tr| tr.clips.iter_mut()) {
                if c.scene >= scenes {
                    return Err("a clip plays a scene that isn't there".into());
                }
                c.len_ms = c.len_ms.clamp(100, 24 * 3_600_000);
                c.speed = if c.speed.is_finite() { c.speed.clamp(0.05, 20.0) } else { 1.0 };
                c.fit_fades();
            }
            for tr in &mut t.tracks {
                tr.clips.sort_by_key(|c| c.start_ms);
                tr.name = tr.name.chars().take(NAME_MAX).collect();
            }
            t.bpm = if t.bpm.is_finite() { t.bpm.clamp(20.0, 300.0) } else { 120.0 };
            t.name = t.name.trim().chars().take(NAME_MAX).collect();
            if t.name.is_empty() {
                t.name = e.show.timelines[i].name.clone();
            }
            // what comes after it is set with "repeat"; a timeline sent back can't point at a show that isn't there
            t.then = t.then.filter(|&j| j < e.show.timelines.len());
            let r = t.repeat;
            t.set_repeat(r);
            e.show.timelines[i] = t;
            ok
        }
        _ => Err("unknown show action".into()),
    }
}

/// An effect on the picked lights, in their order left to right in the room. They leave the effect of the same kind
/// they were in.
fn start_fx(e: &mut Engine, b: &Value) -> Result<Value, String> {
    let kind: FxKind = serde_json::from_value(b.get("kind").cloned().unwrap_or(Value::Null)).map_err(|_| "kind must be Flash, Fade, Rainbow, Pan, Tilt or Circle")?;
    let style: FxStyle = match b.get("style") {
        Some(v) => serde_json::from_value(v.clone()).map_err(|_| "unknown style")?,
        None => FxStyle::Together,
    };
    let order = mothdmx_core::room::left_to_right(&e.show);
    let ids: Vec<u32> = order.into_iter().filter(|id| e.selected.contains(id)).filter(|id| fx_fits(e, *id, kind)).collect();
    if ids.is_empty() {
        return Err(if e.selected.is_empty() { "Pick the lights first".into() } else { format!("None of the picked lights can do {}", kind.name().to_lowercase()) });
    }
    let mut fx = Effect::new(kind, style, ids);
    if let Some(v) = b.get("bpm").and_then(|v| v.as_f64()) {
        fx.bpm = (v as f32).clamp(10.0, 600.0);
    }
    if let Some(v) = b.get("length").and_then(|v| v.as_f64()) {
        fx.length = (v as f32).clamp(0.05, 16.0);
    }
    if let Some(v) = b.get("amount").and_then(|v| v.as_u64()) {
        fx.amount = v.min(255) as u8;
    }
    fx.reverse = b.get("reverse").and_then(|v| v.as_bool()).unwrap_or(false);
    e.set_fx(fx);
    Ok(json!({"ok": true}))
}

/// Light `id` can play an effect of `kind`: brightness needs a dimmer, shutter or colour LEDs, colour needs colour
/// mixing or a colour wheel, movement pan or tilt.
fn fx_fits(e: &Engine, id: u32, kind: FxKind) -> bool {
    use mothdmx_core::effects::FxGroup;
    use mothdmx_core::fixture::ChannelRole as R;
    let Some(f) = e.show.fixture(id) else { return false };
    let d = e.show.def_of(f);
    match kind.group() {
        FxGroup::Brightness => d.find(R::Intensity).is_some() || d.find(R::Shutter).is_some() || d.has_rgb(),
        FxGroup::Colour => d.has_rgb() || d.find(R::Cyan).is_some() || !d.color_wheels.is_empty(),
        FxGroup::Movement => d.find(R::Pan).is_some() || d.find(R::Tilt).is_some(),
    }
}

/// Stop live effects: of one kind's group ({kind}) or all of them, on the picked lights (every light when none is
/// picked).
fn stop_fx(e: &mut Engine, b: &Value) {
    let group = b.get("kind").and_then(|v| serde_json::from_value::<FxKind>(v.clone()).ok()).map(|k| k.group());
    let all = e.selected.is_empty();
    let sel = e.selected.clone();
    for fx in &mut e.fx {
        if group.is_none_or(|g| fx.kind.group() == g) {
            fx.fixtures.retain(|id| !all && !sel.contains(id));
        }
    }
    e.fx.retain(|f| !f.fixtures.is_empty());
}

/// Room for button `i`: 6 pages of buttons, as the desktop makes.
fn ensure_buttons(e: &mut Engine, i: usize) {
    let want = BUTTONS.max(i + 1);
    if e.show.buttons.len() < want {
        e.show.buttons.resize(want, OverrideButton::default());
        e.resize();
    }
}

/// Button `i`'s own scene ("Button 5: Red"), when it has one.
fn own_scene(e: &Engine, i: usize) -> Option<usize> {
    let tag = format!("Button {}:", i + 1);
    e.show.buttons[i].sequence.filter(|&q| e.show.sequences.get(q).is_some_and(|s| s.name.starts_with(&tag)))
}

/// Record what is set on the lights now into button `i`: its own scene "Button n: name", made or replaced.
fn record_button(e: &mut Engine, i: usize, b: &Value) -> Result<Value, String> {
    let step = e.capture_step(true, 1000, 0);
    if step.is_empty() {
        return Err("Nothing is set on the lights yet: pick lights and set the look for the button first".into());
    }
    if let Ok(n) = name_of(b) {
        e.show.buttons[i].label = n;
    }
    let label = if e.show.buttons[i].label.trim().is_empty() { format!("Button {}", i + 1) } else { e.show.buttons[i].label.clone() };
    let seq = Sequence::new(format!("Button {}: {label}", i + 1), vec![step]);
    match own_scene(e, i) {
        Some(q) => e.show.sequences[q] = seq,
        None => {
            e.show.sequences.push(seq);
            e.show.buttons[i].sequence = Some(e.show.sequences.len() - 1);
        }
    }
    e.show.buttons[i].label = label;
    Ok(json!({"ok": true}))
}

fn edit_button(e: &mut Engine, i: usize, b: &Value) -> Result<Value, String> {
    if let Some(v) = b.get("scene") {
        let q = v.as_u64().map(|q| q as usize);
        if q.is_some_and(|q| q >= e.show.sequences.len()) {
            return Err("no such scene".into());
        }
        if e.buttons.get(i).is_some_and(|s| s.active) {
            e.button_up(i);
            if let Some(s) = e.buttons.get_mut(i) {
                s.active = false;
            }
        }
        e.show.buttons[i].sequence = q;
    }
    if let Some(v) = b.get("label").and_then(|v| v.as_str()) {
        let name: String = v.trim().chars().take(NAME_MAX).collect();
        // its own scene follows the name
        if let Some(q) = own_scene(e, i).filter(|_| !name.is_empty()) {
            e.show.sequences[q].name = format!("Button {}: {name}", i + 1);
        }
        e.show.buttons[i].label = name;
    }
    if let Some(v) = b.get("flash").and_then(|v| v.as_bool()) {
        e.show.buttons[i].flash = v;
    }
    if let Some(v) = b.get("solo").and_then(|v| v.as_bool()) {
        e.show.buttons[i].exclusive = v;
    }
    Ok(json!({"ok": true}))
}

/// Button `i` empty again; its own scene goes with it (when nothing else plays it).
fn clear_button(e: &mut Engine, i: usize) {
    if let Some(s) = e.buttons.get_mut(i) {
        s.active = false;
    }
    let own = own_scene(e, i);
    e.show.buttons[i] = OverrideButton::default();
    if let Some(q) = own.filter(|&q| e.show.scene_uses(q).is_empty()) {
        e.remove_scene(q);
    }
    e.show.touch.retain(|t| t.what != TouchItem::Button(i));
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::FixtureDef;
    use mothdmx_core::show::Show;

    fn engine() -> Engine {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_rgb());
        show.patch_fixtures(d, 3, 0, Some(1));
        Engine::new(show)
    }

    fn post(e: &mut Engine, path: &str, b: Value) -> Result<Value, String> {
        let seg: Vec<&str> = path.split('/').collect();
        apply(e, &seg, &b).expect("a known path")
    }

    /// From the phone: set a look, keep it as a scene, add a step, tap it on and off, rename, copy and delete it.
    #[test]
    fn scenes_are_recorded_played_and_changed() {
        let mut e = engine();
        assert!(post(&mut e, "scenes/new", json!({})).is_err(), "nothing set yet");
        e.selected = [1, 2].into_iter().collect();
        e.set_color_selected(255, 0, 0);
        let q = post(&mut e, "scenes/new", json!({"name": "Red"})).unwrap()["scene"].as_u64().unwrap() as usize;
        assert_eq!(e.show.sequences[q].name, "Red");
        e.set_color_selected(0, 0, 255);
        post(&mut e, &format!("scenes/{q}/steps/add"), json!({})).unwrap();
        assert_eq!(e.show.sequences[q].steps.len(), 2);
        post(&mut e, &format!("scenes/{q}/steps/1"), json!({"scene_ms": 2500, "fade_ms": 500})).unwrap();
        assert_eq!((e.show.sequences[q].steps[1].scene_ms, e.show.sequences[q].steps[1].fade_ms), (2500, 500));
        post(&mut e, &format!("scenes/{q}/steps/1/move"), json!({"to": 0})).unwrap();
        assert_eq!(e.show.sequences[q].steps[0].scene_ms, 2500);
        // the step back on the lights: the user's values are that step's
        post(&mut e, &format!("scenes/{q}/steps/1/show"), json!({})).unwrap();
        e.tick(0.01);
        assert_eq!(&e.output()[1..4], &[255, 0, 0]);
        e.release_all();
        post(&mut e, &format!("scenes/{q}/toggle"), json!({})).unwrap();
        assert!(e.scene_slot(q).is_some());
        let st = state(&e);
        assert_eq!(st["scenes"][q]["playing"], true);
        assert_eq!(st["scenes"][q]["steps"], 2);
        post(&mut e, &format!("scenes/{q}/toggle"), json!({})).unwrap();
        assert!(e.scene_slot(q).is_none());
        post(&mut e, &format!("scenes/{q}/repeat"), json!({"repeat": {"Times": 3}})).unwrap();
        assert_eq!(e.show.sequences[q].repeat, Repeat::Times(3));
        assert!(post(&mut e, &format!("scenes/{q}/rename"), json!({"name": "  "})).is_err());
        post(&mut e, &format!("scenes/{q}/rename"), json!({"name": "Red and blue"})).unwrap();
        let c = post(&mut e, &format!("scenes/{q}/duplicate"), json!({})).unwrap()["scene"].as_u64().unwrap() as usize;
        assert_eq!(e.show.sequences[c].name, "Red and blue (copy)");
        let r = post(&mut e, &format!("scenes/{q}/cue"), json!({})).unwrap();
        assert_eq!(r["slot"], 0);
        let detail = get(&e, &["scenes", "0"]).unwrap().unwrap();
        assert_eq!(detail["uses"], "1 cue slot");
        assert!(post(&mut e, &format!("scenes/{c}/steps/0/delete"), json!({})).is_ok());
        assert!(post(&mut e, &format!("scenes/{c}/steps/0/delete"), json!({})).is_err(), "the last step stays");
        post(&mut e, &format!("scenes/{q}/delete"), json!({})).unwrap();
        assert_eq!(e.show.sequences.len(), 1);
        assert_eq!(e.show.cue.slots[0].sequence, None, "the cue let go of it");
        assert!(post(&mut e, "scenes/9/play", json!({})).is_err());
    }

    /// A show made, filled from the phone (the whole timeline sent back), played, paused, moved through and deleted.
    #[test]
    fn shows_are_made_played_and_edited() {
        let mut e = engine();
        e.selected = [1].into_iter().collect();
        e.set_color_selected(0, 255, 0);
        post(&mut e, "scenes/new", json!({"name": "Green"})).unwrap();
        let i = post(&mut e, "shows/new", json!({"name": "Party"})).unwrap()["show"].as_u64().unwrap() as usize;
        assert!(post(&mut e, &format!("shows/{i}/play"), json!({})).is_err(), "empty");
        let mut t = get(&e, &["shows", &i.to_string()]).unwrap().unwrap()["timeline"].clone();
        t["tracks"][0]["clips"] = json!([{"scene": 0, "start_ms": 0, "len_ms": 4000, "fade_in_ms": 9000}]);
        post(&mut e, &format!("shows/{i}/timeline"), json!({"timeline": t})).unwrap();
        let c = e.show.timelines[i].tracks[0].clips[0];
        assert_eq!((c.len_ms, c.fade_in_ms, c.speed), (4000, 4000, 1.0), "fades kept inside the clip");
        let mut bad = t.clone();
        bad["tracks"][0]["clips"][0]["scene"] = json!(7);
        assert!(post(&mut e, &format!("shows/{i}/timeline"), json!({"timeline": bad})).is_err());
        post(&mut e, &format!("shows/{i}/play"), json!({})).unwrap();
        assert!(e.show_state(i).is_some_and(|p| p.running));
        post(&mut e, &format!("shows/{i}/seek"), json!({"pos": 2.0})).unwrap();
        post(&mut e, &format!("shows/{i}/toggle"), json!({})).unwrap();
        let st = state(&e);
        assert_eq!(st["shows"][i]["paused"], true);
        assert_eq!(st["shows"][i]["pos"], 2.0);
        assert_eq!(st["shows"][i]["mini"].as_array().unwrap().len(), 1);
        post(&mut e, &format!("shows/{i}/repeat"), json!({"repeat": "Forever"})).unwrap();
        assert!(state(&e)["shows"][i]["repeat"].as_str().unwrap().contains("over and over"));
        post(&mut e, &format!("shows/{i}/duplicate"), json!({})).unwrap();
        post(&mut e, &format!("shows/{i}/delete"), json!({})).unwrap();
        assert_eq!(e.show.timelines.len(), 1);
        assert!(e.show_plays.is_empty(), "it stopped with it");
    }

    /// Effects on the picked lights: started, changed, stopped by kind.
    #[test]
    fn effects_from_the_phone() {
        let mut e = engine();
        assert!(post(&mut e, "fx", json!({"kind": "Flash"})).is_err(), "no lights picked");
        e.selected = [1, 2, 3].into_iter().collect();
        assert!(post(&mut e, "fx", json!({"kind": "Circle"})).is_err(), "RGB PARs don't move");
        post(&mut e, "fx", json!({"kind": "Flash", "style": "Chase", "bpm": 140})).unwrap();
        post(&mut e, "fx", json!({"kind": "Rainbow"})).unwrap();
        assert_eq!(e.fx.len(), 2);
        post(&mut e, "fx/0", json!({"bpm": 90, "reverse": true})).unwrap();
        assert!(e.fx[0].reverse && e.fx[0].bpm == 90.0);
        post(&mut e, "fx/stop", json!({"kind": "Fade"})).unwrap();
        assert_eq!(e.fx.len(), 1, "Fade stops the brightness effect (the flash)");
        post(&mut e, "fx/stop", json!({})).unwrap();
        assert!(e.fx.is_empty());
    }

    /// A look recorded into a button from the phone, renamed with its scene, made a hold button, then cleared.
    #[test]
    fn buttons_and_groups_from_the_phone() {
        let mut e = engine();
        e.selected = [2].into_iter().collect();
        e.set_color_selected(0, 0, 255);
        post(&mut e, "buttons/40/record", json!({"name": "Blue"})).unwrap();
        assert_eq!(e.show.buttons.len(), BUTTONS);
        let q = e.show.buttons[40].sequence.unwrap();
        assert_eq!(e.show.sequences[q].name, "Button 41: Blue");
        post(&mut e, "buttons/40/edit", json!({"label": "Deep blue", "flash": true})).unwrap();
        assert_eq!(e.show.sequences[q].name, "Button 41: Deep blue");
        assert!(e.show.buttons[40].flash);
        assert_eq!(state(&e)["scenes"][q]["button"], true);
        post(&mut e, "buttons/40/touch", json!({})).unwrap();
        assert_eq!(state(&e)["touch"][0]["name"], "Deep blue");
        post(&mut e, "buttons/40/clear", json!({})).unwrap();
        assert!(e.show.sequences.is_empty(), "its own scene went with it");
        assert!(e.show.touch.is_empty());
        assert!(post(&mut e, "buttons/999/record", json!({})).is_err());
        // groups
        assert!(post(&mut e, "groups/new", json!({"name": ""})).is_err());
        e.selected = [1, 3].into_iter().collect();
        post(&mut e, "groups/new", json!({"name": "Ends"})).unwrap();
        post(&mut e, "groups/new", json!({"name": "Middle"})).unwrap();
        assert_eq!(e.show.groups[0].fixtures, vec![1, 3]);
        e.group_blackout.insert(1);
        post(&mut e, "groups/0/delete", json!({})).unwrap();
        assert_eq!(e.show.groups[0].name, "Middle");
        assert!(e.group_blackout.contains(&0), "its blackout moved with it");
    }
}
