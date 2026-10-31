//! The Auto DJ on a big screen, in the browser: `/bigscreen` (static/bigscreen.html, .css, .js; three.js for the 3D
//! stage) fed by its own WebSocket, `/api/bigscreen/ws` (PIN-protected like the rest of /api). What it shows comes from
//! `mothdmx_core::bigscreen` (the camera's `Director`, the cards' `Board`) and `mothdmx_core::view3d` (the lights),
//! which the desktop's big screen draws too, so both show the same.
//!
//! Messages to the page (JSON, one kind per message):
//! - `scene`: the room (surfaces, edges), the lights (kind, place, how they sit), their 3D models (`models`: meshes
//!   from `mothdmx_core::model3d`, `materials`), the camera's shots: when it changes.
//! - `gobos`: the gobo pictures (small grey PNGs, light where the beam goes through) the frames point into.
//! - `f`: about 30 a second: the clock, the beat clock, energy, lows / mids / highs, the camera, every light's beam.
//! - `board`: the cards in words (`Board`), a few times a second when it changes.
//! - `wave`: the timeline's new slices and its marks (looks, songs).
//! - `controls`: the touch controls down the side (`Controls`: buttons, choices, what is on), when they change.
//!
//! From the page: `{"shot": 1 | -1}` (the arrow keys), `{"start": true}` (Start when the Auto DJ is off) and the touch
//! controls' `{"ctl": ...}` (`bigscreen::Act`: blackout, strobe, colours, patterns... over every light). A strobe or
//! fog held down when the page goes away is let go.

use super::Ctx;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use mothdmx_core::bigscreen::{self as big, Act, Board, Controls, Director, SHOTS};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{Body, WheelSlot};
use mothdmx_core::model3d::{self, Kind, Mat};
use mothdmx_core::music::Heard;
use mothdmx_core::show::SurfaceKind;
use mothdmx_core::view3d::{self, Light};
use mothdmx_core::wave::Mark;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Big screens watching at once (each costs a little of the engine's time 30 times a second).
const MAX_VIEWERS: usize = 8;
static VIEWERS: AtomicUsize = AtomicUsize::new(0);

/// Makes a gobo slot's picture: a grey PNG, light where the beam goes through (the desktop app gives it: it knows
/// where the fixture library's pictures are and draws the drawn gobos the same way as its 3D stage).
pub type GoboPictures = Arc<dyn Fn(&WheelSlot) -> Option<Vec<u8>> + Send + Sync>;
static GOBO_PICTURES: OnceLock<GoboPictures> = OnceLock::new();
/// The pictures made so far (by the slot as JSON).
static GOBO_CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<Vec<u8>>>>>> = OnceLock::new();

pub fn set_gobo_pictures(f: GoboPictures) {
    let _ = GOBO_PICTURES.set(f);
}

/// One more viewer, while it lasts.
struct Viewer;

impl Viewer {
    fn join() -> Option<Viewer> {
        let n = VIEWERS.fetch_add(1, Ordering::SeqCst);
        if n >= MAX_VIEWERS {
            VIEWERS.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Viewer)
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        VIEWERS.fetch_sub(1, Ordering::SeqCst);
    }
}

pub async fn ws_handler(State(ctx): State<Ctx>, ws: WebSocketUpgrade) -> Response {
    let Some(v) = Viewer::join() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "too many big screens are watching").into_response();
    };
    // the page only ever sends a few bytes
    ws.max_message_size(1024).max_frame_size(1024).on_upgrade(move |socket| ws_loop(socket, ctx, v))
}

/// Rounded to `d` decimals, so the numbers stay short.
fn r(x: f32, d: i32) -> Value {
    let k = 10f64.powi(d);
    json!((x as f64 * k).round() / k)
}

fn v3(a: [f32; 3]) -> Value {
    json!([r(a[0], 3), r(a[1], 3), r(a[2], 3)])
}

