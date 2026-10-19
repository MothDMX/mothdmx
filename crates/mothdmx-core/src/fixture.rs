//! Fixture definitions (personalities) and patched fixture instances.
//!
//! The role vocabulary covers what `.fxt` fixture files can say about a channel: pan / tilt (and their fine
//! channels), gobo and colour wheels, CMY, whites, CTO, intensity, strobe, shutter, lamp, reset, prism, focus,
//! zoom, iris, frost, fog, fan, ...

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ChannelRole {
    #[default]
    Generic,
    Intensity,
    Shutter,
    Strobe,
    Pan,
    PanFine,
    Tilt,
    TiltFine,
    Red,
    Green,
    Blue,
    White,
    White2,
    Amber,
    Cyan,
    Magenta,
    Yellow,
    Color1,
    Color2,
    Gobo1,
    Gobo2,
    Gobo3,
    GoboRot1,
    GoboRot2,
    Prism,
    PrismRot,
    Focus,
    Zoom,
    Iris,
    Frost,
    Frost2,
    Lamp,
    Reset,
    Fog,
    Fan,
    /// Ultraviolet LED.
    Uv,
    /// Pan/tilt movement speed.
    PtSpeed,
    /// Built-in programs / colour macros / auto mode.
    Program,
    /// Speed of the built-in programs.
    ProgramSpeed,
}

impl ChannelRole {
    /// Every role, in declaration order.
    pub const ALL: [ChannelRole; 39] = {
        use ChannelRole::*;
        [
            Generic, Intensity, Shutter, Strobe, Pan, PanFine, Tilt, TiltFine, Red, Green, Blue, White, White2, Amber, Cyan, Magenta,
            Yellow, Color1, Color2, Gobo1, Gobo2, Gobo3, GoboRot1, GoboRot2, Prism, PrismRot, Focus, Zoom, Iris, Frost, Frost2, Lamp,
            Reset, Fog, Fan, Uv, PtSpeed, Program, ProgramSpeed,
        ]
    };

    /// Channels that the master fader / blackout / submasters act on.
    pub fn is_intensity_like(self) -> bool {
        matches!(self, ChannelRole::Intensity)
    }

    pub fn is_color_mix(self) -> bool {
        use ChannelRole::*;
        matches!(self, Red | Green | Blue | White | White2 | Amber | Uv)
    }

    /// Human-readable name for menus.
    pub fn label(self) -> &'static str {
        use ChannelRole::*;
        match self {
            Generic => "Other / unknown",
            Intensity => "Dimmer (intensity)",
            Shutter => "Shutter",
            Strobe => "Strobe",
            Pan => "Pan",
            PanFine => "Pan fine (16-bit)",
            Tilt => "Tilt",
            TiltFine => "Tilt fine (16-bit)",
            Red => "Red",
            Green => "Green",
            Blue => "Blue",
            White => "White",
            White2 => "White 2 / warm white",
            Amber => "Amber",
            Cyan => "Cyan",
            Magenta => "Magenta",
            Yellow => "Yellow",
            Color1 => "Colour wheel",
            Color2 => "Colour wheel 2",
            Gobo1 => "Gobo wheel",
            Gobo2 => "Gobo wheel 2",
            Gobo3 => "Gobo wheel 3",
            GoboRot1 => "Gobo rotation",
            GoboRot2 => "Gobo 2 rotation",
            Prism => "Prism",
            PrismRot => "Prism rotation",
            Focus => "Focus",
            Zoom => "Zoom",
            Iris => "Iris",
            Frost => "Frost",
            Frost2 => "Frost 2",
            Lamp => "Lamp on/off",
            Reset => "Reset",
            Fog => "Fog",
            Fan => "Fan",
            Uv => "UV",
            PtSpeed => "Pan/tilt speed",
            Program => "Programs / macros / auto",
            ProgramSpeed => "Program speed",
        }
    }

    pub fn short(self) -> &'static str {
        use ChannelRole::*;
        match self {
            Generic => "",
            Intensity => "Dim",
            Shutter => "Shut",
            Strobe => "Strb",
            Pan => "Pan",
            PanFine => "Pan16",
            Tilt => "Tilt",
            TiltFine => "Tilt16",
            Red => "R",
            Green => "G",
            Blue => "B",
            White => "W",
            White2 => "W2",
            Amber => "A",
            Cyan => "C",
            Magenta => "M",
            Yellow => "Y",
            Color1 => "Col",
            Color2 => "Col2",
            Gobo1 => "Gobo",
            Gobo2 => "Gobo2",
            Gobo3 => "Gobo3",
            GoboRot1 => "GRot",
            GoboRot2 => "GRot2",
            Prism => "Prism",
            PrismRot => "PRot",
            Focus => "Focus",
            Zoom => "Zoom",
            Iris => "Iris",
            Frost => "Frost",
            Frost2 => "Frost2",
            Lamp => "Lamp",
            Reset => "Reset",
            Fog => "Fog",
            Fan => "Fan",
            Uv => "UV",
            PtSpeed => "PTSpd",
            Program => "Prog",
            ProgramSpeed => "PSpd",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChannelDef {
    pub name: String,
    pub role: ChannelRole,
    /// Value applied on startup / "Release all".
    pub default: u8,
    /// Value used by "Locate selected fixtures" (None = leave unchanged).
    pub locate: Option<u8>,
    /// Named value ranges from the DMX chart, e.g. 0-10 "Off", 201-255 "Strobe".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<ChannelRange>,
}

/// One row of a channel's DMX chart: `from..=to` does `label`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChannelRange {
    pub from: u8,
    pub to: u8,
    pub label: String,
}

impl ChannelRange {
    pub fn new(from: u8, to: u8, label: &str) -> Self {
        Self { from, to, label: label.into() }
    }

    /// Value sent when this range is chosen: the middle of the range.
    pub fn value(&self) -> u8 {
        ((self.from as u16 + self.to as u16) / 2) as u8
    }

    pub fn contains(&self, v: u8) -> bool {
        (self.from..=self.to).contains(&v)
    }
}

impl ChannelDef {
    /// Label of the range `v` falls in, if the chart has one.
    pub fn range_of(&self, v: u8) -> Option<&ChannelRange> {
        self.ranges.iter().find(|r| r.contains(v))
    }
}

/// Cheap LED PARs choose what they do with a "mode" channel: DMX colour mixing at its default value, colour
/// presets in a "static colour" range, built-in programs, strobe, ... MothDMX moves this channel for the user
/// so the presets and strobe just work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeChannel {
    /// 0-based channel offset. Its default value is the "DMX colour mixing" mode.
    pub channel: usize,
    /// Value that makes the colour presets channel (the first colour wheel) work, e.g. 30 "Static colour".
    #[serde(default)]
    pub presets: Option<u8>,
    /// Value that strobes; the program speed channel sets the rate.
    #[serde(default)]
    pub strobe: Option<u8>,
}

impl ModeChannel {
    /// Finds the mode channel and its "static colour" and "strobe" ranges from the range names.
    pub fn detect(channels: &[ChannelDef]) -> Option<Self> {
        channels.iter().enumerate().filter(|(_, c)| c.role == ChannelRole::Program && !c.ranges.is_empty()).find_map(|(i, c)| {
            let presets = c.ranges.iter().find(|r| is_presets_mode(&r.label)).map(ChannelRange::value);
            let strobe = c.ranges.iter().find(|r| is_strobe_mode(&r.label)).map(ChannelRange::value);
            (presets.is_some() || strobe.is_some()).then_some(ModeChannel { channel: i, presets, strobe })
        })
    }
}

