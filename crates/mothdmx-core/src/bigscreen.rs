//! The Auto DJ on a big screen: what the show page shows, shared by the desktop (`ui/bigscreen.rs`, drawn with egui)
//! and the web (`mothdmx-web`, `static/bigscreen.html` / `bigscreen.js`, drawn with three.js). Both draw from here,
//! so a change made here shows on both:
//! - `Director`: the camera, gliding between `SHOTS`, circling slowly, cutting close on the drop.
//! - `Board`: everything round the stage in words and numbers: the top bar (song, on air), the look over the stage
//!   (name, colours, why, what it hears, the big moments), tempo & energy, listening, the song's parts, AI at work.
//! - `view3d::lights`: the lights, beams and colours on the stage.
//! - `Controls` / `act`: the touch controls down the side (the web page's, for a touchscreen by the decks): the super
//!   overrides over every light taking part (blackout, strobe, a colour, all on, fade, patterns, heads, fog) and the
//!   Auto DJ's new look.
//!
//! The timeline along the bottom is `Engine::wave` (the desktop's `autodj::wave_board`, the web's `wave` messages).

use crate::autodj::activity::Kind;
use crate::autodj::{LookKind, Mode};
use crate::engine::Engine;
use crate::fixture::ChannelRole;
use crate::music::{Heard, Section};
use crate::super_override::{self as so, colour_name, ColourFx, Dance, LightFx, COLOURS};
use crate::view3d::Cam;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};
use std::sync::Mutex;

pub type Rgb = [u8; 3];

/// The page's colours (it is always dark: it is a light show).
pub mod colours {
    use super::Rgb;
    pub const PAGE: Rgb = [0x05, 0x08, 0x10];
    pub const CARD: Rgb = [0x0C, 0x13, 0x22];
    pub const EDGE: Rgb = [0x1C, 0x28, 0x3D];
    pub const TEXT: Rgb = [0xEE, 0xF3, 0xFA];
    pub const DIM: Rgb = [0x8A, 0x9B, 0xB4];
    pub const FAINT: Rgb = [0x4E, 0x5D, 0x75];
    pub const TRACK: Rgb = [0x18, 0x22, 0x36];
    pub const CYAN: Rgb = [0x3F, 0xD0, 0xF0];
    pub const PINK: Rgb = [0xFF, 0x3D, 0x8B];
    pub const AMBER: Rgb = [0xFF, 0xC4, 0x3C];
    pub const GREEN: Rgb = [0x2E, 0xC0, 0x6A];
    pub const LIVE: Rgb = [0xFF, 0x3B, 0x30];
    pub const TALK: Rgb = [0x96, 0x78, 0xFF];
    pub const AI: Rgb = [0xB0, 0x7C, 0xFF];
    /// The song strip's quiet parts (they go pink as they get bigger).
    pub const CALM_PART: Rgb = [0x2B, 0x5C, 0xD8];
    /// The waveform's lows / mids / highs (as the timeline colours them).
    pub const BANDS: [(&str, Rgb); 3] = [("Lows", [255, 50, 140]), ("Mids", [255, 196, 60]), ("Highs", [40, 214, 255])];
}
use colours::*;

// ----------------------------------------------------------------- the camera

/// A place the camera films the room from: round it (`yaw`, 0 = from the back), how high (`pitch`), how near (`zoom`)
/// and how fast it circles while it stays there (radians a second).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Shot {
    pub name: &'static str,
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub spin: f32,
}

pub const SHOTS: [Shot; 7] = [
    Shot { name: "From the back of the room", yaw: 0.0, pitch: 0.42, zoom: 0.95, spin: 0.035 },
    Shot { name: "From the dance floor", yaw: 0.35, pitch: 0.1, zoom: 0.78, spin: 0.05 },
    Shot { name: "From the side", yaw: -1.45, pitch: 0.3, zoom: 0.88, spin: -0.04 },
    Shot { name: "From above", yaw: 0.6, pitch: 1.2, zoom: 0.95, spin: 0.06 },
    Shot { name: "From the corner", yaw: -0.75, pitch: 0.5, zoom: 0.85, spin: 0.045 },
    Shot { name: "From the front", yaw: 2.8, pitch: 0.34, zoom: 0.92, spin: -0.035 },
    Shot { name: "Close up", yaw: 0.9, pitch: 0.3, zoom: 0.82, spin: 0.06 },
];
/// The shot the drop cuts to.
pub const DROP_SHOT: usize = 6;
/// How long a shot stays (seconds), and at least how long before a new look moves the camera on.
pub const SHOT_SECS: f32 = 14.0;
pub const SHOT_MIN: f32 = 7.0;
/// How long the camera glides to the next shot (seconds); the drop is a quick move, a change by hand in between.
pub const GLIDE: f32 = 3.5;
pub const GLIDE_DROP: f32 = 0.9;
pub const GLIDE_HAND: f32 = 1.6;
/// How much the camera pushes in on the beat (times the beat's flash and the energy).
pub const PUSH: f32 = 0.018;

/// Where the camera is: the shot it films, where it was when that started, when (the viewer's own clock, seconds) and
/// how long it glides there. Each viewer has its own (the desktop's screen, each web page).
#[derive(Debug, Clone, Default)]
pub struct Director {
    pub shot: usize,
    pub from: Cam,
    pub since: f64,
    pub glide: f32,
    cam: Cam,
    /// The look and the drops seen last (a new one moves the camera).
    seen_look: u64,
    seen_drops: u32,
    /// Cuts so far (a web page knows a new shot by it).
    pub cuts: u32,
}

