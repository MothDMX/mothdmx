//! Built-in web server: a REST + WebSocket API over the MothDMX engine and a
//! responsive web UI (served from files embedded in the binary, works offline).
//!
//! The API speaks FreeStyler-style function codes: `POST /api/command` runs the
//! same function codes as TCP port 3332 / SendMessage, and `GET /api/fsbc/{n}`
//! answers the same caption/status requests as `FSBC`. On top of that there are
//! direct, documented endpoints for every feature (see `GET /api`).

// the endpoint list in `api_index` is one big json! literal
#![recursion_limit = "1024"]

mod bigscreen;
mod dj;
mod edit;
mod host;
mod look;
mod maker;
mod room;
mod state;
mod update;

pub use bigscreen::{set_gobo_pictures, GoboPictures};
pub use host::{set_host, Host, IfUnsaved, LocationNow, Switch, UNSAVED};

/// A fixture's picture from the fixture library (its `image` file name) as a small PNG, or None.
pub type FixturePictures = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;
static FIXTURE_PICTURES: OnceLock<FixturePictures> = OnceLock::new();
/// The built-in pictures (quick picks, kinds of lights, party themes...) by file name, from the desktop app's art.
static ART: OnceLock<HashMap<&'static str, &'static [u8]>> = OnceLock::new();

/// Where the light cards' pictures come from (the app sets it once at start).
pub fn set_fixture_pictures(f: FixturePictures) {
    let _ = FIXTURE_PICTURES.set(f);
}

/// The built-in pictures the remote shows (served as /art/<name>.png).
pub fn set_art(list: Vec<(&'static str, &'static [u8])>) {
    let _ = ART.set(list.into_iter().collect());
}

/// A fixture picture made once and kept (the library doesn't change while MothDMX runs).
fn fixture_picture(file: &str) -> Option<Arc<Vec<u8>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<Vec<u8>>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(v) = cache.lock().unwrap().get(file) {
        return v.clone();
    }
    let made = FIXTURE_PICTURES.get().and_then(|f| f(file)).map(Arc::new);
    cache.lock().unwrap().insert(file.to_string(), made.clone());
    made
}

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::ChannelRole;
use mothdmx_core::output::DmxOutput;
use mothdmx_core::sound::SoundService;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const INDEX: &str = include_str!("../static/index.html");
const APP_JS: &str = include_str!("../static/app.js");
const APP_CSS: &str = include_str!("../static/app.css");
// the remote's other screens: scenes and shows, the Lights screen and buttons, setting up
const SCENES_JS: &str = include_str!("../static/scenes.js");
const LOOK_JS: &str = include_str!("../static/look.js");
const SETUP_JS: &str = include_str!("../static/setup.js");
const DJ_JS: &str = include_str!("../static/dj.js");
// the Auto DJ on a big screen (see bigscreen.rs)
const BIG_HTML: &str = include_str!("../static/bigscreen.html");
const BIG_JS: &str = include_str!("../static/bigscreen.js");
const BIG_CSS: &str = include_str!("../static/bigscreen.css");
const ICON: &[u8] = include_bytes!("../static/icon.png");
/// The pictures of the big screen's touch controls (`mothdmx_core::bigscreen::PICTURES`): MothDMX's own, from the
/// desktop app's artwork.
const BIG_ART: [(&str, &[u8]); 9] = [
    ("ribbon-blackout", include_bytes!("../../mothdmx/assets/art/ribbon-blackout.png")),
    ("quick-strobe", include_bytes!("../../mothdmx/assets/art/quick-strobe.png")),
    ("icon-colour", include_bytes!("../../mothdmx/assets/art/icon-colour.png")),
    ("quick-full", include_bytes!("../../mothdmx/assets/art/quick-full.png")),
    ("quick-off", include_bytes!("../../mothdmx/assets/art/quick-off.png")),
    ("icon-effects", include_bytes!("../../mothdmx/assets/art/icon-effects.png")),
    ("icon-move", include_bytes!("../../mothdmx/assets/art/icon-move.png")),
    ("quick-fog", include_bytes!("../../mothdmx/assets/art/quick-fog.png")),
    ("dj-drop", include_bytes!("../../mothdmx/assets/art/dj-drop.png")),
];
/// three.js, built into one file with only what the big screen uses (static/vendor/README.md), and gzipped by build.rs.
/// Served under a name with what is in it (build.rs `THREE_HASH`), since browsers keep it for a year; the page and its
/// script ask for `THREE_SRC` and get this name put in when they are served (`big_html`, `big_js`).
const THREE_PATH: &str = concat!("/vendor/three-0.186.1-", env!("THREE_HASH"), ".min.js");
const THREE_SRC: &str = "/vendor/three-0.186.1.min.js";
const THREE_JS: &str = include_str!("../static/vendor/three-0.186.1.min.js");
const THREE_GZ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/three.min.js.gz"));

#[derive(Clone)]
pub struct Ctx {
    engine: Arc<Mutex<Engine>>,
    sound: Arc<SoundService>,
    output: Arc<Mutex<Box<dyn DmxOutput>>>,
    pin: Arc<String>,
}

/// Start the web server on a background thread. Fails immediately if the port is taken.
pub fn spawn(
    port: u16,
    pin: String,
    engine: Arc<Mutex<Engine>>,
    sound: Arc<SoundService>,
    output: Arc<Mutex<Box<dyn DmxOutput>>>,
) -> anyhow::Result<()> {
    let listener = std::net::TcpListener::bind(("0.0.0.0", port))?;
    listener.set_nonblocking(true)?;
    let ctx = Ctx { engine, sound, output, pin: Arc::new(pin) };
    // movement patterns started from the remote go round here, with or without the desktop window
    let moving = ctx.engine.clone();
    std::thread::Builder::new().name("web-moves".into()).spawn(move || loop {
        std::thread::sleep(Duration::from_millis(25));
        look::tick_moves(&moving);
    })?;
    std::thread::Builder::new().name("web".into()).spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("tokio runtime");
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener).expect("listener");
            // (the client's address: wrong PINs are counted per address)
            let _ = axum::serve(listener, router(ctx).into_make_service_with_connect_info::<SocketAddr>()).await;
        });
    })?;
    Ok(())
}

/// URLs people can type into a phone: http://<lan-ip>:<port>.
pub fn local_urls(port: u16) -> Vec<String> {
    let mut v = Vec::new();
    // the address the OS would use to reach the LAN (no packet is sent)
    if let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if s.connect("192.168.255.255:9").is_ok() || s.connect("10.255.255.255:9").is_ok() {
            if let Ok(a) = s.local_addr() {
                if !a.ip().is_unspecified() {
                    v.push(format!("http://{}:{port}", a.ip()));
                }
            }
        }
    }
    v.push(format!("http://localhost:{port}"));
    v
}

pub fn router(ctx: Ctx) -> Router {
    Router::new()
        .route("/", get(|| async { Html(INDEX) }))
        .route("/app.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], APP_JS) }))
        .route("/app.css", get(|| async { ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], APP_CSS) }))
        .route("/scenes.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], SCENES_JS) }))
        .route("/look.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], LOOK_JS) }))
        .route("/setup.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], SETUP_JS) }))
        .route("/dj.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], DJ_JS) }))
        .route("/bigscreen", get(big_page))
        .route("/bigscreen.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], big_js()) }))
        .route("/bigscreen.css", get(|| async { ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], BIG_CSS) }))
        .route("/icon.png", get(|| async { ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "public, max-age=86400")], ICON) }))
        .route(THREE_PATH, get(three))
        .route("/art/:name", get(art))
        .route("/api", get(api_index))
        .route("/api/ws", get(ws_handler))
        .route("/api/bigscreen/ws", get(bigscreen::ws_handler))
        .route("/api/*rest", get(api_get).post(api_post))
        // a shared setup can be big (pictures and all)
        .layer(axum::extract::DefaultBodyLimit::max(mothdmx_core::share::MAX_BYTES + (1 << 20)))
        .layer(middleware::from_fn_with_state(ctx.clone(), guard))
        .with_state(ctx)
}

/// Wrong PINs per address in the last minute: after `MAX_TRIES` that address waits (a 4-digit PIN can't be guessed by
/// trying them all).
const MAX_TRIES: u32 = 10;
const TRY_WINDOW: Duration = Duration::from_secs(60);
static TRIES: OnceLock<Mutex<HashMap<IpAddr, (u32, Instant)>>> = OnceLock::new();

/// Wrong PINs from `ip` lately (and one more when `failed`); true when it has to wait.
fn locked_out(ip: IpAddr, failed: bool) -> bool {
    let mut m = TRIES.get_or_init(Default::default).lock().unwrap();
    let now = Instant::now();
    m.retain(|_, (_, since)| now.duration_since(*since) < TRY_WINDOW);
    let e = m.entry(ip).or_insert((0, now));
    if failed {
        e.0 += 1;
    }
    e.0 >= MAX_TRIES
}

/// The same bytes, taking as long whatever they are (a PIN can't be found a digit at a time from the timing).
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The PIN sent with a request: the X-PIN header, or ?pin= (a WebSocket can't send headers).
fn sent_pin(req: &Request) -> Option<String> {
    if let Some(h) = req.headers().get("x-pin").and_then(|v| v.to_str().ok()) {
        return Some(h.to_string());
    }
    req.uri().query()?.split('&').find_map(|kv| kv.strip_prefix("pin=")).map(|v| percent_decode(v))
}

/// %XX and + in a query value.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
                continue;
            }
            (b'+', _) => out.push(b' '),
            (c, _) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// PIN check for /api and CORS headers so other apps on the LAN can use the API.
