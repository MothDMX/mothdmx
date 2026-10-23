//! The Auto DJ's looks, built from parts the way a lighting jockey builds them on a console: where the moving heads
//! point (a `Position`), how they move round it (a `Movement`: all together, in a wave along the heads, or mirrored),
//! how bright each light is from beat to beat (a `Pattern` over the heads and one over the wall lights, going through
//! them in an `Order`), and how the colours spread over the lights (a `Scheme`: all one colour, two, three, heads
//! against walls, colours chasing along, all snapping together, a rainbow).
//!
//! `TEMPLATES` say which parts go well together and where they fit (calm parts, the groove, the peaks, the drop, a
//! breakdown); `design` picks one, avoiding the looks just played and taking turns between looks led by movement, by
//! flashes and by colour, and fills in its choices, so no two looks are quite the same. The AI designs looks for a song
//! in the same words (`songs::AiLook`), and those are picked first for that song.
//!
//! "Love it" and "Not this one" teach it the user's taste (`Taste`): a score per part of the look that played (the look,
//! how the heads moved, where they pointed, the brightness patterns, the colour scheme, what led it, its colours'
//! hues, moments), which makes every choice of `design` more or less likely from then on.

pub use super::rig::Shape;
use super::HeadSpeed;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// Where the moving heads point (the middle of their movement).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    /// Spread across the floor (the ceiling for heads on tables).
    #[default]
    Fan,
    /// All on one spot in the middle.
    Centre,
    /// Each to the other side: the beams cross.
    Cross,
    /// Far apart, towards the corners.
    Wide,
    /// Close to the lights.
    Near,
    /// The far end of the room.
    Far,
    /// Onto the front wall.
    Wall,
    /// High: up the front wall, or the ceiling for heads on tables.
    Up,
    /// Each to its own random spot.
    Scatter,
    /// Every other head on the floor, the others on the front wall (the ceiling for heads on tables): two levels.
    Split,
    /// Spread from wall to wall by where they hang: the leftmost up the left wall, the rightmost up the right wall,
    /// the ones between over the floor and up the front wall, so the beams fill the room.
    Around,
}

/// How the heads move round where they point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Movement {
    #[default]
    Still,
    Circle,
    Eight,
    /// Side to side.
    Sweep,
    /// Near and far (up and down).
    Nod,
    /// Near and far, each head a little after the one before.
    Wave,
    /// Big, fast, random-looking sweeps.
    Ballyhoo,
    /// A pendulum.
    Swing,
    /// Fanning in and out.
    Breathe,
    /// Jumping to new spots.
    Step,
    /// Following a path drawn for the song (`Recipe::path`).
    Path,
    /// Beams lift off the floor, fly across the room and up the front wall, and back (with a wave: one after the other).
    FlyOut,
    /// Snapping between big positions on the beat (fanned, crossed, together, wide), holding in between.
    Hits,
    /// A scanner's zigzag: fast across, a step deeper, back across.
    Zigzag,
    /// Round the room: up the left wall, across the front wall, down the right wall and back over the floor (with a
    /// wave: the heads follow each other round).
    Around,
    /// Circles opening out and closing in again, the heads drawn together as they close (a vortex).
    Spiral,
    /// A flower: four petals out from where each head points and back through the middle.
    Flower,
    /// A ball bouncing: the beams hop away from the lights and land back, drifting across.
    Bounce,
    /// A knot (a 3:2 Lissajous figure): loops crossing over each other.
    Knot,
    /// A pendulum wave: each head swings a little faster than the one before, so they fall into snakes and waves and
    /// come back together.
    Pendulum,
    /// Rain: the beams lift quickly to the far end (up the front wall) and fall slowly back towards the lights.
    Fall,
    /// Wandering slowly, each head its own way (searching, fireflies).
    Wander,
    /// A dive: the beams climb slowly towards the far end over the round, then drop fast onto the crowd at its end.
    Dive,
    /// A twister: sweeping back and forth along a line that turns slowly round where they point.
    Twist,
    /// Bumping on the beat: the beams kick away from the lights on every beat and fall back, sweeping slowly across.
    Bump,
    /// A spider's web (a sunburst): out along a spoke, across to the next one and back in, round the six spokes of a
    /// web that turns slowly.
    Spokes,
    /// A five-pointed star drawn in straight lines.
    Star,
    /// A heart drawn on the floor.
    Heart,
    /// A snowflake: six thin arms with little branches, turning slowly.
    Snowflake,
    /// A falling leaf: lifted to the far end, then drifting back down, swaying from side to side.
    Leaf,
    /// Gusts of wind: every beam blown to one side quickly, settling back slowly, the next gust from the other side.
    Gust,
    /// Fluttering wings (butterflies, bats): each head its own loop with a quick flutter on it.
    Flutter,
    /// A beach ball: the beams all on one ball, bouncing across the room and back.
    Volley,
    /// A firework rocket: the beams together near the lights shoot up to the far end, burst apart and fall slowly, then
    /// gather again.
    Rocket,
    /// Planets round the sun: every head on its own orbit round one middle, the inner ones faster.
    Orbit,
    /// A Catherine wheel: the beams spaced round one circle that spins.
    Pinwheel,
    /// Bunny hops: hopping from spot to spot across the floor and back, a little jump each time.
    Hop,
    /// A hula: a big sway with the hips' little circles along it.
    Hula,
    /// The disco point: up to one corner, down to the other, on the beat.
    Strut,
    /// Bubbles rising (champagne, balloons, heat): drifting slowly away from the lights with a wobble, then back.
    Rise,
    /// Warp speed: streaking out from the middle, faster and faster, each time in another direction.
    Warp,
    /// Cupid's arrows: from the sides into the middle, quivering where they land, then drawn back.
    Arrow,
}

/// How the heads take turns in a movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spread {
    #[default]
    Together,
    /// Each a little after the one before.
    Wave,
    /// Every other head the other way round.
    Mirror,
}

/// How bright the lights of a group are from beat to beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    #[default]
    Steady,
    /// Up on the beat, easing off.
    Pulse,
    /// A sharp flash on the beat.
    Flash,
    /// One light after the other.
    Chase,
    /// A smooth wave rolling along the lights.
    Wave,
    /// Odd and even lights taking turns.
    Alternate,
    /// Random lights flashing.
    Sparkle,
    /// Fast on and off.
    Blink,
    /// One at a time, the rest dark.
    Solo,
    /// The lights come on one after another until all are on, then all go dark together.
    Stack,
    /// A chase with a fading tail.
    Comet,
    /// Two beats close together, like a heart.
    Heartbeat,
    /// A flash between the beats (house music's off-beat).
    Offbeat,
    /// A rhythmic trance gate: on and off in a pattern of half beats.
    Gate,
    /// Rising into each beat and cut on it.
    Swell,
    /// Three quick flashes at the start of each step, then dark.
    Burst,
    /// Stars: each light glowing up and down at its own slow pace.
    Twinkle,
    /// The left half and the right half taking turns.
    Halves,
    /// A shockwave: each step a flash runs from the middle out to the ends (in the order: across, or the ends in).
    Ripple,
    /// A drum roll: over four steps the flashes come twice, then four times as fast, the last one held bright.
    Roll,
    /// The one of the bar: a big hit on its first beat, smaller ones on the others.
    Accent,
    /// A failing bulb: on, with sudden dropouts now and then and a stutter every few beats (a haunted house).
    Flicker,
    /// Candlelight: a soft, warm flicker, each light on its own.
    Candle,
    /// A countdown: all on, one light going dark each step, then all flash together.
    Countdown,
    /// Fireworks: each light now and then launches (a dim glow rising) and bursts, crackling as it fades.
    Firework,
    /// Embers: a low glow, now and then a light flaring up and dying away slowly.
    Embers,
    /// Balloons: each light swelling up at its own pace, then popping.
    Balloon,
    /// Morse code: dots and dashes, each light sending its own.
    Morse,
    /// Blossom: the lights opening one after another, softly, until all are out, then closing together.
    Bloom,
    /// Hopping: a chase that jumps over every other light, landing with a flash.
    Hop,
}

/// The order a pattern goes through the lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    #[default]
    LeftRight,
    RightLeft,
    Bounce,
    OutIn,
    InOut,
    Random,
}

/// How the colours spread over the lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scheme {
    /// Every light the same colour.
    #[default]
    One,
    /// Two colours side by side (swapping every couple of bars).
    Two,
    /// Three colours side by side.
    Three,
    /// The heads one colour, the wall lights another.
    Split,
    /// The colours moving along the lights.
    Chase,
    /// All the same colour, all changing together.
    Snap,
    Rainbow,
    /// The colours blended from one to the next across the lights (the lights between get the colours between),
    /// drifting slowly along.
    Blend,
    /// Flickering flames: each light flickering between the palette's colours.
    Fire,
    /// The heads one colour and the walls another, swapping on every colour change.
    Flip,
    /// The left half one colour, the right half another, swapping every two bars.
    Sides,
    /// White beams from the heads over the palette's colour on the walls.
    Mono,
    /// Ultraviolet: UV LEDs full, the rest deep violet (white things and foam glow).
    Blacklight,
    /// Glitter: the heads one colour, the walls the next, with white glints on random lights.
    Glitter,
    /// Confetti: every light its own colour of the palette at random, shuffled at each colour change.
    Confetti,
}

impl Scheme {
    pub fn name(self) -> &'static str {
        match self {
            Scheme::One => "one colour",
            Scheme::Two => "two colours",
            Scheme::Three => "three colours",
            Scheme::Split => "heads and walls",
            Scheme::Chase => "colour chase",
            Scheme::Snap => "colour snaps",
            Scheme::Rainbow => "rainbow",
            Scheme::Blend => "colour blend",
            Scheme::Fire => "flames",
            Scheme::Flip => "colour flips",
            Scheme::Sides => "left and right",
            Scheme::Mono => "white and colour",
            Scheme::Blacklight => "blacklight",
            Scheme::Glitter => "glitter",
            Scheme::Confetti => "confetti",
        }
    }
}

/// What the prism does in a look (heads that have one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrismUse {
    #[default]
    Off,
    /// In: every beam split into several.
    On,
    /// In and turning.
    Spin,
    /// In and out every bar.
    Hits,
}

/// How wide the beams are (heads with zoom, frost or an iris).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeamSize {
    /// As the light rests.
    #[default]
    Normal,
    /// Narrow, sharp beams (zoomed in, the iris closed down).
    Tight,
    /// Wide, soft light (zoomed out, frost in).
    Wide,
}

/// What the lasers do in a look (lights the Auto DJ plays as lasers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaserUse {
    #[default]
    Off,
    /// On the whole look, changing pattern every few bars.
    On,
    /// On for each beat, off between (in time with the music).
    Pulse,
    /// One laser after the other, a bar each (every other bar with one laser).
    Turns,
}

/// Where a look fits in a song.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cat {
    Calm,
    #[default]
    Groove,
    Peak,
    Build,
    Drop,
    Breakdown,
}

/// What leads a look: movement, flashes or colour (looks take turns, so the show keeps changing character).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Texture {
    #[default]
    Move,
    Flash,
    Colour,
}

/// One look, every choice made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub name: String,
    pub position: Position,
    pub movement: Movement,
    pub spread: Spread,
    /// Beats one round of the movement takes.
    pub move_beats: f64,
    /// How far heads move round where they point, 0-1.
    pub size: f32,
    pub heads: Pattern,
    pub walls: Pattern,
    pub order: Order,
    /// Steps of the brightness patterns a beat (0.5: every other beat, 2: twice a beat).
    pub steps: f64,
    pub scheme: Scheme,
    /// Beats between colour changes when colours snap or chase.
    pub colour_beats: f64,
    /// Gobos in the heads' beams.
    pub gobo: bool,
    /// Beats between gobo changes (0: the same gobo the whole look).
    pub gobo_beats: f64,
    /// The gobos shake (wheels that can).
    pub gobo_shake: bool,
    /// The gobos turn (a gobo rotation channel).
    pub gobo_spin: bool,
    pub prism: PrismUse,
    pub beam: BeamSize,
    /// The look's own colours (the AI chooses them for its looks); empty: the show picks them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<[u8; 3]>,
    /// A white flash on the wall lights at the start of each bar.
    pub white_hits: bool,
    pub texture: Texture,
    /// The path for `Movement::Path` (-1..1 across and deep), closed.
    pub path: Vec<[f32; 2]>,
    /// The movement lands on the beat: each beat the heads move on quickly and hold, instead of gliding.
    pub punch: bool,
    /// The heads' brightness pattern (and the colour chase) goes over every light in the room together, heads and wall
    /// lights, left to right as they are in the room, instead of the heads and the walls each on their own.
    pub whole: bool,
    /// What the lasers do.
    pub lasers: LaserUse,
    /// A burst from the fog machines as the look starts (beams need something in the air), when the settings allow.
    pub fog: bool,
    /// The party machines (foam, snow, bubbles) run in this look, when the settings allow.
    pub foam: bool,
}

impl Default for Recipe {
    fn default() -> Self {
        Recipe {
            name: "Look".into(),
            position: Position::Fan,
            movement: Movement::Still,
            spread: Spread::Together,
            move_beats: 8.0,
            size: 0.5,
            heads: Pattern::Steady,
            walls: Pattern::Steady,
            order: Order::LeftRight,
            steps: 1.0,
            scheme: Scheme::One,
            colour_beats: 4.0,
            gobo: false,
            gobo_beats: 0.0,
            gobo_shake: false,
            gobo_spin: false,
            prism: PrismUse::Off,
            beam: BeamSize::Normal,
            palette: Vec::new(),
            white_hits: false,
            texture: Texture::Move,
            path: Vec::new(),
            punch: false,
            whole: false,
            lasers: LaserUse::Off,
            fog: false,
            foam: false,
        }
    }
}

// ----------------------------------------------------------------- the user's taste

/// The name of a part as it is written in a taste key ("left_right").
pub fn key_name<T: Serialize>(t: &T) -> String {
    serde_json::to_value(t).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// Which of twelve hues a colour is ("hue:0" red, "hue:4" green, "hue:8" blue ...), or "hue:white" for whites.
pub fn hue_key(c: [u8; 3]) -> String {
    let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    if mx < 0.05 || (mx - mn) / mx < 0.25 {
        return "hue:white".into();
    }
    let d = mx - mn;
    let h = if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    format!("hue:{}", ((h + 15.0) / 30.0).floor() as u32 % 12)
}

/// What the user loves and doesn't, learned from "Love it" and "Not this one": a score per part of the looks (above 0
/// loved, below 0 not; -5..5). Saved in the location, so each room gets its own style.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Taste {
    pub scores: BTreeMap<String, f32>,
    /// Votes so far.
    pub votes: u32,
}

impl Taste {
    pub fn score(&self, key: &str) -> f32 {
        self.scores.get(key).copied().unwrap_or(0.0)
    }

    /// How much more (above 1) or less (below 1) likely something with this part is.
    pub fn weight(&self, key: &str) -> f64 {
        (0.5 * self.score(key) as f64).exp().clamp(0.05, 8.0)
    }

    /// How likely a look made of `keys` is (the same weighting a vote gives them).
    pub fn weight_of(&self, keys: &[(String, f32)]) -> f64 {
        let s: f64 = keys.iter().map(|(k, w)| (*w * self.score(k)) as f64).sum();
        (0.5 * s).exp().clamp(0.05, 8.0)
    }

    /// A vote for (`love`) or against the parts `keys`, each counting as much as its weight.
    pub fn vote(&mut self, keys: &[(String, f32)], love: bool) {
        let sign = if love { 1.0 } else { -1.0 };
        for (k, w) in keys {
            let s = self.scores.entry(k.clone()).or_insert(0.0);
            *s = (*s + sign * w).clamp(-5.0, 5.0);
        }
        self.scores.retain(|_, v| v.abs() > 0.01);
        self.votes += 1;
    }

    pub fn is_empty(&self) -> bool {
        self.scores.is_empty()
    }

    /// What it has learned in words: the parts loved most and the ones liked least.
    pub fn summary(&self) -> (Vec<String>, Vec<String>) {
        let mut sorted: Vec<(&String, f32)> = self.scores.iter().map(|(k, v)| (k, *v)).collect();
        sorted.sort_by(|a, b| b.1.total_cmp(&a.1));
        let words = |list: Vec<&String>, max: usize| {
            let mut out: Vec<String> = Vec::new();
            for k in list {
                let w = friendly(k);
                if !w.is_empty() && !out.contains(&w) {
                    out.push(w);
                }
                if out.len() == max {
                    break;
                }
            }
            out
        };
        let loved = words(sorted.iter().filter(|x| x.1 >= 1.0).map(|x| x.0).collect(), 4);
        let not = words(sorted.iter().rev().filter(|x| x.1 <= -1.0).map(|x| x.0).collect(), 3);
        (loved, not)
    }
}

/// A taste key in words ("look:Crossfire" → "Crossfire", "move:circle" → "circles").
pub fn friendly(key: &str) -> String {
    let (kind, v) = key.split_once(':').unwrap_or((key, ""));
    let s = match (kind, v) {
        ("look", name) => return name.to_string(),
        ("move", "still") => "still beams",
        ("move", "circle") => "circles",
        ("move", "eight") => "figure eights",
        ("move", "sweep") => "sweeps",
        ("move", "nod") | ("move", "wave") => "waves",
        ("move", "ballyhoo") => "big sweeps",
        ("move", "swing") => "swinging beams",
        ("move", "breathe") => "fanning beams",
        ("move", "step") => "jumping beams",
        ("move", "path") => "drawn paths",
        ("move", "fly_out") => "fly-outs",
        ("move", "hits") => "position hits",
        ("move", "zigzag") => "scanner zigzags",
        ("move", "around") => "beams going round the room",
        ("move", "spiral") => "spirals",
        ("move", "flower") => "flowers",
        ("move", "bounce") => "bouncing beams",
        ("move", "knot") => "knots",
        ("move", "pendulum") => "pendulum waves",
        ("move", "fall") => "falling beams",
        ("move", "wander") => "wandering beams",
        ("move", "dive") => "diving beams",
        ("move", "twist") => "twisters",
        ("move", "bump") => "beams bumping on the beat",
        ("move", "spokes") => "spider's webs",
        ("move", "star") => "stars",
        ("move", "heart") => "hearts",
        ("move", "snowflake") => "snowflakes",
        ("move", "leaf") => "falling leaves",
        ("move", "gust") => "gusts of wind",
        ("move", "flutter") => "fluttering beams",
        ("move", "volley") => "a ball bouncing round",
        ("move", "rocket") => "rockets",
        ("move", "orbit") => "orbits",
        ("move", "pinwheel") => "Catherine wheels",
        ("move", "hop") => "hopping beams",
        ("move", "hula") => "hula sways",
        ("move", "strut") => "disco points",
        ("move", "rise") => "rising bubbles",
        ("move", "warp") => "warp speed",
        ("move", "arrow") => "arrows",
        ("pos", "split") => "beams on two levels",
        ("pos", "around") => "beams from wall to wall",
        ("pos", "centre") => "beams together",
        ("pos", "cross") => "crossing beams",
        ("pos", "wide") => "wide beams",
        ("pos", "wall") | ("pos", "up") => "beams up the wall",
        ("pos", "scatter") => "scattered beams",
        ("heads", "flash") | ("walls", "flash") => "flashes",
        ("heads", "chase") | ("walls", "chase") => "chases",
        ("heads", "sparkle") | ("walls", "sparkle") => "sparkles",
        ("heads", "pulse") | ("walls", "pulse") => "pulses",
        ("heads", "wave") | ("walls", "wave") => "waves of light",
        ("heads", "alternate") | ("walls", "alternate") => "odd and even",
        ("heads", "blink") | ("walls", "blink") => "blinking",
        ("heads", "solo") | ("walls", "solo") => "spotlights",
        ("heads", "stack") | ("walls", "stack") => "lights stacking up",
        ("heads", "comet") | ("walls", "comet") => "comets",
        ("heads", "heartbeat") | ("walls", "heartbeat") => "heartbeats",
        ("heads", "offbeat") | ("walls", "offbeat") => "off-beat flashes",
        ("heads", "gate") | ("walls", "gate") => "trance gates",
        ("heads", "swell") | ("walls", "swell") => "swells into the beat",
        ("heads", "burst") | ("walls", "burst") => "strobe bursts",
        ("heads", "twinkle") | ("walls", "twinkle") => "twinkling",
        ("heads", "halves") | ("walls", "halves") => "left and right taking turns",
        ("heads", "ripple") | ("walls", "ripple") => "shockwaves",
        ("heads", "roll") | ("walls", "roll") => "drum rolls",
        ("heads", "accent") | ("walls", "accent") => "hits on the one",
        ("heads", "flicker") | ("walls", "flicker") => "flickering lights",
        ("heads", "candle") | ("walls", "candle") => "candlelight",
        ("heads", "countdown") | ("walls", "countdown") => "countdowns",
        ("heads", "firework") | ("walls", "firework") => "fireworks",
        ("heads", "embers") | ("walls", "embers") => "glowing embers",
        ("heads", "balloon") | ("walls", "balloon") => "balloons popping",
        ("heads", "morse") | ("walls", "morse") => "Morse code",
        ("heads", "bloom") | ("walls", "bloom") => "lights blossoming",
        ("heads", "hop") | ("walls", "hop") => "hopping chases",
        ("scheme", "one") => "one colour",
        ("scheme", "two") => "two colours",
        ("scheme", "three") => "three colours",
        ("scheme", "split") => "heads and walls in different colours",
        ("scheme", "chase") => "colour chases",
        ("scheme", "snap") => "colour snaps",
        ("scheme", "rainbow") => "rainbows",
        ("scheme", "blend") => "colour blends",
        ("scheme", "fire") => "flames",
        ("scheme", "flip") => "colour flips",
        ("scheme", "sides") => "left and right colours",
        ("scheme", "mono") => "white beams over colour",
        ("scheme", "blacklight") => "blacklight",
        ("scheme", "glitter") => "glitter",
        ("scheme", "confetti") => "confetti colours",
        ("lasers", "on") | ("lasers", "turns") => "lasers",
        ("lasers", "pulse") => "lasers on the beat",
        ("fog", _) => "fog",
        ("foam", _) => "foam, snow and bubbles",
        ("gobo", "yes") => "gobos",
        ("gobo", "change") => "changing gobos",
        ("gobo", "shake") => "shaking gobos",
        ("prism", "on") | ("prism", "spin") => "the prism",
        ("prism", "hits") => "prism hits",
        ("beam", "tight") => "tight beams",
        ("beam", "wide") => "soft wide light",
        ("texture", "move") => "lots of movement",
        ("texture", "flash") => "flashy looks",
        ("texture", "colour") => "colourful looks",
        ("moment", "blackout") => "blackout hits",
        ("moment", "wall_wash") => "wall washes",
        ("moment", "lightning") => "lightning",
        ("blast", _) => "the white flash on drops",
        ("riser", _) => "build-ups",
        ("hue", "white") => "whites",
        ("hue", h) => match h.parse::<u32>().unwrap_or(99) {
            0 => "reds",
            1 => "oranges",
            2 => "yellows",
            3 => "limes",
            4 => "greens",
            5 => "teals",
            6 => "cyans",
            7 => "sky blues",
            8 => "blues",
            9 => "purples",
            10 => "magentas",
            11 => "pinks",
            _ => "",
        },
        _ => "",
    };
    s.to_string()
}

