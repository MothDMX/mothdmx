//! The look of the picked lights from the web remote: one-tap quick picks (off, full, strobe, white, point up, the
//! light's own sound program, fog), colours that also turn colour wheels to the nearest slot, the beam's controls by
//! what they do (zoom, focus, prism...), and movement patterns going round where the heads point.
//!
//! Movement runs here, in the web server (`tick_moves`, ~40 times a second), so it works without the desktop window
//! too: each head goes round the pattern in real angles round where it points (`beam::ShapeRun`), kept out of its
//! keep-out areas, the same way the desktop's Movement card does it. `moves/bake` turns the movement into a scene.

use mothdmx_core::beam::{self, ShapeRun};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{ChannelRole as R, FixtureDef, PatchedFixture};
use mothdmx_core::moves::{self as mv, Direction, MoveFx, PatternRef};
use mothdmx_core::view3d::{aim16, pos_of16};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// Copy channel values: the kind of light (library index) and its channels.
static CLIPBOARD: Mutex<Option<(usize, Vec<u8>)>> = Mutex::new(None);

/// Colour LEDs "Off" turns down on lights without a dimmer or shutter.
const COLOUR_LEDS: [R; 7] = [R::Red, R::Green, R::Blue, R::White, R::White2, R::Amber, R::Uv];

/// The beam's controls the remote offers by what they do, with the words for them.
const ROLES: [(R, &str); 16] = [
    (R::Intensity, "Brightness"),
    (R::Strobe, "Strobe"),
    (R::Shutter, "Shutter"),
    (R::White, "White"),
    (R::Amber, "Amber"),
    (R::Uv, "UV"),
    (R::Zoom, "Zoom (beam width)"),
    (R::Focus, "Focus (sharp edges)"),
    (R::Iris, "Iris (beam size)"),
    (R::Frost, "Frost (soft beam)"),
    (R::Prism, "Prism"),
    (R::PrismRot, "Prism turning"),
    (R::GoboRot1, "Gobo turning"),
    (R::PtSpeed, "Movement speed (0 = fastest)"),
    (R::Program, "Built-in programs"),
    (R::ProgramSpeed, "Program speed"),
];

fn selected(e: &Engine) -> impl Iterator<Item = &PatchedFixture> {
    e.show.patch.iter().filter(|f| e.selected.contains(&f.id))
}

/// Value a channel has now: the user's value, else what is being sent.
fn current(e: &Engine, id: u32, ch: usize) -> Option<u8> {
    let s = e.fixture_slot(id, ch)?;
    Some(e.programmer.get(&s).copied().unwrap_or_else(|| e.output().get(s).copied().unwrap_or(0)))
}

fn set(e: &mut Engine, sets: &[(u32, usize, u8)]) {
    for &(id, c, v) in sets {
        e.set_channel(id, c, v);
    }
}

fn is_set(e: &Engine, sets: &[(u32, usize, u8)]) -> bool {
    !sets.is_empty() && sets.iter().all(|&(id, c, v)| current(e, id, c) == Some(v))
}

/// What "Off" (`full` false) and "Full" set on each picked light: the dimmer to its zero / full; the shutter open for
/// Full, and closed for Off on lights without a dimmer. Lights with neither go dark through their colour LEDs (and out
/// of their own programs).
fn levels(e: &Engine, full: bool) -> Vec<(u32, usize, u8)> {
    let mut sets = Vec::new();
    for f in selected(e) {
        let d = e.show.def_of(f);
        let (dim, shutter) = (d.find(R::Intensity), d.find(R::Shutter));
        if let Some(c) = dim {
            sets.push((f.id, c, if full { d.intensity_range.1 } else { d.intensity_range.0 }));
        }
        if let Some(c) = shutter.filter(|_| full || dim.is_none()) {
            let (closed, open) = d.shutter();
            sets.push((f.id, c, if full { open } else { closed }));
        }
        if dim.is_none() && shutter.is_none() && !full {
            sets.extend(COLOUR_LEDS.iter().filter_map(|r| d.find(*r)).map(|c| (f.id, c, 0)));
            if let Some(m) = d.mode_channel.filter(|m| m.channel < d.channels.len()) {
                sets.push((f.id, m.channel, d.channels[m.channel].default));
            }
        }
    }
    sets
}

