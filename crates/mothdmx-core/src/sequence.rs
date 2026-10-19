//! Scenes, sequences and cues.
//!
//! How they behave:
//! * every channel in a step is **Off** (transparent – not part of the step),
//!   **Snap** (jumps) or **Fade** (cross-fades over the step's fade time);
//! * a step has a scene time (default 1000 ms) and a fade time;
//! * a cue holds 20 sequences that can run simultaneously, LTP between them;
//! * per-sequence options are the bit flags of SendMessage function 6.
//!
//! MothDMX adds effects to steps (`crate::effects`: flashing, chases, waves...) and how often a scene plays
//! (`Repeat`) and what comes after it (`Sequence::then`).

use crate::effects::Effect;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelMode {
    #[default]
    Off,
    Snap,
    Fade,
}

/// One value inside a step, addressed by fixture id + channel offset.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StepValue {
    pub fixture: u32,
    pub channel: usize,
    pub value: u8,
    pub mode: ChannelMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub values: Vec<StepValue>,
    /// How long the step is held before advancing ("scene time").
    pub scene_ms: u32,
    /// Cross-fade duration for channels in Fade mode.
    pub fade_ms: u32,
    /// Effects that run while the step plays (lights flashing, chasing, changing colour, moving).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
}

impl Default for Step {
    fn default() -> Self {
        Self { values: Vec::new(), scene_ms: 1000, fade_ms: 0, effects: Vec::new() }
    }
}

impl Step {
    pub fn set(&mut self, fixture: u32, channel: usize, value: u8, mode: ChannelMode) {
        if let Some(v) = self.values.iter_mut().find(|v| v.fixture == fixture && v.channel == channel) {
            v.value = value;
            v.mode = mode;
        } else {
            self.values.push(StepValue { fixture, channel, value, mode });
        }
    }

    pub fn get(&self, fixture: u32, channel: usize) -> Option<&StepValue> {
        self.values.iter().find(|v| v.fixture == fixture && v.channel == channel)
    }

    /// Nothing recorded in it: no values and no effects.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty() && self.effects.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Sequence {
    pub name: String,
    pub steps: Vec<Step>,
    /// How often it goes through its steps.
    #[serde(default, skip_serializing_if = "Repeat::is_forever")]
    pub repeat: Repeat,
    /// Scene to play when it has finished (index into `Show::sequences`); None = stop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<usize>,
    /// Kept from the Auto DJ's timeline (`wave::scene_at`): one of its "Kept moments", which the Auto DJ plays for a
    /// phrase when tapped (`AutoDj::play_kept`). Its steps span one bar.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
}

impl Sequence {
    pub fn new(name: impl Into<String>, steps: Vec<Step>) -> Self {
        Sequence { name: name.into(), steps, ..Default::default() }
    }
}

/// How often a scene or a show plays before it ends (and what is set to come after it starts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Repeat {
    /// Over and over until it is stopped. For a scene in the cue, the slot's Loop option decides.
    #[default]
    Forever,
    /// Once through.
    Once,
    /// This many times through.
    Times(u32),
    /// Over and over for this many milliseconds (it ends where it is when the time is up).
    For(u32),
}

impl Repeat {
    pub fn is_forever(&self) -> bool {
        *self == Repeat::Forever
    }

    /// Whether to go round again after `rounds` whole rounds (time limits are checked with `time_up`).
    pub fn again(self, rounds: u32) -> bool {
        match self {
            Repeat::Forever | Repeat::For(_) => true,
            Repeat::Once => false,
            Repeat::Times(n) => rounds < n.max(1),
        }
    }

    pub fn time_up(self, secs: f64) -> bool {
        matches!(self, Repeat::For(ms) if secs * 1000.0 >= ms as f64)
    }

    /// "plays 3 times", "plays for 0:20".
    pub fn describe(self) -> String {
        match self {
            Repeat::Forever => "repeats".into(),
            Repeat::Once => "plays once".into(),
            Repeat::Times(n) => format!("plays {n} times"),
            Repeat::For(ms) => format!("plays for {}", clock(ms)),
        }
    }
}

/// Milliseconds as "0:20" or "5:00".
pub fn clock(ms: u32) -> String {
    let s = (ms + 500) / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Bit flags of SendMessage function 6 ("Set sequence options"), verbatim.
pub mod flags {
    pub const RELEASE_ALL: u8 = 1;
    pub const LOOP: u8 = 2;
    pub const REVERSE: u8 = 4;
    pub const RANDOM: u8 = 8;
    pub const RESTORE: u8 = 16;
    pub const REACT_TO_SOUND: u8 = 32;
    pub const REACT_TO_TAP: u8 = 64;
    pub const DISABLE_FADES: u8 = 128;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackOptions(pub u8);

impl Default for PlaybackOptions {
    fn default() -> Self {
        PlaybackOptions(flags::LOOP)
    }
}

impl PlaybackOptions {
    pub fn has(self, f: u8) -> bool {
        self.0 & f != 0
    }
    pub fn toggle(&mut self, f: u8) {
        self.0 ^= f;
    }
}

/// One of the 20 sequence slots in a cue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CueSlot {
    /// Index into `Show::sequences`.
    pub sequence: Option<usize>,
    pub options: PlaybackOptions,
    /// Speed slider, 0..=255 where 128 = 100 % ("Sequence n speed" codes 156-175).
    pub speed: u8,
}

pub const CUE_SLOTS: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub name: String,
    pub slots: Vec<CueSlot>,
}

impl Default for Cue {
    fn default() -> Self {
        Self { name: "Cue 1".into(), slots: (0..CUE_SLOTS).map(|_| CueSlot { speed: 128, ..Default::default() }).collect() }
    }
}

/// Programmable override button (help page "Programmable override buttons").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct OverrideButton {
    pub label: String,
    /// The first step of this sequence is applied as override values.
    pub sequence: Option<usize>,
    /// true = flash (active while held), false = latch (toggle).
    pub flash: bool,
    /// "Disable all other buttons" when this one is selected.
    pub exclusive: bool,
}

pub const OVERRIDE_BUTTONS: usize = 32;