/// The parts of a designed look a vote counts for, and how much (its colours' hues a little).
pub fn recipe_keys(r: &Recipe, palette: &[[u8; 3]]) -> Vec<(String, f32)> {
    let mut v = vec![
        (format!("look:{}", r.name), 1.0),
        (format!("move:{}", key_name(&r.movement)), 0.5),
        (format!("pos:{}", key_name(&r.position)), 0.3),
        (format!("heads:{}", key_name(&r.heads)), 0.4),
        (format!("walls:{}", key_name(&r.walls)), 0.4),
        (format!("scheme:{}", key_name(&r.scheme)), 0.5),
        (format!("texture:{}", key_name(&r.texture)), 0.3),
    ];
    if r.gobo {
        v.push(("gobo:yes".into(), 0.4));
        if r.gobo_beats > 0.0 {
            v.push(("gobo:change".into(), 0.2));
        }
        if r.gobo_shake {
            v.push(("gobo:shake".into(), 0.2));
        }
    }
    if r.prism != PrismUse::Off {
        v.push((format!("prism:{}", key_name(&r.prism)), 0.4));
    }
    if r.beam != BeamSize::Normal {
        v.push((format!("beam:{}", key_name(&r.beam)), 0.2));
    }
    if r.lasers != LaserUse::Off {
        v.push((format!("lasers:{}", key_name(&r.lasers)), 0.4));
    }
    if r.fog {
        v.push(("fog:yes".into(), 0.2));
    }
    if r.foam {
        v.push(("foam:yes".into(), 0.3));
    }
    let palette = if r.palette.is_empty() { palette } else { &r.palette };
    let mut hues: Vec<String> = palette.iter().map(|c| hue_key(*c)).collect();
    hues.dedup();
    hues.sort();
    hues.dedup();
    v.extend(hues.into_iter().map(|h| (h, 0.25)));
    v
}

/// Of `list`, one picked at random, each as likely as `weight` says.
fn pick_w<T: Copy>(list: &[T], weight: impl Fn(T) -> f64, r: u64, fallback: T) -> T {
    if list.is_empty() {
        return fallback;
    }
    let ws: Vec<f64> = list.iter().map(|x| weight(*x).max(1e-6)).collect();
    let total: f64 = ws.iter().sum();
    let mut x = (r % 1_000_000) as f64 / 1_000_000.0 * total;
    for (i, w) in ws.iter().enumerate() {
        if x < *w {
            return list[i];
        }
        x -= w;
    }
    list[list.len() - 1]
}

/// Parts that go well together, and where they fit.
pub struct Template {
    pub name: &'static str,
    pub fits: &'static [Cat],
    pub texture: Texture,
    pub positions: &'static [Position],
    pub movements: &'static [Movement],
    pub spreads: &'static [Spread],
    pub move_beats: &'static [f64],
    pub size: (f32, f32),
    pub heads: &'static [Pattern],
    pub walls: &'static [Pattern],
    pub orders: &'static [Order],
    pub steps: &'static [f64],
    pub schemes: &'static [Scheme],
    pub gobo: bool,
    pub white_hits: bool,
    /// The brightness pattern goes over every light in the room together (`Recipe::whole`).
    pub whole: bool,
    /// What the lasers may do (empty: `dress` decides by the part of the song).
    pub lasers: &'static [LaserUse],
    /// A fog burst as it starts / the party machines on (`Recipe::fog`, `Recipe::foam`).
    pub fog: bool,
    pub foam: bool,
    /// The look's own colours (fire, ice, a police siren...), empty: the show's.
    pub palette: &'static [[u8; 3]],
    /// The beam and prism it always has (heads that can), None: `dress` decides.
    pub beam: Option<BeamSize>,
    pub prism: Option<PrismUse>,
    /// The gobos turn whenever there are gobos (a mirror ball's dots).
    pub spin: bool,
    /// Made for party themes (a haunted house, snowfall): it plays only in a theme that has it (`themes::Theme::looks`)
    /// or when picked by hand.
    pub themed: bool,
}

impl Template {
    /// What it does in a few words ("Spirals · comets · colour flips · lasers"), for its tile's tooltip.
    pub fn describe(&self) -> String {
        let mut bits: Vec<String> = Vec::new();
        let mut add = |w: String| {
            if !w.is_empty() && !bits.contains(&w) {
                bits.push(w);
            }
        };
        if let Some(mv) = self.movements.first() {
            add(friendly(&format!("move:{}", key_name(mv))));
        }
        for p in self.heads.iter().chain(self.walls).take(2) {
            add(friendly(&format!("heads:{}", key_name(p))));
        }
        if let Some(sc) = self.schemes.first() {
            add(friendly(&format!("scheme:{}", key_name(sc))));
        }
        if !self.lasers.is_empty() {
            add("lasers".into());
        }
        if self.fog {
            add("a burst of fog".into());
        }
        if self.foam {
            add("foam, snow or bubbles".into());
        }
        let s = bits.join(" · ");
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }

    /// Where it fits best, in words, for grouping the Effects card.
    pub fn group(&self) -> &'static str {
        match self.fits.first() {
            Some(Cat::Calm | Cat::Breakdown) => "calm",
            Some(Cat::Peak | Cat::Drop) => "big",
            _ => "groove",
        }
    }
}

use Cat::{Breakdown as BD, Calm as CA, Drop as DR, Groove as GR, Peak as PK};
use Movement as M;
use Order as O;
use Pattern as P;
use Position as Pos;
use Scheme as S;
use Spread as Sp;

macro_rules! t {
    ($name:expr, $fits:expr, $tex:expr, $pos:expr, $mov:expr, $spr:expr, $mb:expr, $size:expr, $heads:expr, $walls:expr, $ord:expr, $steps:expr, $sch:expr, $gobo:expr, $white:expr) => {
        Template {
            name: $name,
            fits: $fits,
            texture: $tex,
            positions: $pos,
            movements: $mov,
            spreads: $spr,
            move_beats: $mb,
            size: $size,
            heads: $heads,
            walls: $walls,
            orders: $ord,
            steps: $steps,
            schemes: $sch,
            gobo: $gobo,
            white_hits: $white,
            whole: false,
            lasers: &[],
            fog: false,
            foam: false,
            palette: &[],
            beam: None,
            prism: None,
            spin: false,
            themed: false,
        }
    };
    ($name:expr, $fits:expr, $tex:expr, $pos:expr, $mov:expr, $spr:expr, $mb:expr, $size:expr, $heads:expr, $walls:expr, $ord:expr, $steps:expr, $sch:expr, $gobo:expr, $white:expr, whole) => {
        Template { whole: true, ..t!($name, $fits, $tex, $pos, $mov, $spr, $mb, $size, $heads, $walls, $ord, $steps, $sch, $gobo, $white) }
    };
    // with more of the template's fields set: `; lasers: &[..], fog: true, ...`
    ($name:expr, $fits:expr, $tex:expr, $pos:expr, $mov:expr, $spr:expr, $mb:expr, $size:expr, $heads:expr, $walls:expr, $ord:expr, $steps:expr, $sch:expr, $gobo:expr, $white:expr; $($k:ident: $v:expr),+ $(,)?) => {
        Template { $($k: $v,)+ ..t!($name, $fits, $tex, $pos, $mov, $spr, $mb, $size, $heads, $walls, $ord, $steps, $sch, $gobo, $white) }
    };
}

use BeamSize::{Tight as TIGHT, Wide as WIDE};
use Cat::Build as BU;
use LaserUse as L;
use Texture::{Colour as TC, Flash as TF, Move as TM};

// the colours some looks bring with them
const FIRE: &[[u8; 3]] = &[[255, 30, 0], [255, 95, 0], [255, 160, 10], [210, 10, 0]];
const FIRE_ICE: &[[u8; 3]] = &[[255, 50, 0], [0, 190, 255], [255, 130, 0], [150, 225, 255]];
const SIREN: &[[u8; 3]] = &[[255, 0, 0], [0, 40, 255]];
const AURORA: &[[u8; 3]] = &[[0, 255, 110], [0, 200, 255], [120, 0, 255], [0, 255, 200]];
const DEEP_SEA: &[[u8; 3]] = &[[0, 40, 255], [0, 200, 255], [0, 255, 170], [0, 100, 220]];
const HEART: &[[u8; 3]] = &[[255, 0, 40], [255, 0, 130], [200, 0, 70]];
const CANDY: &[[u8; 3]] = &[[255, 80, 180], [80, 220, 255], [255, 240, 90], [170, 120, 255]];
const ACID: &[[u8; 3]] = &[[140, 255, 0], [255, 0, 200], [0, 255, 70]];
const MIAMI: &[[u8; 3]] = &[[255, 0, 150], [0, 225, 255], [255, 110, 210], [120, 60, 255]];
const GOLD: &[[u8; 3]] = &[[255, 165, 20], [255, 225, 140], [255, 110, 0]];
const RED_WHITE: &[[u8; 3]] = &[[255, 0, 0], [255, 255, 255]];
const TECHNO: &[[u8; 3]] = &[[255, 0, 40], [90, 0, 255], [255, 0, 0]];
const NEON: &[[u8; 3]] = &[[255, 0, 255], [0, 255, 255], [255, 240, 0], [0, 255, 80]];
const SUNSET: &[[u8; 3]] = &[[255, 90, 0], [255, 0, 110], [150, 0, 255], [255, 170, 0]];
const DISCO: &[[u8; 3]] = &[[255, 0, 120], [255, 200, 0], [0, 200, 255], [255, 60, 0]];
const SPOOKY: &[[u8; 3]] = &[[255, 95, 0], [110, 255, 0], [140, 0, 255]];
const SNOW: &[[u8; 3]] = &[[255, 255, 255], [150, 215, 255], [190, 170, 255]];
const CANDY_CANE: &[[u8; 3]] = &[[255, 0, 0], [255, 255, 255]];
const PUMPKIN: &[[u8; 3]] = &[[255, 100, 0], [255, 140, 0], [255, 60, 0], [90, 255, 0]];
const GOLD_STAR: &[[u8; 3]] = &[[255, 190, 40], [255, 255, 255], [255, 225, 150]];
const XMAS: &[[u8; 3]] = &[[255, 0, 0], [0, 200, 40], [255, 180, 30], [255, 255, 255]];
const CANDLE: &[[u8; 3]] = &[[255, 140, 30], [255, 170, 70], [255, 110, 10], [255, 200, 120]];
const BLOSSOM: &[[u8; 3]] = &[[255, 150, 200], [255, 255, 255], [255, 90, 170], [150, 255, 120]];
const HEAT: &[[u8; 3]] = &[[255, 60, 0], [255, 130, 0], [255, 200, 40], [255, 0, 60]];
const AUTUMN: &[[u8; 3]] = &[[255, 150, 0], [255, 80, 0], [200, 20, 0], [255, 200, 60], [150, 190, 0]];
const CUPID: &[[u8; 3]] = &[[255, 0, 90], [255, 255, 255], [255, 120, 180], [220, 0, 30]];
const CHAMPAGNE: &[[u8; 3]] = &[[255, 215, 130], [255, 245, 220], [255, 180, 40]];
const FIREWORKS: &[[u8; 3]] = &[[255, 190, 40], [255, 0, 170], [0, 255, 100], [60, 120, 255], [255, 255, 255], [255, 40, 0]];
const EASTER: &[[u8; 3]] = &[[255, 240, 120], [160, 255, 170], [200, 170, 255], [150, 210, 255], [255, 170, 210]];
const PARTY: &[[u8; 3]] = &[[255, 0, 150], [255, 220, 0], [0, 220, 255], [150, 0, 255], [120, 255, 0], [255, 110, 0]];
const TROPIC: &[[u8; 3]] = &[[0, 230, 200], [150, 255, 0], [255, 0, 140], [255, 215, 0]];
const LAVA: &[[u8; 3]] = &[[255, 20, 0], [255, 90, 0], [255, 170, 0], [150, 0, 0]];