async fn guard(State(ctx): State<Ctx>, req: Request, next: Next) -> Response {
    let is_api = req.uri().path().starts_with("/api");
    if req.method() == Method::OPTIONS {
        let mut r = StatusCode::NO_CONTENT.into_response();
        cors(&mut r);
        return r;
    }
    if is_api && !ctx.pin.is_empty() {
        let ip = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
        if ip.is_some_and(|ip| locked_out(ip, false)) {
            let mut r = (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error": "Too many wrong PINs: wait a minute and try again", "pin_required": true}))).into_response();
            cors(&mut r);
            return r;
        }
        if !sent_pin(&req).is_some_and(|p| same(&p, &ctx.pin)) {
            if let Some(ip) = ip {
                locked_out(ip, true);
            }
            let mut r = (StatusCode::UNAUTHORIZED, Json(json!({"error": "PIN required", "pin_required": true}))).into_response();
            cors(&mut r);
            return r;
        }
    }
    let mut r = next.run(req).await;
    if is_api {
        cors(&mut r);
        // (a light's picture says how long it keeps)
        if !r.headers().contains_key(header::CACHE_CONTROL) {
            r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        }
    }
    // pages and scripts are checked again every time, so a new MothDMX's pages always reach the browser
    if !r.headers().contains_key(header::CACHE_CONTROL) {
        r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    }
    // a page or a script is only ever what it says it is
    r.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    r.headers_mut().insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    r
}

/// The big screen's page, with a Content-Security-Policy: only its own scripts and styles, pictures from itself or
/// made on the page, and connections back to this server (the WebSocket too, named by the address it was opened at).
async fn big_page(req: Request) -> Response {
    let host = req.headers().get(header::HOST).and_then(|h| h.to_str().ok()).filter(|h| h.bytes().all(|c| c.is_ascii_alphanumeric() || b".:-[]".contains(&c))).unwrap_or("");
    let ws = if host.is_empty() { String::new() } else { format!(" ws://{host} wss://{host}") };
    let csp = format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; connect-src 'self'{ws}; base-uri 'none'; form-action 'none'; object-src 'none'"
    );
    let mut r = Html(big_html()).into_response();
    if let Ok(v) = HeaderValue::from_str(&csp) {
        r.headers_mut().insert(header::CONTENT_SECURITY_POLICY, v);
    }
    r
}

/// The big screen's page and script, asking for three.js by the name it is served under now.
fn big_html() -> &'static str {
    static S: OnceLock<String> = OnceLock::new();
    S.get_or_init(|| BIG_HTML.replace(THREE_SRC, THREE_PATH))
}
fn big_js() -> &'static str {
    static S: OnceLock<String> = OnceLock::new();
    S.get_or_init(|| BIG_JS.replace(THREE_SRC, THREE_PATH))
}

/// three.js for the big screen: gzipped when the browser takes it (nearly all do), kept for a year (a new version
/// has a new name).
async fn three(req: Request) -> Response {
    let gz = req.headers().get(header::ACCEPT_ENCODING).and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains("gzip"));
    let mut r = if gz { ([(header::CONTENT_ENCODING, "gzip")], THREE_GZ).into_response() } else { THREE_JS.into_response() };
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/javascript; charset=utf-8"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    h.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    r
}

/// A built-in picture by name: /art/quick-full.png. All of the app's pictures when it gave them (`set_art`), else the
/// big screen's touch controls' own (`BIG_ART`).
async fn art(Path(name): Path<String>) -> Response {
    let key = name.strip_suffix(".png").unwrap_or(&name);
    let found = ART.get().and_then(|a| a.get(key).copied()).or_else(|| BIG_ART.iter().find(|(n, _)| *n == key).map(|(_, b)| *b));
    match found {
        Some(b) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "public, max-age=86400")], b).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn cors(r: &mut Response) {
    let h = r.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("content-type, x-pin"));
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, OPTIONS"));
}

/// The sound check: how each source the Auto DJ listens to is doing, what that means and what to try; `test` also
/// listens to every source for a few seconds first; `text` answers with the report in words.
fn sound_check(ctx: &Ctx, test: bool, text: bool) -> Response {
    use mothdmx_core::soundcheck::{self as sc, SourceCheck};
    let remote = sc::remote_session();
    let listening = ctx.sound.check();
    let tested = if test { mothdmx_core::sound::test_all(3.0) } else { Vec::new() };
    let devices = mothdmx_core::sound::input_devices();
    let error = ctx.sound.last_error.lock().unwrap().clone();
    if text {
        let r = sc::report(&listening, &tested, &devices, error.as_deref(), remote);
        return ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], r).into_response();
    }
    let with = |l: &[SourceCheck]| l.iter().map(|c| json!({"source": c, "verdict": sc::verdict(c, remote)})).collect::<Vec<_>>();
    Json(json!({
        "remote_desktop": remote,
        "listening": with(&listening),
        "tested": with(&tested),
        "microphones": devices.iter().filter(|d| !d.is_empty()).collect::<Vec<_>>(),
        "default_microphone": mothdmx_core::sound::default_input(),
        "error": error,
    }))
    .into_response()
}

fn build_state(ctx: &Ctx) -> Value {
    let (name, st) = {
        let o = ctx.output.lock().unwrap();
        (o.name(), o.status())
    };
    let dev = ctx.sound.device_name();
    let err = ctx.sound.last_error.lock().unwrap().clone();
    // (before the engine is locked: headless MothDMX looks at the show to see what is unsaved)
    let location = host::state();
    let mut e = ctx.engine.lock().unwrap();
    let dj = dj::state(&mut e);
    let mut v = state::snapshot(&e, &name, &st, dev, err);
    if let (Some(a), Value::Object(more)) = (v.get_mut("autodj").and_then(|a| a.as_object_mut()), dj) {
        a.extend(more);
    }
    if let (Some(o), Value::Object(more)) = (v.as_object_mut(), edit::state(&e)) {
        o.extend(more);
        o.insert("moves".into(), look::moves_state(&e));
        o.insert("location".into(), location);
        o.insert("update".into(), update::state());
        o.insert("fog_info".into(), look::fog_state(&e));
    }
    if let (Some(sel), Value::Object(more)) = (v.get_mut("selection").and_then(|s| s.as_object_mut()), look::selection(&e)) {
        sel.extend(more);
    }
    v
}

fn err(msg: impl Into<String>) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({"error": msg.into()}))).into_response()
}

// ------------------------------------------------------------------ GET