/// What strobe `level` (0 off, 1 slow, 2 medium, 3 fast) sets on each picked light, the way that light strobes: its
/// strobe channel, its mode channel (LED PARs) or its shutter.
fn strobe_sets(e: &Engine, level: usize) -> Vec<(u32, usize, u8)> {
    let mut sets = Vec::new();
    for f in selected(e) {
        let d = e.show.def_of(f);
        let (lo, me, hi) = d.strobe_speeds();
        let speed = [0, lo, me, hi][level.min(3)];
        if let Some(c) = d.find(R::Strobe) {
            sets.push((f.id, c, if level == 0 { d.channels[c].default } else { speed }));
        } else if let Some((mc, strobe, sp)) = d.mode_strobe() {
            if level == 0 {
                sets.push((f.id, mc, d.channels[mc].default));
            } else {
                sets.push((f.id, mc, strobe));
                sets.extend(sp.map(|c| (f.id, c, speed)));
            }
        } else if let Some(c) = d.find(R::Shutter) {
            sets.push((f.id, c, if level == 0 { d.shutter().1 } else { speed }));
        }
    }
    sets
}

/// Whether the picked lights strobe now (any of them away from its resting value).
fn strobing(e: &Engine) -> bool {
    let off = strobe_sets(e, 0);
    !off.is_empty() && !is_set(e, &off) && !is_set(e, &levels(e, false))
}

/// A picked light's own sound-to-light program: (light, its program channel, the sound range's value, the channel's
/// resting value).
fn sound_programs(e: &Engine) -> Vec<(u32, usize, u8, u8, (u8, u8))> {
    let is_sound = |l: &str| ["sound", "music", "audio"].iter().any(|w| l.to_lowercase().contains(w));
    selected(e)
        .filter_map(|f| {
            let d = e.show.def_of(f);
            d.channels.iter().enumerate().filter(|(_, c)| c.role == R::Program).find_map(|(ch, c)| {
                let r = c.ranges.iter().find(|r| is_sound(&r.label))?;
                Some((f.id, ch, r.value(), c.default, (r.from, r.to)))
            })
        })
        .collect()
}

/// Pick a colour on the picked lights: RGB (or CMY) with white / amber / UV off so it shows as picked ("White" turns
/// the white LEDs on instead); lights with only a colour wheel turn it to the nearest colour it has.
fn pick_colour(e: &mut Engine, c: [u8; 3], white: bool) {
    e.set_color_selected(c[0], c[1], c[2]);
    for role in [R::White, R::White2, R::Amber, R::Uv] {
        e.set_role_selected(role, if white && role == R::White { 255 } else { 0 });
    }
    let wheels: Vec<(u32, usize, u8)> = selected(e)
        .filter_map(|f| {
            let d = e.show.def_of(f);
            if d.has_rgb() || d.find(R::Cyan).is_some() {
                return None;
            }
            d.nearest_colour((c[0], c[1], c[2])).map(|(ch, v)| (f.id, ch, v))
        })
        .collect();
    set(e, &wheels);
}

/// Set pan (`x`) and/or tilt (`y`) of a light, 0..1, on the fine channels too.
fn write_axes(e: &mut Engine, id: u32, d: &FixtureDef, x: Option<f32>, y: Option<f32>) {
    for (pos, coarse, fine) in [(x, R::Pan, R::PanFine), (y, R::Tilt, R::TiltFine)] {
        let (Some(p), Some(c)) = (pos, d.find(coarse)) else { continue };
        let t = (p.clamp(0.0, 1.0) * 65535.0).round() as u16;
        e.set_channel(id, c, (t >> 8) as u8);
        if let Some(fc) = d.find(fine) {
            e.set_channel(id, fc, (t & 0xFF) as u8);
        }
    }
}

fn moves(d: &FixtureDef) -> bool {
    d.find(R::Pan).is_some() || d.find(R::Tilt).is_some()
}

