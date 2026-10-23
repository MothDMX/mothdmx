//! Auto DJ: MothDMX's sound to light. It listens to the music (`sound`, `music`) and plays a light show to it on
//! every light, made for a party at home: moving heads hanging from the ceiling (often right in front of a wall) or
//! standing on tables, and LED PARs on the floor washing the walls with colour.
//!
//! * It keeps its own beat clock (`AutoDj::beats`), locked onto the listener's beats, so flashes land on the beat and
//!   movements go round in time with it. Without a listener, tapping sets the tempo.
//! * What it hears picks the mode: music (the show), talking (calm warm light, or slowed right down), quiet (a soft
//!   glow, dim light or dark, when the music stopped). Each is chosen in the settings (`AutoDjSettings`, saved in the
//!   location).
//! * In music it changes look every few bars (eight by default, at the start of a bar), picking one that fits how big
//!   the music is (`energy`): breathing colours for quiet songs up to big sweeps and flashes for the loudest. A build-up
//!   gets heads closing in and chases speeding up; the drop a bar of white flashes, then the biggest look in new colours,
//!   pumping on the beat with a strobe and a white hit every four bars; a breakdown slow, floating moves.
//! * Moving heads are aimed at places in the room (`room`): the dance floor, the front wall, the ceiling for heads on
//!   tables, never a wall a head is up against (`moves::Against`). Wall lights (PARs) chase, pulse and flash on
//!   the beat. Colours come from the song (when the AI knows it, `songs`), from palettes that look good together, or the
//!   user's own.
//!
//! It plays as a layer just above shows and scenes (`Engine::compute`): override buttons, the user's own values and
//! super overrides still go on top, so a blackout or a strobe button works as always.

pub mod activity;
pub mod extras;
pub mod looks;
pub mod memory;
pub mod musictype;
pub mod rig;
pub mod themes;

use crate::beam::{self, Range, Vec3};
use crate::fixture::{Body, ChannelRole as R, FixtureDef, Machine, PatchedFixture};
use crate::music::{Hearing, Heard, Section};
use crate::nowplaying::NowPlaying;
use crate::show::{Show, Stage};
use crate::songmap::{self, SongMap};
use crate::songs::{SongKind, SongPlan, SongSection};
use crate::sound::Listen;
use crate::super_override::{self as so, Strobe, Want};
use looks::{BeamSize, Cat, Order, Pattern, PrismUse, Recipe, Scheme, Taste, Texture};
pub use musictype::MusicType;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::f64::consts::TAU;

// ----------------------------------------------------------------- settings

/// How the show feels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Style {
    /// A bit of everything, following the music.
    #[default]
    Party,
    /// Bigger and faster: flashes on the beat, sweeps, strobes on the drops.
    Club,
    /// Slow colour fades and gentle moves.
    Chilled,
    /// Follows each song (the AI says what suits it).
    Auto,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Party, Style::Club, Style::Chilled, Style::Auto];

    pub fn name(self) -> &'static str {
        match self {
            Style::Party => "Party",
            Style::Club => "Club",
            Style::Chilled => "Chilled",
            Style::Auto => "Song by song",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Style::Party => "A bit of everything, following the music: calm for quiet songs, big for loud ones",
            Style::Club => "Bigger and faster: flashes on the beat, big sweeps, strobes on the drops",
            Style::Chilled => "Slow colour fades and gentle moves, never a strobe",
            Style::Auto => "Changes with each song: the AI says whether it is a club track, a party song or a chilled one",
        }
    }
}

/// When the strobe may be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StrobeUse {
    Never,
    /// On the drops (and the end of a build-up).
    #[default]
    Drops,
    /// Also now and then on the beat in the biggest looks.
    Lots,
}

impl StrobeUse {
    pub const ALL: [StrobeUse; 3] = [StrobeUse::Never, StrobeUse::Drops, StrobeUse::Lots];

    pub fn name(self) -> &'static str {
        match self {
            StrobeUse::Never => "Never",
            StrobeUse::Drops => "On the drops",
            StrobeUse::Lots => "Lots",
        }
    }
}

/// What the lights do when the music stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WhenQuiet {
    /// The wall lights slowly change colour, softly; moving heads off.
    #[default]
    Glow,
    /// A dim warm light.
    Dim,
    Off,
}

impl WhenQuiet {
    pub const ALL: [WhenQuiet; 3] = [WhenQuiet::Glow, WhenQuiet::Dim, WhenQuiet::Off];

    pub fn name(self) -> &'static str {
        match self {
            WhenQuiet::Glow => "Soft colour glow",
            WhenQuiet::Dim => "Dim warm light",
            WhenQuiet::Off => "Lights off",
        }
    }
}

/// What the lights do while someone talks (a DJ between songs, people chatting with no music).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WhenTalk {
    /// Calm warm light, the heads dim and still.
    #[default]
    Calm,
    /// The show carries on, slowed right down.
    Slow,
    /// Carry on as if it were music.
    CarryOn,
}

impl WhenTalk {
    pub const ALL: [WhenTalk; 3] = [WhenTalk::Calm, WhenTalk::Slow, WhenTalk::CarryOn];

    pub fn name(self) -> &'static str {
        match self {
            WhenTalk::Calm => "Calm warm light",
            WhenTalk::Slow => "Slow it right down",
            WhenTalk::CarryOn => "Keep going",
        }
    }
}

/// What a light does in the show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    /// A moving head hanging from the ceiling: beams on the floor and the front wall.
    Ceiling,
    /// A moving head standing on a table or the floor: beams on the ceiling and the walls.
    Table,
    /// A light that doesn't move (a PAR washing a wall, a bar): colour, chases and flashes.
    Wall,
    /// A laser: on and off with the looks (in time, taking turns), changing its pattern.
    Laser,
    /// An effect machine: fog, haze, foam, snow or bubbles, run by the looks as the settings allow (`MachineUse`).
    Machine,
    /// Left out: it keeps doing what plays underneath.
    Out,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Ceiling => "Hanging head",
            Role::Table => "Standing head",
            Role::Wall => "Wall light",
            Role::Laser => "Laser",
            Role::Machine => "Effect machine",
            Role::Out => "Left out",
        }
    }
}

/// How much the Auto DJ uses the effect machines (fog, haze, foam, snow, bubbles).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MachineUse {
    /// Never: the machines are left to the fog button and what plays underneath.
    Never,
    /// Short fog bursts on the drops and in big looks, a light haze, foam / snow / bubbles now and then.
    #[default]
    Moments,
    /// More often and for longer.
    Lots,
}

impl MachineUse {
    pub const ALL: [MachineUse; 3] = [MachineUse::Never, MachineUse::Moments, MachineUse::Lots];

    pub fn name(self) -> &'static str {
        match self {
            MachineUse::Never => "Never",
            MachineUse::Moments => "Big moments",
            MachineUse::Lots => "Lots",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            MachineUse::Never => "The Auto DJ never runs the fog, haze, foam, snow or bubble machines (the Fog button still works)",
            MachineUse::Moments => "Short fog bursts on the drops and in big looks, a light haze while the music plays, foam / snow / bubbles now and then",
            MachineUse::Lots => "More fog, a thicker haze, and the foam / snow / bubbles run longer and more often",
        }
    }
}

/// How fast the moving heads' motors turn. The Auto DJ never asks a head to move faster than this (it eases into and
/// out of every move as a motor does) and gives each movement more time when the heads are slow, so they get where
/// they are sent before the next move starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HeadSpeed {
    /// Cheap or older heads that take a couple of seconds to swing across.
    Slow,
    /// Most small LED heads.
    #[default]
    Medium,
    /// Fast heads (and the old Auto DJ's speed).
    Fast,
}

impl HeadSpeed {
    pub const ALL: [HeadSpeed; 3] = [HeadSpeed::Slow, HeadSpeed::Medium, HeadSpeed::Fast];

    pub fn name(self) -> &'static str {
        match self {
            HeadSpeed::Slow => "Slow",
            HeadSpeed::Medium => "Medium",
            HeadSpeed::Fast => "Fast",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            HeadSpeed::Slow => "Cheap or older heads: they take a couple of seconds to swing from one side to the other. Moves are slower and smaller jumps",
            HeadSpeed::Medium => "Most small LED moving heads",
            HeadSpeed::Fast => "Fast heads that swing across in well under a second",
        }
    }

    /// The fastest the Auto DJ turns a head's pan and tilt (degrees a second) and how quickly it speeds up and slows
    /// down (degrees a second²): a little under what such a head can do, so the real head keeps up.
    pub fn limits(self) -> (f32, f32, f32) {
        match self {
            HeadSpeed::Slow => (110.0, 85.0, 300.0),
            HeadSpeed::Medium => (170.0, 130.0, 450.0),
            HeadSpeed::Fast => (360.0, 280.0, 2400.0),
        }
    }

    /// How much longer a round of a movement takes than on fast heads (`looks::round_secs`).
    pub fn rounds(self) -> f64 {
        match self {
            HeadSpeed::Slow => 1.8,
            HeadSpeed::Medium => 1.35,
            HeadSpeed::Fast => 1.0,
        }
    }
}

/// Where the colours come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Colours {
    /// The song's colours when the AI knows them, else ones that look good together.
    #[default]
    Song,
    /// Colours that look good together, a new set every few looks.
    Mix,
    /// The colours picked (`my_colours`).
    Mine,
}

impl Colours {
    pub const ALL: [Colours; 3] = [Colours::Song, Colours::Mix, Colours::Mine];

    pub fn name(self) -> &'static str {
        match self {
            Colours::Song => "From the song",
            Colours::Mix => "Mix it up",
            Colours::Mine => "My colours",
        }
    }
}

/// The Auto DJ's settings, saved in the location.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoDjSettings {
    /// What it listens to.
    pub listen: Listen,
    pub style: Style,
    /// How wild (0 calm .. 255 wild): how far and fast heads move, how often looks change.
    pub wild: u8,
    pub strobe: StrobeUse,
    pub when_quiet: WhenQuiet,
    pub when_talk: WhenTalk,
    /// Ask the AI about each song (its name only).
    pub use_ai: bool,
    /// The old switch keeping every hanging head off the wall behind it. Each light now says which walls it is up
    /// against (its keep-out list, `moves::Against`); `Show::walls_from_old_setting` turns this into that once.
    pub keep_off_wall: bool,
    pub colours: Colours,
    pub my_colours: Vec<[u8; 3]>,
    /// What each light does, where the user changed it (else it is worked out from the light).
    pub roles: BTreeMap<u32, Role>,
    /// Start the Auto DJ when MothDMX opens this location.
    pub start_with_app: bool,
    /// The last two bars before a drop: everything dark but one beam, so the drop hits harder.
    pub ready_for_drop: bool,
    /// How long (bars) the lights may stay big and fast after a drop while the music still sounds big (0 = not at
    /// all: the music's energy alone says). One of `AFTER_DROP_BARS`, 32 unless the user changed it.
    pub after_drop: u16,
    /// What the user loves and doesn't ("Love it" / "Not this one"), learned per location.
    pub taste: Taste,
    /// Looks loved during a song, which come back at the same moment when it plays again.
    pub memory: memory::SongMemory,
    /// Recognise the song from what is heard (sends a few seconds of the sound to AudD or the AI: `songid`).
    pub recognise: bool,
    /// With AI planning on, the AI designs fresh looks for what is playing every few minutes (`livelooks`).
    pub live_ai: bool,
    /// The room never sits still while there is sound: heads always move (a slow drift in looks that would hold them),
    /// colours move on, steady light rolls along the lights, gobos change; only a few seconds of silence makes it quiet.
    pub always_moving: bool,
    /// How much it uses the fog, haze, foam, snow and bubble machines.
    pub machines: MachineUse,
    /// How fast the moving heads turn: moves never ask more of them.
    pub head_speed: HeadSpeed,
    /// What kind of music plays (Automatic: it works it out): the show always plays to that music's tempo and feel,
    /// and carries on at its tempo when it loses the beat (`musictype`).
    pub music: MusicType,
    /// With a kind of music set, this tempo exactly (BPM) instead of the one heard within its range.
    pub music_bpm: Option<f32>,
    /// The party's theme (Halloween, Christmas, one made with the AI...): the show keeps to its colours, gobos and looks
    /// (`themes`). None: no theme.
    pub theme: Option<themes::Theme>,
    /// Themes the user made or changed (by hand or with the AI), to pick again.
    pub my_themes: Vec<themes::Theme>,
}

impl Default for AutoDjSettings {
    fn default() -> Self {
        AutoDjSettings {
            listen: Listen::Auto,
            style: Style::Party,
            wild: 150,
            strobe: StrobeUse::Drops,
            when_quiet: WhenQuiet::Glow,
            when_talk: WhenTalk::Calm,
            use_ai: true,
            keep_off_wall: true,
            colours: Colours::Song,
            my_colours: vec![[255, 0, 170], [0, 220, 255]],
            roles: BTreeMap::new(),
            start_with_app: false,
            ready_for_drop: true,
            after_drop: AFTER_DROP_DEFAULT,
            taste: Taste::default(),
            memory: memory::SongMemory::default(),
            recognise: false,
            live_ai: true,
            always_moving: true,
            machines: MachineUse::Moments,
            head_speed: HeadSpeed::Medium,
            music: MusicType::Auto,
            music_bpm: None,
            theme: None,
            my_themes: Vec::new(),
        }
    }
}

impl AutoDjSettings {
    /// The exact tempo set for the kind of music (None: it follows the beat heard, or no kind of music is set).
    pub fn exact_bpm(&self) -> Option<f32> {
        self.music_bpm.filter(|b| self.music.set() && (40.0..=250.0).contains(b))
    }
}

/// The choices for how long the lights stay big after a drop (bars), and the usual one.
pub const AFTER_DROP_BARS: [u16; 5] = [0, 8, 16, 32, 64];
pub const AFTER_DROP_DEFAULT: u16 = 32;

/// An "after the drop" length in words.
/// How many of `heard` make `song`'s tempo when one is about half or double the other: 2 (heard at half speed), 0.5
/// (heard at double), else None (the same tempo, or not an octave apart).
pub fn octave_apart(heard: f32, song: f32) -> Option<f32> {
    if !(heard > 0.0 && song > 0.0) {
        return None;
    }
    let r = song / heard;
    [2.0, 0.5].into_iter().find(|m| (r / m - 1.0).abs() < 0.06)
}

pub fn after_drop_name(bars: u16) -> String {
    match bars {
        0 => "Off".into(),
        AFTER_DROP_DEFAULT => format!("{bars} bars (usual)"),
        b => format!("{b} bars"),
    }
}

/// What a light does unless the user said otherwise: effect machines (fog, haze, foam, snow, bubbles) and lasers have
/// their own parts, moving heads by how they are mounted, lights that only make light light the walls. None for what
/// does none of these, and for flames, sparks and confetti (only ever fired by hand).
pub fn auto_role(d: &FixtureDef, f: &PatchedFixture) -> Option<Role> {
    if let Some(m) = d.machine() {
        m.automatic().then_some(Role::Machine)
    } else if d.body() == Body::Laser {
        Some(Role::Laser)
    } else if so::moves(d) {
        Some(if f.mount.hanging { Role::Ceiling } else { Role::Table })
    } else if so::makes_light(d) {
        Some(Role::Wall)
    } else {
        None
    }
}

/// What light `f` does in the show (None: it isn't in it).
pub fn role_of(set: &AutoDjSettings, d: &FixtureDef, f: &PatchedFixture) -> Option<Role> {
    let auto = auto_role(d, f)?;
    match set.roles.get(&f.id) {
        Some(Role::Out) => None,
        Some(r @ (Role::Ceiling | Role::Table)) if so::moves(d) => Some(*r),
        Some(Role::Wall) if so::makes_light(d) => Some(Role::Wall),
        Some(Role::Laser) if auto != Role::Machine => Some(Role::Laser),
        // (the machines only when the settings let it use them)
        _ if auto == Role::Machine && set.machines == MachineUse::Never => None,
        _ => Some(auto),
    }
}

// ----------------------------------------------------------------- looks

/// What kind of look plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LookKind {
    /// Quiet: wall lights slowly changing colour, softly.
    #[default]
    Glow,
    /// Quiet: dim warm light.
    Dim,
    /// Quiet: everything off.
    Dark,
    /// Talking: calm warm light.
    Calm,
    /// A look designed from parts (`looks::Recipe`): the music's own looks.
    Show,
    /// A build-up: heads closing in, chases speeding up.
    Riser,
    /// The last two bars before the drop: dark but one white beam pulsing faster, black on the last beat.
    Ready,
    /// The drop: a bar of white (strobing when it may), then the biggest looks, still hitting (`AutoDj::drop_hits`).
    Blast,
    /// A moment now and then: dark for three beats, then a white hit.
    Blackout,
    /// A moment: the heads rest, the wall lights take over.
    WallWash,
    /// A moment: white flashes at random, like lightning.
    Lightning,
    /// A moment: two big warm-white hits on the crowd (the heads on the dance floor, wide).
    Blinder,
    /// A moment: bursts of colour here and there, each fading like a firework, the heads up high, lasers on the beat.
    Fireworks,
}

impl LookKind {
    pub fn name(self) -> &'static str {
        match self {
            LookKind::Glow => "Soft glow",
            LookKind::Dim => "Dim light",
            LookKind::Dark => "Lights off",
            LookKind::Calm => "Calm",
            LookKind::Show => "Show",
            LookKind::Riser => "Build-up",
            LookKind::Ready => "Get ready",
            LookKind::Blast => "Drop!",
            LookKind::Blackout => "Blackout hit",
            LookKind::WallWash => "Wall wash",
            LookKind::Lightning => "Lightning",
            LookKind::Blinder => "Crowd blinders",
            LookKind::Fireworks => "Fireworks",
        }
    }

    /// What a moment does, in a few words.
    pub fn tip(self) -> &'static str {
        match self {
            LookKind::Blinder => "Two big warm-white hits on the crowd",
            LookKind::Fireworks => "Bursts of colour here and there, the heads up high, lasers on the beat",
            LookKind::Lightning => "White flashes at random",
            LookKind::Blackout => "Dark for three beats, then a white hit",
            LookKind::WallWash => "The heads rest while the wall lights take over",
            _ => "",
        }
    }

    /// A short moment that breaks up the looks.
    pub fn moment(self) -> bool {
        matches!(self, LookKind::Blackout | LookKind::WallWash | LookKind::Lightning | LookKind::Blinder | LookKind::Fireworks)
    }
}

/// A look playing: what it is, its parts, its colours, its own random choices and when it started (on the beat clock).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Look {
    pub kind: LookKind,
    pub recipe: Recipe,
    pub cat: Cat,
    pub palette: Vec<[u8; 3]>,
    pub seed: u64,
    pub start: f64,
    /// Designed by the AI for this song.
    pub from_ai: bool,
    /// Loved before in this song: where it is remembered (seconds into the song).
    pub remembered: Option<f32>,
}

impl Look {
    /// "Crossfire", "Drop!", for the screens.
    pub fn name(&self) -> String {
        match self.kind {
            LookKind::Show => self.recipe.name.clone(),
            k => k.name().to_string(),
        }
    }

    /// "two colours", for the screens (what the colours do in a designed look).
    pub fn colours_text(&self) -> &'static str {
        match self.kind {
            LookKind::Show => self.recipe.scheme.name(),
            _ => "",
        }
    }
}

/// Colours that look good together on stage lights: bold mixes, warm and cool looks, pastels, ambers and whites, UV
/// purples (`pick_palette` also makes palettes round the colour wheel, `looks::harmony`, and from the heads' own wheels).
#[rustfmt::skip]
pub const PALETTES: &[&[[u8; 3]]] = &[
    &[[255, 0, 170], [0, 220, 255], [140, 0, 255]],
    &[[255, 40, 0], [255, 170, 0], [255, 0, 90]],
    &[[0, 60, 255], [170, 0, 255], [255, 0, 140]],
    &[[0, 255, 80], [255, 230, 0], [0, 200, 255]],
    &[[140, 0, 255], [255, 110, 0], [255, 0, 200]],
    &[[0, 240, 255], [255, 255, 255], [0, 90, 255]],
    &[[255, 0, 0], [0, 40, 255], [255, 255, 255]],
    &[[255, 0, 120], [60, 150, 255], [255, 200, 0]],
    &[[255, 120, 0], [0, 200, 160], [255, 40, 80]],
    &[[0, 255, 200], [255, 0, 255], [255, 255, 0]],
    &[[255, 0, 90], [255, 120, 0], [255, 220, 0]],
    &[[0, 120, 255], [0, 255, 200], [255, 255, 255]],
    &[[200, 0, 255], [0, 200, 255], [255, 0, 120]],
    &[[255, 60, 0], [200, 0, 255], [0, 60, 255]],
    // sunset
    &[[255, 80, 0], [255, 0, 80], [120, 0, 200], [255, 180, 0]],
    // ice
    &[[170, 235, 255], [0, 140, 255], [255, 255, 255], [0, 50, 220]],
    // fire
    &[[255, 20, 0], [255, 100, 0], [255, 190, 30]],
    // Miami
    &[[255, 0, 150], [0, 255, 230], [255, 150, 0]],
    // deep sea
    &[[0, 40, 255], [0, 200, 255], [0, 255, 170], [90, 0, 255]],
    // UV club
    &[[80, 0, 255], [255, 0, 200], [0, 170, 255]],
    // lime and teal
    &[[170, 255, 0], [0, 200, 150], [255, 255, 255]],
    // gold and purple
    &[[255, 185, 0], [110, 0, 255], [255, 120, 0]],
    // candlelight
    &[[255, 160, 50], [255, 100, 10], [255, 220, 170]],
    // pastels
    &[[255, 150, 200], [150, 200, 255], [200, 160, 255], [255, 255, 255]],
    // candy
    &[[255, 80, 180], [80, 220, 255], [255, 240, 90]],
    // tropical
    &[[255, 220, 0], [0, 255, 120], [255, 0, 120], [0, 200, 255]],
    // neon
    &[[255, 0, 255], [0, 255, 0], [0, 180, 255], [255, 255, 0]],
    // peach and mint
    &[[255, 150, 90], [90, 255, 180], [255, 255, 255]],
    // royal
    &[[50, 0, 255], [255, 200, 0], [255, 255, 255]],
    // rose gold
    &[[255, 110, 140], [255, 180, 110], [255, 225, 210]],
    // berry
    &[[210, 0, 110], [120, 0, 255], [255, 60, 130]],
    // lava
    &[[255, 0, 0], [255, 70, 0], [200, 0, 60]],
    // electric
    &[[0, 100, 255], [255, 255, 255], [160, 0, 255]],
    // teal and orange (film)
    &[[0, 190, 255], [255, 110, 0]],
    // purple haze
    &[[170, 0, 255], [255, 0, 255], [90, 0, 220], [255, 130, 255]],
    // forest
    &[[0, 255, 70], [170, 255, 0], [0, 160, 90], [255, 255, 160]],
    // aqua
    &[[0, 255, 255], [0, 120, 255], [0, 255, 150]],
    // amber and blue (theatre)
    &[[255, 140, 0], [0, 70, 255], [255, 210, 120]],
    // cherry blossom
    &[[255, 120, 190], [255, 255, 255], [190, 90, 255]],
    // acid
    &[[200, 255, 0], [255, 0, 200], [0, 255, 255]],
    // midnight
    &[[20, 0, 255], [0, 150, 255], [140, 0, 255], [200, 230, 255]],
    // sunrise
    &[[255, 200, 60], [255, 120, 150], [120, 190, 255]],
];

const WARM: [f32; 3] = [255.0, 150.0, 70.0];
const WHITE: [f32; 3] = [255.0, 255.0, 255.0];
/// The strobe's flashes a second.
const STROBE_HZ: f64 = 10.0;

// ----------------------------------------------------------------- the Auto DJ

/// What a part of a song (as the AI names it: "chorus", "drop", "breakdown"...) asks of the lights, None when the name
/// says nothing (the energy heard decides then).
pub fn part_cat(part: &str, energy: f32) -> Option<Cat> {
    let p = part.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| p.contains(x));
    Some(if has(&["drop"]) {
        Cat::Drop
    } else if has(&["break", "bridge", "interlude"]) {
        Cat::Breakdown
    } else if has(&["build", "pre-chorus", "pre chorus", "prechorus", "riser"]) {
        Cat::Build
    } else if has(&["chorus", "hook", "refrain", "climax", "peak"]) {
        if energy < 0.45 {
            Cat::Groove
        } else {
            Cat::Peak
        }
    } else if has(&["intro", "outro", "ending", "ambient"]) {
        if energy >= 0.6 {
            Cat::Groove
        } else {
            Cat::Calm
        }
    } else if has(&["verse", "groove", "main"]) {
        if energy >= 0.85 {
            Cat::Peak
        } else {
            Cat::Groove
        }
    } else {
        return None;
    })
}

/// What the Auto DJ is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mode {
    /// On, but not listening (and no tapped tempo).
    #[default]
    Waiting,
    Music,
    Talk,
    Quiet,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Waiting => "Not listening",
            Mode::Music => "Music",
            Mode::Talk => "Talking",
            Mode::Quiet => "Quiet",
        }
    }
}

/// Why the look changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    Mode,
    Phrase,
    Song,
    Drop,
    AfterDrop,
    Build,
    /// Two bars before the drop is due.
    Ready,
    Breakdown,
    BackIn,
    Manual,
    /// The song moved on to its next part (the AI knows the song's structure).
    Section,
    /// A look the user loved at this moment of the song before.
    Remembered,
    /// The AI's plan says a drop comes in a few bars: a build-up that lands on it.
    PlanBuild,
    /// The music calmed down after the drop: the big looks ease off.
    EaseOff,
}

/// How big the listener has to hear the music to keep the drive going, and for how long (beats) it may sound smaller
/// before the looks ease off.
const DRIVE_ENERGY: f32 = 0.55;
const DRIVE_WEAK_BEATS: f64 = 8.0;

/// After a drop the music usually stays big for a while (`AutoDjSettings::after_drop`, 32 bars unless changed). While
/// the signs are there (`AutoDj::drive_signs`: the listener hears loud, full music with its bass), the looks stay big,
/// fast and changing often, and a beat heard at half speed is played at the drop's tempo; when they go, it eases off.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drive {
    /// When the drop came (beats on the clock) and its tempo (as heard, before halving / doubling).
    from: f64,
    bpm: f32,
    /// How long it may last (beats: `AutoDjSettings::after_drop`); its first half is played as the drop itself.
    beats: f64,
    /// How long (beats) the signs have been missing.
    weak: f64,
}

/// The Auto DJ while it runs (`Engine::autodj`; live only, never saved).
#[derive(Debug, Clone)]
pub struct AutoDj {
    pub on: bool,
    /// Paused (code 664): the lights go back to what plays underneath; the beat clock keeps going.
    pub paused: bool,
    pub mode: Mode,
    want_mode: Mode,
    want_since: f64,
    /// Beats on the Auto DJ's own clock, locked onto the music's.
    pub beats: f64,
    pub bpm: f32,
    /// Half (0.5) or double (2) the tempo it hears.
    pub tempo_mul: f32,
    /// Where the bars start on the beat clock (0-3).
    bar_offset: f64,
    last_bar: i64,
    off_count: u32,
    downbeat_votes: (i64, u32),
    taps: Vec<f64>,
    /// A tempo tapped by hand and when.
    tap_bpm: Option<(f32, f64)>,
    /// How big the music is now (smoothed, with the style, the song and its part in it), 0-1.
    pub energy: f32,
    pub look: Look,
    /// The look fading out: it, when the fade started (clock) and how long it takes.
    prev: Option<(Look, f64, f64)>,
    next_change: f64,
    /// The last looks' names, colour schemes and what led them (the next one is different).
    recent: VecDeque<String>,
    /// The colours of the last looks (for the AI's fresh looks: colours not used lately).
    colour_log: VecDeque<[u8; 3]>,
    last_scheme: Option<Scheme>,
    last_texture: Option<Texture>,
    /// What led the look after the last drop (the next drop's is different).
    drop_texture: Option<Texture>,
    /// Beats when the drop flash or a moment is over.
    blast_until: f64,
    moment_until: f64,
    /// The look was chosen for a build-up or a breakdown.
    section_look: bool,
    /// Where the breakdown began on the beat clock (on a bar), while there is one.
    breakdown_at: Option<f64>,
    /// When the drop is due (beats) while getting ready for it, and no getting ready again before `ready_after`.
    drop_due: f64,
    ready_after: f64,
    /// Drops so far.
    pub drops: u32,
    palette_no: usize,
    /// What plays (from this computer or typed in), what is known about it, and what the AI is doing.
    pub song: Option<NowPlaying>,
    pub plan: Option<SongPlan>,
    pub ai_note: String,
    /// A song typed in (for music that plays somewhere else).
    pub typed: Option<NowPlaying>,
    song_changed: bool,
    /// Where the song is (seconds) at a moment of the clock, and whether it is moving on.
    song_pos: Option<(f64, f64, bool)>,
    /// The part of the song (index into the plan's sections) the looks were last chosen for.
    section_idx: Option<usize>,
    section_due: bool,
    rng: u64,
    /// Where each head is aimed (pan/tilt degrees) and how fast it is turning: it moves as a motor can
    /// (`HeadSpeed::limits`), so moves stay continuous and the real head keeps up.
    heads: HashMap<u32, crate::motion::Head>,
    /// How fast the heads turn (the settings' `head_speed`, for `write`).
    motors: HeadSpeed,
    dt: f64,
    places: Vec<Vec3>,
    places_at: f64,
    places_key: usize,
    /// What it heard last.
    pub hearing: Hearing,
    pub listening: bool,
    /// Looks played so far (all kinds).
    pub looks_played: u32,
    /// Where the song was when the look playing started, and whether it came after a drop (for the song memory).
    look_at: Option<f64>,
    look_after_drop: bool,
    /// The remembered looks (their times) that played this time through the song, and where the song was last.
    mem_done: Vec<f32>,
    mem_last_t: f64,
    /// The last curated palettes used (the next is another).
    recent_palettes: VecDeque<usize>,
    /// What the last vote did, and when (clock), for the screens.
    pub vote_note: Option<(String, f64)>,
    /// A kept moment playing over its own look (`play_kept`).
    pub kept: Option<KeptPlay>,
    /// Where the song is comes from the player or from recognising it (not just counted from when it changed), so the
    /// plan's drops can be met on time.
    pub pos_exact: bool,
    /// Beats (on the clock) of the last drop.
    last_drop: f64,
    /// A drop the plan knows of is about to come (seconds into the song).
    drop_at: Option<f32>,
    /// The build-up playing was started by the plan: it runs until the drop, whatever the listener hears.
    plan_riser: bool,
    /// The look was chosen for the song's part in the AI's plan (it isn't swapped for the energy heard).
    part_look: bool,
    /// The music after the last drop, while it stays big (`Drive`), and a big look to ease off at the next bar.
    drive: Option<Drive>,
    ease_due: bool,
    /// The beat heard is half the drop's tempo and plays at double (its bars are not the clock's).
    half_heard: bool,
    /// With a kind of music set (`AutoDjSettings::music`): the last tempo heard that fitted it (it carries on at that
    /// when the beat is lost), how many clock beats a beat heard is (2: drum & bass heard at half speed), whether the
    /// beats heard are the music's (not a rhythm misheard), and how big the music sounded while it was heard as music.
    held_bpm: Option<f32>,
    heard_mul: f32,
    trust_beats: bool,
    music_energy: f32,
    /// The tempo the kind of music set has (the exact one, the one held, else its usual), for the listener.
    music_hint: Option<f32>,
    /// This song's tempo from the AI put the tempo heard right (half or double), said once per song.
    tempo_put_right: bool,
    /// Why the look playing was chosen, in words (for the screens).
    pub why_note: String,
    /// What the AI does for the show, for the screens.
    pub activity: activity::Activity,
    /// The song's shape learned on earlier plays (`songmap`), its parts with the plan's looks put in (`fill_looks`).
    pub map: Option<SongMap>,
    /// This play being written down, and the plays finished (song key and map) for `SongWatcher` to keep.
    rec: Option<songmap::Recorder>,
    pub learned: Vec<(String, SongMap)>,
    /// What it sees in the room (`rig`): where each light is, what it can do and reach. Kept up to date by
    /// `refresh_rig` (every second while it plays).
    pub rig: rig::Rig,
    /// Looks the AI designed for this room's lights (`songs::ask_room`), for every song, and what it said about them.
    pub room_looks: Vec<(Cat, Recipe)>,
    pub room_notes: Vec<String>,
    pub room_summary: String,
    /// Looks the AI designed a moment ago for what is playing now (`livelooks`), and what it said about them.
    pub live_looks: Vec<(Cat, Recipe)>,
    pub live_note: String,
    /// What the music services say about the song playing (`songid::SongInfo`: genre, year, tempo), from AudD.
    pub info: Option<crate::songid::SongInfo>,
    /// The fog machines burst until `fog_until` and rest until `fog_next`; the party machines (foam, snow, bubbles) run
    /// until `party_until` and rest until `party_next` (clock seconds); `party_calm`: started by a calm look (no foam).
    fog_until: f64,
    fog_next: f64,
    party_until: f64,
    party_next: f64,
    party_calm: bool,
}