impl Director {
    /// Film shot `to` from where the camera is now.
    pub fn cut(&mut self, t: f64, to: usize, glide: f32) {
        self.from = self.cam;
        self.shot = to % SHOTS.len();
        self.since = t;
        self.glide = glide;
        self.cuts += 1;
    }

    /// The arrow keys: the next (`by` 1) or the last (-1) shot, by hand.
    pub fn step(&mut self, t: f64, by: i32) {
        let n = SHOTS.len() as i32;
        let to = (self.shot as i32 + by).rem_euclid(n) as usize;
        self.cut(t, to, GLIDE_HAND);
    }

    /// Moves the camera on when it is time (`t`: the viewer's clock, seconds): the shot changes after a while, on a new
    /// look (not too often) and on the drop.
    pub fn follow(&mut self, e: &Engine, t: f64) {
        let a = &e.autodj;
        if self.glide <= 0.0 {
            // the first frame: start at the first shot
            self.cam = shot_cam(0, 0.0);
            self.cut(t, 0, 0.01);
            self.seen_look = a.look.seed;
            self.seen_drops = a.drops;
        }
        let age = (t - self.since) as f32;
        if a.drops != self.seen_drops && a.playing() {
            self.cut(t, DROP_SHOT, GLIDE_DROP);
        } else if age > SHOT_SECS || (a.look.seed != self.seen_look && age > SHOT_MIN && a.playing()) {
            // three on each time: every shot comes round, never two neighbours in a row
            self.cut(t, self.shot + 3, GLIDE);
        }
        self.seen_drops = a.drops;
        self.seen_look = a.look.seed;
        self.cam = self.at(t);
    }

    /// Where the camera is at `t` (without the push on the beat): it glides from where it was to the shot, which
    /// circles slowly while it stays.
    pub fn at(&self, t: f64) -> Cam {
        glide(self.from, self.shot, (t - self.since) as f32, self.glide)
    }

    /// `follow`, then where the camera is this frame, pushed in a little on each beat.
    pub fn direct(&mut self, e: &Engine, t: f64) -> Cam {
        self.follow(e, t);
        let mut cam = self.cam;
        if e.autodj.playing() {
            cam.zoom *= 1.0 - PUSH * beat_flash(e) * (0.4 + e.autodj.energy);
        }
        cam
    }
}

/// Shot `i` `age` seconds after the camera got there (it circles).
pub fn shot_cam(i: usize, age: f32) -> Cam {
    let s = &SHOTS[i % SHOTS.len()];
    Cam { yaw: s.yaw + s.spin * age, pitch: s.pitch, zoom: s.zoom, look: [0.0; 2] }
}

/// From `from` to shot `shot`, `age` seconds into a glide of `glide` seconds.
pub fn glide(from: Cam, shot: usize, age: f32, glide: f32) -> Cam {
    let goal = shot_cam(shot, age);
    let k = smooth(age / glide.max(1e-3));
    Cam { yaw: from.yaw + wrap(goal.yaw - from.yaw) * k, pitch: from.pitch + (goal.pitch - from.pitch) * k, zoom: from.zoom + (goal.zoom - from.zoom) * k, look: [0.0; 2] }
}

/// An angle between -π and π (the camera goes round the short way).
pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

pub fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// 1 on the beat, fading to 0 before the next (0 while the Auto DJ isn't playing).
pub fn beat_flash(e: &Engine) -> f32 {
    if !e.autodj.playing() {
        return 0.0;
    }
    flash_at(e.autodj.beats)
}

/// The beat's flash `beats` into the beat clock.
pub fn flash_at(beats: f64) -> f32 {
    (-6.0 * (beats - beats.floor())).exp() as f32
}

/// Lows / mids / highs as drawn: they rise at once and fall slowly (`dt` seconds since the last frame).
pub fn smooth_levels(was: [f32; 3], now: [f32; 3], dt: f32) -> [f32; 3] {
    // 0.92 a frame at 60 frames a second
    let keep = 0.92f32.powf(dt.clamp(0.0, 0.5) * 60.0);
    let mut out = [0.0; 3];
    for i in 0..3 {
        out[i] = if now[i] > was[i] { now[i] } else { was[i] * keep + now[i] * (1.0 - keep) };
    }
    out
}

// ----------------------------------------------------------------- the location and on air

/// The location's name (the desktop says which file is open; the web server shows it too).
static LOCATION: Mutex<String> = Mutex::new(String::new());
/// When the Auto DJ was seen to start (engine clock), for "On air".
static ON_AIR: Mutex<Option<f64>> = Mutex::new(None);

pub fn set_location(name: &str) {
    let mut l = LOCATION.lock().unwrap();
    if *l != name {
        *l = name.to_string();
    }
}

pub fn location() -> String {
    LOCATION.lock().unwrap().clone()
}

/// How long the Auto DJ has been on (seconds), counted from when a big screen first saw it on.
fn on_air(e: &Engine) -> Option<f64> {
    let mut s = ON_AIR.lock().unwrap();
    match (e.autodj.on, *s) {
        (true, None) => *s = Some(e.clock()),
        (false, Some(_)) => *s = None,
        _ => {}
    }
    s.map(|at| (e.clock() - at).max(0.0))
}

// ----------------------------------------------------------------- the board

/// A rounded label with a coloured dot.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pill {
    pub text: String,
    pub colour: Rgb,
    pub lit: bool,
}

fn pill(text: &str, colour: Rgb, lit: bool) -> Pill {
    Pill { text: text.to_string(), colour, lit }
}

/// The top bar: MothDMX and the location on the left, the song in the middle, on air on the right.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Top {
    /// "Auto DJ · Home".
    pub line: String,
    /// Seconds on air (None: the Auto DJ is off).
    pub on_air: Option<f64>,
    /// "On air" or "Paused".
    pub air: &'static str,
    /// The song: "Now playing" / "Paused", the title, and the artist with what is known of it.
    pub song: Option<TopSong>,
    /// Without a song: what it is doing.
    pub idle: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TopSong {
    pub caption: &'static str,
    pub title: String,
    pub sub: String,
}