/// What the remote shows for the picked lights besides their channels: the controls they have by what they do, which
/// quick picks work and which are on.
pub fn selection(e: &Engine) -> Value {
    let roles: Vec<Value> = ROLES
        .iter()
        .filter_map(|&(role, name)| {
            let f = selected(e).find(|f| e.show.def_of(f).find(role).is_some())?;
            let d = e.show.def_of(f);
            let ch = d.find(role)?;
            let v = current(e, f.id, ch).unwrap_or(0);
            let range = d.channels[ch].range_of(v).map(|r| r.label.trim().to_string()).filter(|l| !l.is_empty());
            let over = e.fixture_slot(f.id, ch).is_some_and(|s| e.programmer.contains_key(&s));
            Some(json!({"role": role, "name": name, "value": v, "over": over, "range": range}))
        })
        .collect();
    let (off, full) = (levels(e, false), levels(e, true));
    let sound = sound_programs(e);
    let mv = live_moves();
    json!({
        "roles": roles,
        "quick": {
            "off": !off.is_empty(), "off_on": is_set(e, &off),
            "full": !full.is_empty(), "full_on": is_set(e, &full),
            "strobe": !strobe_sets(e, 0).is_empty(), "strobe_on": strobing(e),
            "moves": selected(e).any(|f| moves(e.show.def_of(f))),
            "circle_on": mv.on && mv.fx.pattern == PatternRef::Builtin(1),
            "fog": selected(e).any(|f| e.show.def_of(f).find(R::Fog).is_some()),
            "sound": !sound.is_empty(),
            "sound_on": !sound.is_empty() && sound.iter().all(|&(id, ch, _, _, (a, b))| current(e, id, ch).is_some_and(|v| v >= a && v <= b)),
            "white": selected(e).any(|f| { let d = e.show.def_of(f); d.find(R::White).is_some() || d.has_rgb() }),
        },
    })
}

/// The fog machines: whether there are any (fog, fan) and their levels now.
pub fn fog_state(e: &Engine) -> Value {
    let level = |role: R| e.show.patch.iter().find_map(|f| e.show.def_of(f).find(role).map(|c| current(e, f.id, c).unwrap_or(0)));
    let (fog, fan) = (level(R::Fog), level(R::Fan));
    json!({"fog": fog.is_some(), "fan": fan.is_some(), "level": fog.unwrap_or(0), "fan_level": fan.unwrap_or(0)})
}