/// "Static colour", "Colour presets", "Fixed color", "Colour macro" (but not "Colour jump", "Colour fade", ...).
pub fn is_presets_mode(label: &str) -> bool {
    let l = label.to_lowercase();
    const MOVING: [&str; 14] =
        ["jump", "fade", "change", "chase", "auto", "sound", "music", "gradual", "strobe", "flash", "snap", "cycle", "pulse", "run"];
    // "Colour mixing", "RGB", "DMX colour", "Manual colour" are the mixing mode, not the presets
    const MIXING: [&str; 4] = ["mix", "rgb", "dmx", "manual"];
    l.contains("static")
        || l.contains("preset")
        || l.contains("fixed")
        || ((l.contains("colour") || l.contains("color")) && !MOVING.iter().any(|w| l.contains(w)) && !MIXING.iter().any(|w| l.contains(w)))
}

/// The words of a label for finding colours in it: split at spaces and signs, at camelCase and at digits, lower case,
/// numbers dropped, and "lightblue" → "light", "blue" (colour pictures in fixture libraries are named "DarkBlue", "blue1"...).
fn colour_words(label: &str) -> Vec<String> {
    const MODIFIERS: [&str; 12] = ["light", "dark", "deep", "medium", "pale", "ocean", "sky", "hot", "warm", "cool", "cold", "royal"];
    let mut words = Vec::new();
    for raw in label.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let mut cur = String::new();
        let mut prev: Option<char> = None;
        for ch in raw.chars() {
            if prev.is_some_and(|p| (p.is_lowercase() && ch.is_uppercase()) || p.is_alphabetic() != ch.is_alphabetic()) && !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            cur.push(ch);
            prev = Some(ch);
        }
        words.push(cur);
    }
    let mut out = Vec::new();
    for w in words.into_iter().map(|w| w.to_lowercase()).filter(|w| !w.chars().all(|c| c.is_ascii_digit())) {
        match MODIFIERS.iter().find(|m| w.len() > m.len() + 2 && w.starts_with(*m)) {
            Some(m) => {
                out.push(m.to_string());
                out.push(w[m.len()..].to_string());
            }
            None => out.push(w),
        }
    }
    out
}

pub fn is_strobe_mode(label: &str) -> bool {
    let l = label.to_lowercase();
    l.contains("strobe") && !l.contains("sound") && !l.contains("music")
}

/// A colour / gobo wheel range that runs an effect ("Automatic colour change, slow to fast", "Gobo shake", "Rainbow")
/// instead of showing one colour or gobo: it is a macro, not a wheel slot.
pub fn is_wheel_effect(label: &str) -> bool {
    let l = label.to_lowercase();
    [
        "auto", "rotat", "scroll", "rainbow", "shake", "jitter", "dither", "vibrat", "wobble", "change", "random", "sound", "music", "slow", "fast",
        "speed", "cycle", "spin",
    ]
        .iter()
        .any(|w| l.contains(w))
}

/// A wheel range that leaves the beam as it is: "Open", "No function", "None", "Blank". On a gobo wheel "White
/// light" means the same.
pub fn is_open_slot(label: &str, gobo: bool) -> bool {
    let l = label.trim().to_lowercase();
    ["open", "no function", "no colour", "no color", "no gobo", "no pattern", "none", "blank", "nothing", "no effect"].iter().any(|w| l.starts_with(w))
        || (gobo && l.starts_with("white"))
}

/// Colours named in a label, in order: "Red + Blue + White" → red, blue, white. Empty when it names none.
/// Letters ("R+G+B", "RGBW") count only when the whole label is colour letters.
pub fn named_colours(label: &str) -> Vec<(u8, u8, u8)> {
    let words: Vec<String> = label.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let all_letters = words.iter().all(|w| w.chars().all(|c| c.is_alphabetic()));
    let letter = |ch: char| match ch {
        'r' => Some((255, 0, 0)),
        'g' => Some((0, 220, 0)),
        'b' => Some((0, 60, 255)),
        'w' => Some((255, 255, 255)),
        'a' => Some((255, 170, 0)),
        _ => None,
    };
    if !words.is_empty() && all_letters && words.iter().all(|w| w.len() <= 5 && w.chars().all(|ch| letter(ch).is_some())) {
        return words.iter().flat_map(|w| w.chars().filter_map(letter)).collect();
    }
    let words = colour_words(label);
    let mut out = Vec::new();
    let mut i = 0;
    // "dark", "light"... before a colour that isn't one of the pairs below
    let mut shade: Option<&str> = None;
    while i < words.len() {
        let pair = match words.get(i + 1).map(|n| format!("{} {n}", words[i])).as_deref() {
            Some("light blue") | Some("sky blue") => Some((90, 180, 255)),
            Some("dark blue") | Some("deep blue") => Some((0, 0, 200)),
            Some("warm white") => Some((255, 220, 170)),
            Some("cool white") | Some("cold white") => Some((220, 235, 255)),
            Some("light green") => Some((130, 255, 130)),
            _ => None,
        };
        if let Some(c) = pair {
            out.push(c);
            i += 2;
            shade = None;
            continue;
        }
        let colour = match words[i].as_str() {
            // and the same in French, German and Dutch (fixture files come from all over)
            "red" | "rouge" | "rood" => Some((255, 0, 0)),
            "green" | "vert" | "gruen" | "grün" | "groen" => Some((0, 220, 0)),
            "blue" | "bleu" | "blau" | "blauw" => Some((0, 60, 255)),
            "white" | "open" | "nocolor" | "blanc" | "weiss" | "weiß" | "wit" => Some((255, 255, 255)),
            "yellow" | "jaune" | "gelb" | "geel" => Some((255, 230, 0)),
            "amber" => Some((255, 170, 0)),
            "orange" => Some((255, 128, 0)),
            "cyan" | "turquoise" | "aqua" => Some((0, 230, 230)),
            "purple" | "violet" => Some((150, 0, 255)),
            "magenta" => Some((255, 0, 220)),
            "lime" => Some((170, 255, 0)),
            "lavender" => Some((180, 150, 255)),
            "pink" => Some((255, 110, 180)),
            "uv" | "ultraviolet" => Some((110, 0, 255)),
            "cto" => Some((255, 190, 120)),
            "navy" => Some((0, 0, 128)),
            "gold" => Some((255, 200, 0)),
            _ => None,
        };
        match colour {
            Some((r, g, b)) => {
                let k = |v: u8, f: f32| (v as f32 * f) as u8;
                let up = |v: u8, f: f32| (v as f32 + (255.0 - v as f32) * f) as u8;
                out.push(match shade {
                    Some("dark" | "deep" | "ocean" | "royal") => (k(r, 0.6), k(g, 0.6), k(b, 0.6)),
                    Some("medium") => (k(r, 0.8), k(g, 0.8), k(b, 0.8)),
                    Some("light" | "pale" | "sky") => (up(r, 0.5), up(g, 0.5), up(b, 0.5)),
                    _ => (r, g, b),
                });
                shade = None;
            }
            None => shade = ["light", "dark", "deep", "medium", "pale", "ocean", "sky", "royal"].into_iter().find(|s| *s == words[i]),
        }
        i += 1;
    }
    // "Open / White" is one colour, not a split slot
    out.dedup();
    out
}