/// The looks the Auto DJ knows. Movement lengths (`move_beats`) are where a look starts: `design` doubles or halves
/// them so one round takes as long as the part of the song wants (`round_secs`), staying on the beat.
#[rustfmt::skip]
pub const TEMPLATES: &[Template] = &[
    // calm parts and breakdowns
    t!("Searchlights", &[CA, BD], TM, &[Pos::Wide, Pos::Far], &[M::Sweep], &[Sp::Together, Sp::Mirror], &[8.0, 16.0], (0.7, 1.0),
       &[P::Steady], &[P::Wave, P::Steady], &[O::LeftRight, O::OutIn], &[0.25, 0.5], &[S::One, S::Split], false, false),
    t!("Ocean", &[CA, BD], TM, &[Pos::Fan], &[M::Nod, M::Wave], &[Sp::Wave], &[8.0, 16.0], (0.6, 0.95),
       &[P::Steady], &[P::Wave], &[O::LeftRight, O::RightLeft, O::Bounce], &[0.25, 0.5], &[S::Two, S::Three, S::Chase, S::Blend], false, false),
    t!("Slow breath", &[CA], TC, &[Pos::Fan, Pos::Wide], &[M::Breathe], &[Sp::Together], &[8.0, 16.0], (0.7, 1.0),
       &[P::Pulse], &[P::Pulse, P::Wave], &[O::OutIn, O::InOut], &[0.25, 0.5], &[S::One, S::Split, S::Two, S::Blend], false, false),
    t!("Starfield", &[CA, GR, BD], TC, &[Pos::Wall, Pos::Up], &[M::Sweep, M::Circle], &[Sp::Wave], &[8.0, 16.0], (0.5, 0.8),
       &[P::Steady], &[P::Steady, P::Wave], &[O::LeftRight], &[0.25], &[S::Split, S::One, S::Two, S::Blend], true, false),
    t!("Drift", &[CA, BD], TM, &[Pos::Scatter], &[M::Step], &[Sp::Together], &[4.0, 8.0], (0.6, 0.9),
       &[P::Steady], &[P::Wave], &[O::Random, O::LeftRight], &[0.25, 0.5], &[S::Two, S::Three, S::Blend], false, false),
    t!("Spotlight solo", &[CA, GR], TF, &[Pos::Centre, Pos::Fan], &[M::Still, M::Nod], &[Sp::Together], &[8.0], (0.2, 0.4),
       &[P::Solo], &[P::Wave, P::Steady], &[O::LeftRight, O::Bounce, O::Random], &[0.5, 1.0], &[S::One, S::Split], false, false),
    t!("Cathedral", &[CA, BD], TC, &[Pos::Far, Pos::Fan], &[M::FlyOut], &[Sp::Wave, Sp::Together], &[16.0, 32.0], (0.7, 1.0),
       &[P::Steady], &[P::Wave, P::Steady], &[O::OutIn, O::LeftRight], &[0.25], &[S::One, S::Split, S::Blend], true, false),
    // the groove
    t!("Pulse fan", &[GR], TF, &[Pos::Fan, Pos::Wide], &[M::Breathe, M::Sweep], &[Sp::Together, Sp::Mirror], &[4.0, 8.0], (0.5, 0.85),
       &[P::Pulse, P::Flash], &[P::Chase, P::Alternate], &[O::LeftRight, O::RightLeft, O::Bounce, O::OutIn], &[1.0], &[S::Two, S::Split, S::Snap], false, false),
    t!("Wall chase", &[GR, PK], TF, &[Pos::Fan, Pos::Near], &[M::Sweep, M::Wave], &[Sp::Wave], &[8.0, 16.0], (0.4, 0.7),
       &[P::Steady], &[P::Chase], &[O::LeftRight, O::RightLeft, O::Bounce, O::OutIn, O::InOut, O::Random], &[1.0, 2.0], &[S::Chase, S::Two, S::Three], false, false),
    t!("Crossfire", &[GR, PK], TM, &[Pos::Cross], &[M::Sweep], &[Sp::Mirror], &[4.0, 8.0], (0.7, 1.0),
       &[P::Steady, P::Pulse], &[P::Alternate, P::Flash], &[O::LeftRight], &[1.0], &[S::Two, S::Split], false, false),
    t!("Circle dance", &[GR, PK], TM, &[Pos::Fan, Pos::Centre], &[M::Circle], &[Sp::Wave, Sp::Together], &[4.0, 8.0], (0.6, 1.0),
       &[P::Steady, P::Pulse], &[P::Flash, P::Wave], &[O::LeftRight, O::InOut], &[1.0], &[S::Three, S::Snap, S::Chase], false, false),
    t!("Figure eights", &[GR], TM, &[Pos::Fan], &[M::Eight], &[Sp::Wave, Sp::Mirror], &[4.0, 8.0], (0.6, 1.0),
       &[P::Steady], &[P::Chase], &[O::Bounce], &[1.0], &[S::Chase, S::Two], false, false),
    t!("Can-can", &[GR, PK], TM, &[Pos::Fan], &[M::Nod], &[Sp::Mirror], &[2.0, 4.0], (0.6, 1.0),
       &[P::Alternate, P::Steady], &[P::Alternate], &[O::LeftRight], &[1.0], &[S::Two], false, false),
    t!("Rainbow road", &[GR], TC, &[Pos::Fan, Pos::Wide], &[M::Sweep, M::Wave], &[Sp::Wave], &[4.0, 8.0], (0.5, 0.85),
       &[P::Steady], &[P::Wave], &[O::LeftRight, O::RightLeft], &[0.5, 1.0], &[S::Rainbow, S::Blend], false, false),
    t!("Out and in", &[GR], TF, &[Pos::Fan], &[M::Breathe], &[Sp::Together], &[2.0, 4.0], (0.7, 1.0),
       &[P::Pulse], &[P::Chase], &[O::OutIn, O::InOut], &[1.0], &[S::Two, S::Split], false, false),
    t!("Wave runner", &[GR, PK], TM, &[Pos::Fan], &[M::Wave], &[Sp::Wave], &[4.0, 8.0], (0.7, 1.0),
       &[P::Steady, P::Pulse], &[P::Wave, P::Chase], &[O::LeftRight, O::RightLeft], &[1.0], &[S::Chase, S::Three, S::Two, S::Blend], false, false),
    t!("Scanner", &[GR, PK], TM, &[Pos::Fan, Pos::Far], &[M::Zigzag], &[Sp::Together, Sp::Wave], &[4.0, 8.0], (0.7, 1.0),
       &[P::Steady, P::Pulse], &[P::Chase, P::Wave], &[O::LeftRight, O::Bounce], &[1.0], &[S::Chase, S::Two, S::Three], false, false),
    t!("Position hits", &[GR, PK], TF, &[Pos::Fan, Pos::Wide], &[M::Hits], &[Sp::Together, Sp::Mirror], &[1.0, 2.0], (0.7, 1.0),
       &[P::Flash, P::Pulse], &[P::Flash, P::Alternate], &[O::LeftRight, O::OutIn], &[1.0], &[S::Snap, S::Two, S::Split], false, false),
    // the peaks and drops
    t!("Ballyhoo", &[PK, DR], TM, &[Pos::Wide], &[M::Ballyhoo], &[Sp::Wave, Sp::Mirror], &[2.0, 4.0], (0.85, 1.0),
       &[P::Flash, P::Steady], &[P::Flash, P::Sparkle], &[O::Random], &[1.0, 2.0], &[S::Snap, S::Three, S::Chase], false, false),
    t!("Step snap", &[PK, DR], TF, &[Pos::Scatter], &[M::Step], &[Sp::Together], &[1.0, 2.0], (0.7, 1.0),
       &[P::Flash], &[P::Sparkle], &[O::Random], &[1.0, 2.0], &[S::Snap, S::Three], false, false),
    t!("Sparkle storm", &[PK, DR], TF, &[Pos::Wide, Pos::Fan], &[M::Sweep, M::Ballyhoo], &[Sp::Wave], &[4.0], (0.5, 0.8),
       &[P::Sparkle, P::Blink], &[P::Sparkle], &[O::Random], &[2.0], &[S::One, S::Two], false, false),
    t!("Big swing", &[PK], TM, &[Pos::Fan], &[M::Swing], &[Sp::Together, Sp::Mirror], &[2.0, 4.0], (0.8, 1.0),
       &[P::Pulse], &[P::Chase], &[O::LeftRight, O::RightLeft], &[2.0], &[S::Snap, S::Two], false, false),
    t!("Centre hit", &[PK, DR], TF, &[Pos::Centre], &[M::Circle], &[Sp::Together], &[1.0, 2.0], (0.3, 0.5),
       &[P::Flash], &[P::Flash], &[O::LeftRight], &[1.0], &[S::One, S::Snap], false, true),
    t!("Fast crossfire", &[PK, DR], TM, &[Pos::Cross], &[M::Sweep], &[Sp::Mirror], &[2.0, 4.0], (0.75, 1.0),
       &[P::Flash], &[P::Alternate], &[O::LeftRight], &[2.0], &[S::Two, S::Snap], false, false),
    t!("Fly-out", &[PK, DR], TM, &[Pos::Fan, Pos::Near], &[M::FlyOut], &[Sp::Wave, Sp::Together], &[2.0, 4.0], (0.75, 1.0),
       &[P::Steady, P::Pulse], &[P::Flash, P::Chase], &[O::LeftRight, O::OutIn], &[1.0], &[S::Two, S::Split, S::Snap], false, false),
    t!("Tunnel", &[PK, DR], TM, &[Pos::Centre, Pos::Far], &[M::Circle], &[Sp::Wave], &[2.0, 4.0], (0.7, 1.0),
       &[P::Pulse, P::Steady], &[P::Wave, P::Chase], &[O::InOut, O::LeftRight], &[1.0], &[S::Three, S::Chase, S::Blend], false, false),
    t!("Strike", &[PK, DR], TF, &[Pos::Cross, Pos::Wide], &[M::Hits], &[Sp::Mirror, Sp::Together], &[1.0], (0.85, 1.0),
       &[P::Flash], &[P::Flash, P::Sparkle], &[O::Random, O::OutIn], &[1.0], &[S::Snap, S::One], false, true),
    // the whole room together: beams going round the walls, two levels, light passing from light to light across the room
    t!("Room orbit", &[GR, PK], TM, &[Pos::Centre], &[M::Around], &[Sp::Wave], &[8.0, 16.0], (0.75, 1.0),
       &[P::Steady, P::Pulse], &[P::Wave, P::Chase], &[O::LeftRight, O::RightLeft], &[1.0], &[S::Chase, S::Two, S::Three], false, false),
    t!("Wall to wall", &[CA, GR, BD], TC, &[Pos::Around], &[M::Sweep, M::Nod], &[Sp::Mirror, Sp::Wave], &[8.0, 16.0], (0.2, 0.4),
       &[P::Steady], &[P::Steady, P::Wave], &[O::OutIn, O::LeftRight], &[0.25, 0.5], &[S::Three, S::Two, S::Chase, S::Blend], false, false),
    t!("Split level", &[GR, PK], TM, &[Pos::Split], &[M::Sweep, M::Circle], &[Sp::Mirror, Sp::Wave], &[4.0, 8.0], (0.5, 0.8),
       &[P::Pulse, P::Steady], &[P::Alternate, P::Chase], &[O::LeftRight, O::Bounce], &[1.0], &[S::Two, S::Split], false, false),
    t!("Room chase", &[GR, PK, DR], TF, &[Pos::Around, Pos::Fan], &[M::Still, M::Breathe], &[Sp::Together], &[4.0, 8.0], (0.4, 0.7),
       &[P::Chase, P::Solo], &[P::Chase], &[O::LeftRight, O::Bounce, O::OutIn], &[1.0, 2.0], &[S::Chase, S::Snap], false, false, whole),
    t!("Room wave", &[CA, GR, BD], TC, &[Pos::Around, Pos::Wide], &[M::Breathe, M::Nod], &[Sp::Wave], &[8.0, 16.0], (0.3, 0.6),
       &[P::Wave], &[P::Wave], &[O::LeftRight, O::Bounce, O::InOut], &[0.5, 1.0], &[S::Rainbow, S::Chase, S::Blend], false, false, whole),
    // effects: calm parts and breakdowns
    t!("Mirror ball", &[CA, BD, GR], TM, &[Pos::Wall, Pos::Up, Pos::Fan], &[M::Circle, M::Wander], &[Sp::Together], &[16.0, 32.0], (0.3, 0.5),
       &[P::Steady], &[P::Twinkle], &[O::Random], &[0.5], &[S::Mono], true, false;
       beam: Some(TIGHT), prism: Some(PrismUse::Spin), spin: true),
    t!("Fireflies", &[CA, BD], TC, &[Pos::Scatter, Pos::Fan, Pos::Wide], &[M::Wander], &[Sp::Wave], &[16.0, 32.0], (0.5, 0.8),
       &[P::Twinkle], &[P::Twinkle], &[O::Random], &[0.5], &[S::Blend, S::Three], false, false; foam: true),
    t!("Aurora", &[CA, BD], TC, &[Pos::Up, Pos::Wall, Pos::Far], &[M::Wave, M::Pendulum], &[Sp::Wave], &[8.0, 16.0], (0.5, 0.8),
       &[P::Wave], &[P::Wave], &[O::LeftRight, O::RightLeft], &[0.25, 0.5], &[S::Blend], false, false;
       palette: AURORA, beam: Some(WIDE), lasers: &[L::On], fog: true),
    t!("Campfire", &[CA, BD], TC, &[Pos::Near, Pos::Fan], &[M::Wander], &[Sp::Together, Sp::Wave], &[16.0, 32.0], (0.25, 0.45),
       &[P::Twinkle], &[P::Twinkle, P::Steady], &[O::Random], &[1.0], &[S::Fire], false, false; palette: FIRE, beam: Some(WIDE)),
    t!("Blacklight", &[CA, BD, GR], TC, &[Pos::Fan, Pos::Wide], &[M::Wander, M::Circle], &[Sp::Wave], &[16.0, 32.0], (0.4, 0.7),
       &[P::Steady, P::Wave], &[P::Steady, P::Wave], &[O::LeftRight], &[0.25], &[S::Blacklight], true, false; foam: true, spin: true),
    t!("Pendulum", &[CA, GR, BD], TM, &[Pos::Fan, Pos::Far], &[M::Pendulum], &[Sp::Together], &[4.0, 8.0], (0.6, 0.9),
       &[P::Steady], &[P::Wave], &[O::LeftRight, O::Bounce], &[0.5, 1.0], &[S::Blend, S::Chase, S::Three], false, false),
    t!("Underwater", &[CA, BD], TC, &[Pos::Fan, Pos::Near], &[M::Wave, M::Wander], &[Sp::Wave], &[8.0, 16.0], (0.4, 0.7),
       &[P::Wave], &[P::Wave, P::Twinkle], &[O::LeftRight, O::InOut], &[0.25, 0.5], &[S::Blend], true, false; palette: DEEP_SEA, spin: true),
    t!("Rain", &[BD, GR, BU], TM, &[Pos::Far, Pos::Fan], &[M::Fall], &[Sp::Wave], &[4.0, 8.0], (0.6, 0.9),
       &[P::Steady, P::Comet], &[P::Comet, P::Twinkle], &[O::Random, O::LeftRight], &[1.0], &[S::One, S::Mono, S::Blend], false, false;
       beam: Some(TIGHT)),
    t!("Laser sky", &[CA, BD, GR], TC, &[Pos::Up, Pos::Far], &[M::Wander, M::Sweep], &[Sp::Wave], &[8.0, 16.0], (0.3, 0.6),
       &[P::Twinkle], &[P::Wave], &[O::LeftRight], &[0.5], &[S::One, S::Split, S::Blend], false, false;
       lasers: &[L::On, L::Turns], fog: true, beam: Some(TIGHT)),
    // effects: the groove
    t!("Flower power", &[GR, PK], TM, &[Pos::Fan, Pos::Wide], &[M::Flower], &[Sp::Together, Sp::Wave], &[4.0, 8.0], (0.6, 0.9),
       &[P::Steady, P::Pulse], &[P::Comet], &[O::LeftRight, O::Bounce, O::OutIn], &[1.0], &[S::Three, S::Chase, S::Rainbow], false, false),
    t!("Bouncing balls", &[GR, PK], TM, &[Pos::Fan, Pos::Near], &[M::Bounce], &[Sp::Wave, Sp::Together], &[2.0, 4.0], (0.6, 0.9),
       &[P::Pulse, P::Steady], &[P::Pulse, P::Alternate], &[O::LeftRight], &[1.0], &[S::Snap, S::Two, S::Chase], false, false),
    t!("Knots", &[GR], TM, &[Pos::Fan, Pos::Centre], &[M::Knot], &[Sp::Wave, Sp::Mirror], &[8.0, 16.0], (0.6, 0.95),
       &[P::Steady], &[P::Comet, P::Wave], &[O::LeftRight, O::Bounce], &[1.0], &[S::Chase, S::Blend, S::Two], false, false),
    t!("Heartbeat", &[GR, PK], TF, &[Pos::Centre, Pos::Fan], &[M::Breathe], &[Sp::Together], &[4.0, 8.0], (0.4, 0.7),
       &[P::Heartbeat], &[P::Heartbeat], &[O::LeftRight], &[1.0], &[S::One, S::Split], false, false; palette: HEART),
    t!("Off-beat bounce", &[GR], TF, &[Pos::Fan, Pos::Wide], &[M::Nod, M::Bounce], &[Sp::Mirror, Sp::Wave], &[2.0, 4.0], (0.5, 0.8),
       &[P::Offbeat], &[P::Pulse], &[O::LeftRight], &[1.0], &[S::Split, S::Flip, S::Two], false, false),
    t!("Comet trail", &[GR, PK], TF, &[Pos::Around, Pos::Fan], &[M::Sweep, M::Wander], &[Sp::Wave], &[8.0, 16.0], (0.4, 0.7),
       &[P::Comet], &[P::Comet], &[O::LeftRight, O::RightLeft, O::Bounce], &[1.0, 2.0], &[S::Chase, S::Rainbow, S::Blend], false, false; whole: true),
    t!("Stack up", &[GR, PK, BU], TF, &[Pos::Fan, Pos::Wide], &[M::Breathe, M::Still], &[Sp::Together], &[4.0, 8.0], (0.5, 0.8),
       &[P::Stack], &[P::Stack], &[O::LeftRight, O::OutIn, O::InOut, O::RightLeft], &[1.0], &[S::Snap, S::One, S::Chase], false, false; whole: true),
    t!("Ping pong", &[GR, PK], TF, &[Pos::Wide, Pos::Cross], &[M::Hits, M::Sweep], &[Sp::Mirror, Sp::Together], &[1.0, 2.0], (0.7, 1.0),
       &[P::Halves], &[P::Halves], &[O::LeftRight], &[1.0], &[S::Sides, S::Two], false, false; whole: true),
    t!("Disco", &[GR], TC, &[Pos::Fan, Pos::Wall], &[M::Circle, M::Flower], &[Sp::Wave], &[4.0, 8.0], (0.4, 0.7),
       &[P::Pulse, P::Steady], &[P::Alternate, P::Offbeat], &[O::LeftRight], &[1.0], &[S::Three, S::Rainbow, S::Chase], true, false;
       prism: Some(PrismUse::Spin), spin: true),
    t!("Rising tide", &[GR, BU], TF, &[Pos::Fan, Pos::Far], &[M::Nod, M::Fall], &[Sp::Wave], &[4.0, 8.0], (0.5, 0.8),
       &[P::Swell], &[P::Swell], &[O::LeftRight], &[0.5, 1.0], &[S::Snap, S::Two, S::Flip], false, false),
    // effects: the peaks and drops
    t!("Vortex", &[PK, DR], TM, &[Pos::Centre, Pos::Fan], &[M::Spiral], &[Sp::Wave, Sp::Together], &[2.0, 4.0], (0.7, 1.0),
       &[P::Pulse, P::Steady], &[P::Comet], &[O::InOut, O::OutIn], &[1.0, 2.0], &[S::Flip, S::Chase, S::Three], false, false;
       prism: Some(PrismUse::Spin)),
    t!("Trance gate", &[PK, GR], TF, &[Pos::Fan, Pos::Cross], &[M::Sweep, M::Still], &[Sp::Mirror, Sp::Wave], &[8.0, 16.0], (0.4, 0.7),
       &[P::Gate], &[P::Gate], &[O::LeftRight], &[1.0], &[S::Mono, S::Snap, S::One], false, false; whole: true, beam: Some(TIGHT)),
    t!("Strobe burst", &[PK, DR], TF, &[Pos::Wide, Pos::Scatter], &[M::Hits, M::Step], &[Sp::Together], &[1.0, 2.0], (0.7, 1.0),
       &[P::Burst], &[P::Burst], &[O::Random], &[0.25, 0.5], &[S::Mono, S::Snap], false, true; beam: Some(TIGHT)),
    t!("Laser storm", &[PK, DR], TM, &[Pos::Wide, Pos::Cross], &[M::Ballyhoo, M::Knot], &[Sp::Wave, Sp::Mirror], &[2.0, 4.0], (0.8, 1.0),
       &[P::Flash, P::Pulse], &[P::Sparkle], &[O::Random], &[1.0, 2.0], &[S::Snap, S::Three, S::Mono], false, false;
       lasers: &[L::Pulse, L::On], fog: true, beam: Some(TIGHT), prism: Some(PrismUse::On)),
    t!("Fire and ice", &[PK, GR], TC, &[Pos::Cross, Pos::Fan], &[M::Sweep, M::Swing], &[Sp::Mirror], &[4.0, 8.0], (0.7, 1.0),
       &[P::Steady, P::Pulse], &[P::Alternate, P::Halves], &[O::LeftRight], &[1.0], &[S::Flip, S::Sides], false, false; palette: FIRE_ICE),
    t!("Siren", &[PK, DR], TF, &[Pos::Wide, Pos::Fan], &[M::Circle, M::Sweep], &[Sp::Mirror], &[1.0, 2.0], (0.7, 1.0),
       &[P::Halves, P::Pulse], &[P::Halves], &[O::LeftRight], &[2.0], &[S::Sides], false, false; whole: true, palette: SIREN, beam: Some(TIGHT)),
    t!("Foam party", &[PK, DR, GR], TC, &[Pos::Fan, Pos::Wide], &[M::Wander, M::Bounce], &[Sp::Wave], &[4.0, 8.0], (0.6, 0.9),
       &[P::Pulse, P::Steady], &[P::Comet, P::Sparkle], &[O::Random, O::LeftRight], &[1.0], &[S::Rainbow, S::Blend, S::Chase], false, false;
       foam: true, palette: CANDY),
    t!("Blinder hits", &[DR, PK], TF, &[Pos::Near, Pos::Fan], &[M::Breathe, M::Hits], &[Sp::Together], &[2.0, 4.0], (0.5, 0.8),
       &[P::Flash], &[P::Flash], &[O::LeftRight], &[0.5, 1.0], &[S::Mono, S::One], false, true; beam: Some(WIDE)),
    t!("Tornado", &[DR, PK], TM, &[Pos::Centre], &[M::Spiral, M::Circle], &[Sp::Wave], &[1.0, 2.0], (0.8, 1.0),
       &[P::Steady, P::Pulse], &[P::Comet], &[O::InOut, O::LeftRight], &[2.0], &[S::Rainbow, S::Chase], false, false;
       whole: true, prism: Some(PrismUse::Spin), fog: true),
    t!("Meteor shower", &[PK, DR, BU], TM, &[Pos::Far, Pos::Up], &[M::Fall], &[Sp::Wave], &[2.0, 4.0], (0.7, 1.0),
       &[P::Comet, P::Flash], &[P::Comet, P::Sparkle], &[O::Random, O::LeftRight], &[1.0, 2.0], &[S::Mono, S::Chase, S::Snap], false, false;
       lasers: &[L::Pulse], beam: Some(TIGHT)),
    // club looks: the groove
    t!("Four on the floor", &[GR, PK], TF, &[Pos::Fan, Pos::Wide], &[M::Bump, M::Breathe], &[Sp::Together, Sp::Mirror], &[8.0, 16.0], (0.5, 0.8),
       &[P::Accent], &[P::Offbeat, P::Accent], &[O::LeftRight], &[1.0], &[S::Split, S::Flip, S::Two], false, false),
    t!("Bass bounce", &[GR, PK], TF, &[Pos::Near, Pos::Fan], &[M::Bump, M::Bounce], &[Sp::Wave, Sp::Together], &[4.0, 8.0], (0.55, 0.85),
       &[P::Pulse, P::Accent], &[P::Stack, P::Pulse], &[O::LeftRight, O::OutIn, O::InOut], &[1.0], &[S::Snap, S::Two, S::Split], false, false; whole: true),
    t!("Acid house", &[GR, PK], TC, &[Pos::Fan, Pos::Cross], &[M::Twist, M::Knot], &[Sp::Mirror, Sp::Wave], &[4.0, 8.0], (0.6, 0.9),
       &[P::Pulse, P::Offbeat], &[P::Offbeat, P::Chase], &[O::LeftRight, O::Bounce], &[1.0], &[S::Two, S::Flip, S::Chase], false, false;
       palette: ACID, lasers: &[L::Pulse, L::On]),
    t!("Miami nights", &[GR], TC, &[Pos::Wide, Pos::Fan], &[M::Eight, M::Twist], &[Sp::Wave], &[8.0, 16.0], (0.55, 0.85),
       &[P::Steady, P::Wave], &[P::Wave, P::Comet], &[O::LeftRight, O::RightLeft, O::Bounce], &[0.5, 1.0], &[S::Blend, S::Two, S::Sides], false, false;
       palette: MIAMI),
    t!("Sunset terrace", &[GR], TC, &[Pos::Fan, Pos::Wide, Pos::Far], &[M::Wave, M::Pendulum], &[Sp::Wave], &[8.0, 16.0], (0.5, 0.8),
       &[P::Steady, P::Wave], &[P::Swell, P::Wave], &[O::LeftRight, O::OutIn], &[0.5, 1.0], &[S::Blend, S::Sides, S::Split], false, false;
       palette: SUNSET, beam: Some(WIDE)),
    t!("VIP gold", &[GR, PK], TC, &[Pos::Fan, Pos::Wall], &[M::Circle, M::Flower], &[Sp::Wave], &[8.0, 16.0], (0.45, 0.75),
       &[P::Pulse, P::Steady], &[P::Twinkle, P::Wave], &[O::Random, O::LeftRight], &[0.5, 1.0], &[S::Blend, S::One, S::Split], true, false;
       palette: GOLD, prism: Some(PrismUse::Spin), spin: true),
    t!("Disco inferno", &[GR, PK], TC, &[Pos::Fan, Pos::Wall], &[M::Flower, M::Twist], &[Sp::Wave, Sp::Mirror], &[4.0, 8.0], (0.5, 0.8),
       &[P::Alternate, P::Pulse], &[P::Offbeat, P::Chase], &[O::LeftRight, O::Bounce], &[1.0], &[S::Three, S::Chase, S::Rainbow], true, false;
       palette: DISCO, prism: Some(PrismUse::Spin), spin: true),
    t!("Crowd surf", &[GR, PK], TM, &[Pos::Near, Pos::Fan], &[M::Wave, M::Bump], &[Sp::Wave], &[4.0, 8.0], (0.6, 0.9),
       &[P::Wave, P::Pulse], &[P::Ripple, P::Wave], &[O::InOut, O::OutIn, O::LeftRight], &[1.0], &[S::Two, S::Blend, S::Chase], false, false; whole: true),
    t!("Kaleidoscope", &[GR, PK], TC, &[Pos::Wall, Pos::Fan, Pos::Centre], &[M::Spiral, M::Flower], &[Sp::Wave, Sp::Together], &[8.0, 16.0], (0.5, 0.8),
       &[P::Wave, P::Pulse], &[P::Ripple, P::Wave], &[O::InOut, O::OutIn], &[1.0], &[S::Rainbow, S::Blend, S::Three], true, false;
       prism: Some(PrismUse::Spin), spin: true),
    t!("Neon rush", &[GR, PK], TC, &[Pos::Fan, Pos::Around], &[M::Sweep, M::Twist], &[Sp::Wave], &[4.0, 8.0], (0.6, 0.9),
       &[P::Comet], &[P::Comet, P::Ripple], &[O::Bounce, O::LeftRight, O::RightLeft], &[1.0, 2.0], &[S::Chase, S::Rainbow, S::Three], false, false;
       whole: true, palette: NEON),
    // club looks: the peaks and drops
    t!("Shockwave", &[PK, DR], TF, &[Pos::Fan, Pos::Wide], &[M::Breathe, M::Hits], &[Sp::Together], &[2.0, 4.0], (0.6, 0.9),
       &[P::Ripple], &[P::Ripple], &[O::InOut, O::OutIn], &[1.0, 0.5], &[S::Mono, S::Snap, S::One], false, false;
       whole: true, beam: Some(TIGHT)),
    t!("Drum roll", &[BU, GR], TF, &[Pos::Centre, Pos::Fan], &[M::Spiral, M::Circle], &[Sp::Wave], &[4.0, 8.0], (0.5, 0.85),
       &[P::Roll], &[P::Roll], &[O::LeftRight], &[1.0], &[S::Snap, S::Mono, S::One], false, false;
       whole: true, prism: Some(PrismUse::On), beam: Some(TIGHT)),
    t!("Hardstyle", &[PK, DR], TF, &[Pos::Wide, Pos::Cross], &[M::Hits, M::Bump], &[Sp::Mirror, Sp::Together], &[1.0, 2.0], (0.75, 1.0),
       &[P::Flash, P::Accent], &[P::Flash, P::Halves], &[O::LeftRight], &[1.0, 2.0], &[S::Flip, S::Sides], false, true;
       palette: RED_WHITE, beam: Some(TIGHT)),
    t!("Warehouse", &[PK, GR, DR], TM, &[Pos::Cross, Pos::Far], &[M::Twist, M::Sweep], &[Sp::Mirror, Sp::Wave], &[4.0, 8.0], (0.7, 1.0),
       &[P::Steady, P::Gate], &[P::Gate, P::Offbeat], &[O::LeftRight], &[1.0], &[S::Mono, S::One], false, false;
       palette: TECHNO, beam: Some(TIGHT), fog: true),
    t!("Laser grid", &[PK, DR], TM, &[Pos::Wide, Pos::Cross], &[M::Zigzag, M::Twist], &[Sp::Mirror, Sp::Wave], &[2.0, 4.0], (0.75, 1.0),
       &[P::Steady, P::Pulse], &[P::Gate, P::Chase], &[O::LeftRight, O::Bounce], &[1.0], &[S::Mono, S::Two], false, false;
       lasers: &[L::On, L::Pulse], fog: true, beam: Some(TIGHT), prism: Some(PrismUse::On)),
    t!("Dive bomb", &[DR, PK], TM, &[Pos::Far, Pos::Up], &[M::Dive], &[Sp::Together, Sp::Wave], &[2.0, 4.0], (0.75, 1.0),
       &[P::Pulse, P::Accent], &[P::Accent, P::Ripple], &[O::InOut, O::LeftRight], &[1.0], &[S::Snap, S::Mono, S::Flip], false, true;
       fog: true, beam: Some(TIGHT)),
    t!("Hands up", &[PK, DR], TM, &[Pos::Up, Pos::Wall], &[M::Bump, M::Nod], &[Sp::Mirror, Sp::Wave], &[4.0, 8.0], (0.6, 0.9),
       &[P::Accent, P::Pulse], &[P::Stack, P::Accent], &[O::OutIn, O::LeftRight], &[1.0], &[S::Snap, S::Two, S::Rainbow], false, false;
       beam: Some(TIGHT)),
    t!("Twister", &[PK, DR], TM, &[Pos::Centre, Pos::Fan], &[M::Twist], &[Sp::Wave], &[2.0, 4.0], (0.8, 1.0),
       &[P::Pulse, P::Steady], &[P::Comet, P::Ripple], &[O::InOut, O::Bounce], &[1.0, 2.0], &[S::Flip, S::Three, S::Chase], false, false;
       prism: Some(PrismUse::Spin), fog: true),
    t!("Big room", &[DR, PK], TM, &[Pos::Wide, Pos::Around], &[M::Ballyhoo, M::Swing], &[Sp::Mirror, Sp::Wave], &[2.0, 4.0], (0.85, 1.0),
       &[P::Accent, P::Flash], &[P::Stack, P::Accent], &[O::OutIn, O::LeftRight], &[1.0], &[S::Snap, S::Flip], false, true;
       lasers: &[L::Pulse], fog: true, beam: Some(TIGHT), prism: Some(PrismUse::Hits)),
    t!("Confetti cannon", &[DR, PK], TF, &[Pos::Scatter, Pos::Wide], &[M::Step, M::Ballyhoo], &[Sp::Together, Sp::Wave], &[1.0, 2.0], (0.7, 1.0),
       &[P::Sparkle, P::Burst], &[P::Sparkle, P::Ripple], &[O::Random, O::InOut], &[1.0, 2.0], &[S::Rainbow, S::Snap, S::Three], false, false;
       palette: CANDY, foam: true),
    // party themes' own looks (`themed`): Halloween
    t!("Haunted house", &[CA, GR, BD], TC, &[Pos::Scatter, Pos::Near, Pos::Fan], &[M::Wander, M::Still], &[Sp::Wave], &[16.0, 32.0], (0.3, 0.6),
       &[P::Flicker], &[P::Flicker], &[O::Random], &[1.0], &[S::One, S::Split, S::Two], true, false;
       themed: true, palette: SPOOKY, fog: true),
    t!("Graveyard mist", &[CA, BD], TC, &[Pos::Near, Pos::Fan], &[M::Wave, M::Wander], &[Sp::Wave], &[8.0, 16.0], (0.55, 0.85),
       &[P::Wave, P::Steady], &[P::Twinkle, P::Wave], &[O::LeftRight, O::Random], &[0.25, 0.5], &[S::Blend, S::Split], false, false;
       themed: true, palette: SPOOKY, beam: Some(WIDE), fog: true),
    t!("Prowler", &[CA, GR, BD], TM, &[Pos::Scatter, Pos::Far], &[M::Wander], &[Sp::Together], &[16.0, 32.0], (0.6, 0.9),
       &[P::Solo], &[P::Flicker, P::Steady], &[O::Random], &[0.25, 0.5], &[S::One, S::Mono], true, false;
       themed: true, beam: Some(TIGHT)),
    t!("Thunderstorm", &[GR, PK, BD], TF, &[Pos::Far, Pos::Fan], &[M::Fall, M::Wander], &[Sp::Wave], &[4.0, 8.0], (0.6, 0.9),
       &[P::Steady, P::Flicker], &[P::Sparkle, P::Burst], &[O::Random], &[0.5, 1.0], &[S::Mono, S::One], false, true;
       themed: true, beam: Some(TIGHT), fog: true),
    t!("Witch's brew", &[GR, PK], TC, &[Pos::Centre, Pos::Fan], &[M::Spiral, M::Knot], &[Sp::Wave], &[4.0, 8.0], (0.5, 0.85),
       &[P::Pulse, P::Wave], &[P::Flicker, P::Comet], &[O::InOut, O::Random], &[1.0], &[S::Fire, S::Blend, S::Flip], false, false;
       themed: true, palette: SPOOKY, prism: Some(PrismUse::Spin), fog: true, foam: true),
    // Christmas and winter
    t!("Snowfall", &[CA, GR, BD], TC, &[Pos::Far, Pos::Fan], &[M::Fall], &[Sp::Wave], &[8.0, 16.0], (0.6, 0.9),
       &[P::Twinkle, P::Steady], &[P::Twinkle], &[O::Random], &[0.5], &[S::Mono, S::Blend, S::One], true, false;
       themed: true, palette: SNOW, foam: true, spin: true),
    t!("Fairy lights", &[CA, GR], TC, &[Pos::Wall, Pos::Up, Pos::Fan], &[M::Still, M::Wander], &[Sp::Wave], &[16.0, 32.0], (0.2, 0.4),
       &[P::Twinkle], &[P::Twinkle], &[O::Random], &[0.5], &[S::Three, S::Chase, S::Blend], true, false; themed: true),
    t!("Candy cane", &[GR, PK], TF, &[Pos::Cross, Pos::Fan], &[M::Swing, M::Sweep], &[Sp::Mirror], &[4.0, 8.0], (0.6, 0.9),
       &[P::Halves, P::Alternate], &[P::Halves, P::Alternate], &[O::LeftRight], &[1.0], &[S::Sides, S::Two, S::Flip], false, false;
       themed: true, whole: true, palette: CANDY_CANE),
    // more for the party themes: Halloween
    t!("Spider's web", &[CA, GR, BD], TM, &[Pos::Centre, Pos::Fan], &[M::Spokes], &[Sp::Together, Sp::Wave], &[8.0, 16.0], (0.6, 0.9),
       &[P::Steady, P::Pulse], &[P::Flicker, P::Twinkle], &[O::Random], &[0.5, 1.0], &[S::One, S::Split], true, false;
       themed: true, palette: SPOOKY, fog: true, beam: Some(TIGHT)),
    t!("Jack-o'-lantern", &[CA, GR, BD], TC, &[Pos::Scatter, Pos::Near], &[M::Wander], &[Sp::Wave], &[16.0, 32.0], (0.25, 0.45),
       &[P::Candle], &[P::Candle, P::Flicker], &[O::Random], &[1.0], &[S::Fire, S::Split], true, false; themed: true, palette: PUMPKIN),
    // Christmas and winter
    t!("Star of the north", &[CA, GR, BD], TM, &[Pos::Up, Pos::Wall, Pos::Centre], &[M::Star], &[Sp::Together], &[8.0, 16.0], (0.6, 0.9),
       &[P::Steady], &[P::Twinkle], &[O::Random], &[0.5], &[S::Mono, S::Split, S::Glitter], true, false;
       themed: true, palette: GOLD_STAR, prism: Some(PrismUse::Spin)),
    t!("Sleigh ride", &[GR, PK], TF, &[Pos::Fan, Pos::Wide], &[M::Swing, M::Sweep], &[Sp::Wave], &[4.0, 8.0], (0.6, 0.95),
       &[P::Pulse, P::Steady], &[P::Comet, P::Hop], &[O::LeftRight, O::Bounce], &[1.0, 2.0], &[S::Glitter, S::Two], false, false;
       themed: true, palette: XMAS),
    t!("Candlelight", &[CA, BD], TC, &[Pos::Near, Pos::Fan], &[M::Wander], &[Sp::Wave], &[16.0, 32.0], (0.2, 0.35),
       &[P::Candle], &[P::Candle], &[O::Random], &[1.0], &[S::Blend, S::One], false, false; themed: true, palette: CANDLE, beam: Some(WIDE)),
    t!("Snowflakes", &[CA, GR, BD], TM, &[Pos::Fan, Pos::Wall, Pos::Far], &[M::Snowflake], &[Sp::Together, Sp::Wave], &[8.0, 16.0], (0.6, 0.9),
       &[P::Steady, P::Twinkle], &[P::Twinkle, P::Wave], &[O::Random, O::LeftRight], &[0.5], &[S::Mono, S::Blend, S::Glitter], true, false;
       themed: true, palette: SNOW, spin: true, foam: true),
    t!("Blizzard", &[PK, DR, GR], TM, &[Pos::Wide, Pos::Fan], &[M::Gust], &[Sp::Together, Sp::Wave], &[2.0, 4.0], (0.75, 1.0),
       &[P::Flash, P::Steady], &[P::Sparkle, P::Burst], &[O::Random], &[1.0, 2.0], &[S::Mono, S::Glitter], false, true;
       themed: true, palette: SNOW, beam: Some(TIGHT), fog: true, foam: true),
    // spring and Easter
    t!("Blossom", &[CA, GR, BD], TC, &[Pos::Fan, Pos::Wide], &[M::Flower, M::Breathe], &[Sp::Together], &[8.0, 16.0], (0.5, 0.8),
       &[P::Bloom], &[P::Bloom], &[O::OutIn, O::LeftRight, O::InOut], &[0.5, 1.0], &[S::Blend, S::Split], true, false;
       themed: true, palette: BLOSSOM),
    t!("Butterflies", &[CA, GR], TM, &[Pos::Scatter, Pos::Fan, Pos::Wide], &[M::Flutter], &[Sp::Wave], &[8.0, 16.0], (0.5, 0.8),
       &[P::Steady, P::Wave], &[P::Twinkle, P::Wave], &[O::Random, O::LeftRight], &[0.5, 1.0], &[S::Confetti, S::Three], false, false),
    t!("Bunny hop", &[GR, PK], TM, &[Pos::Fan, Pos::Near], &[M::Hop], &[Sp::Wave, Sp::Together, Sp::Mirror], &[8.0, 16.0], (0.6, 0.9),
       &[P::Pulse, P::Steady], &[P::Hop], &[O::LeftRight, O::Bounce], &[1.0], &[S::Two, S::Confetti, S::Snap], false, false;
       themed: true, palette: EASTER),
    // summer and the tropics
    t!("Beach ball", &[GR, PK], TM, &[Pos::Fan, Pos::Near, Pos::Centre], &[M::Volley], &[Sp::Together], &[4.0, 8.0], (0.6, 0.9),
       &[P::Steady, P::Pulse], &[P::Chase, P::Hop], &[O::Bounce, O::LeftRight], &[1.0], &[S::Snap, S::Confetti, S::Two], false, false),
    t!("Heatwave", &[GR, CA], TC, &[Pos::Far, Pos::Wide, Pos::Fan], &[M::Rise, M::Hula], &[Sp::Wave], &[8.0, 16.0], (0.5, 0.8),
       &[P::Swell, P::Wave], &[P::Embers, P::Swell], &[O::LeftRight, O::OutIn], &[0.5, 1.0], &[S::Fire, S::Blend], false, false;
       themed: true, palette: HEAT, beam: Some(WIDE)),
    t!("Hula", &[GR, CA], TM, &[Pos::Fan, Pos::Wide], &[M::Hula], &[Sp::Wave, Sp::Together], &[8.0, 16.0], (0.55, 0.85),
       &[P::Steady, P::Wave], &[P::Swell, P::Wave], &[O::LeftRight, O::Bounce], &[0.5, 1.0], &[S::Blend, S::Sides, S::Two], false, false;
       themed: true, palette: TROPIC),
    t!("Volcano", &[PK, DR, BU], TM, &[Pos::Centre, Pos::Fan], &[M::Rocket], &[Sp::Together], &[2.0, 4.0], (0.75, 1.0),
       &[P::Pulse, P::Accent], &[P::Embers, P::Firework], &[O::Random], &[1.0], &[S::Fire], false, true; themed: true, palette: LAVA, fog: true),
    // autumn and bonfire night
    t!("Falling leaves", &[CA, GR, BD], TM, &[Pos::Far, Pos::Fan], &[M::Leaf], &[Sp::Wave], &[8.0, 16.0], (0.6, 0.9),
       &[P::Steady, P::Wave], &[P::Twinkle, P::Swell], &[O::Random, O::LeftRight], &[0.5, 1.0], &[S::Blend, S::Three, S::Confetti], true, false;
       themed: true, palette: AUTUMN),
    t!("Windy day", &[GR, PK], TM, &[Pos::Fan, Pos::Wide], &[M::Gust], &[Sp::Wave, Sp::Together], &[4.0, 8.0], (0.6, 0.95),
       &[P::Steady, P::Pulse], &[P::Comet, P::Chase], &[O::LeftRight, O::RightLeft], &[1.0, 2.0], &[S::Chase, S::Blend], false, false;
       themed: true, palette: AUTUMN),
    t!("Glowing embers", &[CA, BD], TC, &[Pos::Near, Pos::Fan], &[M::Wander, M::Rise], &[Sp::Wave], &[16.0, 32.0], (0.25, 0.45),
       &[P::Embers], &[P::Embers], &[O::Random], &[1.0], &[S::Fire], false, false; themed: true, palette: FIRE, beam: Some(WIDE)),
    t!("Catherine wheel", &[PK, GR, DR], TM, &[Pos::Centre, Pos::Wall], &[M::Pinwheel], &[Sp::Together], &[2.0, 4.0], (0.6, 0.9),
       &[P::Steady, P::Pulse], &[P::Sparkle, P::Firework], &[O::Random], &[1.0, 2.0], &[S::Fire, S::Chase], false, false;
       themed: true, palette: FIRE, prism: Some(PrismUse::Spin)),
    // Valentine's
    t!("Love heart", &[GR, CA, PK], TM, &[Pos::Centre, Pos::Fan], &[M::Heart], &[Sp::Together, Sp::Wave], &[8.0, 16.0], (0.6, 0.95),
       &[P::Heartbeat, P::Steady], &[P::Heartbeat, P::Bloom], &[O::OutIn, O::LeftRight], &[1.0], &[S::One, S::Split, S::Glitter], true, false;
       themed: true, palette: HEART),
    t!("Cupid's arrow", &[GR, PK], TM, &[Pos::Fan, Pos::Wide], &[M::Arrow], &[Sp::Wave, Sp::Together], &[4.0, 8.0], (0.6, 0.9),
       &[P::Steady, P::Pulse], &[P::Ripple, P::Flash], &[O::OutIn], &[1.0], &[S::Two, S::Flip], false, false;
       themed: true, palette: CUPID, beam: Some(TIGHT)),
    // New Year's Eve and birthdays
    t!("Countdown", &[BU, GR], TF, &[Pos::Centre, Pos::Fan], &[M::Spiral, M::Breathe], &[Sp::Wave, Sp::Together], &[4.0, 8.0], (0.5, 0.85),
       &[P::Countdown], &[P::Countdown], &[O::LeftRight, O::OutIn, O::RightLeft], &[1.0], &[S::Mono, S::One, S::Snap], false, false;
       whole: true, prism: Some(PrismUse::On)),
    t!("Champagne", &[GR, CA], TC, &[Pos::Far, Pos::Fan, Pos::Up], &[M::Rise], &[Sp::Wave], &[8.0, 16.0], (0.5, 0.8),
       &[P::Twinkle, P::Steady], &[P::Twinkle], &[O::Random], &[0.5, 1.0], &[S::Glitter], true, false; palette: CHAMPAGNE),
    t!("Firework finale", &[PK, DR], TF, &[Pos::Fan, Pos::Wide, Pos::Up], &[M::Rocket], &[Sp::Wave, Sp::Together], &[2.0, 4.0], (0.75, 1.0),
       &[P::Firework], &[P::Firework], &[O::Random], &[1.0, 2.0], &[S::Confetti, S::Snap], false, false;
       palette: FIREWORKS, fog: true, prism: Some(PrismUse::Hits)),
    t!("Balloon pop", &[GR, PK], TF, &[Pos::Fan, Pos::Up, Pos::Wide], &[M::Rise, M::Bounce], &[Sp::Wave], &[4.0, 8.0], (0.5, 0.85),
       &[P::Balloon], &[P::Balloon], &[O::Random], &[1.0, 2.0], &[S::Confetti, S::Three], false, false; themed: true, palette: PARTY, foam: true),
    t!("Make a wish", &[CA, BU, BD], TC, &[Pos::Centre], &[M::Circle], &[Sp::Together], &[8.0, 16.0], (0.2, 0.35),
       &[P::Candle], &[P::Countdown], &[O::LeftRight, O::RightLeft], &[0.25, 0.5], &[S::One, S::Blend], false, false;
       themed: true, palette: CANDLE),
    // disco
    t!("Night fever", &[GR, PK], TM, &[Pos::Fan, Pos::Wide], &[M::Strut], &[Sp::Together, Sp::Mirror], &[2.0, 4.0], (0.6, 0.9),
       &[P::Accent, P::Pulse], &[P::Offbeat, P::Alternate], &[O::LeftRight], &[1.0], &[S::Flip, S::Two, S::Sides], false, false),
    t!("Light-up floor", &[GR, PK], TF, &[Pos::Near, Pos::Fan], &[M::Hop, M::Step], &[Sp::Together], &[4.0, 8.0], (0.5, 0.8),
       &[P::Alternate, P::Hop], &[P::Alternate, P::Hop], &[O::LeftRight, O::Random], &[1.0], &[S::Confetti], false, false; whole: true),
    // outer space
    t!("Solar system", &[CA, GR, BD], TM, &[Pos::Centre], &[M::Orbit], &[Sp::Together, Sp::Mirror], &[8.0, 16.0], (0.6, 0.9),
       &[P::Steady], &[P::Twinkle, P::Wave], &[O::Random, O::LeftRight], &[0.5], &[S::Three, S::Blend, S::Confetti], true, false; spin: true),
    t!("Warp speed", &[PK, DR], TM, &[Pos::Centre, Pos::Far], &[M::Warp], &[Sp::Wave], &[2.0, 4.0], (0.8, 1.0),
       &[P::Flash, P::Pulse], &[P::Ripple, P::Comet], &[O::InOut, O::OutIn], &[1.0], &[S::Mono, S::Snap], false, false;
       beam: Some(TIGHT), lasers: &[L::Pulse], fog: true, prism: Some(PrismUse::On)),
    t!("Transmission", &[GR, BD], TF, &[Pos::Up, Pos::Far, Pos::Scatter], &[M::Wander, M::Sweep], &[Sp::Wave], &[8.0, 16.0], (0.3, 0.6),
       &[P::Morse], &[P::Morse], &[O::Random], &[1.0], &[S::One, S::Mono, S::Split], false, false;
       beam: Some(TIGHT), lasers: &[L::Pulse, L::Turns]),
];