fn hex(c: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// The room and the lights as they sit (the parts that only change when the rig does).
pub fn scene(e: &Engine, lights: &[Light]) -> Value {
    let st = &e.show.stage;
    let kind = |k: SurfaceKind| match k {
        SurfaceKind::Floor => "floor",
        SurfaceKind::Ceiling => "ceiling",
        SurfaceKind::Front => "front",
        SurfaceKind::Back => "back",
        SurfaceKind::Left => "left",
        SurfaceKind::Right => "right",
        SurfaceKind::Step => "step",
    };
    let surfaces: Vec<Value> = st.surfaces().iter().map(|s| json!({"c": s.corners.iter().map(|c| v3(*c)).collect::<Vec<_>>(), "n": v3(s.normal), "k": kind(s.kind)})).collect();
    let edges: Vec<Value> = st.edges().iter().map(|(a, b)| json!([v3(*a), v3(*b)])).collect();
    let order = mothdmx_core::room::left_to_right(&e.show);
    let mut models = serde_json::Map::new();
    for l in lights {
        models.entry(l.kind.key()).or_insert_with(|| model_json(l.kind));
    }
    let lights: Vec<Value> = lights
        .iter()
        .map(|l| {
            let base = match l.body {
                Body::MovingHead => Some(view3d::base_axes(&l.mount)),
                Body::Scanner => Some((mothdmx_core::beam::to_room(&l.mount, [1.0, 0.0, 0.0]), mothdmx_core::beam::to_room(&l.mount, [0.0, 1.0, 0.0]))),
                _ => None,
            };
            json!({
                "id": l.id,
                "label": l.label,
                "def": l.def,
                "body": view3d::body_key(l.body),
                "model": l.kind.key(),
                "pos": v3(l.pos),
                "head": v3(l.head),
                "up": v3(view3d::up(&l.mount)),
                "half": l.half,
                "pivot": view3d::pivot(l.body).0,
                "front": view3d::pivot(l.body).1,
                "base": base.map(|(a, b)| json!([v3(a), v3(b)])),
                // lights that can't move: which way they point and their long side (they are built once)
                "dir": (!l.moving).then(|| v3(l.dir)),
                "side": (!l.moving).then(|| v3(view3d::side(l.dir, l.mount.roll))),
                // a laser's own colours, from its name (one with colour channels shines in its colour: in the frames)
                "beams": e.show.library.get(l.def).filter(|d| l.body == Body::Laser && !d.has_rgb() && d.color_wheels.is_empty()).map(|d| view3d::laser_colours(&d.model).iter().map(|c| hex(*c)).collect::<Vec<_>>()),
            })
        })
        .collect();
    // things in the room: their mesh, one group per colour, base64 of little-endian numbers: corners (`pos`, i16 in
    // millimetres), normals (`nor`, i8 × 127) and triangles (`idx`, u32); and their convex parts with their colours,
    // which beams land on (`Stage::hit`) and the 2D plan draws
    let props: Vec<Value> = st
        .props
        .iter()
        .map(|q| {
            let mut groups: Vec<([u8; 3], Vec<u8>, Vec<u8>, Vec<u8>, u32)> = Vec::new();
            for (p, rgb) in model3d::prop_pieces(q).iter() {
                let i = match groups.iter().position(|g| g.0 == *rgb) {
                    Some(i) => i,
                    None => {
                        groups.push((*rgb, Vec::new(), Vec::new(), Vec::new(), 0));
                        groups.len() - 1
                    }
                };
                let g = &mut groups[i];
                for (v, n) in p.pos.iter().zip(&p.nor) {
                    for c in v {
                        g.1.extend(((c * 1000.0).round().clamp(-32767.0, 32767.0) as i16).to_le_bytes());
                    }
                    for c in n {
                        g.2.push((c * 127.0).round().clamp(-127.0, 127.0) as i8 as u8);
                    }
                }
                for t in &p.tri {
                    for k in t {
                        g.3.extend((k + g.4).to_le_bytes());
                    }
                }
                g.4 += p.pos.len() as u32;
            }
            let mesh: Vec<Value> = groups.iter().map(|(rgb, pos, nor, idx, _)| json!({"rgb": hex(*rgb), "pos": base64(pos), "nor": base64(nor), "idx": base64(idx)})).collect();
            let parts: Vec<Value> =
                q.parts().iter().map(|p| json!({"u": p.unit.key(), "c": v3(p.mid), "h": v3(p.half), "yaw": r(p.yaw, 4), "tilt": r(p.tilt, 4), "line": p.outlined(), "rgb": hex(p.finish.colour(q.colour))})).collect();
            json!({"name": q.title(), "kind": q.kind, "rgb": hex(q.colour), "turn": q.turn, "pos": v3(q.pos), "size": v3(q.size), "parts": parts, "mesh": mesh,
                   // flat on a wall: the way into the room (the page hides it while the camera can't see that wall)
                   "inward": q.against_wall().then(|| v3(q.inward()))})
        })
        .collect();
    json!({
        "props": props,
        // the solids (each a list of sides: outward normal, distance) for where beams leave the room, as `Stage::exit`
        "room": {"width": st.width, "depth": st.depth, "height": st.height, "top": st.top(), "surfaces": surfaces, "edges": edges,
                 "solids": st.solids().iter().map(|s| s.iter().map(|(n, d)| json!([v3(*n), r(*d, 4)])).collect::<Vec<_>>()).collect::<Vec<_>>()},
        "lights": lights,
        "models": models,
        "materials": Mat::ALL.iter().map(|m| {
            let k = m.look();
            (m.key().to_string(), json!({"rgb": hex(k.rgb), "spec": k.spec, "shine": k.shine, "glow": k.glow}))
        }).collect::<serde_json::Map<String, Value>>(),
        "order": order,
        "shots": SHOTS,
    })
}

/// A light's 3D model for the page: its pieces joined by part (0 base, 1 yoke, 2 head), material and decal, each as
/// base64 of little-endian numbers: corners (`pos`, i16 in tenths of a millimetre), normals (`nor`, i8 × 127) and
/// triangles (`idx`, u16). Made once per kind.
fn model_json(k: Kind) -> Value {
    static CACHE: OnceLock<Mutex<HashMap<Kind, Value>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(v) = cache.lock().unwrap().get(&k) {
        return v.clone();
    }
    let model = model3d::model(k);
    let mut groups: Vec<((usize, Mat, bool), Vec<u8>, Vec<u8>, Vec<u8>, u32)> = Vec::new();
    for p in &model.pieces {
        let key = (p.part.index(), p.mat, p.decal);
        let i = match groups.iter().position(|g| g.0 == key) {
            Some(i) => i,
            None => {
                groups.push((key, Vec::new(), Vec::new(), Vec::new(), 0));
                groups.len() - 1
            }
        };
        let g = &mut groups[i];
        for (q, n) in p.pos.iter().zip(&p.nor) {
            for c in q {
                g.1.extend(((c * 1e4).round().clamp(-32767.0, 32767.0) as i16).to_le_bytes());
            }
            for c in n {
                g.2.push((c * 127.0).round().clamp(-127.0, 127.0) as i8 as u8);
            }
        }
        for t in &p.tri {
            for i in t {
                g.3.extend(((i + g.4) as u16).to_le_bytes());
            }
        }
        g.4 += p.pos.len() as u32;
    }
    let v = Value::Array(
        groups
            .iter()
            .map(|((part, mat, decal), pos, nor, idx, _)| json!({"part": part, "mat": mat.key(), "decal": decal, "pos": base64(pos), "nor": base64(nor), "idx": base64(idx)}))
            .collect(),
    );
    cache.lock().unwrap().insert(k, v.clone());
    v
}

/// The gobo slots the frames can point at: every slot of the first gobo wheel of each kind of moving light and laser
/// (not the open ones), as (fixture type, slot index, slot, whether it is a laser's pattern).
fn gobo_table(e: &Engine) -> Vec<(usize, usize, WheelSlot, bool)> {
    // heads' gobos, and lasers' patterns
    let mut defs: Vec<usize> = e.show.patch.iter().filter(|f| e.show.def_of(f).body().moves() || e.show.def_of(f).body() == Body::Laser).map(|f| f.def).collect();
    defs.sort_unstable();
    defs.dedup();
    let mut out = Vec::new();
    for d in defs {
        let Some(def) = e.show.library.get(d) else { continue };
        let Some(w) = def.gobo_wheels.first() else { continue };
        let laser = def.body() == Body::Laser;
        for (i, s) in w.slots.iter().enumerate() {
            if !view3d::is_open(s) {
                out.push((d, i, s.clone(), laser));
            }
        }
    }
    out
}

/// A slot's picture as a data: URL (None: no picture, the beam is drawn round). Never a file path from the page: the
/// slot comes from the show, and the picture is made again from it.
fn gobo_url(slot: &WheelSlot) -> Option<String> {
    gobo_png(slot).map(|p| format!("data:image/png;base64,{}", base64(&p)))
}

/// A slot's picture as a grey PNG, made once and kept (None: no picture).
pub(crate) fn gobo_png(slot: &WheelSlot) -> Option<Arc<Vec<u8>>> {
    let key = serde_json::to_string(slot).ok()?;
    let cache = GOBO_CACHE.get_or_init(Default::default);
    if let Some(v) = cache.lock().unwrap().get(&key) {
        return v.clone();
    }
    let png = GOBO_PICTURES.get().and_then(|f| f(slot)).map(Arc::new);
    cache.lock().unwrap().insert(key, png.clone());
    png
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// This frame: the clocks, the music, the camera and every light's beam (in the scene's order).
fn frame(e: &Engine, lights: &[Light], gobos: &[(usize, usize, WheelSlot, bool)], d: &Director, t: f64) -> Value {
    let a = &e.autodj;
    let ls: Vec<Value> = lights
        .iter()
        .map(|l| {
            let yoke = if l.body == Body::MovingHead { view3d::yoke_axes(&l.mount, l.now.0).1 } else { [0.0; 3] };
            let gobo = l.gobo_slot.and_then(|s| gobos.iter().position(|g| g.0 == l.def && g.1 == s)).map_or(-1, |i| i as i64);
            let mut v = vec![json!(r(l.dir[0], 4)), json!(r(l.dir[1], 4)), json!(r(l.dir[2], 4)), json!(r(yoke[0], 3)), json!(r(yoke[1], 3)), json!(r(yoke[2], 3)), json!(hex(l.colour)), json!(r(l.bright, 3)), json!(gobo), json!(r(l.fog, 2))];
            if l.body == Body::Laser {
                // a laser: the colours its beams are now, and how its pattern sits and moves (`view3d::LaserMove`:
                // x, y, size, turn, roll x, roll y, each its amount and speed)
                v.push(json!(l.beams.iter().map(|c| hex(*c)).collect::<Vec<_>>()));
                let m = &l.laser;
                v.push(json!([m.x, m.y, m.size, m.turn, m.roll_x, m.roll_y].iter().flat_map(|x| [r(x.at, 3), r(x.speed, 3)]).collect::<Vec<_>>()));
            }
            Value::Array(v)
        })
        .collect();
    json!({"f": {
        "clock": e.clock(),
        "beats": a.beats,
        "rate": if a.playing() { a.bpm as f64 / 60.0 } else { 0.0 },
        "playing": a.playing(),
        "energy": r(if a.on { a.energy } else { 0.0 }, 3),
        "levels": mothdmx_core::bigscreen::levels(e).map(|x| r(x, 3)),
        "cam": {"shot": d.shot, "from": d.from, "age": t - d.since, "glide": d.glide, "cuts": d.cuts},
        "l": ls,
    }})
}

/// `wave` for the remote's timeline (dj.rs).
pub(crate) fn wave_json(e: &Engine, after: Option<f64>, order: &[u32]) -> Value {
    wave(e, after, order).0
}

/// The timeline's slices after `after` (all of them when None) with each light's colour, left to right, in one hex
/// string; and its marks.
fn wave(e: &Engine, after: Option<f64>, order: &[u32]) -> (Value, Option<f64>) {
    let w = &e.wave;
    let slices: Vec<Value> = w
        .slices
        .iter()
        .filter(|s| after.is_none_or(|a| s.at > a))
        .map(|s| {
            let c = &s.col;
            let lights: String = order.iter().map(|id| s.lights.iter().find(|l| l.id == *id).map_or_else(|| "000000".to_string(), |l| hex(l.colour))).collect();
            let heard = match c.heard {
                Heard::Music => 0,
                Heard::Talk => 1,
                Heard::Quiet => 2,
            };
            json!([s.at, r(c.peak, 3), r(c.rms, 4), r(c.low, 3), r(c.mid, 3), r(c.high, 3), c.beat.map_or(-1, |b| b as i64), c.drop as u8, heard, lights])
        })
        .collect();
    let marks: Vec<Value> = w
        .marks
        .iter()
        .map(|(at, m)| match m {
            Mark::Look { name, palette } => json!([at, "look", name, palette.iter().map(|c| hex(*c)).collect::<Vec<_>>()]),
            Mark::Song(name) => json!([at, "song", name, []]),
        })
        .collect();
    let last = w.slices.back().map(|s| s.at).or(after);
    (json!({"wave": {"reset": after.is_none(), "slices": slices, "marks": marks, "clock": e.clock()}}), last)
}

async fn send(socket: &mut WebSocket, v: &Value) -> bool {
    socket.send(Message::Text(v.to_string())).await.is_ok()
}

async fn ws_loop(mut socket: WebSocket, ctx: Ctx, _viewer: Viewer) {
    let started = Instant::now();
    let mut tick = tokio::time::interval(Duration::from_millis(33));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut director = Director::default();
    let (mut last_scene, mut last_gobos, mut last_board, mut last_marks, mut last_controls) = (String::new(), String::new(), String::new(), String::new(), String::new());
    // the controls again at once after a touch (else with the board); a strobe / fog this page holds down
    let mut touched = false;
    let (mut held_strobe, mut held_fog) = (false, false);
    let mut wave_at: Option<f64> = None;
    let mut wave_clock = f64::NEG_INFINITY;
    let mut n: u64 = 0;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let t = started.elapsed().as_secs_f64();
                // everything from the engine at once, then sent without holding it
                let (scene_v, table, frame_v, board, controls, wave_v) = {
                    let e = ctx.engine.lock().unwrap();
                    let lights = view3d::lights(&e);
                    director.follow(&e, t);
                    let scene_v = scene(&e, &lights);
                    let table = gobo_table(&e);
                    let frame_v = frame(&e, &lights, &table, &director, t);
                    let board = (n % 4 == 0).then(|| Board::of(&e));
                    let controls = (n % 4 == 0 || touched).then(|| Controls::of(&e));
                    touched = false;
                    // the clock went back: a new location or the engine restarted, start the timeline again
                    if e.clock() < wave_clock {
                        wave_at = None;
                    }
                    wave_clock = e.clock();
                    let wave_v = (n % 2 == 0).then(|| {
                        let order = mothdmx_core::room::left_to_right(&e.show);
                        let (v, last) = wave(&e, wave_at, &order);
                        wave_at = last;
                        v
                    });
                    (scene_v, table, frame_v, board, controls, wave_v)
                };
                n += 1;
                let s = scene_v.to_string();
                if s != last_scene {
                    if socket.send(Message::Text(json!({"scene": scene_v}).to_string())).await.is_err() {
                        break;
                    }
                    last_scene = s;
                    // a new scene: the timeline's light rows may be in another order
                    wave_at = None;
                }
                let key = serde_json::to_string(&table.iter().map(|g| (g.0, g.1, &g.2)).collect::<Vec<_>>()).unwrap_or_default();
                if key != last_gobos {
                    // made outside the engine lock (pictures are read and decoded once, then cached)
                    let list: Vec<Value> = tokio::task::spawn_blocking(move || table.iter().map(|g| json!({"def": g.0, "slot": g.1, "png": gobo_url(&g.2), "laser": g.3})).collect())
                        .await
                        .unwrap_or_default();
                    if !send(&mut socket, &json!({"gobos": list})).await {
                        break;
                    }
                    last_gobos = key;
                }
                if !send(&mut socket, &frame_v).await {
                    break;
                }
                if let Some(b) = board {
                    let s = serde_json::to_string(&b).unwrap_or_default();
                    if s != last_board {
                        if socket.send(Message::Text(format!("{{\"board\":{s}}}"))).await.is_err() {
                            break;
                        }
                        last_board = s;
                    }
                }
                if let Some(c) = controls {
                    let s = serde_json::to_string(&c).unwrap_or_default();
                    if s != last_controls {
                        if socket.send(Message::Text(format!("{{\"controls\":{s}}}"))).await.is_err() {
                            break;
                        }
                        last_controls = s;
                    }
                }
                if let Some(mut w) = wave_v {
                    // the marks only when they changed
                    let marks = w["wave"]["marks"].to_string();
                    let reset = w["wave"]["reset"] == json!(true);
                    if marks == last_marks && !reset {
                        w["wave"].as_object_mut().map(|o| o.remove("marks"));
                    }
                    last_marks = marks;
                    let empty = w["wave"]["slices"].as_array().is_some_and(|a| a.is_empty());
                    if (!empty || reset || w["wave"].get("marks").is_some()) && !send(&mut socket, &w).await {
                        break;
                    }
                }
            }
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(text))) => {
                    let Ok(m) = serde_json::from_str::<Value>(&text) else { continue };
                    if m.get("ctl").is_some() {
                        let Ok(a) = serde_json::from_value::<Act>(m) else { continue };
                        match a {
                            Act::Hold { on } => held_strobe = on,
                            Act::Fog { on } => held_fog = on,
                            Act::Release => held_strobe = false,
                            _ => {}
                        }
                        big::act(&mut ctx.engine.lock().unwrap(), a);
                        touched = true;
                    } else if let Some(by) = m.get("shot").and_then(|v| v.as_i64()) {
                        director.step(started.elapsed().as_secs_f64(), by.signum() as i32);
                    } else if m.get("start") == Some(&json!(true)) {
                        // only when it is off: the page never stops or changes the show
                        let off = !ctx.engine.lock().unwrap().autodj.on;
                        if off {
                            let reply = super::apply(&ctx, "autodj/start", &json!({})).unwrap_or_else(|e| json!({"error": e}));
                            if !send(&mut socket, &json!({"started": reply})).await {
                                break;
                            }
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                _ => {}
            }
        }
    }
    // gone with a finger still on the strobe or the fog (the page closed, the network went): let go
    if held_strobe || held_fog {
        let mut e = ctx.engine.lock().unwrap();
        if held_strobe {
            e.super_override.strobe_held = false;
        }
        if held_fog {
            e.fog = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_like_everyone_else() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    /// What the page gets: the room and lights once, then frames with a beam per light, the board and the timeline.
    #[test]
    fn the_page_gets_the_room_the_lights_and_the_music() {
        use mothdmx_core::fixture::FixtureDef;
        use mothdmx_core::show::Show;
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_rgb());
        show.patch_fixtures(d, 3, 0, Some(1));
        show.stage.props.push(mothdmx_core::props::presets()[0].2.clone());
        let mut e = Engine::new(show);
        e.start_autodj();
        e.tick(0.05);
        let lights = view3d::lights(&e);
        let s = scene(&e, &lights);
        assert_eq!(s["lights"].as_array().unwrap().len(), 3);
        assert_eq!(s["lights"][0]["body"], "par");
        // the model the page draws, sent once for the three lights
        let model = s["lights"][0]["model"].as_str().unwrap();
        let parts = s["models"][model].as_array().unwrap();
        assert!(parts.iter().any(|p| p["mat"] == "lens" && p["decal"] == true));
        assert!(parts.iter().all(|p| p["pos"].as_str().unwrap().len() % 4 == 0 && p["part"].as_u64().unwrap() <= 2));
        assert_eq!(s["materials"]["body"]["glow"], false);
        assert!(s["room"]["surfaces"].as_array().unwrap().len() >= 6);
        assert_eq!(s["room"]["solids"][0].as_array().unwrap().len(), 6, "the room's box");
        // a table: its top and four legs to land beams on, and its mesh (one colour: one group)
        assert_eq!(s["props"][0]["parts"].as_array().unwrap().len(), 5);
        let mesh = s["props"][0]["mesh"].as_array().unwrap();
        assert_eq!(mesh.len(), 1);
        let n = |k: &str| mesh[0][k].as_str().unwrap().len() / 4 * 3;
        // 3 × i16 and 3 × i8 per corner, 3 × u32 per triangle (base64 keeps 3 bytes in 4 characters)
        assert!(n("pos").abs_diff(2 * n("nor")) < 3 && n("idx") > 0);
        assert_eq!(s["shots"].as_array().unwrap().len(), SHOTS.len());
        assert_eq!(s["order"].as_array().unwrap().len(), 3);
        let mut dir = Director::default();
        dir.follow(&e, 1.0);
        let f = frame(&e, &lights, &gobo_table(&e), &dir, 1.0);
        let l = &f["f"]["l"][0];
        assert_eq!(l.as_array().unwrap().len(), 10);
        assert_eq!(l[8], -1, "no gobo");
        assert_eq!(f["f"]["cam"]["shot"], 0);
        let (w, last) = wave(&e, None, &[]);
        assert_eq!(w["wave"]["reset"], true);
        assert!(last.is_none());
        let b = serde_json::to_value(Board::of(&e)).unwrap();
        assert_eq!(b["on"], true);
        assert!(b["tempo"]["bpm"].is_string());
    }

    /// Every picture the touch controls name is served.
    #[test]
    fn the_controls_pictures_are_there() {
        for p in big::PICTURES {
            assert!(super::super::BIG_ART.iter().any(|(n, png)| *n == p && png.starts_with(b"\x89PNG")), "{p}");
        }
    }

    #[test]
    fn only_so_many_watch_at_once() {
        let all: Vec<Viewer> = std::iter::from_fn(Viewer::join).take(MAX_VIEWERS + 2).collect();
        assert!(all.len() <= MAX_VIEWERS);
        let n = all.len();
        drop(all);
        assert!(Viewer::join().is_some(), "{n} let go");
    }
}