/// What LEDs mixing `parts` look like: added together (white counts a bit less so "Red + White" stays pinkish).
pub fn mix_colours(parts: &[(u8, u8, u8)]) -> Option<(u8, u8, u8)> {
    if parts.is_empty() {
        return None;
    }
    let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
    for &(pr, pg, pb) in parts {
        let k = if (pr, pg, pb) == (255, 255, 255) && parts.len() > 1 { 150 } else { 255 };
        r += pr as u32 * k / 255;
        g += pg as u32 * k / 255;
        b += pb as u32 * k / 255;
    }
    Some((r.min(255) as u8, g.min(255) as u8, b.min(255) as u8))
}

/// A colour wheel slot closer than this to a colour (`colour_distance`) stands for it: "Light blue" glass for cyan,
/// magenta for pink, but not blue for purple or orange for red.
pub const NEAR_COLOUR: f32 = 210.0;

/// The colours lasers' beams are drawn in (pure red / green / blue lasers look a little lighter than the pure colour).
pub const LASER_RED: [u8; 3] = [0xFF, 0x20, 0x20];
pub const LASER_GREEN: [u8; 3] = [0x30, 0xFF, 0x50];
pub const LASER_BLUE: [u8; 3] = [0x40, 0x60, 0xFF];

/// How strong a colour is: 0 for whites and greys, 1 for a pure colour.
pub fn saturation((r, g, b): (u8, u8, u8)) -> f32 {
    let (mx, mn) = (r.max(g).max(b) as f32, r.min(g).min(b) as f32);
    if mx <= 0.0 {
        0.0
    } else {
        (mx - mn) / mx
    }
}

/// How different two colours look ("redmean" distance, 0 to about 765).
pub fn colour_distance(a: (u8, u8, u8), b: (u8, u8, u8)) -> f32 {
    let rm = (a.0 as f32 + b.0 as f32) / 2.0;
    let (dr, dg, db) = (a.0 as f32 - b.0 as f32, a.1 as f32 - b.1 as f32, a.2 as f32 - b.2 as f32);
    ((2.0 + rm / 256.0) * dr * dr + 4.0 * dg * dg + (2.0 + (255.0 - rm) / 256.0) * db * db).sqrt()
}

/// One slot of a gobo or colour wheel: DMX value + label (`.fxt` files store a picture name).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct WheelSlot {
    pub value: u8,
    pub label: String,
    /// Picture file, relative to the fixture library's Gobos/ or Colors/ folder ("Patterns\\dots.gif").
    #[serde(default)]
    pub image: String,
    /// Swatch colour picked for a colour slot. None: the colour comes from the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<[u8; 3]>,
    /// Second half of a split colour slot (half and half, e.g. red | white).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour2: Option<[u8; 3]>,
    /// Gobo drawn with the gobo maker (used when there is no picture).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gobo: Option<GoboPic>,
}

impl WheelSlot {
    pub fn new(value: u8, label: &str) -> Self {
        Self { value, label: label.into(), ..Default::default() }
    }

    /// Swatch colours: the picked colour (both halves of a split slot), else the colours named by the label
    /// ("Red + Blue" → red, blue).
    pub fn colours(&self) -> Vec<(u8, u8, u8)> {
        match self.colour {
            Some([r, g, b]) => std::iter::once((r, g, b)).chain(self.colour2.map(|[r, g, b]| (r, g, b))).collect(),
            None => named_colours(&self.name()),
        }
    }

    /// The label without the folder of its picture: "Filters\\warm_pink_12" → "warm pink 12".
    /// Only a backslash is a folder (library pictures); "/" is part of names like "Red / White".
    pub fn name(&self) -> String {
        self.label.rsplit('\\').next().unwrap_or(&self.label).replace('_', " ").trim().to_string()
    }
}

/// A gobo drawn with the gobo maker: light shapes in a dark disc (or dark shapes in light with `invert`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GoboPic {
    pub shape: GoboShape,
    /// How many dots, points, petals, lines... (1-24).
    pub count: u8,
    /// Size of the shapes, 5-100 %.
    pub size: u8,
    /// Turned by this many degrees.
    #[serde(default)]
    pub turn: u16,
    #[serde(default)]
    pub invert: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoboShape {
    Open,
    Spot,
    Ring,
    Rings,
    Dots,
    Star,
    Polygon,
    Petals,
    Rays,
    Lines,
    Spiral,
    Cross,
    Breakup,
}