/// How long one round of a movement should take in a part of the song (seconds, from - to): slow and wide in calm
/// parts, a couple of seconds at the peaks. `wild` (0-1) speeds it up, `slow` (Chilled, talking, a slow song) calms it,
/// slower heads (`motors`) get more time.
pub fn round_secs(cat: Cat, wild: f32, slow: bool, motors: HeadSpeed) -> (f64, f64) {
    let (lo, hi) = match cat {
        Cat::Calm | Cat::Breakdown => (5.0, 11.0),
        Cat::Groove => (2.6, 5.5),
        Cat::Build => (2.0, 4.5),
        Cat::Peak => (1.6, 3.6),
        Cat::Drop => (1.3, 3.0),
    };
    let k = (1.2 - 0.4 * wild.clamp(0.0, 1.0) as f64) * if slow { 1.7 } else { 1.0 } * motors.rounds();
    (lo * k, hi * k)
}

/// `beats` doubled or halved (staying a power of two times it, so it keeps to the bars) until one round at `bpm` takes
/// between `secs.0` and `secs.1` seconds; the step movements count one jump, which wants a little less than a round.
pub fn fit_beats(beats: f64, bpm: f32, secs: (f64, f64), movement: Movement) -> f64 {
    let beat = 60.0 / bpm.clamp(30.0, 400.0) as f64;
    let (lo, hi) = if matches!(movement, Movement::Step | Movement::Hits) { (secs.0 * 0.3, secs.1 * 0.4) } else { secs };
    let mut b = beats.clamp(0.25, 128.0);
    for _ in 0..8 {
        if b * beat > hi && b > 0.5 {
            b /= 2.0;
        } else if b * beat < lo && b < 64.0 {
            b *= 2.0;
        } else {
            break;
        }
    }
    b
}

/// Brightness steps (`steps` a beat) slowed down to at most ~6 a second: faster than that is a flicker, not a chase.
pub fn fit_steps(steps: f64, bpm: f32) -> f64 {
    let mut s = steps.max(0.05);
    while s > 0.25 && s * bpm as f64 / 60.0 > 6.5 {
        s /= 2.0;
    }
    s
}

/// What the next look is for, and what was played before (so it is different).
pub struct Brief<'a> {
    pub cat: Cat,
    /// How big the music is now, 0-1.
    pub energy: f32,
    /// How wild, 0-1.
    pub wild: f32,
    /// Slow the movements down (a calm song, the Chilled style, talking).
    pub slow: bool,
    /// How fast the heads turn: movements get the time they need.
    pub motors: HeadSpeed,
    /// The tempo now (movements are fitted to it: `round_secs`).
    pub bpm: f32,
    /// Names of the last looks.
    pub recent: &'a [String],
    pub last_texture: Option<Texture>,
    pub last_scheme: Option<Scheme>,
    /// Looks the AI designed for this song (with where they fit).
    pub ai: &'a [(Cat, Recipe)],
    /// What the user loves and doesn't.
    pub taste: &'a Taste,
    /// The lights there are (`rig::Shape`): looks are chosen for them.
    pub rig: Shape,
    /// Looks the AI designed for this room's lights (any song), with where they fit.
    pub room: &'a [(Cat, Recipe)],
    /// Looks the AI designed a moment ago for what is playing now (`livelooks`), with where they fit.
    pub live: &'a [(Cat, Recipe)],
    /// The party's theme: its looks, gobos and machines (`themes`).
    pub theme: Option<&'a super::themes::Theme>,
}

/// How well a look suits the lights there are (1 as it is; below 1 less likely): crossing beams need two heads, beams
/// up the front wall heads that reach it, a chase across the room a few lights, a look led by its heads some heads.
/// Looks that use heads and wall lights together are a bit more likely when there are both.
pub fn rig_fit(t: &Template, rig: &Shape) -> f64 {
    let mut w = 1.0;
    if rig.heads == 0 && t.texture == Texture::Move {
        w *= 0.05;
    }
    let only = |list: &[Position], these: &[Position]| list.iter().all(|p| these.contains(p));
    if rig.heads < 2 && (only(t.positions, &[Position::Cross, Position::Split]) || t.spreads.iter().all(|s| *s == Spread::Mirror)) {
        w *= 0.2;
    }
    if rig.heads > 0 && rig.front < 0.25 && (only(t.positions, &[Position::Wall, Position::Up]) || t.movements.iter().all(|m| *m == Movement::FlyOut)) {
        w *= 0.2;
    }
    let around = t.positions.contains(&Position::Around) || t.movements.contains(&Movement::Around);
    if around && rig.sides < 0.15 && rig.front < 0.3 {
        w *= 0.3;
    }
    // hanging heads are for the crowd below them: looks up the walls come now and then
    if rig.hangs() && (only(t.positions, &[Position::Wall, Position::Up]) || around || t.movements.iter().all(|m| *m == Movement::FlyOut)) {
        w *= 0.2;
    }
    if t.whole && rig.lights() < 3 {
        w *= 0.3;
    }
    // a look made by its wall lights' chase, with no wall lights
    if rig.walls == 0 && t.texture == Texture::Flash && t.heads.iter().all(|p| *p == Pattern::Steady) {
        w *= 0.3;
    }
    if rig.heads > 0 && rig.walls > 0 && (t.whole || around) {
        w *= 1.5;
    }
    // laser looks show off the lasers (and are a bit less special without them); foam looks want a party machine
    if !t.lasers.is_empty() {
        w *= if rig.lasers > 0 { 1.6 } else { 0.5 };
    }
    if t.foam && !rig.party {
        w *= 0.6;
    }
    // a pendulum wave needs a few heads to make its snakes
    if t.movements.iter().all(|m| *m == Movement::Pendulum) && rig.heads < 3 {
        w *= 0.3;
    }
    // colour chases on colour wheels turn slowly: fewer of them
    if rig.wheels && rig.walls == 0 && t.schemes.iter().all(|s| matches!(s, Scheme::Chase | Scheme::Rainbow | Scheme::Blend)) {
        w *= 0.4;
    }
    // a pattern that goes from light to light (a ripple, a chase, lights stacking up) needs a few lights to go along
    let along = |list: &[Pattern]| {
        list.iter().all(|p| matches!(p, Pattern::Ripple | Pattern::Chase | Pattern::Comet | Pattern::Stack | Pattern::Solo | Pattern::Countdown | Pattern::Bloom | Pattern::Hop))
    };
    if along(t.heads) && along(t.walls) {
        let n = if t.whole { rig.lights() } else { rig.heads.max(rig.walls) };
        if n < 3 {
            w *= 0.35;
        }
    }
    // looks made for gobos and the prism (a mirror ball, a kaleidoscope) show off heads that have them
    if rig.heads > 0 && (t.gobo || t.spin || t.prism.is_some()) {
        w *= if rig.gobos || rig.prisms { 1.3 } else { 0.6 };
    }
    // tight beams cutting through fog want something in the air
    if t.fog && t.beam == Some(BeamSize::Tight) && rig.heads > 0 {
        w *= if rig.fog { 1.4 } else { 0.8 };
    }
    // the heads diving onto the crowd, bumping or surfing over it need the floor (the ceiling for heads on tables)
    let on_floor = t.movements.iter().all(|m| matches!(m, Movement::Dive | Movement::Bump | Movement::Bounce | Movement::Fall | Movement::Hop | Movement::Volley));
    if on_floor && rig.heads > 0 && rig.floor < 0.3 {
        w *= 0.3;
    }
    // shapes the beams draw (a star, a heart, a snowflake, a web) need room on the floor or a wall to draw them on
    let drawn = t.movements.iter().all(|m| matches!(m, Movement::Star | Movement::Heart | Movement::Snowflake | Movement::Spokes));
    if drawn && rig.heads > 0 && rig.floor < 0.3 && rig.front < 0.3 {
        w *= 0.3;
    }
    // planets round one sun, a Catherine wheel, a ball passed round, arrows into one target: beams together, the more
    // heads the better
    let together = t.movements.iter().all(|m| matches!(m, Movement::Orbit | Movement::Pinwheel | Movement::Volley | Movement::Arrow));
    if together {
        w *= match rig.heads {
            0 | 1 => 0.4,
            2 | 3 => 1.0,
            _ => 1.3,
        };
    }
    // candles, embers, blossoming and swelling light need lights that dim (lights that only switch on and off can't)
    let soft = |list: &[Pattern]| {
        list.iter().all(|p| matches!(p, Pattern::Candle | Pattern::Embers | Pattern::Bloom | Pattern::Balloon | Pattern::Twinkle | Pattern::Swell | Pattern::Wave))
    };
    if soft(t.heads) && soft(t.walls) && rig.fades < 0.5 {
        w *= 0.3;
    }
    // glitter and confetti sparkle on lights that mix their colours (colour wheels change once a bar)
    if t.schemes.iter().all(|s| matches!(s, Scheme::Glitter | Scheme::Confetti)) && !rig.mixes {
        w *= 0.4;
    }
    w
}

