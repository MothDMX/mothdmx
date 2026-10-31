//! Super overrides: a few big controls that take over every light at once, whatever scene, show or override button is
//! playing: every light on (or fading out and back), a strobe that keeps every light in step, one colour for all, and
//! patterns that need no programming (lights taking turns, colours moving along the lights, moving heads dancing).
//! Blackout is the engine's own (`Engine::blackout`), so the toolbar and the remotes show it too.
//!
//! They sit on top of everything the user made (`Engine::compute`: after the user's own values and the external
//! override, before the master, blackout, keep-out areas and fog), are never recorded into scenes (`Engine::look` is
//! taken before them) and never saved: the show carries on underneath, so `release` goes straight back to it.
//!
//! Each light gets them the way it can: brightness through its dimmers (else its shutter, else its colour LEDs), colour
//! through its red / green / blue, its cyan / magenta / yellow or the nearest slot of its colour wheel, and the strobe in
//! step through its brightness (its own strobe channel is held steady meanwhile) or, when asked, with its own strobe.
//! Moving heads also get gobos (one for all, changing on the bar, shaking or turning), and every light that has them a
//! prism and a beam size (zoom, frost, iris), read from their DMX charts (`autodj::extras`).

use crate::autodj::extras;
use crate::effects::{self, rainbow, Effect, FxKind, FxStyle};
use crate::fixture::{is_open_slot, is_wheel_effect, ChannelRole as R, FixtureDef, PatchedFixture};
use crate::show::Show;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Fastest strobe in step (flashes a second): a flash needs a couple of DMX frames on and a couple off.
pub const MAX_HZ: f32 = 12.0;
pub const MIN_HZ: f32 = 1.0;
/// Speeds patterns can go at (beats per minute).
pub const MIN_BPM: f32 = 20.0;
pub const MAX_BPM: f32 = 300.0;
/// Longest flash of the strobe in step (seconds): short flashes, like a real strobe; half the time at high speeds.
const FLASH: f64 = 0.06;
/// Beats one round through the rainbow takes (two bars).
const RAINBOW_BEATS: f64 = 8.0;
/// Beats a gobo stays before the next one (a bar), and a breathing beam takes to go wide and back (two bars).
const GOBO_BEATS: f64 = 4.0;
const BREATHE_BEATS: f64 = 8.0;
/// Gobos offered to pick from (the wheels with more have them in "Change on the bar").
pub const MAX_GOBOS: usize = 12;
const WHITE: (u8, u8, u8) = (255, 255, 255);
/// Colour LEDs, in the order their values are written.
const LEDS: [R; 7] = [R::Red, R::Green, R::Blue, R::White, R::White2, R::Amber, R::Uv];

/// The colours to pick from. The first nine are the strong ones "Random colours" uses.
pub const COLOURS: [(&str, [u8; 3]); 12] = [
    ("Red", [255, 0, 0]),
    ("Orange", [255, 110, 0]),
    ("Yellow", [255, 210, 0]),
    ("Green", [0, 255, 0]),
    ("Cyan", [0, 255, 255]),
    ("Light blue", [60, 150, 255]),
    ("Blue", [0, 0, 255]),
    ("Purple", [130, 0, 255]),
    ("Magenta", [255, 0, 255]),
    ("Pink", [255, 0, 120]),
    ("Warm white", [255, 180, 100]),
    ("White", [255, 255, 255]),
];

/// The name of one of `COLOURS`.
pub fn colour_name(c: [u8; 3]) -> Option<&'static str> {
    COLOURS.iter().find(|x| x.1 == c).map(|x| x.0)
}

/// Lights taking turns being on (brightness).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LightFx {
    Pulse,
    Chase,
    Wave,
    Bounce,
    CanCan,
    Middle,
    Random,
}

impl LightFx {
    pub const ALL: [LightFx; 7] = [LightFx::Pulse, LightFx::Chase, LightFx::Wave, LightFx::Bounce, LightFx::CanCan, LightFx::Middle, LightFx::Random];

    pub fn name(self) -> &'static str {
        match self {
            LightFx::Pulse => "Pulse",
            LightFx::Chase => "Chase",
            LightFx::Wave => "Smooth wave",
            LightFx::Bounce => "Back and forth",
            LightFx::CanCan => "Can-can",
            LightFx::Middle => "From the middle",
            LightFx::Random => "Random",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            LightFx::Pulse => "Every light fades up and down together, like breathing",
            LightFx::Chase => "One light after the other, left to right",
            LightFx::Wave => "A smooth wave of light rolling along the lights",
            LightFx::Bounce => "Left to right and back again",
            LightFx::CanCan => "Every other light: odd ones, then even ones",
            LightFx::Middle => "From the middle out to both ends",
            LightFx::Random => "Lights flash in a different random order every round",
        }
    }

    /// The effect that times it over lights `ids` (in their order) at `bpm`.
    pub fn effect(self, ids: Vec<u32>, bpm: f32) -> Effect {
        let (kind, style, bpm) = match self {
            // a slow breath: up and down every two beats
            LightFx::Pulse => (FxKind::Fade, FxStyle::Together, bpm / 2.0),
            LightFx::Chase => (FxKind::Flash, FxStyle::Chase, bpm),
            LightFx::Wave => (FxKind::Fade, FxStyle::Chase, bpm),
            LightFx::Bounce => (FxKind::Flash, FxStyle::Bounce, bpm),
            LightFx::CanCan => (FxKind::Flash, FxStyle::CanCan, bpm),
            LightFx::Middle => (FxKind::Flash, FxStyle::Middle, bpm),
            LightFx::Random => (FxKind::Flash, FxStyle::Random, bpm),
        };
        Effect { bpm, ..Effect::new(kind, style, ids) }
    }
}

/// Colours that move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColourFx {
    Rainbow,
    RainbowWave,
    Swap,
    Chase,
    Random,
}

impl ColourFx {
    pub const ALL: [ColourFx; 5] = [ColourFx::Rainbow, ColourFx::RainbowWave, ColourFx::Swap, ColourFx::Chase, ColourFx::Random];

    pub fn name(self) -> &'static str {
        match self {
            ColourFx::Rainbow => "Rainbow",
            ColourFx::RainbowWave => "Rainbow wave",
            ColourFx::Swap => "Two colours",
            ColourFx::Chase => "Colour chase",
            ColourFx::Random => "Random colours",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            ColourFx::Rainbow => "Every light slowly goes through the colours of the rainbow, all together",
            ColourFx::RainbowWave => "The rainbow moves along the lights",
            ColourFx::Swap => "Every other light in the first colour, the rest in the second; they swap on every beat",
            ColourFx::Chase => "The first colour runs along the lights over the second",
            ColourFx::Random => "Each light a new colour on every beat",
        }
    }

    /// Uses the two colours picked for it (`SuperOverride::colour_a`, `colour_b`).
    pub fn two_colours(self) -> bool {
        matches!(self, ColourFx::Swap | ColourFx::Chase)
    }

    /// The colour light `i` of `n` (left to right) has, `beats` in.
    pub fn colour(self, i: usize, n: usize, beats: f64, a: [u8; 3], b: [u8; 3]) -> (u8, u8, u8) {
        let n = n.max(1);
        let beat = beats.max(0.0).floor() as u64;
        let t = |c: [u8; 3]| (c[0], c[1], c[2]);
        match self {
            ColourFx::Rainbow => rainbow(beats / RAINBOW_BEATS),
            ColourFx::RainbowWave => rainbow(beats / RAINBOW_BEATS - i as f64 / n as f64),
            ColourFx::Swap => t(if (i as u64 + beat) % 2 == 0 { a } else { b }),
            ColourFx::Chase => t(if (beat % n as u64) as usize == i { a } else { b }),
            ColourFx::Random => {
                let strong = &COLOURS[..9];
                t(strong[(effects::mix(beat << 20 ^ i as u64) % strong.len() as u64) as usize].1)
            }
        }
    }
}

/// Moving heads dancing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Dance {
    Circle,
    CircleWave,
    Sweep,
    Cross,
    Nod,
    CanCan,
    Wave,
}

impl Dance {
    pub const ALL: [Dance; 7] = [Dance::Circle, Dance::CircleWave, Dance::Sweep, Dance::Cross, Dance::Nod, Dance::CanCan, Dance::Wave];

    pub fn name(self) -> &'static str {
        match self {
            Dance::Circle => "Circle",
            Dance::CircleWave => "Circle wave",
            Dance::Sweep => "Side to side",
            Dance::Cross => "Crossing",
            Dance::Nod => "Up and down",
            Dance::CanCan => "Can-can",
            Dance::Wave => "Wave",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Dance::Circle => "Every head goes round in a circle, all together",
            Dance::CircleWave => "Circles, each head a little after the one before",
            Dance::Sweep => "Turning left and right together",
            Dance::Cross => "Turning left and right, every other head the other way, so the beams cross",
            Dance::Nod => "Leaning up and down together",
            Dance::CanCan => "Kicking up and down, every other head in turn",
            Dance::Wave => "Leaning up and down in a wave along the heads",
        }
    }

    /// The movement over lights `ids` at `bpm` (a round every two bars), `size` how far (0-255).
    pub fn effect(self, ids: Vec<u32>, bpm: f32, size: u8) -> Effect {
        let (kind, style) = match self {
            Dance::Circle => (FxKind::Circle, FxStyle::Together),
            Dance::CircleWave => (FxKind::Circle, FxStyle::Chase),
            Dance::Sweep => (FxKind::Pan, FxStyle::Together),
            Dance::Cross => (FxKind::Pan, FxStyle::CanCan),
            Dance::Nod => (FxKind::Tilt, FxStyle::Together),
            Dance::CanCan => (FxKind::Tilt, FxStyle::CanCan),
            Dance::Wave => (FxKind::Tilt, FxStyle::Chase),
        };
        Effect { bpm: bpm / 2.0, amount: size, ..Effect::new(kind, style, ids) }
    }
}