/// The look over the stage.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LookInfo {
    pub name: String,
    /// Its colours (none for a kept moment) and what they do ("two colours").
    pub palette: Vec<Rgb>,
    pub colours: String,
    /// "Kept moment", "Designed by AI", "Your moment".
    pub tags: Vec<Pill>,
    /// Why it was chosen.
    pub why: String,
}

/// The big moments in the middle of the stage.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind")]
pub enum Moment {
    /// The drop: a white flash and "DROP", `since` beats ago (0-4).
    Drop { since: f32 },
    /// Getting ready for the drop: the beat of the bar it is on.
    Ready { beat: u8 },
    /// Building up: how far (0-1).
    Riser { fill: f32 },
    /// A short moment (Blackout hit, wall wash, lightning): its name, fading (1 → 0).
    Flash { name: &'static str, k: f32 },
}

/// The tempo, the four beats of the bar and the energy dial.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Tempo {
    /// "128", or "--".
    pub bpm: String,
    /// The beat of the bar it is on (0-3).
    pub beat: u8,
    /// "double speed" / "half speed".
    pub note: &'static str,
    /// 0-1 (0 when off), and in a word ("energy" when there is none).
    pub energy: f32,
    pub word: &'static str,
}

/// What it listens to and what it hears.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Listen {
    pub source: String,
    /// Music / Talking / Quiet, the one it hears lit.
    pub heard: Vec<Pill>,
    /// Lows / mids / highs now (shares of what it hears times how loud; `smooth_levels` for drawing).
    pub levels: [f32; 3],
}

/// A part of the song on its strip.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    pub name: String,
    pub at: f64,
    /// Where it ends (the next part, or the song's end).
    pub end: f64,
    pub energy: f32,
    pub now: bool,
}

/// The song's parts with where it is now, and what comes next.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SongCard {
    /// "1:23 / 3:45" at the top right.
    pub time: String,
    /// The parts (empty: it follows the music by ear) on a strip `length` seconds long, and where it is (seconds).
    pub parts: Vec<Part>,
    pub length: f64,
    pub at: Option<f64>,
    /// "Now: Chorus".
    pub now: String,
    /// "Drop in 0:12" (pink, pulsing in the last 10 s: `drop_soon`) or "Breakdown in 0:30".
    pub next: String,
    pub next_is_drop: bool,
    pub drop_soon: bool,
    /// Where the parts come from.
    pub from: &'static str,
    /// Without parts: what it does instead, the part it hears and for how long, the drops so far, the plan's summary.
    pub line: &'static str,
    pub heard: Option<Pill>,
    pub heard_for: String,
    pub drops: String,
    pub summary: String,
}

/// One step the AI took.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AiStep {
    pub colour: Rgb,
    pub text: String,
    pub why: String,
    /// "0:42 ago".
    pub ago: String,
}

/// What the AI does for the show: now, and its last steps.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AiCard {
    /// "3 calls · 4.2k tokens".
    pub totals: String,
    /// What it is doing now (three dots taking turns before it).
    pub now: Option<String>,
    /// No AI set up and nothing done: every look is designed here.
    pub none: bool,
    /// What it does in between.
    pub idle: String,
    pub steps: Vec<AiStep>,
}

/// Everything round the stage, in words and numbers.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Board {
    pub on: bool,
    pub playing: bool,
    pub paused: bool,
    /// How big the music is (0 when off).
    pub energy: f32,
    /// The look's colours, or cyan and pink (the page glows in them).
    pub palette: Vec<Rgb>,
    pub top: Top,
    /// The look (while on), what it hears and the part of the song it hears (pills at the top right of the stage).
    pub look: Option<LookInfo>,
    pub hears: Option<Pill>,
    pub section: Option<Pill>,
    pub moment: Option<Moment>,
    /// Small along the bottom of the stage: the lights, looks played and drops.
    pub totals: String,
    pub tempo: Tempo,
    pub listen: Listen,
    pub song: SongCard,
    pub ai: AiCard,
}

pub fn mmss(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

pub fn tokens_words(n: u64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1e6),
        n if n >= 10_000 => format!("{}k", n / 1000),
        n if n >= 1000 => format!("{:.1}k", n as f64 / 1000.0),
        n => n.to_string(),
    }
}

impl Board {
    pub fn of(e: &Engine) -> Board {
        let a = &e.autodj;
        let palette = if a.on && !a.look.palette.is_empty() { a.look.palette.clone() } else { vec![CYAN, PINK] };
        Board {
            on: a.on,
            playing: a.playing(),
            paused: a.paused,
            energy: if a.on { a.energy.clamp(0.0, 1.0) } else { 0.0 },
            palette,
            top: top(e),
            look: look(e),
            hears: a.on.then(|| hears(e)),
            section: (a.on && e.hearing_live() && a.mode == Mode::Music && e.hearing.section != Section::Groove).then(|| {
                let s = e.hearing.section;
                pill(s.name(), if s == Section::BuildUp { AMBER } else { CYAN }, true)
            }),
            moment: a.on.then(|| moment(e)).flatten(),
            totals: totals(e),
            tempo: tempo(e),
            listen: listen(e),
            song: song(e),
            ai: ai(e),
        }
    }
}