/// POST requests for the look of the picked lights; None when the path isn't one of them.
pub fn apply(e: &mut Engine, seg: &[&str], b: &Value) -> Option<Result<Value, String>> {
    let ok = Ok(json!({"ok": true}));
    Some(match seg {
        ["programmer", "quick"] => {
            if e.selected.is_empty() {
                return Some(Err("Pick the lights first".into()));
            }
            match b.get("what").and_then(|v| v.as_str()).unwrap_or("") {
                "off" => {
                    let s = levels(e, false);
                    set(e, &s);
                }
                "full" => {
                    let s = levels(e, true);
                    set(e, &s);
                }
                "strobe" => {
                    // a level 0-3, or on / off the other way round
                    let level = b.get("level").and_then(|v| v.as_u64()).map(|v| v as usize).unwrap_or(if strobing(e) { 0 } else { 2 });
                    let s = strobe_sets(e, level);
                    set(e, &s);
                }
                "white" => pick_colour(e, [255, 255, 255], true),
                "up" => {
                    let ids: Vec<(u32, FixtureDef)> = selected(e).filter(|f| moves(e.show.def_of(f))).map(|f| (f.id, e.show.def_of(f).clone())).collect();
                    for (id, d) in ids {
                        write_axes(e, id, &d, Some(0.5), Some(0.5));
                    }
                }
                "sound" => {
                    let progs = sound_programs(e);
                    let on = progs.iter().all(|&(id, ch, _, _, (a, b))| current(e, id, ch).is_some_and(|v| v >= a && v <= b));
                    for (id, ch, v, rest, _) in progs {
                        e.set_channel(id, ch, if on { rest } else { v });
                    }
                }
                "fog" => {
                    let on = b.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
                    if on {
                        e.set_role_selected(R::Fog, 255);
                    } else {
                        let slots: Vec<usize> = selected(e).filter_map(|f| e.show.def_of(f).find(R::Fog).map(|c| f.slot(c))).collect();
                        for s in slots {
                            e.programmer.remove(&s);
                        }
                    }
                }
                _ => return Some(Err("what must be off, full, strobe, white, up, sound or fog".into())),
            }
            ok
        }
        ["fog", "level"] => {
            // every fog machine at once (the Fog window's faders)
            let role = match b.get("role").and_then(|v| v.as_str()) {
                Some("Fan") => R::Fan,
                _ => R::Fog,
            };
            let v = b.get("value").and_then(|v| v.as_u64()).unwrap_or(0).min(255) as u8;
            let sets: Vec<(u32, usize)> = e.show.patch.iter().filter_map(|f| e.show.def_of(f).find(role).map(|c| (f.id, c))).collect();
            if sets.is_empty() {
                return Some(Err(format!("None of your lights has a {} channel", if role == R::Fan { "fan" } else { "fog" })));
            }
            for (id, c) in sets {
                e.set_channel(id, c, v);
            }
            ok
        }
        ["programmer", "fog"] => {
            // held: fog on the picked lights while it is down
            let on = b.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            if on {
                e.set_role_selected(R::Fog, 255);
            } else {
                let slots: Vec<usize> = selected(e).filter_map(|f| e.show.def_of(f).find(R::Fog).map(|c| f.slot(c))).collect();
                for s in slots {
                    e.programmer.remove(&s);
                }
            }
            ok
        }
        ["favorite", "save"] => {
            // what the lights show now: the Favorite button puts it out again
            let snap = e.output().to_vec();
            e.show.favorite = Some(snap);
            Ok(json!({"ok": true, "message": "Kept as the Favorite look"}))
        }
        ["startup", "save"] => {
            // what the user set becomes what the lights show when nothing plays (each kind of light's defaults)
            let prog: Vec<(usize, u8)> = e.programmer.iter().map(|(k, v)| (*k, *v)).collect();
            if prog.is_empty() {
                return Some(Err("Set something on the lights first".into()));
            }
            let patch = e.show.patch.clone();
            for f in &patch {
                let n = e.show.library[f.def].channel_count();
                for c in 0..n {
                    if let Some((_, v)) = prog.iter().find(|(s, _)| *s == f.slot(c)) {
                        e.show.library[f.def].channels[c].default = *v;
                    }
                }
            }
            Ok(json!({"ok": true, "message": "The lights start like this now when nothing plays"}))
        }
        ["programmer", "copy"] => {
            let Some(f) = selected(e).next() else { return Some(Err("Pick a light to copy from".into())) };
            let d = e.show.def_of(f);
            let vals: Vec<u8> = (0..d.channel_count()).map(|c| current(e, f.id, c).unwrap_or(0)).collect();
            *CLIPBOARD.lock().unwrap_or_else(|p| p.into_inner()) = Some((f.def, vals));
            Ok(json!({"ok": true, "message": format!("Copied {}'s channels", f.label)}))
        }
        ["programmer", "paste"] => {
            let Some((def, vals)) = CLIPBOARD.lock().unwrap_or_else(|p| p.into_inner()).clone() else { return Some(Err("Copy a light's channels first".into())) };
            let ids: Vec<u32> = selected(e).filter(|f| f.def == def).map(|f| f.id).collect();
            if ids.is_empty() {
                return Some(Err("Pick lights of the same kind to paste onto".into()));
            }
            let sets: Vec<(usize, u8)> = vals.iter().copied().enumerate().collect();
            for id in &ids {
                e.set_channels(*id, &sets);
            }
            Ok(json!({"ok": true, "message": format!("Pasted onto {} light{}", ids.len(), if ids.len() == 1 { "" } else { "s" })}))
        }
        ["wheel", "slot"] => (|| {
            // a slot of the first picked light's wheel: its name and swatch colour, for every light of that kind
            let gobo = b.get("kind").and_then(|v| v.as_str()) == Some("gobo");
            let wi = b.get("wheel").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let si = b.get("slot").and_then(|v| v.as_u64()).ok_or("missing 'slot'")? as usize;
            let di = selected(e).next().map(|f| f.def).ok_or("Pick a light first")?;
            let change = |d: &mut FixtureDef| -> Result<(), String> {
                let w = if gobo { d.gobo_wheels.get_mut(wi) } else { d.color_wheels.get_mut(wi) }.ok_or("no such wheel")?;
                let slot = w.slots.get_mut(si).ok_or("no such slot")?;
                if let Some(l) = b.get("label").and_then(|v| v.as_str()) {
                    let l: String = l.trim().chars().take(40).collect();
                    if !l.is_empty() {
                        slot.label = l;
                    }
                }
                match b.get("colour") {
                    Some(Value::Null) => slot.colour = None,
                    Some(Value::String(h)) => slot.colour = Some(crate::parse_hex(h).ok_or("colour must look like #ff8800")?),
                    _ => {}
                }
                Ok(())
            };
            change(&mut e.show.library[di])?;
            Ok(json!({"ok": true, "custom": e.show.library[di].clone()}))
        })(),
        ["programmer", "pick"] => {
            let h = b.get("hex").and_then(|v| v.as_str()).unwrap_or("");
            let Some(c) = crate::parse_hex(h) else { return Some(Err("hex must look like #ff8800".into())) };
            pick_colour(e, c, c == [255, 255, 255]);
            ok
        }
        ["programmer", "aim"] => {
            // pan / tilt 0..1 with the fine channels (the remote's pad)
            let x = b.get("pan").and_then(|v| v.as_f64()).map(|v| v as f32);
            let y = b.get("tilt").and_then(|v| v.as_f64()).map(|v| v as f32);
            let ids: Vec<(u32, FixtureDef)> = selected(e).filter(|f| moves(e.show.def_of(f))).map(|f| (f.id, e.show.def_of(f).clone())).collect();
            for (id, d) in ids {
                write_axes(e, id, &d, x, y);
            }
            ok
        }
        _ => return None,
    })
}