impl GoboShape {
    pub const ALL: [GoboShape; 13] = [
        GoboShape::Open,
        GoboShape::Spot,
        GoboShape::Ring,
        GoboShape::Rings,
        GoboShape::Dots,
        GoboShape::Star,
        GoboShape::Polygon,
        GoboShape::Petals,
        GoboShape::Rays,
        GoboShape::Lines,
        GoboShape::Spiral,
        GoboShape::Cross,
        GoboShape::Breakup,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GoboShape::Open => "Open",
            GoboShape::Spot => "Spot",
            GoboShape::Ring => "Ring",
            GoboShape::Rings => "Rings",
            GoboShape::Dots => "Dots",
            GoboShape::Star => "Star",
            GoboShape::Polygon => "Shape",
            GoboShape::Petals => "Flower",
            GoboShape::Rays => "Rays",
            GoboShape::Lines => "Lines",
            GoboShape::Spiral => "Spiral",
            GoboShape::Cross => "Cross",
            GoboShape::Breakup => "Breakup",
        }
    }

    /// The shape a gobo's name says: "Open", "Stars", "Flower", "Spiral", a shape's own label... None for "Gobo 3".
    pub fn from_name(name: &str) -> Option<GoboShape> {
        use GoboShape::*;
        if is_open_slot(name, true) {
            return Some(Open);
        }
        name.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase).find_map(|w| {
            Some(match w.as_str() {
                "dots" | "bubbles" | "circles" => Dots,
                "dot" | "spot" => Spot,
                "star" | "stars" => Star,
                "flower" | "flowers" | "petal" | "petals" => Petals,
                "rays" | "ray" | "sun" | "burst" | "sunburst" => Rays,
                "lines" | "line" | "bars" | "stripes" => Lines,
                "spiral" | "swirl" => Spiral,
                "cross" | "crosses" => Cross,
                "rings" => Rings,
                "ring" | "circle" => Ring,
                "shape" | "triangle" | "triangles" | "square" | "squares" | "polygon" | "hexagon" => Polygon,
                "breakup" | "leaf" | "leaves" | "cloud" | "clouds" | "water" => Breakup,
                _ => return None,
            })
        })
    }

    /// A good starting point for each shape.
    pub fn pic(self) -> GoboPic {
        let (count, size) = match self {
            GoboShape::Open => (1, 100),
            GoboShape::Spot => (1, 35),
            GoboShape::Ring => (1, 30),
            GoboShape::Rings => (3, 40),
            GoboShape::Dots => (6, 40),
            GoboShape::Star => (5, 90),
            GoboShape::Polygon => (3, 75),
            GoboShape::Petals => (6, 85),
            GoboShape::Rays => (8, 50),
            GoboShape::Lines => (4, 50),
            GoboShape::Spiral => (3, 40),
            GoboShape::Cross => (1, 30),
            GoboShape::Breakup => (7, 50),
        };
        GoboPic { shape: self, count, size, turn: 0, invert: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wheel {
    /// 0-based channel offset inside the fixture.
    pub channel: usize,
    pub slots: Vec<WheelSlot>,
}

/// A fixture macro ("Special functions" tab): a value per channel, None = don't touch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FixtureMacro {
    pub label: String,
    pub values: Vec<Option<u8>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct FixtureDef {
    pub manufacturer: String,
    pub model: String,
    pub comment: String,
    pub image: String,
    pub channels: Vec<ChannelDef>,
    pub gobo_wheels: Vec<Wheel>,
    pub color_wheels: Vec<Wheel>,
    pub macros: Vec<FixtureMacro>,
    /// Shutter values: (closed, open). Used by blackout and "Locate".
    pub shutter_values: Option<(u8, u8)>,
    /// Strobe channel values (off/slow, low, medium, high) from FixtureCreator's strobe fields.
    #[serde(default)]
    pub strobe_values: Option<(u8, u8, u8)>,
    /// Lamp channel (on, off) values.
    #[serde(default)]
    pub lamp_values: Option<(u8, u8)>,
    /// Reset channel value ("Reset fixture" sends it for 6 seconds).
    #[serde(default)]
    pub reset_value: Option<u8>,
    /// Intensity range (zero, full) – some fixtures are inverted.
    pub intensity_range: (u8, u8),
    /// "Moving Head", "LED PAR", ... (set by the Fixture Creator).
    #[serde(default)]
    pub category: String,
    /// Path the definition was imported from (an .fxt file), if any.
    #[serde(default)]
    pub source: Option<String>,
    /// LED PARs with a mode channel (colour presets / strobe need it set to a value).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode_channel: Option<ModeChannel>,
    /// The mode channel was set up by hand (Fixture Creator): None means "not needed", don't detect one when loading.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mode_checked: bool,
    /// How far pan turns over its whole DMX range, in degrees (None = 540, the usual default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pan_range: Option<u16>,
    /// How far tilt leans over its whole DMX range, in degrees (None = 270, the usual default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt_range: Option<u16>,
}

impl FixtureDef {
    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }

    pub fn find(&self, role: ChannelRole) -> Option<usize> {
        self.channels.iter().position(|c| c.role == role)
    }

    /// Shutter (closed, open): the fixture's own values, or 0 / 255 when it doesn't say (some .fxt files have both
    /// at 0).
    pub fn shutter(&self) -> (u8, u8) {
        self.shutter_values.filter(|(closed, open)| closed != open).unwrap_or((0, 255))
    }

    /// What kind of light it is, to draw it (3D stage): from what its channels do and its name.
    pub fn body(&self) -> Body {
        let name = format!("{} {} {}", self.manufacturer, self.model, self.category).to_lowercase();
        let has = |w: &str| name.contains(w);
        let moves = self.find(ChannelRole::Pan).is_some() || self.find(ChannelRole::Tilt).is_some();
        if self.find(ChannelRole::Fog).is_some() || has("fog") || has("smoke") || has("haze") {
            Body::Fog
        } else if has("laser") {
            Body::Laser
        } else if moves && (has("scan") || has("mirror")) {
            Body::Scanner
        } else if moves {
            Body::MovingHead
        } else if has("strobe") || has("blinder") {
            Body::Strobe
        } else if ["derby", "moon", "flower", "mushroom", "astro", "gobo motion", "kaleido"].iter().any(|w| has(w)) {
            Body::Effect
        } else if (has("bar") && !has("barrel")) || has("batten") || has("strip") || (has("pixel") && !has("par")) {
            Body::Bar
        } else {
            Body::Par
        }
    }

    /// What kind of effect machine it is (fog, haze, foam, snow, bubbles, flames...), None for a light. Only a fixture
    /// that makes no light of its own counts (a "Snowball" LED effect is a light), except one with a fog channel.
    pub fn machine(&self) -> Option<Machine> {
        let name = format!("{} {} {}", self.manufacturer, self.model, self.category).to_lowercase();
        let has = |w: &str| name.contains(w);
        use ChannelRole as R;
        let light = self.has_rgb()
            || !self.color_wheels.is_empty()
            || [R::Pan, R::Tilt, R::Shutter, R::Strobe, R::White, R::Uv, R::Cyan].iter().any(|r| self.find(*r).is_some());
        let fog = self.find(R::Fog).is_some();
        if light && !fog {
            return None;
        }
        Some(if has("flame") || has("pyro") || has("fire machine") || has("flamethrower") {
            Machine::Flame
        } else if has("sparkular") || has("cold spark") || has("spark machine") || has("sparkler") || (has("spark") && !has("sparkle")) {
            Machine::Spark
        } else if has("confetti") || has("streamer") {
            Machine::Confetti
        } else if has("foam") {
            Machine::Foam
        } else if has("bubble") {
            Machine::Bubbles
        } else if has("snow") {
            Machine::Snow
        } else if has("haze") || has("hazer") {
            Machine::Haze
        } else if fog || has("fog") || has("smoke") || has("low fog") || has("dry ice") {
            Machine::Fog
        } else {
            return None;
        })
    }

    pub fn has_rgb(&self) -> bool {
        self.find(ChannelRole::Red).is_some() && self.find(ChannelRole::Green).is_some() && self.find(ChannelRole::Blue).is_some()
    }

    /// A laser's colours that switch on and off by themselves ("Red laser", "Green laser": 0-127 off, 128-255 on):
    /// each channel and the colour its beams are. Empty for anything but a laser, and for a laser that mixes red, green
    /// and blue.
    pub fn laser_switches(&self) -> Vec<(usize, [u8; 3])> {
        if self.body() != Body::Laser || self.has_rgb() {
            return Vec::new();
        }
        [(ChannelRole::Red, LASER_RED), (ChannelRole::Green, LASER_GREEN), (ChannelRole::Blue, LASER_BLUE)]
            .iter()
            .filter_map(|(r, c)| self.find(*r).map(|k| (k, *c)))
            .collect()
    }

    /// A laser file with no colour channels whose presets each turn one channel up ("Red": the first channel at 255,
    /// the others 0; "Green": the second): those channels switch its colours, whatever the file calls them. They
    /// become "Red laser" / "Green laser" / "Blue laser" channels (0-127 off, 128-255 on) and lose a shutter or wheel
    /// the file put on them. True when it changed anything (run on library files and on location copies).
    pub fn colours_from_presets(&mut self) -> bool {
        use ChannelRole::*;
        if self.body() != Body::Laser || [Red, Green, Blue].iter().any(|r| self.find(*r).is_some()) {
            return false;
        }
        let mut found: Vec<(usize, ChannelRole, &str)> = Vec::new();
        for (word, role, name) in [("red", Red, "Red laser"), ("green", Green, "Green laser"), ("blue", Blue, "Blue laser")] {
            let hit = self.macros.iter().find_map(|m| {
                let label = m.label.to_lowercase();
                let words: Vec<&str> = label.split(|c: char| !c.is_alphanumeric()).collect();
                // one colour only ("Red", not "Red + green")
                let colours = words.iter().filter(|w| ["red", "green", "blue"].contains(*w)).count();
                if colours != 1 || !words.contains(&word) {
                    return None;
                }
                let up: Vec<usize> = m.values.iter().enumerate().filter(|(_, v)| v.is_some_and(|x| x > 0)).map(|(i, _)| i).collect();
                (up.len() == 1).then(|| up[0])
            });
            if let Some(c) = hit.filter(|c| *c < self.channels.len() && !found.iter().any(|f| f.0 == *c)) {
                found.push((c, role, name));
            }
        }
        if found.is_empty() {
            return false;
        }
        for (c, role, name) in found {
            if self.channels[c].role == Shutter {
                self.shutter_values = None;
            }
            let ch = &mut self.channels[c];
            ch.role = role;
            ch.name = name.into();
            ch.default = 0;
            ch.ranges = vec![ChannelRange::new(0, 127, "Off"), ChannelRange::new(128, 255, "On")];
            self.gobo_wheels.retain(|w| w.channel != c);
            self.color_wheels.retain(|w| w.channel != c);
        }
        true
    }

    /// Whether value `v` on a laser's colour channel `c` has that colour on: the chart's range it is in says ("Off",
    /// "On"), else anything over 0.
    pub fn switched_on(&self, c: usize, v: u8) -> bool {
        let Some(ch) = self.channels.get(c) else { return false };
        match ch.ranges.iter().find(|r| (r.from..=r.to).contains(&v)).map(|r| r.label.to_lowercase()) {
            Some(l) if l.contains("off") || l.contains("blackout") || l.contains("no function") => false,
            Some(l) if l.split(|c: char| !c.is_alphanumeric()).any(|w| w == "on") => true,
            _ => v > 0,
        }
    }

    /// The value that switches a laser's colour channel `c` on or off: from its chart ("On" / "Off" ranges), else 255 / 0.
    pub fn switch_value(&self, c: usize, on: bool) -> u8 {
        let Some(ch) = self.channels.get(c) else { return 0 };
        let want = if on { 255 } else { 0 };
        if self.switched_on(c, want) == on {
            return want;
        }
        // the chart's range the other way round (an "On" range low down)
        ch.ranges.iter().find(|r| self.switched_on(c, r.value()) == on).map(|r| r.value()).unwrap_or(want)
    }

    /// The mode channel and the value the colour presets need, when they need one.
    pub fn presets_mode(&self) -> Option<(usize, u8)> {
        let m = self.mode_channel.filter(|m| m.channel < self.channels.len())?;
        let w = self.color_wheels.first()?;
        (w.channel != m.channel).then_some((m.channel, m.presets?))
    }

    /// Slow, medium and fast strobe on the strobe channel (or on the shutter when that is how the light strobes):
    /// the file's values, unless one of them wouldn't strobe (0, the "off" or "closed" value; many .fxt files leave
    /// some empty), then from the channel's "strobe" range, else the usual 64 / 128 / 250.
    pub fn strobe_speeds(&self) -> (u8, u8, u8) {
        let strobe = self.find(ChannelRole::Strobe);
        let off = strobe.map(|c| self.channels[c].default).unwrap_or(self.shutter().1);
        let closed = strobe.is_none().then(|| self.shutter().0);
        let bad = |v: u8| v == 0 || v == off || Some(v) == closed;
        let mid = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8;
        if let Some((lo, me, hi)) = self.strobe_values {
            if !bad(lo) && !bad(me) && !bad(hi) {
                return (lo, me, hi);
            }
            if !bad(lo) && !bad(hi) && !bad(mid(lo, hi)) {
                return (lo, mid(lo, hi), hi);
            }
        }
        let range = strobe.or(self.find(ChannelRole::Shutter)).and_then(|c| {
            self.channels[c].ranges.iter().find(|r| {
                let l = r.label.to_lowercase();
                l.contains("strobe") && !l.contains("no strobe") && !l.contains("strobe off") && r.to > r.from
            })
        });
        match range {
            Some(r) => {
                let step = ((r.to - r.from) / 8).max(1);
                (r.from.saturating_add(step), mid(r.from, r.to), r.to.saturating_sub(step))
            }
            None => (64, 128, 250),
        }
    }

    /// The mode channel, its strobe value and the speed channel, for fixtures that strobe through their mode
    /// channel (and have no strobe or shutter channel of their own).
    pub fn mode_strobe(&self) -> Option<(usize, u8, Option<usize>)> {
        if self.find(ChannelRole::Strobe).is_some() || self.find(ChannelRole::Shutter).is_some() {
            return None;
        }
        let m = self.mode_channel.filter(|m| m.channel < self.channels.len())?;
        Some((m.channel, m.strobe?, self.find(ChannelRole::ProgramSpeed)))
    }

    /// Channels whose value picks something (a wheel slot, a gobo, a program, a mode, shutter open/closed, a strobe
    /// speed) rather than a level: steps jump to the new value instead of fading through every slot or mode in between.
    pub fn snaps(&self, ch: usize) -> bool {
        use ChannelRole::*;
        self.channels.get(ch).is_some_and(|c| matches!(c.role, Shutter | Strobe | Color1 | Color2 | Gobo1 | Gobo2 | Gobo3 | Prism | Lamp | Reset | Program))
            || self.color_wheels.iter().chain(&self.gobo_wheels).any(|w| w.channel == ch)
            || self.mode_channel.is_some_and(|m| m.channel == ch)
    }

    /// Whether mode channel value `v` is in the same range as `target` (exactly `target` when there are no ranges).
    pub fn same_mode(&self, ch: usize, v: u8, target: u8) -> bool {
        match self.channels.get(ch).and_then(|c| c.range_of(target)) {
            Some(r) => r.contains(v),
            None => v == target,
        }
    }

    /// The light colour a colour wheel / preset value gives: the colour picked for its slot, else from the slot's
    /// or range's name.
    /// The slot of `wheel` the channel shows at value `v`: the slot with that value, else the one in the same range
    /// of the channel's chart.
    pub fn wheel_slot<'a>(&self, wheel: &'a Wheel, v: u8) -> Option<&'a WheelSlot> {
        let range = self.channels.get(wheel.channel).and_then(|c| c.range_of(v));
        wheel.slots.iter().find(|s| s.value == v).or_else(|| range.and_then(|r| wheel.slots.iter().find(|s| r.contains(s.value))))
    }

    pub fn wheel_colour(&self, wheel: &Wheel, v: u8) -> Option<(u8, u8, u8)> {
        let range = self.channels.get(wheel.channel).and_then(|c| c.range_of(v));
        let slot = self.wheel_slot(wheel, v);
        if let Some(s) = slot.filter(|s| s.colour.is_some()) {
            return mix_colours(&s.colours());
        }
        let colours = match range {
            Some(r) => named_colours(&r.label),
            None => slot?.colours(),
        };
        mix_colours(&colours)
    }

    /// The slot of the first colour wheel that looks most like colour `c`: (channel, value), when one is near enough to
    /// call it that colour (`NEAR_COLOUR`; a wheel without purple has no purple). Split slots ("Red / White") don't count.
    pub fn nearest_colour(&self, c: (u8, u8, u8)) -> Option<(usize, u8)> {
        let w = self.color_wheels.first()?;
        // a white (warm or cool) is only ever a white slot: warm white isn't orange, and a wheel with only a cool
        // white has no warm white
        let whitish = saturation(c) < 0.7;
        let (dist, v) = w
            .slots
            .iter()
            .filter_map(|s| match s.colours()[..] {
                [one] if whitish => (saturation(one) < 0.3).then(|| (colour_distance(one, c), s.value)),
                [one] => (saturation(one) >= 0.3).then(|| (colour_distance(one, c), s.value)),
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        (dist < NEAR_COLOUR).then_some((w.channel, v))
    }

    pub fn display_name(&self) -> String {
        if self.manufacturer.is_empty() {
            self.model.clone()
        } else {
            format!("{} {}", self.manufacturer, self.model)
        }
    }

    /// A plain N-channel dimmer pack.
    pub fn generic_dimmer(channels: usize) -> Self {
        FixtureDef {
            manufacturer: "Generic".into(),
            model: format!("{channels} channel dimmer"),
            channels: (0..channels)
                .map(|i| ChannelDef { name: format!("Dim {}", i + 1), role: ChannelRole::Intensity, ..Default::default() })
                .collect(),
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    pub fn generic_rgb() -> Self {
        let ch = |n: &str, r| ChannelDef { name: n.into(), role: r, ..Default::default() };
        FixtureDef {
            manufacturer: "Generic".into(),
            model: "RGB PAR (4ch)".into(),
            channels: vec![
                ch("Dimmer", ChannelRole::Intensity),
                ch("Red", ChannelRole::Red),
                ch("Green", ChannelRole::Green),
                ch("Blue", ChannelRole::Blue),
            ],
            intensity_range: (0, 255),
            ..Default::default()
        }
    }
}

/// Per-instance options ("advanced fixture options"): ignore master, ignore blackout, inverse/swap pan-tilt,
/// disable fixture, remove from playback. (Its "react to sound" is the Auto DJ's
/// now: `AutoDjSettings::roles`.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FixtureOptions {
    pub ignore_master: bool,
    pub ignore_blackout: bool,
    pub invert_pan: bool,
    pub invert_tilt: bool,
    pub swap_pan_tilt: bool,
    /// "Disable fixture: No output is send to the fixture."
    pub disabled: bool,
    /// "Remove fixture from playback: No playback output is send to the fixture."
    pub no_playback: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatchedFixture {
    pub id: u32,
    pub label: String,
    /// Index into `Show::library`.
    pub def: usize,
    /// 0-based universe.
    pub universe: usize,
    /// 1-based DMX start address.
    pub address: u16,
    pub options: FixtureOptions,
    #[serde(default)]
    pub groups: Vec<String>,
    /// Icon position on the Lights screen; None = auto layout.
    #[serde(default)]
    pub pos: Option<(f32, f32)>,
    /// How a moving head sits in the room (standing or hanging, which way is the front).
    #[serde(default, skip_serializing_if = "Mount::is_default")]
    pub mount: Mount,
    /// Where a moving head must never point (the wall behind it, a window, the audience...).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_out: Vec<Zone>,
}

/// An area a moving head must never point into, on its "seen from above" disc with the room's front at the top
/// (x to the right, y towards the back; radius 1 = 180° from straight out of the top, so 0.5 is level): an area
/// drawn as a polygon, or "never lean further than" a number of degrees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Zone {
    Area(Vec<[f32; 2]>),
    Beyond(f32),
}

/// What a light looks like (`FixtureDef::body`), so the 3D stage draws it as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    /// Pans and tilts: a head in a yoke on a base.
    MovingHead,
    /// Pans and tilts a mirror; the body stays still.
    Scanner,
    /// A can on a bracket (LED PARs, PAR64s, washes, plain dimmer channels): points where it is set.
    Par,
    /// A row of LEDs (LED bars, battens, pixel strips).
    Bar,
    /// A flat panel that flashes (strobes, blinders).
    Strobe,
    /// Thin beams fanned out.
    Laser,
    /// Many beams out of one dome (derbys, moonflowers).
    Effect,
    /// Fog / smoke / haze machine: no light.
    Fog,
}

/// An effect machine: something that puts out fog, haze, foam... instead of light (`FixtureDef::machine`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Machine {
    /// Bursts of thick fog.
    Fog,
    /// A thin haze that hangs in the air (the beams show in it).
    Haze,
    Foam,
    Snow,
    Bubbles,
    /// Flames, cold sparks, confetti: never set off by a show on its own.
    Flame,
    Spark,
    Confetti,
}