fn top(e: &Engine) -> Top {
    let a = &e.autodj;
    let location = location();
    let song = a.song.as_ref().filter(|s| !s.title.trim().is_empty()).map(|s| {
        let mut sub = s.artist.clone();
        let more = a.info.as_ref().map(|i| i.words()).filter(|w| !w.is_empty()).or_else(|| {
            a.plan.as_ref().map(|p| [p.genre.as_str(), p.mood.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" · "))
        });
        if let Some(more) = more.filter(|m| !m.is_empty()) {
            if !sub.is_empty() {
                sub.push_str("   ·   ");
            }
            sub.push_str(&more);
        }
        TopSong { caption: if s.playing { "Now playing" } else { "Paused" }, title: s.title.clone(), sub }
    });
    Top {
        line: if location.is_empty() { "Auto DJ".to_string() } else { format!("Auto DJ  ·  {location}") },
        on_air: on_air(e),
        air: if a.paused { "Paused" } else { "On air" },
        song,
        idle: match (a.on, a.mode) {
            (false, _) => "Lights by MothDMX",
            (true, _) if a.paused => "Paused: the lights follow the show",
            (true, Mode::Music) => "Dancing to the music",
            (true, Mode::Talk) => "Someone's talking",
            (true, Mode::Quiet) => "Waiting for the music",
            (true, Mode::Waiting) => "Tap the beat to play",
        },
    }
}

fn look(e: &Engine) -> Option<LookInfo> {
    let a = &e.autodj;
    if !a.on {
        return None;
    }
    let look = &a.look;
    let kept = a.kept_now().and_then(|(q, _)| e.show.sequences.get(q)).map(|q| q.name.clone());
    let mut tags = Vec::new();
    if kept.is_some() {
        tags.push(pill("Kept moment", AMBER, true));
    } else {
        if look.from_ai {
            tags.push(pill("Designed by AI", AI, true));
        }
        if look.remembered.is_some() {
            tags.push(pill("Your moment", PINK, true));
        }
    }
    let why = if kept.is_none() && look.kind == LookKind::Show { a.why_note.trim().to_string() } else { String::new() };
    Some(LookInfo {
        palette: if kept.is_none() { look.palette.clone() } else { Vec::new() },
        colours: if kept.is_none() { look.colours_text().to_string() } else { String::new() },
        name: kept.unwrap_or_else(|| look.name()),
        tags,
        why,
    })
}

/// What it hears, at the top right of the stage.
fn hears(e: &Engine) -> Pill {
    let a = &e.autodj;
    let (txt, col) = match (a.paused, a.mode) {
        (true, _) => ("Paused", DIM),
        (false, Mode::Music) => ("Music", GREEN),
        (false, Mode::Talk) => ("Someone's talking", TALK),
        (false, Mode::Quiet) => ("Quiet", DIM),
        (false, Mode::Waiting) => ("Not listening", DIM),
    };
    pill(txt, col, true)
}

fn moment(e: &Engine) -> Option<Moment> {
    let a = &e.autodj;
    let since = (a.beats - a.look.start).max(0.0) as f32;
    match a.look.kind {
        LookKind::Blast if since < 4.0 => Some(Moment::Drop { since }),
        LookKind::Ready => Some(Moment::Ready { beat: a.bar_beats().rem_euclid(4.0) as u8 }),
        LookKind::Riser => Some(Moment::Riser { fill: (since / 16.0).clamp(0.0, 1.0) }),
        k @ (LookKind::Blackout | LookKind::Lightning | LookKind::WallWash) if since < 8.0 => Some(Moment::Flash { name: k.name(), k: (1.0 - since / 8.0).clamp(0.0, 1.0) }),
        _ => None,
    }
}

fn totals(e: &Engine) -> String {
    let a = &e.autodj;
    let n = e.show.patch.len();
    let heads = e.show.patch.iter().filter(|f| e.show.def_of(f).body().moves()).count();
    let mut s = plural(n, "light");
    if heads > 0 {
        s.push_str(&format!("  ·  {}", plural(heads, "moving head")));
    }
    if a.on {
        s.push_str(&format!("  ·  {} looks played  ·  {}", a.looks_played, plural(a.drops as usize, "drop")));
    }
    s
}

fn tempo(e: &Engine) -> Tempo {
    let a = &e.autodj;
    let v = if a.on { a.energy.clamp(0.0, 1.0) } else { 0.0 };
    Tempo {
        bpm: if a.on && a.bpm > 0.0 { format!("{}", (a.bpm * a.tempo_mul).round()) } else { "--".into() },
        beat: a.bar_beats().rem_euclid(4.0) as u8,
        note: match a.tempo_mul {
            m if !a.on || m == 1.0 => "",
            m if m > 1.0 => "double speed",
            _ => "half speed",
        },
        energy: v,
        word: match v {
            x if x < 0.01 => "energy",
            x if x < 0.35 => "calm",
            x if x < 0.6 => "groove",
            x if x < 0.85 => "big",
            _ => "peak",
        },
    }
}

/// Lows / mids / highs now.
pub fn levels(e: &Engine) -> [f32; 3] {
    match e.wave.slices.back().filter(|s| e.hearing_live() && e.clock() - s.at < 0.5) {
        Some(s) => {
            let lvl = e.hearing.level.clamp(0.0, 1.0);
            [s.col.low, s.col.mid, s.col.high].map(|v| (v * 2.2).min(1.0) * lvl)
        }
        None => [0.0; 3],
    }
}

fn listen(e: &Engine) -> Listen {
    let live = e.hearing_live();
    let heard = e.hearing.heard;
    Listen {
        source: match &e.listening {
            Some(s) if live => s.clone(),
            _ => "Not listening".into(),
        },
        heard: [("Music", Heard::Music, GREEN), ("Talking", Heard::Talk, TALK), ("Quiet", Heard::Quiet, DIM)]
            .into_iter()
            .map(|(name, h, col)| pill(name, col, live && heard == h))
            .collect(),
        levels: levels(e),
    }
}