/// The positions of `list` the lights can do (all of them when none can).
fn positions_for(list: &[Position], rig: &Shape) -> Vec<Position> {
    let ok = |p: &Position| match p {
        Position::Cross | Position::Split => rig.heads >= 2,
        // hanging heads light the floor where a look has a place there too
        Position::Wall | Position::Up => rig.front >= 0.25 && !rig.hangs(),
        Position::Around => (rig.sides >= 0.15 || rig.front >= 0.3) && !rig.hangs(),
        _ => true,
    };
    let v: Vec<Position> = list.iter().copied().filter(ok).collect();
    if v.is_empty() {
        list.to_vec()
    } else {
        v
    }
}

/// Looks that fit `cat` (a drop takes the peaks' looks too, a breakdown the calm ones).
fn fits(have: &[Cat], cat: Cat) -> bool {
    have.contains(&cat)
        || match cat {
            Cat::Drop => have.contains(&Cat::Peak),
            Cat::Breakdown => have.contains(&Cat::Calm),
            Cat::Build => have.contains(&Cat::Groove),
            _ => false,
        }
}

fn pick<T: Copy>(list: &[T], r: u64, fallback: T) -> T {
    if list.is_empty() {
        fallback
    } else {
        list[(r % list.len() as u64) as usize]
    }
}

/// Of `list` (in order, slow to fast), one leaning to the slow end for calm music and the fast end for big music.
fn pick_speed(list: &[f64], energy: f32, r: u64) -> f64 {
    if list.is_empty() {
        return 1.0;
    }
    let jitter = (r % 1000) as f32 / 1000.0 * 0.6 - 0.3;
    let k = ((energy + jitter).clamp(0.0, 0.999) * list.len() as f32) as usize;
    list[k.min(list.len() - 1)]
}

/// Design the next look.
pub fn design(b: &Brief, rng: &mut dyn FnMut() -> u64) -> Recipe {
    let recent = |n: &str| b.recent.iter().any(|r| r == n);
    // a drop is always led by something else than the last drop's look (a new style every drop)
    let strict = b.cat == Cat::Drop && b.last_texture.is_some();
    let new_style = |t: Texture| !strict || Some(t) != b.last_texture;
    // looks the AI just designed for this moment of the set come first (when there are fresh ones)
    let live: Vec<&Recipe> = b.live.iter().filter(|(c, r)| fits(&[*c], b.cat) && !recent(&r.name) && new_style(r.texture)).map(|(_, r)| r).collect();
    if !live.is_empty() && rng() % 100 < 50 {
        let idx: Vec<usize> = (0..live.len()).collect();
        let k = pick_w(&idx, |i| b.taste.weight_of(&recipe_keys(live[i], &[])), rng(), 0);
        let mut r = live[k].clone();
        r.move_beats = fit_beats(r.move_beats, b.bpm, round_secs(b.cat, b.wild, b.slow, b.motors), r.movement);
        r.steps = fit_steps(r.steps, b.bpm);
        r.size = r.size.max(0.55);
        if !r.punch {
            r.punch = punchy(b, r.movement, rng());
        }
        lasers_and_machines(&mut r, b, rng);
        prism_most_of_the_time(&mut r, b, rng);
        return r;
    }
    // a party theme's own looks (the AI designed them for it)
    if let Some(th) = b.theme {
        let own: Vec<&Recipe> = th.own_looks.iter().filter(|l| fits(&[l.cat], b.cat) && !recent(&l.recipe.name) && new_style(l.recipe.texture)).map(|l| &l.recipe).collect();
        if !own.is_empty() && rng() % 100 < 40 {
            let idx: Vec<usize> = (0..own.len()).collect();
            let k = pick_w(&idx, |i| b.taste.weight_of(&recipe_keys(own[i], &[])), rng(), 0);
            let mut r = own[k].clone();
            r.move_beats = fit_beats(r.move_beats, b.bpm, round_secs(b.cat, b.wild, b.slow, b.motors), r.movement);
            r.steps = fit_steps(r.steps, b.bpm);
            r.size = r.size.max(0.5);
            if !r.punch {
                r.punch = punchy(b, r.movement, rng());
            }
            lasers_and_machines(&mut r, b, rng);
            prism_most_of_the_time(&mut r, b, rng);
            return r;
        }
    }
    // then the AI's looks for this song (when there are fresh ones; less often in a theme: they weren't made for it)
    let ai: Vec<&Recipe> = b.ai.iter().filter(|(c, r)| fits(&[*c], b.cat) && !recent(&r.name) && new_style(r.texture)).map(|(_, r)| r).collect();
    if !ai.is_empty() && rng() % 100 < if b.theme.is_some() { 25 } else { 60 } {
        let idx: Vec<usize> = (0..ai.len()).collect();
        let k = pick_w(&idx, |i| b.taste.weight_of(&recipe_keys(ai[i], &[])), rng(), 0);
        let mut r = ai[k].clone();
        let cat = b.ai.iter().find(|(_, x)| x.name == r.name).map(|(c, _)| *c).unwrap_or(b.cat);
        // the AI's speed words give where it starts; the song's tempo and part decide how fast that really is
        let secs = round_secs(if cat == b.cat { cat } else { b.cat }, b.wild, b.slow, b.motors);
        r.move_beats = fit_beats(r.move_beats, b.bpm, secs, r.movement);
        r.steps = fit_steps(r.steps, b.bpm);
        r.size = r.size.max(0.55);
        if !r.punch {
            r.punch = punchy(b, r.movement, rng());
        }
        lasers_and_machines(&mut r, b, rng);
        prism_most_of_the_time(&mut r, b, rng);
        return r;
    }
    // then now and then a look the AI designed for this room (any song)
    let room: Vec<&Recipe> = b.room.iter().filter(|(c, r)| fits(&[*c], b.cat) && !recent(&r.name) && new_style(r.texture)).map(|(_, r)| r).collect();
    if !room.is_empty() && rng() % 100 < if b.theme.is_some() { 15 } else { 35 } {
        let idx: Vec<usize> = (0..room.len()).collect();
        let k = pick_w(&idx, |i| b.taste.weight_of(&recipe_keys(room[i], &[])), rng(), 0);
        let mut r = room[k].clone();
        r.move_beats = fit_beats(r.move_beats, b.bpm, round_secs(b.cat, b.wild, b.slow, b.motors), r.movement);
        r.steps = fit_steps(r.steps, b.bpm);
        r.size = r.size.max(0.5);
        if !r.punch {
            r.punch = punchy(b, r.movement, rng());
        }
        lasers_and_machines(&mut r, b, rng);
        prism_most_of_the_time(&mut r, b, rng);
        return r;
    }
    // the looks it may choose from: a party theme's own (the others only when none of them fits this part of the song),
    // else all but the themes' own
    let allowed: Vec<&Template> = match b.theme {
        Some(th) if !th.looks.is_empty() => TEMPLATES.iter().filter(|t| th.has_look(t.name)).collect(),
        _ => TEMPLATES.iter().filter(|t| !t.themed).collect(),
    };
    let allowed = if allowed.iter().any(|t| fits(t.fits, b.cat)) { allowed } else { TEMPLATES.iter().filter(|t| !t.themed).collect() };
    let mut pool: Vec<&Template> = allowed.iter().copied().filter(|t| fits(t.fits, b.cat) && !recent(t.name)).collect();
    if pool.is_empty() {
        // all of them played lately: any but the last two
        let last2 = |n: &str| b.recent.iter().rev().take(2).any(|r| r == n);
        pool = allowed.iter().copied().filter(|t| fits(t.fits, b.cat) && !last2(t.name)).collect();
    }
    if pool.is_empty() {
        pool = allowed.iter().copied().filter(|t| fits(t.fits, b.cat)).collect();
    }
    if pool.is_empty() {
        pool = allowed.clone();
    }
    let fresh: Vec<&Template> = pool.iter().copied().filter(|t| new_style(t.texture)).collect();
    if !fresh.is_empty() {
        pool = fresh;
    }
    // a new colour scheme every look: not one whose only scheme is the one just played (while others fit)
    let new_colours: Vec<&Template> = pool.iter().copied().filter(|t| t.schemes.iter().any(|s| Some(*s) != b.last_scheme)).collect();
    if !new_colours.is_empty() {
        pool = new_colours;
    }
    // take turns: a look led by something else than the last one is three times as likely; then the user's taste
    let taste = b.taste;
    let weight = |t: &Template| {
        let turn = if Some(t.texture) == b.last_texture { 1.0 } else { 3.0 };
        turn * rig_fit(t, &b.rig) * taste.weight(&format!("look:{}", t.name)) * taste.weight(&format!("texture:{}", key_name(&t.texture))).powf(0.6)
    };
    let idx: Vec<usize> = (0..pool.len()).collect();
    let t = pool[pick_w(&idx, |i| weight(pool[i]), rng(), 0)];
    from_template(t, b, rng)
}

/// Look `t` designed for brief `b`: its parts chosen (as the user likes them, a new colour scheme), its speeds fitted to
/// the tempo and the part of the song, dressed with what the lights have (gobos, prism, beam, lasers, machines).
pub fn from_template(t: &Template, b: &Brief, rng: &mut dyn FnMut() -> u64) -> Recipe {
    let taste = b.taste;
    let schemes: Vec<Scheme> = t.schemes.iter().copied().filter(|s| Some(*s) != b.last_scheme).collect();
    let tw = |prefix: &str, k: String| taste.weight(&format!("{prefix}:{k}"));
    let scheme = pick_w(if schemes.is_empty() { t.schemes } else { &schemes }, |s| tw("scheme", key_name(&s)), rng(), Scheme::One);
    let movement = pick_w(t.movements, |x| tw("move", key_name(&x)), rng(), Movement::Still);
    let move_beats = pick_speed(&t.move_beats.iter().rev().copied().collect::<Vec<_>>(), b.energy, rng());
    let move_beats = fit_beats(move_beats, b.bpm, round_secs(b.cat, b.wild, b.slow, b.motors), movement);
    let size = t.size.0 + (t.size.1 - t.size.0) * (0.4 * b.wild + 0.6 * b.energy).clamp(0.0, 1.0);
    let steps = fit_steps(pick_speed(t.steps, b.energy, rng()), b.bpm);
    let punch = punchy(b, movement, rng());
    let mut r = Recipe {
        name: t.name.to_string(),
        position: pick_w(&positions_for(t.positions, &b.rig), |x| tw("pos", key_name(&x)), rng(), Position::Fan),
        movement,
        spread: pick(t.spreads, rng(), Spread::Together),
        move_beats,
        size,
        heads: pick_w(t.heads, |x| tw("heads", key_name(&x)), rng(), Pattern::Steady),
        walls: pick_w(t.walls, |x| tw("walls", key_name(&x)), rng(), Pattern::Steady),
        order: pick(t.orders, rng(), Order::LeftRight),
        steps,
        scheme,
        colour_beats: if b.energy > 0.7 { pick(&[1.0, 2.0, 4.0], rng(), 4.0) } else { pick(&[4.0, 8.0], rng(), 4.0) },
        gobo: t.gobo,
        white_hits: t.white_hits,
        texture: t.texture,
        path: Vec::new(),
        punch,
        whole: t.whole,
        palette: t.palette.to_vec(),
        fog: t.fog,
        foam: t.foam,
        ..Recipe::default()
    };
    dress(&mut r, b, t.gobo, rng);
    // the template's own beam, prism, turning gobos and lasers, where the lights have them
    if let Some(beam) = t.beam {
        if !(beam == BeamSize::Wide && r.gobo) {
            r.beam = beam;
        }
    }
    if let (Some(p), true) = (t.prism, b.rig.prisms) {
        r.prism = p;
    }
    if t.spin && r.gobo {
        r.gobo_spin = true;
    }
    if b.rig.lasers > 0 && !t.lasers.is_empty() {
        r.lasers = pick_w(t.lasers, |x| b.taste.weight(&format!("lasers:{}", key_name(&x))), rng(), LaserUse::On);
    }
    r
}

/// What a designed look does with the heads' extras, where they have them: gobos (changing on the bar, shaking,
/// turning), the prism (in, turning, or in and out every bar) and the beam (tight at the peaks, soft and wide when it is
/// calm), by where it fits in the song, what leads it and the user's taste.
fn dress(r: &mut Recipe, b: &Brief, always_gobo: bool, rng: &mut dyn FnMut() -> u64) {
    // `base` made more or less likely by the taste's weight `w` (2× as likely at w 2, hardly ever at w 0.05)
    let chance = |base: f64, w: f64, x: u64| {
        let p = base * w / (base * w + (1.0 - base));
        (x % 1000) as f64 / 1000.0 < p
    };
    let calm = matches!(b.cat, Cat::Calm | Cat::Breakdown);
    let big = matches!(b.cat, Cat::Peak | Cat::Drop);
    // a party theme may ask for lots of gobos, or none
    let gobos = b.theme.map(|t| t.gobos).unwrap_or_default();
    if b.rig.gobos && gobos != super::themes::GoboUse::Never {
        let base = match (b.cat, r.texture) {
            (_, Texture::Flash) => 0.2,
            (Cat::Calm | Cat::Breakdown, _) => 0.55,
            (Cat::Groove | Cat::Build, _) => 0.4,
            _ => 0.3,
        };
        let base = if gobos == super::themes::GoboUse::Lots { f64::min(base * 1.6 + 0.25, 0.9) } else { base };
        r.gobo = always_gobo || chance(base, b.taste.weight("gobo:yes"), rng());
        if r.gobo {
            r.gobo_beats = if calm {
                pick(&[0.0, 0.0, 16.0], rng(), 0.0)
            } else if big {
                pick(&[0.0, 2.0, 4.0, 8.0], rng(), 4.0)
            } else {
                pick(&[0.0, 8.0, 16.0], rng(), 0.0)
            };
            r.gobo_shake = !calm && chance(if big { 0.35 } else { 0.2 }, b.taste.weight("gobo:shake"), rng());
            r.gobo_spin = rng() % 100 < if calm { 60 } else { 40 };
        }
    }
    if b.rig.prisms {
        r.prism = PrismUse::Off;
        prism_most_of_the_time(r, b, rng);
    }
    if gobos == super::themes::GoboUse::Never {
        r.gobo = false;
    }
    lasers_and_machines(r, b, rng);
    // (frost would blur a gobo: wide light only without one)
    let x = rng() % 100;
    r.beam = if r.gobo {
        if big && x < 50 {
            BeamSize::Tight
        } else {
            BeamSize::Normal
        }
    } else if calm && matches!(r.heads, Pattern::Steady | Pattern::Wave | Pattern::Pulse) && x < 45 {
        BeamSize::Wide
    } else if (big || r.texture == Texture::Flash || matches!(r.position, Position::Centre | Position::Cross)) && x < 50 {
        BeamSize::Tight
    } else {
        BeamSize::Normal
    };
}

/// The prism in about four looks in five where the heads have one (a beam split into several covers far more of the
/// room than one tight beam): a little less in calm parts, more at the peaks; turning in calm ones, now and then in and
/// out every bar in flashy ones. Looks that already say what the prism does keep it; "Not this one" on prism looks makes
/// it rarer (the taste).
fn prism_most_of_the_time(r: &mut Recipe, b: &Brief, rng: &mut dyn FnMut() -> u64) {
    if !b.rig.prisms || r.prism != PrismUse::Off {
        return;
    }
    let calm = matches!(b.cat, Cat::Calm | Cat::Breakdown);
    let base = match b.cat {
        Cat::Calm => 0.72,
        Cat::Breakdown | Cat::Groove | Cat::Build => 0.8,
        Cat::Peak | Cat::Drop => 0.86,
    };
    let w = b.taste.weight("prism:on").max(b.taste.weight("prism:spin")).max(b.taste.weight("prism:hits"));
    let p = base * w / (base * w + (1.0 - base));
    if (rng() % 1000) as f64 / 1000.0 >= p {
        return;
    }
    r.prism = match (r.texture, calm) {
        (Texture::Flash, false) if rng() % 3 == 0 => PrismUse::Hits,
        (_, true) => PrismUse::Spin,
        _ if rng() % 2 == 0 => PrismUse::Spin,
        _ => PrismUse::On,
    };
}

/// What a look does with the lasers, the fog machines and the party machines (foam, snow, bubbles), where the room has
/// them: lasers more often the bigger the music, fog for big moving looks and laser looks, the party machines now and
/// then at the peaks and drops (the settings say how often they may really run: `MachineUse`).
fn lasers_and_machines(r: &mut Recipe, b: &Brief, rng: &mut dyn FnMut() -> u64) {
    let chance = |base: f64, w: f64, x: u64| {
        let p = base * w / (base * w + (1.0 - base));
        (x % 1000) as f64 / 1000.0 < p
    };
    let big = matches!(b.cat, Cat::Peak | Cat::Drop);
    if b.rig.lasers > 0 && r.lasers == LaserUse::Off {
        let base = match b.cat {
            Cat::Calm => 0.25,
            Cat::Breakdown => 0.4,
            Cat::Groove | Cat::Build => 0.35,
            Cat::Peak => 0.6,
            Cat::Drop => 0.75,
        };
        let w = b.taste.weight("lasers:on").max(b.taste.weight("lasers:pulse")).max(b.taste.weight("lasers:turns"));
        r.lasers = if chance(base, w, rng()) {
            let options: &[LaserUse] = match (b.cat, r.texture) {
                (Cat::Calm | Cat::Breakdown, _) => &[LaserUse::On, LaserUse::Turns],
                (_, Texture::Flash) => &[LaserUse::Pulse, LaserUse::Turns],
                (Cat::Peak | Cat::Drop, _) => &[LaserUse::Pulse, LaserUse::On, LaserUse::Turns],
                _ => &[LaserUse::On, LaserUse::Turns, LaserUse::Pulse],
            };
            pick_w(options, |x| b.taste.weight(&format!("lasers:{}", key_name(&x))), rng(), LaserUse::On)
        } else {
            LaserUse::Off
        };
    }
    // fog for big moving looks (the beams show in it), the party machines now and then at the peaks; more in a theme
    // that wants them (a haunted house's mist, Christmas snow)
    let (theme_fog, theme_foam) = b.theme.map(|t| (t.fog, t.foam)).unwrap_or_default();
    if b.rig.fog && !r.fog {
        let mut base = if big && r.texture == Texture::Move { 0.3 } else if r.lasers != LaserUse::Off { 0.25 } else { 0.0 };
        if theme_fog {
            base = f64::max(base, if b.cat == Cat::Calm { 0.25 } else { 0.45 });
        }
        r.fog = base > 0.0 && chance(base, b.taste.weight("fog:yes"), rng());
    }
    if b.rig.party && !r.foam {
        let mut base = match b.cat {
            Cat::Drop => 0.25,
            Cat::Peak => 0.15,
            _ => 0.0,
        };
        if theme_foam {
            base = f64::max(base, 0.3);
        }
        r.foam = base > 0.0 && chance(base, b.taste.weight("foam:yes"), rng());
    }
}

/// Whether a smooth movement lands on the beat this time: often in big parts of the song, never in calm ones or on slow
/// heads (they can't start and stop that quickly).
fn punchy(b: &Brief, movement: Movement, r: u64) -> bool {
    let smooth = matches!(
        movement,
        Movement::Circle
            | Movement::Eight
            | Movement::Sweep
            | Movement::Nod
            | Movement::Wave
            | Movement::Swing
            | Movement::Zigzag
            | Movement::FlyOut
            | Movement::Flower
            | Movement::Knot
            | Movement::Spiral
            | Movement::Twist
            | Movement::Star
            | Movement::Heart
            | Movement::Snowflake
            | Movement::Spokes
            | Movement::Hula
    );
    let chance = match b.cat {
        Cat::Calm | Cat::Breakdown => 0,
        Cat::Groove => 25,
        Cat::Build => 40,
        Cat::Peak | Cat::Drop => 50,
    } + (b.wild * 20.0) as u64;
    smooth && !b.slow && b.motors != HeadSpeed::Slow && r % 100 < chance
}

// ----------------------------------------------------------------- the maths of the parts

pub fn mix64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    x
}

fn frac(x: f64) -> f64 {
    x - x.floor()
}

/// 0-1 eased so it starts fast and settles (a head landing on its mark).
fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

/// A flash at the start of every step, fading away (`decay`: how fast).
fn hit(x: f64, decay: f64) -> f32 {
    (-decay * frac(x)).exp() as f32
}