/// Gobos that change by themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GoboFx {
    Change,
    Mixed,
}

impl GoboFx {
    pub const ALL: [GoboFx; 2] = [GoboFx::Change, GoboFx::Mixed];

    pub fn name(self) -> &'static str {
        match self {
            GoboFx::Change => "New each bar",
            GoboFx::Mixed => "All different",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            GoboFx::Change => "Every head shows the same gobo and they all change to the next one every bar",
            GoboFx::Mixed => "Each head shows a different gobo, and they move on every bar",
        }
    }
}

/// The gobo moving in the beam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GoboMove {
    Shake,
    Spin,
}

impl GoboMove {
    pub const ALL: [GoboMove; 2] = [GoboMove::Shake, GoboMove::Spin];

    pub fn name(self) -> &'static str {
        match self {
            GoboMove::Shake => "Shake",
            GoboMove::Spin => "Turn",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            GoboMove::Shake => "The gobo wobbles in the beam (heads whose chart has a shake for it)",
            GoboMove::Spin => "The gobo turns slowly (heads with a gobo rotation channel)",
        }
    }
}

/// The prism: one beam split into several.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PrismFx {
    In,
    Turning,
    InAndOut,
}

impl PrismFx {
    pub const ALL: [PrismFx; 3] = [PrismFx::In, PrismFx::Turning, PrismFx::InAndOut];

    pub fn name(self) -> &'static str {
        match self {
            PrismFx::In => "Prism in",
            PrismFx::Turning => "Turning",
            PrismFx::InAndOut => "In and out",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            PrismFx::In => "Each beam splits into several",
            PrismFx::Turning => "The split beams turn round (lights whose prism can turn; the others just put it in)",
            PrismFx::InAndOut => "The prism goes in for two beats and out for two, with the music",
        }
    }
}

/// How wide the beams are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BeamFx {
    Tight,
    Wide,
    Breathe,
}

impl BeamFx {
    pub const ALL: [BeamFx; 3] = [BeamFx::Tight, BeamFx::Wide, BeamFx::Breathe];

    pub fn name(self) -> &'static str {
        match self {
            BeamFx::Tight => "Tight beams",
            BeamFx::Wide => "Wide and soft",
            BeamFx::Breathe => "Breathing",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            BeamFx::Tight => "Narrow, sharp beams that cut through haze (zoom in, iris closed down)",
            BeamFx::Wide => "Wide, soft washes of light (zoom out, frost in)",
            BeamFx::Breathe => "The beams slowly open wide and close again, every two bars",
        }
    }
}

/// One thing that can be on, to show it and turn it off by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Part {
    Level,
    Fade,
    Strobe,
    Colour,
    ColourFx,
    LightFx,
    Dance,
    Gobo,
    Prism,
    Beam,
}

/// The super overrides: what is on and how. Live only (`Engine::super_override`): a new location starts with none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SuperOverride {
    /// Every light on at this brightness (0-255), whatever the show does with it. None = as the show has it.
    pub level: Option<u8>,
    /// Strobe on, and how fast (flashes a second).
    pub strobe: bool,
    pub strobe_hz: f32,
    /// Strobe with each light's own strobe (smoother at high speed, but not in step) instead of all together.
    pub strobe_own: bool,
    /// A "hold to strobe" button is held down: strobes while true, whatever `strobe` is.
    pub strobe_held: bool,
    /// One colour on every light. None = their own colours.
    pub colour: Option<[u8; 3]>,
    /// Colours that move (instead of one colour).
    pub colour_fx: Option<ColourFx>,
    /// The two colours "Two colours" and "Colour chase" use.
    pub colour_a: [u8; 3],
    pub colour_b: [u8; 3],
    /// Lights taking turns.
    pub light_fx: Option<LightFx>,
    /// Moving heads dancing, and how far they move (0-255).
    pub dance: Option<Dance>,
    pub dance_size: u8,
    /// The same gobo in every head: the n-th gobo of its wheel, from 1 (a wheel with fewer starts again). None = their own.
    pub gobo: Option<u8>,
    /// Gobos that change by themselves (instead of one gobo).
    pub gobo_fx: Option<GoboFx>,
    /// The gobo shaking or turning (gobo 1 when none is picked: an open beam shows neither).
    pub gobo_move: Option<GoboMove>,
    pub prism: Option<PrismFx>,
    pub beam: Option<BeamFx>,
    /// Beats per minute the patterns go at.
    pub bpm: f32,
    /// The patterns go with the music: at the Auto DJ's tempo, on its beat, while it plays (`follow`, every frame).
    /// Setting a speed or tapping one stops it.
    pub with_music: bool,
    /// Everything faded: 1 = as it is, 0 = dark. `fade_to` is where it is going, taking `fade_secs` for the whole way.
    pub fade: f32,
    pub fade_to: f32,
    pub fade_secs: f32,
    /// Lights left out: they keep doing what the show says.
    pub skip: BTreeSet<u32>,
    /// The lights in the order patterns go through them (left to right in the room; set by the screen that knows where
    /// they are). Lights not in it come after, in patch order.
    #[serde(skip)]
    pub order: Vec<u32>,
    /// When the patterns started and the strobe started (engine clock), so they begin at their start; patterns started
    /// while others run join them in step.
    #[serde(skip)]
    since: f64,
    #[serde(skip)]
    strobe_since: f64,
    #[serde(skip)]
    was_patterns: bool,
    #[serde(skip)]
    was_strobing: bool,
    #[serde(skip)]
    taps: Vec<f64>,
}

impl Default for SuperOverride {
    fn default() -> Self {
        SuperOverride {
            level: None,
            strobe: false,
            strobe_hz: 6.0,
            strobe_own: false,
            strobe_held: false,
            colour: None,
            colour_fx: None,
            colour_a: [255, 0, 0],
            colour_b: [0, 0, 255],
            light_fx: None,
            dance: None,
            dance_size: 110,
            gobo: None,
            gobo_fx: None,
            gobo_move: None,
            prism: None,
            beam: None,
            bpm: 120.0,
            with_music: false,
            fade: 1.0,
            fade_to: 1.0,
            fade_secs: 3.0,
            skip: BTreeSet::new(),
            order: Vec::new(),
            since: 0.0,
            strobe_since: 0.0,
            was_patterns: false,
            was_strobing: false,
            taps: Vec::new(),
        }
    }
}

impl SuperOverride {
    /// Something is overriding the lights.
    pub fn active(&self) -> bool {
        self.level.is_some() || self.strobing() || self.colour.is_some() || self.patterns() || self.fading() || self.gobos() || self.prism.is_some() || self.beam.is_some()
    }

    /// The gobos are overridden.
    pub fn gobos(&self) -> bool {
        self.gobo.is_some() || self.gobo_fx.is_some() || self.gobo_move.is_some()
    }

    pub fn strobing(&self) -> bool {
        self.strobe || self.strobe_held
    }

    /// Faded out, or on the way out or back in.
    pub fn fading(&self) -> bool {
        self.fade < 1.0 || self.fade_to < 1.0
    }

    /// A pattern runs (lights, colours, movement, gobos or beams going with the beat).
    pub fn patterns(&self) -> bool {
        self.light_fx.is_some()
            || self.colour_fx.is_some()
            || self.dance.is_some()
            || self.gobo_fx.is_some()
            || self.prism == Some(PrismFx::InAndOut)
            || self.beam == Some(BeamFx::Breathe)
    }

    /// Let go of everything: the lights go back to what plays underneath. Speeds, colours and the lights left out stay
    /// for next time.
    pub fn release(&mut self) {
        for p in [Part::Level, Part::Fade, Part::Strobe, Part::Colour, Part::ColourFx, Part::LightFx, Part::Dance, Part::Gobo, Part::Prism, Part::Beam] {
            self.stop(p);
        }
    }

    /// Turn one thing off.
    pub fn stop(&mut self, p: Part) {
        match p {
            Part::Level => self.level = None,
            Part::Fade => {
                self.fade = 1.0;
                self.fade_to = 1.0;
            }
            Part::Strobe => {
                self.strobe = false;
                self.strobe_held = false;
            }
            Part::Colour => self.colour = None,
            Part::ColourFx => self.colour_fx = None,
            Part::LightFx => self.light_fx = None,
            Part::Dance => self.dance = None,
            Part::Gobo => {
                self.gobo = None;
                self.gobo_fx = None;
                self.gobo_move = None;
            }
            Part::Prism => self.prism = None,
            Part::Beam => self.beam = None,
        }
    }

    /// The same gobo in every head (gobos changing by themselves stop).
    pub fn set_gobo(&mut self, g: Option<u8>) {
        self.gobo = g.filter(|g| *g > 0);
        if self.gobo.is_some() {
            self.gobo_fx = None;
        }
    }