impl Machine {
    pub fn label(self) -> &'static str {
        match self {
            Machine::Fog => "Fog machine",
            Machine::Haze => "Hazer",
            Machine::Foam => "Foam machine",
            Machine::Snow => "Snow machine",
            Machine::Bubbles => "Bubble machine",
            Machine::Flame => "Flame machine",
            Machine::Spark => "Spark machine",
            Machine::Confetti => "Confetti cannon",
        }
    }

    /// Safe for a show to switch on and off by itself (flames, sparks and confetti are only ever fired by hand).
    pub fn automatic(self) -> bool {
        !matches!(self, Machine::Flame | Machine::Spark | Machine::Confetti)
    }

    /// Foam, snow and bubbles: party machines that run for a while.
    pub fn party(self) -> bool {
        matches!(self, Machine::Foam | Machine::Snow | Machine::Bubbles)
    }
}

impl Body {
    /// In plain words, for the screens.
    pub fn label(self) -> &'static str {
        match self {
            Body::MovingHead => "Moving head",
            Body::Scanner => "Scanner",
            Body::Par => "PAR",
            Body::Bar => "LED bar",
            Body::Strobe => "Strobe",
            Body::Laser => "Laser",
            Body::Effect => "Effect light",
            Body::Fog => "Fog machine",
        }
    }

    /// Pans and tilts (its beam moves with DMX).
    pub fn moves(self) -> bool {
        matches!(self, Body::MovingHead | Body::Scanner)
    }
}