/// Light `i` of `n` from 0-1 random, the same for the same `step` and `seed`.
pub fn rand01(step: i64, i: usize, seed: u64) -> f64 {
    (mix64((step as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (i as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ seed) >> 11) as f64 / (1u64 << 53) as f64
}

/// Whether light `i` of `n` has its turn at `step` of a chase going in `order`.
fn chase_on(order: Order, i: usize, n: usize, step: i64, seed: u64) -> bool {
    let n = n.max(1);
    let s = step.rem_euclid(1 << 40) as usize;
    match order {
        Order::LeftRight => s % n == i,
        Order::RightLeft => n - 1 - s % n == i,
        Order::Bounce if n < 3 => s % n == i,
        Order::Bounce => {
            let k = 2 * n - 2;
            let m = s % k;
            (if m < n { m } else { k - m }) == i
        }
        Order::OutIn | Order::InOut => {
            let half = n.div_ceil(2);
            let m = s % half;
            let m = if order == Order::InOut { half - 1 - m } else { m };
            i == m || i == n - 1 - m
        }
        Order::Random => (mix64(s as u64 ^ seed) % n as u64) as usize == i,
    }
}

/// Where light `i` is along a wave going in `order`, 0-1.
fn wave_place(order: Order, i: usize, n: usize, seed: u64) -> f64 {
    let n = n.max(1);
    let k = match order {
        Order::LeftRight | Order::Bounce => i,
        Order::RightLeft => n - 1 - i,
        Order::OutIn => i.min(n - 1 - i),
        Order::InOut => n / 2 - i.min(n - 1 - i).min(n / 2),
        Order::Random => (mix64(i as u64 ^ seed) % n as u64) as usize,
    };
    k as f64 / n as f64
}

/// How bright light `i` of `n` in a group is (0-1), `b` beats into the bar clock.
pub fn level(p: Pattern, order: Order, i: usize, n: usize, b: f64, steps: f64, seed: u64) -> f32 {
    let x = b * steps.max(0.05);
    let step = x.floor() as i64;
    match p {
        Pattern::Steady => 0.85,
        Pattern::Pulse => 0.3 + 0.7 * hit(x, 3.5),
        Pattern::Flash => 0.08 + 0.92 * hit(x, 6.0),
        Pattern::Chase => {
            if chase_on(order, i, n, step, seed) {
                0.15 + 0.85 * hit(x, 2.0)
            } else {
                0.07
            }
        }
        Pattern::Wave => {
            let w = 0.5 + 0.5 * (TAU * (x / n.max(1) as f64 - wave_place(order, i, n, seed))).cos();
            (0.1 + 0.9 * w * w) as f32
        }
        Pattern::Alternate => {
            if (step + i as i64).rem_euclid(2) == 0 {
                0.2 + 0.8 * hit(x, 2.5)
            } else {
                0.08
            }
        }
        Pattern::Sparkle => {
            if rand01(step, i, seed) < 0.34 {
                0.1 + 0.9 * hit(x, 5.0)
            } else {
                0.04
            }
        }
        Pattern::Blink => {
            if frac(x) < 0.5 {
                1.0
            } else {
                0.0
            }
        }
        Pattern::Solo => {
            if chase_on(order, i, n, step, seed) {
                1.0
            } else {
                0.0
            }
        }
        Pattern::Stack => {
            // one more light each step (in `order`) until all are on, then a step dark
            let rank = (wave_place(order, i, n, seed) * n.max(1) as f64).round() as i64;
            let k = step.rem_euclid(n.max(1) as i64 + 1);
            if rank < k {
                0.8 + 0.2 * hit(x, 3.0)
            } else {
                0.03
            }
        }
        Pattern::Comet => {
            // the chase's light full, the two it just left fading behind it
            let mut l = 0.05f32;
            for (back, k) in [1.0f32, 0.45, 0.18].iter().enumerate() {
                if chase_on(order, i, n, step - back as i64, seed) {
                    let now = if back == 0 { 0.4 + 0.6 * hit(x, 1.5) } else { k * (1.0 - 0.5 * frac(x) as f32) };
                    l = l.max(now);
                }
            }
            l
        }
        Pattern::Heartbeat => {
            let f = frac(x);
            let lub = (-9.0 * f).exp();
            let dub = if f >= 0.22 { 0.75 * (-9.0 * (f - 0.22)).exp() } else { 0.0 };
            (0.08 + 0.92 * lub.max(dub)) as f32
        }
        Pattern::Offbeat => 0.06 + 0.94 * hit(x + 0.5, 6.0),
        Pattern::Gate => {
            // half-beat steps in the gate's rhythm
            const GATE: [bool; 8] = [true, false, true, true, false, true, false, true];
            let half = x * 2.0;
            if GATE[(half.floor() as i64).rem_euclid(8) as usize] {
                0.25 + 0.75 * hit(half, 2.5)
            } else {
                0.04
            }
        }
        Pattern::Swell => {
            let f = frac(x);
            if f < 0.08 {
                1.0
            } else {
                let t = (f - 0.08) / 0.92;
                (0.05 + 0.8 * t * t) as f32
            }
        }
        Pattern::Burst => {
            // three flashes in the first half of the step
            let k = (frac(x) * 12.0).floor() as i64;
            if k < 6 && k % 2 == 0 {
                1.0
            } else if k < 6 {
                0.0
            } else {
                0.04
            }
        }
        Pattern::Twinkle => {
            let r = rand01(0, i, seed);
            let w = 0.5 + 0.5 * (TAU * (x * (0.6 + 0.8 * r) / 2.0 + r)).sin();
            (0.08 + 0.85 * w * w * w) as f32
        }
        Pattern::Halves => {
            let n = n.max(1);
            if 2 * i + 1 == n {
                // (the middle one of an odd number: half on all the time)
                0.45
            } else if (step.rem_euclid(2) == 0) == (2 * i < n) {
                0.15 + 0.85 * hit(x, 2.0)
            } else {
                0.05
            }
        }
        Pattern::Ripple => {
            // where the light is along the ripple's way, 0-1: from the middle out, the ends in, or across
            let p = if n < 2 {
                0.0
            } else {
                let a = i as f64 / (n - 1) as f64;
                let mid = (2.0 * a - 1.0).abs();
                match order {
                    Order::LeftRight => a,
                    Order::RightLeft => 1.0 - a,
                    Order::OutIn => 1.0 - mid,
                    _ => mid,
                }
            };
            let f = frac(x) - 0.55 * p;
            if f >= 0.0 {
                (0.06 + 0.94 * (-7.0 * f).exp()) as f32
            } else {
                0.06
            }
        }
        Pattern::Roll => {
            // 1, 1, 2, 4 flashes a step over four steps
            const RATE: [f64; 4] = [1.0, 1.0, 2.0, 4.0];
            let k = step.rem_euclid(4) as usize;
            let y = x * RATE[k];
            let top = if k == 3 { 1.0 } else { 0.85 };
            0.06 + (top - 0.06) * hit(y, 4.0 + RATE[k])
        }
        Pattern::Accent => {
            if step.rem_euclid(4) == 0 {
                0.12 + 0.88 * hit(x, 2.5)
            } else {
                0.12 + 0.43 * hit(x, 5.0)
            }
        }
        Pattern::Flicker => {
            // each light on its own: an eighth of a step at a time, now and then dark; some pairs of steps stutter
            let k = (x * 8.0).floor() as i64;
            let stutter = rand01((x / 2.0).floor() as i64, i, seed ^ 0xf11c) < 0.22;
            let on = if stutter { (k + i as i64).rem_euclid(2) == 0 && rand01(k, i, seed) < 0.75 } else { rand01(k, i, seed ^ 0x9e37) > 0.07 };
            if on {
                (0.72 + 0.28 * rand01((x * 2.0).floor() as i64, i, seed ^ 0x51)) as f32
            } else {
                0.03
            }
        }
        Pattern::Candle => {
            // a slow waver, a quick flutter and now and then a dip, as if in a draught; each light its own flame
            let r = rand01(0, i, seed ^ 0xca4d) * 50.0;
            let slow = noise(x * 1.3 + r, i, seed ^ 0xc1);
            let fast = noise(x * 7.0 + r, i, seed ^ 0xc2);
            let dip = if rand01((x / 2.0).floor() as i64, i, seed ^ 0xd1) < 0.15 { 0.3 * (std::f64::consts::PI * frac(x / 2.0)).sin() } else { 0.0 };
            (0.5 + 0.32 * slow + 0.13 * fast - dip) as f32
        }
        Pattern::Countdown => {
            // one step each light, in order, goes dark (the others tick), then all flash together and it starts again
            let nn = n.max(1) as i64;
            let rank = (wave_place(order, i, n, seed) * nn as f64).round() as i64;
            let k = step.rem_euclid(nn + 1);
            if k == nn {
                0.1 + 0.9 * hit(x, 1.5)
            } else if rank >= k {
                0.7 + 0.3 * hit(x, 4.0)
            } else {
                0.03
            }
        }
        Pattern::Firework => {
            // every two steps a light may fire: a dim glow rising, the burst, crackling as it fades
            let y = x / 2.0;
            let shot = y.floor() as i64;
            let f = frac(y);
            let at = 0.1 + 0.3 * rand01(shot, i, seed ^ 0xa7);
            if rand01(shot, i, seed ^ 0xf1e) > 0.6 {
                0.04
            } else if f < at {
                (0.04 + 0.3 * (f / at) * (f / at)) as f32
            } else {
                let crackle = 0.65 + 0.35 * rand01((x * 8.0).floor() as i64, i, seed ^ 0xc4);
                (0.04 + 0.96 * (-5.0 * (f - at)).exp() * crackle) as f32
            }
        }
        Pattern::Embers => {
            // a low glow, now and then a light flaring up and dying away
            let glow = 0.22 + 0.14 * noise(x * 0.8, i, seed ^ 0xe1);
            let f = frac(x);
            let flare = if rand01(step, i, seed ^ 0xf1a) < 0.22 { 0.75 * (-1.8 * f).exp() * smooth(f / 0.15) } else { 0.0 };
            (glow + flare).min(1.0) as f32
        }
        Pattern::Balloon => {
            // each light swelling up over two to four steps (its own), a bright pop, a moment dark, the next balloon
            let len = 2.0 + (rand01(0, i, seed ^ 0xba1) * 3.0).floor();
            let t = frac(x / len + rand01(1, i, seed ^ 0xba2));
            if t < 0.86 {
                let g = t / 0.86;
                (0.08 + 0.8 * g * g) as f32
            } else if t < 0.9 {
                1.0
            } else {
                0.0
            }
        }
        Pattern::Morse => {
            // "DJ" in Morse code (-.. .---), four units a step, each light starting at its own place in it
            const CODE: [bool; 26] = [
                true, true, true, false, true, false, true, false, false, false, true, false, true, true, true, false, true, true, true, false, true,
                true, true, false, false, false,
            ];
            let off = (rand01(0, i, seed ^ 0x305e) * CODE.len() as f64) as i64;
            if CODE[((x * 4.0).floor() as i64 + off).rem_euclid(CODE.len() as i64) as usize] {
                1.0
            } else {
                0.03
            }
        }
        Pattern::Bloom => {
            // over n + 2 steps the lights open one after another (each over a step and a half), all hold, then close
            let nn = n.max(1) as f64;
            let rank = wave_place(order, i, n, seed) * nn;
            let c = x.rem_euclid(nn + 2.0);
            let open = smooth((c - rank) / 1.5);
            let close = if c > nn + 1.0 { 1.0 - smooth(c - nn - 1.0) } else { 1.0 };
            (0.05 + 0.85 * open * close) as f32
        }
        Pattern::Hop => {
            // a chase hopping over every other light (in `order`) and back over the ones it missed
            let nn = n.max(1);
            let half = nn.div_ceil(2);
            let k = step.rem_euclid(nn as i64) as usize;
            let at = if k < half { 2 * k } else { 2 * (k - half) + 1 };
            let rank = (wave_place(order, i, n, seed) * nn as f64).round() as usize;
            if rank == at {
                0.2 + 0.8 * hit(x, 3.0)
            } else {
                0.05
            }
        }
    }
}

/// Smooth random 0-1 along `t` (a new value each whole `t`, eased between), light `i`'s own.
fn noise(t: f64, i: usize, seed: u64) -> f64 {
    let k = t.floor() as i64;
    let (a, c) = (rand01(k, i, seed), rand01(k + 1, i, seed));
    a + (c - a) * smooth(frac(t))
}

/// Which surface a head's point is on: its own (the floor for a hanging head, the ceiling for one on a table) or the
/// front wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Own,
    Wall,
}

fn across(j: usize, m: usize) -> f32 {
    if m <= 1 {
        0.0
    } else {
        -1.0 + 2.0 * j as f32 / (m - 1) as f32
    }
}

/// Where head `j` of `m` points for `position` (`u` across -1..1, `v` deep -1 near .. 1 far, or up the wall); `step`
/// counts the jumps of a `Step` movement.
pub fn home(position: Position, j: usize, m: usize, seed: u64, step: i64) -> (Surface, f32, f32) {
    let s = across(j, m);
    match position {
        Position::Fan => (Surface::Own, s * 0.75, 0.15),
        Position::Centre => (Surface::Own, 0.0, 0.3),
        Position::Cross => (Surface::Own, -s * 0.6, 0.25),
        Position::Wide => (Surface::Own, s, 0.6),
        Position::Near => (Surface::Own, s * 0.45, -0.55),
        Position::Far => (Surface::Own, s * 0.6, 0.9),
        Position::Wall => (Surface::Wall, s * 0.7, 0.2),
        Position::Up => (Surface::Wall, s * 0.6, 0.75),
        Position::Scatter => {
            let u = rand01(step, j, seed) as f32 * 1.8 - 0.9;
            let v = rand01(step, j + 101, seed) as f32 * 1.4 - 0.5;
            (Surface::Own, u, v)
        }
        Position::Split if j % 2 == 0 => (Surface::Own, s * 0.7, 0.3),
        Position::Split => (Surface::Wall, s * 0.7, 0.1),
        // past the floor's sides is up the side walls, past its far end up the front wall (`AutoDj::surface`)
        Position::Around => (Surface::Own, s * 1.45, 0.45 + 0.75 * (1.0 - s.abs())),
    }
}

/// The way round the room of `Movement::Around` (across and deep, past the floor's edges up the walls).
const AROUND: [[f32; 2]; 7] = [[-1.5, 0.2], [-1.3, 1.3], [0.0, 1.6], [1.3, 1.3], [1.5, 0.2], [0.6, -0.4], [-0.6, -0.4]];

/// A point of a closed path at `ph` (0-1 round it), between its points on a smooth curve (Catmull-Rom).
pub fn path_point(path: &[[f32; 2]], ph: f64) -> (f32, f32) {
    let n = path.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    if n == 1 {
        return (path[0][0], path[0][1]);
    }
    let x = frac(ph) * n as f64;
    let k = x.floor() as usize;
    let t = (x - k as f64) as f32;
    let p = |d: isize| path[((k as isize + d).rem_euclid(n as isize)) as usize];
    let (p0, p1, p2, p3) = (p(-1), p(0), p(1), p(2));
    let c = |a: f32, b: f32, c: f32, d: f32| {
        0.5 * (2.0 * b + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (-a + 3.0 * b - 3.0 * c + d) * t * t * t)
    };
    (c(p0[0], p1[0], p2[0], p3[0]), c(p0[1], p1[1], p2[1], p3[1]))
}

/// Where head `j` of `m` is round its point (`du`, `dv`) and how much its fan is drawn in (1 = as it is), `b` beats in.
pub fn movement(r: &Recipe, j: usize, m: usize, b: f64) -> (f32, f32, f32) {
    let ph0 = match r.spread {
        Spread::Together | Spread::Mirror => 0.0,
        Spread::Wave => j as f64 / m.max(1) as f64,
    };
    // landing on the beat: each beat moves on quickly (in the first ~40 % of it) and holds
    let beats = if r.punch && r.move_beats >= 2.0 { b.floor() + ease_out((frac(b) / 0.4).min(1.0)) } else { b };
    let ph = beats / r.move_beats.max(0.25) + ph0;
    let a = TAU * ph;
    // (sizes reach past the floor's edges: the beams carry on up the walls, `AutoDj::surface`)
    let s = r.size * 0.75;
    let (mut du, dv, fan) = match r.movement {
        Movement::Still | Movement::Step => (0.0, 0.0, 1.0),
        Movement::Circle => (s * a.cos() as f32, s * a.sin() as f32, 1.0),
        Movement::Eight => (s * a.sin() as f32, s * 0.6 * (2.0 * a).sin() as f32, 1.0),
        Movement::Sweep => (s * 1.4 * a.sin() as f32, 0.0, 1.0),
        Movement::Nod | Movement::Wave => (0.0, s * 1.2 * a.sin() as f32, 1.0),
        Movement::Ballyhoo => (s * 1.4 * a.sin() as f32, s * 1.1 * (1.5 * a + 0.7).sin() as f32, 1.0),
        Movement::Swing => (s * 1.7 * a.sin() as f32, -s * 0.35 * a.cos().abs() as f32, 1.0),
        Movement::Breathe => (0.0, 0.0, (0.25 + 0.75 * (0.5 - 0.5 * a.cos())) as f32),
        Movement::Path => {
            let (x, y) = path_point(&r.path, ph);
            (s * 1.2 * x, s * 1.2 * y, 1.0)
        }
        // up from where it points, across the room and up the front wall (`v` above 1), then back down
        Movement::FlyOut => (0.0, s * 2.5 * (0.5 - 0.5 * a.cos()) as f32, 1.0),
        Movement::Hits => {
            // four big positions, one each `move_beats`: a quick move at the start of each, then hold
            const FANS: [f32; 4] = [1.0, -1.0, 0.15, 1.45];
            const DEEP: [f32; 4] = [0.0, 0.35, 0.8, -0.3];
            let x = b / r.move_beats.max(0.25);
            let k = x.floor() as i64;
            let t = ease_out(((x - x.floor()) / 0.35).min(1.0) as f64) as f32;
            let at = |k: i64| k.rem_euclid(4) as usize;
            let (f0, f1) = (FANS[at(k - 1)], FANS[at(k)]);
            let (d0, d1) = (DEEP[at(k - 1)], DEEP[at(k)]);
            let fan = f0 + (f1 - f0) * t;
            (0.0, s * 1.1 * (d0 + (d1 - d0) * t), fan)
        }
        Movement::Zigzag => {
            // across and back once a round, two steps deeper and back
            let tri = 1.0 - 4.0 * (frac(ph) - 0.5).abs();
            let row = ((frac(ph) * 4.0).floor() as i32 - 1).clamp(-1, 1) as f32;
            (s * 1.2 * tri as f32, s * 0.6 * row, 1.0)
        }
        Movement::Around => {
            // round the room from the middle of the floor (its `Position::Centre`), the whole way at full size
            let (x, y) = path_point(&AROUND, ph);
            let k = 0.55 + 0.6 * s;
            (k * x, k * (y - 0.3), 1.0)
        }
        Movement::Spiral => {
            // circles opening out over two rounds and closing in over two, the fan drawn in as they close
            let grow = (0.5 - 0.5 * (a / 4.0).cos()) as f32;
            let rad = s * (0.25 + 0.85 * grow);
            (rad * a.cos() as f32, rad * a.sin() as f32, 0.35 + 0.65 * grow)
        }
        Movement::Flower => {
            // four petals: out and back through the middle
            let r = (2.0 * a).cos();
            (s * 1.15 * (r * a.cos()) as f32, s * 1.15 * (r * a.sin()) as f32, 1.0)
        }
        Movement::Bounce => {
            // two hops a round, landing sharply, drifting across and back over two rounds
            let hop = (std::f64::consts::PI * 2.0 * ph).sin().abs();
            (s * 0.9 * (a / 2.0).sin() as f32, s * (1.4 * hop - 0.35) as f32, 1.0)
        }
        Movement::Knot => (s * 1.2 * (3.0 * a).sin() as f32, s * 0.9 * (2.0 * a).sin() as f32, 1.0),
        Movement::Pendulum => {
            // head j swings 1 + j / 2m times a round, so they all line up again every 2m rounds
            let k = 1.0 + j as f64 / (2.0 * m.max(1) as f64);
            let a = TAU * beats / r.move_beats.max(0.25) * k;
            (s * 1.6 * a.sin() as f32, -s * 0.3 * a.cos().abs() as f32, 1.0)
        }
        Movement::Fall => {
            // lifted quickly to the far end (a fifth of the round), then falling slowly back towards the lights
            let x = frac(ph);
            let y = if x < 0.2 { ease_out(x / 0.2) } else { 1.0 - (x - 0.2) / 0.8 };
            let y = y * y * (3.0 - 2.0 * y);
            (0.0, s * (2.3 * y - 0.8) as f32, 1.0)
        }
        Movement::Wander => {
            // a wobbly loop, each head its own (its own size, phase and way round), never stopping
            let p = j as f64 * 1.7 + 0.3;
            let turn = if j % 2 == 1 { -1.0 } else { 1.0 };
            let rad = 1.0 + 0.3 * (3.0 * a + p).sin() + 0.2 * (5.0 * a + 2.0 * p).sin();
            let ang = turn * a + p;
            (s * (0.9 * rad * ang.cos()) as f32, s * (0.7 * rad * ang.sin()) as f32, 1.0)
        }
        Movement::Dive => {
            // climbing for most of the round, then a fast drop over its last eighth, landing near the lights
            let x = frac(ph);
            let y = if x < 0.875 { smooth(x / 0.875) } else { 1.0 - ease_out((x - 0.875) / 0.125) };
            (s * 0.35 * (a / 2.0).sin() as f32, s * (1.7 * y - 0.65) as f32, 1.0)
        }
        Movement::Twist => {
            // along a line through where it points, the line turning half way round every four rounds
            let along = s as f64 * 1.35 * a.sin();
            let turn = a / 8.0;
            ((along * turn.cos()) as f32, (0.85 * along * turn.sin()) as f32, 1.0)
        }
        Movement::Bump => {
            // a kick away on every beat, settling back, over a slow sweep across (one round)
            let kick = (-4.5 * frac(b)).exp();
            (s * 0.9 * a.sin() as f32, s * (1.1 * kick - 0.3) as f32, 1.0)
        }
        Movement::Spokes => {
            // three wedges a round: out along a spoke, across to the next and back in; the next round the three between,
            // so two rounds weave the whole web of six
            let x = frac(ph) * 3.0;
            let w = x.floor();
            let t = x - w;
            let base = TAU * w / 3.0 + TAU / 6.0 * ph.floor().rem_euclid(2.0);
            let (rad, ang) = if t < 0.4 {
                (smooth(t / 0.4), base)
            } else if t < 0.6 {
                (1.0, base + TAU / 6.0 * smooth((t - 0.4) / 0.2))
            } else {
                (1.0 - smooth((t - 0.6) / 0.4), base + TAU / 6.0)
            };
            let rad = s as f64 * 1.25 * rad;
            ((rad * ang.cos()) as f32, (0.85 * rad * ang.sin()) as f32, 1.0)
        }
        Movement::Star => {
            // a five-pointed star in one line: from point to point, every second one, the first towards the far end
            let x = frac(ph) * 5.0;
            let k = x.floor();
            let t = x - k;
            let t = 0.75 * t + 0.25 * smooth(t);
            let pt = |k: f64| {
                let ang = TAU * 0.25 + TAU * 2.0 * k / 5.0;
                (ang.cos(), ang.sin())
            };
            let ((x0, y0), (x1, y1)) = (pt(k), pt(k + 1.0));
            (s * 1.25 * (x0 + (x1 - x0) * t) as f32, s * 1.05 * (y0 + (y1 - y0) * t) as f32, 1.0)
        }
        Movement::Heart => {
            // the heart curve, its point towards the lights
            let x = a.sin().powi(3);
            let y = (13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos()) / 16.0;
            (s * 1.3 * x as f32, s * 1.15 * (y + 0.15) as f32, 1.0)
        }
        Movement::Snowflake => {
            // six thin arms with little branches near their ends, the flake turning a 24th a round
            let arms = (3.0 * a).cos().abs();
            let rad = 0.18 + 0.82 * arms.powi(5) + 0.3 * (9.0 * a).cos().abs().powi(6) * arms * arms;
            let ang = a + TAU * ph / 24.0;
            let rad = s as f64 * 1.15 * rad;
            ((rad * ang.cos()) as f32, (0.95 * rad * ang.sin()) as f32, 1.0)
        }
        Movement::Leaf => {
            // lifted to the far end (the first 15 % of the round), then drifting back down swinging side to side three
            // times, a little higher at the end of each swing
            let x = frac(ph);
            let y = if x < 0.15 { ease_out(x / 0.15) } else { 1.0 - smooth((x - 0.15) / 0.85) };
            let sway = (3.0 * a).sin();
            (s * 1.05 * sway as f32, s * (2.1 * y - 0.75 + 0.2 * sway * sway) as f32, 1.0)
        }
        Movement::Gust => {
            // blown to one side in a fifth of the round, settling back over the rest, swirling; the next from the other side
            let x = frac(ph);
            let dir = if (ph.floor() as i64).rem_euclid(2) == 0 { 1.0 } else { -1.0 };
            let push = if x < 0.2 { ease_out(x / 0.2) } else { 1.0 - smooth((x - 0.2) / 0.8) };
            let swirl = (3.0 * a + j as f64).sin() * (0.3 + push);
            (s * 1.5 * (dir * push) as f32, s * 0.28 * swirl as f32, 1.0)
        }
        Movement::Flutter => {
            // a loop of its own for each head, with a flap of the wings every beat on it
            let p = j as f64 * 2.3 + 0.7;
            let x = 0.85 * (a + p).sin() + 0.2 * (3.0 * a + p).sin();
            let y = 0.6 * (2.0 * a + 1.3 * p).sin() + 0.14 * (TAU * b).sin();
            (s * x as f32, s * y as f32, 1.0)
        }
        Movement::Volley => {
            // across and back at an even speed, hopping twice each way; the beams drawn together onto the ball
            let tri = 2.0 / std::f64::consts::PI * a.sin().asin();
            let hop = (2.0 * a).sin().abs();
            (s * 1.5 * tri as f32, s * (1.25 * hop - 0.35) as f32, 0.2)
        }
        Movement::Rocket => {
            // launch (a quarter of the round, faster and faster), the burst (the beams flung apart, falling slowly), then
            // gathering near the lights again
            let x = frac(ph);
            let (y, open) = if x < 0.25 {
                let t = x / 0.25;
                (-0.45 + 1.9 * t * t, 0.0)
            } else if x < 0.75 {
                let t = (x - 0.25) / 0.5;
                (1.45 - 1.65 * smooth(t), ease_out((t / 0.2).min(1.0)))
            } else {
                let t = (x - 0.75) / 0.25;
                (-0.2 - 0.25 * smooth(t), 1.0 - smooth(t))
            };
            let open = open as f32;
            (s * 0.9 * across(j, m) * open, s * y as f32, 0.15 + 1.45 * open)
        }
        Movement::Orbit => {
            // head j of m on orbit j round one middle (the beams' fan drawn in to it), the inner ones faster, in steps of
            // half a round so they line up again
            let k = (j + 1) as f64 / m.max(1) as f64;
            let rad = 0.3 + 0.8 * k;
            let speed = ((1.1 / rad).powf(1.5) * 2.0).round() / 2.0;
            let ang = TAU * beats / r.move_beats.max(0.25) * speed + j as f64 * 2.1;
            (s * 1.2 * (rad * ang.cos()) as f32, s * 0.9 * (rad * ang.sin()) as f32, 0.0)
        }
        Movement::Pinwheel => {
            // the beams spaced evenly round one circle, spinning, sparking out and in four times a round
            let a0 = TAU * beats / r.move_beats.max(0.25);
            let ang = a0 + TAU * j as f64 / m.max(1) as f64;
            let rad = 0.8 + 0.2 * (4.0 * a0).sin();
            (s * 1.1 * (rad * ang.cos()) as f32, s * 0.9 * (rad * ang.sin()) as f32, 0.0)
        }
        Movement::Hop => {
            // eight hops a round, zigzagging across the floor and back: each a jump (further away in the air) over the
            // first 70 % of its time, then a moment sitting
            const SPOTS: [[f32; 2]; 8] = [[-0.9, -0.2], [-0.45, 0.35], [0.0, -0.2], [0.45, 0.35], [0.9, -0.2], [0.45, 0.35], [0.0, -0.2], [-0.45, 0.35]];
            let x = frac(ph) * 8.0;
            let k = x.floor() as usize;
            let g = smooth(((x - k as f64) / 0.7).min(1.0)) as f32;
            let (p0, p1) = (SPOTS[k % 8], SPOTS[(k + 1) % 8]);
            let jump = (std::f32::consts::PI * g).sin();
            (s * 1.3 * (p0[0] + (p1[0] - p0[0]) * g), s * (1.2 * (p0[1] + (p1[1] - p0[1]) * g) + 0.35 * jump), 1.0)
        }
        Movement::Hula => (s * (1.15 * a.sin() + 0.25 * (4.0 * a).cos()) as f32, s * 0.3 * (4.0 * a).sin() as f32, 1.0),
        Movement::Strut => {
            // up to the far corner, down to the near one on the other side, each a quick move and a hold; a sway on the beat
            let x = frac(ph) * 2.0;
            let k = x.floor();
            let t = ease_out(((x - k) / 0.3).min(1.0));
            let (up, down) = ((1.0, 1.0), (-0.75, -0.35));
            let ((u0, v0), (u1, v1)) = if k < 1.0 { (down, up) } else { (up, down) };
            let sway = 0.1 * (TAU * b).sin();
            (s * 1.2 * (u0 + (u1 - u0) * t + sway) as f32, s * 1.1 * (v0 + (v1 - v0) * t) as f32, 1.0)
        }
        Movement::Rise => {
            // drifting away from the lights for most of the round with a wobble, then quickly back
            let x = frac(ph);
            let y = if x < 0.8 { smooth(x / 0.8) } else { 1.0 - ease_out((x - 0.8) / 0.2) };
            let wobble = (5.0 * a + j as f64 * 1.9).sin();
            (s * 0.3 * wobble as f32, s * (2.0 * y - 0.7) as f32, 1.0)
        }
        Movement::Warp => {
            // out from the middle faster and faster along a line of its own (a new one every round), then back
            let x = frac(ph);
            let ang = TAU * rand01(ph.floor() as i64, j, 0x3a7f);
            let rad = if x < 0.75 { (x / 0.75).powi(3) } else { 1.0 - smooth((x - 0.75) / 0.25) };
            let rad = s as f64 * 1.7 * rad;
            ((rad * ang.cos()) as f32, (0.9 * rad * ang.sin()) as f32, 0.15)
        }
        Movement::Arrow => {
            // in from its side to the middle fast, quivering where it lands, then drawn back out slowly; the beams all
            // aim at one middle
            let x = frac(ph);
            let (o, quiver) = if x < 0.15 {
                let t = x / 0.15;
                (1.0 - t * t, 0.0)
            } else if x < 0.5 {
                let t = x - 0.15;
                (0.0, 0.12 * (-8.0 * t).exp() * (70.0 * t).sin())
            } else {
                (smooth((x - 0.5) / 0.5), 0.0)
            };
            let side = if m <= 1 { 1.0 } else { across(j, m) };
            (s * (1.5 * side * o as f32 + quiver as f32), s * (0.6 * o - 0.1) as f32, 0.0)
        }
    };
    if r.spread == Spread::Mirror && j % 2 == 1 {
        du = -du;
    }
    (du, dv, fan)
}

/// "Always moving": a slow drift round where head `j` of `m` points, for movements that would hold it still: none
/// (`Still`, a gentle figure eight over two of the look's rounds, the heads one after the other), between the jumps of
/// `Step` / `Hits` (a small sway), `Breathe`, which fans the heads round the middle one (a small sway, and the fan
/// reaches forward as it opens), and `FlyOut` (a sway). (du, dv) to add to the movement, `b` beats in.
pub fn drift(r: &Recipe, j: usize, m: usize, b: f64) -> (f32, f32) {
    // (a breathing fan also reaches forward as it opens)
    let breathe = || {
        let a = TAU * (b / r.move_beats.max(0.25) + if r.spread == Spread::Wave { j as f64 / m.max(1) as f64 } else { 0.0 });
        r.size * 0.75 * 0.4 * (0.5 - 0.5 * a.cos()) as f32
    };
    let (amount, beats, reach) = match r.movement {
        Movement::Still => (0.25, r.move_beats * 2.0, 0.0),
        Movement::Step => (0.15, r.move_beats * 2.0, 0.0),
        // (hits snap every beat or two anyway)
        Movement::Hits => (0.08, r.move_beats * 8.0, 0.0),
        Movement::Breathe => (0.15, r.move_beats * 2.0, breathe()),
        // (a fly-out goes past where some heads reach: swaying, a beam held at its edge slides along it)
        Movement::FlyOut => (0.12, r.move_beats, 0.0),
        _ => return (0.0, 0.0),
    };
    let a = TAU * (b / beats.clamp(4.0, 64.0) + j as f64 / m.max(1) as f64);
    let du = amount * a.sin() as f32;
    let dv = amount * 0.6 * (2.0 * a).sin() as f32 + reach;
    if r.spread == Spread::Mirror && j % 2 == 1 {
        (-du, dv)
    } else {
        (du, dv)
    }
}

/// "Always moving": steady light rolling slowly along the lights (a quarter dimmer to full and back over four bars), so
/// a steady look never sits flat. Multiplies light `i` of `n`'s level.
pub fn roll(i: usize, n: usize, b: f64) -> f32 {
    let w = 0.5 + 0.5 * (TAU * (b / 16.0 - i as f64 / n.max(1) as f64)).cos();
    (0.78 + 0.22 * w) as f32
}

/// `colour`, but with "always moving" the schemes that would hold the same colours the whole look (one colour, heads
/// and walls, three side by side) move on to the palette's next colour every `every` beats, gliding over the last beat
/// (`glide` false: snapping, for colour wheels).
#[allow(clippy::too_many_arguments)]
pub fn moving_colour(r: &Recipe, palette: &[[u8; 3]], idx: usize, n: usize, heads: bool, b: f64, seed: u64, every: f64, glide: bool) -> [f32; 3] {
    if every <= 0.0 || palette.len() < 2 || !matches!(r.scheme, Scheme::One | Scheme::Split | Scheme::Three | Scheme::Glitter) {
        return colour(r, palette, idx, n, heads, b, seed);
    }
    let x = b.max(0.0) / every;
    let k = x.floor() as u64;
    let now = colour(r, palette, idx, n, heads, b, seed.wrapping_add(k));
    let t = (frac(x) * every - (every - 1.0)).clamp(0.0, 1.0);
    if !glide || t <= 0.0 {
        return now;
    }
    let next = colour(r, palette, idx, n, heads, b, seed.wrapping_add(k + 1));
    let t = (t * t * (3.0 - 2.0 * t)) as f32;
    [now[0] + (next[0] - now[0]) * t, now[1] + (next[1] - now[1]) * t, now[2] + (next[2] - now[2]) * t]
}

/// A colour of the rainbow, `h` 0-1 round it.
fn rainbow(h: f64) -> [f32; 3] {
    let x = h.rem_euclid(1.0) * 6.0;
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0) as f32;
    [c((x - 3.0).abs() - 1.0), c(2.0 - (x - 2.0).abs()), c(2.0 - (x - 4.0).abs())]
}