// ----------------------------------------------------------------- movement

/// The movement going on from the web remote.
#[derive(Clone)]
pub struct LiveMove {
    pub on: bool,
    pub fx: MoveFx,
    /// Order the lights left to right in the room (else as patched).
    pub left_to_right: bool,
    /// The lights going round, and the pan / tilt (16 bit) last sent to each, to notice when they are aimed elsewhere.
    runs: HashMap<u32, (ShapeRun, (u16, u16))>,
    lights: Vec<u32>,
    last: Option<Instant>,
}

impl Default for LiveMove {
    fn default() -> Self {
        LiveMove { on: false, fx: MoveFx::default(), left_to_right: true, runs: HashMap::new(), lights: Vec::new(), last: None }
    }
}

static MOVES: OnceLock<Mutex<LiveMove>> = OnceLock::new();

/// Tests that start or stop the movement (one movement for the whole server) take turns.
#[cfg(test)]
pub static MOVES_TESTS: Mutex<()> = Mutex::new(());

fn moves_lock() -> std::sync::MutexGuard<'static, LiveMove> {
    MOVES.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner())
}

fn live_moves() -> LiveMove {
    moves_lock().clone()
}

/// Degrees from the middle of a pattern to its edge for "how big" 0-255.
fn size_degrees(v: u8) -> f32 {
    v as f32 / 255.0 * 120.0
}

/// Go on with the movement: every head of it a step round its pattern. Called ~40 times a second.
pub fn tick_moves(engine: &Arc<Mutex<Engine>>) {
    let mut m = moves_lock();
    let now = Instant::now();
    let dt = m.last.map_or(0.0, |t| (now - t).as_secs_f32()).min(0.25);
    m.last = Some(now);
    if !m.on && m.runs.is_empty() {
        return;
    }
    let mut e = engine.lock().unwrap();
    if !m.on {
        // stopped: each light back where it was aimed (out of its keep-out areas)
        for (id, (run, _)) in m.runs.drain() {
            let Some(f) = e.show.fixture(id) else { continue };
            let d = e.show.def_of(f).clone();
            let r = beam::Range::of(&d);
            let a = mv::keep_out_angles(&f.mount, &f.keep_out, r, beam::aim(run.centre, r, run.last));
            let (x, y) = r.positions(a);
            write_axes(&mut e, id, &d, Some(x), Some(y));
        }
        return;
    }
    let fx = m.fx;
    let customs = e.show.patterns.clone();
    let ids = m.lights.clone();
    let n = ids.len().max(1);
    let rounds = dt * 1000.0 / fx.round_ms.max(100) as f32;
    for (i, id) in ids.iter().enumerate() {
        let Some(f) = e.show.fixture(*id) else { continue };
        let d = e.show.def_of(f).clone();
        if !moves(&d) {
            continue;
        }
        let (mount, zones) = (f.mount, f.keep_out.clone());
        let r = beam::Range::of(&d);
        let sent = aim16(&e, *id, &d);
        let at = r.angles(pos_of16(sent));
        let (run, last) = m.runs.entry(*id).or_insert_with(|| (ShapeRun::new(at), sent));
        if *last != sent {
            // aimed somewhere else: the pattern goes round the new place
            run.centre = beam::direction(at);
            run.last = at;
        }
        let disc = beam::Disc::mounted(90.0, &mount);
        let point = |ph: f32| fx.point(&customs, i, n, ph);
        let a = run.step_with(&disc, &point, fx.size, rounds, r);
        let a = mv::keep_out_angles(&mount, &zones, r, a);
        run.last = a;
        let (x, y) = r.positions(a);
        write_axes(&mut e, *id, &d, Some(x), Some(y));
        *last = aim16(&e, *id, &d);
    }
}