/// How a moving head sits in the room, so the "where it points" pad can show every light the same way round.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mount {
    /// Hangs upside down from a bar: straight out of the top is the floor.
    pub hanging: bool,
    /// Which way the front of the room is, in degrees of the light's own pan (None = not set yet).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub front: Option<f32>,
    /// Pan turns the other way round (seen from above) than the pad assumes.
    pub mirror: bool,
    /// Where the light is in the room (3D stage), in metres from the middle of the floor: x to the right and y towards
    /// the front as you face the front, z up. None = placed automatically along the front.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<[f32; 3]>,
    /// Lights that can't move (PARs): which way they point in the room (same axes as `pos`). None = straight out of
    /// the top.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aim: Option<[f32; 3]>,
    /// Lights that can't move: how far the body is turned round the way it points, in degrees (an LED bar on its
    /// side, a laser's fan upright). 0 = its long side level.
    #[serde(skip_serializing_if = "is_zero")]
    pub roll: f32,
    /// A moving head: the light's own pan angle its front (the display / LEDs on its base) faces. None = the front of
    /// the room, as when "This is the front" was set on the Move card (`front`); turning it in the 3D stage keeps it,
    /// so the whole body turns.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<f32>,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

impl Mount {
    pub fn is_default(&self) -> bool {
        *self == Mount::default()
    }