    /// Gobos changing by themselves (one gobo for all stops).
    pub fn set_gobo_fx(&mut self, fx: Option<GoboFx>) {
        self.gobo_fx = fx;
        if fx.is_some() {
            self.gobo = None;
        }
    }

    /// One colour on every light (the moving colours stop).
    pub fn set_colour(&mut self, c: Option<[u8; 3]>) {
        self.colour = c;
        if c.is_some() {
            self.colour_fx = None;
        }
    }

    /// Colours that move (one colour for all stops).
    pub fn set_colour_fx(&mut self, fx: Option<ColourFx>) {
        self.colour_fx = fx;
        if fx.is_some() {
            self.colour = None;
        }
    }

    /// Fade everything out (`out`) or back in over `fade_secs`.
    pub fn fade(&mut self, out: bool) {
        self.fade_to = if out { 0.0 } else { 1.0 };
    }

    /// Change the settings given in `patch` (a JSON object with any of the fields, from the web API). What runs keeps
    /// its timing; one colour and moving colours stay one at a time.
    pub fn patch(&mut self, patch: &serde_json::Value) -> Result<(), String> {
        let mut v = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        let (Some(o), Some(p)) = (v.as_object_mut(), patch.as_object()) else { return Err("expected a JSON object".into()) };
        for (k, x) in p {
            if !o.contains_key(k) {
                return Err(format!("unknown field '{k}'"));
            }
            o.insert(k.clone(), x.clone());
        }
        let new: SuperOverride = serde_json::from_value(v).map_err(|e| e.to_string())?;
        let live = std::mem::take(self);
        *self = SuperOverride {
            order: live.order,
            since: live.since,
            strobe_since: live.strobe_since,
            was_patterns: live.was_patterns,
            was_strobing: live.was_strobing,
            taps: live.taps,
            ..new
        };
        let given = |k: &str| p.get(k).is_some_and(|x| !x.is_null());
        if given("bpm") && !given("with_music") {
            self.with_music = false;
        }
        if given("colour") {
            self.colour_fx = None;
        } else if given("colour_fx") {
            self.colour = None;
        }
        if given("gobo") {
            self.gobo_fx = None;
        } else if given("gobo_fx") {
            self.gobo = None;
        }
        self.gobo = self.gobo.filter(|g| *g > 0);
        self.strobe_hz = self.strobe_hz.clamp(MIN_HZ, MAX_HZ);
        self.bpm = self.bpm.clamp(MIN_BPM, MAX_BPM);
        self.fade = self.fade.clamp(0.0, 1.0);
        self.fade_to = self.fade_to.clamp(0.0, 1.0);
        self.fade_secs = self.fade_secs.clamp(0.05, 600.0);
        Ok(())
    }

    /// What is on, in words ("Red", "Chase", "Strobe 6 a second"), to show and turn off one by one.
    pub fn parts(&self) -> Vec<(Part, String)> {
        let mut v = Vec::new();
        if let Some(l) = self.level {
            v.push((Part::Level, if l == 255 { "All on".to_string() } else { format!("All at {}%", (l as u32 * 100 + 127) / 255) }));
        }
        if self.fading() {
            let what = match (self.fade_to < 1.0, self.fade <= 0.0) {
                (true, true) => "Faded out",
                (true, false) => "Fading out",
                _ => "Fading back in",
            };
            v.push((Part::Fade, what.to_string()));
        }
        if self.strobing() {
            let how = if self.strobe_own { ", each its own" } else { "" };
            v.push((Part::Strobe, format!("Strobe {} a second{how}", (self.strobe_hz * 10.0).round() / 10.0)));
        }
        if let Some(c) = self.colour {
            v.push((Part::Colour, colour_name(c).unwrap_or("One colour").to_string()));
        }
        if let Some(fx) = self.colour_fx {
            let with = match fx.two_colours() {
                true => format!(" ({} and {})", colour_name(self.colour_a).unwrap_or("colour"), colour_name(self.colour_b).unwrap_or("colour").to_lowercase()),
                false => String::new(),
            };
            v.push((Part::ColourFx, format!("{}{with}", fx.name())));
        }
        if let Some(fx) = self.light_fx {
            v.push((Part::LightFx, fx.name().to_string()));
        }
        if let Some(d) = self.dance {
            v.push((Part::Dance, format!("Heads: {}", d.name().to_lowercase())));
        }
        if self.gobos() {
            let what = match (self.gobo_fx, self.gobo) {
                (Some(fx), _) => format!("Gobos: {}", fx.name().to_lowercase()),
                (None, Some(g)) => format!("Gobo {g}"),
                (None, None) => "Gobo 1".to_string(),
            };
            let how = self.gobo_move.map(|m| format!(", {}", if m == GoboMove::Shake { "shaking" } else { "turning" })).unwrap_or_default();
            v.push((Part::Gobo, format!("{what}{how}")));
        }
        if let Some(p) = self.prism {
            v.push((Part::Prism, if p == PrismFx::In { "Prism in".to_string() } else { format!("Prism {}", p.name().to_lowercase()) }));
        }
        if let Some(b) = self.beam {
            v.push((Part::Beam, b.name().to_string()));
        }
        v
    }

    /// Time goes by: the fade moves, and patterns / the strobe that just started begin at their start.
    pub fn tick(&mut self, dt: f64, clock: f64) {
        if self.fade != self.fade_to {
            let step = dt as f32 / self.fade_secs.max(0.05);
            self.fade = if self.fade < self.fade_to { (self.fade + step).min(self.fade_to) } else { (self.fade - step).max(self.fade_to) };
        }
        let p = self.patterns();
        if p && !self.was_patterns {
            self.since = clock;
        }
        self.was_patterns = p;
        let s = self.strobing();
        if s && !self.was_strobing {
            self.strobe_since = clock;
        }
        self.was_strobing = s;
    }

    /// Beats the patterns are in, at engine clock `clock`.
    pub fn beats(&self, clock: f64) -> f64 {
        (clock - self.since).max(0.0) * self.bpm.clamp(MIN_BPM, MAX_BPM) as f64 / 60.0
    }

    /// A new speed: running patterns carry on from where they are (and stop going with the music).
    pub fn set_bpm(&mut self, bpm: f32, clock: f64) {
        let beats = self.beats(clock);
        self.bpm = bpm.clamp(MIN_BPM, MAX_BPM);
        self.since = clock - beats * 60.0 / self.bpm as f64;
        self.with_music = false;
    }

    /// Go with the music: its tempo `bpm`, and `beats` where its beat clock is at engine clock `clock` (whole numbers
    /// on the beat, a bar every 4), so the patterns' beats are the music's.
    pub fn follow(&mut self, bpm: f32, beats: f64, clock: f64) {
        self.bpm = bpm.clamp(MIN_BPM, MAX_BPM);
        self.since = clock - beats.max(0.0) * 60.0 / self.bpm as f64;
        // patterns that start now begin on the music's beat, not at their own start (`tick`)
        self.was_patterns = self.patterns();
    }

    /// A tap to the music: three taps or more set the speed, and the beat lands on the tap.
    pub fn tap(&mut self, clock: f64) {
        self.with_music = false;
        self.taps.retain(|t| clock - t < 2.5);
        self.taps.push(clock);
        let n = self.taps.len();
        if n >= 3 {
            let beat = (self.taps[n - 1] - self.taps[0]) / (n - 1) as f64;
            if beat > 0.1 {
                self.bpm = ((60.0 / beat).round() as f32).clamp(MIN_BPM, MAX_BPM);
            }
        }
        let whole = self.beats(clock).round();
        self.since = clock - whole * 60.0 / self.bpm as f64;
    }

    /// The lights taking part, in the order patterns go through them.
    pub fn lights(&self, show: &Show) -> Vec<u32> {
        let mut ids: Vec<u32> = Vec::with_capacity(show.patch.len());
        for &id in &self.order {
            if show.fixture(id).is_some() && !self.skip.contains(&id) && !ids.contains(&id) {
                ids.push(id);
            }
        }
        for f in &show.patch {
            if !self.skip.contains(&f.id) && !ids.contains(&f.id) {
                ids.push(f.id);
            }
        }
        ids
    }