/// The patterns to choose from and the movement now.
pub fn moves_state(e: &Engine) -> Value {
    let m = live_moves();
    let pattern = |p: PatternRef| match p {
        PatternRef::Builtin(i) => format!("b{i}"),
        PatternRef::Custom(i) => format!("c{i}"),
    };
    let mut list: Vec<Value> = mv::BUILTINS
        .iter()
        .enumerate()
        .map(|(i, (name, group))| json!({"id": format!("b{i}"), "name": name, "group": group, "path": path_of(&e.show.patterns, PatternRef::Builtin(i))}))
        .collect();
    list.extend(e.show.patterns.iter().enumerate().map(|(i, p)| json!({"id": format!("c{i}"), "name": p.name, "group": "Mine", "path": path_of(&e.show.patterns, PatternRef::Custom(i))})));
    json!({
        "on": m.on,
        "pattern": pattern(m.fx.pattern),
        "size": (m.fx.size / 120.0 * 255.0).round(),
        "round_ms": m.fx.round_ms,
        "width": m.fx.width,
        "height": m.fx.height,
        "rotate": m.fx.rotate,
        "dir": m.fx.dir,
        "spread": m.fx.spread,
        "mirror": m.fx.mirror,
        "left_to_right": m.left_to_right,
        "lights": m.lights.len(),
        "patterns": list,
    })
}

/// A pattern as 24 points (-1..1, y down) for a small picture of it.
fn path_of(customs: &[mv::Pattern], p: PatternRef) -> Vec<[f32; 2]> {
    (0..24).map(|k| p.point(customs, k as f32 / 24.0)).map(|(x, y)| [(x * 100.0).round() / 100.0, (y * 100.0).round() / 100.0]).collect()
}

fn parse_pattern(s: &str, customs: usize) -> Result<PatternRef, String> {
    let n = |t: &str| t.parse::<usize>().ok();
    match (s.get(..1), s.get(1..).and_then(n)) {
        (Some("b"), Some(i)) if i < mv::BUILTINS.len() => Ok(PatternRef::Builtin(i)),
        (Some("c"), Some(i)) if i < customs => Ok(PatternRef::Custom(i)),
        _ => Err("no such pattern (b0-b24, or c<n> for your own)".into()),
    }
}