fn song(e: &Engine) -> SongCard {
    let a = &e.autodj;
    let clock = e.clock();
    let at = a.song_seconds(clock);
    let length = a.song.as_ref().and_then(|s| s.duration).or(a.plan.as_ref().and_then(|p| p.duration)).map(|l| l as f64);
    let mut c = SongCard {
        time: match (at, length) {
            (Some(t), Some(l)) => format!("{} / {}", mmss(t), mmss(l)),
            (Some(t), None) => mmss(t),
            _ => String::new(),
        },
        at,
        ..Default::default()
    };
    let Some(parts) = a.parts().filter(|p| !p.is_empty()) else {
        c.line = match (&a.song, a.on) {
            (_, false) => "Plays when the Auto DJ is on",
            (Some(_), true) if a.plan.is_some() => "It follows the song by ear: its parts show once it has heard it",
            (Some(_), true) => "Learning the song's shape as it plays",
            (None, true) => "Following the music by ear: beats, build-ups and drops",
        };
        // where it is in the music by ear: the part it hears and for how long
        if a.on && e.hearing_live() && e.hearing.heard == Heard::Music {
            let h = &e.hearing;
            let (word, col) = match h.section {
                Section::Groove => ("Groove", GREEN),
                Section::BuildUp => ("Building up", AMBER),
                Section::Breakdown => ("Breakdown", CYAN),
            };
            c.heard = Some(pill(word, col, true));
            if h.section_secs >= 1.0 {
                c.heard_for = format!("for {}", mmss(h.section_secs as f64));
            }
            if a.drops > 0 {
                c.drops = format!("{} so far", plural(a.drops as usize, "drop"));
            }
        }
        c.summary = a.plan.as_ref().map(|p| p.summary.clone()).unwrap_or_default();
        return c;
    };
    let end = length.unwrap_or(0.0).max(parts.last().map(|p| p.at as f64 + 30.0).unwrap_or(60.0));
    let now_part = a.section_now(clock).map(|s| s.0);
    c.parts = parts
        .iter()
        .enumerate()
        .map(|(k, p)| Part { name: p.part.clone(), at: p.at as f64, end: parts.get(k + 1).map(|n| n.at as f64).unwrap_or(end), energy: p.energy, now: now_part == Some(k) })
        .collect();
    c.length = end;
    if let Some((_, name, _)) = a.section_now(clock) {
        c.now = format!("Now: {name}");
    }
    if let Some(secs) = a.drop_in(clock) {
        c.next = format!("Drop in {}", mmss(secs as f64));
        c.next_is_drop = true;
        c.drop_soon = secs < 10.0;
    } else if let Some((secs, next)) = a.section_next(clock) {
        c.next = format!("{} in {}", next.part, mmss(secs as f64));
    }
    c.from = if a.parts_learned() { "Its shape learned by listening" } else { "Its parts from the AI's plan" };
    c
}

fn ai(e: &Engine) -> AiCard {
    let a = &e.autodj;
    let act = &a.activity;
    let ready = e.show.ai.as_ref().is_some_and(|x| x.ready());
    let now = crate::ai::now_secs();
    AiCard {
        totals: if act.calls > 0 { format!("{}  ·  {} tokens", plural(act.calls as usize, "call"), tokens_words(act.tokens_in + act.tokens_out)) } else { String::new() },
        now: act.now.as_ref().map(|(what, _)| what.clone()),
        none: act.now.is_none() && !ready && act.events.is_empty(),
        idle: if !a.live_note.is_empty() { a.live_note.clone() } else { "Listening, and designing looks for the room and the song".into() },
        steps: act
            .events
            .iter()
            .rev()
            .take(8)
            .map(|ev| AiStep {
                colour: match ev.kind {
                    Kind::Listen | Kind::Recognise => CYAN,
                    Kind::Plan => AI,
                    Kind::Show => GREEN,
                    Kind::Shape => AMBER,
                    Kind::Problem => LIVE,
                    Kind::Info => DIM,
                },
                text: ev.text.clone(),
                why: ev.why.clone(),
                ago: format!("{} ago", mmss(now - ev.at)),
            })
            .collect(),
    }
}

// ----------------------------------------------------------------- the touch controls

/// How a control is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Press {
    /// A tap turns it on or off.
    Tap,
    /// On while it is held down (fog).
    Hold,
    /// A tap turns it on or off; held down, it works while held (the strobe).
    TapOrHold,
    /// A tap opens its choices (`Controls::colours`, `light_fx`, `dances`).
    Menu,
}

/// Every picture the controls use (assets/art): the web serves these.
pub const PICTURES: [&str; 9] = ["ribbon-blackout", "quick-strobe", "icon-colour", "quick-full", "quick-off", "icon-effects", "icon-move", "quick-fog", "dj-drop"];

/// A button of the touch controls down the big screen's side: over every light taking part, whatever plays.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Control {
    /// Which it is: what a tap sends (`Act`), the choices a menu opens.
    pub key: &'static str,
    pub label: &'static str,
    /// Its picture (assets/art, without ".png").
    pub picture: &'static str,
    pub on: bool,
    /// Under the label: what it is doing ("Red", "6 a second") or what it does.
    pub detail: String,
    /// Its glow while on (the colour button: the colour picked).
    pub tint: Rgb,
    pub press: Press,
}

/// One of a menu's choices.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    /// What a tap sends: the pattern as `Act` names it ("Rainbow", "Chase", "Circle"), or the colour's name.
    pub id: String,
    pub name: &'static str,
    pub tip: &'static str,
    /// A colour's colour.
    pub rgb: Option<Rgb>,
    pub on: bool,
}