    /// Put the super overrides on frame `out` (`clock` = the engine clock).
    pub fn apply(&self, show: &Show, out: &mut [u8], clock: f64) {
        if !self.active() {
            return;
        }
        let ids = self.lights(show);
        let n = ids.len();
        let t = (clock - self.since).max(0.0);
        let beats = self.beats(clock);
        let chase = self.light_fx.map(|p| p.effect(ids.clone(), self.bpm));
        let flash = self.strobing().then(|| flash_on(clock - self.strobe_since, self.strobe_hz));
        let speed = ((self.strobe_hz - MIN_HZ) / (MAX_HZ - MIN_HZ)).clamp(0.0, 1.0);
        // the eye sees brightness on a curve: squared, a fade looks even all the way down (straight DMX values hardly
        // seem to dim at first, then drop away at the end)
        let fade = self.fade.clamp(0.0, 1.0).powi(2);
        for (i, &id) in ids.iter().enumerate() {
            let Some(f) = show.fixture(id) else { continue };
            let d = show.def_of(f);
            if d.channels.is_empty() || f.slot(d.channel_count() - 1) >= out.len() {
                continue;
            }
            let own = self.strobe_own && can_strobe(d);
            let colour = match self.colour_fx {
                Some(fx) => Some((fx.colour(i, n, beats, self.colour_a, self.colour_b), false)),
                None => self.colour.map(|c| ((c[0], c[1], c[2]), true)),
            };
            let want = Want {
                colour,
                level: self.level.map(|l| l as f32 / 255.0),
                fade,
                pattern: chase.as_ref().map(|fx| fx.level(i, t)),
                between_flashes: flash == Some(false) && !own,
                bright: self.level.is_some() || self.fading() || chase.is_some() || self.strobing(),
                wake: chase.is_some() || self.strobing(),
                strobe: match (self.strobing(), own) {
                    (false, _) => Strobe::Leave,
                    (true, true) => Strobe::Own(speed),
                    (true, false) => Strobe::Steady,
                },
                rich: false,
            };
            paint(d, f, &want, out);
            for (c, v) in self.extras(d, i, beats) {
                out[f.slot(c)] = v;
            }
        }
        if let Some(dance) = self.dance {
            let movers: Vec<u32> = ids.into_iter().filter(|id| show.fixture(*id).is_some_and(|f| moves(show.def_of(f)))).collect();
            let fx = dance.effect(movers.clone(), self.bpm, self.dance_size);
            // a head resting at the end of its pan or tilt (where an idle rig rests, at 0) is moved in far enough for the
            // whole movement to show instead of stopping at the end half the time
            let swing = (self.dance_size as f64 / 255.0 * 0.25 * 65535.0).round() as u32;
            let (pan, tilt) = match fx.kind {
                FxKind::Pan => (true, false),
                FxKind::Tilt => (false, true),
                _ => (true, true),
            };
            for f in movers.iter().filter_map(|id| show.fixture(*id)) {
                let d = show.def_of(f);
                for (axis, fine) in [(R::Pan, R::PanFine), (R::Tilt, R::TiltFine)].into_iter().filter(|(a, _)| if *a == R::Pan { pan } else { tilt }) {
                    let Some(c) = d.find(axis) else { continue };
                    let fc = d.find(fine);
                    let v = (out[f.slot(c)] as u32) << 8 | fc.map(|x| out[f.slot(x)] as u32).unwrap_or(0);
                    let w = v.clamp(swing, 65535 - swing);
                    if w != v {
                        out[f.slot(c)] = (w >> 8) as u8;
                        if let Some(x) = fc {
                            out[f.slot(x)] = (w & 0xFF) as u8;
                        }
                    }
                }
            }
            let sets = fx.apply(t, show, |s| out.get(s).copied().unwrap_or(0));
            for (s, v) in sets {
                if s < out.len() {
                    out[s] = v;
                }
            }
        }
    }
}

impl SuperOverride {
    /// The gobo, prism and beam size of light `d` (the `i`-th taking part), `beats` into the patterns: (channel, value).
    fn extras(&self, d: &FixtureDef, i: usize, beats: f64) -> Vec<(usize, u8)> {
        let mut sets = Vec::new();
        let beats = beats.max(0.0);
        // gobos: heads and scanners only (a PAR's "gobo" wheel is its programs, a laser's its patterns)
        if self.gobos() && moves(d) {
            let slots = gobo_slots(d);
            if let (Some(w), false) = (d.gobo_wheels.first(), slots.is_empty()) {
                let bar = (beats / GOBO_BEATS).floor() as usize;
                let n = slots.len();
                let k = match (self.gobo_fx, self.gobo) {
                    (Some(GoboFx::Change), _) => slots[bar % n],
                    (Some(GoboFx::Mixed), _) => slots[(bar + i) % n],
                    (None, Some(g)) => slots[(g as usize).saturating_sub(1) % n],
                    (None, None) => slots[0],
                };
                let value = match self.gobo_move {
                    Some(GoboMove::Shake) => extras::gobo_shake(d, k).unwrap_or(w.slots[k].value),
                    _ => w.slots[k].value,
                };
                sets.push((w.channel, value));
                if self.gobo_move == Some(GoboMove::Spin) {
                    sets.extend(extras::gobo_spin(d));
                }
            }
        }
        if let Some(p) = self.prism.and_then(|fx| extras::prism(d).map(|p| (fx, p))) {
            let (fx, p) = p;
            sets.extend(match fx {
                PrismFx::In => p.on,
                PrismFx::Turning if !p.spin.is_empty() => p.spin,
                PrismFx::Turning => p.on,
                // in for two beats, out for two
                PrismFx::InAndOut if (beats / 2.0).floor() as u64 % 2 == 0 => p.on,
                PrismFx::InAndOut => p.off,
            });
        }
        if let Some(b) = self.beam {
            let zoom = extras::zoom(d);
            let frost = extras::frost(d);
            let iris = extras::iris_tight(d);
            let rest = |c: usize| (c, d.channels[c].default);
            match b {
                BeamFx::Tight => {
                    sets.extend(zoom.map(|(c, narrow, _)| (c, narrow)));
                    sets.extend(iris);
                    sets.extend(frost.map(|(c, _)| rest(c)));
                }
                BeamFx::Wide => {
                    sets.extend(zoom.map(|(c, _, wide)| (c, wide)));
                    sets.extend(frost);
                    sets.extend(iris.map(|(c, _)| rest(c)));
                }
                BeamFx::Breathe => {
                    // narrow → wide → narrow, smoothly
                    let k = 0.5 - 0.5 * (beats / BREATHE_BEATS * std::f64::consts::TAU).cos();
                    if let Some((c, narrow, wide)) = zoom {
                        sets.push((c, lerp(narrow, wide, k as f32)));
                    } else if let Some(c) = d.find(R::Zoom) {
                        // no chart: which end is narrow doesn't matter for opening and closing
                        sets.push((c, lerp(20, 235, k as f32)));
                    } else if let Some((c, tight)) = iris {
                        sets.push((c, lerp(tight, d.channels[c].default, k as f32)));
                    }
                }
            }
        }
        sets
    }
}

/// The gobos of a light's first gobo wheel (slot indices): not the open slot, nor slots that are effects ("shake",
/// "rotation", "auto change", "gobo shift") or a label picture ("Misc Text Static" marks where a section starts), each
/// picture once.
pub fn gobo_slots(d: &FixtureDef) -> Vec<usize> {
    let Some(w) = d.gobo_wheels.first() else { return Vec::new() };
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (k, s) in w.slots.iter().enumerate() {
        let name = s.name();
        let gobo = match s.gobo {
            Some(g) => g.shape != crate::fixture::GoboShape::Open,
            None => !is_open_slot(&name, true) && !is_wheel_effect(&name) && !["open", "shift", "static", "misc text"].iter().any(|w| name.to_lowercase().contains(w)),
        };
        let key = if s.image.trim().is_empty() { name.to_lowercase() } else { s.image.to_lowercase() };
        if gobo && !seen.contains(&key) {
            seen.push(key);
            out.push(k);
        }
    }
    out
}

/// A gobo to offer: the `n`-th (from 1) of every head's wheel, shown as the first kind of head's own (`def` in the
/// show's library, `slot` on its wheel), and how many of the lights taking part have that many gobos.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GoboChoice {
    pub n: u8,
    pub def: usize,
    pub slot: usize,
    pub name: String,
    pub lights: usize,
}

/// The gobos to offer for lights `ids` (at most `MAX_GOBOS`).
pub fn gobo_choices(show: &Show, ids: &[u32]) -> Vec<GoboChoice> {
    let heads: Vec<(usize, &FixtureDef)> = ids.iter().filter_map(|id| show.fixture(*id)).map(|f| (f.def, show.def_of(f))).filter(|(_, d)| has_gobos(d)).collect();
    let most = heads.iter().map(|(_, d)| gobo_slots(d).len()).max().unwrap_or(0).min(MAX_GOBOS);
    (1..=most)
        .filter_map(|n| {
            let (def, d) = heads.iter().find(|(_, d)| gobo_slots(d).len() >= n)?;
            let slot = gobo_slots(d)[n - 1];
            let lights = heads.iter().filter(|(_, d)| gobo_slots(d).len() >= n).count();
            Some(GoboChoice { n: n as u8, def: *def, slot, name: d.gobo_wheels[0].slots[slot].name().to_string(), lights })
        })
        .collect()
}

/// The light takes a gobo from the super overrides: a moving head or scanner with a gobo wheel.
pub fn has_gobos(d: &FixtureDef) -> bool {
    moves(d) && !gobo_slots(d).is_empty()
}

/// Its chart has a shake for at least one of its gobos.
pub fn can_shake(d: &FixtureDef) -> bool {
    has_gobos(d) && gobo_slots(d).into_iter().any(|k| extras::gobo_shake(d, k).is_some())
}

/// It can turn its gobo.
pub fn can_spin(d: &FixtureDef) -> bool {
    has_gobos(d) && extras::gobo_spin(d).is_some()
}

/// It has a prism (`turning`: one that turns).
pub fn has_prism(d: &FixtureDef, turning: bool) -> bool {
    extras::prism(d).is_some_and(|p| !turning || !p.spin.is_empty())
}