/// POST moves {pattern?, size?, round_ms?, width?, height?, rotate?, dir?, spread?, mirror?, left_to_right?, on?}
/// and moves/bake {name, steps}.
pub fn apply_moves(e: &mut Engine, seg: &[&str], b: &Value) -> Option<Result<Value, String>> {
    match seg {
        ["moves"] => Some((|| {
            let mut m = moves_lock();
            if let Some(p) = b.get("pattern").and_then(|v| v.as_str()) {
                m.fx.pattern = parse_pattern(p, e.show.patterns.len())?;
            }
            let f = |k: &str| b.get(k).and_then(|v| v.as_f64()).map(|v| v as f32).filter(|v| v.is_finite());
            if let Some(v) = f("size") {
                m.fx.size = size_degrees(v.clamp(0.0, 255.0) as u8);
            }
            if let Some(v) = f("round_ms") {
                m.fx.round_ms = v.clamp(300.0, 120_000.0) as u32;
            }
            if let Some(v) = f("width") {
                m.fx.width = v.clamp(0.0, 2.0);
            }
            if let Some(v) = f("height") {
                m.fx.height = v.clamp(0.0, 2.0);
            }
            if let Some(v) = f("rotate") {
                m.fx.rotate = v.clamp(-180.0, 180.0);
            }
            if let Some(v) = f("spread") {
                m.fx.spread = v.clamp(0.0, 1.0);
            }
            if let Some(v) = b.get("dir") {
                m.fx.dir = serde_json::from_value::<Direction>(v.clone()).map_err(|_| "dir must be Forward, Backward or BackAndForth")?;
            }
            if let Some(v) = b.get("mirror").and_then(|v| v.as_bool()) {
                m.fx.mirror = v;
            }
            if let Some(v) = b.get("left_to_right").and_then(|v| v.as_bool()) {
                m.left_to_right = v;
            }
            let start = match b.get("on").and_then(|v| v.as_bool()) {
                Some(true) => true,
                Some(false) => {
                    m.on = false;
                    false
                }
                // a new pattern picked while moving: the same lights go on with it
                None => false,
            };
            if start || (m.on && b.get("lights").is_some()) {
                let order: Vec<u32> = if m.left_to_right { mothdmx_core::room::left_to_right(&e.show) } else { e.show.patch.iter().map(|f| f.id).collect() };
                let ids: Vec<u32> = order.into_iter().filter(|id| e.selected.contains(id) && e.show.fixture(*id).is_some_and(|f| moves(e.show.def_of(f)))).collect();
                if ids.is_empty() {
                    return Err(if e.selected.is_empty() { "Pick the moving heads first".into() } else { "None of the picked lights can move".to_string() });
                }
                m.runs.retain(|id, _| ids.contains(id));
                m.lights = ids;
                m.on = true;
            }
            Ok(json!({"ok": true}))
        })()),
        ["moves", "pattern"] => Some((|| {
            let name: String = b.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().chars().take(40).collect();
            let name = if name.is_empty() { format!("My pattern {}", e.show.patterns.len() + 1) } else { name };
            let raw: Vec<[f32; 2]> = b
                .get("points")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|p| Some([p.get(0)?.as_f64()? as f32, p.get(1)?.as_f64()? as f32])).filter(|p| p[0].is_finite() && p[1].is_finite()).take(2000).collect())
                .unwrap_or_default();
            let closed = b.get("closed").and_then(|v| v.as_bool()).unwrap_or(true);
            let smooth = b.get("smooth").and_then(|v| v.as_bool()).unwrap_or(true);
            let p = mv::Pattern::from_drawing(&name, &raw, closed, smooth).ok_or("Draw a line first (at least two points)")?;
            e.show.patterns.push(p);
            Ok(json!({"ok": true, "pattern": format!("c{}", e.show.patterns.len() - 1)}))
        })()),
        ["moves", "pattern", n, "delete"] => Some((|| {
            let n: usize = n.parse().ok().filter(|n| *n < e.show.patterns.len()).ok_or("no such pattern")?;
            e.show.patterns.remove(n);
            let mut m = moves_lock();
            // the movement going round it stops; one round a later pattern follows it down
            match m.fx.pattern {
                PatternRef::Custom(i) if i == n => {
                    m.on = false;
                    m.fx.pattern = PatternRef::Builtin(1);
                }
                PatternRef::Custom(i) if i > n => m.fx.pattern = PatternRef::Custom(i - 1),
                _ => {}
            }
            Ok(json!({"ok": true}))
        })()),
        ["moves", "bake"] => Some((|| {
            let m = live_moves();
            let order: Vec<u32> = if m.left_to_right { mothdmx_core::room::left_to_right(&e.show) } else { e.show.patch.iter().map(|f| f.id).collect() };
            let ids: Vec<u32> = order.into_iter().filter(|id| e.selected.contains(id) && e.show.fixture(*id).is_some_and(|f| moves(e.show.def_of(f)))).collect();
            if ids.is_empty() {
                return Err("Pick the moving heads first".into());
            }
            let steps = b.get("steps").and_then(|v| v.as_u64()).unwrap_or(16).clamp(4, 64) as usize;
            let name = b.get("name").and_then(|v| v.as_str()).map(|n| n.trim().chars().take(80).collect::<String>()).filter(|n| !n.is_empty());
            let name = name.unwrap_or_else(|| e.show.free_scene_name(&m.fx.pattern.name(&e.show.patterns)));
            // round where each head points now (the middle of the movement when it is going round)
            let centre = |id: u32| -> Option<(f32, f32)> {
                if let Some((run, _)) = m.runs.get(&id) {
                    let f = e.show.fixture(id)?;
                    let r = beam::Range::of(e.show.def_of(f));
                    return Some(r.positions(beam::aim(run.centre, r, run.last)));
                }
                let f = e.show.fixture(id)?;
                Some(pos_of16(aim16(e, id, e.show.def_of(f))))
            };
            let seq = mv::bake(e, &ids, &m.fx, steps, &name, &centre);
            e.show.sequences.push(seq);
            Ok(json!({"ok": true, "scene": e.show.sequences.len() - 1}))
        })()),
        _ => None,
    }
}