/// The colour of light `idx` of `n` in its group (`heads`: the moving heads' group) for `scheme` over `palette`,
/// `b` beats in (for a colour wheel, the start of its bar).
pub fn colour(r: &Recipe, palette: &[[u8; 3]], idx: usize, n: usize, heads: bool, b: f64, seed: u64) -> [f32; 3] {
    let len = palette.len().max(1);
    let col = |k: usize| palette.get(k % len).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]).unwrap_or([255.0; 3]);
    let k0 = (seed % len as u64) as usize;
    let beats = r.colour_beats.max(0.25);
    match r.scheme {
        Scheme::One => col(k0),
        Scheme::Two => {
            // the heads and the walls interleave; the two swap every two bars
            let swap = ((b / 8.0).floor() as i64).rem_euclid(2) as usize;
            col(k0 + (idx + swap + usize::from(!heads)) % 2)
        }
        Scheme::Three => col(k0 + (idx + usize::from(!heads)) % len.min(3)),
        Scheme::Split => col(k0 + usize::from(!heads)),
        Scheme::Chase => col(k0 + idx + (b / beats).floor().max(0.0) as usize),
        Scheme::Snap => col(k0 + (b / beats).floor().max(0.0) as usize),
        Scheme::Rainbow => rainbow(b / 16.0 - idx as f64 / n.max(1) as f64 - if heads { 0.5 } else { 0.0 }),
        Scheme::Blend => {
            // along the lights from one colour to the next (most of the palette across the row), drifting one colour on
            // every four colour changes; the walls half a colour on from the heads
            let along = idx as f64 / n.max(1) as f64 * (len as f64 * 0.75).max(1.0);
            let x = k0 as f64 + along + b / (beats * 4.0) + if heads { 0.0 } else { 0.5 };
            let k = x.floor().max(0.0) as usize;
            let t = frac(x);
            let t = (t * t * (3.0 - 2.0 * t)) as f32;
            let (a, c) = (col(k), col(k + 1));
            [a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t, a[2] + (c[2] - a[2]) * t]
        }
        Scheme::Fire => {
            // each light flickering between the palette's colours, three times a beat, smoothly
            let t = b.max(0.0) * 3.0;
            let k = t.floor() as i64;
            let me = idx + if heads { 0 } else { 97 };
            let v = rand01(k, me, seed) + (rand01(k + 1, me, seed) - rand01(k, me, seed)) * smooth(frac(t));
            let x = v * (len - 1).max(1) as f64;
            let (a, c) = (col(x.floor() as usize), col((x.floor() as usize + 1).min(len - 1)));
            let t = frac(x) as f32;
            [a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t, a[2] + (c[2] - a[2]) * t]
        }
        Scheme::Flip => col(k0 + ((b / beats).floor().max(0.0) as usize + usize::from(!heads)) % 2),
        Scheme::Sides => {
            let swap = ((b / 8.0).floor() as i64).rem_euclid(2) as usize;
            col(k0 + (usize::from(2 * idx >= n) + swap) % 2)
        }
        Scheme::Mono if heads => [255.0, 255.0, 255.0],
        Scheme::Mono => col(k0),
        Scheme::Blacklight => BLACKLIGHT,
        Scheme::Glitter => {
            // a white glint on about one light in ten each quarter beat
            let glint = rand01((b.max(0.0) * 4.0).floor() as i64, idx + if heads { 0 } else { 97 }, seed ^ 0x611) < 0.1;
            if glint {
                [255.0; 3]
            } else {
                col(k0 + usize::from(!heads))
            }
        }
        Scheme::Confetti => {
            let step = (b / beats).floor().max(0.0) as i64;
            col(k0 + (rand01(step, idx + if heads { 0 } else { 97 }, seed ^ 0xc0f) * len as f64) as usize)
        }
    }
}

/// The colour of the Blacklight scheme: deep violet, which lights with UV LEDs make with them (`super_override::led_mix`).
pub const BLACKLIGHT: [f32; 3] = [70.0, 0.0, 255.0];

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A colour from hue `h` (0-1 round the colour wheel), saturation `s` and brightness `v` (0-1).
pub fn hsv(h: f64, s: f64, v: f64) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let q = |a: f64| ((a + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [q(r), q(g), q(b)]
}

/// Ways of choosing colours that go together round the colour wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Harmony {
    /// Opposite colours.
    Opposite,
    /// Three colours a third of the way round from each other.
    Triad,
    /// Neighbours on the wheel (a warm or a cool look).
    Neighbours,
    /// One colour and the two either side of its opposite.
    SplitOpposite,
    /// Four colours a quarter round from each other.
    Square,
    /// Soft pastel neighbours of a triad, with white.
    Pastel,
    /// One colour, a lighter tint of it and white.
    Tints,
}

impl Harmony {
    pub const ALL: [Harmony; 7] = [Harmony::Opposite, Harmony::Triad, Harmony::Neighbours, Harmony::SplitOpposite, Harmony::Square, Harmony::Pastel, Harmony::Tints];
}