async fn api_index() -> Json<Value> {
    Json(json!({
        "name": "MothDMX API",
        "about": "REST + WebSocket API. All POST bodies are JSON (optional where marked). Set header X-PIN (or ?pin=) when a PIN is configured.",
        "get": {
            "/api/state": "full live state (same as the WebSocket messages)",
            "/api/dmx/{universe}": "512 output values of a universe (1-based)",
            "/api/codes": "Function code table (FreeStyler-style)",
            "/api/fsbc/{request}": "FSBC caption/status request, e.g. 1 = cue captions, 14 = blackout/freeze/favorite",
            "/api/show": "the whole show as JSON",
            "/api/scenes/{i}": "a scene's steps (times, colours, effects) and what uses it",
            "/api/shows/{i}": "a show's whole timeline, with the scenes it can use",
            "/api/locations": "the location open now and the saved ones",
            "/api/update": "this version, the newest on GitHub and what changed, what Update is doing (never the access token)",
            "/api/share": "?name=&note=&looks=1&autodj=1&songs=0&gobos=1 – this location as a .mothsetup file to share (nothing private goes in)",
            "/api/sound": "?test=1&text=1 – the sound check: is sound arriving from what the Auto DJ listens to, how loud, what to try; test = listen to every source for 3 s first; text = as a report in words",
            "/api/autodj/wave": "?after=<clock> – the Auto DJ's timeline: the last minute of sound, beats, drops, each light's colour, its looks and songs",
            "/api/library/{i} | /api/roles": "a library fixture's channels / what a channel can do (for making a fixture)",
            "/api/room": "the room from above: its size, things in it, each light's place and where its beam lands",
            "/api/library": "the fixture library to add lights from",
            "/api/outputs": "the DMX interface in use and the serial ports",
            "/api/picture/{fixture id}": "a light's picture (PNG)",
            "/api/ws": "WebSocket: pushes state ~10x/s; send {\"subscribe\":\"dmx\",\"universe\":1} for output values, or {\"post\":\"cue/0/toggle\",\"body\":{}} to act",
            "/api/bigscreen/ws": "WebSocket for the big screen page (/bigscreen): the room and lights, ~30 frames/s of beams, the Auto DJ's cards and timeline, its touch controls; send {\"shot\":1|-1} to change the view, {\"start\":true} to start the Auto DJ when it is off, {\"ctl\":\"blackout\"|\"strobe\"|\"all_on\"|\"fade\"|\"next\"|\"release\"|\"tap\"|\"music\"}, {\"ctl\":\"hold\"|\"fog\",\"on\":bool}, {\"ctl\":\"colour\",\"rgb\":[r,g,b]|null}, {\"ctl\":\"colours\"|\"lights\"|\"dance\",\"fx\":name}, {\"ctl\":\"speed\",\"bpm\":n}",
        },
        "post": {
            "/api/command": "{code, arg?=255} or {fsoc:\"FSOC002255...\"} – function codes (same as TCP 3332 / SendMessage)",
            "/api/blackout | /api/freeze | /api/favorite": "{on?} – toggle when 'on' is omitted",
            "/api/fog": "{on}",
            "/api/master": "{value 0-255}",
            "/api/master/fade": "{to 0-255, seconds}",
            "/api/speed": "{value 0-255, 128 = 100 %}",
            "/api/tap | /api/go | /api/release | /api/stop-all | /api/locate | /api/release/selected": "no body",
            "/api/cue/{slot}/{start|stop|toggle}": "slot 0-19",
            "/api/cue/{slot}/speed": "{value}",
            "/api/cue/{slot}/options": "{flags} 1 release all, 2 loop, 4 reverse, 8 random, 16 restore, 32 sound, 64 tap, 128 no fades",
            "/api/cue/{slot}/sequence": "{sequence: index | null}",
            "/api/cue/{slot}/goto": "{step} (0-based) or {move: 1 | -1} – go to a step of the scene the slot plays",
            "/api/fog/level": "{role: Fog | Fan, value} – every fog machine's fog amount / fan",
            "/api/moves/pattern": "{name, points: [[x, y], ...], closed?, smooth?} – a movement pattern you drew (any scale, y down); /api/moves/pattern/{n}/delete",
            "/api/cue/name": "{name}",
            "/api/buttons/{i}/{down|up|press}": "override buttons (flash buttons: down then up)",
            "/api/cuelists/{i}/{toggle|store|load|clear}": "cuelist buttons",
            "/api/submasters/{i}/{run|stop|toggle|go|back|clear}": "submasters 0-19",
            "/api/submasters/{i}/level": "{value}",
            "/api/submasters/{i}/select": "{pos}",
            "/api/submasters/{i}/add": "{sequence: index}",
            "/api/submasters/grand": "{value}",
            "/api/submasters/run-all": "start all submasters with a list",
            "/api/select": "{ids:[..], mode: set|add|toggle|remove} or {mode: all|none|invert|odd|even|next|prev}",
            "/api/groups/{i}/{select|blackout}": "",
            "/api/programmer/channel": "{channel, value} on the selected fixtures of the first selected type",
            "/api/programmer/role": "{role: Intensity|Pan|Tilt|Red|..., value}",
            "/api/programmer/color": "{hex:\"#ff8800\"} or {r,g,b}",
            "/api/programmer/pantilt": "{pan, tilt}",
            "/api/programmer/wheel": "{kind: gobo|color, wheel, value}",
            "/api/programmer/macro": "{i}",
            "/api/fixtures/{id}": "{ignore_master?, ignore_blackout?, invert_pan?, invert_tilt?, swap_pan_tilt?, disabled?, no_playback?, label?, autodj_role?: Ceiling|Table|Wall|Out|null}",
            "/api/patch/add": "{lib: library index (GET /api/library), count?, universe? (1-based), address?, group?} – add lights",
            "/api/patch/{id}/address": "{universe?, address?}",
            "/api/patch/{id}/{remove|copy}": "take a light out / add another one like it",
            "/api/settings": "{universes?, autosave_on_exit?} – kept in the location",
            "/api/output": "{interface: {kind: OpenDmx, device: \"\"} | {kind: EnttecPro, port: \"COM3\"} | {kind: ArtNet, target: \"2.255.255.255\", net, subnet, universe} | {kind: Sacn, universe, unicast: null, priority: 100} | {kind: Virtual}} – the DMX interface (kept in the location)",
            "/api/location/save": "{name?} – save (under a new name: Save as)",
            "/api/update/check | /api/update/now": "look for a new version / fetch it and start again on the same location ({unsaved: save|discard} when the answer was {unsaved: true})",
            "/api/update/settings": "{check_at_start} – look by itself when MothDMX starts (the repository and token are set on the computer only)",
            "/api/share/peek | /api/share/open": "the .mothsetup file's bytes as the body: what it holds / open it as a new location (?unsaved=save|discard)",
            "/api/favorite/save | /api/startup/save": "what the lights show now becomes the Favorite look / what you set becomes what they show when nothing plays",
            "/api/programmer/copy | /api/programmer/paste": "copy the first picked light's channel values / paste them onto the picked lights of the same kind",
            "/api/autodj/keep": "{at, how: moment|bar, name?, button?} – keep a moment of the timeline as a scene (or on the first free button)",
            "/api/autodj/room/design | /api/autodj/live/design": "the AI designs looks for the lights in this room / fresh looks for what plays now",
            "/api/autodj/theme/keep | /api/autodj/theme/forget": "{name?} keep the theme playing as one of yours / {name} forget one of yours",
            "/api/maker/test": "{universe?, address, values: [..]} – a fixture being made: each channel straight out at that address, over everything; /api/maker/test/stop",
            "/api/maker/save": "{brand?, model, channels: [{name?, role, default?}], replace?} – save it with your own fixtures (then add it from the library)",
            "/api/room/place": "{id, x, y} – move a light (metres from the middle of the floor; y towards the front)",
            "/api/room/{hang|turn|front|swap|release}": "{ids?} (the picked lights when omitted); hang {on}; turn {deg}; front: the way the heads point now is the front of the room; release: let go of where they were aimed",
            "/api/room/nudge": "{ids?, pan?, tilt?} – turn the picked heads by degrees of their own pan / tilt (to point one at the front wall by eye)",
            "/api/room/lining": "{id | null} – the head being lined up: its keep-out areas don't hold it back (10 minutes at most)",
            "/api/room/mark": "{ids?} – where the (first) picked head is sent now: {pan, tilt} 0..1",
            "/api/room/calibrate": "{id, front: [pan, tilt], back?: [pan, tilt], right?: [pan, tilt]} – where it pointed level at the front wall, at the back wall (pan only), at the right wall: sets its front, left / right and (with back) how far its kind turns / tilts",
            "/api/room/wall": "{ids?, wall: back|left|right|front, on} – up against that wall (never shines at it)",
            "/api/room/aim": "{x, y, z?, ids?} – point the lights at that spot (the floor when z is omitted)",
            "/api/room/size": "{width?, depth?, height?} metres",
            "/api/room/prop/add": "{preset} – a thing in the room (GET /api/room lists the presets)",
            "/api/room/prop/{i}": "{x?, y?, turn?, size?: [w, d, h], z?, name?, colour?}; .../copy, .../remove",
            "/api/location/{open|new}": "{name} for open; {demo:true} for the demo rig; {unsaved: save|discard} – without it, unsaved changes answer {unsaved:true}",
            "/api/autodj/{start|stop|toggle}": "the Auto DJ (sound to light): listens to the music and plays a light show to it",
            "/api/autodj/pause": "{on?} – the lights follow the show underneath while paused (toggles when omitted)",
            "/api/autodj/next": "a new look and colours now",
            "/api/autodj/shape/forget": "forget the shape learned for the song playing (it learns it again while it plays)",
            "/api/autodj/recognise": "listen for the song's name now (needs {recognise:true} in the settings: sends ~12 s of sound to AudD / OpenAI)",
            "/api/autodj/vote": "{love: true|false} – Love it / Not this one on the look playing: it learns the taste (saved with the location)",
            "/api/autodj/taste/forget": "forget what it learned of the taste",
            "/api/autodj/memory/play": "{at} – play the look loved at that moment (seconds) of the song playing now",
            "/api/autodj/memory/forget": "{at?} – forget a loved look of the song playing now (no at: all of the song's)",
            "/api/autodj/look": "{name} – play one of the looks the AI designed for this song now",
            "/api/autodj/theme": "{id: \"halloween\" | \"mine:<name>\" | null} (or {name}) – play a party theme (`autodj.themes.list`): only its colours, gobos and looks; null: no theme",
            "/api/autodj/theme/make": "{text} – the AI makes a party theme from a few words about the party (needs AI set up; it plays when it comes, `autodj.themes.said`)",
            "/api/autodj/kept": "{scene} – play a kept moment (a scene kept from the timeline, `autodj.kept`) for the next phrase, then the Auto DJ carries on",
            "/api/autodj/tap": "tap to the beat (three taps set the tempo for music it can't hear)",
            "/api/autodj/tempo": "{mul: 0.5|1|2} – half or double the tempo it hears",
            "/api/autodj/song": "{text: \"Song - Artist\"} – what plays when it isn't on this computer (\"\" clears it)",
            "/api/autodj/listen": "{source: auto|computer|mic, device?} – what it listens to",
            "/api/autodj/role": "{id, role: Ceiling|Table|Wall|Out|null} – what a light does (null: worked out from the light)",
            "/api/autodj": "partial Auto DJ settings, e.g. {style:\"Club\", wild:200, strobe:\"Never\", when_quiet:\"Off\", when_talk:\"Calm\", use_ai:true}, {music:\"DrumAndBass\"} (the show keeps to that music's tempo: autodj.musics), {music_bpm:174} (exactly that tempo; null: follow the beat)",
            "/api/super": "partial super override settings (every light at once, above everything), e.g. {strobe:true, strobe_hz:8}, {level:255}, {light_fx:\"Chase\"}, {dance:\"Circle\"}, {gobo:2}, {gobo_fx:\"Change\"|\"Mixed\"}, {gobo_move:\"Shake\"|\"Spin\"}, {prism:\"In\"|\"Turning\"|\"InAndOut\"}, {beam:\"Tight\"|\"Wide\"|\"Breathe\"}, {skip:[ids]}",
            "/api/gobo/{fixture type}/{slot}": "a gobo's picture (grey PNG, light where the beam goes through)",
            "/api/super/colour": "{rgb:[r,g,b] | null} or {hex} – one colour on every light (null = their own)",
            "/api/super/colours": "{fx: \"Rainbow\"|\"RainbowWave\"|\"Swap\"|\"Chase\"|\"Random\"|null} – colours that move",
            "/api/super/bpm": "{value 20-300} – speed of the patterns, keeping the beat",
            "/api/super/fade": "{out?} – fade every light out / back in (toggles when omitted)",
            "/api/super/hold": "{on} – strobe while held",
            "/api/super/stop": "{part: Level|Fade|Strobe|Colour|ColourFx|LightFx|Dance}",
            "/api/super/tap | /api/super/release": "tap the beat; let go of every super override and the blackout",
            "/api/stop-everything": "stop every show, scene, override button, live effect and movement",
            "/api/scenes/new": "{name?} – the look set on the lights now (and the live effects) as a new one-step scene",
            "/api/scenes/{i}/{toggle|play|stop}": "tap a scene on and off ({solo:true} stops the others first)",
            "/api/scenes/{i}/{rename|duplicate|delete|touch}": "{name} for rename; touch: on / off touch mode's \"My set\"",
            "/api/scenes/{i}/repeat": "{repeat: \"Forever\"|\"Once\"|{\"Times\":n}|{\"For\":ms}, then: scene | null}",
            "/api/scenes/{i}/cue": "{slot?} – put the scene in a cue slot (the first empty one when omitted)",
            "/api/scenes/{i}/steps/add": "{at?} – the look on the lights now as a new step",
            "/api/scenes/{i}/steps/{k}": "{scene_ms?, fade_ms?}; .../record (the look now), .../show (put the step on the lights), .../delete, .../move {to}",
            "/api/shows/new | /api/shows/layer | /api/shows/stop-all": "{name?}; {on}: shows play on top of each other instead of taking each other's lights",
            "/api/shows/{i}/{play|toggle|pause|stop}": "{from?} seconds for play",
            "/api/shows/{i}/seek": "{pos} seconds",
            "/api/shows/{i}/{rename|duplicate|delete}": "{name} for rename",
            "/api/shows/{i}/repeat": "{repeat, then: show | null}",
            "/api/shows/{i}/timeline": "{timeline} – the whole timeline (tracks of clips) as GET /api/shows/{i} gives it",
            "/api/fx": "{kind: Flash|Fade|Rainbow|Pan|Tilt|Circle, style?: Together|Chase|Bounce|CanCan|Middle|Random, bpm?, length?, amount?, reverse?} – a live effect on the picked lights",
            "/api/fx/{n}": "{bpm?, length?, amount?, reverse?, style?} – change live effect n",
            "/api/fx/stop": "{kind?} – stop the picked lights' effect of that kind's group (all their effects when omitted; every light when none is picked)",
            "/api/programmer/quick": "{what: off|full|strobe|white|up|sound|fog, level?, on?} – one-tap looks for the picked lights",
            "/api/programmer/pick": "{hex} – a colour on the picked lights; colour wheels go to their nearest slot",
            "/api/wheel/slot": "{kind: color|gobo, wheel, slot, label?, colour?: \"#ff0000\" | null} – a wheel slot's name and swatch on the picked light's kind",
            "/api/programmer/aim": "{pan?, tilt?} 0..1 with the fine channels",
            "/api/moves": "{pattern: b0-b24|c<n>, size 0-255, round_ms, width, height, rotate, dir: Forward|Backward|BackAndForth, spread 0..1, mirror, left_to_right, on} – heads go round a pattern (on:true takes the picked heads)",
            "/api/moves/bake": "{name?, steps?} – the movement as a scene",
            "/api/buttons/{i}/record": "{name?} – the look set on the lights now into override button i (0-179)",
            "/api/buttons/{i}/edit": "{label?, flash?, solo?, scene?: index | null}",
            "/api/buttons/{i}/{clear|touch} | /api/buttons/release-all": "",
            "/api/groups/new": "{name} – a group of the picked lights",
            "/api/groups/{i}/{rename|set|delete}": "{name} for rename; set: the picked lights",
        }
    }))
}