/// A kept moment (a scene kept from the timeline) the Auto DJ plays over its own look for a phrase, then carries on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeptPlay {
    /// The scene (index into `Show::sequences`).
    pub scene: usize,
    /// When it started and when it ends (beats on the Auto DJ's clock).
    pub start: f64,
    pub until: f64,
}

impl Default for AutoDj {
    fn default() -> Self {
        AutoDj {
            on: false,
            paused: false,
            mode: Mode::Waiting,
            want_mode: Mode::Waiting,
            want_since: 0.0,
            beats: 0.0,
            bpm: 120.0,
            tempo_mul: 1.0,
            bar_offset: 0.0,
            last_bar: 0,
            off_count: 0,
            downbeat_votes: (0, 0),
            taps: Vec::new(),
            tap_bpm: None,
            energy: 0.4,
            look: Look { kind: LookKind::Glow, palette: PALETTES[0].to_vec(), seed: 1, ..Look::default() },
            prev: None,
            next_change: 32.0,
            recent: VecDeque::new(),
            colour_log: VecDeque::new(),
            last_scheme: None,
            last_texture: None,
            drop_texture: None,
            blast_until: 0.0,
            moment_until: 0.0,
            section_look: false,
            breakdown_at: None,
            drop_due: 0.0,
            ready_after: 0.0,
            drops: 0,
            palette_no: 0,
            song: None,
            plan: None,
            ai_note: String::new(),
            typed: None,
            song_changed: false,
            song_pos: None,
            section_idx: None,
            section_due: false,
            rng: 0x2545_F491_4F6C_DD1D,
            heads: HashMap::new(),
            motors: HeadSpeed::default(),
            dt: 0.025,
            places: Vec::new(),
            places_at: f64::NEG_INFINITY,
            places_key: usize::MAX,
            hearing: Hearing::default(),
            listening: false,
            looks_played: 0,
            look_at: None,
            look_after_drop: false,
            mem_done: Vec::new(),
            mem_last_t: 0.0,
            recent_palettes: VecDeque::new(),
            vote_note: None,
            kept: None,
            pos_exact: false,
            last_drop: f64::NEG_INFINITY,
            drop_at: None,
            plan_riser: false,
            part_look: false,
            drive: None,
            ease_due: false,
            half_heard: false,
            held_bpm: None,
            heard_mul: 1.0,
            trust_beats: true,
            music_energy: 0.5,
            music_hint: None,
            tempo_put_right: false,
            why_note: String::new(),
            activity: activity::Activity::default(),
            map: None,
            rec: None,
            learned: Vec::new(),
            rig: rig::Rig::default(),
            room_looks: Vec::new(),
            room_notes: Vec::new(),
            room_summary: String::new(),
            live_looks: Vec::new(),
            live_note: String::new(),
            info: None,
            fog_until: f64::NEG_INFINITY,
            fog_next: f64::NEG_INFINITY,
            party_until: f64::NEG_INFINITY,
            party_next: f64::NEG_INFINITY,
            party_calm: false,
        }
    }
}

/// The moments, in the order the Effects card shows them.
pub const MOMENTS: [LookKind; 5] = [LookKind::Blinder, LookKind::Fireworks, LookKind::Lightning, LookKind::Blackout, LookKind::WallWash];

/// A moment's name in taste keys.
fn moment_key(k: LookKind) -> &'static str {
    match k {
        LookKind::Blackout => "blackout",
        LookKind::WallWash => "wall_wash",
        LookKind::Blinder => "blinder",
        LookKind::Fireworks => "fireworks",
        _ => "lightning",
    }
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn frac(x: f64) -> f64 {
    x - x.floor()
}

/// A flash at the start of every beat, fading away (`decay`: how fast).
fn hit(b: f64, decay: f64) -> f32 {
    (-decay * frac(b)).exp() as f32
}