/// Colours that go together, built round hue `h` (0-1); `twist` (0-1) varies them a little (which neighbours, a white).
pub fn harmony(kind: Harmony, h: f64, twist: f64) -> Vec<[u8; 3]> {
    let full = |d: f64| hsv(h + d, 1.0, 1.0);
    let white = [255, 255, 255];
    match kind {
        Harmony::Opposite if twist < 0.5 => vec![full(0.0), full(0.5)],
        Harmony::Opposite => vec![full(0.0), full(0.5), white],
        Harmony::Triad => vec![full(0.0), full(1.0 / 3.0), full(2.0 / 3.0)],
        Harmony::Neighbours => {
            let step = 1.0 / 12.0 + twist / 24.0;
            vec![full(-step), full(0.0), full(step), full(2.0 * step)]
        }
        Harmony::SplitOpposite => vec![full(0.0), full(5.0 / 12.0), full(7.0 / 12.0)],
        Harmony::Square => vec![full(0.0), full(0.25), full(0.5), full(0.75)],
        Harmony::Pastel => vec![hsv(h, 0.45, 1.0), hsv(h + 1.0 / 3.0, 0.45, 1.0), hsv(h + 2.0 / 3.0, 0.45, 1.0), white],
        Harmony::Tints => vec![full(0.0), hsv(h, 0.4, 1.0), if twist < 0.5 { white } else { full(0.5) }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chases_go_through_every_light_in_their_order() {
        for order in [Order::LeftRight, Order::RightLeft, Order::Bounce, Order::OutIn, Order::InOut, Order::Random] {
            let n = 5;
            let mut lit = [false; 5];
            for step in 0..40 {
                for (i, l) in lit.iter_mut().enumerate() {
                    if chase_on(order, i, n, step, 7) {
                        *l = true;
                    }
                }
            }
            if order != Order::Random {
                assert!(lit.iter().all(|l| *l), "{order:?} misses a light");
            }
        }
        // left to right: one light a step, moving right
        assert!(chase_on(Order::LeftRight, 0, 4, 0, 0) && chase_on(Order::LeftRight, 1, 4, 1, 0));
        assert!(chase_on(Order::RightLeft, 3, 4, 0, 0));
        // from the outside in: both ends first
        assert!(chase_on(Order::OutIn, 0, 4, 0, 0) && chase_on(Order::OutIn, 3, 4, 0, 0) && chase_on(Order::OutIn, 1, 4, 1, 0));
    }

    #[test]
    fn colour_schemes_spread_the_palette() {
        let pal = [[255, 0, 0], [0, 0, 255], [0, 255, 0]];
        let r = |scheme| Recipe { scheme, ..Recipe::default() };
        // one colour: the same everywhere
        let one: Vec<[f32; 3]> = (0..4).map(|i| colour(&r(Scheme::One), &pal, i, 4, true, 0.0, 0)).collect();
        assert!(one.windows(2).all(|w| w[0] == w[1]));
        // two: neighbours differ
        let two: Vec<[f32; 3]> = (0..4).map(|i| colour(&r(Scheme::Two), &pal, i, 4, true, 0.0, 0)).collect();
        assert!(two.windows(2).all(|w| w[0] != w[1]));
        // split: heads and walls differ
        assert_ne!(colour(&r(Scheme::Split), &pal, 0, 4, true, 0.0, 0), colour(&r(Scheme::Split), &pal, 0, 4, false, 0.0, 0));
        // snap: all change together on the beat
        let snap = Recipe { scheme: Scheme::Snap, colour_beats: 1.0, ..Recipe::default() };
        assert_ne!(colour(&snap, &pal, 0, 4, true, 0.2, 0), colour(&snap, &pal, 0, 4, true, 1.2, 0));
    }

    #[test]
    fn looks_are_designed_differently_each_time() {
        let mut seed = 99u64;
        let mut rng = move || {
            seed = mix64(seed.wrapping_add(1));
            seed
        };
        let mut recent: Vec<String> = Vec::new();
        let (mut last_t, mut last_s) = (None, None);
        let mut names = std::collections::BTreeSet::new();
        let mut schemes = std::collections::BTreeSet::new();
        for k in 0..30 {
            let cat = [Cat::Groove, Cat::Peak, Cat::Calm][k % 3];
            // the Auto DJ remembers its last five looks
            let last5: Vec<String> = recent.iter().rev().take(5).rev().cloned().collect();
            let b = Brief { cat, energy: 0.6, wild: 0.6, slow: false, motors: HeadSpeed::Fast, bpm: 128.0, recent: &last5, last_texture: last_t, last_scheme: last_s, ai: &[], taste: &Taste::default(), rig: Shape::of(4, 2), room: &[], live: &[], theme: None };
            let r = design(&b, &mut rng);
            assert!(!recent.iter().rev().take(2).any(|n| *n == r.name), "{} again", r.name);
            assert_ne!(Some(r.scheme), last_s, "the same colour scheme twice in a row");
            names.insert(r.name.clone());
            schemes.insert(format!("{:?}", r.scheme));
            last_t = Some(r.texture);
            last_s = Some(r.scheme);
            recent.push(r.name);
        }
        assert!(names.len() >= 12, "only {} different looks", names.len());
        assert!(schemes.len() >= 5, "only {} colour schemes", schemes.len());
    }

    #[test]
    fn the_ais_looks_for_the_song_come_first() {
        let mut seed = 5u64;
        let mut rng = move || {
            seed = mix64(seed.wrapping_add(1));
            seed
        };
        let ai = vec![(Cat::Peak, Recipe { name: "Neon heart".into(), movement: Movement::Path, path: vec![[0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]], ..Recipe::default() })];
        let mut used = 0;
        for _ in 0..40 {
            let b = Brief { cat: Cat::Drop, energy: 0.9, wild: 0.5, slow: false, motors: HeadSpeed::Fast, bpm: 128.0, recent: &[], last_texture: None, last_scheme: None, ai: &ai, taste: &Taste::default(), rig: Shape::of(4, 2), room: &[], live: &[], theme: None };
            if design(&b, &mut rng).name == "Neon heart" {
                used += 1;
            }
        }
        assert!((15..=35).contains(&used), "used {used} of 40");
        // its path is followed, smoothly round
        let (x0, y0) = path_point(&ai[0].1.path, 0.0);
        assert!((x0 - 0.0).abs() < 1e-5 && (y0 + 1.0).abs() < 1e-5);
        let (x, _) = path_point(&ai[0].1.path, 0.25);
        assert!((x - 1.0).abs() < 1e-5);
    }

    #[test]
    fn what_is_loved_comes_more_often_and_what_is_not_hardly_ever() {
        let mut taste = Taste::default();
        // the user loves Circle dance three times and doesn't want Sparkle storm three times
        let circle = Recipe { name: "Circle dance".into(), movement: Movement::Circle, scheme: Scheme::Three, texture: Texture::Move, ..Recipe::default() };
        let sparkle = Recipe { name: "Sparkle storm".into(), heads: Pattern::Sparkle, walls: Pattern::Sparkle, texture: Texture::Flash, ..Recipe::default() };
        for _ in 0..3 {
            taste.vote(&recipe_keys(&circle, &[[255, 0, 170]]), true);
            taste.vote(&recipe_keys(&sparkle, &[[255, 255, 255]]), false);
        }
        assert_eq!(taste.votes, 6);
        let (loved, not) = taste.summary();
        assert!(loved.contains(&"Circle dance".to_string()) && loved.contains(&"circles".to_string()), "{loved:?}");
        assert!(not.contains(&"Sparkle storm".to_string()), "{not:?}");
        assert!(taste.score("heads:sparkle") < -1.0 && taste.score("move:circle") > 1.0);
        let count = |taste: &Taste, cat: Cat, name: &str| {
            let mut seed = 11u64;
            let mut rng = move || {
                seed = mix64(seed.wrapping_add(1));
                seed
            };
            (0..1200)
                .filter(|_| {
                    let b = Brief { cat, energy: 0.8, wild: 0.6, slow: false, motors: HeadSpeed::Fast, bpm: 128.0, recent: &[], last_texture: None, last_scheme: None, ai: &[], taste, rig: Shape::of(4, 2), room: &[], live: &[], theme: None };
                    design(&b, &mut rng).name == name
                })
                .count()
        };
        let plain = Taste::default();
        let (before, after) = (count(&plain, Cat::Peak, "Circle dance"), count(&taste, Cat::Peak, "Circle dance"));
        assert!(after > before * 2, "loved: {before} -> {after} of 1200");
        let (before, after) = (count(&plain, Cat::Peak, "Sparkle storm"), count(&taste, Cat::Peak, "Sparkle storm"));
        assert!(after * 4 < before.max(1) * 1 + 4 && after < before, "not wanted: {before} -> {after} of 1200");
    }

    #[test]
    fn colours_have_hues() {
        assert_eq!(hue_key([255, 0, 0]), "hue:0");
        assert_eq!(hue_key([0, 255, 0]), "hue:4");
        assert_eq!(hue_key([0, 0, 255]), "hue:8");
        assert_eq!(hue_key([255, 0, 255]), "hue:10");
        assert_eq!(hue_key([255, 255, 255]), "hue:white");
        assert_eq!(friendly("hue:10"), "magentas");
    }

    /// Always moving: in every look every head keeps moving, the middle one of a fan breathing round it and heads
    /// between the jumps of a step too, never holding still for two beats.
    #[test]
    fn every_head_keeps_moving_in_every_look() {
        for t in TEMPLATES {
            for &mv in t.movements {
                for &spread in t.spreads {
                    for m in [1, 3, 4] {
                        let r = Recipe { movement: mv, spread, move_beats: t.move_beats[0], size: t.size.0, position: t.positions[0], ..Recipe::default() };
                        for j in 0..m {
                            let at = |b: f64| {
                                let (_, u0, v0) = home(r.position, j, m, 7, (b / r.move_beats).floor() as i64);
                                let (du, dv, fan) = movement(&r, j, m, b);
                                let (xu, xv) = drift(&r, j, m, b);
                                (u0 * fan + du + xu, v0 + dv + xv)
                            };
                            for k in 0..128 {
                                let b0 = k as f64 * 0.5;
                                let p0 = at(b0);
                                let far = (1..=16).map(|s| at(b0 + s as f64 / 8.0)).map(|p| (p.0 - p0.0).hypot(p.1 - p0.1)).fold(0.0, f32::max);
                                assert!(far > 0.03, "{}: {mv:?} {spread:?} head {j} of {m} still for two beats at beat {b0}", t.name);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Always moving: one colour (heads and walls, three side by side) moves on through the palette, gliding on LEDs.
    #[test]
    fn colours_that_would_hold_move_on() {
        let pal = [[255, 0, 0], [0, 0, 255], [0, 255, 0]];
        let r = Recipe { scheme: Scheme::One, ..Recipe::default() };
        let seen: std::collections::BTreeSet<[u8; 3]> =
            (0..48).map(|b| moving_colour(&r, &pal, 0, 4, true, b as f64, 0, 16.0, true)).map(|c| [c[0] as u8, c[1] as u8, c[2] as u8]).collect();
        assert!(pal.iter().all(|c| seen.contains(c)), "every colour comes: {seen:?}");
        // gliding over the last beat: half way through it a colour between
        let mid = moving_colour(&r, &pal, 0, 4, true, 15.5, 0, 16.0, true);
        assert!(mid[0] > 50.0 && mid[2] > 50.0, "{mid:?}");
        assert_eq!(moving_colour(&r, &pal, 0, 4, true, 15.5, 0, 16.0, false), [255.0, 0.0, 0.0], "a wheel snaps");
        // off: the same colour all look
        assert!((0..48).all(|b| moving_colour(&r, &pal, 0, 4, true, b as f64, 0, 0.0, true) == [255.0, 0.0, 0.0]));
    }

    #[test]
    fn the_new_patterns_and_schemes() {
        let n = 5;
        let lit = |p: Pattern, order: Order, step: f64| (0..n).filter(|&i| level(p, order, i, n, step + 0.5, 1.0, 3) > 0.5).count();
        // stacking up: one more light each step, then all dark
        assert_eq!((0..=n).map(|k| lit(Pattern::Stack, Order::LeftRight, k as f64)).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 5]);
        // halves: the left two, then the right two (the middle one half on)
        let left = |step: f64| (0..2).all(|i| level(Pattern::Halves, Order::LeftRight, i, n, step, 1.0, 0) > 0.5);
        let right = |step: f64| (3..5).all(|i| level(Pattern::Halves, Order::LeftRight, i, n, step, 1.0, 0) > 0.5);
        assert!(left(0.1) && !right(0.1) && right(1.1) && !left(1.1));
        // the gate's rhythm on half beats
        let gate: Vec<bool> = (0..8).map(|k| level(Pattern::Gate, Order::LeftRight, 0, n, k as f64 / 2.0 + 0.05, 1.0, 0) > 0.5).collect();
        assert_eq!(gate, vec![true, false, true, true, false, true, false, true]);
        // a comet's tail: the light it just left still glows, less than the head
        let head = level(Pattern::Comet, Order::LeftRight, 2, n, 2.1, 1.0, 0);
        let tail = level(Pattern::Comet, Order::LeftRight, 1, n, 2.1, 1.0, 0);
        assert!(head > tail && tail > 0.2, "{head} {tail}");
        // the swell rises into the beat; the off-beat flash is between beats
        assert!(level(Pattern::Swell, Order::LeftRight, 0, n, 0.9, 1.0, 0) > level(Pattern::Swell, Order::LeftRight, 0, n, 0.4, 1.0, 0));
        assert!(level(Pattern::Offbeat, Order::LeftRight, 0, n, 0.52, 1.0, 0) > 0.85 && level(Pattern::Offbeat, Order::LeftRight, 0, n, 0.02, 1.0, 0) < 0.2);

        let pal = [[255, 0, 0], [0, 0, 255]];
        let r = |scheme| Recipe { scheme, colour_beats: 1.0, ..Recipe::default() };
        // sides: the left half one colour, the right half the other
        assert_ne!(colour(&r(Scheme::Sides), &pal, 0, 4, true, 0.0, 0), colour(&r(Scheme::Sides), &pal, 3, 4, true, 0.0, 0));
        assert_eq!(colour(&r(Scheme::Sides), &pal, 0, 4, true, 0.0, 0), colour(&r(Scheme::Sides), &pal, 1, 4, true, 0.0, 0));
        // flip: heads and walls swap on each change
        let (h0, w0) = (colour(&r(Scheme::Flip), &pal, 0, 4, true, 0.2, 0), colour(&r(Scheme::Flip), &pal, 0, 4, false, 0.2, 0));
        assert!(h0 != w0 && colour(&r(Scheme::Flip), &pal, 0, 4, true, 1.2, 0) == w0);
        // mono: white beams over a colour
        assert_eq!(colour(&r(Scheme::Mono), &pal, 0, 4, true, 0.0, 0), [255.0; 3]);
        assert_ne!(colour(&r(Scheme::Mono), &pal, 0, 4, false, 0.0, 0), [255.0; 3]);
        // fire flickers between its colours, never outside them
        let fire = [[255, 30, 0], [255, 160, 10]];
        let seen: Vec<[f32; 3]> = (0..40).map(|k| colour(&r(Scheme::Fire), &fire, 1, 4, false, k as f64 * 0.13, 5)).collect();
        assert!(seen.iter().all(|c| c[0] == 255.0 && (30.0..=160.0).contains(&c[1])), "{seen:?}");
        assert!(seen.windows(2).any(|w| w[0] != w[1]), "it flickers");
    }

    #[test]
    fn the_club_parts() {
        let n = 5;
        let lv = |p: Pattern, order: Order, i: usize, b: f64| level(p, order, i, n, b, 1.0, 0);
        // a ripple starts in the middle and reaches the ends later in the beat; edges first with out_in
        assert!(lv(Pattern::Ripple, Order::InOut, 2, 0.02) > 0.8 && lv(Pattern::Ripple, Order::InOut, 0, 0.02) < 0.1);
        assert!(lv(Pattern::Ripple, Order::InOut, 0, 0.58) > 0.8);
        assert!(lv(Pattern::Ripple, Order::OutIn, 0, 0.02) > 0.8 && lv(Pattern::Ripple, Order::OutIn, 2, 0.02) < 0.1);
        assert!(lv(Pattern::Ripple, Order::LeftRight, 0, 0.02) > 0.8 && lv(Pattern::Ripple, Order::LeftRight, 4, 0.02) < 0.1);
        // a drum roll: flashes a step 1, 1, 2, 4 (count the rises)
        let flashes = |step: i64| {
            let xs: Vec<f32> = (0..200).map(|k| lv(Pattern::Roll, Order::LeftRight, 0, step as f64 + k as f64 / 200.0)).collect();
            xs.windows(2).filter(|w| w[1] > w[0] + 0.2).count() + 1
        };
        assert_eq!((0..4).map(flashes).collect::<Vec<_>>(), vec![1, 1, 2, 4]);
        // the one of the bar hits hardest
        assert!(lv(Pattern::Accent, Order::LeftRight, 0, 0.01) > 0.95 && lv(Pattern::Accent, Order::LeftRight, 0, 1.01) < 0.6);

        let r = |movement| Recipe { movement, move_beats: 8.0, size: 0.8, ..Recipe::default() };
        // a dive climbs slowly and drops in the last beat
        let dv = |b: f64| movement(&r(Movement::Dive), 0, 1, b).1;
        assert!(dv(3.0) > dv(1.0) && dv(6.9) > dv(3.0));
        assert!(dv(6.9) - dv(7.95) > 0.6, "{} {}", dv(6.9), dv(7.95));
        // a twister's line turns: sideways at first, deep later
        let tw = |b: f64| movement(&r(Movement::Twist), 0, 1, b);
        assert!(tw(2.0).0.abs() > 0.5 && tw(2.0).1.abs() < 0.2);
        let deep = (0..32).map(|k| tw(14.0 + k as f64 * 0.25).1.abs()).fold(0.0, f32::max);
        assert!(deep > 0.5, "{deep}");
        // a bump kicks out on every beat
        let bump = |b: f64| movement(&r(Movement::Bump), 0, 1, b).1;
        assert!((0..8).all(|k| bump(k as f64 + 0.02) > bump(k as f64 + 0.6) + 0.4));
    }

    /// The club looks are chosen for the lights in the room: wall lights alone get the flash and colour ones, hanging
    /// heads hardly ever go up the walls, gobo looks come with gobos, dives need the floor.
    #[test]
    fn club_looks_suit_the_rig() {
        let count = |rig: Shape, names: &[&str]| {
            let mut seed = 5u64;
            let mut rng = move || {
                seed = mix64(seed.wrapping_add(1));
                seed
            };
            (0..1200)
                .filter(|k| {
                    let cat = [Cat::Groove, Cat::Peak, Cat::Drop][k % 3];
                    let b = Brief { cat, energy: 0.8, wild: 0.6, slow: false, motors: HeadSpeed::Fast, bpm: 128.0, recent: &[], last_texture: None, last_scheme: None, ai: &[], taste: &Taste::default(), rig, room: &[], live: &[], theme: None };
                    names.contains(&design(&b, &mut rng).name.as_str())
                })
                .count()
        };
        let moving = ["Warehouse", "Laser grid", "Dive bomb", "Hands up", "Twister", "Big room", "Crowd surf"];
        let flashy = ["Four on the floor", "Shockwave", "Hardstyle", "Bass bounce", "Confetti cannon", "Neon rush", "Acid house"];
        let pars = Shape::of(0, 6);
        let (m, f) = (count(pars, &moving), count(pars, &flashy));
        assert!(m * 8 < f, "wall lights only: {m} moving looks vs {f} flash / colour ones");
        let fit = |name: &str, rig: Shape| rig_fit(TEMPLATES.iter().find(|t| t.name == name).unwrap(), &rig);
        let full = Shape::of(4, 4);
        let mut hanging = full;
        hanging.hanging = 4;
        assert!(fit("Hands up", hanging) * 3.0 < fit("Hands up", full));
        let mut plain = full;
        (plain.gobos, plain.prisms) = (false, false);
        for name in ["Kaleidoscope", "VIP gold", "Disco inferno"] {
            assert!(fit(name, plain) < fit(name, full), "{name}");
        }
        let mut no_floor = full;
        no_floor.floor = 0.1;
        assert!(fit("Dive bomb", no_floor) * 2.0 < fit("Dive bomb", full));
        let mut fog = full;
        fog.fog = true;
        assert!(fit("Warehouse", fog) > fit("Warehouse", full));
        // a shockwave needs a few lights to ripple across
        assert!(fit("Shockwave", Shape::of(1, 1)) < fit("Shockwave", full) * 0.5);
    }

    /// The effects come up in a set: with lasers and machines in the room most of the new looks play within a while,
    /// and laser looks are picked more often than without lasers.
    #[test]
    fn the_effects_come_up_in_a_set() {
        let mut seed = 21u64;
        let mut rng = move || {
            seed = mix64(seed.wrapping_add(1));
            seed
        };
        let mut rig = Shape::of(4, 3);
        rig.lasers = 2;
        rig.fog = true;
        rig.party = true;
        let count = |rig: Shape, rng: &mut dyn FnMut() -> u64| {
            let mut names = BTreeMap::<String, usize>::new();
            let mut recent: Vec<String> = Vec::new();
            for k in 0..1500 {
                let cat = [Cat::Calm, Cat::Groove, Cat::Peak, Cat::Drop, Cat::Breakdown, Cat::Groove][k % 6];
                let last5: Vec<String> = recent.iter().rev().take(5).rev().cloned().collect();
                let b = Brief { cat, energy: 0.6, wild: 0.6, slow: false, motors: HeadSpeed::Fast, bpm: 126.0, recent: &last5, last_texture: None, last_scheme: None, ai: &[], taste: &Taste::default(), rig, room: &[], live: &[], theme: None };
                let r = design(&b, rng);
                if rig.lasers > 0 && r.name == "Laser storm" {
                    assert_ne!(r.lasers, LaserUse::Off);
                }
                *names.entry(r.name.clone()).or_default() += 1;
                recent.push(r.name);
            }
            names
        };
        let with = count(rig, &mut rng);
        // (the party themes' own looks play only in a theme)
        let general = || TEMPLATES.iter().filter(|t| !t.themed);
        assert!(general().all(|t| with.contains_key(t.name)), "never played: {:?}", general().filter(|t| !with.contains_key(t.name)).map(|t| t.name).collect::<Vec<_>>());
        assert!(TEMPLATES.iter().filter(|t| t.themed).all(|t| !with.contains_key(t.name)), "a theme's own look played without the theme");
        let without = count(Shape::of(4, 3), &mut rng);
        let lasers = |m: &BTreeMap<String, usize>| ["Laser storm", "Laser sky", "Meteor shower", "Aurora"].iter().map(|n| m.get(*n).copied().unwrap_or(0)).sum::<usize>();
        assert!(lasers(&with) > lasers(&without), "{} vs {}", lasers(&with), lasers(&without));
    }

    /// The party parts do what they say: a countdown loses a light each step and flashes, blossoms open in order,
    /// the hop skips every other light, balloons pop, candles never go out.
    #[test]
    fn the_party_patterns_do_what_they_say() {
        let lv = |p: Pattern, i: usize, n: usize, b: f64| level(p, Order::LeftRight, i, n, b, 1.0, 3);
        for p in [Pattern::Candle, Pattern::Countdown, Pattern::Firework, Pattern::Embers, Pattern::Balloon, Pattern::Morse, Pattern::Bloom, Pattern::Hop] {
            for k in 0..400 {
                let l = lv(p, k % 5, 5, k as f64 * 0.037);
                assert!((0.0..=1.0).contains(&l), "{p:?} {l}");
            }
        }
        // countdown over 4 lights: 4, 3, 2, 1 on, then all flash
        let on = |step: f64| (0..4).filter(|i| lv(Pattern::Countdown, *i, 4, step + 0.5) > 0.5).count();
        assert_eq!([on(0.0), on(1.0), on(2.0), on(3.0)], [4, 3, 2, 1]);
        assert!((0..4).all(|i| lv(Pattern::Countdown, i, 4, 4.02) > 0.9));
        // the hop lands on 0, 2, then 1, 3
        let lit = |step: f64| (0..4).max_by(|a, b| lv(Pattern::Hop, *a, 4, step + 0.05).total_cmp(&lv(Pattern::Hop, *b, 4, step + 0.05))).unwrap();
        assert_eq!([lit(0.0), lit(1.0), lit(2.0), lit(3.0)], [0, 2, 1, 3]);
        // blossoms open left to right
        assert!(lv(Pattern::Bloom, 0, 4, 1.4) > lv(Pattern::Bloom, 3, 4, 1.4) + 0.3);
        assert!((0..4).all(|i| lv(Pattern::Bloom, i, 4, 4.9) > 0.8));
        // a balloon grows and pops
        let xs: Vec<f32> = (0..400).map(|k| lv(Pattern::Balloon, 1, 3, k as f64 * 0.02)).collect();
        assert!(xs.iter().any(|l| *l == 1.0) && xs.iter().any(|l| *l == 0.0));
        // a candle wavers but stays lit
        let cs: Vec<f32> = (0..400).map(|k| lv(Pattern::Candle, 2, 3, k as f64 * 0.05)).collect();
        assert!(cs.iter().all(|l| *l > 0.15) && cs.iter().fold(0.0f32, |a, l| a.max(*l)) - cs.iter().fold(1.0f32, |a, l| a.min(*l)) > 0.2);
        // morse: on and off, crisp
        let ms: Vec<f32> = (0..200).map(|k| lv(Pattern::Morse, 0, 1, k as f64 * 0.1)).collect();
        assert!(ms.iter().all(|l| *l == 1.0 || *l < 0.05) && ms.iter().any(|l| *l == 1.0) && ms.iter().any(|l| *l < 0.05));
    }

    /// Glitter glints white over its colours now and then; confetti gives the lights the palette's colours, shuffled.
    #[test]
    fn glitter_and_confetti() {
        let pal = [[255, 0, 0], [0, 0, 255], [0, 255, 0]];
        let r = |s: Scheme| Recipe { scheme: s, colour_beats: 1.0, ..Recipe::default() };
        let g: Vec<[f32; 3]> = (0..400).map(|k| colour(&r(Scheme::Glitter), &pal, k % 6, 6, true, k as f64 * 0.13, 4)).collect();
        let white = g.iter().filter(|c| **c == [255.0; 3]).count();
        assert!((10..100).contains(&white), "{white} glints of 400");
        let c: std::collections::BTreeSet<[u8; 3]> =
            (0..60).map(|k| colour(&r(Scheme::Confetti), &pal, k % 6, 6, k % 2 == 0, k as f64 * 0.7, 4)).map(|c| [c[0] as u8, c[1] as u8, c[2] as u8]).collect();
        assert_eq!(c.len(), 3, "every colour of the palette: {c:?}");
        let at = |b: f64| (0..6).map(|i| colour(&r(Scheme::Confetti), &pal, i, 6, true, b, 4)).collect::<Vec<_>>();
        assert!((0..8).any(|k| at(k as f64) != at(k as f64 + 1.0)), "shuffled at each change");
    }

    /// The shapes the beams draw: the star reaches its five points, the heart is the same both sides, planets go
    /// round one middle (the inner ones faster), a Catherine wheel's beams are spaced round it, the beach ball has
    /// every beam on it.
    #[test]
    fn the_party_movements_draw_their_shapes() {
        let r = |mv: Movement| Recipe { movement: mv, move_beats: 8.0, size: 1.0, ..Recipe::default() };
        let at = |mv: Movement, j: usize, m: usize, b: f64| movement(&r(mv), j, m, b);
        let s = 0.75f32;
        for k in 0..5 {
            let (u, v, _) = at(Movement::Star, 0, 1, k as f64 * 8.0 / 5.0);
            let ang = TAU * 0.25 + TAU * 2.0 * k as f64 / 5.0;
            assert!((u - s * 1.25 * ang.cos() as f32).abs() < 1e-3 && (v - s * 1.05 * ang.sin() as f32).abs() < 1e-3, "star point {k}");
        }
        for k in 1..16 {
            let (u1, v1, _) = at(Movement::Heart, 0, 1, k as f64 * 0.25);
            let (u2, v2, _) = at(Movement::Heart, 0, 1, 8.0 - k as f64 * 0.25);
            assert!((u1 + u2).abs() < 1e-3 && (v1 - v2).abs() < 1e-3, "heart is symmetric");
        }
        // planets: all round one middle (no fan), the inner one more rounds
        let turns = |j: usize| {
            let mut last = None;
            let mut total = 0.0f64;
            for k in 0..=640 {
                let (u, v, fan) = at(Movement::Orbit, j, 3, k as f64 * 0.05);
                assert_eq!(fan, 0.0);
                let a = (v as f64).atan2(u as f64);
                if let Some(l) = last {
                    let mut d: f64 = a - l;
                    d = (d + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI;
                    total += d;
                }
                last = Some(a);
            }
            total.abs() / TAU
        };
        assert!(turns(0) > turns(2) * 1.5, "{} {}", turns(0), turns(2));
        // a Catherine wheel: 4 beams a quarter round apart
        let angles: Vec<f64> = (0..4).map(|j| {
            let (u, v, _) = at(Movement::Pinwheel, j, 4, 1.0);
            (v as f64 / 0.9).atan2(u as f64 / 1.1)
        }).collect();
        for w in angles.windows(2) {
            let d = (w[1] - w[0]).rem_euclid(TAU);
            assert!((d - TAU / 4.0).abs() < 1e-3, "{angles:?}");
        }
        // the beach ball: every beam drawn onto it, crossing the room
        let (_, _, fan) = at(Movement::Volley, 0, 4, 1.0);
        assert!(fan < 0.3);
        assert!((0..32).map(|k| at(Movement::Volley, 0, 1, k as f64 * 0.25).0).fold(0.0f32, f32::max) > 1.0);
        // a rocket bursts the beams apart from where they were drawn together
        let (_, _, f0) = at(Movement::Rocket, 0, 4, 0.5);
        let (u1, _, f1) = at(Movement::Rocket, 0, 4, 3.0);
        assert!(f0 < 0.2 && f1 > 1.4 && u1 < -0.3, "{f0} {f1} {u1}");
    }

    /// The party looks are chosen for the lights there are: candles and embers hardly ever on lights that only switch
    /// on and off, glitter and confetti less on colour wheels, planets and Catherine wheels more with several heads,
    /// a heart only where the heads reach somewhere to draw it.
    #[test]
    fn the_party_looks_suit_the_lights() {
        let t = |n: &str| TEMPLATES.iter().find(|t| t.name == n).unwrap();
        let rig = Shape::of(4, 4);
        let switches = Shape { fades: 0.2, ..rig };
        assert!(rig_fit(t("Candlelight"), &switches) < rig_fit(t("Candlelight"), &rig) * 0.5);
        assert!(rig_fit(t("Glowing embers"), &switches) < rig_fit(t("Glowing embers"), &rig) * 0.5);
        let wheels = Shape { mixes: false, wheels: true, ..rig };
        assert!(rig_fit(t("Light-up floor"), &wheels) < rig_fit(t("Light-up floor"), &rig));
        assert!(rig_fit(t("Solar system"), &Shape::of(1, 4)) < rig_fit(t("Solar system"), &Shape::of(6, 4)) * 0.5);
        assert!(rig_fit(t("Catherine wheel"), &Shape::of(1, 0)) < rig_fit(t("Catherine wheel"), &Shape::of(4, 0)));
        let cramped = Shape { floor: 0.1, front: 0.1, ..rig };
        assert!(rig_fit(t("Love heart"), &cramped) < rig_fit(t("Love heart"), &rig) * 0.5);
        // with no heads at all, the looks led by colour and flashes are the ones left
        let pars = Shape::of(0, 6);
        assert!(rig_fit(t("Snowflakes"), &pars) < 0.1 && rig_fit(t("Candlelight"), &pars) >= 1.0);
    }
}