async fn api_get(State(ctx): State<Ctx>, Path(rest): Path<String>, axum::extract::Query(query): axum::extract::Query<HashMap<String, String>>) -> Response {
    let seg: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    if let Some(r) = host::get(&ctx.engine, seg.as_slice()).or_else(|| update::get(seg.as_slice())) {
        return match r {
            Ok(v) => Json(v).into_response(),
            Err(e) => err(e),
        };
    }
    match seg.as_slice() {
        ["state"] => Json(build_state(&ctx)).into_response(),
        ["sound"] => {
            let test = query.contains_key("test");
            let text = query.contains_key("text");
            let ctx2 = ctx.clone();
            match tokio::task::spawn_blocking(move || sound_check(&ctx2, test, text)).await {
                Ok(r) => r,
                Err(e) => err(e.to_string()),
            }
        }
        // the big screen page asks first, to know whether it needs the PIN
        ["bigscreen"] => Json(json!({"ok": true, "version": env!("CARGO_PKG_VERSION")})).into_response(),
        ["dmx", u] => {
            let u: usize = u.parse().unwrap_or(1);
            let e = ctx.engine.lock().unwrap();
            match e.universes().get(u.saturating_sub(1)) {
                Some(v) => Json(v.to_vec()).into_response(),
                None => err("no such universe"),
            }
        }
        ["codes"] => Json(
            mothdmx_core::codes::FUNCTION_CODES
                .iter()
                .map(|(c, k, n)| json!({"code": c, "kind": format!("{k:?}"), "name": n}))
                .collect::<Vec<_>>(),
        )
        .into_response(),
        ["fsbc", n] => {
            let n: u16 = n.parse().unwrap_or(0);
            let e = ctx.engine.lock().unwrap();
            let text = mothdmx_core::remote::captions(&e, n);
            Json(json!({"request": n, "text": text.trim_end(), "items": text.trim_end().split(',').collect::<Vec<_>>()})).into_response()
        }
        // a light's own picture from the fixture library (img src: the PIN goes in ?pin=)
        ["picture", id] => {
            let found = id.parse::<u32>().ok().and_then(|id| {
                let e = ctx.engine.lock().unwrap();
                e.show.fixture(id).map(|f| {
                    let d = e.show.def_of(f);
                    (d.image.clone(), d.find(ChannelRole::Pan).is_some() || d.find(ChannelRole::Tilt).is_some())
                })
            });
            let Some((file, moves)) = found else { return StatusCode::NOT_FOUND.into_response() };
            let png = match fixture_picture(&file) {
                Some(png) => png.as_ref().clone(),
                // no picture of its own: a picture of its kind
                None => match ART.get().and_then(|a| a.get(if moves { "moving-head" } else { "led-par" })) {
                    Some(b) => b.to_vec(),
                    None => return StatusCode::NOT_FOUND.into_response(),
                },
            };
            ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "private, max-age=3600")], png).into_response()
        }
        // a gobo's picture (img src: the PIN goes in ?pin=), from the slot in the show, never a path from the page
        ["gobo", def, slot] => {
            let found = {
                let e = ctx.engine.lock().unwrap();
                let (d, k) = (def.parse::<usize>().ok(), slot.parse::<usize>().ok());
                d.zip(k).and_then(|(d, k)| e.show.library.get(d)?.gobo_wheels.first()?.slots.get(k).cloned())
            };
            let Some(slot) = found else { return StatusCode::NOT_FOUND.into_response() };
            match tokio::task::spawn_blocking(move || bigscreen::gobo_png(&slot)).await.ok().flatten() {
                Some(png) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "private, max-age=3600")], png.as_ref().clone()).into_response(),
                None => StatusCode::NOT_FOUND.into_response(),
            }
        }
        ["room"] => Json(room::state(&ctx.engine.lock().unwrap())).into_response(),
        ["autodj", "wave"] => Json(dj::wave(&ctx.engine.lock().unwrap(), query.get("after").and_then(|v| v.parse().ok()))).into_response(),
        ["share"] => {
            let inc = mothdmx_core::share::Include {
                looks: query.get("looks").is_none_or(|v| v != "0"),
                autodj: query.get("autodj").is_none_or(|v| v != "0"),
                songs: query.get("songs").is_some_and(|v| v == "1"),
                gobos: query.get("gobos").is_none_or(|v| v != "0"),
            };
            let name = query.get("name").cloned().unwrap_or_default();
            let note = query.get("note").cloned().unwrap_or_default();
            match host::share_file(&ctx.engine.lock().unwrap(), &name, &note, inc) {
                Ok((file, bytes)) => {
                    let disp = format!("attachment; filename=\"{}\"", file.replace(['"', '\\', '\r', '\n'], ""));
                    let mut r = ([(header::CONTENT_TYPE, "application/octet-stream")], bytes).into_response();
                    if let Ok(v) = HeaderValue::from_str(&disp) {
                        r.headers_mut().insert(header::CONTENT_DISPOSITION, v);
                    }
                    r
                }
                Err(e) => err(e),
            }
        }
        ["show"] => {
            // the AI settings (API keys, even encrypted) never leave the PC
            let mut show = ctx.engine.lock().unwrap().show.clone();
            show.ai = None;
            Json(serde_json::to_value(&show).unwrap_or(Value::Null)).into_response()
        }
        _ => match edit::get(&ctx.engine.lock().unwrap(), seg.as_slice()) {
            Some(Ok(v)) => Json(v).into_response(),
            Some(Err(e)) => (StatusCode::NOT_FOUND, Json(json!({"error": e}))).into_response(),
            None => (StatusCode::NOT_FOUND, Json(json!({"error": "unknown endpoint, see GET /api"}))).into_response(),
        },
    }
}

// ------------------------------------------------------------------ POST

async fn api_post(State(ctx): State<Ctx>, Path(rest): Path<String>, axum::extract::RawQuery(query): axum::extract::RawQuery, body: Bytes) -> Response {
    // a shared setup comes as the file itself
    let q = |k: &str| query.as_deref().unwrap_or("").split('&').find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('='))).map(percent_decode).unwrap_or_default();
    match rest.trim_matches('/') {
        "share/peek" => return host::share_peek(&body).map(Json).map_err(err).into_response(),
        "share/open" => return host::share_open(body.to_vec(), &q("unsaved")).map(Json).map_err(err).into_response(),
        _ => {}
    }
    let body: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => return err(format!("invalid JSON: {e}")),
        }
    };
    match apply(&ctx, &rest, &body) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(e),
    }
}

fn num(b: &Value, k: &str) -> Result<i64, String> {
    b.get(k).and_then(|v| v.as_i64()).ok_or_else(|| format!("missing number '{k}'"))
}

fn byte(b: &Value, k: &str) -> Result<u8, String> {
    Ok(num(b, k)?.clamp(0, 255) as u8)
}

fn toggle(cur: bool, b: &Value) -> bool {
    b.get("on").and_then(|v| v.as_bool()).unwrap_or(!cur)
}

/// Start the Auto DJ: listening (when it can) and playing.
fn start_autodj(ctx: &Ctx) -> Value {
    let heard = ctx.sound.start(&ctx.engine);
    ctx.engine.lock().unwrap().start_autodj();
    match heard {
        Ok(name) => json!({"ok": true, "on": true, "listening": name}),
        Err(e) => json!({"ok": true, "on": true, "error": e}),
    }
}

/// What light `id` does in the Auto DJ (`role` null: worked out from the light).
fn set_role(e: &mut Engine, id: u32, role: &Value) -> Result<(), String> {
    use mothdmx_core::autodj::Role;
    if e.show.fixture(id).is_none() {
        return Err("no such fixture".into());
    }
    if role.is_null() {
        e.show.autodj.roles.remove(&id);
        return Ok(());
    }
    let r: Role = serde_json::from_value(role.clone()).map_err(|_| "role must be Ceiling, Table, Wall, Out or null".to_string())?;
    let moves = e.show.fixture(id).is_some_and(|f| mothdmx_core::super_override::moves(e.show.def_of(f)));
    match r {
        // hanging or standing is how a moving head is mounted: set on the light itself (the 3D stage shows it too)
        Role::Ceiling | Role::Table if moves => {
            if let Some(f) = e.show.patch.iter_mut().find(|f| f.id == id) {
                f.mount.hanging = r == Role::Ceiling;
            }
            e.show.autodj.roles.remove(&id);
        }
        Role::Ceiling | Role::Table => return Err("only a moving head can hang or stand".into()),
        _ => {
            e.show.autodj.roles.insert(id, r);
        }
    }
    Ok(())
}