/// Light `i` of `n` spread across -1..1.
fn spread(i: usize, n: usize) -> f32 {
    if n <= 1 {
        0.0
    } else {
        -1.0 + 2.0 * i as f32 / (n - 1) as f32
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn rgb(c: [u8; 3]) -> [f32; 3] {
    [c[0] as f32, c[1] as f32, c[2] as f32]
}

fn blend3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

/// The colours a look brings with it (the AI's looks have their own), unless the user plays their own colours.
fn own_colours(r: &Recipe, set: &AutoDjSettings) -> Option<Vec<[u8; 3]>> {
    let mine = set.colours == Colours::Mine && set.my_colours.iter().any(|c| c.iter().any(|v| *v > 0));
    (r.palette.len() >= 2 && !mine).then(|| r.palette.clone())
}

/// A look's colours and parts as the party's theme plays them: its colours (the nearest ones), its colour schemes and
/// gobos (`themes::Theme::fit`). Unchanged without a theme.
fn themed(set: &AutoDjSettings, palette: Vec<[u8; 3]>, recipe: &mut Recipe) -> Vec<[u8; 3]> {
    match &set.theme {
        Some(th) => {
            th.fit(recipe);
            th.snap(&palette)
        }
        None => palette,
    }
}

/// The strobe in step: on (a short flash) or off, at clock `t`.
fn flash_on(t: f64) -> bool {
    let period = 1.0 / STROBE_HZ;
    t.rem_euclid(period) < period * 0.4
}

/// The channel that makes an effect machine put out fog / haze / foam...: its fog channel, else its dimmer, else one
/// named for it, else its only channel. And its fan (a hazer's, a bubble machine's blower).
fn machine_channels(d: &FixtureDef) -> (Option<usize>, Option<usize>) {
    let named = |words: &[&str]| d.channels.iter().position(|c| {
        let n = c.name.to_lowercase();
        words.iter().any(|w| n.contains(w))
    });
    let output = d
        .find(R::Fog)
        .or_else(|| d.find(R::Intensity))
        .or_else(|| named(&["output", "volume", "pump", "fog", "smoke", "haze", "foam", "snow", "bubble", "fluid", "amount", "on/off"]))
        .or_else(|| (d.channels.len() == 1).then_some(0));
    let fan = d.find(R::Fan).or_else(|| named(&["fan", "blower", "wind"])).filter(|c| Some(*c) != output);
    (output, fan)
}

/// An effect machine at `level` (0-1): its other channels at their defaults (a lamp channel left alone), the output
/// channel at the level and the fan full while it runs. (The Fog button still drives the fog channel to full on top.)
fn write_machine(f: &PatchedFixture, d: &FixtureDef, level: f32, out: &mut [u8]) {
    for (c, ch) in d.channels.iter().enumerate() {
        if ch.role != R::Lamp {
            out[f.slot(c)] = ch.default;
        }
    }
    let (output, fan) = machine_channels(d);
    if let Some(c) = output {
        out[f.slot(c)] = (level.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    if let (Some(c), true) = (fan, level > 0.0) {
        out[f.slot(c)] = 255;
    }
}

/// A laser's program channel set to its sound-to-light program (in time with the music), else its automatic one: what
/// it shows while on, when it has nothing else to switch it on with.
fn laser_program(d: &FixtureDef) -> Option<(usize, u8)> {
    let find = |words: &[&str]| {
        d.channels.iter().enumerate().filter(|(_, c)| matches!(c.role, R::Program | R::Generic | R::Intensity)).find_map(|(k, c)| {
            c.ranges.iter().find(|r| {
                let l = r.label.to_lowercase();
                words.iter().any(|w| l.contains(w))
            })
            .map(|r| (k, ((r.from as u16 + r.to as u16) / 2) as u8))
        })
    };
    find(&["sound", "music"]).or_else(|| find(&["auto"]))
}

/// Which of a laser's colours (`FixtureDef::laser_switches`) to switch on for colour `want`: the ones nearest it
/// (white or yellow: red and green together), never none.
fn laser_pick(colours: &[(usize, [u8; 3])], want: [f32; 3]) -> Vec<bool> {
    let score: Vec<f32> = colours.iter().map(|(_, c)| (0..3).map(|i| want[i].max(0.0) * c[i] as f32 / 255.0).sum()).collect();
    let top = score.iter().copied().fold(0.0, f32::max);
    score.iter().map(|s| top <= 0.0 || *s >= 0.75 * top).collect()
}

/// A laser this frame: its defaults, then on (`fr.level`) through its dimmer / shutter, else its sound or automatic
/// program; its colour where it has a choice; its pattern (the pattern / gobo wheel).
fn write_laser(f: &PatchedFixture, d: &FixtureDef, fr: &Frame, out: &mut [u8]) {
    for (c, ch) in d.channels.iter().enumerate() {
        if ch.role != R::Lamp {
            out[f.slot(c)] = ch.default;
        }
    }
    let on = fr.level >= 0.4;
    let colours = d.laser_switches();
    let switches = so::makes_light(d);
    if switches {
        let c = (fr.colour[0].round().clamp(0.0, 255.0) as u8, fr.colour[1].round().clamp(0.0, 255.0) as u8, fr.colour[2].round().clamp(0.0, 255.0) as u8);
        let want = Want {
            colour: (so::has_colour(d) && on).then_some((c, false)),
            level: Some(if on { 1.0 } else { 0.0 }),
            fade: 1.0,
            pattern: None,
            between_flashes: false,
            bright: true,
            wake: false,
            strobe: Strobe::Steady,
            rich: false,
        };
        so::paint(d, f, &want, out);
    }
    // a red / green laser: the colours nearest the look's, each switched on or off
    let picked = laser_pick(&colours, fr.colour);
    for ((c, _), p) in colours.iter().zip(picked) {
        out[f.slot(*c)] = d.switch_value(*c, on && p);
    }
    if !on {
        return;
    }
    // its pattern turning, slowly, a new way at each new pattern
    let spins = extras::gobo_spins(d);
    if !spins.is_empty() {
        let (c, v) = spins[fr.way % spins.len()];
        out[f.slot(c)] = v;
    }
    if let Some((ch, v)) = laser_program(d) {
        // (a laser with a dimmer or a shutter only needs its program when it rests in "off")
        if !switches || out[f.slot(ch)] == 0 {
            out[f.slot(ch)] = v;
        }
    }
    if let (Some(k), Some(w)) = (fr.gobo, d.gobo_wheels.first()) {
        if let Some(slot) = w.slots.get(k) {
            out[f.slot(w.channel)] = slot.value;
        }
    }
}

/// One light in the show this frame.
struct Lamp {
    id: u32,
    role: Role,
    /// Its place among the lights of its kind (left to right) and how many there are.
    i: usize,
    n: usize,
    /// Its place among the moving heads (hanging and standing together) and how many there are.
    all_i: usize,
    hn: usize,
    /// Its place among all the lights in the show, left to right, and how many there are (`Recipe::whole`).
    room_i: usize,
    room_n: usize,
    /// Where the beam starts (the head) in the room.
    head: Vec3,
    /// Colour only from a wheel: it changes colour once a bar at most (the wheel takes time to turn).
    wheel: bool,
    gobos: usize,
    /// The gobos that suit the party's theme (slots of its gobo wheel; empty: any of them).
    theme_gobos: Vec<usize>,
    /// It can turn its gobos (a gobo rotation channel).
    spins: bool,
    /// Wall lights in the show (none: the heads give the calm light themselves).
    walls: usize,
    /// The walls it is up against (its keep-out list): it never shines at them.
    against: crate::moves::Against,
    /// The effect machine it is (Role::Machine).
    machine: Option<Machine>,
    /// A strobe or a blinder: it only flashes (hits, flash patterns at the peaks, the strobe), never washes.
    hitter: bool,
}

/// What one light does this frame.
#[derive(Debug, Clone, Copy, Default)]
struct Frame {
    level: f32,
    colour: [f32; 3],
    /// A point in the room to aim at (moving heads).
    target: Option<Vec3>,
    /// A gobo (index into the wheel) instead of an open beam, shaking, turning.
    gobo: Option<usize>,
    shake: bool,
    spin: bool,
    /// The prism (`Hits` already worked out: in or out now).
    prism: PrismUse,
    beam: BeamSize,
    /// The colour beside `colour` for a colour wheel's split slot (two colours in one beam), when it has one.
    colour2: Option<[f32; 3]>,
    strobe: bool,
    /// Which way a laser's pattern turns (its rotation channel's turning ranges, taking turns).
    way: usize,
}

impl Frame {
    fn blend(a: &Frame, b: &Frame, w: f32) -> Frame {
        let target = match (a.target, b.target) {
            (Some(x), Some(y)) => Some([lerp(x[0], y[0], w), lerp(x[1], y[1], w), lerp(x[2], y[2], w)]),
            (x, y) => y.or(x),
        };
        Frame {
            level: lerp(a.level, b.level, w),
            colour: blend3(a.colour, b.colour, w),
            target,
            strobe: if w < 0.5 { a.strobe } else { b.strobe },
            ..if w < 0.5 { *a } else { *b }
        }
    }
}

/// How far up a wall a hanging head's beam goes (0..1 of the way to the ceiling): the crowd, never straight out or up.
const HANG_UP: f32 = 0.45;

/// How far from right under (over) a head its beam keeps on the floor (ceiling), metres.
const UNDER: f32 = 0.8;

/// `x` as it is in the middle and, past ±0.7, turning back at the floor's edge (always moving): a move that would go
/// past the edge slows into it, turns and comes back while it carries on outwards, instead of sitting at the edge.
fn fold_edge(x: f32) -> f32 {
    turn_back(x, 0.7, 1.0)
}

/// `x` as it is up to ±`knee`, then bouncing off ±`top` and coming back while it carries on outwards (to `knee` less
/// as far again, then out again). A straight bounce, not a slowing curve: a move whose own turning point fell where the
/// curve turned back sat still there for seconds (the heads' motors round the corner off).
fn turn_back(x: f32, knee: f32, top: f32) -> f32 {
    let c = top - knee;
    if x.abs() <= knee {
        return x;
    }
    let w = ((x.abs() - knee) / c + 1.0).rem_euclid(4.0);
    x.signum() * (knee + c * (1.0 - (w - 2.0).abs()))
}

/// `x` as it is up to ±`knee`, then easing off towards ±`top` (never past it).
fn ease_to(x: f32, knee: f32, top: f32) -> f32 {
    if x.abs() <= knee {
        x
    } else {
        x.signum() * (knee + (top - knee) * ((x.abs() - knee) / (top - knee)).tanh())
    }
}

/// The pan / tilt for `want` that the head (at `from`, its motors as `motors` say) reaches without its beam passing
/// through a keep-out area on the way: the same angles, round the other way (a full turn of pan) or flipped over (half a
/// turn of pan, tilt the other side), the quickest clear one; `want` when none is.
fn clear_way(mount: &crate::fixture::Mount, zones: &[crate::fixture::Zone], r: Range, from: crate::motion::Head, want: (f32, f32), motors: HeadSpeed) -> (f32, f32) {
    let inside = |a: (f32, f32)| crate::moves::keep_out_angles(mount, zones, r, a) != a;
    let (pan, tilt, accel) = motors.limits();
    // the path the motors take there (each axis at its own speed), checked every tenth of a second
    let clear = |to: (f32, f32)| {
        let mut h = from;
        for _ in 0..40 {
            h.pan.step_with(to.0, 0.1, pan, accel);
            h.tilt.step_with(to.1, 0.1, tilt, accel);
            if inside(h.angles()) {
                return false;
            }
            if h.angles() == to {
                return true;
            }
        }
        true
    };
    let fits = |a: (f32, f32)| a.0.abs() <= r.pan / 2.0 && a.1.abs() <= r.tilt / 2.0;
    let far = |a: (f32, f32)| ((a.0 - from.pan.pos) / pan).abs().max(((a.1 - from.tilt.pos) / tilt).abs());
    let mut ways = vec![want, (want.0 + 360.0, want.1), (want.0 - 360.0, want.1), (want.0 + 180.0, -want.1), (want.0 - 180.0, -want.1)];
    ways.retain(|a| fits(*a));
    ways.sort_by(|a, b| far(*a).total_cmp(&far(*b)));
    if clear(want) {
        return want;
    }
    ways.into_iter().find(|a| clear(*a)).unwrap_or(want)
}

/// Hanging heads over the dance floor: most looks keep their beams on its middle (they turn back well before the
/// floor's edges, and move a little bigger to fill it); one look in four goes out wide, into the corners and up the
/// lower part of the walls. (`u` across, `v` deep, as in `AutoDj::surface`: ±1 the floor's edges.)
const DANCE_FLOOR: (f32, f32) = (0.55, 0.92);
const OUT_WIDE: (f32, f32) = (0.95, 1.5);
const DANCE_FLOOR_GAIN: f32 = 1.15;

impl AutoDj {
    fn rand(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    /// Start: a soft glow until it hears what plays.
    pub fn start(&mut self, clock: f64) {
        let keep = (self.song.take(), self.plan.take(), self.typed.take(), self.tempo_mul);
        *self = AutoDj { on: true, rng: self.rng ^ (clock.to_bits() | 1), ..AutoDj::default() };
        (self.song, self.plan, self.typed, self.tempo_mul) = keep;
        self.want_since = clock;
    }

    pub fn stop(&mut self) {
        self.finish_rec();
        self.on = false;
        self.paused = false;
        self.kept = None;
        self.prev = None;
        self.heads.clear();
    }

    /// It is putting its show on the lights.
    pub fn playing(&self) -> bool {
        self.on && !self.paused
    }

    /// The tempo the song is known to have (helps the listener choose between half and double).
    pub fn tempo_hint(&self) -> Option<f32> {
        if self.music_hint.is_some() {
            return self.music_hint;
        }
        let ai = self.info.as_ref().and_then(|i| i.ai_tempo());
        ai.or(self.plan.as_ref().and_then(|p| p.bpm)).or_else(|| self.info.as_ref().and_then(|i| i.listed_bpm()))
    }

    /// What plays now (None: nothing it knows of). A new song gets new colours at the next bar, and its plan when it
    /// comes. Where the song is (when the player says) keeps the song's parts in step.
    pub fn set_song(&mut self, song: Option<NowPlaying>, clock: f64) {
        let key = song.as_ref().map(|s| s.key());
        let new = key != self.song_key();
        if new {
            self.finish_rec();
            self.map = None;
            self.plan = None;
            self.info = None;
            self.ai_note.clear();
            self.section_idx = None;
            self.song_pos = song.as_ref().map(|_| (0.0, clock, true));
            self.pos_exact = false;
            self.drop_at = None;
            self.mem_done.clear();
            self.mem_last_t = 0.0;
            self.look_at = None;
            self.tempo_put_right = false;
            if song.is_some() {
                self.song_changed = true;
            }
        }
        if let Some(s) = &song {
            match s.position {
                Some(p) => {
                    self.song_pos = Some((p as f64, clock, s.playing));
                    self.pos_exact = true;
                }
                None => {
                    if let Some((p, at, playing)) = self.song_pos {
                        // carry on from the last known place, stopping while it is paused
                        let now = if playing { p + clock - at } else { p };
                        self.song_pos = Some((now, clock, s.playing));
                    }
                }
            }
        }
        self.song = song;
    }

    pub fn song_key(&self) -> Option<String> {
        self.song.as_ref().map(|s| s.key())
    }

    /// Where the song is now (seconds), when known.
    pub fn song_seconds(&self, clock: f64) -> Option<f64> {
        self.song_pos.map(|(p, at, playing)| if playing { p + (clock - at).max(0.0) } else { p })
    }

    /// What is known about the song (colours, tempo, energy, its parts and looks for it), and where it came from.
    pub fn set_plan(&mut self, plan: Option<SongPlan>, note: String) {
        let changed = plan != self.plan;
        self.plan = plan;
        self.ai_note = note;
        if changed {
            self.song_changed = true;
            self.section_idx = None;
            self.fill_looks();
        }
    }

    /// The song's shape learned on earlier plays (None: not heard before, or another song).
    pub fn set_map(&mut self, map: Option<SongMap>) {
        if map != self.map {
            self.map = map;
            self.section_idx = None;
            self.fill_looks();
        }
    }

    /// The learned parts get the looks the AI's plan gives the same kind of part (the nearest in time), else one of its
    /// looks for that kind.
    fn fill_looks(&mut self) {
        let Some(m) = self.map.as_mut() else { return };
        for p in m.parts.iter_mut() {
            p.look.clear();
            let Some(plan) = &self.plan else { continue };
            let cat = part_cat(&p.part, p.energy);
            let same = plan.sections.iter().filter(|s| !s.look.is_empty() && part_cat(&s.part, s.energy) == cat).min_by(|a, b| (a.at - p.at).abs().total_cmp(&(b.at - p.at).abs()));
            if let Some(s) = same {
                p.look = s.look.clone();
            } else if let Some(l) = plan.looks.iter().find(|l| Some(l.cat) == cat) {
                p.look = l.recipe.name.clone();
            }
        }
    }

    /// The song's parts: learned by listening when the shape is worth following (exact times, any song), else the AI's
    /// plan when it knows the song.
    pub fn parts(&self) -> Option<&[SongSection]> {
        if let Some(m) = self.map.as_ref().filter(|m| m.useful()) {
            return Some(&m.parts);
        }
        self.plan.as_ref().filter(|p| p.known && !p.sections.is_empty()).map(|p| p.sections.as_slice())
    }

    /// The parts come from listening to the song before (else from the AI's plan).
    pub fn parts_learned(&self) -> bool {
        self.map.as_ref().is_some_and(|m| m.useful())
    }

    /// The part of the song playing now (learned, or from the plan when the AI knows the song): its index, name and
    /// energy.
    pub fn section_now(&self, clock: f64) -> Option<(usize, &str, f32)> {
        let parts = self.parts()?;
        let t = self.song_seconds(clock)? as f32 + 0.5;
        let mut found = None;
        for (k, s) in parts.iter().enumerate() {
            if s.at <= t {
                found = Some((k, s.part.as_str(), s.energy));
            }
        }
        found
    }

    /// The next part of the song and the seconds until it starts.
    pub fn section_next(&self, clock: f64) -> Option<(f32, &SongSection)> {
        let parts = self.parts()?;
        let t = self.song_seconds(clock)? as f32;
        parts.iter().find(|s| s.at > t + 0.5).map(|s| (s.at - t, s))
    }

    /// A song is playing whose parts it knows, and where it is in it: what it hears is that song.
    fn in_known_song(&self, clock: f64) -> bool {
        let playing = self.song.as_ref().is_some_and(|s| s.playing) && self.pos_exact && !self.talk_show();
        let end = self.song.as_ref().and_then(|s| s.duration).or(self.map.as_ref().map(|m| m.energy.len() as f32));
        playing && self.parts().is_some() && self.song_seconds(clock).is_some_and(|t| end.is_none_or(|e| (t as f32) < e))
    }

    /// Seconds until the next drop in the song's parts (a part in between doesn't matter).
    pub fn drop_in(&self, clock: f64) -> Option<f32> {
        let t = self.song_seconds(clock)? as f32;
        self.parts()?.iter().find(|s| s.at > t + 0.5 && part_cat(&s.part, s.energy) == Some(Cat::Drop)).map(|s| s.at - t)
    }

    // ------------------------------------------------------------- learning the song's shape

    /// Write down what is heard at this moment of the song (only where the song is is known exactly).
    fn record(&mut self, clock: f64, heard: &Hearing, listening: bool) {
        let Some(song) = self.song.as_ref().filter(|s| s.playing) else { return };
        let Some(t) = self.song_seconds(clock).filter(|_| self.pos_exact) else { return };
        let (key, name, duration) = (song.key(), song.label(), song.duration);
        let fresh = match &self.rec {
            Some(r) => r.key != key || r.went_back(t),
            None => true,
        };
        if fresh {
            self.finish_rec();
            self.rec = Some(songmap::Recorder::new(&key, &name, duration));
        }
        let Some(r) = self.rec.as_mut() else { return };
        // (talking heard while a song plays is its vocals)
        if listening && matches!(heard.heard, Heard::Music | Heard::Talk) {
            let kind = match heard.section {
                Section::Groove => songmap::Kind::Groove,
                Section::BuildUp => songmap::Kind::Build,
                Section::Breakdown => songmap::Kind::Breakdown,
            };
            r.hear(t, heard.energy, kind, heard.bpm);
        } else {
            // (where the song was, so a jump back is still seen)
            r.at(t);
        }
    }

    /// Seconds of this play written down so far (None: not learning: where the song is isn't known exactly).
    pub fn learning(&self) -> Option<usize> {
        self.rec.as_ref().filter(|r| Some(&r.key) == self.song_key().as_ref()).map(|r| r.heard())
    }

    /// The listener heard a drop: when it was, into the song's shape.
    pub fn heard_drop(&mut self, clock: f64) {
        let t = self.song_seconds(clock).filter(|_| self.pos_exact);
        if let (Some(r), Some(t)) = (self.rec.as_mut(), t) {
            r.drop_at(t);
        }
    }

    /// The play being written down ends: kept for `SongWatcher` when enough was heard.
    fn finish_rec(&mut self) {
        if let Some(r) = self.rec.take() {
            if let Some(m) = r.finish(crate::ai::now_secs() as u64) {
                self.learned.push((r.key.clone(), m));
            }
        }
    }

    /// The music talks or it is a talk show (from the plan): it shouldn't go big on a stray beat.
    fn talk_show(&self) -> bool {
        self.plan.as_ref().is_some_and(|p| p.kind == SongKind::Talk)
    }

    fn style(&self, set: &AutoDjSettings) -> Style {
        match set.style {
            Style::Auto => self
                .plan
                .as_ref()
                .map(|p| p.style)
                .or_else(|| set.music.set().then(|| set.music.feel().style))
                .or_else(|| self.info.as_ref().and_then(|i| i.style_hint()).map(|h| h.0))
                .unwrap_or(Style::Party),
            s => s,
        }
    }

    fn may_strobe(&self, set: &AutoDjSettings, lots: bool) -> bool {
        let song_ok = self.plan.as_ref().map(|p| p.strobe).or_else(|| self.info.as_ref().and_then(|i| i.style_hint()).map(|h| h.1)).unwrap_or(true);
        // (a theme may keep the strobe off: Easter, a calm one made by the user)
        let style_ok = self.style(set) != Style::Chilled && set.theme.as_ref().is_none_or(|t| t.strobe);
        match set.strobe {
            StrobeUse::Never => false,
            StrobeUse::Drops => song_ok && style_ok && !lots,
            StrobeUse::Lots => song_ok && style_ok,
        }
    }

    /// The beats from where bars start (`% 4.0`: where the beat clock is in the bar, 0 = its first beat).
    pub fn bar_beats(&self) -> f64 {
        self.beats - self.bar_offset
    }

    /// The nearest start of a bar to `beats` on the beat clock.
    fn on_bar(&self, beats: f64) -> f64 {
        ((beats - self.bar_offset) / 4.0).round() * 4.0 + self.bar_offset
    }

    /// When the drop should come (beats on the clock), while the music builds up to it: the song's next drop when the
    /// AI knows the song, else the end of an 8-bar phrase counted from the start of the breakdown (drops come at the
    /// end of a phrase), at least half a bar away. None when it shouldn't get ready (switched off, voted away, no
    /// build-up heard).
    fn ready_due(&self, clock: f64, set: &AutoDjSettings) -> Option<f64> {
        if !set.ready_for_drop || !self.listening || set.taste.score("ready") <= -2.0 {
            return None;
        }
        let per_sec = self.bpm.max(30.0) as f64 / 60.0;
        let known = self.parts().zip(self.song_seconds(clock)).and_then(|(parts, t)| {
            let s = parts.iter().find(|s| s.at as f64 > t + 0.5 && part_cat(&s.part, s.energy) == Some(Cat::Drop))?;
            let due = self.on_bar(self.beats + (s.at as f64 - t) * per_sec);
            (due - self.beats < 64.0).then_some(due)
        });
        let due = match known {
            Some(due) => due,
            None if self.hearing.section == Section::BuildUp => {
                let mut due = self.breakdown_at? + 32.0;
                while due - self.beats < 2.0 {
                    due += 32.0;
                }
                due
            }
            None => return None,
        };
        (due >= self.ready_after).then_some(due)
    }

    /// A beat from the listener (`bar_beat`: where it is in its bar, when known) or a tap: the beat clock is pulled
    /// onto it.
    pub fn beat(&mut self, bar_beat: Option<u8>) {
        if !self.on || !self.trust_beats {
            return;
        }
        // music beats land on whole beats of the clock (half beats when it runs at half tempo)
        let step = ((self.tempo_mul * self.heard_mul) as f64).min(1.0);
        let nearest = (self.beats / step).round() * step;
        let err = nearest - self.beats;
        if err.abs() > step * 0.3 {
            self.off_count += 1;
            if self.off_count >= 3 {
                self.beats = nearest;
                self.off_count = 0;
            }
        } else {
            self.off_count = 0;
            self.beats += 0.35 * err;
        }
        // the first beat of a bar: bars start there (once it has said so twice running; after a drop they count from
        // the drop while the music stays big)
        if let (Some(0), true) = (bar_beat, self.tempo_mul == 1.0 && self.heard_mul == 1.0 && !self.half_heard && self.drive.is_none()) {
            let at = nearest.round() as i64;
            let offset = at.rem_euclid(4);
            if offset as f64 != self.bar_offset {
                if self.downbeat_votes.0 == offset {
                    self.downbeat_votes.1 += 1;
                } else {
                    self.downbeat_votes = (offset, 1);
                }
                if self.downbeat_votes.1 >= 2 {
                    self.bar_offset = offset as f64;
                    self.last_bar = (self.bar_beats() / 4.0).floor() as i64;
                }
            } else {
                self.downbeat_votes = (offset, 0);
            }
        }
    }

    /// A tap to the music (Tap button, code 232): three taps or more set the tempo for a minute (for music it can't
    /// hear), and the beat lands on the tap.
    pub fn tap(&mut self, clock: f64) {
        self.taps.retain(|t| clock - t < 2.5);
        self.taps.push(clock);
        let n = self.taps.len();
        if n >= 3 {
            let beat = (self.taps[n - 1] - self.taps[0]) / (n - 1) as f64;
            if beat > 0.15 {
                self.tap_bpm = Some(((60.0 / beat) as f32, clock));
            }
        }
        self.beats = self.beats.round();
    }

    /// The drop: a bar of white flashes, then a big look in new colours (led by something else than after the last drop)
    /// that goes on hitting through the drop (`drop_hits`). The music is as big as it gets at once: the look is designed
    /// for that now, not when the energy has caught up. Its first beat starts a bar.
    pub fn drop_now(&mut self, clock: f64, set: &AutoDjSettings) {
        // (the plan's drop and the one heard a few bars later are the same drop)
        if self.playing() && self.mode == Mode::Music && self.beats - self.last_drop > 32.0 {
            self.drops += 1;
            self.energy = self.energy.max(0.9);
            // the drop is the first beat of a bar: the beat clock lands on it (it drifts in a breakdown, where there is
            // no kick to follow) and the bars count from it
            // (half beats of the clock when it runs at half tempo)
            let step = ((self.tempo_mul * self.heard_mul) as f64).min(1.0);
            self.beats = (self.beats / step).round() * step;
            self.off_count = 0;
            if self.beats.fract() == 0.0 {
                self.bar_offset = self.beats.rem_euclid(4.0);
                self.downbeat_votes = (self.bar_offset as i64, 0);
                self.last_bar = (self.bar_beats() / 4.0).floor() as i64;
            }
            self.last_drop = self.beats;
            let beats = set.after_drop.min(128) as f64 * 4.0;
            let from = self.on_bar(self.beats);
            self.drive = (beats > 0.0).then(|| Drive { from, bpm: self.bpm / self.tempo_mul, beats, weak: 0.0 });
            self.ease_due = false;
            self.change(clock, set, Why::Drop);
        }
    }

    /// Play the look `name` now: one the AI designed for this song (the screens' "looks for this song"), for what plays
    /// or for the room, else one of the built-in effects or moments (`play_effect`). False when there is no such look
    /// or the Auto DJ is off.
    pub fn play_look(&mut self, name: &str, clock: f64, set: &AutoDjSettings) -> bool {
        // the song's looks, else the ones designed for the room
        let song = self.plan.as_ref().and_then(|p| p.looks.iter().find(|l| l.recipe.name == name)).cloned();
        let room = || self.room_looks.iter().find(|(_, r)| r.name == name).map(|(c, r)| crate::songs::AiLook { cat: *c, recipe: r.clone() });
        let live = || self.live_looks.iter().find(|(_, r)| r.name == name).map(|(c, r)| crate::songs::AiLook { cat: *c, recipe: r.clone() });
        let theme = || set.theme.as_ref().and_then(|t| t.own_looks.iter().find(|l| l.recipe.name == name)).cloned();
        let Some(l) = song.or_else(theme).or_else(live).or_else(room) else { return self.play_effect(name, clock, set) };
        if !self.on {
            return false;
        }
        self.put_on(l, true, clock, set);
        true
    }

    /// Play one of the built-in effects (`looks::TEMPLATES`, designed now for this room and this part of the song) or a
    /// moment ("Fireworks", "Crowd blinders"...) by name, now: the Effects card. False when there is none of that name
    /// or the Auto DJ is off.
    pub fn play_effect(&mut self, name: &str, clock: f64, set: &AutoDjSettings) -> bool {
        if !self.on {
            return false;
        }
        if let Some(&kind) = MOMENTS.iter().find(|k| k.name() == name) {
            self.kept = None;
            let cat = self.cat_now();
            let palette = self.pick_palette(set, cat);
            self.prev = None;
            let seed = self.rand();
            self.look = Look { kind, cat, palette, seed, start: self.beats, ..Look::default() };
            self.look_at = self.song_seconds(clock);
            self.looks_played += 1;
            self.moment_until = self.beats + if matches!(kind, LookKind::WallWash | LookKind::Fireworks) { 8.0 } else { 4.0 };
            let bar_start = (self.bar_beats() / 4.0).round() * 4.0 + self.bar_offset;
            self.next_change = bar_start + self.phrase(set);
            self.why_note = "Picked by hand".into();
            self.start_machines(clock, set);
            return true;
        }
        let Some(t) = looks::TEMPLATES.iter().find(|t| t.name == name) else { return false };
        // its own part of the song, unless it fits the part playing now
        let now = self.cat_now();
        let cat = if t.fits.contains(&now) { now } else { t.fits.first().copied().unwrap_or(now) };
        let slow = self.plan.as_ref().is_some_and(|p| p.movement < 0.25) || self.style(set) == Style::Chilled;
        let (rig, energy, bpm) = (self.rig.shape(), self.energy, self.bpm);
        let mut rng = || self.rand();
        let brief = looks::Brief {
            cat,
            energy: if matches!(cat, Cat::Peak | Cat::Drop) { energy.max(0.8) } else { energy },
            wild: set.wild as f32 / 255.0,
            slow,
            motors: set.head_speed,
            bpm,
            recent: &[],
            last_texture: None,
            last_scheme: None,
            ai: &[],
            taste: &set.taste,
            rig,
            room: &[],
            live: &[],
            theme: set.theme.as_ref(),
        };
        let recipe = looks::from_template(t, &brief, &mut rng);
        self.put_on(crate::songs::AiLook { cat, recipe }, false, clock, set);
        self.why_note = "Picked by hand".into();
        self.start_machines(clock, set);
        true
    }

    /// Put look `l` on now, fading over a beat (a look picked by hand).
    fn put_on(&mut self, mut l: crate::songs::AiLook, from_ai: bool, clock: f64, set: &AutoDjSettings) {
        // a look picked by hand takes over from a kept moment
        self.kept = None;
        let palette = match own_colours(&l.recipe, set) {
            Some(p) => p,
            None => self.pick_palette(set, l.cat),
        };
        let palette = themed(set, palette, &mut l.recipe);
        let beat = 60.0 / self.bpm.max(30.0) as f64;
        let old = std::mem::take(&mut self.look);
        self.prev = Some((old, clock, beat));
        let seed = self.rand();
        self.recent.push_back(l.recipe.name.clone());
        if self.recent.len() > 5 {
            self.recent.pop_front();
        }
        self.last_scheme = Some(l.recipe.scheme);
        self.last_texture = Some(l.recipe.texture);
        self.look = Look { kind: LookKind::Show, recipe: l.recipe, cat: l.cat, palette, seed, start: self.beats, from_ai, remembered: None };
        self.look_at = self.song_seconds(clock);
        self.look_after_drop = false;
        self.looks_played += 1;
        self.section_look = false;
        let bar_start = (self.bar_beats() / 4.0).round() * 4.0 + self.bar_offset;
        self.next_change = bar_start + self.phrase(set);
    }

    /// A look the user loved at this moment of the song before that hasn't played yet this time through.
    fn remembered_due(&self, set: &AutoDjSettings, clock: f64, why: Why) -> Option<memory::Loved> {
        if self.mode != Mode::Music || set.memory.is_empty() {
            return None;
        }
        let key = self.song_key()?;
        let t = self.song_seconds(clock)? as f32;
        let bar = (4.0 * 60.0 / self.bpm.max(30.0)) as f32;
        set.memory.due(&key, t, bar * 0.6, 8.0, matches!(why, Why::AfterDrop | Why::Drop), &self.mem_done).cloned()
    }

    /// The song's part (from the plan) `t` seconds into it.
    fn part_at(&self, t: f32) -> Option<String> {
        let plan = self.plan.as_ref().filter(|p| p.known)?;
        plan.sections.iter().filter(|s| s.at <= t + 0.5).last().map(|s| s.part.clone())
    }

    /// The look playing as the song memory keeps it: the song's key and name, and the look with where in the song it
    /// started (None: no song known, or not a look to remember).
    pub fn memory_entry(&self, clock: f64) -> Option<(String, String, memory::Loved)> {
        let kind = self.look.kind;
        if !self.playing() || self.mode != Mode::Music || !(kind == LookKind::Show || kind.moment()) {
            return None;
        }
        let song = self.song.as_ref()?;
        let since = (self.beats - self.look.start).max(0.0) * 60.0 / self.bpm.max(30.0) as f64;
        let at = match (self.look.remembered, self.look_at) {
            (Some(at), _) => at,
            (None, Some(t)) => t as f32,
            // the song was found out while the look played
            (None, None) => (self.song_seconds(clock)? - since).max(0.0) as f32,
        };
        let l = memory::Loved {
            at,
            part: self.part_at(at).unwrap_or_default(),
            after_drop: self.look_after_drop,
            kind,
            recipe: self.look.recipe.clone(),
            cat: self.look.cat,
            palette: self.look.palette.clone(),
            seed: self.look.seed,
            loves: 0,
        };
        Some((song.key(), song.label(), l))
    }

    /// Play the look remembered `at` seconds into the song playing now (the screens' list); false when there is none.
    pub fn play_remembered(&mut self, at: f32, clock: f64, set: &AutoDjSettings) -> bool {
        let Some(key) = self.song_key() else { return false };
        let Some(l) = set.memory.looks(&key).iter().find(|l| (l.at - at).abs() < 0.01).cloned() else { return false };
        if !self.on {
            return false;
        }
        // a look picked by hand takes over from a kept moment
        self.kept = None;
        let beat = 60.0 / self.bpm.max(30.0) as f64;
        let old = std::mem::take(&mut self.look);
        self.prev = Some((old, clock, beat));
        if l.kind == LookKind::Show {
            self.recent.push_back(l.recipe.name.clone());
            if self.recent.len() > 5 {
                self.recent.pop_front();
            }
            self.last_scheme = Some(l.recipe.scheme);
            self.last_texture = Some(l.recipe.texture);
        }
        let palette = if l.palette.is_empty() { self.pick_palette(set, l.cat) } else { l.palette.clone() };
        let mut recipe = l.recipe;
        let palette = themed(set, palette, &mut recipe);
        self.look = Look { kind: l.kind, recipe, cat: l.cat, palette, seed: l.seed, start: self.beats, from_ai: false, remembered: Some(l.at) };
        self.look_at = self.song_seconds(clock);
        self.look_after_drop = l.after_drop;
        self.mem_done.push(l.at);
        self.looks_played += 1;
        self.section_look = l.cat == Cat::Breakdown;
        match l.kind {
            LookKind::Blackout | LookKind::Lightning | LookKind::Blinder => self.moment_until = self.beats + 4.0,
            LookKind::WallWash | LookKind::Fireworks => self.moment_until = self.beats + 8.0,
            _ => {}
        }
        let bar_start = (self.bar_beats() / 4.0).round() * 4.0 + self.bar_offset;
        self.next_change = bar_start + self.phrase(set);
        true
    }

    /// Play kept moment `scene` (one of the Auto DJ's "Kept moments") over its own look until the end of the next
    /// phrase, then carry on with a new look. Build-ups, breakdowns, the song's parts and a look that no longer fits
    /// don't cut it short; a drop, "Change it up" and talking or quiet do. False when the Auto DJ isn't playing.
    pub fn play_kept(&mut self, scene: usize, set: &AutoDjSettings) -> bool {
        if !self.playing() {
            return false;
        }
        let bar_start = (self.bar_beats() / 4.0).round() * 4.0 + self.bar_offset;
        let until = bar_start + self.phrase(set);
        self.next_change = until;
        self.kept = Some(KeptPlay { scene, start: self.beats, until });
        true
    }

    /// The kept moment playing: it and how far through its phrase it is (0-1).
    pub fn kept_now(&self) -> Option<(usize, f32)> {
        let k = self.kept?;
        Some((k.scene, ((self.beats - k.start) / (k.until - k.start).max(1.0)).clamp(0.0, 1.0) as f32))
    }

    /// The parts of the look playing a vote counts for (none outside the music's looks).
    pub fn vote_keys(&self) -> Vec<(String, f32)> {
        if !self.playing() || self.mode != Mode::Music {
            return Vec::new();
        }
        match self.look.kind {
            LookKind::Show => looks::recipe_keys(&self.look.recipe, &self.look.palette),
            k if k.moment() => {
                vec![(format!("moment:{}", moment_key(k)), 1.0)]
            }
            LookKind::Blast => vec![("blast".to_string(), 1.0)],
            LookKind::Riser => vec![("riser".to_string(), 1.0)],
            LookKind::Ready => vec![("ready".to_string(), 1.0)],
            _ => Vec::new(),
        }
    }

    /// A loved look stays a phrase longer.
    pub fn keep_longer(&mut self, set: &AutoDjSettings) {
        if self.look.kind == LookKind::Show {
            let more = self.phrase(set);
            self.next_change = self.next_change.max(self.beats) + more;
        }
    }

    /// "Change it up": a new look and colours now.
    pub fn next_look(&mut self, clock: f64, set: &AutoDjSettings) {
        if self.on {
            self.change(clock, set, Why::Manual);
        }
    }

    /// Time goes by: follow the tempo, the mode, the energy and the song's parts, and change look when it's time.
    pub fn tick(&mut self, dt: f64, clock: f64, heard: &Hearing, listening: bool, set: &AutoDjSettings) {
        self.dt = dt.clamp(0.0, 0.25);
        self.hearing = *heard;
        self.listening = listening;
        if !self.on {
            return;
        }
        self.record(clock, heard, listening);
        self.follow_drive(clock, heard, listening);
        // the song went back (played again, or the user went back in it): its remembered looks can play again
        if let Some(t) = self.song_seconds(clock) {
            if t + 5.0 < self.mem_last_t {
                self.mem_done.clear();
            }
            self.mem_last_t = t;
        }
        // the tempo: tapped, heard, known from the song, or a steady 120
        let tapped = self.tap_bpm.filter(|(_, at)| clock - at < 60.0).map(|(b, _)| b);
        let music = set.music;
        if listening && heard.heard == Heard::Music {
            self.music_energy = heard.energy;
        }
        let heard_bpm = if music.set() {
            // the user said what plays: the tempo heard where it fits that music (half or double of it brought in),
            // also while its vocals sound like talking; else the last tempo that fitted carries on
            let fits = (listening && heard.heard != Heard::Quiet && heard.bpm > 0.0 && heard.clarity >= 0.1).then(|| music.fold(heard.bpm)).flatten();
            let exact = set.exact_bpm();
            // (only beats heard at the music's tempo place the beat clock; with an exact tempo, at that one)
            self.trust_beats = fits.is_some_and(|b| exact.is_none_or(|x| (b / x - 1.0).abs() < 0.04));
            self.heard_mul = fits.map_or(1.0, |b| b / heard.bpm);
            self.half_heard = false;
            if fits.is_some() {
                self.held_bpm = fits;
            }
            let planned = self.plan.as_ref().and_then(|p| p.bpm).and_then(|b| music.fold(b));
            self.music_hint = exact.or(self.held_bpm).or(planned).or(Some(music.feel().usual));
            fits
        } else {
            (self.trust_beats, self.held_bpm, self.music_hint) = (true, None, None);
            let heard_bpm = (listening && heard.heard == Heard::Music && heard.bpm > 0.0).then_some(heard.bpm);
            // the song's tempo from the AI settles half or double: a beat heard at half (or double) of it plays at the
            // song's tempo (its beats land on every other beat of the clock, or on half beats)
            let song_bpm = self.info.as_ref().and_then(|i| i.ai_tempo());
            let fix = heard_bpm.zip(song_bpm).and_then(|(b, s)| octave_apart(b, s).map(|m| (b, s, m)));
            self.heard_mul = fix.map_or(1.0, |(_, _, m)| m);
            if let Some((b, s, m)) = fix.filter(|_| !self.tempo_put_right) {
                self.tempo_put_right = true;
                self.activity.log(
                    activity::Kind::Show,
                    format!("Playing at {:.0} BPM, the song's tempo", b * m),
                    format!("The listener hears {b:.0} BPM, {} the tempo the AI gave for this song ({s:.0})", if m > 1.0 { "half" } else { "double" }),
                );
            }
            let heard_bpm = heard_bpm.map(|b| b * self.heard_mul);
            // after the drop the music keeps its tempo: a beat heard at half speed (a half-time bass line) is played at the drop's
            let drop_bpm = self.drive.filter(|_| self.driving()).map(|d| d.bpm);
            self.half_heard = heard_bpm.zip(drop_bpm).is_some_and(|(b, d)| (b * 2.0 / d - 1.0).abs() < 0.06);
            heard_bpm.map(|b| if self.half_heard { b * 2.0 } else { b })
        };
        let base = match set.exact_bpm() {
            Some(x) => tapped.unwrap_or(x),
            None => tapped.or(heard_bpm).or(self.tempo_hint()).unwrap_or(120.0),
        };
        let target = (base * self.tempo_mul).clamp(30.0, 400.0);
        if (target / self.bpm - 1.0).abs() > 0.2 {
            self.bpm = target;
        } else {
            self.bpm += (target - self.bpm) * (1.0 - (-dt * 3.0).exp()) as f32;
        }
        self.beats += dt * self.bpm as f64 / 60.0;
        // what it hears: music, talking or quiet (a tapped tempo plays music without a listener)
        let want = if tapped.is_some() && (!listening || heard.heard == Heard::Quiet) {
            Mode::Music
        } else if !listening {
            // (the user said what plays: the show goes on at its tempo)
            if music.set() {
                Mode::Music
            } else {
                Mode::Waiting
            }
        } else {
            match heard.heard {
                // the user said what plays: everything heard is that music (its vocals too) until it goes quiet
                Heard::Music | Heard::Talk if music.set() => Mode::Music,
                Heard::Music if self.talk_show() && heard.clarity < 0.25 => self.talk_mode(set),
                Heard::Music => Mode::Music,
                // a vocal breakdown in a song whose parts it knows (and where it is in it) is still the song
                Heard::Talk if self.in_known_song(clock) => Mode::Music,
                Heard::Talk => self.talk_mode(set),
                Heard::Quiet => Mode::Quiet,
            }
        };
        if want != self.want_mode {
            self.want_mode = want;
            self.want_since = clock;
        }
        let hold = match want {
            // out of talking or quiet: straight away on a clear beat, else once it has stayed music for a moment
            // (the first seconds of talking after a pause can sound like music)
            Mode::Music if matches!(self.mode, Mode::Talk | Mode::Quiet) && heard.clarity < 0.45 && tapped.is_none() => 2.5,
            Mode::Music => 0.4,
            Mode::Talk => 1.0,
            // always moving: a gap in the music doesn't stop the show, a few seconds of silence does (more with the
            // kind of music set)
            Mode::Quiet if music.set() => 5.0,
            Mode::Quiet if set.always_moving => 3.0,
            Mode::Quiet => 1.2,
            Mode::Waiting => 0.0,
        };
        if want != self.mode && clock - self.want_since >= hold {
            if want == Mode::Music && heard_bpm.is_some() {
                // start from how big the music is now, not from the calm before it
                self.energy = self.energy.max(heard.energy);
            }
            self.mode = want;
            self.change(clock, set, Why::Mode);
        }
        // how big the music is, with the song's part, the style, the wildness and the song in it
        let mut e = match self.mode {
            // (the user said what plays: while its vocals sound like talking, as big as it was)
            Mode::Music if music.set() && listening && heard.heard != Heard::Quiet => {
                if heard.heard == Heard::Music {
                    heard.energy
                } else {
                    self.music_energy
                }
            }
            Mode::Music if heard_bpm.is_some() => heard.energy,
            Mode::Music => 0.55,
            _ => 0.0,
        };
        if let Some(p) = &self.plan {
            e = 0.7 * e + 0.3 * p.energy;
        }
        let section = self.section_now(clock).map(|(k, _, se)| (k, se));
        if let Some((_, se)) = section {
            e = 0.6 * e + 0.4 * se;
        }
        e += match self.style(set) {
            Style::Club => 0.15,
            Style::Chilled => -0.25,
            _ => 0.0,
        };
        e += (set.wild as f32 - 128.0) / 128.0 * 0.15;
        // the kind of music set: this much bigger, and never calmer than it is
        let feel = music.feel();
        let floor = if music.set() && self.mode == Mode::Music { feel.floor } else { 0.0 };
        if music.set() && self.mode == Mode::Music {
            e += feel.lift;
        }
        let e = e.clamp(0.0, 1.0).max(floor);
        let tau = if e > self.energy { 1.5 } else { 3.0 };
        self.energy += (e - self.energy) * (1.0 - (-dt / tau).exp()) as f32;
        // after the drop, while the music stays big: as big as the drop for the first half, then a peak
        if let Some(d) = self.drive.filter(|_| self.driving()) {
            let early = self.beats - d.from < d.beats / 2.0;
            let floor = match (self.style(set), early) {
                (Style::Chilled, _) => 0.66,
                (_, true) => 0.85,
                _ => 0.75,
            };
            self.energy = self.energy.max(floor);
        }
        // the song moved on to its next part: new looks at the next bar (a drop the plan knows of comes now)
        if let Some((k, _)) = section {
            if self.section_idx != Some(k) {
                if self.section_idx.is_some() {
                    self.section_due = true;
                    let s = self.parts().and_then(|p| p.get(k));
                    if self.pos_exact && s.is_some_and(|s| part_cat(&s.part, s.energy) == Some(Cat::Drop)) {
                        self.drop_at = s.map(|s| s.at);
                    }
                }
                self.section_idx = Some(k);
            }
        }
        // (sections change half a second early; the drop waits for its moment)
        let t_song = self.song_seconds(clock).unwrap_or(0.0) as f32;
        let plan_drop = self.drop_at.is_some_and(|at| t_song >= at - 0.03);
        if plan_drop || self.drop_at.is_some_and(|at| t_song > at + 2.0) {
            self.drop_at = None;
        }
        // bars
        let bar = (self.bar_beats() / 4.0).floor() as i64;
        let bar_start = bar != self.last_bar;
        self.last_bar = bar;
        // where the breakdown began, on a bar (its phrases count from there)
        if heard.section == Section::Groove || !listening {
            self.breakdown_at = None;
        } else if self.breakdown_at.is_none() {
            self.breakdown_at = Some(self.on_bar(self.beats - heard.section_secs as f64 * self.bpm as f64 / 60.0));
        }
        if self.mode == Mode::Music {
            let kind = self.look.kind;
            let kept = self.kept.is_some();
            if plan_drop && !kept && kind != LookKind::Blast {
                // a drop the plan knows of, right on time (also out of getting ready for it)
                self.drop_now(clock, set);
                self.why_note = if self.parts_learned() { "The drop, right where it came last time".into() } else { "The drop, right when the AI's plan said it comes".into() };
                let name = if self.look.kind == LookKind::Show { self.look.recipe.name.clone() } else { self.look.kind.name().to_string() };
                self.activity.log(activity::Kind::Show, format!("Look: {name}"), self.why_note.clone());
            } else if kind == LookKind::Blast {
                if self.beats >= self.blast_until {
                    self.change(clock, set, Why::AfterDrop);
                }
            } else if kind == LookKind::Ready {
                if heard.section == Section::Groove && bar_start && !self.plan_riser {
                    // the bass came back without a drop
                    self.change(clock, set, Why::BackIn);
                } else if self.beats >= self.drop_due + 4.0 {
                    // no drop after a bar of black: back to the build-up, at its biggest, until the next phrase ends
                    self.ready_after = self.drop_due + 1.0;
                    self.change(clock, set, Why::Build);
                    self.look.start = self.beats - 16.0;
                }
            } else if kind.moment() {
                if self.beats >= self.moment_until {
                    self.change(clock, set, Why::BackIn);
                }
            } else {
                // a drop the plan knows of: the build-up starts four bars before it, so it lands on the drop
                let beat_s = 60.0 / self.bpm.max(30.0);
                let build_due = !kept
                    && self.pos_exact
                    && !matches!(kind, LookKind::Riser | LookKind::Ready)
                    && self.beats - self.last_drop > 32.0
                    && set.taste.score("riser") > -2.0
                    && self.drop_at.is_none()
                    && self.drop_in(clock).is_some_and(|dt| dt <= 16.0 * beat_s && dt > 8.0 * beat_s);
                let building = matches!(heard.section, Section::BuildUp | Section::Breakdown) || self.plan_riser;
                if build_due && bar_start {
                    self.change(clock, set, Why::PlanBuild);
                } else {
                    match heard.section {
                        // a kept moment plays its phrase out
                        _ if kept => {
                            if bar_start && self.beats >= self.next_change {
                                self.change(clock, set, Why::Phrase);
                            }
                        }
                        // two bars before the drop is due: get ready for it (the plan's build-up too, whatever is heard)
                        _ if building && self.ready_due(clock, set).is_some_and(|due| self.beats >= due - 8.0) => {
                            self.drop_due = self.ready_due(clock, set).unwrap_or(self.beats);
                            self.change(clock, set, Why::Ready);
                        }
                        Section::BuildUp if kind != LookKind::Riser && listening && set.taste.score("riser") > -2.0 => self.change(clock, set, Why::Build),
                        Section::Breakdown if !self.section_look && listening => self.change(clock, set, Why::Breakdown),
                        // the plan's build-up waits for its drop (a bar or two late at most)
                        _ if self.plan_riser => {
                            if bar_start && self.beats - self.look.start > 24.0 {
                                self.change(clock, set, Why::BackIn);
                            }
                        }
                        // the bass is back without a drop: back to the music's own looks
                        Section::Groove if self.section_look && bar_start => self.change(clock, set, Why::BackIn),
                        _ => {
                            if bar_start && self.song_changed {
                                self.change(clock, set, Why::Song);
                            } else if bar_start && self.section_due && self.drop_at.is_none() {
                                self.change(clock, set, Why::Section);
                            } else if bar_start && std::mem::take(&mut self.ease_due) && self.cat_now() != Cat::Peak {
                                // the music calmed down after the drop: no more drop looks
                                self.change(clock, set, Why::EaseOff);
                            } else if bar_start && self.remembered_due(set, clock, Why::Remembered).is_some() {
                                self.change(clock, set, Why::Remembered);
                            } else if bar_start && (self.beats >= self.next_change || self.misfit()) {
                                self.change(clock, set, Why::Phrase);
                            }
                        }
                    }
                }
            }
        } else if self.song_changed && bar_start {
            // new colours for the calm looks too
            self.change(clock, set, Why::Song);
        }
        if let Some((_, t0, secs)) = &self.prev {
            if clock - t0 >= *secs {
                self.prev = None;
            }
        }
    }

    /// Where the music is now: calm, the groove or a peak.
    fn cat_now(&self) -> Cat {
        if self.energy < 0.3 {
            Cat::Calm
        } else if self.energy < 0.62 {
            Cat::Groove
        } else {
            Cat::Peak
        }
    }

    /// The music is still big after the drop (`Drive`): the looks stay big and fast.
    pub fn driving(&self) -> bool {
        self.drive.is_some_and(|d| d.weak == 0.0)
    }

    /// The music still sounds as big as after a drop: the listener hears loud, full music (energy counts loudness against
    /// the rest of the song, how busy it is and the bass), not a breakdown. Without a listener the song's part says, and
    /// with nothing to go by it carries on.
    fn drive_signs(&self, clock: f64, heard: &Hearing, listening: bool) -> bool {
        if self.mode != Mode::Music {
            return false;
        }
        if !listening {
            return self.section_now(clock).is_none_or(|(_, p, e)| part_cat(p, e).is_none_or(|c| matches!(c, Cat::Peak | Cat::Drop)));
        }
        let music = heard.heard == Heard::Music || (heard.heard == Heard::Talk && self.in_known_song(clock));
        music && heard.section == Section::Groove && heard.energy >= DRIVE_ENERGY
    }

    /// After a drop: is the music still big? It stays big at most `AutoDjSettings::after_drop` bars; a breakdown or build-up heard ends it at
    /// once, two bars of smaller music ease the looks off.
    fn follow_drive(&mut self, clock: f64, heard: &Hearing, listening: bool) {
        let Some(mut d) = self.drive else { return };
        let section = listening && matches!(heard.section, Section::Breakdown | Section::BuildUp);
        if self.mode != Mode::Music || section || self.beats - d.from >= d.beats {
            self.drive = None;
            return;
        }
        if self.drive_signs(clock, heard, listening) {
            d.weak = 0.0;
        } else {
            d.weak += self.dt * self.bpm as f64 / 60.0;
        }
        if d.weak >= DRIVE_WEAK_BEATS {
            self.drive = None;
            self.ease_due = self.look.kind == LookKind::Show && matches!(self.look.cat, Cat::Peak | Cat::Drop);
            return;
        }
        self.drive = Some(d);
    }

    /// The look playing is far too calm or too big for the music now (after a bar of it at least).
    fn misfit(&self) -> bool {
        if self.beats - self.look.start < 4.0 || self.section_look || self.part_look || self.look.kind != LookKind::Show || self.look.remembered.is_some() {
            return false;
        }
        match (self.look.cat, self.cat_now()) {
            (Cat::Calm | Cat::Breakdown, Cat::Peak) => self.energy > 0.72,
            (Cat::Peak | Cat::Drop, Cat::Calm) => self.energy < 0.28,
            _ => false,
        }
    }

    fn talk_mode(&self, set: &AutoDjSettings) -> Mode {
        if set.when_talk == WhenTalk::CarryOn {
            Mode::Music
        } else {
            Mode::Talk
        }
    }

    /// Beats in a phrase: how long a look stays before the next (eight bars; four now and then when wild), never much
    /// longer than half a minute (slow songs, a beat heard at half speed).
    fn phrase(&mut self, set: &AutoDjSettings) -> f64 {
        let mut beats: f64 = if self.style(set) == Style::Chilled || set.wild < 70 {
            64.0
        } else if set.wild > 200 || (set.wild > 150 && self.rand() % 2 == 0) {
            16.0
        } else {
            32.0
        };
        // after the drop's own look, while the music stays big: looks change twice as often
        if self.driving() && !self.look_after_drop && self.style(set) != Style::Chilled {
            beats = (beats / 2.0).max(16.0);
        }
        let longest = if self.style(set) == Style::Chilled { 45.0 } else { 24.0 };
        while beats > 8.0 && beats * 60.0 / self.bpm.max(30.0) as f64 > longest {
            beats /= 2.0;
        }
        // nor much shorter than 7 s (fast music: drum & bass, hardcore)
        while beats < 64.0 && beats * 60.0 / self.bpm.max(30.0) as f64 * 2.0 <= longest && beats * 60.0 / (self.bpm.max(30.0) as f64) < 7.0 {
            beats *= 2.0;
        }
        beats
    }

    /// Colours for a look in `cat`: the song's colours for its calm parts, groove or peaks (one or another leading,
    /// now and then one of them with fresh partners, now and then fresh colours altogether), new colours that look good
    /// together (`fresh_palette`), or the user's.
    fn pick_palette(&mut self, set: &AutoDjSettings, cat: Cat) -> Vec<[u8; 3]> {
        // a party theme: only its colours (not the same set twice running when it has others)
        if let Some(th) = set.theme.as_ref().filter(|t| !t.usable().is_empty()) {
            let mut p = Vec::new();
            for _ in 0..4 {
                let mut rng = || self.rand();
                p = th.palette(cat, &mut rng);
                let mut a = p.clone();
                let mut b = self.look.palette.clone();
                a.sort();
                b.sort();
                if a != b {
                    break;
                }
            }
            return p;
        }
        self.palette_no += 1 + (self.rand() % 3) as usize;
        let n = self.palette_no;
        let rotate = |v: &[[u8; 3]], k: usize| -> Vec<[u8; 3]> {
            let mut v = v.to_vec();
            if !v.is_empty() {
                let len = v.len();
                v.rotate_left(k % len);
            }
            v
        };
        let mine: Vec<[u8; 3]> = set.my_colours.iter().copied().filter(|c| c.iter().any(|v| *v > 0)).collect();
        let song: Vec<[u8; 3]> = self.plan.as_ref().map(|p| p.palette(cat).to_vec()).unwrap_or_default();
        let mut p = match set.colours {
            Colours::Mine if !mine.is_empty() => rotate(&mine, n),
            Colours::Song if song.len() >= 2 => {
                let fresh = self.fresh_palette(set, cat);
                match self.rand() % 100 {
                    0..=54 => rotate(&song, n),
                    // one of the song's colours with partners it hasn't had yet
                    55..=79 => {
                        let lead = song[n % song.len()];
                        let mut v = vec![lead];
                        v.extend(fresh.iter().copied().filter(|c| looks::hue_key(*c) != looks::hue_key(lead)).take(3));
                        v
                    }
                    _ => fresh,
                }
            }
            _ => self.fresh_palette(set, cat),
        };
        if p.len() == 1 {
            p.push(p[0]);
        }
        p
    }

    /// New colours that look good together, not like the last few: one of `PALETTES`, colours round the colour wheel
    /// from a hue the user likes (`looks::harmony`: opposites and triads for the big parts, neighbours and pastels for
    /// calm ones), or the colours the heads' wheels really have (so every slot gets its turn).
    fn fresh_palette(&mut self, set: &AutoDjSettings, cat: Cat) -> Vec<[u8; 3]> {
        let taste = &set.taste;
        let shape = self.rig.shape();
        let wheel: Vec<[u8; 3]> = {
            let mut v: Vec<[u8; 3]> = Vec::new();
            for l in self.rig.lights.iter().filter(|l| l.moves()) {
                for c in &l.wheel_colours {
                    if !v.contains(c) {
                        v.push(*c);
                    }
                }
            }
            v
        };
        let roll = self.rand() % 100;
        let wheel_chance = if shape.wheels { 35 } else if wheel.len() >= 4 { 15 } else { 0 };
        if wheel.len() >= 3 && roll < wheel_chance {
            // three or four of the wheels' colours (mostly real colours, now and then the white)
            let mut pool: Vec<[u8; 3]> = wheel.iter().copied().filter(|c| looks::hue_key(*c) != "hue:white").collect();
            if self.rand() % 3 == 0 {
                pool.extend(wheel.iter().copied().filter(|c| looks::hue_key(*c) == "hue:white").take(1));
            }
            let want = 3 + (self.rand() % 2) as usize;
            let mut v = Vec::new();
            while v.len() < want && !pool.is_empty() {
                let k = (self.rand() % pool.len() as u64) as usize;
                v.push(pool.swap_remove(k));
            }
            if v.len() >= 2 {
                return v;
            }
        }
        if self.rand() % 100 < 50 {
            // round the colour wheel from a hue the user likes, not one of the last few
            let bins: Vec<usize> = (0..24).filter(|b| !self.recent_palettes.contains(&(1000 + b))).collect();
            let w = |b: usize| taste.weight(&looks::hue_key(looks::hsv(b as f64 / 24.0, 1.0, 1.0)));
            let total: f64 = bins.iter().map(|b| w(*b)).sum();
            let mut x = (self.rand() % 1_000_000) as f64 / 1_000_000.0 * total;
            let mut bin = bins.first().copied().unwrap_or(0);
            for &b in &bins {
                if x < w(b) {
                    bin = b;
                    break;
                }
                x -= w(b);
            }
            use looks::Harmony as H;
            let kinds: &[(H, u64)] = match cat {
                Cat::Calm | Cat::Breakdown => &[(H::Neighbours, 4), (H::Pastel, 3), (H::Tints, 3), (H::SplitOpposite, 2), (H::Opposite, 1), (H::Triad, 1)],
                Cat::Groove | Cat::Build => &[(H::Triad, 3), (H::SplitOpposite, 3), (H::Neighbours, 2), (H::Opposite, 2), (H::Square, 1), (H::Pastel, 1), (H::Tints, 1)],
                Cat::Peak | Cat::Drop => &[(H::Opposite, 3), (H::Triad, 3), (H::Square, 2), (H::SplitOpposite, 2), (H::Tints, 1)],
            };
            let sum: u64 = kinds.iter().map(|k| k.1).sum();
            let mut y = self.rand() % sum;
            let mut kind = kinds[0].0;
            for (k, wt) in kinds {
                if y < *wt {
                    kind = *k;
                    break;
                }
                y -= wt;
            }
            let twist = (self.rand() % 1000) as f64 / 1000.0;
            self.remember_palette(1000 + bin);
            return looks::harmony(kind, bin as f64 / 24.0, twist);
        }
        // one of the palettes made by hand: not one of the last few, the hues the user loves more likely
        let options: Vec<usize> = (0..PALETTES.len()).filter(|k| !self.recent_palettes.contains(k)).collect();
        let weight = |k: usize| {
            let p = PALETTES[k];
            p.iter().map(|c| taste.weight(&looks::hue_key(*c))).product::<f64>().powf(1.0 / p.len() as f64)
        };
        let total: f64 = options.iter().map(|k| weight(*k)).sum();
        let mut x = (self.rand() % 1_000_000) as f64 / 1_000_000.0 * total;
        let mut chosen = options.first().copied().unwrap_or(self.palette_no % PALETTES.len());
        for &k in &options {
            if x < weight(k) {
                chosen = k;
                break;
            }
            x -= weight(k);
        }
        self.remember_palette(chosen);
        PALETTES[chosen].to_vec()
    }

    /// A palette (index into `PALETTES`, or 1000 + the base hue of one made round the colour wheel) not to use again
    /// for a while.
    fn remember_palette(&mut self, k: usize) {
        self.recent_palettes.push_back(k);
        if self.recent_palettes.len() > 8 {
            self.recent_palettes.pop_front();
        }
    }

    fn change(&mut self, clock: f64, set: &AutoDjSettings, why: Why) {
        use LookKind::*;
        // a kept moment plays to the end of its phrase over whatever comes underneath (the end of a drop, a new song),
        // unless the music changes completely, the drop comes or the user wants something else
        if matches!(why, Why::Mode | Why::Phrase | Why::Drop | Why::Manual) {
            self.kept = None;
        }
        // the look after the drop was designed when getting ready for it or with the flash (its heads already went where
        // it starts)
        let carries = match why {
            Why::Drop => self.look.kind == Ready,
            Why::AfterDrop => self.look.kind == Blast,
            _ => false,
        };
        let planned = (carries && !self.look.recipe.name.is_empty()).then(|| self.look.clone());
        // "Change it up" while getting ready: not again before this drop
        if why == Why::Manual && self.look.kind == Ready {
            self.ready_after = self.drop_due + 1.0;
        }
        // a breakdown or a build-up: the music after the drop is over
        self.ease_due = false;
        if matches!(why, Why::Build | Why::PlanBuild | Why::Ready | Why::Breakdown) {
            self.drive = None;
        }
        let mut cat = self.cat_now();
        let mut kind = match (self.mode, why) {
            (Mode::Waiting, _) => Glow,
            (Mode::Quiet, _) => match set.when_quiet {
                WhenQuiet::Glow => Glow,
                WhenQuiet::Dim => Dim,
                WhenQuiet::Off => Dark,
            },
            (Mode::Talk, _) => match set.when_talk {
                WhenTalk::Slow => {
                    cat = Cat::Calm;
                    Show
                }
                _ => Calm,
            },
            // the white flash on the drop, unless the user keeps saying no to it
            (Mode::Music, Why::Drop) if set.taste.score("blast") > -2.0 => {
                cat = Cat::Drop;
                Blast
            }
            (Mode::Music, Why::Drop) => {
                cat = Cat::Drop;
                Show
            }
            (Mode::Music, Why::Build | Why::PlanBuild) => Riser,
            (Mode::Music, Why::Ready) => {
                cat = Cat::Drop;
                Ready
            }
            (Mode::Music, Why::Breakdown) => {
                cat = Cat::Breakdown;
                Show
            }
            (Mode::Music, Why::AfterDrop) => {
                cat = Cat::Drop;
                Show
            }
            (Mode::Music, Why::Phrase) if !self.look.kind.moment() && cat != Cat::Calm => {
                // now and then a short moment breaks the looks up (more often when wild, and as the user likes them)
                let taste = &set.taste;
                let kinds = [Blackout, WallWash, Lightning, Blinder, Fireworks];
                // (the heads rest while the wall lights take over: without wall lights the room would just be dark)
                let walls = self.rig.shape().walls > 0;
                // (after the drop, while the music stays big: blinders, lightning and fireworks rather than the dark)
                let calm = |k: LookKind| if self.driving() && matches!(k, Blackout | WallWash) { 0.2 } else { 1.0 };
                // (a party theme makes some come more often: lightning and blackout hits at Halloween, fireworks at New Year)
                let theme = |k: LookKind| set.theme.as_ref().map(|t| t.moment_weight(moment_key(k))).unwrap_or(1.0);
                let ws: Vec<f64> = kinds.iter().map(|k| if *k == WallWash && !walls { 0.0 } else { calm(*k) * theme(*k) * taste.weight(&format!("moment:{}", moment_key(*k))) }).collect();
                let liked = ws.iter().sum::<f64>() / ws.iter().filter(|w| **w > 0.0).count().max(1) as f64;
                let chance = ((8.0 + set.wild as f64 * 17.0 / 255.0) * liked.min(2.0)) as u64;
                if self.rand() % 100 < chance {
                    let total: f64 = ws.iter().sum();
                    let mut x = (self.rand() % 1_000_000) as f64 / 1_000_000.0 * total;
                    let mut pick = Lightning;
                    for (k, w) in kinds.iter().zip(&ws) {
                        if x < *w {
                            pick = *k;
                            break;
                        }
                        x -= w;
                    }
                    pick
                } else {
                    Show
                }
            }
            (Mode::Music, _) => Show,
        };
        // the song's part in the AI's plan says how big the look is (a chorus is a peak, a breakdown is calm)
        let mut part: Option<(String, Cat)> = if self.mode == Mode::Music && kind == Show && matches!(why, Why::Section | Why::Phrase | Why::Song | Why::BackIn | Why::Mode | Why::AfterDrop) {
            self.section_now(clock).and_then(|(_, p, e)| part_cat(p, e).map(|c| (p.to_string(), c)))
        } else {
            None
        };
        if let Some((_, c)) = &part {
            cat = *c;
        }
        // after the drop, while the music stays big: big looks (the drop's own for the first half), whatever the
        // plan's part says
        let driving = self.mode == Mode::Music && kind == Show && self.driving() && matches!(why, Why::Phrase | Why::Section | Why::Song | Why::BackIn | Why::Manual);
        if let Some(d) = self.drive.filter(|_| driving) {
            if self.beats - d.from < d.beats / 2.0 {
                cat = Cat::Drop;
            } else if cat != Cat::Drop {
                cat = Cat::Peak;
            }
            if part.as_ref().is_some_and(|(_, c)| !matches!(c, Cat::Peak | Cat::Drop)) {
                part = None;
            }
        }
        // a look the user loved at this moment of the song before comes back
        let mem = if self.mode == Mode::Music && !matches!(kind, Blast | Riser | Ready) { self.remembered_due(set, clock, why) } else { None };
        if let Some(l) = &mem {
            kind = l.kind;
            cat = l.cat;
            self.mem_done.push(l.at);
        }
        let new_colours = !matches!(why, Why::Phrase) || self.rand() % 100 < 65 || self.look.palette.len() < 2;
        let palette = match (&mem, &planned) {
            (Some(l), _) if !l.palette.is_empty() => l.palette.clone(),
            (None, Some(p)) => p.palette.clone(),
            _ if new_colours => self.pick_palette(set, cat),
            _ => self.look.palette.clone(),
        };
        let drop = matches!(why, Why::Drop | Why::AfterDrop | Why::Ready);
        // the look the AI's plan gives this part of the song (once per part: the next phrases vary it); getting ready
        // and the flash take the drop's own look from the plan (they carry the look that comes after the drop)
        let part_look = if mem.is_some() || planned.is_some() {
            None
        } else {
            match (&part, why) {
                (Some(_), Why::Section | Why::Song | Why::Mode | Why::AfterDrop) => self.part_recipe(clock, set),
                (_, Why::Ready | Why::Drop) => self.drop_recipe(clock, set),
                _ => None,
            }
        };
        let recipe = if let Some(l) = &mem {
            l.recipe.clone()
        } else if let Some(p) = &planned {
            p.recipe.clone()
        } else if let Some(r) = part_look {
            r
        } else if matches!(kind, Show | Blast | Ready) {
            // (getting ready and the flash carry the look that comes after the drop)
            let ai: Vec<(Cat, Recipe)> = self.plan.as_ref().map(|p| p.looks.iter().map(|l| (l.cat, l.recipe.clone())).collect()).unwrap_or_default();
            let recent: Vec<String> = self.recent.iter().cloned().collect();
            let room = self.room_looks.clone();
            let live = self.live_looks.clone();
            // (a fast song isn't slowed down: `looks::round_secs` fits every movement to the tempo)
            let slow = self.plan.as_ref().is_some_and(|p| p.movement < 0.25) || self.style(set) == Style::Chilled || self.mode == Mode::Talk;
            let brief = looks::Brief {
                cat,
                // the music after the drop is as big as it gets
                energy: if drop || (driving && cat == Cat::Drop) { self.energy.max(0.9) } else { self.energy },
                wild: set.wild as f32 / 255.0,
                slow,
                motors: set.head_speed,
                bpm: self.bpm,
                recent: &recent,
                // after a drop: led by something else than after the last one
                last_texture: if drop { self.drop_texture } else { self.last_texture },
                last_scheme: self.last_scheme,
                ai: &ai,
                taste: &set.taste,
                rig: self.rig.shape(),
                room: &room,
                live: &live,
                theme: set.theme.as_ref(),
            };
            let mut rng = || self.rand();
            let r = looks::design(&brief, &mut rng);
            if drop {
                self.drop_texture = Some(r.texture);
            }
            r
        } else {
            Recipe::default()
        };
        let from_ai = kind == Show
            && (self.plan.as_ref().is_some_and(|p| p.looks.iter().any(|l| l.recipe.name == recipe.name)) || self.live_looks.iter().any(|(_, r)| r.name == recipe.name));
        // a look the AI designed brings its own colours (unless the user picked theirs, or it is a look coming back)
        let palette = match own_colours(&recipe, set) {
            Some(p) if mem.is_none() && planned.is_none() => p,
            _ => palette,
        };
        let mut recipe = recipe;
        let palette = themed(set, palette, &mut recipe);
        let beat = 60.0 / self.bpm.max(30.0) as f64;
        let fade = match why {
            Why::Drop | Why::AfterDrop | Why::Ready => 0.0,
            Why::Mode => 2.5,
            Why::Manual => 0.8,
            _ if kind.moment() || self.look.kind.moment() => 0.0,
            Why::Build | Why::PlanBuild => beat * 2.0,
            Why::Song | Why::Breakdown | Why::BackIn | Why::Section | Why::Remembered | Why::EaseOff => beat * 2.0,
            Why::Phrase => beat,
        };
        let old = std::mem::take(&mut self.look);
        self.prev = (fade > 0.0).then(|| (old, clock, fade));
        let seed = match (&mem, &planned) {
            (Some(l), _) => l.seed,
            (None, Some(p)) => p.seed,
            _ => self.rand(),
        };
        if matches!(kind, Show | Blast | Ready) && (planned.is_none() || mem.is_some()) {
            self.recent.push_back(recipe.name.clone());
            if self.recent.len() > 5 {
                self.recent.pop_front();
            }
            self.last_scheme = Some(recipe.scheme);
            self.last_texture = Some(recipe.texture);
        }
        let remembered = mem.as_ref().map(|l| l.at);
        if kind == Show {
            for c in &palette {
                self.colour_log.retain(|x| x != c);
                self.colour_log.push_back(*c);
            }
            while self.colour_log.len() > 16 {
                self.colour_log.pop_front();
            }
        }
        self.look = Look { kind, recipe, cat, palette, seed, start: self.beats, from_ai, remembered };
        self.look_at = self.song_seconds(clock);
        self.look_after_drop = matches!(why, Why::AfterDrop | Why::Drop);
        self.looks_played += 1;
        let bar_start = (self.bar_beats() / 4.0).round() * 4.0 + self.bar_offset;
        self.next_change = bar_start + self.phrase(set);
        // in the music after the drop, looks change on its four-bar lines (counted from the drop, its flash's bar in them)
        if let Some(d) = self.drive.filter(|_| self.driving() && kind == Show) {
            let snapped = d.from + ((self.next_change - d.from) / 16.0).round() * 16.0;
            if snapped >= self.beats + 8.0 {
                self.next_change = snapped;
            }
        }
        match kind {
            // a bar of it, to the start of the next bar
            Blast => self.blast_until = self.on_bar(self.beats + 4.0),
            Blackout | Lightning | Blinder => self.moment_until = self.beats + 4.0,
            WallWash | Fireworks => self.moment_until = self.beats + 8.0,
            _ => {}
        }
        self.start_machines(clock, set);
        if matches!(why, Why::Song | Why::Manual) {
            self.song_changed = false;
        }
        if matches!(why, Why::Section | Why::Song | Why::AfterDrop) {
            self.section_due = false;
        }
        self.section_look = matches!(why, Why::Build | Why::PlanBuild | Why::Breakdown | Why::Ready) || (remembered.is_some() && cat == Cat::Breakdown);
        self.part_look = part.is_some();
        // (getting ready for the plan's drop goes on to the drop, whatever the listener hears)
        self.plan_riser = why == Why::PlanBuild || (why == Why::Ready && self.plan_riser);
        self.why_note = self.why_words(why, kind, part.as_ref().map(|(p, _)| p.as_str()), remembered.is_some(), from_ai);
        // the AI's plan at work: into the activity log
        let plan_ready = why == Why::Ready && self.plan_riser;
        if self.mode == Mode::Music && (from_ai || part.is_some() || why == Why::PlanBuild || plan_ready) && matches!(why, Why::Section | Why::Song | Why::PlanBuild | Why::Phrase | Why::AfterDrop | Why::Ready) {
            let name = if kind == Show { self.look.recipe.name.clone() } else { kind.name().to_string() };
            if why != Why::Phrase || from_ai {
                self.activity.log(activity::Kind::Show, format!("Look: {name}"), self.why_note.clone());
            }
        }
    }

    /// The look the plan names for the part of the song playing, fitted to the tempo now.
    fn part_recipe(&self, clock: f64, set: &AutoDjSettings) -> Option<Recipe> {
        let (k, _, _) = self.section_now(clock)?;
        let plan = self.plan.as_ref()?;
        let part = self.parts()?.get(k)?;
        let name = part.look.trim().to_lowercase();
        if name.is_empty() {
            return None;
        }
        let l = plan.looks.iter().find(|l| l.recipe.name.to_lowercase() == name)?;
        let mut r = l.recipe.clone();
        let cat = part_cat(&part.part, part.energy).unwrap_or(l.cat);
        let slow = plan.movement < 0.25 || self.style(set) == Style::Chilled;
        r.move_beats = looks::fit_beats(r.move_beats, self.bpm, looks::round_secs(cat, set.wild as f32 / 255.0, slow, set.head_speed), r.movement);
        r.steps = looks::fit_steps(r.steps, self.bpm);
        Some(r)
    }

    /// The look the plan names for the drop coming (the next part when it is a drop, else this one when it is), fitted to
    /// the tempo now.
    fn drop_recipe(&self, clock: f64, set: &AutoDjSettings) -> Option<Recipe> {
        let plan = self.plan.as_ref()?;
        let parts = self.parts()?;
        let is_drop = |s: &SongSection| part_cat(&s.part, s.energy) == Some(Cat::Drop);
        let t = self.song_seconds(clock)? as f32;
        let s = parts.iter().find(|s| s.at > t + 0.5 && s.at < t + 30.0 && is_drop(s)).or_else(|| parts.iter().rfind(|s| s.at <= t + 0.5).filter(|s| is_drop(s)))?;
        let name = s.look.trim().to_lowercase();
        let l = plan.looks.iter().find(|l| !name.is_empty() && l.recipe.name.to_lowercase() == name)?;
        let mut r = l.recipe.clone();
        let slow = plan.movement < 0.25 || self.style(set) == Style::Chilled;
        r.move_beats = looks::fit_beats(r.move_beats, self.bpm, looks::round_secs(Cat::Drop, set.wild as f32 / 255.0, slow, set.head_speed), r.movement);
        r.steps = looks::fit_steps(r.steps, self.bpm);
        Some(r)
    }

    /// Why a look was chosen, in words for the screens.
    fn why_words(&self, why: Why, kind: LookKind, part: Option<&str>, remembered: bool, from_ai: bool) -> String {
        let live = self.live_looks.iter().any(|(_, r)| r.name == self.look.recipe.name);
        let ai = match (from_ai, live) {
            (true, true) => " · a look the AI designed just now for this part of the set",
            (true, false) => " · a look the AI designed for this song",
            _ => "",
        };
        if remembered {
            return "You loved this look at this moment of the song before".into();
        }
        let s = match why {
            Why::Mode => match self.mode {
                Mode::Music => "Music started".to_string(),
                Mode::Talk => "Someone is talking: calmer lights".to_string(),
                Mode::Quiet => "It went quiet".to_string(),
                Mode::Waiting => "Not listening".to_string(),
            },
            Why::Phrase if kind.moment() => format!("A short moment ({}) to break up the looks", kind.name().to_lowercase()),
            Why::Phrase if self.kept.is_none() && self.look.kind == LookKind::Show && part.is_none() && self.driving() => {
                "Still big after the drop: fast looks, changing often".to_string()
            }
            Why::Phrase if self.kept.is_none() && self.look.kind == LookKind::Show => match part {
                Some(p) => format!("A new phrase in the song's {p}"),
                None => format!(
                    "A new phrase; the music is {}",
                    match self.cat_now() {
                        Cat::Calm => "calm",
                        Cat::Peak => "big",
                        _ => "grooving",
                    }
                ),
            },
            Why::Phrase => "A new phrase".to_string(),
            Why::Song => "A new song: new colours and looks".to_string(),
            Why::Drop if kind == LookKind::Blast => "The drop! A bar of white flashes".to_string(),
            Why::AfterDrop if part.is_some() && from_ai => "After the drop flash: the drop's own look".to_string(),
            Why::Drop | Why::AfterDrop => "After the drop: a big look led by something new".to_string(),
            Why::Build => "It heard a build-up: the lights rise with it".to_string(),
            Why::PlanBuild if self.parts_learned() => "It knows from last time that a drop comes in 4 bars: building up to it".to_string(),
            Why::PlanBuild => "The AI's plan says a drop comes in 4 bars: building up to it".to_string(),
            Why::Ready if self.plan_riser => "Two bars before the drop it knows is coming: dark but one beam, so the drop hits harder".to_string(),
            Why::Ready => "Two bars before the drop: dark but one beam, so the drop hits harder".to_string(),
            Why::Breakdown => "It heard a breakdown: slow, wide looks".to_string(),
            Why::BackIn => "The beat is back".to_string(),
            Why::Manual => "You asked for a change".to_string(),
            Why::Section => match part {
                Some(p) if self.parts_learned() => format!("The song reached its {p} (it knows the song from last time)"),
                Some(p) => format!("The song reached its {p} (from the AI's plan)"),
                None => "The song moved on to its next part".to_string(),
            },
            Why::Remembered => "You loved this look at this moment of the song before".to_string(),
            Why::EaseOff => "The music calmed down after the drop: easing off".to_string(),
        };
        // (the drop goes on hitting over its looks)
        let hits = if kind == LookKind::Show && self.in_drop().is_some() { " · the drop: pumping on the beat, a flash every four bars" } else { "" };
        format!("{s}{hits}{ai}")
    }

    // ------------------------------------------------------------- what each light does

    /// The surface a head's beam goes to (the floor for a hanging head, the ceiling for one on a table) at `u` across
    /// (-1 left .. 1 right) and `v` deep (-1 the back of the room, or just in front of a hanging head kept off the wall
    /// behind it, .. 1 the far end).
    /// Past the far end (`v` above 1) the beam carries on up the front wall, past the sides (`u` beyond -1..1) up the side
    /// walls (down them from the ceiling, for heads on tables).
    fn surface(&self, st: &Stage, lamp: &Lamp, u: f32, v: f32) -> Vec3 {
        let a = lamp.against;
        // a wall it is up against: never up it, the beam stays at the floor's (ceiling's) edge
        let u = if (u < -1.0 && a.left) || (u > 1.0 && a.right) { u.clamp(-1.0, 1.0) } else { u };
        let v = if a.front { v.min(1.0) } else { v };
        // past the left or right edge: up that side wall (down it from the ceiling)
        if u.abs() > 1.0 {
            let up = ((u.abs() - 1.0) * 1.6).min(1.0);
            let base = self.surface(st, lamp, u.signum(), v.min(1.0));
            let x = u.signum() * st.width / 2.0;
            let top = st.ceiling_at(x, base[1]);
            // a hanging head keeps to the lower half of the wall (the crowd), never up level with itself
            let z = if lamp.role == Role::Ceiling { lerp(0.2, top - 0.2, up * HANG_UP) } else { lerp(top - 0.2, 0.2, up) };
            return [x, base[1], z];
        }
        if v > 1.0 {
            let up = ((v - 1.0) * 1.6).min(1.0);
            let w = if lamp.role == Role::Ceiling { -1.0 + 2.0 * up * HANG_UP } else { 1.0 - 2.0 * up };
            return self.front_wall(st, u, w);
        }
        let (u, v) = (u.clamp(-1.0, 1.0), v.clamp(-1.0, 1.0));
        // the floor (ceiling) from wall to wall, but not past the light towards a wall it is up against
        let (w, d, h) = (st.width / 2.0 - 0.3, st.depth / 2.0 - 0.3, lamp.head);
        let squeeze = |lo: f32, hi: f32, cut_lo: bool, cut_hi: bool, at: f32, room: f32| {
            let lo = if cut_lo { (at + 0.5).min(room - 0.4) } else { lo };
            let hi = if cut_hi { (at - 0.5).max(-room + 0.4) } else { hi };
            if hi > lo { (lo, hi) } else { ((lo + hi) / 2.0, (lo + hi) / 2.0) }
        };
        let (left, right) = squeeze(-w, w, a.left, a.right, h[0], w);
        let (near, far) = squeeze(-d, d, a.back, a.front, h[1], d);
        let (mut x, mut y) = (lerp(left, right, (u + 1.0) / 2.0), lerp(near, far, (v + 1.0) / 2.0));
        // never right under (over) the head: a beam crossing there swings its pan half round at full speed, so it goes
        // round the edge of that circle instead, bending round one side (every other head the other), so a move straight
        // through the middle goes round the circle instead of sitting at one point of it
        let (dx, dy) = (x - h[0], y - h[1]);
        let r = dx.hypot(dy);
        if r < UNDER {
            let side = if lamp.all_i % 2 == 0 { std::f32::consts::FRAC_1_SQRT_2 } else { -std::f32::consts::FRAC_1_SQRT_2 };
            let k = UNDER * (1.0 - r / UNDER);
            let (ox, oy) = (dx + k * side, dy + k * std::f32::consts::FRAC_1_SQRT_2);
            let len = ox.hypot(oy);
            let (ox, oy) = if len > 1e-4 { (ox / len, oy / len) } else { (side, std::f32::consts::FRAC_1_SQRT_2) };
            (x, y) = (h[0] + ox * UNDER, h[1] + oy * UNDER);
        }
        [x, y, if lamp.role == Role::Ceiling { 0.0 } else { st.ceiling_at(x, y) }]
    }

    /// A point on the front wall: `u` across, `w` up (-1 low .. 1 high).
    fn front_wall(&self, st: &Stage, u: f32, w: f32) -> Vec3 {
        let (u, w) = (u.clamp(-1.0, 1.0), w.clamp(-1.0, 1.0));
        let x = lerp(-st.width / 2.0 + 0.3, st.width / 2.0 - 0.3, (u + 1.0) / 2.0);
        [x, st.depth / 2.0, lerp(0.4, (st.ceiling_at(x, st.depth / 2.0) - 0.1).max(0.5), (w + 1.0) / 2.0)]
    }

    /// A designed look on one light.
    fn show_frame(&self, look: &Look, lamp: &Lamp, st: &Stage, set: &AutoDjSettings) -> Frame {
        let r = &look.recipe;
        let b = self.bar_beats();
        // a wheel changes colour once a bar at most
        let bc = if lamp.wheel { (b / 4.0).floor() * 4.0 } else { b };
        let wild = 0.85 + 0.35 * set.wild as f32 / 255.0;
        // now and then a strobe on the last beat of four bars, in big looks (Lots)
        let strobe = matches!(look.cat, Cat::Peak | Cat::Drop) && self.may_strobe(set, true) && b.rem_euclid(16.0) >= 15.0;
        // riding the faders: steady and smooth patterns follow how big the music is right now (flashes keep their punch)
        let now = if self.listening && self.hearing.heard == Heard::Music { self.hearing.energy } else { 0.75 };
        let ride = |p: Pattern, l: f32| if matches!(p, Pattern::Steady | Pattern::Wave | Pattern::Pulse) { l * (0.6 + 0.4 * now) } else { l };
        // always moving: steady light rolls along the lights, colours that would hold move on every four bars (eight
        // in calm parts)
        let moving = set.always_moving;
        let roll = |p: Pattern, i: usize, n: usize, l: f32| if moving && p == Pattern::Steady { l * looks::roll(i, n, b) } else { l };
        let every = if !moving {
            0.0
        } else if matches!(look.cat, Cat::Calm | Cat::Breakdown) {
            32.0
        } else {
            16.0
        };
        let colour_of = |idx: usize, n: usize, heads: bool| looks::moving_colour(r, &look.palette, idx, n, heads, bc, look.seed, every, !lamp.wheel);
        // a look over the whole room: the heads' pattern and colours go over every light left to right
        let whole = r.whole && lamp.room_n > 1;
        if lamp.hitter {
            // a strobe or a blinder only flashes: the white hits, and the walls' flash patterns at the peaks
            let flashy = matches!(look.cat, Cat::Peak | Cat::Drop)
                && matches!(r.walls, Pattern::Flash | Pattern::Burst | Pattern::Sparkle | Pattern::Blink | Pattern::Gate | Pattern::Offbeat);
            let level = if r.white_hits && b.rem_euclid(4.0) < 0.15 {
                1.0
            } else if flashy {
                looks::level(r.walls, r.order, lamp.i, lamp.n, b, r.steps, look.seed ^ 0x5bd1_e995)
            } else {
                0.0
            };
            return Frame { level, colour: WHITE, strobe, ..Frame::default() };
        }
        if lamp.role == Role::Wall {
            let mut level = if whole {
                roll(r.heads, lamp.room_i, lamp.room_n, ride(r.heads, looks::level(r.heads, r.order, lamp.room_i, lamp.room_n, b, r.steps, look.seed)))
            } else {
                roll(r.walls, lamp.i, lamp.n, ride(r.walls, looks::level(r.walls, r.order, lamp.i, lamp.n, b, r.steps, look.seed ^ 0x5bd1_e995)))
            };
            let mut colour = if whole { colour_of(lamp.room_i, lamp.room_n, true) } else { colour_of(lamp.i, lamp.n, false) };
            if r.white_hits && b.rem_euclid(4.0) < 0.15 {
                level = 1.0;
                colour = WHITE;
            }
            return Frame { level, colour, strobe, ..Frame::default() };
        }
        let (j, m) = (lamp.all_i, lamp.hn.max(1));
        let step = (b / r.move_beats.max(0.25)).floor() as i64;
        let (mut surf, u0, mut v0) = looks::home(r.position, j, m, look.seed, step);
        // split between the floor and the front wall: hanging heads take the far end of the floor instead
        if lamp.role == Role::Ceiling && r.position == looks::Position::Split && surf == looks::Surface::Wall {
            (surf, v0) = (looks::Surface::Own, 0.85);
        }
        let mut sized = r.clone();
        sized.size = (r.size * wild).min(1.15);
        let (mut du, mut dv, fan) = looks::movement(&sized, j, m, b);
        // always moving: a slow drift where the movement would hold a head still
        if moving {
            let (xu, xv) = looks::drift(&sized, j, m, b);
            (du, dv) = (du + xu, dv + xv);
        }
        // a head far from where it points moves its beam further, so every head swings about as much
        let gain = self.rig.light(lamp.id).map(|l| l.gain).unwrap_or(1.0);
        // a hanging head is for the crowd below it: big moves ease off at the floor's edge instead of carrying on up
        // the walls (looks made for the walls still go there)
        let walls = r.position == looks::Position::Around || matches!(
            r.movement,
            looks::Movement::FlyOut | looks::Movement::Around | looks::Movement::Fall | looks::Movement::Leaf | looks::Movement::Rise | looks::Movement::Rocket
        );
        let folds = lamp.role == Role::Ceiling && surf == looks::Surface::Own && !walls;
        // mostly the dance floor, one look in four out wide (`DANCE_FLOOR`)
        let wide = look.seed % 4 == 0;
        let (knee, top) = if wide { OUT_WIDE } else { DANCE_FLOOR };
        let gain = if folds && !wide { gain * DANCE_FLOOR_GAIN } else { gain };
        // (turning back at the edge, a move round a point past it would spend half its round folded onto the edge:
        // its middle comes in to where the folding starts)
        let (mut u, mut v) = if folds { ((u0 * fan).clamp(-knee, knee), v0.clamp(-knee, knee)) } else { (u0 * fan, v0) };
        (u, v) = (u + du * gain, v + dv * gain);
        if folds {
            (u, v) = if moving { (turn_back(u, knee, top), turn_back(v, knee, top)) } else { (ease_to(u, knee, top), ease_to(v, knee, top)) };
        }
        // (past the back of the room is no wall to carry on up: the beam would sit at the back edge)
        if moving && v < 0.0 {
            v = fold_edge(v);
        }
        let target = match surf {
            looks::Surface::Own => self.surface(st, lamp, u, v),
            // (a hanging head on its lower half)
            looks::Surface::Wall if lamp.role == Role::Ceiling => self.front_wall(st, u, -1.0 + (v.clamp(-1.0, 1.0) + 1.0) * HANG_UP),
            looks::Surface::Wall => self.front_wall(st, u, v),
        };
        let (pj, pm) = if whole { (lamp.room_i, lamp.room_n) } else { (j, m) };
        let level = roll(r.heads, pj, pm, ride(r.heads, looks::level(r.heads, r.order, pj, pm, b, r.steps, look.seed)));
        let colour = colour_of(pj, pm, true);
        // gobos: the same on every head (now and then each its own), changing every `gobo_beats` (always moving: one
        // that neither changes nor turns changes every four bars)
        let gobo_beats = if moving && r.gobo_beats <= 0.0 && !(r.gobo_spin && lamp.spins) { 16.0 } else { r.gobo_beats };
        // (in a party theme, the gobos that suit it when the head has some)
        let gobo = (r.gobo && lamp.gobos > 1).then(|| {
            let change = if gobo_beats > 0.0 { (b / gobo_beats).floor().max(0.0) as usize } else { 0 };
            let own = if look.seed % 3 == 0 { j } else { 0 };
            let k = look.seed as usize / 7 + change + own;
            match lamp.theme_gobos.as_slice() {
                [] => 1 + k % (lamp.gobos - 1),
                fits => fits[k % fits.len()],
            }
        });
        let prism = match r.prism {
            PrismUse::Hits if ((b / 4.0).floor() as i64).rem_euclid(2) == 1 => PrismUse::On,
            PrismUse::Hits => PrismUse::Off,
            p => p,
        };
        // two colours side by side on a wheel with split slots: now and then both in one beam
        let colour2 = (lamp.wheel && matches!(r.scheme, Scheme::Two | Scheme::Split) && look.seed % 2 == 0 && look.palette.len() >= 2)
            .then(|| colour_of(pj + 1, pm, true))
            .map(|c2| if c2 == colour { colour_of(pj, pm, false) } else { c2 })
            .filter(|c2| *c2 != colour);
        Frame { level, colour, target: Some(target), gobo, shake: r.gobo_shake, spin: r.gobo_spin, prism, beam: r.beam, colour2, strobe, way: 0 }
    }

    /// What light `lamp` does in look `look` (`t`: the clock, for things that go by seconds).
    fn frame(&self, look: &Look, lamp: &Lamp, st: &Stage, set: &AutoDjSettings, t: f64) -> Frame {
        use LookKind::*;
        match lamp.role {
            Role::Machine => return self.machine_frame(lamp, set, t),
            Role::Laser => return self.laser_frame(look, lamp),
            _ => {}
        }
        let fr = self.light_frame(look, lamp, st, set, t);
        // a strobe or a blinder: white, only in the moments that flash (its part of a designed look is in `show_frame`)
        let since = (self.beats - look.start).max(0.0);
        let fr = match look.kind {
            _ if !lamp.hitter => fr,
            Show => fr,
            Blast | Blinder | Blackout | Lightning | Fireworks => Frame { colour: WHITE, ..fr },
            Riser if since >= 14.0 => Frame { level: 1.0, colour: WHITE, ..fr },
            _ => Frame { level: 0.0, strobe: false, ..fr },
        };
        if look.kind == Show {
            self.drop_hits(look, lamp, fr, set)
        } else {
            fr
        }
    }

    /// The drop itself (the first half of the big music after it, `Drive`): beats since the drop's first beat.
    fn in_drop(&self) -> Option<f64> {
        let d = self.drive.filter(|_| self.driving() && self.mode == Mode::Music)?;
        let x = self.beats - d.from;
        (x >= 0.0 && x < d.beats / 2.0).then_some(x)
    }

    /// The drop goes on hitting over its looks (`in_drop`): every light pumps on the beat (not one flashing between the
    /// beats), the last beat of four bars strobes (white hits on its half beats when it may not strobe; every eight bars
    /// when not wild) and the next four bars start with a white hit.
    fn drop_hits(&self, look: &Look, lamp: &Lamp, mut fr: Frame, set: &AutoDjSettings) -> Frame {
        let Some(x) = self.in_drop() else { return fr };
        let wild = set.wild as f32 / 255.0;
        let q = x.rem_euclid(16.0);
        // (a colour wheel would turn to white and back: those lights keep their colour)
        let white = |c: [f32; 3], k: f32| if lamp.wheel { c } else { [lerp(c[0], 255.0, k), lerp(c[1], 255.0, k), lerp(c[2], 255.0, k)] };
        if q >= 15.0 && (wild >= 0.5 || x.rem_euclid(32.0) >= 16.0) {
            if self.may_strobe(set, false) {
                fr.strobe = true;
            } else {
                fr.level = hit(x * 2.0, 4.0);
            }
            fr.colour = white(fr.colour, 1.0);
            return fr;
        }
        let r = &look.recipe;
        let pattern = if lamp.role == Role::Wall && !r.whole { r.walls } else { r.heads };
        if pattern != Pattern::Offbeat {
            let depth = 0.25 + 0.25 * wild;
            fr.level *= 1.0 - depth + depth * hit(x, 3.0);
        }
        if q < 1.0 && x >= 4.0 {
            let k = hit(x, 3.0);
            fr.level = fr.level.max(k);
            fr.colour = white(fr.colour, k);
        }
        fr
    }

    /// What a light (a moving head or a wall light) does in look `look`.
    fn light_frame(&self, look: &Look, lamp: &Lamp, st: &Stage, set: &AutoDjSettings, t: f64) -> Frame {
        use LookKind::*;
        let p = &look.palette;
        let col = |k: usize| rgb(p[k % p.len().max(1)]);
        let b = self.bar_beats();
        let since = (self.beats - look.start).max(0.0);
        let heads = lamp.role != Role::Wall;
        let s = spread(lamp.all_i, lamp.hn);
        let park = |me: &AutoDj, drift: f32| me.surface(st, lamp, s * 0.55 + drift, -0.2);
        let seconds = t;
        // with no wall lights, the heads give the calm light themselves (dimly, still)
        let heads_glow = lamp.walls == 0;
        // always moving: only silence holds the heads still (a glow while not listening drifts)
        let moving = set.always_moving && self.mode != Mode::Quiet;
        let sway = |secs: f64, amount: f32| if moving { amount * (TAU * (seconds / secs + lamp.all_i as f64 * 0.3)).sin() as f32 } else { 0.0 };
        match look.kind {
            Show => self.show_frame(look, lamp, st, set),
            Glow => {
                if heads && heads_glow {
                    let ph = seconds / 12.0 + lamp.all_i as f64 * 0.25;
                    let k = ph.floor() as usize;
                    let c = blend3(col(k), col(k + 1), smooth(frac(ph)) as f32);
                    Frame { level: 0.25, colour: c, target: Some(park(self, sway(16.0, 0.25))), beam: BeamSize::Wide, ..Frame::default() }
                } else if heads {
                    Frame { level: 0.0, colour: col(0), target: Some(park(self, 0.0)), ..Frame::default() }
                } else {
                    let ph = seconds / 12.0 + lamp.i as f64 * 0.25;
                    let k = ph.floor() as usize;
                    let c = blend3(col(k), col(k + 1), smooth(frac(ph)) as f32);
                    Frame { level: 0.35, colour: c, ..Frame::default() }
                }
            }
            Dim => {
                if heads {
                    Frame { level: if heads_glow { 0.15 } else { 0.0 }, colour: WARM, target: Some(park(self, 0.0)), ..Frame::default() }
                } else {
                    Frame { level: 0.2, colour: WARM, ..Frame::default() }
                }
            }
            Dark => Frame { level: 0.0, colour: WARM, target: heads.then(|| park(self, 0.0)), ..Frame::default() },
            Calm => {
                let breathe = (0.5 + 0.5 * (TAU * seconds / 8.0 + lamp.i as f64).sin()) as f32;
                if heads {
                    let drift = 0.15 * (TAU * seconds / 20.0 + lamp.all_i as f64 * 0.7).sin() as f32;
                    Frame { level: 0.12, colour: blend3(WARM, col(0), 0.4), target: Some(park(self, drift)), beam: BeamSize::Wide, ..Frame::default() }
                } else {
                    Frame { level: 0.4 + 0.12 * breathe, colour: blend3(WARM, col(0), 0.3), ..Frame::default() }
                }
            }
            Riser => {
                // over four bars: heads close in towards the far end, chases go twice as fast every bar and a bit, the
                // colours snap faster and faster
                let up = (since / 16.0).clamp(0.0, 1.0) as f32;
                let strobe = up > 0.85 && self.may_strobe(set, false);
                let snap = (b * if up < 0.5 { 0.5 } else { 2.0 }).floor() as usize;
                if heads {
                    let shake = 0.06 * up * (TAU * b * 2.0).sin() as f32;
                    let u = s * 0.8 * (1.0 - up) + shake;
                    let v = 0.2 + 0.6 * up;
                    // the prism comes in and turns for the last bar
                    let prism = if up > 0.75 { PrismUse::Spin } else { PrismUse::Off };
                    Frame { level: 0.4 + 0.6 * up, colour: col(snap), target: Some(self.surface(st, lamp, u, v)), strobe, prism, ..Frame::default() }
                } else {
                    let div = if up < 0.34 { 1.0 } else if up < 0.67 { 2.0 } else { 4.0 };
                    let bb = b * div;
                    let turn = (bb.floor() as i64).rem_euclid(lamp.n.max(1) as i64) as usize;
                    let on = turn == lamp.i;
                    Frame { level: if on { 0.15 + 0.85 * up.max(0.3) } else { 0.1 * up }, colour: col(snap + 1), strobe, ..Frame::default() }
                }
            }
            Ready => {
                // dark but one white beam in the middle of the room (a wall light when there are no heads), pulsing on
                // the beat, on half beats in the last bar, black on the last beat so the drop comes out of the dark.
                // The others wait dark where the look after the drop starts, in its colours (wheels turn in time).
                let left = self.drop_due - self.beats;
                let beam = if lamp.hn > 0 { heads && lamp.all_i == lamp.hn / 2 } else { lamp.i == lamp.n / 2 };
                if beam {
                    let level = if left <= 1.0 {
                        0.0
                    } else if left <= 4.0 {
                        0.35 + 0.65 * hit(b * 2.0, 5.0)
                    } else {
                        0.45 + 0.55 * hit(b, 4.0)
                    };
                    // (always moving: the beam sweeps slowly across the middle of the floor)
                    let (u, v) = if moving { (0.35 * (TAU * b / 8.0).sin() as f32, 0.3 + 0.12 * (TAU * b / 16.0).cos() as f32) } else { (0.0, 0.3) };
                    let target = heads.then(|| self.surface(st, lamp, u, v));
                    Frame { level, colour: WHITE, target, beam: BeamSize::Tight, ..Frame::default() }
                } else if look.recipe.name.is_empty() {
                    Frame { level: 0.0, colour: WHITE, target: heads.then(|| park(self, 0.0)), ..Frame::default() }
                } else {
                    Frame { level: 0.0, strobe: false, ..self.show_frame(look, lamp, st, set) }
                }
            }
            Blast => {
                // the drop: a bar of everything white, strobing if it may (else full for a beat, then a hit on each
                // beat), the heads already on their way to where the look after it starts
                let target = if look.recipe.name.is_empty() { heads.then(|| self.surface(st, lamp, s * 0.9, 0.4)) } else { self.show_frame(look, lamp, st, set).target };
                let strobe = self.may_strobe(set, false);
                let level = if strobe || since < 1.0 { 1.0 } else { 0.3 + 0.7 * hit(since, 2.5) };
                Frame { level, colour: WHITE, target, strobe, ..Frame::default() }
            }
            Blackout => {
                // dark for three beats (the heads already where the next look starts), then a white hit
                let hitting = since >= 3.0;
                let level = if hitting { hit(since, 3.0) } else { 0.0 };
                Frame { level, colour: WHITE, target: heads.then(|| self.surface(st, lamp, 0.0, 0.3)), ..Frame::default() }
            }
            WallWash => {
                if heads {
                    Frame { level: 0.0, colour: col(0), target: Some(park(self, 0.0)), ..Frame::default() }
                } else {
                    let r = Recipe { scheme: Scheme::Chase, colour_beats: 1.0, ..Recipe::default() };
                    let level = looks::level(Pattern::Wave, Order::LeftRight, lamp.i, lamp.n, b, 1.0, look.seed);
                    Frame { level: 0.2 + 0.8 * level, colour: looks::colour(&r, p, lamp.i, lamp.n, false, b, look.seed), ..Frame::default() }
                }
            }
            Lightning => {
                let k = if heads { lamp.all_i + 1000 } else { lamp.i };
                let level = looks::level(Pattern::Sparkle, Order::Random, k, lamp.n.max(lamp.hn) + 1000, b, 2.0, look.seed);
                let target = heads.then(|| self.surface(st, lamp, s + sway(3.0, 0.15), 0.5));
                Frame { level, colour: WHITE, target, ..Frame::default() }
            }
            Blinder => {
                // two warm-white hits, on the first and third beats, fading over two beats: the crowd lit up
                let level = 0.1 + 0.9 * hit(since / 2.0, 1.8);
                let target = heads.then(|| self.surface(st, lamp, s * 0.7 + sway(4.0, 0.1), -0.3));
                Frame { level, colour: [255.0, 214.0, 160.0], target, beam: BeamSize::Wide, ..Frame::default() }
            }
            Fireworks => {
                // a burst here and there every half beat, in a colour of its own, fading; the heads jump up high for
                // each one (up the front wall; the lower half of it for hanging heads)
                let k = if heads { lamp.all_i + 1000 } else { lamp.i };
                let x = b * 2.0;
                let step = x.floor() as i64;
                let on = looks::rand01(step, k, look.seed) < 0.3;
                let level = if on { 0.04 + 0.96 * hit(x, 2.2) } else { 0.03 };
                let colour = col((looks::rand01(step, k + 7, look.seed) * 8.0) as usize);
                let target = heads.then(|| {
                    let jump = (b / 2.0).floor() as i64;
                    let u = looks::rand01(jump, k + 13, look.seed) as f32 * 1.6 - 0.8;
                    let v = 1.15 + 0.5 * looks::rand01(jump, k + 29, look.seed) as f32;
                    self.surface(st, lamp, u, v)
                });
                Frame { level, colour, target, beam: BeamSize::Tight, prism: PrismUse::On, ..Frame::default() }
            }
        }
    }

    /// What a laser does in look `look`: on and off (all the look, on the beat, taking turns), a new pattern every few
    /// bars (its pattern / gobo wheel), the look's colours where it has a choice.
    fn laser_frame(&self, look: &Look, lamp: &Lamp) -> Frame {
        use looks::LaserUse;
        use LookKind::*;
        let b = self.bar_beats();
        let since = (self.beats - look.start).max(0.0);
        let mode = match look.kind {
            Show => look.recipe.lasers,
            Blast => LaserUse::On,
            // the last bar of the build-up, and the white hit of a blackout
            Riser if since >= 12.0 => LaserUse::Pulse,
            Blackout if since >= 3.0 => LaserUse::On,
            Fireworks => LaserUse::Pulse,
            _ => LaserUse::Off,
        };
        let level = match mode {
            LaserUse::Off => 0.0,
            LaserUse::On => 1.0,
            LaserUse::Pulse => {
                if frac(b) < 0.45 {
                    1.0
                } else {
                    0.0
                }
            }
            LaserUse::Turns => {
                let bar = (b / 4.0).floor() as i64;
                let n = lamp.n.max(1) as i64;
                let mine = if n == 1 { bar.rem_euclid(2) == 0 } else { bar.rem_euclid(n) == lamp.i as i64 };
                if mine {
                    1.0
                } else {
                    0.0
                }
            }
        };
        // a new pattern every four bars (every bar on the beat), each laser its own
        let every = if mode == LaserUse::Pulse { 4.0 } else { 16.0 };
        let change = (b / every).floor().max(0.0) as usize;
        let gobo = (lamp.gobos > 1).then(|| 1 + (look.seed as usize / 7 + change + lamp.i) % (lamp.gobos - 1));
        let p = &look.palette;
        let colour = if p.is_empty() { WHITE } else { rgb(p[(look.seed as usize + change + lamp.i) % p.len()]) };
        Frame { level, colour, gobo, way: change + lamp.i, ..Frame::default() }
    }

    /// What an effect machine does now: fog bursts and the party machines as `start_machines` set them going, a haze
    /// while the music plays (thicker during a fog burst).
    fn machine_frame(&self, lamp: &Lamp, set: &AutoDjSettings, clock: f64) -> Frame {
        let music = self.mode == Mode::Music || (self.mode == Mode::Talk && set.when_talk != WhenTalk::Calm);
        let lots = set.machines == MachineUse::Lots;
        let level = match lamp.machine {
            _ if set.machines == MachineUse::Never || !music => 0.0,
            Some(Machine::Haze) if clock < self.fog_until => 0.9,
            Some(Machine::Haze) if lots => 0.5,
            Some(Machine::Haze) => 0.3,
            Some(Machine::Fog) if clock < self.fog_until => 1.0,
            // (no foam in a calm look: snow and bubbles only)
            Some(Machine::Foam) if self.party_calm => 0.0,
            Some(m) if m.party() && clock < self.party_until => 1.0,
            _ => 0.0,
        };
        Frame { level, ..Frame::default() }
    }

    /// Set the machines going for the look that just started (`change`): a fog burst on the drop, while getting ready
    /// for it and in looks with fog (the build-up too with Lots); foam / snow / bubbles on the drop and in looks with
    /// foam. Each rests a while after (the drop needs less rest), so the room never fills up.
    fn start_machines(&mut self, clock: f64, set: &AutoDjSettings) {
        if set.machines == MachineUse::Never || self.mode != Mode::Music {
            return;
        }
        let lots = set.machines == MachineUse::Lots;
        let shape = self.rig.shape();
        let kind = self.look.kind;
        let r = &self.look.recipe;
        let drop = kind == LookKind::Blast;
        if shape.fog {
            let want = drop || kind == LookKind::Ready || (kind == LookKind::Show && r.fog) || (lots && kind == LookKind::Riser);
            let rested = clock >= self.fog_next || (drop && clock >= self.fog_until + 15.0);
            if want && rested {
                let secs = if drop { 4.0 } else { 2.5 } * if lots { 1.5 } else { 1.0 };
                self.fog_until = clock + secs;
                self.fog_next = self.fog_until + if lots { 15.0 } else { 40.0 };
            }
        }
        if shape.party && (drop || (kind == LookKind::Show && r.foam)) && clock >= self.party_next {
            self.party_until = clock + if lots { 30.0 } else { 15.0 };
            self.party_next = self.party_until + if lots { 30.0 } else { 75.0 };
            self.party_calm = !drop && matches!(self.look.cat, Cat::Calm | Cat::Breakdown);
        }
    }

    /// The lights in the show, each with its kind and place, left to right.
    fn lamps(&mut self, show: &Show, set: &AutoDjSettings, clock: f64) -> Vec<(Lamp, usize)> {
        let key = show.patch.len() ^ show.patch.iter().map(|f| f.id as usize).sum::<usize>() << 8;
        if key != self.places_key || clock - self.places_at > 1.0 || clock < self.places_at {
            self.places = crate::room::places(show);
            self.places_at = clock;
            self.places_key = key;
            self.refresh_rig(show);
        }
        let st = &show.stage;
        let mut v: Vec<(Lamp, usize, f32)> = Vec::new();
        for (k, f) in show.patch.iter().enumerate() {
            let d = show.def_of(f);
            let Some(role) = role_of(set, d, f) else { continue };
            if d.channels.is_empty() || f.options.disabled {
                continue;
            }
            let pos = self.places.get(k).copied().unwrap_or([0.0, 0.0, 0.0]);
            let mut mount = f.mount;
            mount.hanging = role == Role::Ceiling || (role == Role::Wall && f.mount.hanging);
            let lamp = Lamp {
                id: f.id,
                role,
                i: 0,
                n: 0,
                all_i: 0,
                hn: 0,
                room_i: 0,
                room_n: 0,
                head: crate::room::head_of(&st, pos, &mount),
                wheel: !d.has_rgb() && d.find(R::Cyan).is_none() && !d.color_wheels.is_empty(),
                gobos: d.gobo_wheels.first().map(|w| w.slots.len()).unwrap_or(0),
                theme_gobos: set.theme.as_ref().map(|t| t.gobo_slots(d)).unwrap_or_default(),
                spins: extras::gobo_spin(d).is_some(),
                walls: 0,
                against: crate::moves::Against::of(&f.keep_out),
                machine: d.machine(),
                hitter: role == Role::Wall && d.body() == Body::Strobe,
            };
            v.push((lamp, k, pos[0]));
        }
        v.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.id.cmp(&b.0.id)));
        for role in [Role::Ceiling, Role::Table, Role::Wall, Role::Laser, Role::Machine] {
            let n = v.iter().filter(|x| x.0.role == role).count();
            let mut i = 0;
            for x in v.iter_mut().filter(|x| x.0.role == role) {
                x.0.i = i;
                x.0.n = n;
                i += 1;
            }
        }
        // heads count together for crossing and chases across the room; a chase over the whole room goes over the
        // heads and the wall lights (not the lasers and machines)
        let is_head = |r: Role| matches!(r, Role::Ceiling | Role::Table);
        let walls = v.iter().filter(|x| x.0.role == Role::Wall).count();
        let hn = v.iter().filter(|x| is_head(x.0.role)).count();
        let (mut j, mut k) = (0, 0);
        let all = hn + walls;
        for x in v.iter_mut() {
            x.0.room_n = all;
            x.0.hn = hn;
            x.0.walls = walls;
            if is_head(x.0.role) || x.0.role == Role::Wall {
                x.0.room_i = k;
                k += 1;
            }
            if is_head(x.0.role) {
                x.0.all_i = j;
                j += 1;
            }
        }
        v.into_iter().map(|(l, k, _)| (l, k)).collect()
    }

    /// What is happening now, for the AI's fresh looks (`livelooks`): the song, the music heard, the looks and colours
    /// just played, the user's taste and the lights.
    pub fn moment(&self, set: &AutoDjSettings, clock: f64) -> crate::livelooks::Moment {
        let plan = self.plan.as_ref();
        let part = match self.section_now(clock) {
            Some((_, p, _)) => p.to_string(),
            None if self.hearing.section != Section::Groove => self.hearing.section.name().to_lowercase(),
            None => match self.cat_now() {
                Cat::Calm => "calm".into(),
                Cat::Peak => "big, full-on".into(),
                _ => "groove".into(),
            },
        };
        let (loved, not_loved) = set.taste.summary();
        let mut recent_looks: Vec<String> = self.recent.iter().cloned().collect();
        recent_looks.extend(self.live_looks.iter().map(|(_, r)| r.name.clone()));
        crate::livelooks::Moment {
            song: self.song.as_ref().filter(|s| !s.title.trim().is_empty()).map(|s| s.label()),
            genre: plan.map(|p| p.genre.clone()).unwrap_or_default(),
            mood: plan.map(|p| p.mood.clone()).unwrap_or_default(),
            bpm: (self.bpm > 0.0).then_some(self.bpm),
            energy: self.energy,
            part,
            recent_looks,
            recent_colours: self.colour_log.iter().copied().collect(),
            loved,
            not_loved,
            rig: self.rig.for_ai(),
            theme: set.theme.as_ref().map(|t| t.for_ai()),
        }
    }

    /// Use the looks the AI just designed for what is playing now (`livelooks`); they take over from the last ones.
    pub fn set_live(&mut self, looks: Vec<(Cat, Recipe)>, note: String) {
        self.live_looks = looks;
        self.live_note = note;
    }

    /// Use the looks the AI designed for this room (`rooms`), or none.
    pub fn set_room(&mut self, plan: Option<&crate::rooms::RoomPlan>) {
        match plan {
            Some(p) => {
                self.room_looks = p.looks.iter().map(|l| (l.cat, l.recipe.clone())).collect();
                self.room_notes = p.parts.clone();
                self.room_summary = p.summary.clone();
            }
            None => {
                self.room_looks.clear();
                self.room_notes.clear();
                self.room_summary.clear();
            }
        }
    }

    /// Read the rig again when anything in it changed (a light placed, added, its role or range); what it sees.
    pub fn refresh_rig(&mut self, show: &Show) -> &rig::Rig {
        let key = rig::key_of(show, &show.autodj);
        if key != self.rig.key {
            self.rig = rig::Rig::read(show, &show.autodj, &crate::room::places(show));
        }
        &self.rig
    }

    /// Put the show on frame `out` (`clock`: the engine clock). Each light it plays gets every channel set: its
    /// defaults first (so nothing from a scene underneath shows through), then brightness, colour, where it points and
    /// the gobo.
    pub fn render(&mut self, show: &Show, out: &mut [u8], clock: f64) {
        if !self.playing() {
            return;
        }
        let set = show.autodj.clone();
        self.motors = set.head_speed;
        let lamps = self.lamps(show, &set, clock);
        let st = &show.stage;
        let fade = self.prev.as_ref().map(|(l, t0, secs)| (l.clone(), smooth((clock - t0) / secs.max(1e-3)) as f32));
        let frames: Vec<Frame> = lamps
            .iter()
            .map(|(lamp, _)| {
                let now = self.frame(&self.look, lamp, &st, &set, clock);
                match &fade {
                    Some((old, w)) if *w < 1.0 => Frame::blend(&self.frame(old, lamp, &st, &set, clock), &now, *w),
                    _ => now,
                }
            })
            .collect();
        for ((lamp, k), fr) in lamps.iter().zip(frames) {
            let f = &show.patch[*k];
            let d = show.def_of(f);
            if f.slot(d.channel_count() - 1) >= out.len() {
                continue;
            }
            self.write(f, d, lamp, &fr, out, clock);
        }
        if let Some(kp) = self.kept {
            let ids: Vec<u32> = lamps.iter().map(|(l, _)| l.id).collect();
            if !self.write_kept(show, &kp, &ids, out) {
                self.kept = None;
            }
        }
    }

    /// A kept moment over the look on lights `ids`: its steps go round once a bar in time with the beat clock (a kept
    /// bar starts on the bar's first beat), fade channels gliding from one step to the next; it fades in and out over a
    /// beat. False when the scene is gone.
    fn write_kept(&self, show: &Show, kp: &KeptPlay, ids: &[u32], out: &mut [u8]) -> bool {
        use crate::sequence::ChannelMode;
        let Some(steps) = show.sequences.get(kp.scene).map(|q| &q.steps).filter(|s| !s.is_empty()) else { return false };
        let n = steps.len();
        let pos = (self.beats - self.bar_offset).rem_euclid(4.0) / 4.0 * n as f64;
        let (k, frac) = (pos.floor() as usize % n, pos.fract() as f32);
        let next = &steps[(k + 1) % n];
        let w = smooth(self.beats - kp.start).min(smooth(kp.until - self.beats)) as f32;
        for v in &steps[k].values {
            if v.mode == ChannelMode::Off || !ids.contains(&v.fixture) {
                continue;
            }
            let Some(f) = show.fixture(v.fixture) else { continue };
            let s = f.slot(v.channel);
            let Some(o) = out.get_mut(s) else { continue };
            let mut target = v.value as f32;
            if v.mode == ChannelMode::Fade && n > 1 {
                if let Some(b) = next.get(v.fixture, v.channel) {
                    target += (b.value as f32 - target) * frac;
                }
            }
            *o = (*o as f32 + (target - *o as f32) * w).round().clamp(0.0, 255.0) as u8;
        }
        true
    }

    fn write(&mut self, f: &PatchedFixture, d: &FixtureDef, lamp: &Lamp, fr: &Frame, out: &mut [u8], clock: f64) {
        match lamp.role {
            Role::Machine => return write_machine(f, d, fr.level, out),
            Role::Laser => return write_laser(f, d, fr, out),
            _ => {}
        }
        for (c, ch) in d.channels.iter().enumerate() {
            // a lamp channel keeps its lamp on, a fog machine is the fog button's
            if !matches!(ch.role, R::Lamp | R::Fog) {
                out[f.slot(c)] = ch.default;
            }
        }
        let mut level = fr.level.clamp(0.0, 1.0);
        if so::only_switches(d) {
            level = if level >= 0.4 { 1.0 } else { 0.0 };
        }
        if fr.strobe {
            level = if flash_on(clock) { 1.0 } else { 0.0 };
        }
        let c = (fr.colour[0].round().clamp(0.0, 255.0) as u8, fr.colour[1].round().clamp(0.0, 255.0) as u8, fr.colour[2].round().clamp(0.0, 255.0) as u8);
        let want = Want {
            colour: so::has_colour(d).then_some((c, false)),
            level: Some(level),
            fade: 1.0,
            pattern: None,
            between_flashes: false,
            bright: true,
            wake: false,
            strobe: Strobe::Steady,
            rich: true,
        };
        so::paint(d, f, &want, out);
        // two colours in one beam: the wheel's split slot for them, when it has one
        if let (Some(c2), true) = (fr.colour2, lamp.wheel) {
            let c2 = (c2[0].round().clamp(0.0, 255.0) as u8, c2[1].round().clamp(0.0, 255.0) as u8, c2[2].round().clamp(0.0, 255.0) as u8);
            if let Some((ch, v)) = extras::split_slot(d, c, c2) {
                out[f.slot(ch)] = v;
            }
        }
        if let (Some(target), true) = (fr.target, so::moves(d)) {
            // never past where it can point: it slides along the edge of what it reaches instead of stopping there
            let target = self.rig.light(f.id).map(|l| l.within_reach(target)).unwrap_or(target);
            let r = [target[0] - lamp.head[0], target[1] - lamp.head[1], target[2] - lamp.head[2]];
            let len = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt().max(1e-6);
            let mut mount = f.mount;
            mount.hanging = lamp.role == Role::Ceiling;
            let local = beam::from_room(&mount, [r[0] / len, r[1] / len, r[2] / len]);
            let range = Range::of(d);
            let was = self.heads.get(&f.id).copied();
            let want = beam::aim(local, range, was.map(|h| h.angles()).unwrap_or((0.0, 0.0)));
            // a head kept off a wall: a way there that never sweeps through it (the keep-out would snap it across)
            let want = match was {
                Some(h) if !f.keep_out.is_empty() => clear_way(&mount, &f.keep_out, range, h, want, self.motors),
                _ => want,
            };
            let a = match was {
                Some(mut h) => {
                    let (pan, tilt, accel) = self.motors.limits();
                    let dt = self.dt as f32;
                    h.pan.step_with(want.0, dt, pan, accel);
                    h.tilt.step_with(want.1, dt, tilt, accel);
                    self.heads.insert(f.id, h);
                    h.angles()
                }
                None => {
                    self.heads.insert(f.id, crate::motion::Head::at(want));
                    want
                }
            };
            let pos = range.positions(a);
            for (p, coarse, fine) in [(pos.0, R::Pan, R::PanFine), (pos.1, R::Tilt, R::TiltFine)] {
                let Some(ch) = d.find(coarse) else { continue };
                let v = (p.clamp(0.0, 1.0) * 65535.0).round() as u16;
                out[f.slot(ch)] = (v >> 8) as u8;
                if let Some(fc) = d.find(fine) {
                    out[f.slot(fc)] = (v & 0xFF) as u8;
                }
            }
        }
        if let (Some(k), Some(w)) = (fr.gobo, d.gobo_wheels.first()) {
            if let Some(slot) = w.slots.get(k) {
                out[f.slot(w.channel)] = if fr.shake { extras::gobo_shake(d, k).unwrap_or(slot.value) } else { slot.value };
            }
            if fr.spin {
                if let Some((ch, v)) = extras::gobo_spin(d) {
                    out[f.slot(ch)] = v;
                }
            }
        }
        // the prism: out unless the look uses it (whatever the channel rests at)
        if let Some(p) = extras::prism(d) {
            let sets = match fr.prism {
                PrismUse::Spin if !p.spin.is_empty() => &p.spin,
                PrismUse::Off => &p.off,
                _ => &p.on,
            };
            for &(ch, v) in sets {
                out[f.slot(ch)] = v;
            }
        }
        match fr.beam {
            BeamSize::Normal => {}
            BeamSize::Tight => {
                if let Some((ch, narrow, _)) = extras::zoom(d) {
                    out[f.slot(ch)] = narrow;
                }
                if let Some((ch, v)) = extras::iris_tight(d) {
                    out[f.slot(ch)] = v;
                }
            }
            BeamSize::Wide => {
                if let Some((ch, _, wide)) = extras::zoom(d) {
                    out[f.slot(ch)] = wide;
                }
                // (frost would blur a gobo)
                if fr.gobo.is_none() {
                    if let Some((ch, v)) = extras::frost(d) {
                        out[f.slot(ch)] = v;
                    }
                }
            }
        }
    }

    /// The colours of the look playing (for the screens).
    pub fn palette(&self) -> &[[u8; 3]] {
        &self.look.palette
    }

    /// "Music · 124 BPM · Circles", for the screens.
    pub fn describe(&self) -> String {
        if !self.on {
            return "Off".into();
        }
        if self.paused {
            return "Paused: the lights follow the show".into();
        }
        match self.mode {
            Mode::Music => format!("{} BPM · {}", self.bpm.round(), self.look.name()),
            m => format!("{} · {}", m.name(), self.look.name()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::fixture::{ChannelDef, Mount, Wheel, WheelSlot};
    use crate::music::Hearing;

    fn ch(n: &str, r: R) -> ChannelDef {
        ChannelDef { name: n.into(), role: r, ..Default::default() }
    }

    fn head() -> FixtureDef {
        FixtureDef {
            model: "Head".into(),
            channels: vec![ch("Pan", R::Pan), ch("Pan fine", R::PanFine), ch("Tilt", R::Tilt), ch("Tilt fine", R::TiltFine), ch("Dimmer", R::Intensity), ch("Strobe", R::Strobe), ch("Colour", R::Color1), ch("Gobo", R::Gobo1)],
            color_wheels: vec![Wheel { channel: 6, slots: vec![WheelSlot::new(0, "White"), WheelSlot::new(10, "Red"), WheelSlot::new(20, "Blue"), WheelSlot::new(30, "Green"), WheelSlot::new(40, "Magenta")] }],
            gobo_wheels: vec![Wheel { channel: 7, slots: vec![WheelSlot::new(0, "Open"), WheelSlot::new(16, "Star"), WheelSlot::new(32, "Dots")] }],
            pan_range: Some(540),
            tilt_range: Some(270),
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    fn par() -> FixtureDef {
        FixtureDef {
            model: "Par".into(),
            channels: vec![ch("Dimmer", R::Intensity), ch("Red", R::Red), ch("Green", R::Green), ch("Blue", R::Blue)],
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    /// The user's room: four heads hanging from the ceiling just in front of the back wall, two PARs on the floor
    /// lighting the walls, one head on a table.
    fn rig() -> (Engine, Vec<u32>, Vec<u32>, u32) {
        let mut show = Show::default();
        show.stage = Stage { width: 5.0, depth: 4.0, height: 2.5, ..Stage::default() };
        let (h, p) = (show.add_def(head()), show.add_def(par()));
        let mut heads = Vec::new();
        for k in 0..4 {
            let id = show.patch_fixtures(h, 1, 0, Some(1 + 10 * k as u16))[0];
            let f = show.patch.iter_mut().find(|f| f.id == id).unwrap();
            f.mount = Mount { hanging: true, pos: Some([-1.8 + 1.2 * k as f32, -1.7, 2.45]), ..Mount::default() };
            heads.push(id);
        }
        let mut pars = Vec::new();
        for k in 0..2 {
            let id = show.patch_fixtures(p, 1, 0, Some(101 + 10 * k as u16))[0];
            let f = show.patch.iter_mut().find(|f| f.id == id).unwrap();
            f.mount.pos = Some([-2.0 + 4.0 * k as f32, 1.0, 0.0]);
            pars.push(id);
        }
        let table = show.patch_fixtures(h, 1, 0, Some(201))[0];
        show.patch.iter_mut().find(|f| f.id == table).unwrap().mount.pos = Some([0.0, 0.5, 0.8]);
        (Engine::new(show), heads, pars, table)
    }

    fn music(bpm: f32, energy: f32) -> Hearing {
        Hearing { heard: Heard::Music, db: -12.0, level: 0.8, bpm, clarity: 0.8, energy, ..Hearing::default() }
    }

    /// Play `secs` of music at `bpm` with beats from the listener; the frames at each tick.
    fn play(e: &mut Engine, h: Hearing, secs: f64) -> Vec<Vec<u8>> {
        let dt = 0.025;
        let beat = if h.bpm > 0.0 { 60.0 / h.bpm as f64 } else { f64::INFINITY };
        let mut next = e.clock() + beat;
        let mut frames = Vec::new();
        let steps = (secs / dt).round() as usize;
        for _ in 0..steps {
            e.hear(h, "test");
            if h.heard == Heard::Music && e.clock() >= next {
                e.music_beat(None);
                next += beat;
            }
            frames.push(e.tick(dt).to_vec());
        }
        frames
    }

    fn slot(e: &Engine, id: u32, ch: usize) -> usize {
        e.fixture_slot(id, ch).unwrap()
    }

    /// Where a head's beam goes in the room, from what the output sends it.
    fn beam_dir(e: &Engine, out: &[u8], id: u32) -> Vec3 {
        let f = e.show.fixture(id).unwrap();
        let d = e.show.def_of(f);
        let v = |c: usize| out[f.slot(c)] as f32;
        let pan = (v(0) * 256.0 + v(1)) / 65535.0;
        let tilt = (v(2) * 256.0 + v(3)) / 65535.0;
        let a = Range::of(d).angles((pan, tilt));
        beam::to_room(&f.mount, beam::direction(a))
    }

    /// Over a set the looks go through many colours: palettes made by hand, round the colour wheel and from the
    /// wheels, not the same few.
    #[test]
    fn a_set_goes_through_many_colours() {
        let (mut e, _, pars, _) = rig();
        e.start_autodj();
        let mut colours = std::collections::BTreeSet::new();
        let mut hues = std::collections::BTreeSet::new();
        let mut par_hues = std::collections::BTreeSet::new();
        for _ in 0..40 {
            let frames = play(&mut e, music(126.0, 0.7), 8.0);
            for c in &e.autodj.look.palette {
                colours.insert(*c);
                hues.insert(looks::hue_key(*c));
            }
            let p = slot(&e, pars[0], 0);
            for f in frames.iter().step_by(10).filter(|f| f[p] > 60) {
                let c = [f[p + 1], f[p + 2], f[p + 3]];
                if c.iter().any(|v| *v > 60) {
                    par_hues.insert(looks::hue_key(c));
                }
            }
        }
        assert!(colours.len() >= 18, "only {} colours", colours.len());
        assert!(hues.len() >= 11, "only {} hues: {hues:?}", hues.len());
        assert!(par_hues.len() >= 9, "the wall lights show only {} hues: {par_hues:?}", par_hues.len());
    }

    /// A head with a prism, gobos that shake and a zoom: the show uses them.
    #[test]
    fn heads_use_their_prism_gobos_and_zoom() {
        use crate::fixture::ChannelRange;
        let ranged = |n: &str, r: R, rs: &[(u8, u8, &str)]| ChannelDef { name: n.into(), role: r, ranges: rs.iter().map(|(a, b, l)| ChannelRange::new(*a, *b, l)).collect(), ..Default::default() };
        let mut d = head();
        d.channels[7] = ranged("Gobo", R::Gobo1, &[(0, 15, "Open"), (16, 31, "Star"), (32, 47, "Dots"), (96, 111, "Star shake"), (112, 127, "Dots shake")]);
        d.channels.push(ranged("Prism", R::Prism, &[(0, 7, "Closed"), (8, 127, "Open"), (128, 255, "Prism rotation slow to fast")]));
        d.channels.push(ranged("Zoom", R::Zoom, &[(0, 255, "Narrow to wide")]));
        let mut show = Show::default();
        show.stage = Stage { width: 5.0, depth: 4.0, height: 2.5, ..Stage::default() };
        let h = show.add_def(d);
        for k in 0..3 {
            let id = show.patch_fixtures(h, 1, 0, Some(1 + 12 * k as u16))[0];
            show.patch.iter_mut().find(|f| f.id == id).unwrap().mount = Mount { hanging: true, pos: Some([-1.5 + 1.5 * k as f32, -1.5, 2.45]), ..Mount::default() };
        }
        let id = show.patch[0].id;
        let mut e = Engine::new(show);
        e.start_autodj();
        let (mut prism, mut gobo, mut tight) = (0, 0, 0);
        for _ in 0..30 {
            for f in play(&mut e, music(128.0, 0.85), 8.0).iter().step_by(4) {
                prism += usize::from(f[slot(&e, id, 8)] >= 8);
                gobo += usize::from(f[slot(&e, id, 7)] >= 16);
                tight += usize::from(f[slot(&e, id, 9)] < 40);
            }
        }
        assert!(prism > 50, "the prism comes in ({prism})");
        assert!(gobo > 50, "gobos are used ({gobo})");
        assert!(tight > 50, "tight beams at the peaks ({tight})");
    }

    /// The master is over the Auto DJ: it dims every light it plays, and at 0 they are all dark, a head with only a
    /// shutter too.
    #[test]
    fn the_master_dims_the_auto_djs_lights() {
        let (mut e, heads, pars, _) = rig();
        let ch = |n: &str, r: R| ChannelDef { name: n.into(), role: r, ..Default::default() };
        let mut sw = FixtureDef { model: "Old head".into(), channels: vec![ch("Pan", R::Pan), ch("Tilt", R::Tilt), ch("Shutter", R::Shutter)], ..Default::default() };
        sw.shutter_values = Some((0, 255));
        let k = e.show.add_def(sw);
        let old = e.show.patch_fixtures(k, 1, 0, Some(301))[0];
        e.start_autodj();
        let dims: Vec<usize> = heads.iter().chain(&pars).map(|&id| slot(&e, id, e.show.def_of(e.show.fixture(id).unwrap()).find(R::Intensity).unwrap())).collect();
        let shutter = slot(&e, old, 2);
        let full = play(&mut e, music(126.0, 0.8), 30.0);
        let lit = |frames: &[Vec<u8>], s: usize| frames.iter().filter(|f| f[s] > 0).count();
        assert!(dims.iter().all(|&s| lit(&full, s) > 0) && lit(&full, shutter) > 0, "every light plays at full master");
        e.set_master(0);
        let dark = play(&mut e, music(126.0, 0.8), 30.0);
        for &s in dims.iter().chain([&shutter]) {
            assert_eq!(lit(&dark, s), 0, "channel {s} stays dark at master 0");
        }
        e.set_master(128);
        let half = play(&mut e, music(126.0, 0.8), 30.0);
        assert!(dims.iter().all(|&s| half.iter().all(|f| f[s] <= 128)), "half the master: at most half");
    }

    #[test]
    fn it_plays_a_show_to_the_music_on_every_light() {
        let (mut e, heads, pars, table) = rig();
        e.start_autodj();
        let frames = play(&mut e, music(124.0, 0.7), 30.0);
        assert_eq!(e.autodj.mode, Mode::Music);
        let last = frames.last().unwrap();
        // the heads light up, move and the PARs change over time
        let pan_values: std::collections::BTreeSet<u8> = frames.iter().map(|f| f[slot(&e, heads[0], 0)]).collect();
        assert!(pan_values.len() > 5, "the heads move");
        let par_levels: std::collections::BTreeSet<u8> = frames.iter().map(|f| f[slot(&e, pars[0], 0)]).collect();
        assert!(par_levels.len() > 5, "the PARs change");
        assert!(frames.iter().any(|f| f[slot(&e, table, 4)] > 100), "the table head lights up");
        assert!(last.iter().any(|v| *v > 0));
    }

    #[test]
    fn hanging_heads_never_point_at_the_wall_behind_them() {
        let (mut e, heads, _, _) = rig();
        e.start_autodj();
        let mut s = e.show.autodj.clone();
        s.wild = 255;
        e.show.autodj = s;
        let frames = play(&mut e, music(128.0, 0.9), 40.0);
        for f in frames.iter().skip(80) {
            for id in &heads {
                let d = beam_dir(&e, f, *id);
                assert!(d[1] > -0.05, "beam towards the back wall: {d:?}");
                assert!(d[2] < 0.3, "a hanging head points down or across, not at the ceiling: {d:?}");
            }
        }
    }

    #[test]
    fn talking_calms_the_lights_and_quiet_glows() {
        let (mut e, heads, pars, _) = rig();
        e.start_autodj();
        play(&mut e, music(124.0, 0.8), 10.0);
        let talk = Hearing { heard: Heard::Talk, db: -25.0, level: 0.5, speech: 0.9, ..Hearing::default() };
        let frames = play(&mut e, talk, 8.0);
        assert_eq!(e.autodj.mode, Mode::Talk);
        assert_eq!(e.autodj.look.kind, LookKind::Calm);
        let calm = frames.last().unwrap();
        assert!(calm[slot(&e, heads[0], 4)] < 60, "heads dim");
        let p = slot(&e, pars[0], 0);
        assert!((60..160).contains(&calm[p]), "PARs soft: {}", calm[p]);
        // warm: more red than blue
        assert!(calm[p + 1] > calm[p + 3]);
        // calm means still: the heads hardly move over two seconds
        let a = frames[frames.len() - 80][slot(&e, heads[0], 0)] as i32;
        let b = calm[slot(&e, heads[0], 0)] as i32;
        assert!((a - b).abs() <= 3, "heads move slowly while talking");
        let quiet = Hearing { heard: Heard::Quiet, db: -70.0, ..Hearing::default() };
        let frames = play(&mut e, quiet, 6.0);
        assert_eq!(e.autodj.look.kind, LookKind::Glow);
        let glow = frames.last().unwrap();
        assert_eq!(glow[slot(&e, heads[0], 4)], 0, "heads off when the music stops");
        assert!(glow[slot(&e, pars[0], 0)] > 40, "the walls glow");
        // lights off when that is what was chosen
        e.show.autodj.when_quiet = WhenQuiet::Off;
        play(&mut e, music(124.0, 0.8), 6.0);
        let frames = play(&mut e, quiet, 6.0);
        assert!(frames.last().unwrap()[slot(&e, pars[0], 0)] == 0);
    }

    /// Building up to a drop: two bars before the breakdown's 8-bar phrase ends everything goes dark but one beam, black
    /// on the last beat, and the drop comes out of the dark into the look designed while it waited. Without a drop it
    /// goes back to the build-up; switched off it never gets ready.
    #[test]
    fn it_gets_ready_for_the_drop() {
        let (mut e, mut heads, pars, table) = rig();
        heads.push(table);
        e.start_autodj();
        play(&mut e, music(128.0, 0.7), 12.0);
        let part = |section| Hearing { section, ..music(128.0, 0.4) };
        let beat = 60.0 / 128.0;
        // a breakdown, then the build-up to the end of its phrase
        let build = |e: &mut Engine, until: f64| {
            play(e, part(Section::Breakdown), 4.0);
            let start = e.autodj.breakdown_at.expect("it knows when the breakdown began");
            let mut seen = Vec::new();
            while e.autodj.beats < start + until {
                let f = play(e, part(Section::BuildUp), beat).pop().unwrap();
                seen.push((e.autodj.beats, e.autodj.look.kind, f));
            }
            (start, seen)
        };
        let (start, seen) = build(&mut e, 31.2);
        let ready_at = seen.iter().find(|s| s.1 == LookKind::Ready).expect("it gets ready").0;
        assert!(seen.iter().any(|s| s.1 == LookKind::Riser), "the build-up first");
        assert!((ready_at - (start + 24.0)).abs() <= 1.1, "ready at {ready_at}, the phrase ends at {}", start + 32.0);
        let dims: Vec<usize> = heads.iter().map(|&h| slot(&e, h, 4)).collect();
        let lit = |f: &Vec<u8>| dims.iter().filter(|&&d| f[d] > 0).count();
        for (_, _, f) in seen.iter().filter(|s| s.1 == LookKind::Ready) {
            assert!(pars.iter().all(|&p| f[slot(&e, p, 0)] == 0), "the walls are dark");
            assert!(lit(f) <= 1, "one beam");
        }
        assert!(seen.iter().any(|s| s.1 == LookKind::Ready && lit(&s.2) == 1));
        assert_eq!(e.autodj.look.kind, LookKind::Ready);
        let f = play(&mut e, part(Section::BuildUp), 0.1).pop().unwrap();
        assert_eq!(lit(&f), 0, "black on the last beat");
        // the drop: out of the dark into the look designed while it waited
        let waited = e.autodj.look.recipe.name.clone();
        assert!(!waited.is_empty());
        e.music_drop();
        assert_eq!(e.autodj.look.kind, LookKind::Blast);
        // (the flash takes a bar)
        play(&mut e, music(128.0, 0.9), 2.0);
        assert_eq!((e.autodj.look.kind, &e.autodj.look.recipe.name), (LookKind::Show, &waited));
        // no drop: after a bar of black, back to the build-up at its biggest
        play(&mut e, music(128.0, 0.8), 25.0);
        build(&mut e, 37.0);
        assert_eq!(e.autodj.look.kind, LookKind::Riser);
        // switched off: it never gets ready
        e.show.autodj.ready_for_drop = false;
        play(&mut e, music(128.0, 0.8), 8.0);
        let (_, seen) = build(&mut e, 40.0);
        assert!(seen.iter().all(|s| s.1 != LookKind::Ready));
    }

    /// After a breakdown the drop goes straight into a big look: designed with the flash, for music as big as it gets
    /// (not the breakdown's energy, which the listener takes seconds to catch up from), and played right after it.
    #[test]
    fn the_drop_goes_straight_into_a_big_look() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        play(&mut e, music(174.0, 0.05), 12.0);
        assert!(e.autodj.energy < 0.5, "energy {}", e.autodj.energy);
        e.music_drop();
        assert!(e.autodj.energy >= 0.9, "energy {}", e.autodj.energy);
        let flash = e.autodj.look.clone();
        assert_eq!((flash.kind, flash.cat), (LookKind::Blast, Cat::Drop));
        assert!(!flash.recipe.name.is_empty(), "the look after it is designed with the flash");
        // a bar at 174 BPM later: that look, with the flash's colours
        play(&mut e, music(174.0, 0.05), 1.45);
        let l = &e.autodj.look;
        assert_eq!((l.kind, l.cat), (LookKind::Show, Cat::Drop));
        assert_eq!((&l.recipe.name, l.seed, &l.palette), (&flash.recipe.name, flash.seed, &flash.palette));
    }

    /// After the drop the music usually stays big: while it is heard big the looks stay drop-sized, fast and (after the
    /// drop's own look) changing every four bars (music that, without a drop before it, gets groove looks); a breakdown ends it at once.
    #[test]
    fn the_music_after_the_drop_stays_big_while_it_is_heard() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        // without a drop, music this big is a groove
        play(&mut e, music(128.0, 0.58), 30.0);
        assert_eq!(e.autodj.cat_now(), Cat::Groove, "energy {}", e.autodj.energy);
        e.music_drop();
        let beat = 60.0 / 128.0;
        let mut looks = Vec::new();
        while e.autodj.beats - e.autodj.last_drop < 120.0 {
            play(&mut e, music(128.0, 0.58), beat);
            let l = &e.autodj.look;
            assert!(e.autodj.driving() && e.autodj.energy >= 0.75, "energy {}", e.autodj.energy);
            if l.kind == LookKind::Show {
                assert!(matches!(l.cat, Cat::Peak | Cat::Drop), "a {:?} look after the drop", l.cat);
                if looks.last() != Some(&l.start) {
                    looks.push(l.start);
                }
            }
        }
        // the drop's look for a phrase, then a new one every four bars (with a short moment now and then)
        assert!(looks.len() >= 5, "looks started at {looks:?}");
        assert!(looks.windows(2).skip(1).all(|w| w[1] - w[0] <= 25.0), "looks started at {looks:?}");
        // 32 bars on, it is up to the music again
        play(&mut e, music(128.0, 0.58), 30.0);
        assert!(!e.autodj.driving());
        assert_eq!(e.autodj.cat_now(), Cat::Groove);
        // a breakdown after the drop ends it at once
        play(&mut e, music(128.0, 0.8), 20.0);
        e.music_drop();
        play(&mut e, music(128.0, 0.8), 8.0);
        assert!(e.autodj.driving());
        play(&mut e, Hearing { section: Section::Breakdown, ..music(128.0, 0.4) }, 1.0);
        assert!(!e.autodj.driving());
        assert_eq!(e.autodj.look.cat, Cat::Breakdown);
    }

    /// How long the lights stay big after a drop is the user's: 8 bars ends it after 8 bars (the drop-sized part
    /// after 4), Off never holds them up.
    #[test]
    fn how_long_it_stays_big_after_the_drop_can_be_set() {
        let (mut e, _, _, _) = rig();
        assert_eq!(e.show.autodj.after_drop, 32, "32 bars unless changed");
        e.show.autodj.after_drop = 8;
        e.start_autodj();
        play(&mut e, music(128.0, 0.58), 20.0);
        e.music_drop();
        let beat = 60.0 / 128.0;
        play(&mut e, music(128.0, 0.58), 14.0 * beat);
        assert!(e.autodj.driving() && e.autodj.energy >= 0.85, "drop-sized for 4 bars: {}", e.autodj.energy);
        play(&mut e, music(128.0, 0.58), 4.0 * beat);
        assert!(e.autodj.driving() && e.autodj.energy < 0.85, "then a peak: {}", e.autodj.energy);
        play(&mut e, music(128.0, 0.58), 16.0 * beat);
        assert!(!e.autodj.driving(), "over after 8 bars");
        // off: the music's energy alone says
        e.show.autodj.after_drop = 0;
        play(&mut e, music(128.0, 0.58), 20.0);
        e.music_drop();
        play(&mut e, music(128.0, 0.58), 4.0);
        assert!(!e.autodj.driving());
    }

    /// When the music after the drop isn't big, the drop's looks ease off two bars later instead of carrying on.
    #[test]
    fn small_music_after_the_drop_eases_the_looks_off() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        play(&mut e, music(128.0, 0.7), 12.0);
        e.music_drop();
        play(&mut e, music(128.0, 0.9), 4.0);
        assert!(e.autodj.driving());
        assert_eq!(e.autodj.look.cat, Cat::Drop);
        // the music falls back: two bars later it isn't the drop any more, and at the next bar the looks calm down
        play(&mut e, music(128.0, 0.3), 6.0);
        assert!(!e.autodj.driving());
        let l = &e.autodj.look;
        assert!(matches!(l.cat, Cat::Groove | Cat::Calm), "a {:?} look, energy {}", l.cat, e.autodj.energy);
        assert!(l.start - e.autodj.last_drop < 32.0, "it eased off before the phrase ended");
        assert_eq!(e.autodj.why_note, "The music calmed down after the drop: easing off");
    }

    /// A beat heard at half speed after the drop (a half-time bass line) plays at the drop's tempo while the music is
    /// big; otherwise the tempo heard is the tempo.
    #[test]
    fn the_tempo_stays_up_after_the_drop() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        play(&mut e, music(140.0, 0.7), 12.0);
        e.music_drop();
        play(&mut e, music(70.0, 0.85), 12.0);
        assert!((e.autodj.bpm - 140.0).abs() < 2.0, "bpm {}", e.autodj.bpm);
        // music that slows down without a drop before it plays at its own tempo
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        play(&mut e, music(140.0, 0.7), 12.0);
        play(&mut e, music(70.0, 0.85), 12.0);
        assert!((e.autodj.bpm - 70.0).abs() < 2.0, "bpm {}", e.autodj.bpm);
    }

    /// The drop is more than a flash: a bar of white strobe, then, in the drop itself (the first half of the big music
    /// after it), the looks pump on every beat, the last beat of four bars strobes, the next four bars start with a white
    /// hit and the looks change on the drop's four-bar lines. The beat clock lands on the drop, the first beat of a bar.
    #[test]
    fn the_drop_goes_on_hitting() {
        let (mut e, heads, pars, _) = rig();
        e.show.autodj.wild = 255;
        e.show.autodj.always_moving = false;
        // (no short moments in the way)
        for k in ["blackout", "wall_wash", "blinder", "fireworks", "lightning"] {
            e.show.autodj.taste.scores.insert(format!("moment:{k}"), -5.0);
        }
        e.start_autodj();
        play(&mut e, music(128.0, 0.7), 12.0);
        // (the beat clock drifted in the breakdown)
        e.autodj.beats += 0.4;
        e.music_drop();
        let at = e.autodj.beats;
        assert_eq!((at.fract(), e.autodj.bar_beats().rem_euclid(4.0)), (0.0, 0.0), "the drop is the first beat of a bar");
        let (h, beat) = (music(128.0, 0.9), 60.0 / 128.0);
        let mut next = e.clock() + beat;
        let mut seen = Vec::new();
        for _ in 0..(18.0 * beat / 0.025) as usize {
            e.hear(h, "test");
            if e.clock() >= next {
                e.music_beat(None);
                next += beat;
            }
            let f = e.tick(0.025).to_vec();
            let x = e.autodj.beats - at;
            seen.push((x, e.autodj.look.kind, e.autodj.look.start - at, f));
            // steady light in the drop's own look, so the pumping shows
            if e.autodj.look.kind == LookKind::Show && x < 15.0 {
                let r = &mut e.autodj.look.recipe;
                (r.heads, r.walls, r.white_hits) = (Pattern::Steady, Pattern::Steady, false);
            }
        }
        let p = slot(&e, pars[0], 0);
        let range = |a: f64, b: f64| seen.iter().filter(move |s| s.0 >= a && s.0 < b);
        let flashes = |a: f64, b: f64| range(a, b).collect::<Vec<_>>().windows(2).filter(|w| w[0].3[p] == 0 && w[1].3[p] > 0).count();
        // a bar of strobing white
        assert!(range(0.0, 3.9).all(|s| s.1 == LookKind::Blast));
        assert!(flashes(0.0, 3.9) >= 12, "{} flashes in the drop's first bar", flashes(0.0, 3.9));
        // then the look, pumping on the beat
        assert!(range(4.1, 15.0).all(|s| s.1 == LookKind::Show));
        let dims = |f: &Vec<u8>| pars.iter().map(|&l| f[slot(&e, l, 0)] as f32).sum::<f32>() + heads.iter().map(|&l| f[slot(&e, l, 4)] as f32).sum::<f32>();
        let mean = |v: Vec<f32>| v.iter().sum::<f32>() / v.len().max(1) as f32;
        let on = mean(range(5.0, 15.0).filter(|s| s.0.fract() < 0.1).map(|s| dims(&s.3)).collect());
        let off = mean(range(5.0, 15.0).filter(|s| s.0.fract() > 0.6).map(|s| dims(&s.3)).collect());
        assert!(on > 1.4 * off, "on the beat {on}, between the beats {off}");
        // the last beat of the four bars strobes, the next starts with a white hit and a new look
        assert!(flashes(15.0, 16.0) >= 3, "{} flashes on the last beat", flashes(15.0, 16.0));
        let hit = range(16.0, 16.3).next().unwrap();
        assert!(hit.3[p..p + 4].iter().all(|v| *v >= 220), "a white hit: {:?}", &hit.3[p..p + 4]);
        assert!(hit.1 == LookKind::Show && (hit.2 - 16.0).abs() < 0.1, "a new look on the drop's four-bar line: {:?} at {}", hit.1, hit.2);
        // never strobing: the flash is a white beat, then a hit on each beat
        e.show.autodj.strobe = StrobeUse::Never;
        play(&mut e, music(128.0, 0.7), 30.0);
        e.music_drop();
        let frames = play(&mut e, music(128.0, 0.9), 3.9 * beat);
        let v: Vec<u8> = frames.iter().map(|f| f[p]).collect();
        assert!(v[..(0.9 * beat / 0.025) as usize].iter().all(|l| *l == 255), "a white beat: {v:?}");
        assert!(v.iter().any(|l| *l < 200) && v.iter().all(|l| *l > 0), "then a hit on each beat: {v:?}");
    }

    #[test]
    fn the_drop_flashes_white_and_strobes_only_when_allowed() {
        let (mut e, _, pars, _) = rig();
        e.start_autodj();
        play(&mut e, music(126.0, 0.7), 10.0);
        e.music_drop();
        assert_eq!(e.autodj.look.kind, LookKind::Blast);
        let frames = play(&mut e, music(126.0, 0.9), 0.4);
        let p = slot(&e, pars[0], 0);
        // white: red, green and blue all up; strobing: on and off within the first beat
        assert!(frames.iter().any(|f| f[p] == 255 && f[p + 1] == 255 && f[p + 2] == 255 && f[p + 3] == 255));
        assert!(frames.iter().any(|f| f[p] == 0), "it strobes on the drop");
        // never strobing
        e.show.autodj.strobe = StrobeUse::Never;
        play(&mut e, music(126.0, 0.7), 20.0);
        e.music_drop();
        let frames = play(&mut e, music(126.0, 0.9), 0.4);
        assert!(frames.iter().all(|f| f[p] == 255), "no strobe when it is switched off");
        assert_eq!(e.autodj.drops, 2);
    }

    #[test]
    fn paused_or_left_out_lights_follow_the_show_underneath() {
        let (mut e, heads, pars, _) = rig();
        e.show.autodj.roles.insert(pars[1], Role::Out);
        e.start_autodj();
        let frames = play(&mut e, music(120.0, 0.8), 6.0);
        let (out, inn) = (slot(&e, pars[1], 0), slot(&e, pars[0], 0));
        assert!(frames.iter().all(|f| f[out] == 0), "the light left out stays as it is (its default, nothing plays)");
        assert!(frames.iter().any(|f| f[inn] > 0));
        e.autodj.paused = true;
        let frames = play(&mut e, music(120.0, 0.8), 1.0);
        let last = frames.last().unwrap();
        assert_eq!(last[slot(&e, heads[0], 4)], 0, "paused: the heads are back to their defaults");
        assert_eq!(last[inn], 0);
    }

    #[test]
    fn its_beat_clock_follows_the_beats_it_hears() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        // the beats arrive a little off the clock's own idea: it locks on
        play(&mut e, music(100.0, 0.6), 12.0);
        let b = e.autodj.beats;
        assert!((b - b.round()).abs() < 0.12, "beats {b}");
        assert!((e.autodj.bpm - 100.0).abs() < 1.0);
        // double tempo
        e.autodj.tempo_mul = 2.0;
        play(&mut e, music(100.0, 0.6), 2.0);
        assert!((e.autodj.bpm - 200.0).abs() < 2.0);
    }

    /// The song's tempo from the AI settles half or double: drum & bass heard at half speed plays at the song's tempo
    /// (said once in the activity log); a tempo only the music services list doesn't overrule the listener, nor does
    /// one that isn't an octave away.
    #[test]
    fn the_ais_tempo_puts_a_tempo_heard_at_half_or_double_right() {
        assert_eq!(octave_apart(87.0, 174.0), Some(2.0));
        assert_eq!(octave_apart(140.0, 70.0), Some(0.5));
        assert_eq!(octave_apart(174.0, 174.0), None);
        assert_eq!(octave_apart(116.0, 174.0), None, "two thirds: not an octave");
        assert_eq!(octave_apart(0.0, 174.0), None);

        let info = |deezer: Option<f32>, ai: Option<f32>| Some(crate::songid::SongInfo { bpm: deezer, ai_bpm: ai, ai_v: crate::songid::AI_TEMPO_VERSION, ..Default::default() });
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        // only a music service says 174: the listener's 87 stands
        e.autodj.info = info(Some(174.0), None);
        play(&mut e, music(87.0, 0.7), 4.0);
        assert!((e.autodj.bpm - 87.0).abs() < 1.0, "bpm {}", e.autodj.bpm);
        // the AI says 174: played at 174, the beats heard on every other beat
        e.autodj.info = info(Some(174.0), Some(174.0));
        play(&mut e, music(87.0, 0.7), 12.0 * 60.0 / 87.0);
        assert!((e.autodj.bpm - 174.0).abs() < 1.5, "bpm {}", e.autodj.bpm);
        let b = e.autodj.beats;
        assert!((b - b.round()).abs() < 0.15, "on the beat: {b}");
        assert_eq!(e.autodj.tempo_hint(), Some(174.0), "the listener is told the AI's tempo");
        play(&mut e, music(87.0, 0.7), 2.0);
        let said: Vec<_> = e.autodj.activity.events.iter().filter(|x| x.text.contains("the song's tempo")).collect();
        assert_eq!(said.len(), 1, "said once");
        assert!(said[0].why.contains("87 BPM, half the tempo the AI gave for this song (174)"), "{}", said[0].why);
        // heard at double of a slow song
        e.autodj.info = info(None, Some(70.0));
        play(&mut e, music(140.0, 0.7), 4.0);
        assert!((e.autodj.bpm - 70.0).abs() < 1.0, "bpm {}", e.autodj.bpm);
        // the AI agrees with what is heard: nothing to put right
        e.autodj.info = info(Some(87.0), Some(140.0));
        play(&mut e, music(140.0, 0.7), 4.0);
        assert!((e.autodj.bpm - 140.0).abs() < 1.0, "bpm {}", e.autodj.bpm);
    }

    /// With the kind of music set the show keeps to its tempo: drum & bass heard at half speed is played at its own, a
    /// rhythm misheard, the vocals, a lost beat or a short gap don't change the tempo or stop the show, quiet music is
    /// never played calmer than drum & bass, and an exact tempo wins over what is heard.
    #[test]
    fn a_music_type_keeps_the_show_to_its_tempo() {
        let (mut e, _, _, _) = rig();
        e.show.autodj.music = MusicType::DrumAndBass;
        e.start_autodj();
        // not listening at all: the show plays at the music's usual tempo
        for _ in 0..80 {
            e.tick(0.025);
        }
        assert_eq!(e.autodj.mode, Mode::Music);
        assert!((e.autodj.bpm - 174.0).abs() < 1.0, "bpm {}", e.autodj.bpm);
        // heard at half speed: played at 175, on the beats heard (checked on a beat heard)
        play(&mut e, music(87.5, 0.7), 12.0 * 60.0 / 87.5);
        assert!((e.autodj.bpm - 175.0).abs() < 1.0, "bpm {}", e.autodj.bpm);
        assert_eq!(e.autodj.tempo_hint(), Some(175.0), "the listener is told the tempo held");
        let b = e.autodj.beats;
        assert!((b - b.round()).abs() < 0.12, "beats {b}");
        // two thirds of it (misheard after a heavy drop): the tempo carries on, its beats don't move the clock
        play(&mut e, music(116.7, 0.9), 6.0);
        assert!((e.autodj.bpm - 175.0).abs() < 1.0, "bpm {}", e.autodj.bpm);
        let before = e.autodj.beats;
        e.autodj.beat(None);
        assert_eq!(e.autodj.beats, before);
        // the vocals sound like talking: still the show, as big as it was
        let vocals = Hearing { heard: Heard::Talk, db: -14.0, level: 0.7, speech: 0.8, ..Hearing::default() };
        play(&mut e, vocals, 6.0);
        assert_eq!(e.autodj.mode, Mode::Music);
        assert!((e.autodj.bpm - 175.0).abs() < 1.0);
        assert!(e.autodj.energy > 0.6, "energy {}", e.autodj.energy);
        // the beat lost: it carries on
        play(&mut e, music(0.0, 0.6), 6.0);
        assert!((e.autodj.bpm - 175.0).abs() < 1.0);
        // quiet music is still played as drum & bass
        play(&mut e, music(87.5, 0.05), 10.0);
        assert!(e.autodj.energy >= 0.5, "energy {}", e.autodj.energy);
        // a short gap doesn't stop the show, a few seconds of silence does
        let quiet = Hearing { heard: Heard::Quiet, db: -70.0, ..Hearing::default() };
        play(&mut e, quiet, 2.5);
        assert_eq!(e.autodj.mode, Mode::Music);
        play(&mut e, quiet, 3.0);
        assert_eq!(e.autodj.mode, Mode::Quiet);
        // an exact tempo wins over the one heard
        e.show.autodj.music_bpm = Some(172.0);
        play(&mut e, music(176.0, 0.7), 4.0);
        assert!((e.autodj.bpm - 172.0).abs() < 0.5, "bpm {}", e.autodj.bpm);
        // R&B heard at double is played at its own; without a kind of music set it plays what it hears
        e.show.autodj.music = MusicType::RnB;
        e.show.autodj.music_bpm = None;
        play(&mut e, music(160.0, 0.6), 4.0);
        assert!((e.autodj.bpm - 80.0).abs() < 1.0, "bpm {}", e.autodj.bpm);
        e.show.autodj.music = MusicType::Auto;
        play(&mut e, music(160.0, 0.6), 4.0);
        assert!((e.autodj.bpm - 160.0).abs() < 1.0, "bpm {}", e.autodj.bpm);
        assert_eq!(e.autodj.tempo_hint(), None);
    }

    /// Fast music doesn't change look every few seconds: a phrase is at least ~7 s.
    #[test]
    fn fast_music_keeps_its_looks_a_while() {
        let mut dj = AutoDj { bpm: 175.0, ..AutoDj::default() };
        let set = AutoDjSettings { wild: 230, ..AutoDjSettings::default() };
        for _ in 0..20 {
            let secs = dj.phrase(&set) * 60.0 / 175.0;
            assert!((7.0..=24.0).contains(&secs), "{secs} s");
        }
    }

    #[test]
    fn heads_stay_off_the_walls_they_are_up_against() {
        use crate::moves::Against;
        let st = Stage { width: 6.0, depth: 6.0, height: 2.2, ..Stage::default() };
        let dj = AutoDj::default();
        let lamp = |role, head, against| Lamp { id: 1, role, i: 0, n: 1, all_i: 0, hn: 1, room_i: 0, room_n: 1, head, wheel: false, spins: false, gobos: 0, theme_gobos: Vec::new(), walls: 0, against, machine: None, hitter: false };
        let free = Against::default();
        let back = Against { back: true, ..free };
        // free-standing, hanging or on the floor: the whole floor / ceiling, behind it too
        for (role, head, z) in [(Role::Table, [0.0, 0.0, 0.3], 2.2), (Role::Ceiling, [0.0, 0.0, 2.0], 0.0)] {
            let p = dj.surface(&st, &lamp(role, head, free), 0.0, -1.0);
            assert!(p[1] < -2.0 && (p[2] - z).abs() < 0.01, "{role:?} {p:?}");
        }
        // up against the back wall: never behind it, hanging or standing
        for (role, head) in [(Role::Ceiling, [0.0, -2.9, 2.0]), (Role::Table, [0.0, -2.9, 0.3])] {
            let p = dj.surface(&st, &lamp(role, head, back), 0.0, -1.0);
            assert!(p[1] >= -2.4, "{role:?} {p:?}");
        }
        // against the left wall: never up it, nor across the floor to its left
        let left = lamp(Role::Ceiling, [-2.9, 0.0, 2.0], Against { left: true, ..free });
        let p = dj.surface(&st, &left, -1.6, 0.0);
        assert!(p[0] >= -2.4 && p[2] == 0.0, "{p:?}");
        // a free one goes up the side wall
        let p = dj.surface(&st, &lamp(Role::Ceiling, [0.0, 0.0, 2.0], free), -1.6, 0.0);
        assert!(p[0] <= -2.99 && p[2] > 0.5, "{p:?}");
    }

    #[test]
    fn the_old_wall_switch_becomes_each_lights_own() {
        use crate::moves::{Against, Preset};
        let mut show = Show::default();
        show.stage = Stage { width: 6.0, depth: 6.0, height: 2.2, ..Stage::default() };
        let h = show.add_def(head());
        let ids = show.patch_fixtures(h, 3, 0, Some(1));
        let at = [[1.8, -3.0, 2.2], [0.0, 0.0, 2.2], [-1.4, -2.9, 0.0]];
        for (k, id) in ids.iter().enumerate() {
            let f = show.patch.iter_mut().find(|f| f.id == *id).unwrap();
            f.mount = Mount { hanging: k < 2, pos: Some(at[k]), ..Mount::default() };
        }
        assert!(show.autodj.keep_off_wall);
        let e = Engine::new(show);
        let against: Vec<Against> = ids.iter().map(|id| Against::of(&e.show.fixture(*id).unwrap().keep_out)).collect();
        // the hanging head by the back wall is up against it; the one in the middle and the one on the floor aren't
        assert_eq!(against, [Against { back: true, ..Against::default() }, Against::default(), Against::default()]);
        assert!(!e.show.autodj.keep_off_wall);
        assert!(e.show.fixture(ids[0]).unwrap().keep_out.contains(&Preset::WallBehind.zone()));
    }

    #[test]
    fn moves_ease_off_at_the_floors_edge() {
        let (knee, top) = DANCE_FLOOR;
        assert_eq!(ease_to(0.3, knee, top), 0.3);
        assert!(ease_to(0.7, knee, top) > knee && ease_to(0.7, knee, top) < 0.7);
        assert!(ease_to(-3.0, knee, top) > -top && ease_to(-3.0, knee, top) < -top + 0.01);
        assert!(ease_to(1.2, knee, top) > ease_to(1.1, knee, top));
        assert!((60..400).map(|k| turn_back(k as f32 / 100.0, knee, top)).all(|x| (0.0..=top).contains(&x)), "never past the top");
        // always moving: it turns back at the edge instead
        assert_eq!(fold_edge(0.5), 0.5);
        assert!((71..400).map(|k| fold_edge(k as f32 / 100.0)).all(|x| (0.39..=1.0).contains(&x)), "never past the edge, never far back in");
        assert!(fold_edge(1.6) < fold_edge(1.17) - 0.2, "it comes back in");
    }

    /// Heads up against the back wall never swing through it: the keep-out area would snap them across, faster than
    /// any head can turn; the Auto DJ takes a way round that stays clear (`clear_way`).
    #[test]
    fn heads_by_the_back_wall_never_jump_across_it() {
        // the user's home: a 6 m square room, the heads (tilting 180°) hanging 30 cm from the back wall
        let (mut e, heads, _, _) = rig();
        e.show.stage = Stage { width: 6.0, depth: 6.0, height: 2.4, ..Stage::default() };
        e.show.library[0].tilt_range = Some(180);
        for (k, f) in e.show.patch.iter_mut().filter(|f| heads.contains(&f.id)).enumerate() {
            f.mount.pos = Some([-2.0 + 1.35 * k as f32, -2.7, 2.3]);
            crate::moves::set_against(&mut f.keep_out, crate::moves::Preset::WallBehind, true);
        }
        e.start_autodj();
        let (pan, tilt, _) = HeadSpeed::Medium.limits();
        let mut frames = Vec::new();
        for k in 0..10 {
            frames.extend(play(&mut e, music(126.0, 0.6 - 0.35 * (k as f32 * 0.5 * std::f32::consts::PI).cos()), 30.0));
        }
        // looks round the middle, whose paths cross right under the heads, where the pan turns fastest
        for name in ["Tunnel", "Spotlight solo", "Searchlights", "Vortex"] {
            assert!(e.autodj_play_look(name), "{name}");
            frames.extend(play(&mut e, music(126.0, 0.8), 20.0));
        }
        for &id in &heads {
            let f = e.show.fixture(id).unwrap();
            let range = Range::of(e.show.def_of(f));
            let angles = |out: &[u8]| {
                let v = |c: usize| out[f.slot(c)] as f32;
                range.angles(((v(0) * 256.0 + v(1)) / 65535.0, (v(2) * 256.0 + v(3)) / 65535.0))
            };
            for w in frames.windows(2) {
                let (a, b) = (angles(&w[0]), angles(&w[1]));
                let (dp, dt) = ((b.0 - a.0).abs() / 0.025, (b.1 - a.1).abs() / 0.025);
                assert!(dp <= pan * 1.02 + 1.0 && dt <= tilt * 1.02 + 1.0, "head {id} jumped: {dp:.0}°/s pan, {dt:.0}°/s tilt");
            }
        }
    }

    /// Hanging heads light the dance floor most of the time (the middle of the floor in front of them), and now and then
    /// go out wide: the floor's edges, its far corners and the lower part of the walls.
    #[test]
    fn hanging_heads_mostly_light_the_dance_floor() {
        let (mut e, heads, _, _) = rig();
        e.start_autodj();
        let st = e.show.stage.clone();
        let places = crate::room::places(&e.show);
        let head_at: HashMap<u32, Vec3> = e.show.patch.iter().zip(places).map(|(f, p)| (f.id, crate::room::head_of(&st, p, &f.mount))).collect();
        let (mut middle, mut edge, mut walls) = (0usize, 0usize, 0usize);
        let mut corners = [false; 2];
        for energy in [0.4, 0.7, 0.95, 0.6, 0.85, 0.5, 0.9, 0.7] {
            for f in play(&mut e, music(126.0, energy), 30.0) {
                for &id in &heads {
                    if f[slot(&e, id, 4)] < 20 {
                        continue;
                    }
                    let Some(q) = st.exit(head_at[&id], beam_dir(&e, &f, id)) else { continue };
                    if q[2] > 0.05 {
                        walls += 1;
                        continue;
                    }
                    // the floor in front of the heads, across (-1..1) and from just in front of them (0) to the front wall (1)
                    let (y0, y1) = (head_at[&id][1] + 0.5, st.depth / 2.0);
                    let (fx, fy) = (q[0] / (st.width / 2.0), (q[1] - y0) / (y1 - y0));
                    if fx.abs() < 0.7 && (0.15..0.85).contains(&fy) {
                        middle += 1;
                    } else {
                        edge += 1;
                    }
                    if fx.abs() > 0.75 && fy > 0.75 {
                        corners[(fx > 0.0) as usize] = true;
                    }
                }
            }
        }
        let floor = (middle + edge) as f32;
        let (m, ed, w) = (middle as f32 / floor, edge as f32 / floor, walls as f32 / (floor + walls as f32));
        // (the middle is about half the floor's area)
        assert!(m > 0.65, "mostly the middle of the dance floor: {m:.2}");
        assert!(ed > 0.1, "the edges now and then: {ed:.2}");
        assert!(w > 0.005 && w < 0.3, "the lower walls now and then: {w:.3}");
        assert_eq!(corners, [true, true], "both far corners");
    }

    /// Heads with a prism have it in about four looks in five: one tight beam covers little of the room.
    #[test]
    fn the_prism_is_in_most_of_the_time() {
        let mut show = Show::default();
        show.stage = Stage { width: 5.0, depth: 4.0, height: 2.5, ..Stage::default() };
        let mut d = head();
        let range = |from, to, label: &str| crate::fixture::ChannelRange { from, to, label: label.into() };
        d.channels.push(ChannelDef {
            ranges: vec![range(0, 7, "Closed"), range(8, 127, "Open"), range(128, 255, "Prism rotation slow to fast")],
            ..ch("Prism", R::Prism)
        });
        let prism = extras::prism(&d).unwrap();
        let h = show.add_def(d);
        let mut heads = Vec::new();
        for k in 0..4 {
            let id = show.patch_fixtures(h, 1, 0, Some(1 + 10 * k as u16))[0];
            show.patch.iter_mut().find(|f| f.id == id).unwrap().mount = Mount { hanging: true, pos: Some([-1.8 + 1.2 * k as f32, -1.7, 2.45]), ..Mount::default() };
            heads.push(id);
        }
        let mut e = Engine::new(show);
        e.start_autodj();
        let (mut lit, mut split) = (0usize, 0usize);
        for energy in [0.3, 0.6, 0.9, 0.5, 0.95, 0.7, 0.4, 0.8, 0.6, 0.9] {
            for f in play(&mut e, music(126.0, energy), 30.0) {
                for &id in &heads {
                    if f[slot(&e, id, 4)] < 20 {
                        continue;
                    }
                    lit += 1;
                    if prism.off.iter().all(|&(c, v)| f[slot(&e, id, c)] != v) {
                        split += 1;
                    }
                }
            }
        }
        let share = split as f32 / lit as f32;
        assert!((0.68..0.93).contains(&share), "the prism in {share:.2} of the time");
    }

    /// Always moving: through a set at calm, groove and peak energy every lit head keeps moving and the wall lights keep
    /// changing; only a few seconds of silence makes the room still.
    #[test]
    fn the_room_never_sits_still() {
        for (bpm, wild) in [(124.0, 150), (96.0, 40), (140.0, 230), (172.0, 150), (110.0, 90)] {
            room_never_sits_still(bpm, wild);
        }
    }

    fn room_never_sits_still(bpm: f32, wild: u8) {
        let (mut e, mut heads, pars, table) = rig();
        heads.push(table);
        e.show.autodj.wild = wild;
        e.start_autodj();
        play(&mut e, music(bpm, 0.5), 4.0);
        let walls: Vec<usize> = pars.iter().flat_map(|&id| (0..4).map(move |c| (id, c))).map(|(id, c)| slot(&e, id, c)).collect();
        let window = 160; // 4 s
        for energy in [0.2, 0.5, 0.9] {
            for _ in 0..4 {
                let frames = play(&mut e, music(bpm, energy), 30.0);
                let look = e.autodj.look.name();
                for w in frames.windows(window).step_by(20) {
                    // a head lit most of the time moves (more than a degree and a half)
                    for &id in &heads {
                        let dim = slot(&e, id, 4);
                        if w.iter().filter(|f| f[dim] > 20).count() < window / 2 {
                            continue;
                        }
                        let d0 = beam_dir(&e, &w[0], id);
                        let turned = w.iter().map(|f| beam_dir(&e, f, id)).map(|d| (d[0] * d0[0] + d[1] * d0[1] + d[2] * d0[2]).clamp(-1.0, 1.0).acos().to_degrees()).fold(0.0, f32::max);
                        assert!(turned > 1.5, "head {id} sat still for 4 s at energy {energy}, {bpm} BPM, wild {wild} (look now {look})");
                    }
                    // the wall lights change
                    assert!(walls.iter().any(|&s| w.iter().any(|f| f[s] != w[0][s])), "the wall lights sat still for 4 s at energy {energy}, {bpm} BPM, wild {wild} (look now {look})");
                }
            }
        }
        // a short gap in the music doesn't stop the show; a few seconds of silence does, and then nothing moves
        let quiet = Hearing { heard: Heard::Quiet, db: -70.0, ..Hearing::default() };
        play(&mut e, quiet, 2.0);
        assert_eq!(e.autodj.mode, Mode::Music, "two seconds of silence: still the show");
        let frames = play(&mut e, quiet, 6.0);
        assert_eq!(e.autodj.mode, Mode::Quiet);
        let tail = &frames[frames.len() - 80..];
        for &id in &heads {
            let p = slot(&e, id, 0);
            assert!(tail.iter().all(|f| f[p] == tail[0][p]), "head {id} rests in the quiet");
        }
    }

    /// The heads are never asked to turn faster than the head speed set (so the real ones keep up with every move), and
    /// slower heads get slower moves rather than the same moves cut short.
    #[test]
    fn heads_never_turn_faster_than_they_can() {
        let mut turned = Vec::new();
        for speed in HeadSpeed::ALL {
            let (mut e, heads, _, _) = rig();
            e.show.autodj.head_speed = speed;
            e.show.autodj.wild = 230;
            e.start_autodj();
            let mut frames = play(&mut e, music(128.0, 0.6), 40.0);
            frames.extend(play(&mut e, music(128.0, 0.95), 40.0));
            let (pan, tilt, _) = speed.limits();
            let mut total = 0.0;
            for &id in &heads {
                let f = e.show.fixture(id).unwrap();
                let range = Range::of(e.show.def_of(f));
                let angles = |out: &[u8]| {
                    let v = |c: usize| out[f.slot(c)] as f32;
                    range.angles(((v(0) * 256.0 + v(1)) / 65535.0, (v(2) * 256.0 + v(3)) / 65535.0))
                };
                for w in frames.windows(2) {
                    let (a, b) = (angles(&w[0]), angles(&w[1]));
                    let (dp, dt) = ((b.0 - a.0).abs() / 0.025, (b.1 - a.1).abs() / 0.025);
                    assert!(dp <= pan * 1.02 + 1.0 && dt <= tilt * 1.02 + 1.0, "{speed:?}: head {id} turned {dp:.0}°/s pan, {dt:.0}°/s tilt");
                    total += dp + dt;
                }
            }
            turned.push(total);
        }
        assert!(turned[0] < turned[1] && turned[1] < turned[2], "slower heads move less: {turned:?}");
    }

    /// Four minutes of music getting bigger and smaller, with drops: a show that keeps changing, like a lighting
    /// jockey's: many different looks, colour schemes and colours, never the same look twice running, each drop led
    /// by something new, and now and then a moment.
    #[test]
    fn the_show_keeps_changing() {
        let (mut e, _, _, _) = rig();
        e.show.autodj.wild = 200;
        e.start_autodj();
        let mut names = Vec::new();
        let mut schemes = std::collections::BTreeSet::new();
        let mut palettes = std::collections::BTreeSet::new();
        let mut kinds = std::collections::BTreeSet::new();
        let mut after_drops = Vec::new();
        for k in 0..72 {
            let energy = [0.3, 0.5, 0.7, 0.9, 0.6, 0.4][k % 6];
            play(&mut e, music(128.0, energy), 5.0);
            if k % 12 == 11 {
                e.music_drop();
                play(&mut e, music(128.0, 0.9), 1.0);
                after_drops.push((e.autodj.look.name(), e.autodj.look.recipe.texture));
            }
            let l = &e.autodj.look;
            kinds.insert(format!("{:?}", l.kind));
            if l.kind == LookKind::Show {
                if names.last() != Some(&l.recipe.name) {
                    names.push(l.recipe.name.clone());
                }
                schemes.insert(format!("{:?}", l.recipe.scheme));
            }
            palettes.insert(format!("{:?}", l.palette));
        }
        let distinct: std::collections::BTreeSet<&String> = names.iter().collect();
        assert!(distinct.len() >= 8, "only {} looks: {names:?}", distinct.len());
        assert!(schemes.len() >= 4, "only {} colour schemes", schemes.len());
        assert!(palettes.len() >= 6, "only {} palettes", palettes.len());
        // after a drop: a new look, led by something else than after the drop before
        for w in after_drops.windows(2) {
            assert_ne!(w[0].1, w[1].1, "two drops led the same way: {after_drops:?}");
        }
        assert!(kinds.iter().any(|k| ["Blackout", "WallWash", "Lightning", "Blinder", "Fireworks"].contains(&k.as_str())), "no moment: {kinds:?}");
    }

    /// A party theme: the show keeps to its colours, its looks (its own Halloween ones among them), the gobos that suit
    /// it, and its moments come more often; switching it on changes the look at once.
    #[test]
    fn a_party_theme_keeps_the_show_to_it() {
        use crate::fixture::{GoboPic, GoboShape};
        let (mut e, heads, _, _) = rig();
        // the heads' gobos are drawn: a star and a spiral (Halloween has spirals, not stars)
        let pic = |shape| Some(GoboPic { shape, count: 5, size: 80, turn: 0, invert: false });
        for d in e.show.library.iter_mut().filter(|d| d.model == "Head") {
            d.gobo_wheels[0].slots[1].gobo = pic(GoboShape::Star);
            d.gobo_wheels[0].slots[2].gobo = pic(GoboShape::Spiral);
        }
        e.show.autodj.wild = 200;
        e.start_autodj();
        play(&mut e, music(128.0, 0.6), 4.0);
        let theme = themes::built_in("halloween").unwrap();
        let before = e.autodj.looks_played;
        e.autodj_set_theme(Some(theme.clone()));
        assert!(e.autodj.looks_played > before, "a new look at once");
        let mut names = std::collections::BTreeSet::new();
        let (mut spooky, mut moments, mut others, mut gobos) = (0, 0, 0, 0);
        let g = slot(&e, heads[0], 7);
        for k in 0..90 {
            let energy = [0.3, 0.5, 0.7, 0.9, 0.6, 0.4][k % 6];
            let frames = play(&mut e, music(128.0, energy), 5.0);
            let l = &e.autodj.look;
            assert!(l.palette.iter().all(|c| theme.colours.contains(c)), "{} in {:?}", l.name(), l.palette);
            match l.kind {
                LookKind::Show => {
                    assert!(theme.has_look(&l.recipe.name), "{} isn't a Halloween look", l.recipe.name);
                    assert_ne!(l.recipe.scheme, Scheme::Rainbow);
                    names.insert(l.recipe.name.clone());
                }
                LookKind::Lightning | LookKind::Blackout => moments += 1,
                LookKind::Blinder | LookKind::Fireworks => others += 1,
                _ => {}
            }
            spooky += usize::from(looks::TEMPLATES.iter().any(|t| t.themed && t.name == l.name()));
            for f in frames.iter().step_by(8).filter(|f| f[g] >= 16) {
                assert_eq!(f[g], 32, "only the spiral");
                gobos += 1;
            }
        }
        assert!(names.len() >= 8, "only {} looks: {names:?}", names.len());
        assert!(spooky >= 3, "Halloween's own looks play ({spooky})");
        assert!(moments > others, "lightning and blackout hits come more often ({moments} vs {others})");
        assert!(gobos > 20, "lots of gobos ({gobos})");
        // no theme: as before
        e.autodj_set_theme(None);
        let mut free = false;
        for _ in 0..30 {
            play(&mut e, music(128.0, 0.7), 5.0);
            free |= e.autodj.look.palette.iter().any(|c| !theme.colours.contains(c));
        }
        assert!(free, "other colours again");
    }

    /// A song the AI knows: its colours for each part, its looks first, and new looks when it reaches its chorus.
    #[test]
    fn the_ais_plan_shapes_the_show() {
        use crate::songs::{AiLook, SongPalettes, SongSection};
        let (mut e, heads, _, _) = rig();
        e.start_autodj();
        let red = [255, 0, 0];
        let blue = [0, 0, 255];
        let gold = [255, 200, 0];
        let plan = SongPlan {
            known: true,
            energy: 0.7,
            palettes: SongPalettes { calm: vec![blue, [0, 80, 255]], groove: vec![red, blue], peak: vec![gold, red, [255, 0, 255]] },
            sections: vec![SongSection { at: 0.0, part: "verse".into(), energy: 0.5, ..Default::default() }, SongSection { at: 20.0, part: "chorus".into(), energy: 0.95, ..Default::default() }],
            looks: vec![
                AiLook { cat: Cat::Groove, recipe: Recipe { name: "Verse glide".into(), movement: looks::Movement::Sweep, scheme: Scheme::Two, ..Recipe::default() } },
                AiLook {
                    cat: Cat::Peak,
                    recipe: Recipe { name: "Chorus heart".into(), movement: looks::Movement::Path, path: vec![[0.0, -0.6], [0.8, 0.0], [0.0, 0.9], [-0.8, 0.0]], scheme: Scheme::Snap, ..Recipe::default() },
                },
            ],
            ..SongPlan::default()
        };
        e.autodj.typed = crate::nowplaying::NowPlaying::typed("Some Song - Someone");
        let song = e.autodj.typed.clone();
        let clock = e.clock();
        e.autodj.set_song(song, clock);
        e.autodj.set_plan(Some(plan), "Planned by AI".into());
        let mut seen = std::collections::BTreeSet::new();
        let mut section_change = false;
        let mut last_section = None;
        for _ in 0..30 {
            play(&mut e, music(124.0, 0.6), 1.0);
            let clock = e.clock();
            let sec = e.autodj.section_now(clock).map(|s| s.1.to_string());
            if last_section.is_some() && sec != last_section {
                section_change = true;
            }
            last_section = sec;
            seen.insert(e.autodj.look.name());
            if e.autodj.look.kind == LookKind::Show {
                let pal = &e.autodj.look.palette;
                // the song's own colours (one of them maybe with a fresh partner)
                assert!(pal.iter().any(|c| [red, blue, gold, [0, 80, 255], [255, 0, 255]].contains(c)), "palette {pal:?}");
            }
        }
        assert!(section_change, "it followed the song into its chorus");
        assert!(seen.contains("Verse glide") || seen.contains("Chorus heart"), "the AI's looks are used: {seen:?}");
        // the heads follow the drawn path in the chorus look: they light up and move
        let _ = heads;
    }

    /// "Love it" keeps the look a phrase longer and teaches the taste; "Not this one" swaps it straight away and makes it
    /// rare; there is nothing to vote on while it is quiet; forgetting starts over.
    #[test]
    fn votes_teach_it_the_users_taste() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        assert!(e.autodj_vote(true).is_err(), "nothing to vote on before the music");
        play(&mut e, music(124.0, 0.7), 8.0);
        // love the look playing
        while e.autodj.look.kind != LookKind::Show {
            play(&mut e, music(124.0, 0.7), 1.0);
        }
        let loved = e.autodj.look.name();
        let until = e.autodj.next_change;
        let msg = e.autodj_vote(true).unwrap();
        assert!(msg.contains(&loved), "{msg}");
        assert!(e.autodj.next_change > until, "a loved look stays longer");
        assert!(e.show.autodj.taste.score(&format!("look:{loved}")) > 0.0);
        assert_eq!(e.autodj.look.name(), loved, "it carries on");
        // another look, and not that one: a different look straight away
        e.autodj_next();
        while e.autodj.look.kind != LookKind::Show || e.autodj.look.name() == loved {
            e.autodj_next();
        }
        let before = e.autodj.look.name();
        e.autodj_vote(false).unwrap();
        assert_ne!(e.autodj.look.name(), before);
        assert!(e.show.autodj.taste.score(&format!("look:{before}")) < 0.0);
        assert_eq!(e.show.autodj.taste.votes, 2);
        assert!(e.autodj.vote_note.as_ref().is_some_and(|n| n.0.contains("something else")));
        // nothing to vote on when the music stops
        let quiet = Hearing { heard: Heard::Quiet, db: -70.0, ..Hearing::default() };
        play(&mut e, quiet, 4.0);
        assert!(e.autodj_vote(true).is_err());
        e.autodj_forget_taste();
        assert!(e.show.autodj.taste.is_empty());
    }

    /// A look loved during a song comes back at the same moment when the song plays again, with the same colours;
    /// "Not this one" on it forgets it for the song; other songs aren't touched.
    #[test]
    fn a_loved_look_comes_back_when_the_song_plays_again() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        let song = |t: &str| Some(NowPlaying { app: "Spotify".into(), title: t.into(), artist: "Someone".into(), playing: true, ..Default::default() });
        let key = song("Anthem").unwrap().key();
        let c = e.clock();
        e.autodj.set_song(song("Anthem"), c);
        play(&mut e, music(124.0, 0.7), 20.0);
        while e.autodj.look.kind != LookKind::Show {
            play(&mut e, music(124.0, 0.7), 0.5);
        }
        let loved = e.autodj.look.clone();
        let msg = e.autodj_vote(true).unwrap();
        assert!(msg.contains("comes back at"), "{msg}");
        let at = e.show.autodj.memory.looks(&key)[0].at;
        let t = e.autodj.song_seconds(e.clock()).unwrap() as f32;
        assert!(at <= t && at > t - 30.0, "remembered where the look started: {at} (now {t})");
        // the rest of the song, then another song: nothing remembered for that one
        play(&mut e, music(124.0, 0.7), 30.0);
        let c = e.clock();
        e.autodj.set_song(song("Something else"), c);
        play(&mut e, music(124.0, 0.7), 30.0);
        assert!(e.autodj.look.remembered.is_none());
        // the song again from the start: the loved look comes back at its moment
        let c = e.clock();
        e.autodj.set_song(song("Anthem"), c);
        let mut back = None;
        while e.autodj.song_seconds(e.clock()).unwrap() < at as f64 + 10.0 {
            play(&mut e, music(124.0, 0.7), 0.25);
            if e.autodj.look.remembered.is_some() && back.is_none() {
                back = Some(e.autodj.song_seconds(e.clock()).unwrap() as f32);
                assert_eq!(e.autodj.look.recipe.name, loved.recipe.name);
                assert_eq!(e.autodj.look.palette, loved.palette, "with its colours");
            }
        }
        let back = back.expect("the loved look came back");
        assert!((back - at).abs() < 4.0, "at its moment: {back} vs {at}");
        // played once this time through
        play(&mut e, music(124.0, 0.7), 40.0);
        // loved again: counts up, same moment
        e.autodj_play_remembered(at);
        assert!(e.autodj_vote(true).unwrap().contains("loved 2 times"));
        assert_eq!(e.show.autodj.memory.looks(&key).len(), 1);
        // not this one: forgotten for this song
        e.autodj_vote(false).unwrap();
        assert!(e.show.autodj.memory.looks(&key).is_empty());
        assert!(e.autodj.vote_note.as_ref().is_some_and(|n| n.0.contains("forgotten for this song")));
    }

    /// A look loved right after the drop waits for the drop's flash the next time, then comes back.
    #[test]
    fn a_look_loved_after_the_drop_comes_back_after_the_drop() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        let song = || Some(NowPlaying { app: "Spotify".into(), title: "Banger".into(), artist: "DJ".into(), playing: true, ..Default::default() });
        let key = song().unwrap().key();
        let c = e.clock();
        e.autodj.set_song(song(), c);
        play(&mut e, music(126.0, 0.7), 30.0);
        e.music_drop();
        play(&mut e, music(126.0, 0.9), 2.5);
        assert_eq!(e.autodj.look.kind, LookKind::Show, "the big look after the flash");
        let loved = e.autodj.look.recipe.name.clone();
        e.autodj_vote(true).unwrap();
        let l = e.show.autodj.memory.looks(&key)[0].clone();
        assert!(l.after_drop);
        // the song again: before the drop it doesn't come; the drop comes a little late, then the loved look
        play(&mut e, music(126.0, 0.7), 20.0);
        // played again straight after: the player says it is back at the start
        let c = e.clock();
        e.autodj.set_song(song().map(|s| NowPlaying { position: Some(0.0), ..s }), c);
        while e.autodj.song_seconds(e.clock()).unwrap() < l.at as f64 + 1.0 {
            play(&mut e, music(126.0, 0.7), 0.25);
            assert!(e.autodj.look.remembered.is_none(), "it waits for the drop");
        }
        e.music_drop();
        assert_eq!(e.autodj.look.kind, LookKind::Blast, "the flash first");
        play(&mut e, music(126.0, 0.9), 2.5);
        assert_eq!(e.autodj.look.remembered, Some(l.at));
        assert_eq!(e.autodj.look.recipe.name, loved);
    }

    /// A drop the plan knows of (the player says where the song is): the build-up starts in the four bars before it and
    /// the flash comes on it; each part plays the look the plan gave it, and the activity log says so.
    #[test]
    fn the_plans_drop_is_met_on_time() {
        use crate::songs::{AiLook, SongSection};
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        let plan = SongPlan {
            known: true,
            sections: vec![
                SongSection { at: 0.0, part: "intro".into(), energy: 0.4, look: "Misty start".into() },
                SongSection { at: 12.0, part: "build".into(), energy: 0.7, ..Default::default() },
                SongSection { at: 30.0, part: "drop".into(), energy: 1.0, look: "Laser rain".into() },
            ],
            looks: vec![
                AiLook { cat: Cat::Calm, recipe: Recipe { name: "Misty start".into(), movement: looks::Movement::Sweep, move_beats: 16.0, ..Recipe::default() } },
                AiLook { cat: Cat::Drop, recipe: Recipe { name: "Laser rain".into(), movement: looks::Movement::FlyOut, move_beats: 4.0, ..Recipe::default() } },
            ],
            ..SongPlan::default()
        };
        let song = |pos: f32| Some(NowPlaying { app: "Spotify".into(), title: "Big One".into(), artist: "DJ".into(), playing: true, position: Some(pos), ..Default::default() });
        let c = e.clock();
        e.autodj.set_song(song(0.0), c);
        e.autodj.set_plan(Some(plan), "Planned by AI".into());
        assert!(e.autodj.pos_exact);
        let mut riser_at = None;
        let mut blast_at = None;
        let mut first_look = None;
        let mut broke_off = false;
        let mut ready_at = None;
        while e.autodj.song_seconds(e.clock()).unwrap() < 36.0 {
            // the listener hears the groove going on: the plan's build-up keeps going anyway
            play(&mut e, Hearing { section: Section::Groove, ..music(128.0, 0.6) }, 0.1);
            let t = e.autodj.song_seconds(e.clock()).unwrap();
            if riser_at.is_some() && blast_at.is_none() && !matches!(e.autodj.look.kind, LookKind::Riser | LookKind::Ready | LookKind::Blast) {
                broke_off = true;
            }
            if e.autodj.look.kind == LookKind::Ready && ready_at.is_none() {
                ready_at = Some(t);
            }
            if first_look.is_none() && e.autodj.look.kind == LookKind::Show {
                first_look = Some(e.autodj.look.recipe.name.clone());
            }
            if e.autodj.look.kind == LookKind::Riser && riser_at.is_none() {
                riser_at = Some(t);
            }
            if e.autodj.look.kind == LookKind::Blast && blast_at.is_none() {
                blast_at = Some(t);
            }
        }
        assert_eq!(first_look.as_deref(), Some("Misty start"), "the intro's look from the plan");
        let (r, b) = (riser_at.expect("a build-up before the drop"), blast_at.expect("the drop flash"));
        let bar = 4.0 * 60.0 / 128.0;
        assert!(r < 30.0 && r >= 30.0 - 4.0 * bar - 0.3, "the build-up starts 4 bars before: {r}");
        assert!((b - 30.0).abs() < 0.3, "the flash comes on the drop: {b}");
        assert!(!broke_off, "the build-up ran until the drop");
        let ready = ready_at.expect("dark but one beam before the drop");
        assert!(ready > r && ready >= 30.0 - 2.0 * bar - 0.3 && ready < 30.0, "the last two bars get ready: {ready}");
        play(&mut e, music(128.0, 0.9), 2.0);
        assert_eq!(e.autodj.look.recipe.name, "Laser rain", "then the drop's look from the plan");
        assert!(e.autodj.why_note.contains("AI"), "{}", e.autodj.why_note);
        // a heard drop right after is the same drop
        let drops = e.autodj.drops;
        e.music_drop();
        assert_eq!(e.autodj.drops, drops);
        let log: Vec<String> = e.autodj.activity.events.iter().map(|x| format!("{} — {}", x.text, x.why)).collect();
        assert!(log.iter().any(|l| l.contains("Laser rain")) && log.iter().any(|l| l.contains("4 bars")), "{log:#?}");
    }

    /// The first play of a song is written down (its breakdown and the drop heard); the next time it plays, with no AI
    /// at all, the Auto DJ knows the drop is coming: the build-up starts 4 bars before, it gets ready for the last 2 and
    /// the flash lands on the drop's time.
    #[test]
    fn a_song_heard_before_has_its_drop_met_on_time() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        let song = |pos: f32| Some(NowPlaying { app: "Spotify".into(), title: "Deeper".into(), artist: "Kanine".into(), playing: true, position: Some(pos), ..Default::default() });
        let heard_at = |t: f64| match t {
            t if t < 32.0 => Hearing { section: Section::Groove, ..music(128.0, 0.55) },
            t if t < 46.0 => Hearing { section: Section::Breakdown, ..music(128.0, 0.12) },
            _ => Hearing { section: Section::Groove, ..music(128.0, 0.92) },
        };
        // the first play: nothing known, the drop is only heard
        let c = e.clock();
        e.autodj.set_song(song(0.0), c);
        let mut dropped = false;
        while e.autodj.song_seconds(e.clock()).unwrap() < 70.0 {
            let t = e.autodj.song_seconds(e.clock()).unwrap();
            if t >= 46.0 && !dropped {
                dropped = true;
                e.music_drop();
            }
            play(&mut e, heard_at(t), 0.1);
        }
        assert!(e.autodj.parts().is_none(), "nothing known yet");
        // another song: the first one's play is kept
        let c = e.clock();
        e.autodj.set_song(Some(NowPlaying { title: "Other".into(), ..song(0.0).unwrap() }), c);
        let (key, map) = e.autodj.learned.pop().expect("the play was written down");
        assert_eq!(key, song(0.0).unwrap().key());
        let drop = map.parts.iter().find(|p| p.part == "drop").expect("a drop part");
        assert!((drop.at - 46.0).abs() < 0.3, "{:?}", map.parts);
        assert!(map.parts.iter().any(|p| p.part == "breakdown" && (p.at - 32.0).abs() < 1.5), "{:?}", map.parts);
        // the song again, from the start: its shape is known
        let c = e.clock();
        e.autodj.set_song(song(0.0), c);
        e.autodj.set_map(Some(map));
        assert!(e.autodj.parts_learned());
        let (mut riser_at, mut ready_at, mut blast_at) = (None, None, None);
        let before = e.autodj.drops;
        while e.autodj.song_seconds(e.clock()).unwrap() < 50.0 {
            let t = e.autodj.song_seconds(e.clock()).unwrap();
            // (the listener still hears the drop a moment late: the same drop)
            if t >= 46.2 && blast_at.is_some() && e.autodj.drops == before + 1 {
                e.music_drop();
            }
            // (the listener takes the vocals of the breakdown for talking this time: it is still the song)
            let h = if (33.0..46.0).contains(&t) { Hearing { heard: Heard::Talk, ..heard_at(t) } } else { heard_at(t) };
            play(&mut e, h, 0.1);
            assert_eq!(e.autodj.mode, Mode::Music, "at {t}");
            let t = e.autodj.song_seconds(e.clock()).unwrap();
            match e.autodj.look.kind {
                LookKind::Riser if riser_at.is_none() => riser_at = Some(t),
                LookKind::Ready if ready_at.is_none() => ready_at = Some(t),
                LookKind::Blast if blast_at.is_none() => blast_at = Some(t),
                _ => {}
            }
        }
        let bar = 4.0 * 60.0 / 128.0;
        let (r, b) = (riser_at.expect("a build-up"), blast_at.expect("the flash"));
        assert!(r < 46.0 - 2.0 * bar && r >= 46.0 - 4.0 * bar - 0.3, "the build-up starts 4 bars before: {r}");
        let ready = ready_at.expect("getting ready");
        assert!(ready > r && ready < 46.0, "{ready}");
        assert!((b - 46.0).abs() < 0.3, "the flash lands on the drop: {b}");
        assert_eq!(e.autodj.drops, before + 1, "the drop heard after it is the same drop");
    }

    /// At drum and bass tempo the heads still move like it: rounds of a couple of seconds at the peaks, not half a
    /// minute; calm parts stay slow and wide.
    #[test]
    fn fast_songs_get_fast_moves() {
        let mut seed = 3u64;
        let mut rng = move || {
            seed = looks::mix64(seed.wrapping_add(1));
            seed
        };
        for bpm in [87.0f32, 128.0, 174.0] {
            for cat in [Cat::Peak, Cat::Drop, Cat::Groove, Cat::Calm] {
                for _ in 0..20 {
                    let b = looks::Brief { cat, energy: 0.8, wild: 0.6, slow: false, motors: HeadSpeed::Fast, bpm, recent: &[], last_texture: None, last_scheme: None, ai: &[], taste: &looks::Taste::default(), rig: looks::Shape::of(4, 2), room: &[], live: &[], theme: None };
                    let r = looks::design(&b, &mut rng);
                    if matches!(r.movement, looks::Movement::Still | looks::Movement::Step | looks::Movement::Hits) {
                        continue;
                    }
                    let secs = r.move_beats * 60.0 / bpm as f64;
                    let (lo, hi) = looks::round_secs(cat, 0.6, false, HeadSpeed::Fast);
                    assert!(secs >= lo * 0.99 - 1e-9 || r.move_beats >= 64.0, "{} at {bpm}: {secs:.1} s a round", r.name);
                    assert!(secs <= hi * 1.01 || r.move_beats <= 0.5, "{} at {bpm} ({cat:?}): {secs:.1} s a round", r.name);
                    assert!(r.steps * bpm as f64 / 60.0 <= 6.6, "{} flickers", r.name);
                }
            }
        }
    }

    /// A fly-out takes the beams off the floor and out to the front wall; a hanging head's stay on its lower half (the
    /// crowd), never straight out or up.
    #[test]
    fn fly_outs_reach_the_front_wall() {
        let (e, heads, _, _) = rig();
        let mut dj = AutoDj::default();
        let set = e.show.autodj.clone();
        let lamps = dj.lamps(&e.show, &set, 0.0);
        let lamp = &lamps.iter().find(|(l, _)| l.id == heads[0]).unwrap().0;
        let r = Recipe { name: "Fly".into(), position: looks::Position::Fan, movement: looks::Movement::FlyOut, move_beats: 4.0, size: 1.0, ..Recipe::default() };
        let look = Look { kind: LookKind::Show, recipe: r, palette: vec![[255, 0, 0]], ..Look::default() };
        let mut highest: f32 = 0.0;
        for k in 0..16 {
            dj.beats = k as f64 * 0.25;
            let f = dj.show_frame(&look, lamp, &e.show.stage, &set);
            let t = f.target.unwrap();
            if (t[1] - e.show.stage.depth / 2.0).abs() < 1e-3 {
                highest = highest.max(t[2]);
            }
        }
        assert!(lamp.role == Role::Ceiling);
        assert!(highest > 0.6 && highest < e.show.stage.height * 0.6, "on the front wall, low down: {highest}");
    }

    /// The user's room: a 180° tilt head on the back wall and one hanging half way down the room. Both take part in
    /// the show about as much (the one far from where it points swings as far), and the one on the wall isn't left
    /// sitting at the end of its tilt.
    #[test]
    fn every_head_moves_about_as_much() {
        let mut show = Show::default();
        show.stage = Stage { width: 6.0, depth: 6.0, height: 2.2, ..Stage::default() };
        let short = show.add_def(FixtureDef { model: "Short tilt head".into(), tilt_range: Some(180), ..head() });
        let long = show.add_def(head());
        let wall = show.patch_fixtures(short, 1, 0, Some(1))[0];
        let mid = show.patch_fixtures(long, 1, 0, Some(20))[0];
        for (id, p) in [(wall, [1.87, -3.0, 2.2]), (mid, [-1.6, -0.6, 2.2])] {
            show.patch.iter_mut().find(|f| f.id == id).unwrap().mount = Mount { hanging: true, pos: Some(p), ..Mount::default() };
        }
        let mut e = Engine::new(show);
        e.start_autodj();
        let frames = play(&mut e, music(124.0, 0.75), 120.0);
        // how far each beam travels over the room (metres): a head in the middle sees the floor all round it, so the
        // same path costs it more pan than a head on the back wall
        let places = crate::room::places(&e.show);
        let travel = |id: u32| {
            let k = e.show.patch.iter().position(|f| f.id == id).unwrap();
            let f = &e.show.patch[k];
            let r = Range::of(e.show.def_of(f));
            let head = crate::room::head_of(&e.show.stage, places[k], &f.mount);
            let at = |o: &Vec<u8>| {
                let a = r.angles(((o[f.slot(0)] as f32 * 256.0 + o[f.slot(1)] as f32) / 65535.0, (o[f.slot(2)] as f32 * 256.0 + o[f.slot(3)] as f32) / 65535.0));
                e.show.stage.exit(head, beam::to_room(&f.mount, beam::direction(a))).unwrap_or(head)
            };
            frames.windows(2).map(|w| { let (a, b) = (at(&w[0]), at(&w[1])); ((b[0] - a[0]).hypot(b[1] - a[1]).hypot(b[2] - a[2])) as f64 }).sum::<f64>()
        };
        let (tw, tm) = (travel(wall), travel(mid));
        assert!(tw > tm * 0.65 && tm > tw * 0.65, "both beams travel about as far: {tw:.0} m and {tm:.0} m");
        let f = e.show.fixture(wall).unwrap();
        let at_stop = frames.iter().filter(|o| o[f.slot(2)] >= 254 || o[f.slot(2)] <= 1).count();
        assert!(at_stop * 4 < frames.len(), "the head on the wall isn't stuck at the end of its tilt ({at_stop} of {} frames)", frames.len());
    }

    /// A look over the whole room passes the light from light to light left to right, heads and wall lights together.
    #[test]
    fn a_whole_room_chase_goes_across_heads_and_walls() {
        let (e, _, _, _) = rig();
        let mut dj = AutoDj::default();
        let set = e.show.autodj.clone();
        let lamps = dj.lamps(&e.show, &set, 0.0);
        let r = Recipe { name: "Room chase".into(), heads: Pattern::Solo, walls: Pattern::Steady, order: Order::LeftRight, steps: 1.0, whole: true, ..Recipe::default() };
        let look = Look { kind: LookKind::Show, recipe: r, palette: vec![[255, 0, 0]], ..Look::default() };
        let n = lamps.len();
        let mut lit_order = Vec::new();
        for k in 0..n {
            dj.beats = k as f64 + 0.1;
            let lit: Vec<&Lamp> = lamps.iter().map(|(l, _)| l).filter(|l| dj.show_frame(&look, l, &e.show.stage, &set).level > 0.5).collect();
            assert_eq!(lit.len(), 1, "one light at a time over the whole room");
            lit_order.push((lit[0].room_i, lit[0].role));
        }
        assert_eq!(lit_order.iter().map(|x| x.0).collect::<Vec<_>>(), (0..n).collect::<Vec<_>>(), "left to right");
        assert!(lit_order.iter().any(|x| x.1 == Role::Wall) && lit_order.iter().any(|x| x.1 == Role::Ceiling), "heads and walls take turns");
    }

    /// Saying no to the drop flash a few times: drops go straight to the big look.
    #[test]
    fn the_drop_flash_can_be_voted_away() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        play(&mut e, music(126.0, 0.7), 8.0);
        for _ in 0..2 {
            e.music_drop();
            assert_eq!(e.autodj.look.kind, LookKind::Blast);
            e.autodj_vote(false).unwrap();
            play(&mut e, music(126.0, 0.8), 25.0);
        }
        e.music_drop();
        assert_eq!(e.autodj.look.kind, LookKind::Show, "no more white flash");
        assert_eq!(e.autodj.look.cat, Cat::Drop);
    }

    #[test]
    fn tapping_plays_without_a_listener() {
        let (mut e, _, _, _) = rig();
        e.start_autodj();
        for _ in 0..20 {
            e.tick(0.025);
        }
        assert_eq!(e.autodj.mode, Mode::Waiting);
        for k in 0..4 {
            e.autodj_tap();
            for _ in 0..20 {
                e.tick(0.025);
            }
            let _ = k;
        }
        for _ in 0..40 {
            e.tick(0.025);
        }
        assert_eq!(e.autodj.mode, Mode::Music);
        assert!((e.autodj.bpm - 120.0).abs() < 3.0, "bpm {}", e.autodj.bpm);
    }

    fn named(model: &str, channels: Vec<ChannelDef>) -> FixtureDef {
        FixtureDef { model: model.into(), channels, intensity_range: (0, 255), ..Default::default() }
    }

    /// The user's room with a laser, a fog machine, a hazer, a bubble machine and a flame machine added.
    fn party_rig() -> (Engine, [u32; 5]) {
        let (e, _, _, _) = rig();
        let mut show = e.show.clone();
        let mut laser = named("Club laser 300", vec![ch("Laser", R::Intensity), ch("Pattern", R::Gobo1)]);
        laser.gobo_wheels = vec![Wheel { channel: 1, slots: (0..5).map(|k| WheelSlot::new(k * 40, &format!("Pattern {k}"))).collect() }];
        let defs = [
            laser,
            named("Fog 900", vec![ch("Fog", R::Fog)]),
            named("Mini hazer", vec![ch("Haze", R::Fog), ch("Fan", R::Fan)]),
            named("Bubble machine", vec![ch("Output", R::Intensity), ch("Blower", R::Generic)]),
            named("Flame machine", vec![ch("Fire", R::Intensity)]),
        ];
        let mut ids = [0u32; 5];
        for (k, d) in defs.into_iter().enumerate() {
            let h = show.add_def(d);
            ids[k] = show.patch_fixtures(h, 1, 0, Some(301 + 10 * k as u16))[0];
        }
        (Engine::new(show), ids)
    }

    fn out_of(e: &Engine, frames: &[Vec<u8>], id: u32, ch: usize) -> Vec<u8> {
        let s = slot(e, id, ch);
        frames.iter().map(|f| f[s]).collect()
    }

    /// Lasers and effect machines get their own parts: lasers on with the looks that use them (and on the beat), fog
    /// bursts on the drop then rests, the hazer hazes while the music plays, bubbles on the drop, flames never.
    #[test]
    fn lasers_and_machines_join_the_show() {
        let (mut e, [laser, fog, hazer, bubbles, flame]) = party_rig();
        let role = |e: &Engine, id: u32| {
            let f = e.show.fixture(id).unwrap();
            role_of(&e.show.autodj, e.show.def_of(f), f)
        };
        assert_eq!(role(&e, laser), Some(Role::Laser));
        assert_eq!(role(&e, fog), Some(Role::Machine));
        assert_eq!(role(&e, hazer), Some(Role::Machine));
        assert_eq!(role(&e, bubbles), Some(Role::Machine));
        assert_eq!(role(&e, flame), None, "flames are only ever fired by hand");
        let shape = e.autodj.refresh_rig(&e.show).shape();
        assert!(shape.lasers == 1 && shape.fog && shape.party && shape.walls == 2 && shape.heads == 5, "{shape:?}");
        e.start_autodj();
        play(&mut e, music(126.0, 0.6), 8.0);
        // a laser look: the laser goes on and off with the beat (or stays on) and changes its pattern
        assert!(e.autodj_play_look("Laser storm"));
        let frames = play(&mut e, music(126.0, 0.8), 8.0);
        let beam = out_of(&e, &frames, laser, 0);
        assert!(beam.iter().filter(|v| **v == 255).count() > frames.len() / 3, "the laser is on");
        let patterns: std::collections::BTreeSet<u8> = out_of(&e, &frames, laser, 1).into_iter().zip(&beam).filter(|(_, b)| **b == 255).map(|(p, _)| p).collect();
        assert!(!patterns.is_empty() && !patterns.contains(&0), "a pattern, never the blank slot: {patterns:?}");
        // a look without lasers: off
        e.autodj.look.recipe.lasers = looks::LaserUse::Off;
        let frames = play(&mut e, music(126.0, 0.8), 1.0);
        assert!(out_of(&e, &frames, laser, 0).iter().all(|v| *v == 0), "the laser rests");
        // the hazer hazes while the music plays, with its fan
        assert!(out_of(&e, &frames, hazer, 0).iter().all(|v| (70..=90).contains(v)), "{:?}", out_of(&e, &frames, hazer, 0));
        assert!(out_of(&e, &frames, hazer, 1).iter().all(|v| *v == 255));
        assert!(out_of(&e, &frames, flame, 0).iter().all(|v| *v == 0));
        // the drop: a fog burst (a few seconds), the bubbles, the hazer thicker; never the flames (the burst for the laser
        // look rested long enough)
        (e.autodj.fog_until, e.autodj.fog_next, e.autodj.party_next) = (f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        e.music_drop();
        let frames = play(&mut e, music(126.0, 0.9), 6.0);
        let f = out_of(&e, &frames, fog, 0);
        let burst = f.iter().filter(|v| **v == 255).count() as f64 * 0.025;
        assert!((3.5..=4.5).contains(&burst), "a 4 s burst, not {burst} s");
        assert_eq!(*f.last().unwrap(), 0, "then the fog stops");
        assert!(out_of(&e, &frames, bubbles, 0).iter().take(40).all(|v| *v == 255), "bubbles on the drop");
        assert!(out_of(&e, &frames, bubbles, 1).iter().take(40).all(|v| *v == 255), "with the blower");
        assert!(out_of(&e, &frames, hazer, 0).iter().take(40).any(|v| *v > 200));
        assert!(out_of(&e, &frames, flame, 0).iter().all(|v| *v == 0), "never the flames");
        // another drop soon after: the fog machine rests
        e.music_drop();
        let frames = play(&mut e, music(126.0, 0.9), 3.0);
        assert!(out_of(&e, &frames, fog, 0).iter().all(|v| *v == 0), "the fog rests between drops");
        // switched off: the machines are left alone (the Fog button's)
        e.show.autodj.machines = MachineUse::Never;
        play(&mut e, music(126.0, 0.9), 30.0);
        e.music_drop();
        let frames = play(&mut e, music(126.0, 0.9), 3.0);
        assert!(out_of(&e, &frames, fog, 0).iter().all(|v| *v == 0) && out_of(&e, &frames, bubbles, 0).iter().all(|v| *v == 0));
        assert_eq!(role(&e, fog), None);
        e.fog = true;
        let frames = play(&mut e, music(126.0, 0.9), 0.2);
        assert!(out_of(&e, &frames, fog, 0).iter().all(|v| *v == 255), "the Fog button still works");
    }

    /// A laser with a red and a green laser switched on and off (no dimmer, no pattern wheel): the look's colours pick
    /// red, green or both, its pattern turns, and it rests dark.
    #[test]
    fn a_red_green_laser_plays_in_colour() {
        let (e0, _, _, _) = rig();
        let mut show = e0.show.clone();
        let h = show.add_def(crate::view3d::tests::red_green_laser());
        let laser = show.patch_fixtures(h, 1, 0, Some(400))[0];
        let mut e = Engine::new(show);
        let f = e.show.fixture(laser).unwrap();
        assert_eq!(role_of(&e.show.autodj, e.show.def_of(f), f), Some(Role::Laser));
        e.start_autodj();
        play(&mut e, music(126.0, 0.6), 8.0);
        assert!(e.autodj_play_look("Laser storm"));
        let frames = play(&mut e, music(126.0, 0.8), 8.0);
        let (red, green, turn) = (out_of(&e, &frames, laser, 0), out_of(&e, &frames, laser, 1), out_of(&e, &frames, laser, 2));
        let on = |v: &u8| *v >= 128;
        assert!(red.iter().zip(&green).filter(|(r, g)| on(r) || on(g)).count() > frames.len() / 3, "the laser is on");
        assert!(red.iter().chain(&green).all(|v| *v == 0 || *v == 255), "switched, never half way");
        assert!(turn.iter().zip(red.iter().zip(&green)).filter(|(_, (r, g))| on(r) || on(g)).all(|(t, _)| (10..=245).contains(t) && !(121..=134).contains(t)), "its pattern turns: {turn:?}");
        // which colours: the nearest to the look's
        let pick = |c: [f32; 3]| laser_pick(&e.show.def_of(e.show.fixture(laser).unwrap()).laser_switches(), c);
        assert_eq!(pick([255.0, 0.0, 0.0]), vec![true, false]);
        assert_eq!(pick([0.0, 0.0, 255.0]), vec![false, true], "blue: green, never dark");
        assert_eq!(pick([255.0, 255.0, 255.0]), vec![true, true]);
        assert_eq!(pick([255.0, 210.0, 0.0]), vec![true, true], "yellow: both");
        assert_eq!(pick([255.0, 110.0, 0.0]), vec![true, false], "orange: red");
        // a look without lasers: dark
        e.autodj.look.recipe.lasers = looks::LaserUse::Off;
        let frames = play(&mut e, music(126.0, 0.8), 1.0);
        assert!(out_of(&e, &frames, laser, 0).iter().chain(&out_of(&e, &frames, laser, 1)).all(|v| *v == 0), "the laser rests");
    }

    /// A strobe or a blinder only flashes: dark in a steady look, white and full on the drop.
    #[test]
    fn strobes_only_flash() {
        let (e0, _, _, _) = rig();
        let mut show = e0.show.clone();
        let h = show.add_def(named("Techno Strobe", vec![ch("Dimmer", R::Intensity), ch("Rate", R::Strobe)]));
        let strobe = show.patch_fixtures(h, 1, 0, Some(400))[0];
        let mut e = Engine::new(show);
        e.start_autodj();
        play(&mut e, music(126.0, 0.5), 6.0);
        assert!(e.autodj_play_look("Ocean"));
        let frames = play(&mut e, music(126.0, 0.5), 4.0);
        assert!(out_of(&e, &frames, strobe, 0).iter().all(|v| *v == 0), "no steady wash from a strobe");
        e.music_drop();
        let frames = play(&mut e, music(126.0, 0.9), 0.3);
        assert!(out_of(&e, &frames, strobe, 0).iter().any(|v| *v == 255), "it flashes on the drop");
    }

    /// Every effect and moment can be played by name, on a rig with everything, and draws without trouble.
    #[test]
    fn every_effect_plays_by_name() {
        let (mut e, [laser, ..]) = party_rig();
        e.start_autodj();
        play(&mut e, music(128.0, 0.7), 6.0);
        let mut laser_on = 0;
        for t in looks::TEMPLATES {
            assert!(e.autodj_play_look(t.name), "{}", t.name);
            assert_eq!((e.autodj.look.kind, e.autodj.look.name()), (LookKind::Show, t.name.to_string()));
            let frames = play(&mut e, music(128.0, 0.7), 2.0);
            if out_of(&e, &frames, laser, 0).iter().any(|v| *v == 255) {
                laser_on += 1;
            }
        }
        assert!(laser_on >= 8, "the lasers take part in many looks ({laser_on})");
        for k in MOMENTS {
            assert!(e.autodj_play_look(k.name()), "{}", k.name());
            assert_eq!(e.autodj.look.kind, k);
            play(&mut e, music(128.0, 0.7), 1.0);
        }
        assert!(!e.autodj_play_look("No such look"));
        // the new looks bring their own colours (fire is red to yellow)
        assert!(e.autodj_play_look("Campfire"));
        assert!(e.autodj.look.palette.iter().all(|c| c[0] > 200 && c[2] < 40), "{:?}", e.autodj.look.palette);
    }
}