/// Its beam can be made tighter or wider: a zoom (breathing; tight / wide when the chart says which end is which),
/// frost or an iris the chart explains.
pub fn sizes_beam(d: &FixtureDef) -> bool {
    d.find(R::Zoom).is_some() || extras::frost(d).is_some() || extras::iris_tight(d).is_some()
}

/// The strobe in step `t` seconds after it started, at `hz` flashes a second: on (a short flash) or off.
fn flash_on(t: f64, hz: f32) -> bool {
    let period = 1.0 / hz.clamp(MIN_HZ, MAX_HZ) as f64;
    t.max(0.0).rem_euclid(period) < (period / 2.0).min(FLASH)
}

/// The light has pan or tilt.
pub fn moves(d: &FixtureDef) -> bool {
    d.find(R::Pan).is_some() || d.find(R::Tilt).is_some()
}

/// The light can be made brighter or darker: a dimmer, a shutter or colour LEDs.
pub fn makes_light(d: &FixtureDef) -> bool {
    d.find(R::Intensity).is_some() || d.find(R::Shutter).is_some() || LEDS.iter().any(|r| d.find(*r).is_some())
}

/// The light can only switch on and off: a shutter, but no dimmer and no colour LEDs (it can't fade or dim).
pub fn only_switches(d: &FixtureDef) -> bool {
    d.find(R::Shutter).is_some() && d.find(R::Intensity).is_none() && !LEDS.iter().any(|r| d.find(*r).is_some())
}

/// The light can change colour: mixing (RGB or CMY) or a colour wheel.
pub fn has_colour(d: &FixtureDef) -> bool {
    d.has_rgb() || d.find(R::Cyan).is_some() || !d.color_wheels.is_empty()
}

/// The light can show colour `c`: it mixes colours, or its colour wheel has one near it.
pub fn makes_colour(d: &FixtureDef, c: [u8; 3]) -> bool {
    d.has_rgb() || d.find(R::Cyan).is_some() || d.nearest_colour((c[0], c[1], c[2])).is_some()
}

/// The light can strobe by itself: a strobe channel, a mode channel with a strobe, or a shutter with a strobe range.
pub fn can_strobe(d: &FixtureDef) -> bool {
    let strobe_range = |c: usize| {
        d.channels[c].ranges.iter().any(|r| {
            let l = r.label.to_lowercase();
            l.contains("strobe") && !l.contains("no strobe") && !l.contains("strobe off") && r.to > r.from
        })
    };
    d.find(R::Strobe).is_some() || d.mode_strobe().is_some() || d.find(R::Shutter).is_some_and(strobe_range)
}

/// What the super overrides (and the Auto DJ) do to one light this frame.
pub(crate) struct Want {
    /// Its colour, and whether it has to be that colour (one picked: a colour wheel without it stays where it is) or
    /// only near it (moving colours: the nearest colour on the wheel).
    pub(crate) colour: Option<((u8, u8, u8), bool)>,
    /// The brightness to start from instead of its own ("All on"), 0-1.
    pub(crate) level: Option<f32>,
    /// The fade over everything (0-1, on the eye's curve): the brightness times this.
    pub(crate) fade: f32,
    /// A light pattern: how much this light is on now (0-1), the brightness times this.
    pub(crate) pattern: Option<f32>,
    /// The strobe in step is between two flashes: dark.
    pub(crate) between_flashes: bool,
    /// The brightness is overridden at all.
    pub(crate) bright: bool,
    /// Dark lights light up (patterns and the strobe show on every light).
    pub(crate) wake: bool,
    pub(crate) strobe: Strobe,
    /// Mix the colour with every LED the light has (`led_mix`: white for pastels, amber for oranges, UV for purples)
    /// instead of red, green and blue only.
    pub(crate) rich: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Strobe {
    /// Not strobing: the light's own strobe is left as it is.
    Leave,
    /// Strobing in step through the brightness: the light's own strobe is held off.
    Steady,
    /// Its own strobe at this speed (0-1, slow to fast).
    Own(f32),
}

fn frac(v: u8, zero: u8, full: u8) -> f32 {
    if zero == full {
        return if v == zero { 0.0 } else { 1.0 };
    }
    ((v as f32 - zero as f32) / (full as f32 - zero as f32)).clamp(0.0, 1.0)
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)).round() as u8
}

/// Colour `c` at full strength on colour LEDs `leds`: red, green and blue; the white LEDs too for white, the other
/// LEDs off so the colour shows as picked.
fn led_colour(leds: &[(R, usize)], c: (u8, u8, u8)) -> Vec<(usize, u8)> {
    leds.iter()
        .map(|&(r, ch)| {
            let v = match r {
                R::Red => c.0,
                R::Green => c.1,
                R::Blue => c.2,
                R::White if c == WHITE => 255,
                _ => 0,
            };
            (ch, v)
        })
        .collect()
}

/// Colour `c` on colour LEDs `leds` using every one of them: the white LED makes the white part of a pastel (whites
/// keep their red, green and blue too, for brightness), the amber LED the orange part of a warm colour, and the UV LED
/// adds to violets and deep blues.
fn led_mix(leds: &[(R, usize)], c: (u8, u8, u8)) -> Vec<(usize, u8)> {
    let has = |x: R| leds.iter().any(|(r, _)| *r == x);
    let (mut r, mut g, mut b) = (c.0 as f32, c.1 as f32, c.2 as f32);
    let (mut w, mut a, mut uv) = (0.0f32, 0.0f32, 0.0f32);
    if has(R::White) {
        w = r.min(g).min(b);
        // a near white keeps its red, green and blue as well (brighter); a pastel gives its white part to the white LED
        let keep = if w > 0.0 && (r.max(g).max(b) - w) < 30.0 { 1.0 } else { 0.0 };
        r -= w * (1.0 - keep);
        g -= w * (1.0 - keep);
        b -= w * (1.0 - keep);
    }
    // amber is about 255, 160, 0: oranges and golds (blue gone, more red than green)
    if has(R::Amber) && b < 1.0 && r > 0.0 && g > 0.0 && g < r * 0.95 {
        a = r.min(g / 0.63);
        r -= a;
        g = (g - a * 0.63).max(0.0);
    }
    if has(R::Uv) && g < 40.0 && b > 150.0 && r < b * 0.75 {
        uv = b;
    }
    leds.iter()
        .map(|&(role, ch)| {
            let v = match role {
                R::Red => r,
                R::Green => g,
                R::Blue => b,
                R::White => w,
                R::Amber => a,
                R::Uv => uv,
                _ => 0.0,
            };
            (ch, v.round().clamp(0.0, 255.0) as u8)
        })
        .collect()
}