fn merge<T: Serialize + DeserializeOwned>(cur: &T, patch: &Value) -> Result<T, String> {
    let mut v = serde_json::to_value(cur).map_err(|e| e.to_string())?;
    let (Some(o), Some(p)) = (v.as_object_mut(), patch.as_object()) else { return Err("expected a JSON object".into()) };
    for (k, x) in p {
        if !o.contains_key(k) {
            return Err(format!("unknown field '{k}'"));
        }
        o.insert(k.clone(), x.clone());
    }
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// A party theme by its id ("halloween", "mine:<name>") or name: the user's own first, then the built-in ones.
fn find_theme(set: &mothdmx_core::autodj::AutoDjSettings, id: &str) -> Option<mothdmx_core::autodj::themes::Theme> {
    use mothdmx_core::autodj::themes;
    let id = id.trim();
    let mine = |n: &str| set.my_themes.iter().find(|t| t.name.eq_ignore_ascii_case(n)).cloned();
    if let Some(n) = id.strip_prefix("mine:") {
        return mine(n);
    }
    themes::built_in(id).or_else(|| mine(id)).or_else(|| themes::BUILT_IN.iter().find(|b| b.name.eq_ignore_ascii_case(id)).map(|b| b.theme()))
}

/// "#ff8800" (or without the #) as red, green, blue.
fn parse_hex(h: &str) -> Option<[u8; 3]> {
    let h = h.trim().trim_start_matches('#');
    let p = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok());
    (h.len() == 6).then(|| Some([p(0)?, p(2)?, p(4)?])).flatten()
}

fn idx(s: &str, max: usize, what: &str) -> Result<usize, String> {
    s.parse::<usize>().ok().filter(|i| *i < max).ok_or_else(|| format!("{what} must be 0-{}", max.saturating_sub(1)))
}