/// The touch controls: their buttons, the menus' choices and what is on.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Controls {
    pub buttons: Vec<Control>,
    /// The colours the lights taking part can make (one on every light).
    pub colours: Vec<Choice>,
    /// Colours that move.
    pub colour_fx: Vec<Choice>,
    /// Lights taking turns.
    pub light_fx: Vec<Choice>,
    /// Moving heads dancing.
    pub dances: Vec<Choice>,
    /// How fast the patterns go: "120 a minute", "With the music: 128 a minute".
    pub speed: String,
    /// The Auto DJ plays to a tempo: the patterns can go with it.
    pub music: bool,
    /// They go with it now.
    pub with_music: bool,
    /// What is on, in words (empty: nothing to let go of).
    pub on: Vec<String>,
    /// The lights they work on: "All 10 lights", "8 of 10 lights".
    pub lights: String,
}

/// A pattern's name as `Act` takes it ("Rainbow", "CanCan").
fn act_name<T: Serialize>(x: T) -> String {
    serde_json::to_value(x).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

impl Controls {
    pub fn of(e: &Engine) -> Controls {
        let s = &e.super_override;
        let ids = s.lights(&e.show);
        let defs: Vec<_> = ids.iter().filter_map(|id| e.show.fixture(*id)).map(|f| e.show.def_of(f)).collect();
        let colour_lights = defs.iter().any(|d| so::has_colour(d));
        let movers = defs.iter().any(|d| so::moves(d));
        let fog = e.show.patch.iter().any(|f| e.show.def_of(f).find(ChannelRole::Fog).is_some());
        let mut buttons = vec![Control {
            key: "blackout",
            label: "Blackout",
            picture: "ribbon-blackout",
            on: e.blackout,
            detail: if e.blackout { "Lights out" } else { "All dark" }.into(),
            tint: LIVE,
            press: Press::Tap,
        }];
        let strobing = s.strobing();
        buttons.push(Control {
            key: "strobe",
            label: "Strobe",
            picture: "quick-strobe",
            on: strobing,
            detail: if strobing { format!("{} a second", (s.strobe_hz * 10.0).round() / 10.0) } else { "Tap or hold".into() },
            tint: [0xFF, 0xF4, 0xD6],
            press: Press::TapOrHold,
        });
        if colour_lights {
            let (on, detail, tint) = match (s.colour, s.colour_fx) {
                (Some(c), _) => (true, colour_name(c).unwrap_or("One colour").to_string(), c),
                (None, Some(fx)) => (true, fx.name().to_string(), PINK),
                _ => (false, "Their own".to_string(), PINK),
            };
            buttons.push(Control { key: "colour", label: "Colour", picture: "icon-colour", on, detail, tint, press: Press::Menu });
        }
        buttons.push(Control {
            key: "all_on",
            label: "All on",
            picture: "quick-full",
            on: s.level.is_some(),
            detail: match s.level {
                Some(255) => "Full".into(),
                Some(l) => format!("At {}%", (l as u32 * 100 + 127) / 255),
                None => "Every light up".into(),
            },
            tint: AMBER,
            press: Press::Tap,
        });
        let out = s.fade_to < 1.0;
        buttons.push(Control {
            key: "fade",
            label: if out { "Fade in" } else { "Fade out" },
            picture: "quick-off",
            on: s.fading(),
            detail: match (out, s.fade <= 0.0, s.fading()) {
                (true, true, _) => "Faded out".into(),
                (true, false, _) => "Fading out".into(),
                (false, _, true) => "Fading in".into(),
                _ => format!("Over {} s", (s.fade_secs * 10.0).round() / 10.0),
            },
            tint: CALM_PART,
            press: Press::Tap,
        });
        buttons.push(Control {
            key: "lights",
            label: "Patterns",
            picture: "icon-effects",
            on: s.light_fx.is_some(),
            detail: s.light_fx.map_or("Take turns", |f| f.name()).into(),
            tint: CYAN,
            press: Press::Menu,
        });
        if movers {
            buttons.push(Control {
                key: "dance",
                label: "Heads",
                picture: "icon-move",
                on: s.dance.is_some(),
                detail: s.dance.map_or("Dance", |d| d.name()).into(),
                tint: CYAN,
                press: Press::Menu,
            });
        }
        if fog {
            buttons.push(Control { key: "fog", label: "Fog", picture: "quick-fog", on: e.fog, detail: "Hold".into(), tint: [0xC8, 0xD2, 0xE1], press: Press::Hold });
        }
        if e.autodj.on {
            buttons.push(Control { key: "next", label: "New look", picture: "dj-drop", on: false, detail: "Change it up".into(), tint: PINK, press: Press::Tap });
        }
        let music = e.autodj.playing();
        let with_music = music && s.with_music;
        let bpm = s.bpm.round();
        let mut on: Vec<String> = Vec::new();
        if e.blackout {
            on.push("Blackout".into());
        }
        on.extend(s.parts().into_iter().map(|(_, t)| t));
        if e.fog {
            on.push("Fog".into());
        }
        let n = e.show.patch.len();
        Controls {
            buttons,
            colours: COLOURS
                .iter()
                .filter(|(_, c)| defs.iter().any(|d| so::makes_colour(d, *c)))
                .map(|(name, c)| Choice { id: name.to_string(), name: *name, tip: "", rgb: Some(*c), on: s.colour == Some(*c) })
                .collect(),
            colour_fx: ColourFx::ALL.iter().map(|f| Choice { id: act_name(f), name: f.name(), tip: f.tip(), rgb: None, on: s.colour_fx == Some(*f) }).collect(),
            light_fx: LightFx::ALL.iter().map(|f| Choice { id: act_name(f), name: f.name(), tip: f.tip(), rgb: None, on: s.light_fx == Some(*f) }).collect(),
            dances: if movers { Dance::ALL.iter().map(|f| Choice { id: act_name(f), name: f.name(), tip: f.tip(), rgb: None, on: s.dance == Some(*f) }).collect() } else { Vec::new() },
            speed: if with_music { format!("With the music: {bpm} a minute") } else { format!("{bpm} a minute") },
            music,
            with_music,
            on,
            lights: match (ids.len(), n) {
                (1, 1) => "The light".into(),
                (k, n) if k == n => format!("All {n} lights"),
                (k, n) => format!("{k} of {}", plural(n, "light")),
            },
        }
    }
}

/// A touch on the controls (the page sends `{"ctl": "strobe"}`, `{"ctl": "colour", "rgb": [255, 0, 0]}`...).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "ctl", rename_all = "snake_case")]
pub enum Act {
    Blackout,
    /// The strobe on, or off.
    Strobe,
    /// Strobe while held down.
    Hold { on: bool },
    /// Every light on, or back to the show.
    AllOn,
    /// Fade every light out, or back in.
    Fade,
    /// One colour on every light (the same again, or none: their own colours, and moving colours stop).
    Colour { rgb: Option<Rgb> },
    /// Colours that move (the same again: off).
    Colours { fx: ColourFx },
    /// Lights taking turns (the same again, or none: off).
    Lights { fx: Option<LightFx> },
    /// Moving heads dancing (the same again, or none: off).
    Dance { fx: Option<Dance> },
    /// Fog while held down.
    Fog { on: bool },
    /// Tap the patterns' speed.
    Tap,
    /// The patterns' speed (beats a minute).
    Speed { bpm: f32 },
    /// The patterns go with the music.
    Music,
    /// The Auto DJ: a new look now.
    Next,
    /// Let go of everything, the blackout too.
    Release,
}

/// Do what a touch on the controls says. A colour or a pattern picked when nothing plays turns every light on too
/// (they would be dark), and patterns started while the Auto DJ plays go with the music.
pub fn act(e: &mut Engine, a: Act) {
    let clock = e.clock();
    let had_patterns = e.super_override.patterns();
    let mut light_up = false;
    let s = &mut e.super_override;
    match a {
        Act::Blackout => e.blackout = !e.blackout,
        Act::Strobe => s.strobe = !s.strobe,
        Act::Hold { on } => s.strobe_held = on,
        Act::AllOn => s.level = if s.level.is_some() { None } else { Some(255) },
        Act::Fade => {
            let out = s.fade_to >= 1.0;
            s.fade(out);
        }
        Act::Colour { rgb } => {
            let c = rgb.filter(|c| s.colour != Some(*c));
            s.set_colour(c);
            if c.is_none() {
                s.colour_fx = None;
            }
            light_up = c.is_some();
        }
        Act::Colours { fx } => {
            let fx = Some(fx).filter(|f| s.colour_fx != Some(*f));
            s.set_colour_fx(fx);
            light_up = fx.is_some();
        }
        Act::Lights { fx } => s.light_fx = fx.filter(|f| s.light_fx != Some(*f)),
        Act::Dance { fx } => {
            s.dance = fx.filter(|f| s.dance != Some(*f));
            light_up = s.dance.is_some();
        }
        Act::Fog { on } => e.fog = on,
        Act::Tap => s.tap(clock),
        Act::Speed { bpm } => s.set_bpm(bpm, clock),
        Act::Music => s.with_music = true,
        Act::Next => {
            if e.autodj.on {
                e.autodj_next();
            }
        }
        Act::Release => e.release_super(),
    }
    if light_up {
        e.super_light_up();
    }
    let s = &mut e.super_override;
    if !had_patterns && s.patterns() && e.autodj.playing() {
        s.with_music = true;
    }
    if s.with_music && e.autodj.playing() {
        s.follow(e.autodj.bpm, e.autodj.beats, clock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The camera goes round the short way, cuts on the drop and every shot comes round.
    #[test]
    fn the_camera_moves_between_shots() {
        assert!((wrap(TAU - 0.1) + 0.1).abs() < 1e-5);
        assert!((wrap(-PI - 0.2) - (PI - 0.2)).abs() < 1e-5);
        let mut seen = std::collections::HashSet::new();
        let mut s = 0;
        for _ in 0..SHOTS.len() {
            seen.insert(s);
            s = (s + 3) % SHOTS.len();
        }
        assert_eq!(seen.len(), SHOTS.len());
        let e = Engine::new(Default::default());
        let mut b = Director::default();
        let c0 = b.direct(&e, 10.0);
        assert_eq!(b.shot, 0);
        assert!((c0.pitch - SHOTS[0].pitch).abs() < 1e-3);
        // a while later: the next shot, glided to
        b.direct(&e, 10.0 + SHOT_SECS as f64 + 0.1);
        assert_eq!(b.shot, 3);
        let there = b.direct(&e, 10.0 + SHOT_SECS as f64 + 0.1 + GLIDE as f64 + 0.01);
        assert!((there.pitch - SHOTS[3].pitch).abs() < 1e-3);
        // by hand, round the end
        b.step(40.0, -1);
        assert_eq!(b.shot, 2);
        let cuts = b.cuts;
        // the drop cuts to the close shot (while it plays)
        let mut e = e;
        e.autodj.on = true;
        e.autodj.drops += 1;
        b.direct(&e, 41.0);
        assert_eq!(b.shot, DROP_SHOT);
        assert_eq!(b.cuts, cuts + 1);
    }

    /// The levels rise at once and fall slowly, the same at any frame rate.
    #[test]
    fn levels_fall_slowly() {
        let up = smooth_levels([0.1; 3], [0.8, 0.0, 0.5], 1.0 / 60.0);
        assert_eq!(up[0], 0.8);
        assert!((up[1] - 0.092).abs() < 1e-3);
        let two = smooth_levels(smooth_levels([1.0; 3], [0.0; 3], 1.0 / 60.0), [0.0; 3], 1.0 / 60.0);
        let one = smooth_levels([1.0; 3], [0.0; 3], 2.0 / 60.0);
        assert!((two[0] - one[0]).abs() < 1e-4);
    }

    /// The board says what is going on, off and on.
    #[test]
    fn the_board_in_words() {
        let mut e = Engine::new(Default::default());
        let b = Board::of(&e);
        assert!(!b.on && b.look.is_none() && b.moment.is_none());
        assert_eq!(b.top.idle, "Lights by MothDMX");
        assert_eq!(b.tempo.bpm, "--");
        assert_eq!(b.song.line, "Plays when the Auto DJ is on");
        assert_eq!(b.totals, "0 lights");
        e.start_autodj();
        e.tick(0.05);
        let b = Board::of(&e);
        assert!(b.on);
        assert!(b.look.is_some());
        assert!(b.top.on_air.is_some());
        assert_eq!(b.listen.heard.len(), 3);
        assert!(b.totals.contains("looks played"));
        assert_eq!(mmss(3725.0), "1:02:05");
        assert_eq!(tokens_words(4200), "4.2k");
    }

    /// The touch controls: the buttons this rig has, and what a touch does.
    #[test]
    fn the_touch_controls() {
        use crate::fixture::FixtureDef;
        use crate::show::Show;
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_rgb());
        show.patch_fixtures(d, 3, 0, Some(1));
        let mut e = Engine::new(show);
        let c = Controls::of(&e);
        let keys: Vec<_> = c.buttons.iter().map(|b| b.key).collect();
        assert_eq!(keys, ["blackout", "strobe", "colour", "all_on", "fade", "lights"], "no heads, no fog, the Auto DJ off");
        assert!(c.dances.is_empty() && c.on.is_empty() && !c.music);
        assert_eq!(c.lights, "All 3 lights");
        assert_eq!(c.colours.len(), COLOURS.len());
        assert_eq!(c.light_fx[4].id, "CanCan", "as `Act` takes it");
        assert!(c.buttons.iter().all(|b| PICTURES.contains(&b.picture)));
        // a colour on a dark rig turns every light on too; the same colour again: their own colours
        act(&mut e, serde_json::from_str(r#"{"ctl":"colour","rgb":[255,0,0]}"#).unwrap());
        assert_eq!(e.super_override.colour, Some([255, 0, 0]));
        assert_eq!(e.super_override.level, Some(255));
        let c = Controls::of(&e);
        let colour = c.buttons.iter().find(|b| b.key == "colour").unwrap();
        assert!(colour.on && colour.detail == "Red" && colour.tint == [255, 0, 0]);
        assert!(c.colours.iter().any(|x| x.on && x.name == "Red"));
        act(&mut e, Act::Colour { rgb: Some([255, 0, 0]) });
        assert_eq!(e.super_override.colour, None);
        act(&mut e, Act::Colours { fx: ColourFx::Rainbow });
        assert_eq!(e.super_override.colour_fx, Some(ColourFx::Rainbow));
        act(&mut e, Act::Colour { rgb: None });
        assert!(e.super_override.colour_fx.is_none(), "their own colours stop the moving ones");
        // the blackout and the strobe switch, holding flashes, Let go lets go of everything
        act(&mut e, serde_json::from_str(r#"{"ctl":"blackout"}"#).unwrap());
        act(&mut e, Act::Strobe);
        act(&mut e, serde_json::from_str(r#"{"ctl":"hold","on":true}"#).unwrap());
        assert!(e.blackout && e.super_override.strobe && e.super_override.strobe_held);
        assert_eq!(Controls::of(&e).on[0], "Blackout");
        act(&mut e, Act::Fade);
        assert_eq!(Controls::of(&e).buttons.iter().find(|b| b.key == "fade").unwrap().label, "Fade in");
        act(&mut e, Act::Release);
        assert!(!e.super_on());
        assert!(Controls::of(&e).on.is_empty());
        assert!(serde_json::from_str::<Act>(r#"{"ctl":"order"}"#).is_err());
    }

    /// Patterns started while the Auto DJ plays go with the music, on its beat, until a speed is set.
    #[test]
    fn patterns_go_with_the_music() {
        let mut e = Engine::new(Default::default());
        e.start_autodj();
        e.tick(0.05);
        act(&mut e, Act::Lights { fx: Some(LightFx::Chase) });
        assert!(e.super_override.with_music);
        for _ in 0..20 {
            e.tick(0.05);
        }
        let (a, s) = (&e.autodj, &e.super_override);
        assert_eq!(s.bpm, a.bpm.clamp(so::MIN_BPM, so::MAX_BPM));
        assert!((s.beats(e.clock()) - a.beats).abs() < 1e-6, "{} / {}", s.beats(e.clock()), a.beats);
        let c = Controls::of(&e);
        assert!(c.with_music && c.speed.starts_with("With the music"));
        assert!(c.buttons.iter().any(|b| b.key == "next"));
        assert!(c.buttons.iter().all(|b| PICTURES.contains(&b.picture)));
        act(&mut e, Act::Speed { bpm: 90.0 });
        assert!(!e.super_override.with_music);
        e.tick(0.05);
        assert_eq!(e.super_override.bpm, 90.0);
        // the same pattern again: off
        act(&mut e, Act::Lights { fx: Some(LightFx::Chase) });
        assert!(e.super_override.light_fx.is_none());
    }
}