/// Do `w` to light `f` in frame `out`.
pub(crate) fn paint(d: &FixtureDef, f: &PatchedFixture, w: &Want, out: &mut [u8]) {
    let now = |c: usize| out[f.slot(c)];
    let dims: Vec<usize> = (0..d.channels.len()).filter(|&c| d.channels[c].role == R::Intensity).collect();
    let leds: Vec<(R, usize)> = LEDS.iter().filter_map(|&r| d.find(r).map(|c| (r, c))).collect();
    let shutter = d.find(R::Shutter);
    let (closed, open) = d.shutter();
    let (zero, full) = d.intensity_range;
    let preset = effects::preset_shown(d, f, &|s: usize| out.get(s).copied().unwrap_or(0));
    let mode = d.mode_channel.map(|m| m.channel).filter(|&c| c < d.channels.len());
    // an LED PAR in DMX colour mixing (not a preset or one of its programs)
    let mixing = mode.is_none_or(|m| d.same_mode(m, now(m), d.channels[m].default));
    // how bright it is now, 0-1: a dimmer up with every colour LED off is dark too
    let led_level = leds.iter().map(|&(_, c)| now(c)).max().unwrap_or(0) as f32 / 255.0;
    let leds_show = leds.is_empty() || preset.is_some() || !mixing || led_level > 0.0;
    let open_now = shutter.is_none_or(|c| now(c) != closed);
    let level_now = match dims.first() {
        Some(&c) if leds_show => frac(now(c), zero, full),
        Some(_) => 0.0,
        None if leds.is_empty() || preset.is_some() || !mixing => 1.0,
        None => led_level,
    } * if open_now { 1.0 } else { 0.0 };
    let (start, wake_up) = match w.level {
        Some(l) => (l, l > 0.0),
        None if w.wake && level_now <= 0.0 => (1.0, true),
        None => (level_now, false),
    };
    let pattern = w.pattern.unwrap_or(1.0);
    let b = if w.between_flashes { 0.0 } else { (start * w.fade * pattern).clamp(0.0, 1.0) };
    let mut sets: Vec<(usize, u8)> = Vec::new();
    // the light's own strobe: held off for the strobe in step, or strobing at the speed
    let (mut shutter_taken, mut mode_taken) = (false, false);
    match w.strobe {
        Strobe::Leave => {}
        Strobe::Steady => {
            if let Some(c) = d.find(R::Strobe) {
                sets.push((c, d.channels[c].default));
            }
            if let Some((mc, strobe, _)) = d.mode_strobe() {
                if d.same_mode(mc, now(mc), strobe) {
                    sets.push((mc, d.channels[mc].default));
                }
            }
            // the flashes go through the dimmer: the shutter stays open
            if let Some(c) = shutter.filter(|_| !dims.is_empty()) {
                sets.push((c, open));
                shutter_taken = true;
            }
        }
        Strobe::Own(speed) => {
            let (lo, _, hi) = d.strobe_speeds();
            let v = lerp(lo, hi, speed);
            if let Some(c) = d.find(R::Strobe) {
                sets.push((c, v));
            } else if let Some((mc, strobe, sp)) = d.mode_strobe() {
                sets.push((mc, strobe));
                sets.extend(sp.map(|c| (c, v)));
                mode_taken = true;
            } else if let Some(c) = shutter {
                sets.push((c, v));
                shutter_taken = true;
            }
        }
    }
    // brightness
    if w.bright {
        for &c in &dims {
            sets.push((c, lerp(zero, full, b)));
        }
        if let Some(c) = shutter.filter(|_| !shutter_taken) {
            if dims.is_empty() && leds.is_empty() {
                // the shutter is all it has, so it can only switch: it stays on until the light should be dark (a
                // level or a fade); a pattern switches it on for the first half of its turn
                let on = !w.between_flashes && start * w.fade > 0.0 && pattern >= 0.5;
                sets.push((c, if on { open } else { closed }));
            } else if wake_up && !open_now {
                sets.push((c, open));
            }
        }
    }
    // colour LEDs
    let colour = w.colour;
    let mut leds_set = false;
    if !leds.is_empty() {
        let picked = colour.filter(|_| d.has_rgb()).map(|(c, _)| if w.rich { led_mix(&leds, c) } else { led_colour(&leds, c) });
        if dims.is_empty() {
            // no dimmer: the colour LEDs are the brightness. Their colour at full strength, then dimmed.
            let strength = if w.bright { b } else { level_now };
            let full_colour = match picked {
                Some(v) => Some(v),
                None if !w.bright => None,
                // a colour preset can't be dimmed: mix its colour instead
                None => match preset {
                    Some((_, rgb)) => Some(led_colour(&leds, rgb)),
                    None if led_level > 0.0 && mixing => {
                        Some(leds.iter().map(|&(_, c)| (c, (now(c) as f32 / led_level).round().min(255.0) as u8)).collect())
                    }
                    None => Some(led_colour(&leds, WHITE)),
                },
            };
            if let Some(v) = full_colour {
                sets.extend(v.into_iter().map(|(c, x)| (c, (x as f32 * strength).round() as u8)));
                leds_set = true;
            }
        } else if let Some(v) = picked {
            sets.extend(v);
            leds_set = true;
        } else if wake_up && led_level <= 0.0 && preset.is_none() && mixing {
            // lit up, but its colour LEDs are all off: white, so it shows
            sets.extend(led_colour(&leds, WHITE));
            leds_set = true;
        }
    }
    if leds_set && !mixing && !mode_taken {
        // the LEDs only show in colour mixing (the mode channel's default)
        if let Some(m) = mode {
            sets.push((m, d.channels[m].default));
        }
    }
    // colour without colour LEDs: cyan / magenta / yellow, or the colour wheel
    if let Some((c, exact)) = colour.filter(|_| !d.has_rgb()) {
        if d.find(R::Cyan).is_some() {
            for (role, v) in [(R::Cyan, 255 - c.0), (R::Magenta, 255 - c.1), (R::Yellow, 255 - c.2)] {
                if let Some(ch) = d.find(role) {
                    sets.push((ch, v));
                }
            }
        } else {
            let slot = if exact { d.nearest_colour(c) } else { effects::nearest_hue(d, c).or_else(|| d.nearest_colour(c)) };
            if let Some((ch, v)) = slot {
                sets.push((ch, v));
                // colour presets on a mode channel need their mode
                if let Some((mc, p)) = d.presets_mode().filter(|_| !mode_taken && d.color_wheels.first().map(|w| w.channel) == Some(ch)) {
                    sets.push((mc, p));
                }
            }
        }
    }
    for (c, v) in sets {
        out[f.slot(c)] = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::fixture::{ChannelDef, ChannelRange, ModeChannel, Wheel, WheelSlot};
    use crate::sequence::{ChannelMode, Sequence, Step};

    fn ch(n: &str, r: R) -> ChannelDef {
        ChannelDef { name: n.into(), role: r, ..Default::default() }
    }

    /// A moving head like the user's: pan, tilt, dimmer (resting at full), strobe channel, colour wheel.
    fn head() -> FixtureDef {
        let mut dim = ch("Dimmer", R::Intensity);
        dim.default = 255;
        let mut strobe = ch("Strobe", R::Strobe);
        strobe.ranges = vec![ChannelRange::new(0, 0, "No function"), ChannelRange::new(1, 255, "Strobe slow to fast")];
        FixtureDef {
            model: "Head".into(),
            channels: vec![ch("Pan", R::Pan), ch("Tilt", R::Tilt), dim, strobe, ch("Colour", R::Color1)],
            color_wheels: vec![Wheel {
                channel: 4,
                slots: vec![WheelSlot::new(0, "Open / White"), WheelSlot::new(10, "Red"), WheelSlot::new(20, "Blue"), WheelSlot::new(30, "Green"), WheelSlot::new(40, "Light blue")],
            }],
            strobe_values: Some((1, 128, 255)),
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    /// An RGBW PAR like the Lixada: a mode channel (0-10 colour mixing, 11-50 static colour, 201-255 strobe), colour
    /// presets, speed, dimmer resting at full, red, green, blue, white.
    fn par() -> FixtureDef {
        let mut mode = ch("Mode", R::Program);
        mode.ranges = vec![ChannelRange::new(0, 10, "Off"), ChannelRange::new(11, 50, "Static colour"), ChannelRange::new(51, 200, "Jump"), ChannelRange::new(201, 255, "Strobe")];
        let mut dim = ch("Dimmer", R::Intensity);
        dim.default = 255;
        FixtureDef {
            model: "Par".into(),
            channels: vec![mode, ch("Preset", R::Color1), ch("Speed", R::ProgramSpeed), dim, ch("Red", R::Red), ch("Green", R::Green), ch("Blue", R::Blue), ch("White", R::White)],
            color_wheels: vec![Wheel { channel: 1, slots: vec![WheelSlot::new(0, "Off"), WheelSlot::new(20, "Red"), WheelSlot::new(40, "Blue")] }],
            mode_channel: Some(ModeChannel { channel: 0, presets: Some(30), strobe: Some(228) }),
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    #[test]
    fn rich_colours_use_white_amber_and_uv_leds() {
        let leds = [(R::Red, 0), (R::Green, 1), (R::Blue, 2), (R::White, 3), (R::Amber, 4), (R::Uv, 5)];
        let v = |c| led_mix(&leds, c).into_iter().map(|(_, x)| x).collect::<Vec<u8>>();
        // a pastel pink: its white part on the white LED
        assert_eq!(v((255, 150, 200)), vec![105, 0, 50, 150, 0, 0]);
        // orange: mostly amber
        let o = v((255, 128, 0));
        assert!(o[4] > 180 && o[0] < 80 && o[1] < 5, "{o:?}");
        // violet: UV added
        assert!(v((100, 0, 255))[5] > 200);
        // white: everything on
        assert_eq!(v((255, 255, 255))[..4], [255, 255, 255, 255]);
        // red stays red
        assert_eq!(v((255, 0, 0)), vec![255, 0, 0, 0, 0, 0]);
    }

    /// A cheap 3-channel RGB PAR: no dimmer, no shutter.
    fn rgb() -> FixtureDef {
        FixtureDef { model: "RGB".into(), channels: vec![ch("Red", R::Red), ch("Green", R::Green), ch("Blue", R::Blue)], ..Default::default() }
    }

    /// Two heads (slots 0-4, 10-14), two PARs (20-27, 30-37) and two RGB PARs (40-42, 50-52).
    fn rig() -> (Engine, Vec<u32>, Vec<u32>, Vec<u32>) {
        let mut show = Show::default();
        let (h, p, r) = (show.add_def(head()), show.add_def(par()), show.add_def(rgb()));
        let mut heads = show.patch_fixtures(h, 1, 0, Some(1));
        heads.extend(show.patch_fixtures(h, 1, 0, Some(11)));
        let mut pars = show.patch_fixtures(p, 1, 0, Some(21));
        pars.extend(show.patch_fixtures(p, 1, 0, Some(31)));
        let mut rgbs = show.patch_fixtures(r, 1, 0, Some(41));
        rgbs.extend(show.patch_fixtures(r, 1, 0, Some(51)));
        (Engine::new(show), heads, pars, rgbs)
    }

    fn so_makes(e: &Engine, id: u32, c: [u8; 3]) -> bool {
        makes_colour(e.show.def_of(e.show.fixture(id).unwrap()), c)
    }

    fn run(e: &mut Engine, secs: f64) -> Vec<u8> {
        e.tick(secs).to_vec()
    }

    /// A scene with red on the PARs and the RGB PARs half on in green.
    fn show_scene(e: &mut Engine, pars: &[u32], rgbs: &[u32]) {
        let mut st = Step::default();
        for &id in pars {
            st.set(id, 4, 255, ChannelMode::Fade);
        }
        for &id in rgbs {
            st.set(id, 1, 128, ChannelMode::Fade);
        }
        e.show.sequences.push(Sequence::new("scene", vec![st]));
        e.play_scene(0);
    }

    #[test]
    fn one_colour_for_every_light_and_release_goes_back_to_the_show() {
        let (mut e, heads, pars, rgbs) = rig();
        show_scene(&mut e, &pars, &rgbs);
        let before = run(&mut e, 0.02);
        assert_eq!((before[20 + 4], before[40 + 1]), (255, 128));
        e.super_override.set_colour(Some([0, 0, 255]));
        let o = run(&mut e, 0.02);
        // heads: the wheel's blue; PARs: blue at full (the dimmer is theirs); RGB PARs: blue at the brightness they had
        assert_eq!((o[4], o[14]), (20, 20));
        assert_eq!(&o[23..28], &[255, 0, 0, 255, 0]);
        assert_eq!(&o[40..43], &[0, 0, 128]);
        // it isn't in the look: "Save this look" records what the show and the user set
        let st = e.capture_step(false, 1000, 0);
        assert!(st.values.is_empty());
        e.release_super();
        assert_eq!(run(&mut e, 0.02), before);
        // white is the wheel's "Open / White" slot; cyan its nearest, light blue
        assert!(so_makes(&e, heads[0], [255, 255, 255]) && so_makes(&e, heads[0], [0, 255, 255]));
        // a wheel with only a (cool) white has no warm white, and warm white is never a colour (orange)
        let d = e.show.def_of(e.show.fixture(heads[0]).unwrap());
        assert_eq!(d.nearest_colour((255, 180, 100)), None);
        assert!(!so_makes(&e, heads[0], [255, 180, 100]));
        assert_eq!(d.nearest_colour((0, 255, 255)), Some((4, 40)));
        e.super_override.set_colour(Some([255, 255, 255]));
        e.super_override.colour_fx = None;
        assert_eq!(run(&mut e, 0.02)[4], 0);
        // a colour a wheel doesn't have: the wheel stays
        e.super_override.set_colour(Some([130, 0, 255]));
        let o = run(&mut e, 0.02);
        assert_eq!(o[4], 0);
        assert_eq!(&o[23..27], &[255, 130, 0, 255]);
        let _ = heads;
    }

    #[test]
    fn the_colour_beats_the_users_own_values_and_buttons() {
        let (mut e, _, pars, _) = rig();
        e.set_channel(pars[0], 4, 10);
        e.super_override.set_colour(Some([0, 255, 0]));
        let o = run(&mut e, 0.02);
        assert_eq!(&o[24..27], &[0, 255, 0]);
        // a colour preset showing: back to colour mixing so the LEDs show
        e.set_channel(pars[0], 1, 20);
        assert_eq!(e.programmer_value(pars[0], 0), Some(30), "the preset needs static colour");
        let o = run(&mut e, 0.02);
        assert_eq!((o[20], &o[24..27]), (0, &[0u8, 255, 0][..]));
    }

    #[test]
    fn the_strobe_keeps_every_light_in_step() {
        let (mut e, heads, pars, rgbs) = rig();
        show_scene(&mut e, &pars, &rgbs);
        // a head strobing on its own in the show: held steady while the strobe in step runs
        e.set_channel(heads[0], 3, 200);
        e.super_override.strobe = true;
        e.super_override.strobe_hz = 5.0;
        let mut on = Vec::new();
        for _ in 0..40 {
            let o = run(&mut e, 0.01);
            let lit = [o[2] > 0, o[12] > 0, o[23] > 0, o[33] > 0, o[40..43].iter().any(|v| *v > 0), o[50..53].iter().any(|v| *v > 0)];
            assert!(lit.iter().all(|l| *l == lit[0]), "all on or all off together: {lit:?}");
            assert_eq!(o[3], 0, "the head's own strobe is held off");
            on.push(lit[0]);
        }
        // 5 a second: a short flash every 0.2 s
        assert!(on[0] && on[3] && !on[8] && !on[15] && on[22], "{on:?}");
        // held down: flashes straight away; a lit light flashes in its colour, a dark one white
        e.super_override.strobe = false;
        run(&mut e, 0.01);
        e.set_channel(rgbs[1], 1, 0);
        e.super_override.strobe_held = true;
        let o = run(&mut e, 0.01);
        assert_eq!((&o[40..43], &o[50..53]), (&[0u8, 128, 0][..], &[255u8, 255, 255][..]));
        e.super_override.strobe_held = false;
        // each light's own strobe: the strobe channel, the PAR's mode channel and speed
        e.super_override.strobe = true;
        e.super_override.strobe_own = true;
        e.super_override.strobe_hz = MAX_HZ;
        let o = run(&mut e, 0.01);
        assert_eq!((o[3], o[13]), (255, 255));
        assert_eq!((o[20], o[22]), (228, 250));
    }

    #[test]
    fn all_on_lights_every_light_and_fading_takes_them_down_and_back() {
        let (mut e, heads, _, _) = rig();
        // a dark rig: the PARs' colour LEDs are off, the RGB PARs are off
        e.super_override.level = Some(255);
        let o = run(&mut e, 0.02);
        assert_eq!(&o[23..28], &[255, 255, 255, 255, 255], "white so they show");
        assert_eq!(&o[40..43], &[255, 255, 255]);
        assert_eq!(o[2], 255);
        e.super_override.level = Some(128);
        let o = run(&mut e, 0.02);
        assert_eq!((o[2], o[23], o[40]), (128, 128, 128));
        e.super_override.level = None;
        e.set_channel(heads[0], 2, 200);
        e.super_override.fade_secs = 1.0;
        e.super_override.fade(true);
        let o = run(&mut e, 0.5);
        assert_eq!(o[2], 50, "half way through: a quarter, so it looks half as bright");
        let o = run(&mut e, 0.6);
        assert_eq!((o[2], o[12]), (0, 0));
        assert!(e.super_override.fading() && e.super_override.parts()[0].1 == "Faded out");
        e.super_override.fade(false);
        run(&mut e, 0.5);
        let o = run(&mut e, 0.6);
        assert_eq!(o[2], 200);
        assert!(!e.super_override.active(), "faded back in: nothing left on");
    }

    /// A light with only a shutter can't dim: it stays on at any level above 0 and until a fade has ended.
    #[test]
    fn a_light_that_only_switches_stays_on_until_it_should_be_dark() {
        let mut show = Show::default();
        let mut d = FixtureDef { model: "Switch".into(), channels: vec![ch("Pan", R::Pan), ch("Shutter", R::Shutter)], ..Default::default() };
        d.channels[1].default = 255;
        d.shutter_values = Some((0, 255));
        assert!(only_switches(&d) && !only_switches(&head()));
        let k = show.add_def(d);
        show.patch_fixtures(k, 1, 0, Some(1));
        let mut e = Engine::new(show);
        e.super_override.level = Some(64);
        assert_eq!(run(&mut e, 0.02)[1], 255, "25%: on");
        e.super_override.level = Some(0);
        assert_eq!(run(&mut e, 0.02)[1], 0);
        e.super_override.level = None;
        e.super_override.fade_secs = 1.0;
        e.super_override.fade(true);
        assert_eq!(run(&mut e, 0.9)[1], 255, "still on near the end of the fade");
        assert_eq!(run(&mut e, 0.2)[1], 0, "dark at the end");
    }

    #[test]
    fn patterns_take_turns_along_the_lights() {
        let (mut e, heads, pars, rgbs) = rig();
        let order: Vec<u32> = [heads.clone(), pars.clone(), rgbs.clone()].concat();
        e.super_override.order = order.clone();
        e.super_override.light_fx = Some(LightFx::Chase);
        e.super_override.bpm = 60.0;
        // half a beat into each turn (60 BPM: a beat a second)
        let lit = |o: &[u8]| -> Vec<bool> { vec![o[2] > 0, o[12] > 0, o[23] > 0 && o[24] > 0, o[33] > 0 && o[34] > 0, o[40] > 0, o[50] > 0] };
        run(&mut e, 0.01);
        let o = run(&mut e, 0.5);
        assert_eq!(lit(&o), vec![true, false, false, false, false, false]);
        let o = run(&mut e, 1.0);
        assert_eq!(lit(&o), vec![false, true, false, false, false, false]);
        let o = run(&mut e, 1.0);
        assert_eq!(lit(&o), vec![false, false, true, false, false, false], "a PAR with its colour LEDs off lights up white");
        run(&mut e, 1.0);
        let o = run(&mut e, 1.0);
        assert_eq!(lit(&o), vec![false, false, false, false, true, false], "so does a dark RGB PAR");
        // left out: keeps what the show says (dark)
        e.super_override.skip.insert(rgbs[0]);
        let o = run(&mut e, 0.0);
        assert!(!lit(&o)[4]);
        // colours moving along: every other light red / blue, swapping on the beat
        e.super_override.light_fx = None;
        e.super_override.skip.clear();
        e.super_override.level = Some(255);
        e.super_override.set_colour_fx(Some(ColourFx::Swap));
        let o = run(&mut e, 0.02);
        let k = (e.super_override.beats(e.clock()).floor() as usize) % 2;
        let red_first = k == 0;
        assert_eq!(o[24] == 255, red_first, "PAR 1 (third light)");
        assert_eq!(o[34] == 255, !red_first, "PAR 2 (fourth light)");
        let o = run(&mut e, 1.0);
        assert_eq!(o[24] == 255, !red_first, "swapped");
    }

    #[test]
    fn heads_dance_round_where_the_show_points_them() {
        let (mut e, heads, _, _) = rig();
        e.set_channel(heads[0], 0, 128);
        e.set_channel(heads[0], 1, 100);
        e.super_override.dance = Some(Dance::Sweep);
        e.super_override.dance_size = 255;
        e.super_override.bpm = 120.0;
        let mut pans = Vec::new();
        for _ in 0..40 {
            pans.push(run(&mut e, 0.1)[0]);
        }
        let (lo, hi) = (*pans.iter().min().unwrap(), *pans.iter().max().unwrap());
        assert!(lo < 80 && hi > 176, "{lo}..{hi}");
        assert!(e.tick(0.0)[1] == 100, "tilt stays where the show has it");
        // the second head rests at 0 (nothing points it): moved in so it swings the whole way, not half
        let mut pans = Vec::new();
        for _ in 0..40 {
            pans.push(run(&mut e, 0.1)[10]);
        }
        let (lo, hi) = (*pans.iter().min().unwrap(), *pans.iter().max().unwrap());
        assert!(lo == 0 && hi >= 127, "{lo}..{hi}");
    }

    /// A head with a gobo wheel (open, three gobos, shaking ones), gobo rotation, a prism that turns, zoom and frost.
    fn spot() -> FixtureDef {
        let ranges = |c: &mut ChannelDef, r: &[(u8, u8, &str)]| c.ranges = r.iter().map(|(a, b, l)| ChannelRange::new(*a, *b, l)).collect();
        let mut gobo = ch("Gobo", R::Gobo1);
        ranges(&mut gobo, &[(0, 7, "Open"), (8, 15, "Gobo 1"), (16, 23, "Gobo 2"), (24, 31, "Gobo 3"), (64, 71, "Gobo 1 shake"), (72, 79, "Gobo 2 shake"), (80, 87, "Gobo 3 shake")]);
        let mut rot = ch("Gobo rotation", R::GoboRot1);
        ranges(&mut rot, &[(0, 0, "Stop"), (1, 127, "Rotation clockwise slow to fast"), (128, 255, "Rotation anticlockwise slow to fast")]);
        let mut prism = ch("Prism", R::Prism);
        ranges(&mut prism, &[(0, 7, "Out"), (8, 127, "Prism in"), (128, 255, "Prism rotation slow to fast")]);
        let mut zoom = ch("Zoom", R::Zoom);
        ranges(&mut zoom, &[(0, 255, "Zoom narrow to wide")]);
        let mut frost = ch("Frost", R::Frost);
        ranges(&mut frost, &[(0, 9, "Off"), (10, 255, "Frost")]);
        FixtureDef {
            model: "Spot".into(),
            channels: vec![ch("Pan", R::Pan), ch("Tilt", R::Tilt), ch("Dimmer", R::Intensity), gobo, rot, prism, zoom, frost],
            gobo_wheels: vec![Wheel { channel: 3, slots: vec![WheelSlot::new(3, "Open"), WheelSlot::new(11, "Gobo 1"), WheelSlot::new(19, "Gobo 2"), WheelSlot::new(27, "Gobo 3")] }],
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    #[test]
    fn gobos_prisms_and_beams_on_every_head() {
        let mut show = Show::default();
        let (s, p) = (show.add_def(spot()), show.add_def(par()));
        let spots = show.patch_fixtures(s, 2, 0, Some(1));
        show.patch_fixtures(p, 1, 0, Some(21));
        let mut e = Engine::new(show);
        let d = spot();
        assert_eq!(gobo_slots(&d), vec![1, 2, 3], "the open slot isn't a gobo");
        // a library wheel: a label picture where it starts, the gobos again shaking after a label, gobo shift effects
        let mut lib = spot();
        lib.gobo_wheels[0].slots = ["Generic\\Misc_Text_Static", "Acme\\Gobo_01", "Acme\\Gobo_02", "Generic\\Blank", "Generic\\Misc_Text_Shake", "Acme\\Gobo_02", "Acme\\Gobo_01", "Generic\\Misc_Gobo_Shift_S"]
            .iter()
            .enumerate()
            .map(|(k, l)| WheelSlot { image: l.to_string(), ..WheelSlot::new(k as u8 * 10, l) })
            .collect();
        assert_eq!(gobo_slots(&lib), vec![1, 2], "{:?}", gobo_slots(&lib));
        assert!(has_gobos(&d) && can_shake(&d) && can_spin(&d) && has_prism(&d, true) && sizes_beam(&d));
        assert!(!has_gobos(&par()) && !has_prism(&par(), false) && !sizes_beam(&par()));
        let all: Vec<u32> = e.show.patch.iter().map(|f| f.id).collect();
        let offered = gobo_choices(&e.show, &all);
        assert_eq!(offered.iter().map(|g| (g.n, g.slot, g.name.as_str(), g.lights)).collect::<Vec<_>>(), vec![(1, 1, "Gobo 1", 2), (2, 2, "Gobo 2", 2), (3, 3, "Gobo 3", 2)]);
        // the second gobo in both heads; a wheel with fewer starts again
        e.super_override.set_gobo(Some(2));
        let o = run(&mut e, 0.02);
        assert_eq!((o[3], o[11]), (19, 19));
        assert!(e.super_override.active() && e.super_override.parts().iter().any(|p| p.1 == "Gobo 2"));
        e.super_override.set_gobo(Some(5));
        assert_eq!(run(&mut e, 0.02)[3], 19, "gobo 5 of 3 = gobo 2");
        // shaking: its shake range; turning: the rotation channel
        e.super_override.gobo_move = Some(GoboMove::Shake);
        assert_eq!(run(&mut e, 0.02)[3], 76);
        e.super_override.gobo_move = Some(GoboMove::Spin);
        let o = run(&mut e, 0.02);
        assert_eq!(o[3], 19);
        assert!(o[4] > 0 && o[4] < 128, "turning slowly one way: {}", o[4]);
        // changing every bar, all together; each a different one
        e.super_override.gobo_move = None;
        e.super_override.set_gobo_fx(Some(GoboFx::Change));
        assert_eq!(e.super_override.gobo, None);
        e.super_override.bpm = 60.0;
        let first = run(&mut e, 0.02);
        assert_eq!(first[3], first[11]);
        let next = run(&mut e, 4.5);
        assert_ne!(next[3], first[3], "the next gobo a bar later");
        e.super_override.set_gobo_fx(Some(GoboFx::Mixed));
        let o = run(&mut e, 0.02);
        assert_ne!(o[3], o[11]);
        // the prism in, turning, in and out on the beat
        e.super_override.prism = Some(PrismFx::In);
        assert_eq!(run(&mut e, 0.02)[5], 67);
        e.super_override.prism = Some(PrismFx::Turning);
        assert!(run(&mut e, 0.02)[5] >= 128);
        e.super_override.prism = Some(PrismFx::InAndOut);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..8 {
            seen.insert(run(&mut e, 1.0)[5]);
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), vec![3, 67], "out and in");
        // beams: tight = zoomed in, wide = zoomed out with frost, breathing goes between
        e.super_override.beam = Some(BeamFx::Tight);
        let o = run(&mut e, 0.02);
        assert!(o[6] < 50 && o[7] == 0, "{o:?}");
        e.super_override.beam = Some(BeamFx::Wide);
        let o = run(&mut e, 0.02);
        assert!(o[6] > 200 && o[7] > 100);
        e.super_override.beam = Some(BeamFx::Breathe);
        let zooms: Vec<u8> = (0..16).map(|_| run(&mut e, 0.5)[6]).collect();
        assert!(zooms.iter().min().unwrap() < &60 && zooms.iter().max().unwrap() > &190, "{zooms:?}");
        // the PAR is left as it is (no gobo, no prism, no zoom); turning one thing off at a time
        let words: Vec<Part> = e.super_override.parts().into_iter().map(|p| p.0).collect();
        assert!(words.contains(&Part::Gobo) && words.contains(&Part::Prism) && words.contains(&Part::Beam));
        e.super_override.stop(Part::Gobo);
        assert!(!e.super_override.gobos());
        e.release_super();
        assert!(!e.super_override.active());
        // over the web API's patch: picking a gobo stops gobos changing by themselves
        e.super_override.set_gobo_fx(Some(GoboFx::Change));
        e.super_override.patch(&serde_json::json!({"gobo": 3, "prism": "Turning", "beam": "Wide"})).unwrap();
        assert_eq!((e.super_override.gobo, e.super_override.gobo_fx), (Some(3), None));
        e.super_override.patch(&serde_json::json!({"gobo": 0})).unwrap();
        assert_eq!(e.super_override.gobo, None, "gobo 0 = their own");
        let _ = spots;
    }

    #[test]
    fn a_tap_sets_the_speed() {
        let mut s = SuperOverride::default();
        for k in 0..4 {
            s.tap(10.0 + k as f64 * 0.5);
        }
        assert_eq!(s.bpm, 120.0);
        s.light_fx = Some(LightFx::Chase);
        s.tick(0.0, 12.0);
        s.set_bpm(60.0, 13.0);
        assert!((s.beats(13.0) - 2.0).abs() < 1e-9, "carries on from where it was");
        s.release();
        assert!(!s.active() && s.bpm == 60.0);
    }
}