pub fn apply(ctx: &Ctx, path: &str, b: &Value) -> Result<Value, String> {
    let seg: Vec<&str> = path.trim_matches('/').split('/').filter(|s| !s.is_empty()).collect();
    // locations and the output: the desktop answers on its own thread, which may need the engine
    if let Some(r) = update::apply(&seg, b) {
        return r;
    }
    if let Some(r) = host::apply_unlocked(&seg, b) {
        // a fixture saved: the location's copy of it (lights already patched) follows
        if let (["maker", "save"], Ok(v)) = (seg.as_slice(), &r) {
            if let Ok(def) = serde_json::from_value::<mothdmx_core::fixture::FixtureDef>(v["fixture"].clone()) {
                let mut e = ctx.engine.lock().unwrap();
                if e.show.library.iter().any(|d| d.source == def.source) {
                    e.show.put_def(def);
                    e.resize();
                }
            }
        }
        return r;
    }
    // starting and stopping the listening needs the service outside the engine lock
    match seg.as_slice() {
        ["autodj", "start"] => return Ok(start_autodj(ctx)),
        ["autodj", "stop"] => {
            ctx.engine.lock().unwrap().stop_autodj();
            ctx.sound.stop(&ctx.engine);
            return Ok(json!({"ok": true}));
        }
        ["autodj", "toggle"] => {
            if ctx.engine.lock().unwrap().autodj.on {
                ctx.engine.lock().unwrap().stop_autodj();
                ctx.sound.stop(&ctx.engine);
                return Ok(json!({"ok": true, "on": false}));
            }
            return Ok(start_autodj(ctx));
        }
        ["autodj", "listen"] => {
            use mothdmx_core::sound::Listen;
            let listen = match b.get("source").and_then(|v| v.as_str()).unwrap_or("") {
                "auto" => Listen::Auto,
                "computer" => Listen::ThisComputer,
                "mic" => Listen::Microphone(b.get("device").and_then(|v| v.as_str()).unwrap_or("").to_string()),
                _ => return Err("source must be auto, computer or mic".into()),
            };
            ctx.engine.lock().unwrap().show.autodj.listen = listen;
            if ctx.sound.running() {
                return match ctx.sound.restart(&ctx.engine) {
                    Ok(name) => Ok(json!({"ok": true, "listening": name})),
                    Err(e) => Ok(json!({"ok": false, "error": e})),
                };
            }
            return Ok(json!({"ok": true}));
        }
        _ => {}
    }
    let mut e = ctx.engine.lock().unwrap();
    let slots = e.show.cue.slots.len();
    match seg.as_slice() {
        ["command"] => {
            if let Some(frames) = b.get("fsoc").and_then(|v| v.as_str()) {
                let mut pending = Vec::new();
                let replies = mothdmx_core::remote::process(&mut e, &mut pending, frames.as_bytes());
                return Ok(json!({"ok": true, "replies": replies}));
            }
            let code = num(b, "code")?.clamp(0, u16::MAX as i64) as u16;
            let arg = b.get("arg").and_then(|v| v.as_i64()).unwrap_or(255).clamp(0, 255) as u8;
            let known = mothdmx_core::remote::execute(&mut e, code, arg);
            return Ok(json!({"ok": known, "code": code, "name": mothdmx_core::codes::lookup(code).map(|(_, n)| n)}));
        }
        ["blackout"] => e.blackout = toggle(e.blackout, b),
        ["freeze"] => e.freeze = toggle(e.freeze, b),
        ["favorite"] => {
            let on = toggle(e.favorite_on, b);
            e.set_favorite(on);
        }
        ["fog"] => e.fog = b.get("on").and_then(|v| v.as_bool()).unwrap_or(false),
        ["master"] => e.set_master(byte(b, "value")?),
        ["master", "fade"] => {
            let to = byte(b, "to")?;
            let secs = b.get("seconds").and_then(|v| v.as_f64()).unwrap_or(3.0);
            e.fade_master(to, secs);
        }
        ["speed"] => e.master_speed = byte(b, "value")?,
        ["tap"] => e.tap(),
        ["go"] => e.manual_trigger(),
        ["super"] => {
            e.super_override.patch(b)?;
            // a gobo, prism or beam size shows nothing on dark heads: when nothing plays, every light comes on too
            let shows = ["gobo", "gobo_fx", "gobo_move", "prism", "beam"].iter().any(|k| b.get(*k).is_some_and(|v| !v.is_null()));
            let lit = shows && e.super_light_up();
            return Ok(json!({"ok": true, "all_on": lit}));
        }
        ["super", "release"] => e.release_super(),
        ["super", "tap"] => {
            let now = e.clock();
            e.super_override.tap(now);
        }
        ["super", "bpm"] => {
            let v = b.get("value").and_then(|v| v.as_f64()).ok_or("missing number 'value'")?;
            let now = e.clock();
            e.super_override.set_bpm(v as f32, now);
        }
        ["super", "fade"] => {
            let out = b.get("out").and_then(|v| v.as_bool()).unwrap_or(e.super_override.fade_to >= 1.0);
            e.super_override.fade(out);
        }
        ["super", "hold"] => e.super_override.strobe_held = b.get("on").and_then(|v| v.as_bool()).unwrap_or(false),
        ["super", "stop"] => {
            let part = serde_json::from_value(b.get("part").cloned().unwrap_or(Value::Null)).map_err(|e| format!("part: {e}"))?;
            e.super_override.stop(part);
        }
        ["super", "colour"] => {
            let rgb = match (b.get("rgb"), b.get("hex").and_then(|v| v.as_str())) {
                (_, Some(h)) => Some(parse_hex(h).ok_or("hex must look like #ff8800")?),
                (Some(v), None) if !v.is_null() => Some(serde_json::from_value::<[u8; 3]>(v.clone()).map_err(|e| format!("rgb: {e}"))?),
                _ => None,
            };
            e.super_override.set_colour(rgb);
            let lit = rgb.is_some() && e.super_light_up();
            return Ok(json!({"ok": true, "all_on": lit}));
        }
        ["super", "colours"] => {
            let fx = serde_json::from_value(b.get("fx").cloned().unwrap_or(Value::Null)).map_err(|e| format!("fx: {e}"))?;
            e.super_override.set_colour_fx(fx);
            let lit = fx.is_some() && e.super_light_up();
            return Ok(json!({"ok": true, "all_on": lit}));
        }
        ["release"] => e.release_all(),
        ["release", "selected"] => e.release_selected(),
        ["stop-all"] => e.stop_all(),
        ["locate"] => e.locate_selected(),
        ["cue", "name"] => e.show.cue.name = b.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        ["cue", s, act] => {
            let i = idx(s, slots, "slot")?;
            match *act {
                "start" => e.start_slot(i),
                "stop" => e.stop_slot(i),
                "toggle" => e.toggle_slot(i),
                "speed" => e.show.cue.slots[i].speed = byte(b, "value")?,
                "options" => e.show.cue.slots[i].options.0 = byte(b, "flags")?,
                "goto" => {
                    // a step of the scene the slot plays (it starts when it isn't playing)
                    let n = e.slot_scene(i).and_then(|q| e.show.sequences.get(q)).map(|q| q.steps.len()).unwrap_or(0);
                    let k = match (b.get("step").and_then(|v| v.as_u64()), b.get("move").and_then(|v| v.as_i64())) {
                        (Some(k), _) => k as usize,
                        (None, Some(d)) => (e.playbacks[i].step as i64 + d).rem_euclid(n.max(1) as i64) as usize,
                        _ => return Err("missing 'step' (0-based) or 'move' (+1 / -1)".into()),
                    };
                    if k >= n {
                        return Err("no such step".into());
                    }
                    if !e.playbacks[i].running {
                        e.start_slot(i);
                    }
                    e.goto_step(i, k);
                }
                "sequence" => {
                    let q = b.get("sequence").and_then(|v| v.as_u64()).map(|v| v as usize);
                    if let Some(q) = q {
                        if q >= e.show.sequences.len() {
                            return Err("no such sequence".into());
                        }
                    }
                    e.stop_slot(i);
                    e.show.cue.slots[i].sequence = q;
                }
                _ => return Err(format!("unknown cue action '{act}'")),
            }
        }
        ["buttons", s, act @ ("down" | "up" | "press")] => {
            let i = idx(s, e.show.buttons.len(), "button")?;
            match *act {
                "down" => e.button_down(i),
                "up" => e.button_up(i),
                "press" => {
                    e.button_down(i);
                    e.button_up(i);
                }
                _ => return Err(format!("unknown button action '{act}'")),
            }
        }
        ["cuelists", s, act] => {
            let i = idx(s, 96, "cuelist")?;
            match *act {
                "toggle" => e.toggle_cuelist(i),
                "store" => e.store_cuelist(i),
                "load" => {
                    e.load_cuelist(i);
                    e.active_cuelist = None;
                }
                "clear" => {
                    if let Some(c) = e.show.cuelists.get_mut(i) {
                        *c = None;
                    }
                }
                _ => return Err(format!("unknown cuelist action '{act}'")),
            }
        }
        ["submasters", "grand"] => e.sub_grand = byte(b, "value")?,
        ["submasters", "run-all"] => e.sub_run_all(),
        ["submasters", s, act] => {
            let i = idx(s, e.sub_pos.len(), "submaster")?;
            match *act {
                "run" => e.sub_run(i),
                "stop" => e.sub_stop(i),
                "toggle" => e.sub_toggle(i),
                "go" => e.sub_go(i),
                "back" => e.sub_back(i),
                "level" => {
                    let v = byte(b, "value")?;
                    e.sub_level(i, v)
                }
                "select" => {
                    let n = e.show.submasters[i].len();
                    let pos = num(b, "pos")?.max(0) as usize;
                    if pos >= n {
                        return Err("no such list entry".into());
                    }
                    e.sub_pos[i] = pos;
                    if e.playbacks[i].running {
                        e.sub_run(i);
                    }
                }
                "add" => {
                    let q = num(b, "sequence")?.max(0) as usize;
                    if q >= e.show.sequences.len() {
                        return Err("no such sequence".into());
                    }
                    e.show.submasters[i].push(q);
                }
                "clear" => {
                    e.sub_stop(i);
                    e.show.submasters[i].clear();
                    e.sub_pos[i] = 0;
                }
                _ => return Err(format!("unknown submaster action '{act}'")),
            }
        }
        ["select"] => {
            let mode = b.get("mode").and_then(|v| v.as_str()).unwrap_or("set");
            let ids: Vec<u32> = b.get("ids").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default();
            match mode {
                "all" => e.selected = e.show.patch.iter().map(|f| f.id).collect(),
                "none" => e.selected.clear(),
                "invert" => e.selected = e.show.patch.iter().map(|f| f.id).filter(|id| !e.selected.contains(id)).collect(),
                "odd" => e.select_parity(false),
                "even" => e.select_parity(true),
                "next" => e.select_step(1),
                "prev" => e.select_step(-1),
                "set" => e.selected = ids.into_iter().collect(),
                "add" => e.selected.extend(ids),
                "remove" => {
                    for id in ids {
                        e.selected.remove(&id);
                    }
                }
                "toggle" => {
                    for id in ids {
                        if !e.selected.remove(&id) {
                            e.selected.insert(id);
                        }
                    }
                }
                _ => return Err("mode must be set|add|toggle|remove|all|none|invert|odd|even|next|prev".into()),
            }
        }
        ["groups", s, act @ ("select" | "blackout")] => {
            let i = idx(s, e.show.groups.len(), "group")?;
            match *act {
                "select" => e.select_group(i),
                "blackout" => {
                    let on = toggle(e.group_blackout.contains(&i), b);
                    if on {
                        e.group_blackout.insert(i);
                    } else {
                        e.group_blackout.remove(&i);
                    }
                }
                _ => return Err(format!("unknown group action '{act}'")),
            }
        }
        ["programmer", "channel"] => {
            let ch = num(b, "channel")?.max(0) as usize;
            let v = byte(b, "value")?;
            let first = e.selected.iter().next().and_then(|id| e.show.fixture(*id)).map(|f| f.def).ok_or("no fixture selected")?;
            let ids: Vec<u32> = e.selected.iter().copied().filter(|id| e.show.fixture(*id).map(|f| f.def == first).unwrap_or(false)).collect();
            for id in ids {
                e.set_channel(id, ch, v);
            }
        }
        ["programmer", "release"] => {
            let ch = num(b, "channel")?.max(0) as usize;
            let ids: Vec<u32> = e.selected.iter().copied().collect();
            for id in ids {
                if let Some(s) = e.fixture_slot(id, ch) {
                    e.programmer.remove(&s);
                }
            }
        }
        ["programmer", "role"] => {
            let role: ChannelRole = serde_json::from_value(b.get("role").cloned().unwrap_or(Value::Null)).map_err(|_| "unknown role")?;
            let v = byte(b, "value")?;
            e.set_role_selected(role, v);
        }
        ["programmer", "color"] => {
            let (r, g, bl) = if let Some(h) = b.get("hex").and_then(|v| v.as_str()) {
                let h = h.trim_start_matches('#');
                let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
                (p(0), p(2), p(4))
            } else {
                (byte(b, "r")?, byte(b, "g")?, byte(b, "b")?)
            };
            e.set_color_selected(r, g, bl);
        }
        ["programmer", "pantilt"] => {
            if let Some(p) = b.get("pan").and_then(|v| v.as_i64()) {
                e.set_role_selected(ChannelRole::Pan, p.clamp(0, 255) as u8);
            }
            if let Some(t) = b.get("tilt").and_then(|v| v.as_i64()) {
                e.set_role_selected(ChannelRole::Tilt, t.clamp(0, 255) as u8);
            }
        }
        ["programmer", "wheel"] => {
            let gobo = b.get("kind").and_then(|v| v.as_str()) == Some("gobo");
            let wi = b.get("wheel").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let v = byte(b, "value")?;
            let ids: Vec<u32> = e.selected.iter().copied().collect();
            for id in ids {
                let Some(f) = e.show.fixture(id) else { continue };
                let def = e.show.def_of(f);
                let w = if gobo { def.gobo_wheels.get(wi) } else { def.color_wheels.get(wi) };
                if let Some(ch) = w.map(|w| w.channel) {
                    e.set_channel(id, ch, v);
                }
            }
        }
        ["programmer", "macro"] => {
            let mi = num(b, "i")?.max(0) as usize;
            let ids: Vec<u32> = e.selected.iter().copied().collect();
            for id in ids {
                let Some(m) = e.show.fixture(id).and_then(|f| e.show.def_of(f).macros.get(mi)).cloned() else { continue };
                let vals: Vec<(usize, u8)> = m.values.iter().enumerate().filter_map(|(c, v)| v.map(|v| (c, v))).collect();
                e.set_channels(id, &vals);
            }
        }
        ["fixtures", id] => {
            let id: u32 = id.parse().map_err(|_| "bad fixture id")?;
            if let Some(r) = b.get("autodj_role") {
                set_role(&mut e, id, r)?;
            }
            let f = e.show.patch.iter_mut().find(|f| f.id == id).ok_or("no such fixture")?;
            if let Some(v) = b.get("ignore_master").and_then(|v| v.as_bool()) {
                f.options.ignore_master = v;
            }
            if let Some(v) = b.get("ignore_blackout").and_then(|v| v.as_bool()) {
                f.options.ignore_blackout = v;
            }
            let o = &mut f.options;
            for (k, v) in [("invert_pan", &mut o.invert_pan), ("invert_tilt", &mut o.invert_tilt), ("swap_pan_tilt", &mut o.swap_pan_tilt), ("disabled", &mut o.disabled), ("no_playback", &mut o.no_playback)] {
                if let Some(x) = b.get(k).and_then(|x| x.as_bool()) {
                    *v = x;
                }
            }
            if let Some(v) = b.get("label").and_then(|v| v.as_str()) {
                f.label = v.to_string();
            }
        }
        ["autodj"] => {
            if b.get("memory").is_some() {
                return Err("the song memory changes through Love it / Not this one and autodj/memory/forget".into());
            }
            let mut s = merge(&e.show.autodj, b)?;
            for t in s.theme.iter_mut().chain(s.my_themes.iter_mut()) {
                t.tidy();
            }
            let new_theme = s.theme != e.show.autodj.theme;
            e.show.autodj = s;
            if new_theme {
                e.autodj_next();
            }
        }
        ["autodj", "theme"] => {
            let id = match (b.get("id"), b.get("name")) {
                (Some(Value::Null), _) | (None, Some(Value::Null)) => None,
                (Some(v), _) | (None, Some(v)) => Some(v.as_str().ok_or("the theme's id or name is text (null: no theme)")?),
                (None, None) => return Err("missing 'id': a built-in theme's key, \"mine:<name>\", or null for no theme".into()),
            };
            let t = match id {
                Some(id) => Some(find_theme(&e.show.autodj, id).ok_or("no theme of that name")?),
                None => None,
            };
            e.autodj_set_theme(t);
        }
        ["autodj", "theme", "make"] => {
            let text = b.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
            if text.is_empty() {
                return Err("missing 'text': a few words about the party".into());
            }
            if !e.show.ai.as_ref().is_some_and(|a| a.ready()) {
                return Err("Set up AI first (Setup → AI Settings in the desktop app)".into());
            }
            if !e.autodj_make_theme(text) {
                return Err("A theme is being made already".into());
            }
        }
        ["autodj", "pause"] => {
            let on = toggle(e.autodj.paused, b);
            e.autodj.paused = on;
        }
        ["autodj", "next"] => e.autodj_next(),
        ["autodj", "shape", "forget"] => e.autodj.activity.forget_map = true,
        ["autodj", "recognise"] => {
            if !e.show.autodj.recognise {
                return Err("Switch on \"Recognise songs by listening\" first.".into());
            }
            e.autodj.activity.listen_now = true;
        }
        ["autodj", "vote"] => {
            let love = b.get("love").and_then(|v| v.as_bool()).ok_or("missing 'love' (true: Love it, false: Not this one)")?;
            let msg = e.autodj_vote(love)?;
            return Ok(json!({"ok": true, "message": msg}));
        }
        ["autodj", "taste", "forget"] => e.autodj_forget_taste(),
        ["autodj", "memory", "play"] => {
            let at = b.get("at").and_then(|v| v.as_f64()).ok_or("missing 'at' (seconds into the song)")? as f32;
            if !e.autodj_play_remembered(at) {
                return Err("no loved look at that moment of this song (or the Auto DJ is off)".into());
            }
        }
        ["autodj", "memory", "forget"] => {
            let at = b.get("at").and_then(|v| v.as_f64()).map(|v| v as f32);
            if !e.autodj_forget_song(at) {
                return Err("nothing remembered there for the song playing now".into());
            }
        }
        ["autodj", "look"] => {
            let name = b.get("name").and_then(|v| v.as_str()).ok_or("missing 'name'")?;
            if !e.autodj_play_look(name) {
                return Err("no look with that name for this song (or the Auto DJ is off)".into());
            }
        }
        ["autodj", "kept"] => {
            let q = b.get("scene").and_then(|v| v.as_u64()).ok_or("missing 'scene'")? as usize;
            if !e.show.sequences.get(q).is_some_and(|s| s.kept) {
                return Err("that scene isn't a kept moment".into());
            }
            if !e.autodj_play_kept(q) {
                return Err("start the Auto DJ first".into());
            }
        }
        ["autodj", "tap"] => e.manual_beat(),
        ["autodj", "tempo"] => {
            let m = b.get("mul").and_then(|v| v.as_f64()).ok_or("missing 'mul'")? as f32;
            if ![0.5, 1.0, 2.0].contains(&m) {
                return Err("mul must be 0.5, 1 or 2".into());
            }
            e.autodj.tempo_mul = m;
        }
        ["autodj", "song"] => {
            let text = b.get("text").and_then(|v| v.as_str()).unwrap_or("");
            e.autodj.typed = mothdmx_core::nowplaying::NowPlaying::typed(text);
        }
        ["autodj", "role"] => {
            let id = num(b, "id")? as u32;
            set_role(&mut e, id, b.get("role").unwrap_or(&Value::Null))?;
        }
        ["stop-everything"] => {
            e.stop_shows();
            e.stop_all();
            e.disable_all_buttons();
            e.fx.clear();
            e.active_cuelist = None;
            look::stop_moves();
        }
        _ => {
            if let Some(mut r) = look::apply(&mut e, &seg, b) {
                // a wheel slot of one of the user's own fixtures: its file follows (the library's own stay as they are)
                if let Ok(v) = r.as_mut() {
                    if let Some(def) = v.as_object_mut().and_then(|o| o.remove("custom")).and_then(|d| serde_json::from_value::<mothdmx_core::fixture::FixtureDef>(d).ok()) {
                        drop(e);
                        host::keep_custom(&def);
                    }
                }
                return r;
            }
            if let Some(r) = look::apply_moves(&mut e, &seg, b) {
                return r;
            }
            if let Some(r) = edit::apply(&mut e, &seg, b) {
                return r;
            }
            if let Some(r) = maker::apply(&mut e, &seg, b) {
                return r;
            }
            if let Some(r) = dj::apply(&mut e, &seg, b) {
                return r;
            }
            if let Some(mut r) = room::apply(&mut e, &seg, b) {
                // how far a kind of head turns: the user's own fixture files follow (the library's own stay as they are)
                if let Some(Value::Array(defs)) = r.as_mut().ok().and_then(|v| v.as_object_mut()).and_then(|o| o.remove("keep_ranges")) {
                    drop(e);
                    for def in defs.into_iter().filter_map(|d| serde_json::from_value::<mothdmx_core::fixture::FixtureDef>(d).ok()) {
                        if let Err(x) = host::keep_ranges(&def) {
                            return Ok(json!({"ok": true, "message": format!("Changed for this location, but not saved with your fixtures: {x}")}));
                        }
                    }
                }
                return r;
            }
            if let Some(r) = host::apply(&mut e, &seg, b) {
                if r.as_ref().is_ok_and(|v| v["save_settings"] == true) {
                    drop(e);
                    if let Err(x) = host::keep_settings() {
                        return Ok(json!({"ok": true, "message": format!("Changed, but not kept in the location: {x}")}));
                    }
                }
                return r;
            }
            return Err(format!("unknown endpoint '/api/{path}', see GET /api"));
        }
    }
    Ok(json!({"ok": true}))
}