/// Stop the movement (stopping everything from the remote).
pub fn stop_moves() {
    moves_lock().on = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::ChannelDef;
    use mothdmx_core::show::Show;

    fn head() -> FixtureDef {
        let mut d = FixtureDef::generic_rgb();
        for (n, r) in [("Pan", R::Pan), ("Tilt", R::Tilt), ("Dimmer", R::Intensity), ("Strobe", R::Strobe)] {
            d.channels.push(ChannelDef { name: n.into(), role: r, ..Default::default() });
        }
        d
    }

    /// Quick picks and colours from the phone, and a movement going round and baked into a scene.
    #[test]
    fn quick_picks_and_movement() {
        let _turn = MOVES_TESTS.lock().unwrap_or_else(|p| p.into_inner());
        let mut show = Show::default();
        let d = show.add_def(head());
        show.patch_fixtures(d, 2, 0, Some(1));
        let engine = Arc::new(Mutex::new(Engine::new(show)));
        {
            let mut e = engine.lock().unwrap();
            assert!(apply(&mut e, &["programmer", "quick"], &json!({"what": "full"})).unwrap().is_err(), "nothing picked");
            e.selected = [1, 2].into_iter().collect();
            apply(&mut e, &["programmer", "quick"], &json!({"what": "full"})).unwrap().unwrap();
            let s = selection(&e);
            assert_eq!(s["quick"]["full_on"], true);
            assert!(s["roles"].as_array().unwrap().iter().any(|r| r["role"] == "Strobe"));
            apply(&mut e, &["programmer", "quick"], &json!({"what": "strobe"})).unwrap().unwrap();
            assert_eq!(selection(&e)["quick"]["strobe_on"], true);
            apply(&mut e, &["programmer", "quick"], &json!({"what": "strobe"})).unwrap().unwrap();
            assert_eq!(selection(&e)["quick"]["strobe_on"], false, "again: stops");
            apply(&mut e, &["programmer", "pick"], &json!({"hex": "#00ff00"})).unwrap().unwrap();
            e.tick(0.01);
            assert_eq!(&e.output()[1..4], &[0, 255, 0]);
            apply(&mut e, &["programmer", "quick"], &json!({"what": "up"})).unwrap().unwrap();
            assert!(apply_moves(&mut e, &["moves"], &json!({"pattern": "b99"})).unwrap().is_err());
            apply_moves(&mut e, &["moves"], &json!({"pattern": "b1", "size": 128, "round_ms": 1000, "on": true})).unwrap().unwrap();
        }
        tick_moves(&engine);
        std::thread::sleep(std::time::Duration::from_millis(60));
        tick_moves(&engine);
        {
            let e = engine.lock().unwrap();
            let pan = e.programmer_value(1, 4).unwrap();
            assert_ne!(pan, 128, "the head went round");
            assert_eq!(moves_state(&e)["on"], true);
            assert_eq!(selection(&e)["quick"]["circle_on"], true);
        }
        {
            let mut e = engine.lock().unwrap();
            let r = apply_moves(&mut e, &["moves", "bake"], &json!({"name": "Round", "steps": 8})).unwrap().unwrap();
            let q = r["scene"].as_u64().unwrap() as usize;
            assert_eq!(e.show.sequences[q].name, "Round");
            assert_eq!(e.show.sequences[q].steps.len(), 8);
            apply_moves(&mut e, &["moves"], &json!({"on": false})).unwrap().unwrap();
        }
        tick_moves(&engine);
        assert!(!live_moves().on && live_moves().runs.is_empty());
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::*;
    use mothdmx_core::fixture::{Wheel, WheelSlot};
    use mothdmx_core::show::Show;

    /// A wheel slot renamed and given a swatch from the phone: every light of that kind shows it.
    #[test]
    fn wheel_slots_from_the_phone() {
        let mut d = FixtureDef::generic_rgb();
        d.channels.push(mothdmx_core::fixture::ChannelDef { name: "Colour".into(), role: R::Color1, ..Default::default() });
        d.color_wheels = vec![Wheel { channel: 4, slots: vec![WheelSlot::new(0, "Open"), WheelSlot { image: "Colors\\red.gif".into(), ..WheelSlot::new(20, "Red") }] }];
        let mut show = Show::default();
        let di = show.add_def(d);
        show.patch_fixtures(di, 2, 0, Some(1));
        let mut e = Engine::new(show);
        assert!(apply(&mut e, &["wheel", "slot"], &json!({"slot": 1})).unwrap().is_err(), "nothing picked");
        e.selected = [1].into_iter().collect();
        apply(&mut e, &["wheel", "slot"], &json!({"wheel": 0, "slot": 1, "label": "Deep red", "colour": "#cc0000"})).unwrap().unwrap();
        let s = &e.show.library[di].color_wheels[0].slots[1];
        assert_eq!((s.label.as_str(), s.colour, s.image.as_str()), ("Deep red", Some([0xcc, 0, 0]), "Colors\\red.gif"), "the picture stays");
        assert!(apply(&mut e, &["wheel", "slot"], &json!({"slot": 9})).unwrap().is_err());
    }
}