    /// A moving head: +1 when its pan goes clockwise seen from above (as the room's headings do), -1 when it goes
    /// the other way (hanging or swapped).
    fn pan_sign(&self) -> f32 {
        if self.mirror != self.hanging {
            -1.0
        } else {
            1.0
        }
    }

    /// A moving head: how far it is turned round, clockwise seen from above, in degrees (-180..180; 0 = pan 0 faces
    /// the front of the room).
    pub fn turned(&self) -> f32 {
        wrap180(self.pan_sign() * (self.display_angle() - self.front.unwrap_or(0.0)))
    }

    /// A moving head: the pan angle its front (display) faces, in its own degrees.
    pub fn display_angle(&self) -> f32 {
        self.display.or(self.front).unwrap_or(0.0)
    }

    /// The front of the room is at the light's own pan `deg` ("This is the front" on the Move card): its front
    /// (display) faces the front of the room.
    pub fn set_front(&mut self, deg: f32) {
        self.front = Some(deg);
        self.display = None;
    }

    /// A moving head: turn it round by `deg` clockwise seen from above (its beams turn with it).
    pub fn turn(&mut self, deg: f32) {
        self.set_turned(self.turned() + deg);
    }

    /// A moving head: turned round to `deg` clockwise seen from above.
    pub fn set_turned(&mut self, deg: f32) {
        // its front stays where it is on the light; the light (and so the front of the room in its pan) turns
        let d = self.display_angle();
        self.display = Some(d);
        self.front = Some(wrap180(d - self.pan_sign() * wrap180(deg)));
    }
}

/// An angle in degrees as -180..180.
pub fn wrap180(a: f32) -> f32 {
    let r = (a + 180.0).rem_euclid(360.0) - 180.0;
    if r <= -180.0 {
        r + 360.0
    } else {
        r
    }
}

impl PatchedFixture {
    /// Absolute 0-based slot index of channel `ch` across all universes.
    pub fn slot(&self, ch: usize) -> usize {
        self.universe * 512 + (self.address as usize - 1) + ch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A laser file whose channels are named wrongly ("Shutter", "Gobo") but whose presets turn on one colour each:
    /// those channels become its red and green switches; a light that isn't a laser is left alone.
    #[test]
    fn a_lasers_colours_come_from_its_presets() {
        use ChannelRole::*;
        let ch = |n: &str, r| ChannelDef { name: n.into(), role: r, ..Default::default() };
        let preset = |label: &str, values: [Option<u8>; 3]| FixtureMacro { label: label.into(), values: values.to_vec() };
        let mut d = FixtureDef {
            model: "Party laser".into(),
            channels: vec![ch("Shutter", Shutter), ch("Gobo", Gobo1), ch("Colour", Generic)],
            gobo_wheels: vec![Wheel { channel: 1, slots: vec![WheelSlot::new(0, "Still"), WheelSlot::new(10, "Turning")] }],
            shutter_values: Some((0, 255)),
            macros: vec![
                preset("Off", [Some(0), Some(0), None]),
                preset("Preset_red", [Some(255), Some(0), None]),
                preset("Preset_green", [Some(0), Some(255), None]),
                preset("Preset_red_green", [Some(255), Some(255), None]),
            ],
            ..Default::default()
        };
        let mut lamp = d.clone();
        lamp.model = "Party lamp".into();
        assert!(!lamp.colours_from_presets(), "only lasers");
        assert!(d.colours_from_presets());
        assert_eq!((d.channels[0].role, d.channels[0].name.as_str()), (Red, "Red laser"));
        assert_eq!((d.channels[1].role, d.channels[1].name.as_str()), (Green, "Green laser"));
        assert_eq!(d.channels[2].role, Generic);
        assert!(d.gobo_wheels.is_empty() && d.shutter_values.is_none());
        assert_eq!(d.laser_switches().len(), 2);
        assert!(!d.switched_on(1, 100) && d.switched_on(1, 200));
        assert!(!d.colours_from_presets(), "once is enough");
    }

    #[test]
    fn bodies_from_channels_and_names() {
        let ch = |r| ChannelDef { role: r, ..Default::default() };
        let def = |model: &str, roles: &[ChannelRole]| FixtureDef { model: model.into(), channels: roles.iter().map(|r| ch(*r)).collect(), ..Default::default() };
        use ChannelRole::*;
        assert_eq!(def("12 LED RGBW PAR Light (8CH)", &[Intensity, Red, Green, Blue, White, Strobe, Program, ProgramSpeed]).body(), Body::Par);
        assert_eq!(def("Spot 60", &[Pan, Tilt, Intensity]).body(), Body::MovingHead);
        assert_eq!(def("Roboscan 812", &[Pan, Tilt, Color1]).body(), Body::Scanner);
        assert_eq!(def("Clublaser30G", &[Program]).body(), Body::Laser);
        assert_eq!(def("Stairville LED Bar", &[Red, Green, Blue]).body(), Body::Bar);
        assert_eq!(def("PixelPar 90", &[Red, Green, Blue]).body(), Body::Par);
        assert_eq!(def("Techno Strobe", &[Strobe, Intensity]).body(), Body::Strobe);
        assert_eq!(def("Derby-X", &[Program]).body(), Body::Effect);
        assert_eq!(def("Z-3000", &[Fog]).body(), Body::Fog);
        assert!(!Body::Par.moves() && Body::Scanner.moves());
    }

    /// Effect machines are told from lights: by a fog channel, else by their name when they make no light of their own.
    #[test]
    fn effect_machines() {
        use ChannelRole::*;
        let def = |model: &str, roles: &[ChannelRole]| FixtureDef { model: model.into(), channels: roles.iter().map(|r| ChannelDef { role: *r, ..Default::default() }).collect(), ..Default::default() };
        assert_eq!(def("Z-3000", &[Fog]).machine(), Some(Machine::Fog));
        assert_eq!(def("Fogger", &[Gobo1]).machine(), Some(Machine::Fog));
        assert_eq!(def("Magnum Hazer", &[Fog, Fan]).machine(), Some(Machine::Haze));
        assert_eq!(def("Foam cannon", &[Intensity]).machine(), Some(Machine::Foam));
        assert_eq!(def("Bubble Blizzard", &[Intensity, Fan]).machine(), Some(Machine::Bubbles));
        assert_eq!(def("Snow machine 1500", &[Intensity]).machine(), Some(Machine::Snow));
        // lights named after snow are lights
        assert_eq!(def("Snowball", &[Intensity, Red, Green, Blue, White, Strobe]).machine(), None);
        assert_eq!(def("Snowblind", &[Intensity, Strobe, Gobo1]).machine(), None);
        assert_eq!(def("Sparkle PAR", &[Red, Green, Blue]).machine(), None);
        // flames, sparks and confetti are never set off on their own
        let flame = def("Flame machine", &[Intensity]).machine().unwrap();
        assert!(!flame.automatic() && !def("Sparkular", &[Intensity]).machine().unwrap().automatic());
        assert!(Machine::Haze.automatic() && Machine::Foam.party() && !Machine::Fog.party());
    }

    /// The front set on the Move card ("This is the front") puts the light's front (its display) at the front of the
    /// room, whatever pan angle that is; turning it in the 3D stage then turns the whole light, display and all.
    #[test]
    fn a_heads_display_faces_the_front_set_on_the_move_card() {
        for (hanging, mirror) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut m = Mount { hanging, mirror, ..Mount::default() };
            m.set_front(-113.7);
            assert_eq!(m.display_angle(), -113.7);
            assert!(m.turned().abs() < 1e-3, "it faces the front: {}", m.turned());
            let shown = |m: &Mount| {
                let f = m.display_angle().to_radians();
                crate::beam::to_room(m, [f.cos(), f.sin(), 0.0])
            };
            let d = shown(&m);
            assert!(d[1] > 0.999, "the display faces the front of the room: {d:?}");
            m.turn(90.0);
            assert!((m.turned() - 90.0).abs() < 1e-3);
            let d = shown(&m);
            assert!(d[0] > 0.999, "turned right, the display faces the right wall: {d:?}");
            // the Move card again: the front is where the beam points now, the display back at the front
            m.set_front(10.0);
            assert!(m.turned().abs() < 1e-3);
        }
    }