// ------------------------------------------------------------------ WebSocket

async fn ws_handler(State(ctx): State<Ctx>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| ws_loop(socket, ctx))
}

async fn ws_loop(mut socket: WebSocket, ctx: Ctx) {
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    let mut last = String::new();
    let mut dmx: Option<usize> = None;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let mut v = build_state(&ctx);
                if let Some(u) = dmx {
                    let vals = ctx.engine.lock().unwrap().universes().get(u).map(|x| x.to_vec()).unwrap_or_default();
                    v["dmx"] = json!({"universe": u + 1, "values": vals});
                }
                let s = v.to_string();
                if s != last {
                    if socket.send(Message::Text(s.clone())).await.is_err() {
                        break;
                    }
                    last = s;
                }
            }
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(t))) => {
                    let Ok(m) = serde_json::from_str::<Value>(&t) else { continue };
                    if m.get("subscribe").and_then(|v| v.as_str()) == Some("dmx") {
                        dmx = Some(m.get("universe").and_then(|v| v.as_u64()).unwrap_or(1).saturating_sub(1) as usize);
                    } else if m.get("unsubscribe").is_some() {
                        dmx = None;
                    } else if let Some(p) = m.get("post").and_then(|v| v.as_str()) {
                        let body = m.get("body").cloned().unwrap_or(json!({}));
                        let reply = match apply(&ctx, p, &body) {
                            Ok(v) => v,
                            Err(e) => json!({"error": e}),
                        };
                        let _ = socket.send(Message::Text(json!({"reply": p, "result": reply}).to_string())).await;
                    }
                    last.clear(); // push fresh state right away
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::FixtureDef;
    use mothdmx_core::output::InterfaceConfig;
    use mothdmx_core::sequence::{ChannelMode, Sequence, Step};
    use mothdmx_core::show::Show;

    fn ctx() -> Ctx {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_rgb());
        show.patch_fixtures(d, 2, 0, Some(1));
        let mut st = Step::default();
        st.set(1, 0, 200, ChannelMode::Snap);
        show.sequences.push(Sequence::new("a", vec![st]));
        show.cue.slots[0].sequence = Some(0);
        Ctx {
            engine: Arc::new(Mutex::new(Engine::new(show))),
            sound: SoundService::new(),
            output: Arc::new(Mutex::new(InterfaceConfig::Virtual.open().unwrap())),
            pin: Arc::new(String::new()),
        }
    }

    #[test]
    fn endpoints_drive_the_engine() {
        let c = ctx();
        apply(&c, "cue/0/toggle", &json!({})).unwrap();
        apply(&c, "master", &json!({"value": 128})).unwrap();
        apply(&c, "select", &json!({"mode": "all"})).unwrap();
        apply(&c, "programmer/color", &json!({"hex": "#ff8000"})).unwrap();
        apply(&c, "command", &json!({"code": 2})).unwrap();
        {
            let mut e = c.engine.lock().unwrap();
            assert!(e.playbacks[0].running);
            assert_eq!(e.master, 128);
            assert!(e.blackout);
            e.blackout = false;
            e.tick(0.0);
            assert_eq!(&e.output()[1..4], &[255, 128, 0]);
            assert_eq!(e.output()[0], 100, "200 at master 50 %");
        }
        let r = apply(&c, "command", &json!({"fsoc": "FSBC014000"})).unwrap();
        assert_eq!(r["replies"][0], "0,0,0\r\n");
        assert!(apply(&c, "master", &json!({})).is_err());
        assert!(apply(&c, "cue/99/start", &json!({})).is_err());
        assert!(apply(&c, "does/not/exist", &json!({})).is_err());
        let v = build_state(&c);
        assert_eq!(v["fixtures"].as_array().unwrap().len(), 2);
    }

    /// The Auto DJ from a phone: settings, a light left out, a typed song, tempo, pause.
    #[test]
    fn the_auto_dj_over_the_api() {
        let c = ctx();
        apply(&c, "autodj", &json!({"style": "Club", "wild": 220, "strobe": "Never", "after_drop": 16, "head_speed": "Slow"})).unwrap();
        apply(&c, "autodj", &json!({"music": "DrumAndBass", "music_bpm": 172})).unwrap();
        assert!(apply(&c, "autodj", &json!({"music": "Polka"})).is_err());
        assert!(build_state(&c)["autodj"]["musics"].as_array().is_some_and(|m| m.iter().any(|x| x["id"] == "DrumAndBass" && x["from"] == 160.0)));
        assert!(apply(&c, "autodj", &json!({"nope": 1})).is_err());
        assert!(apply(&c, "autodj", &json!({"style": "Disco"})).is_err());
        apply(&c, "autodj/role", &json!({"id": 2, "role": "Out"})).unwrap();
        assert!(apply(&c, "autodj/role", &json!({"id": 2, "role": "Dancer"})).is_err());
        apply(&c, "fixtures/1", &json!({"autodj_role": "Wall"})).unwrap();
        apply(&c, "autodj/song", &json!({"text": "Mr. Brightside - The Killers"})).unwrap();
        apply(&c, "autodj/tempo", &json!({"mul": 2})).unwrap();
        assert!(apply(&c, "autodj/tempo", &json!({"mul": 3})).is_err());
        {
            let mut e = c.engine.lock().unwrap();
            assert_eq!(e.show.autodj.style, mothdmx_core::autodj::Style::Club);
            assert_eq!(e.show.autodj.after_drop, 16);
            assert_eq!(e.show.autodj.head_speed, mothdmx_core::autodj::HeadSpeed::Slow);
            assert_eq!((e.show.autodj.music, e.show.autodj.exact_bpm()), (mothdmx_core::autodj::MusicType::DrumAndBass, Some(172.0)));
            assert_eq!(e.show.autodj.roles.get(&2), Some(&mothdmx_core::autodj::Role::Out));
            assert_eq!(e.autodj.typed.as_ref().map(|s| s.artist.as_str()), Some("The Killers"));
            // started (without a listener here): it glows
            e.start_autodj();
            e.tick(0.1);
        }
        // nothing to vote on without music; forgetting always works
        assert!(apply(&c, "autodj/vote", &json!({"love": true})).is_err());
        assert!(apply(&c, "autodj/vote", &json!({})).is_err(), "love must be given");
        apply(&c, "autodj/taste/forget", &json!({})).unwrap();
        apply(&c, "autodj/pause", &json!({})).unwrap();
        let v = build_state(&c);
        assert_eq!(v["autodj"]["can_vote"], false);
        assert_eq!(v["autodj"]["taste"]["votes"], 0);
        let a = &v["autodj"];
        assert_eq!(a["on"], true);
        assert_eq!(a["paused"], true);
        assert_eq!(a["settings"]["wild"], 220);
        assert_eq!(a["lights"].as_array().unwrap().len(), 2);
        assert!(a["lights"].as_array().unwrap().iter().any(|l| l["role"] == "Out"));
        // the song memory: this song's loved looks are shown (not every song's), played and forgotten by their moment
        {
            let mut e = c.engine.lock().unwrap();
            let song = e.autodj.typed.clone();
            let clock = e.clock();
            e.autodj.set_song(song.clone(), clock);
            let key = song.unwrap().key();
            let l = mothdmx_core::autodj::memory::Loved { at: 75.0, part: "Chorus".into(), ..Default::default() };
            e.show.autodj.memory.love(&key, "Mr. Brightside · The Killers", l);
        }
        let v = build_state(&c);
        assert_eq!(v["autodj"]["memory"]["song"][0]["time"], "1:15");
        assert_eq!(v["autodj"]["memory"]["song"][0]["part"], "Chorus");
        assert!(v["autodj"]["settings"].get("memory").is_none(), "the whole memory isn't sent every frame");
        assert!(apply(&c, "autodj", &json!({"memory": {}})).is_err());
        // kept moments: listed with their lights, played from the phone, only kept scenes
        {
            let mut e = c.engine.lock().unwrap();
            let ids: Vec<u32> = e.show.patch.iter().map(|f| f.id).collect();
            let mut st = mothdmx_core::sequence::Step::default();
            for (k, &id) in ids.iter().enumerate() {
                st.set(id, 0, 255, mothdmx_core::sequence::ChannelMode::Fade);
                st.set(id, 1 + k, 255, mothdmx_core::sequence::ChannelMode::Fade);
            }
            let mut seq = mothdmx_core::sequence::Sequence::new("Big swing", vec![st]);
            seq.kept = true;
            e.show.sequences.push(seq);
            e.show.sequences.push(mothdmx_core::sequence::Sequence::new("Not kept", vec![]));
        }
        let v = build_state(&c);
        let kept = v["autodj"]["kept"].as_array().unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0]["name"], "Big swing");
        assert_eq!(kept[0]["moving"], false);
        let q = kept[0]["scene"].as_u64().unwrap();
        assert_eq!(kept[0]["lights"], json!(["#ff0000", "#00ff00"]), "left to right, in the step's colours");
        assert!(v["autodj"]["kept_play"].is_null());
        assert!(apply(&c, "autodj/kept", &json!({"scene": q + 1})).is_err(), "only kept moments");
        assert!(apply(&c, "autodj/kept", &json!({})).is_err());
        apply(&c, "autodj/pause", &json!({"on": false})).unwrap();
        apply(&c, "autodj/kept", &json!({"scene": q})).unwrap();
        assert_eq!(build_state(&c)["autodj"]["kept_play"]["scene"], q);
        apply(&c, "autodj/memory/play", &json!({"at": 75.0})).unwrap();
        assert_eq!(c.engine.lock().unwrap().autodj.look.remembered, Some(75.0));
        assert!(apply(&c, "autodj/memory/play", &json!({"at": 12.0})).is_err());
        apply(&c, "autodj/memory/forget", &json!({"at": 75.0})).unwrap();
        assert!(c.engine.lock().unwrap().show.autodj.memory.is_empty());
        assert!(apply(&c, "autodj/memory/forget", &json!({})).is_err(), "nothing left to forget");
        apply(&c, "autodj/stop", &json!({})).unwrap();
        assert!(!c.engine.lock().unwrap().autodj.on);
    }

    /// The PIN: compared without giving it away by the timing, read from ?pin= as the page encodes it, and an address
    /// that keeps guessing has to wait.
    #[test]
    fn party_themes_over_the_api() {
        let c = ctx();
        apply(&c, "autodj/theme", &json!({"id": "halloween"})).unwrap();
        assert_eq!(c.engine.lock().unwrap().show.autodj.theme.as_ref().map(|t| t.name.clone()), Some("Halloween".into()));
        apply(&c, "autodj/theme", &json!({"name": "new year's eve"})).unwrap();
        assert_eq!(c.engine.lock().unwrap().show.autodj.theme.as_ref().map(|t| t.art.clone()), Some("newyear".into()));
        assert!(apply(&c, "autodj/theme", &json!({"id": "mine:Nope"})).is_err());
        assert!(apply(&c, "autodj/theme", &json!({})).is_err());
        // one of the user's own, by its id
        {
            let mut e = c.engine.lock().unwrap();
            let mut t = mothdmx_core::autodj::themes::built_in("christmas").unwrap();
            t.name = "Office party".into();
            e.autodj_keep_theme(t);
        }
        apply(&c, "autodj/theme", &json!({"id": "mine:Office party"})).unwrap();
        let s = build_state(&c);
        assert_eq!(s["autodj"]["themes"]["on"], "mine:Office party");
        assert!(s["autodj"]["settings"].get("theme").is_none(), "the themes go in their own part");
        assert!(s["autodj"]["themes"]["list"].as_array().unwrap().iter().any(|t| t["id"] == "mine:Office party"));
        apply(&c, "autodj/theme", &json!({"id": null})).unwrap();
        assert!(c.engine.lock().unwrap().show.autodj.theme.is_none());
        // making one needs AI and words
        assert!(apply(&c, "autodj/theme/make", &json!({"text": ""})).is_err());
        assert!(apply(&c, "autodj/theme/make", &json!({"text": "a pirate party"})).unwrap_err().contains("Set up AI"));
    }

    /// The endpoints the remote's own screens use reach their modules (not an older arm's "unknown action").
    #[test]
    fn the_remote_screens_endpoints_are_routed() {
        let _turn = look::MOVES_TESTS.lock().unwrap_or_else(|p| p.into_inner());
        let c = ctx();
        apply(&c, "select", &json!({"mode": "all"})).unwrap();
        apply(&c, "programmer/pick", &json!({"hex": "#ff0000"})).unwrap();
        apply(&c, "buttons/3/record", &json!({"name": "Red"})).unwrap();
        apply(&c, "buttons/3/edit", &json!({"flash": true})).unwrap();
        apply(&c, "buttons/3/press", &json!({})).unwrap();
        apply(&c, "groups/new", &json!({"name": "All"})).unwrap();
        apply(&c, "groups/0/rename", &json!({"name": "Everything"})).unwrap();
        apply(&c, "groups/0/select", &json!({})).unwrap();
        apply(&c, "scenes/new", &json!({"name": "Red"})).unwrap();
        apply(&c, "scenes/1/toggle", &json!({})).unwrap();
        apply(&c, "shows/new", &json!({})).unwrap();
        apply(&c, "fx", &json!({"kind": "Flash"})).unwrap();
        apply(&c, "programmer/quick", &json!({"what": "full"})).unwrap();
        apply(&c, "select", &json!({"mode": "invert"})).unwrap();
        apply(&c, "stop-everything", &json!({})).unwrap();
        let e = c.engine.lock().unwrap();
        assert_eq!(e.show.groups[0].name, "Everything");
        assert!(e.show.buttons[3].flash);
        assert!(e.fx.is_empty() && e.selected.is_empty());
        drop(e);
        let v = build_state(&c);
        assert!(v["scenes"].as_array().is_some_and(|s| s.len() == 3));
        assert!(v["moves"]["patterns"].as_array().is_some_and(|p| p.len() >= 25));
    }

    #[test]
    fn pins_are_checked_carefully() {
        assert!(same("1234", "1234"));
        assert!(!same("1234", "1235"));
        assert!(!same("123", "1234"));
        assert_eq!(percent_decode("12%2034+5"), "12 34 5");
        assert_eq!(percent_decode("%zz%4"), "%zz%4");
        let ip: IpAddr = "10.9.8.7".parse().unwrap();
        for _ in 0..MAX_TRIES - 1 {
            assert!(!locked_out(ip, true));
        }
        assert!(locked_out(ip, true));
        assert!(locked_out(ip, false), "still waiting");
        assert!(!locked_out("10.9.8.6".parse().unwrap(), false), "others aren't");
    }

    /// Super overrides from a phone: one colour on every light over what plays, patterns, the strobe held, release.
    #[test]
    fn super_overrides_over_the_api() {
        let c = ctx();
        // nothing plays: a colour lights every light too
        let r = apply(&c, "super/colour", &json!({"hex": "#00ff00"})).unwrap();
        assert_eq!(r["all_on"], true);
        c.engine.lock().unwrap().tick(0.01);
        assert_eq!(&c.engine.lock().unwrap().output()[0..4], &[255, 0, 255, 0]);
        apply(&c, "super", &json!({"light_fx": "Chase", "strobe_hz": 99})).unwrap();
        apply(&c, "super/colours", &json!({"fx": "Rainbow"})).unwrap();
        apply(&c, "super/hold", &json!({"on": true})).unwrap();
        apply(&c, "super/bpm", &json!({"value": 90})).unwrap();
        {
            let e = c.engine.lock().unwrap();
            let so = &e.super_override;
            assert!(so.colour.is_none() && so.colour_fx.is_some() && so.strobe_held && so.bpm == 90.0);
            assert_eq!(so.strobe_hz, mothdmx_core::super_override::MAX_HZ, "kept in range");
        }
        let v = build_state(&c);
        assert_eq!(v["super"]["on"], true);
        assert!(v["super"]["parts"].as_array().unwrap().iter().any(|p| p["part"] == "LightFx" && p["text"] == "Chase"));
        apply(&c, "super/stop", &json!({"part": "LightFx"})).unwrap();
        assert!(c.engine.lock().unwrap().super_override.light_fx.is_none());
        assert!(apply(&c, "super", &json!({"order": [1]})).is_err(), "not a setting");
        assert!(apply(&c, "super/colour", &json!({"hex": "green"})).is_err());
        apply(&c, "blackout", &json!({"on": true})).unwrap();
        apply(&c, "super/release", &json!({})).unwrap();
        {
            let e = c.engine.lock().unwrap();
            assert!(!e.super_on());
        }
        // gobos, prism and beam over the API: on a rig of PARs nothing offers them, but the settings take
        let v = build_state(&c);
        assert_eq!((v["super"]["gobo_lights"].as_u64(), v["super"]["prism_lights"].as_u64()), (Some(0), Some(0)));
        assert_eq!(v["super"]["beams"].as_array().map(|b| b.len()), Some(3));
        let r = apply(&c, "super", &json!({"gobo": 2, "prism": "Turning", "beam": "Breathe"})).unwrap();
        assert_eq!(r["all_on"], true, "nothing plays: the lights come on to show it");
        apply(&c, "super", &json!({"gobo_fx": "Mixed", "gobo_move": "Shake"})).unwrap();
        {
            let e = c.engine.lock().unwrap();
            let so = &e.super_override;
            assert_eq!((so.gobo, so.gobo_fx, so.gobo_move), (None, Some(mothdmx_core::super_override::GoboFx::Mixed), Some(mothdmx_core::super_override::GoboMove::Shake)));
        }
        apply(&c, "super/stop", &json!({"part": "Gobo"})).unwrap();
        assert!(!c.engine.lock().unwrap().super_override.gobos());
        assert!(apply(&c, "super", &json!({"prism": "Sideways"})).is_err());
    }
}