    #[test]
    fn turning_a_head_round() {
        for (hanging, mirror) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut m = Mount { hanging, mirror, ..Mount::default() };
            assert_eq!(m.turned(), 0.0);
            m.turn(45.0);
            assert!((m.turned() - 45.0).abs() < 1e-3);
            m.turn(180.0);
            assert!((m.turned() + 135.0).abs() < 1e-3, "{}", m.turned());
        }
        assert_eq!(wrap180(190.0), -170.0);
        assert_eq!(wrap180(-180.0), 180.0);
    }

    #[test]
    fn colour_names() {
        assert_eq!(named_colours("Red + Green + White"), vec![(255, 0, 0), (0, 220, 0), (255, 255, 255)]);
        assert_eq!(named_colours("Light blue"), vec![(90, 180, 255)]);
        // the open slot of a colour wheel is one white, not a split slot
        assert_eq!(named_colours("Open / White"), vec![(255, 255, 255)]);
        assert_eq!(named_colours("R+G+B"), vec![(255, 0, 0), (0, 220, 0), (0, 60, 255)]);
        assert_eq!(named_colours("RGBW").len(), 4);
        assert!(named_colours("Gobo B").is_empty());
        assert!(named_colours("All colours / effect dependent").is_empty());
        assert_eq!(mix_colours(&named_colours("Red + Green")), Some((255, 220, 0)));
        assert_eq!(mix_colours(&named_colours("Red + Green + Blue + White")), Some((255, 255, 255)));
        assert_eq!(mix_colours(&[]), None);
    }

    #[test]
    fn picked_slot_colours_win_over_names() {
        let mut slot = WheelSlot::new(24, "Colour 1");
        assert!(slot.colours().is_empty());
        slot.colour = Some([255, 120, 0]);
        assert_eq!(slot.colours(), vec![(255, 120, 0)]);
        assert_eq!(WheelSlot::new(10, "Filters\\rose_pink_02").colours(), vec![(255, 110, 180)]);
        assert_eq!(WheelSlot::new(10, "Red / White").name(), "Red / White");
        assert_eq!(WheelSlot::new(10, "free\\RW").name(), "RW");
        let def = FixtureDef {
            channels: vec![ChannelDef { name: "Colour".into(), role: ChannelRole::Color1, ranges: vec![ChannelRange::new(20, 29, "Colour 1")], ..Default::default() }],
            ..Default::default()
        };
        let wheel = Wheel { channel: 0, slots: vec![slot] };
        // any value in the slot's range gives the picked colour
        assert_eq!(def.wheel_colour(&wheel, 27), Some((255, 120, 0)));
        // half and half: both colours, mixed for the light's overall colour
        let mut split = WheelSlot::new(30, "Red / White");
        split.colour = Some([255, 0, 0]);
        split.colour2 = Some([255, 255, 255]);
        assert_eq!(split.colours(), vec![(255, 0, 0), (255, 255, 255)]);
        assert_eq!(def.wheel_colour(&Wheel { channel: 0, slots: vec![split] }, 30), Some((255, 255, 255)).and(mix_colours(&[(255, 0, 0), (255, 255, 255)])));
        // old files without the new fields still load
        let old: WheelSlot = serde_json::from_str(r#"{"value": 5, "label": "Red"}"#).unwrap();
        assert_eq!((old.colour, old.gobo), (None, None));
        assert!(!serde_json::to_string(&old).unwrap().contains("gobo"));
    }

    #[test]
    fn mode_names() {
        for l in ["Static colour", "Colour presets", "Fixed color", "Colour macro"] {
            assert!(is_presets_mode(l), "{l}");
        }
        for l in ["Off", "Jump", "Colour jump", "7 colour fade", "Sound active", "Strobe", "Auto colour change"] {
            assert!(!is_presets_mode(l), "{l}");
        }
        assert!(is_strobe_mode("Strobe slow to fast"));
        assert!(!is_strobe_mode("Sound strobe"));
    }

    /// Wheel slots named like the library's colour pictures get their colour; "Colour mixing" isn't the presets mode.
    #[test]
    fn colours_in_picture_names_and_mixing_modes() {
        assert_eq!(named_colours("DarkBlue"), vec![(0, 0, 200)]);
        assert_eq!(named_colours("lightblue"), vec![(90, 180, 255)]);
        assert_eq!(named_colours("blue1"), vec![(0, 60, 255)]);
        assert_eq!(named_colours("darkGreen"), vec![(0, 132, 0)]);
        assert!(named_colours("MediumBlue")[0].2 > 150);
        assert_eq!(named_colours("pink1"), vec![(255, 110, 180)]);
        assert_eq!(named_colours("Bleu"), vec![(0, 60, 255)]);
        assert_eq!(named_colours("R+G+B"), vec![(255, 0, 0), (0, 220, 0), (0, 60, 255)]);
        assert!(named_colours("B3").is_empty() && named_colours("Gobo 2").is_empty());
        assert!(!is_presets_mode("Colour mixing") && !is_presets_mode("RGB colour") && is_presets_mode("Static colour"));
    }

    /// Colour / gobo rows from cheap moving-head charts: effects aren't slots, "No function" is open, gobo names
    /// pick their drawn shape.
    #[test]
    fn wheel_rows_effects_open_and_gobo_shapes() {
        for l in ["Automatic colour change, slow to fast", "Gobo shake slow-fast", "Pattern jitter", "Pattern 1 dithering", "Rainbow effect", "Wheel rotation CW"] {
            assert!(is_wheel_effect(l), "{l}");
        }
        for l in ["Red", "Light blue", "Red / White", "Open", "Gobo 3", "All colours / effect dependent", "Red + Green + Blue"] {
            assert!(!is_wheel_effect(l), "{l}");
        }
        assert!(is_open_slot("No function", false) && is_open_slot("No function / open", false) && is_open_slot("Open", true));
        assert!(is_open_slot("White light", true) && !is_open_slot("White", false) && !is_open_slot("Red", false));
        assert_eq!(GoboShape::from_name("No function"), Some(GoboShape::Open));
        assert_eq!(GoboShape::from_name("Stars"), Some(GoboShape::Star));
        assert_eq!(GoboShape::from_name("Gobo 2: flower"), Some(GoboShape::Petals));
        assert_eq!(GoboShape::from_name("Gobo 3"), None);
        for s in GoboShape::ALL {
            assert_eq!(GoboShape::from_name(s.label()), Some(s), "{s:?}");
        }
    }
}
