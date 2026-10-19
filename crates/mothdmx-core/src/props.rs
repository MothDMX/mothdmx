//! Things in the room besides the lights, to build it up in the 3D stage: blocks (a DJ booth, a speaker, a stage
//! riser), tables, balls, round shapes (a pillar, a drum), sofas (straight or a corner sofa whose two sides stretch),
//! bar stools, doors (one, two or three leaves, kept against a wall), flatscreen TVs (on a stand or on a wall) and
//! speakers (cabinets, subwoofers, speakers on a pole, column speakers: cones laid out to fill their front) and potted
//! plants (a dragon tree, a snake plant, a spider plant, a cactus; small ones stand on a window's sill) and kitchen
//! things to stand on a box used as a worktop (a sink with a drainer and a mixer tap, an induction hob), things at home
//! (a fridge freezer, a bookcase, a sideboard, kitchen units, a floor lamp, a rug), a club and bar (a bar counter, a back
//! bar with bottles, a DJ booth with decks, a poser table, a truss) and air conditioning (on a wall, in the ceiling). Lights stand on them and beams land on them. Saved with the room (`Stage::props`); their meshes come
//! from `model3d::prop_pieces`, so the desktop and the web draw the same.
//!
//! A thing is made of convex parts (`Part`: a box, a ball, an upright round shape or a round one facing its front,
//! each sized, tipped and turned, in the
//! thing's colour or metal / dark legs: `Finish`), which both the meshes and the beams' hits are made from.

use crate::beam::Vec3;
use serde::{Deserialize, Serialize};

/// What shape a thing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropKind {
    /// A box: a DJ booth, a stage riser, a cupboard.
    #[default]
    Block,
    /// A top on four legs.
    Table,
    /// A ball (stretched to its size).
    Ball,
    /// Round and upright: a pillar, a drum, a round table.
    Round,
    /// A sofa: its back along its own back edge, an arm at each end, seat and back cushions (more as it gets longer).
    Sofa,
    /// An L-shaped sofa: backs along its back and left edges, its two sides stretch on their own (`Prop::seat` deep).
    CornerSofa,
    /// A bar stool: a metal base, pole and foot ring under a padded round seat.
    Stool,
    /// A door in its frame (`Prop::leaves`: single, double or triple), standing against a wall.
    Door,
    /// A window in its frame on a wall (`Prop::leaves` panes of glass: single, double or triple), a sill under it.
    Window,
    /// A flatscreen TV, its screen on its own front: on a stand (its feet at the bottom), or flat on a wall
    /// (`Prop::wall`: no stand, all of it screen).
    Tv,
    /// A speaker cabinet, its front (its own +y) filled with cones stacked under a horn (PA) or a dome tweeter
    /// (narrower than 35 cm: hi-fi, a studio monitor), a bass port when there is room left at the bottom.
    Speaker,
    /// A subwoofer: big cones side by side across its front, more as it gets wider.
    Sub,
    /// A speaker cabinet up on a pole: a round base on the floor; standing on something (a sub) the pole goes into it.
    PoleSpeaker,
    /// A slim column of small cones, as column PAs have.
    Column,
    /// A dragon tree in a big pot: three thin trunks, each with a tuft of long narrow leaves.
    DragonTree,
    /// A snake plant: upright sword leaves out of a pot.
    SnakePlant,
    /// A small spider plant: narrow leaves arching out of a little pot (a window sill, a shelf).
    SpiderPlant,
    /// A small cactus in a pot, with two arms.
    Cactus,
    /// A kitchen sink as in a UK kitchen: a stainless top with a bowl and a ridged drainer beside it, a mixer tap behind
    /// the bowl. It stands on a box (the worktop).
    Sink,
    /// An induction hob: a black glass top with four cooking zones and touch controls at the front. On a box.
    Hob,
    /// A tall fridge freezer: the fridge door over the freezer's, bar handles.
    Fridge,
    /// A bookcase: shelves of books in a wooden case.
    Bookcase,
    /// A sideboard or cupboard: doors along its front with handles, on a plinth.
    Cabinet,
    /// Kitchen base units: doors along the front under a dark worktop (sinks and hobs go on it).
    KitchenUnits,
    /// A floor lamp: a fabric shade on a pole over a round base.
    FloorLamp,
    /// A rug on the floor with a border.
    Rug,
    /// A bar counter: a top overhanging the customers' side (its front), a foot rail along it.
    Bar,
    /// A back bar: a cupboard with shelves of bottles over it in front of a mirror.
    BackBar,
    /// A DJ booth: a desk with two turntables and a mixer, the DJ behind it, its front to the crowd.
    DjBooth,
    /// A tall round poser table on a pole.
    PoserTable,
    /// A length of square box truss along its own x: four tubes braced on every side.
    Truss,
    /// A split air conditioner high on a wall.
    AcWall,
    /// A ceiling cassette air conditioner, set into the ceiling.
    AcCeiling,
}

impl PropKind {
    pub const ALL: [PropKind; 33] = [
        PropKind::Block,
        PropKind::Table,
        PropKind::Ball,
        PropKind::Round,
        PropKind::Sofa,
        PropKind::CornerSofa,
        PropKind::Stool,
        PropKind::Door,
        PropKind::Window,
        PropKind::Tv,
        PropKind::Speaker,
        PropKind::Sub,
        PropKind::PoleSpeaker,
        PropKind::Column,
        PropKind::DragonTree,
        PropKind::SnakePlant,
        PropKind::SpiderPlant,
        PropKind::Cactus,
        PropKind::Sink,
        PropKind::Hob,
        PropKind::Fridge,
        PropKind::Bookcase,
        PropKind::Cabinet,
        PropKind::KitchenUnits,
        PropKind::FloorLamp,
        PropKind::Rug,
        PropKind::Bar,
        PropKind::BackBar,
        PropKind::DjBooth,
        PropKind::PoserTable,
        PropKind::Truss,
        PropKind::AcWall,
        PropKind::AcCeiling,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PropKind::Block => "Block",
            PropKind::Table => "Table",
            PropKind::Ball => "Ball",
            PropKind::Round => "Round",
            PropKind::Sofa => "Sofa",
            PropKind::CornerSofa => "Corner sofa",
            PropKind::Stool => "Bar stool",
            PropKind::Door => "Door",
            PropKind::Window => "Window",
            PropKind::Tv => "TV",
            PropKind::Speaker => "Speaker",
            PropKind::Sub => "Subwoofer",
            PropKind::PoleSpeaker => "Speaker on a pole",
            PropKind::Column => "Column speaker",
            PropKind::DragonTree => "Dragon tree",
            PropKind::SnakePlant => "Snake plant",
            PropKind::SpiderPlant => "Spider plant",
            PropKind::Cactus => "Cactus",
            PropKind::Sink => "Kitchen sink",
            PropKind::Hob => "Induction hob",
            PropKind::Fridge => "Fridge freezer",
            PropKind::Bookcase => "Bookcase",
            PropKind::Cabinet => "Sideboard",
            PropKind::KitchenUnits => "Kitchen units",
            PropKind::FloorLamp => "Floor lamp",
            PropKind::Rug => "Rug",
            PropKind::Bar => "Bar counter",
            PropKind::BackBar => "Back bar",
            PropKind::DjBooth => "DJ booth",
            PropKind::PoserTable => "Poser table",
            PropKind::Truss => "Truss",
            PropKind::AcWall => "Wall air con",
            PropKind::AcCeiling => "Ceiling air con",
        }
    }

    /// The kinds a thing can be switched to (shapes among shapes, seats among seats; a door stays a door).
    pub fn family(self) -> &'static [PropKind] {
        use PropKind::*;
        match self {
            Block | Table | Ball | Round => &[Block, Table, Ball, Round],
            Sofa | CornerSofa | Stool => &[Sofa, CornerSofa, Stool],
            Door => &[Door],
            Window => &[Window],
            Tv => &[Tv],
            Speaker | Sub | PoleSpeaker | Column => &[Speaker, Sub, PoleSpeaker, Column],
            DragonTree | SnakePlant | SpiderPlant | Cactus => &[DragonTree, SnakePlant, SpiderPlant, Cactus],
            Sink | Hob => &[Sink, Hob],
            Cabinet | KitchenUnits => &[Cabinet, KitchenUnits],
            Bar | BackBar => &[Bar, BackBar],
            Fridge => &[Fridge],
            Bookcase => &[Bookcase],
            FloorLamp => &[FloorLamp],
            Rug => &[Rug],
            DjBooth => &[DjBooth],
            PoserTable => &[PoserTable],
            Truss => &[Truss],
            AcWall => &[AcWall],
            AcCeiling => &[AcCeiling],
        }
    }

    /// Whether it is a kitchen thing, added on top of a box (`Stage::on_worktop`).
    pub fn kitchen(self) -> bool {
        matches!(self, PropKind::Sink | PropKind::Hob)
    }

    /// The 3D stage's ribbon group that adds it (`group_of` for a ready-made one).
    pub fn group(self) -> &'static str {
        use PropKind::*;
        if self.speaker() {
            "Speakers"
        } else if self.plant() {
            "Plants"
        } else if self.kitchen() || self == KitchenUnits {
            "Kitchen"
        } else if matches!(self, Fridge | Bookcase | Cabinet | FloorLamp | Rug) {
            "Home"
        } else if matches!(self, Bar | BackBar | DjBooth | PoserTable | Truss) {
            "Club & bar"
        } else if matches!(self, AcWall | AcCeiling) {
            "Air con"
        } else {
            "Add to the room"
        }
    }

    /// Whether it is kept up against the ceiling (a ceiling air con): `Stage::fit_prop` puts it there.
    pub fn on_ceiling(self) -> bool {
        self == PropKind::AcCeiling
    }

    /// Whether kitchen things go on top of it when added (`Stage::on_worktop`): a box, kitchen units, a sideboard.
    pub fn worktop(self) -> bool {
        matches!(self, PropKind::Block | PropKind::KitchenUnits | PropKind::Cabinet)
    }

    /// Whether it is a potted plant (the 3D stage's "Plants" group adds them).
    pub fn plant(self) -> bool {
        matches!(self, PropKind::DragonTree | PropKind::SnakePlant | PropKind::SpiderPlant | PropKind::Cactus)
    }

    /// Whether switching to it brings its usual size with it (a sub the size of a column speaker, a cactus the size of
    /// a tree look wrong).
    pub fn sized(self) -> bool {
        self.speaker() || self.plant() || self.kitchen() || matches!(self, PropKind::Cabinet | PropKind::KitchenUnits | PropKind::Bar | PropKind::BackBar)
    }

    /// Whether it is a speaker of some kind (the 3D stage's "Speakers" group adds them).
    pub fn speaker(self) -> bool {
        matches!(self, PropKind::Speaker | PropKind::Sub | PropKind::PoleSpeaker | PropKind::Column)
    }

    /// Whether you sit on it (its seat depth is a thing of its own for a corner sofa).
    pub fn sofa(self) -> bool {
        matches!(self, PropKind::Sofa | PropKind::CornerSofa)
    }
}

/// A thing in the room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prop {
    pub kind: PropKind,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The middle of its bottom, in the room (metres; z above the floor: on the floor, on another thing, or hung up).
    pub pos: Vec3,
    /// How wide (its own x), deep (its own y) and high it is.
    pub size: Vec3,
    /// How far it is turned round, in degrees clockwise seen from above.
    pub turn: f32,
    pub colour: [u8; 3],
    /// A corner sofa: how deep its seats are, from the back (0 = 90 cm).
    #[serde(skip_serializing_if = "is_zero")]
    pub seat: f32,
    /// A door or a window: how many leaves / panes (0 or 1 = single, 2 double, 3 triple).
    #[serde(skip_serializing_if = "is_zero_u8")]
    pub leaves: u8,
    /// A TV: hung flat on a wall (no stand) rather than standing on its stand.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub wall: bool,
    /// A sink: mirrored, its bowl on the left and the drainer on the right as you stand at it (`bowl_left`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    /// A door: glass panes in slim frames (patio or garden doors) rather than solid wood.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub glass: bool,
}

fn is_zero(x: &f32) -> bool {
    *x == 0.0
}

fn is_zero_u8(x: &u8) -> bool {
    *x == 0
}

impl Default for Prop {
    fn default() -> Self {
        Prop { kind: PropKind::Block, name: String::new(), pos: [0.0; 3], size: [0.5, 0.5, 0.5], turn: 0.0, colour: GREY, seat: 0.0, leaves: 0, wall: false, flip: false, glass: false }
    }
}

const WOOD: [u8; 3] = [0x8A, 0x63, 0x42];
const BLACK: [u8; 3] = [0x2A, 0x2D, 0x33];
const GREY: [u8; 3] = [0x6E, 0x76, 0x80];
const SILVER: [u8; 3] = [0xC4, 0xCA, 0xD2];
const STONE: [u8; 3] = [0xA8, 0xA2, 0x96];
const CHARCOAL: [u8; 3] = [0x4A, 0x4F, 0x58];
const WHITE: [u8; 3] = [0xE6, 0xE8, 0xEA];
const TERRACOTTA: [u8; 3] = [0xB0, 0x62, 0x40];

/// Colours a thing can be (name, colour).
pub const COLOURS: [(&str, [u8; 3]); 14] = [
    ("Wood", WOOD),
    ("Light wood", [0xC2, 0x9A, 0x6B]),
    ("Black", BLACK),
    ("Grey", GREY),
    ("Silver", SILVER),
    ("White", WHITE),
    ("Stone", STONE),
    ("Red", [0xB0, 0x3A, 0x3A]),
    ("Blue", [0x3A, 0x5E, 0xA8]),
    ("Green", [0x4A, 0x8A, 0x52]),
    ("Charcoal", CHARCOAL),
    ("Beige", [0xC8, 0xB8, 0x9C]),
    ("Teal", [0x2F, 0x7C, 0x80]),
    ("Terracotta", TERRACOTTA),
];

/// The things to add, ready-sized: (name, what it is for, the thing). `pos` is left at the middle of the floor; a
/// pillar is made as high as the room when added.
pub fn presets() -> Vec<(&'static str, &'static str, Prop)> {
    let p = |kind, name: &str, size: Vec3, colour| Prop { kind, name: name.into(), size, colour, ..Default::default() };
    vec![
        ("Table", "A table to stand lights on (1.2 × 0.7 m, 75 cm high)", p(PropKind::Table, "Table", [1.2, 0.7, 0.75], WOOD)),
        ("Stage riser", "A low platform (2 × 1 m, 40 cm high)", p(PropKind::Block, "Stage riser", [2.0, 1.0, 0.4], GREY)),
        ("Box", "A box or a cupboard (50 cm each way): drag its dots to any size", p(PropKind::Block, "Box", [0.5, 0.5, 0.5], GREY)),
        ("Round table", "A round table or a drum (80 cm across)", p(PropKind::Round, "Round table", [0.8, 0.8, 0.75], WOOD)),
        ("Pillar", "A round pillar from the floor to the ceiling", p(PropKind::Round, "Pillar", [0.35, 0.35, 2.6], STONE)),
        ("Ball", "A ball (50 cm): raise it to hang it like a mirror ball", p(PropKind::Ball, "Ball", [0.5, 0.5, 0.5], SILVER)),
        (
            "Corner sofa",
            "An L-shaped sofa (2.6 × 2 m): drag the end of either side to stretch it",
            Prop { seat: 0.9, ..p(PropKind::CornerSofa, "Corner sofa", [2.6, 2.0, 0.85], CHARCOAL) },
        ),
        ("Bar stool", "A bar stool (75 cm high): Copy it to make a row", p(PropKind::Stool, "Bar stool", [0.38, 0.38, 0.75], BLACK)),
        ("Door", "A door (90 cm wide, 2 m high): it goes against a wall, drag it along to where it is", door(1, "Door", 0.9)),
        ("Double door", "Double doors (1.6 m wide): against a wall", door(2, "Double door", 1.6)),
        ("Triple door", "Three doors side by side (2.4 m wide), like patio doors: against a wall", door(3, "Triple door", 2.4)),
        ("Window", "A window (1 m wide, 1.2 m high, 90 cm off the floor): on a wall, drag it along to where it is", window(1, "Window", 1.0)),
        ("Double window", "A window of two panes (1.6 m wide): on a wall", window(2, "Double window", 1.6)),
        ("Triple window", "A window of three panes (2.4 m wide), like a bay or a big living room window: on a wall", window(3, "Triple window", 2.4)),
        ("TV", "A 65-inch flatscreen TV on its stand: drag it onto a sideboard or a table", tv(false)),
        ("Wall TV", "A 65-inch flatscreen TV flat on a wall (its bottom 1.1 m up)", tv(true)),
        ("PA speaker", "A 15-inch PA speaker (75 cm high): drag it onto a table, the DJ booth or a sub to raise it", p(PropKind::Speaker, "PA speaker", [0.48, 0.42, 0.75], BLACK)),
        (
            "Speaker on a pole",
            "A PA speaker up on its pole (1.9 m to the top): drag it onto a subwoofer and the pole goes into the sub",
            p(PropKind::PoleSpeaker, "Speaker on a pole", [0.48, 0.42, 1.9], BLACK),
        ),
        ("Subwoofer", "An 18-inch subwoofer (60 cm high): put a speaker on a pole or a column speaker on top of it", p(PropKind::Sub, "Subwoofer", [0.55, 0.65, 0.6], BLACK)),
        ("Double sub", "A wide subwoofer with two 18-inch cones (1.1 m wide): drag it wider for more", p(PropKind::Sub, "Double sub", [1.1, 0.65, 0.6], BLACK)),
        ("Column speaker", "A slim column of small speakers (1 m high): drag it onto a subwoofer, as column PAs stand", p(PropKind::Column, "Column speaker", [0.12, 0.14, 1.0], BLACK)),
        ("Hi-fi speaker", "A floor-standing hi-fi speaker (1 m high)", p(PropKind::Speaker, "Hi-fi speaker", [0.22, 0.3, 1.0], WOOD)),
        ("Studio monitor", "A small speaker for a desk or the DJ booth (32 cm high): drag it onto them", p(PropKind::Speaker, "Studio monitor", [0.2, 0.25, 0.32], BLACK)),
        ("Dragon tree", "A tall dragon tree in a big pot (1.7 m high) for a corner of the room", p(PropKind::DragonTree, "Dragon tree", [0.8, 0.8, 1.7], GREY)),
        ("Snake plant", "A snake plant (80 cm high): on the floor, a sideboard or a wide window sill", p(PropKind::SnakePlant, "Snake plant", [0.35, 0.35, 0.8], WHITE)),
        ("Spider plant", "A small spider plant (30 cm high): drag it onto a window's sill, a shelf or a table", p(PropKind::SpiderPlant, "Spider plant", [0.32, 0.32, 0.3], WHITE)),
        ("Cactus", "A little cactus (30 cm high): drag it onto a window's sill or a table", p(PropKind::Cactus, "Cactus", [0.16, 0.16, 0.3], TERRACOTTA)),
        (
            "Kitchen sink",
            "A stainless sink with a drainer and a mixer tap (1 m × 50 cm): it goes on top of a box, your worktop",
            p(PropKind::Sink, "Kitchen sink", [1.0, 0.5, 0.32], SILVER),
        ),
        ("Induction hob", "A black glass induction hob with four zones (59 × 52 cm): it goes on top of a box, your worktop", p(PropKind::Hob, "Induction hob", [0.59, 0.52, 0.05], BLACK)),
        ("Kitchen units", "A run of kitchen base units under a worktop (2.4 m long): drag its ends to fit your kitchen", p(PropKind::KitchenUnits, "Kitchen units", [2.4, 0.6, 0.9], WHITE)),
        ("Fridge freezer", "A tall fridge freezer (60 cm wide, 1.8 m high)", p(PropKind::Fridge, "Fridge freezer", [0.6, 0.65, 1.8], WHITE)),
        ("Sofa", "A sofa (2 m long): drag its ends to make it longer, it gets more cushions", p(PropKind::Sofa, "Sofa", [2.0, 0.9, 0.85], CHARCOAL)),
        ("Armchair", "An armchair (90 cm wide)", p(PropKind::Sofa, "Armchair", [0.9, 0.85, 0.85], CHARCOAL)),
        ("Coffee table", "A low coffee table (1.1 × 0.6 m, 42 cm high)", p(PropKind::Table, "Coffee table", [1.1, 0.6, 0.42], WOOD)),
        ("Sideboard", "A sideboard with doors (1.6 m long, 80 cm high): a good place for a light", p(PropKind::Cabinet, "Sideboard", [1.6, 0.45, 0.8], WOOD)),
        ("Bookcase", "A bookcase full of books (80 cm wide, 1.8 m high)", p(PropKind::Bookcase, "Bookcase", [0.8, 0.3, 1.8], WOOD)),
        ("Floor lamp", "A floor lamp with a fabric shade (1.6 m high)", p(PropKind::FloorLamp, "Floor lamp", [0.45, 0.45, 1.6], BLACK)),
        ("Rug", "A rug on the floor (2 × 1.4 m)", p(PropKind::Rug, "Rug", [2.0, 1.4, 0.05], [0xB0, 0x3A, 0x3A])),
        ("Bar counter", "A bar counter (2.4 m long, 1.1 m high): its front is the customers' side, with a foot rail", p(PropKind::Bar, "Bar counter", [2.4, 0.7, 1.1], WOOD)),
        ("Back bar", "Shelves of bottles over a cupboard, a mirror behind (2.4 m long): put it against the wall behind the bar", p(PropKind::BackBar, "Back bar", [2.4, 0.45, 2.2], WOOD)),
        ("DJ booth", "A DJ booth with two decks and a mixer (1.8 m long): the DJ stands behind it, its front to the crowd", p(PropKind::DjBooth, "DJ booth", [1.8, 0.75, 1.05], BLACK)),
        ("Poser table", "A tall round table to stand at (1.1 m high): Copy it for a few", p(PropKind::PoserTable, "Poser table", [0.6, 0.6, 1.1], BLACK)),
        ("Truss", "A 3 m length of box truss, hung 2.2 m up: raise or lower it with its white dot, lights stand on it", Prop { pos: [0.0, 0.0, 2.2], ..p(PropKind::Truss, "Truss", [3.0, 0.29, 0.29], SILVER) }),
        ("Mirror ball", "A mirror ball hung up high (40 cm)", Prop { pos: [0.0, 0.0, 2.0], ..p(PropKind::Ball, "Mirror ball", [0.4, 0.4, 0.4], SILVER) }),
        ("Wall air con", "A split air conditioner high on a wall (85 cm wide): drag it along to where it is", Prop { pos: [0.0, 0.0, 2.0], ..p(PropKind::AcWall, "Wall air con", [0.85, 0.24, 0.29], WHITE) }),
        ("Ceiling air con", "A ceiling cassette air conditioner (70 cm square): it stays up in the ceiling", p(PropKind::AcCeiling, "Ceiling air con", [0.7, 0.7, 0.12], WHITE)),
    ]
}

/// The 3D stage's ribbon group for ready-made thing `name` (`presets()`): its kind's, but an armchair or a coffee table
/// is for the home and a mirror ball for a club.
pub fn group_of(name: &str, q: &Prop) -> &'static str {
    match name {
        "Armchair" | "Coffee table" | "Sofa" | "Corner sofa" => "Home",
        "Mirror ball" | "Stage riser" | "Bar stool" => "Club & bar",
        _ => q.kind.group(),
    }
}

/// A 65" TV (1.45 m wide): on its stand, or flat on a wall with its bottom 1.1 m up.
pub fn tv(wall: bool) -> Prop {
    let screen = TV_WIDE * 9.0 / 16.0 + 0.03;
    let (name, size, z) = if wall { ("Wall TV", [TV_WIDE, 0.06, screen], 1.1) } else { ("TV", [TV_WIDE, 0.25, screen + TV_STAND], 0.0) };
    Prop { kind: PropKind::Tv, name: name.into(), size, pos: [0.0, 0.0, z], colour: BLACK, wall, ..Default::default() }
}

const TV_WIDE: f32 = 1.45;
const TV_STAND: f32 = 0.08;

/// A window `wide` across of `panes` panes, 1.2 m high, its bottom 90 cm up, a sill 25 cm deep to stand plants on.
fn window(panes: u8, name: &str, wide: f32) -> Prop {
    Prop { kind: PropKind::Window, name: name.into(), size: [wide, 0.25, 1.2], pos: [0.0, 0.0, 0.9], colour: WHITE, leaves: panes, ..Default::default() }
}

fn door(leaves: u8, name: &str, wide: f32) -> Prop {
    Prop { kind: PropKind::Door, name: name.into(), size: [wide, 0.1, 2.05], colour: WOOD, leaves, ..Default::default() }
}

/// What a part's shape is, at size 2 each way round its middle (-1..1 on every axis).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Cube,
    Ball,
    /// Upright: round in x, y and flat on top and bottom.
    Tube,
    /// Facing its own front: round in x, z and flat at its back and front (a speaker's cone).
    Disc,
}

impl Unit {
    pub fn key(self) -> &'static str {
        match self {
            Unit::Cube => "cube",
            Unit::Ball => "ball",
            Unit::Tube => "tube",
            Unit::Disc => "disc",
        }
    }

    /// A round shape's axis and the two axes it is round in (None for a box or a ball).
    pub fn axes(self) -> Option<(usize, usize, usize)> {
        match self {
            Unit::Tube => Some((2, 0, 1)),
            Unit::Disc => Some((1, 0, 2)),
            Unit::Cube | Unit::Ball => None,
        }
    }
}

/// What a part looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    /// The thing's colour.
    Main,
    /// The thing's colour, upholstered: rounder edges (cushions, a sofa's back and arms, a stool's seat).
    Soft,
    /// The thing's colour in shadow (a sofa's base under the cushions).
    Under,
    /// Brushed metal (a stool's base and pole, door handles): a mid grey, so it doesn't shine in a dark room.
    Metal,
    /// Near black (feet).
    Dark,
    /// A TV's screen: dark glass with a blue tint.
    Screen,
    /// A speaker's cone: a dark grey, lighter than the cabinet round it.
    Cone,
    /// A window's glass: a cool grey-blue, like a window from inside.
    Glass,
    /// Leaves: a fresh green, and a deeper one (a snake plant, a cactus).
    Leaf,
    DarkLeaf,
    /// A plant's trunk.
    Bark,
    /// The soil in a pot.
    Soil,
    /// Polished metal (a tap).
    Chrome,
    /// A sink's bowl: the steel in its own shadow.
    Bowl,
    /// Printed marks: a hob's zones and controls.
    Mark,
    /// The thing's colour laid over a mark (the middle of a hob's zone, leaving a ring).
    Top,
    /// A dark hole (a sink's plug).
    Hole,
    /// A row of books, in one of a few colours.
    Book(u8),
    /// A bottle: green, amber, clear or blue.
    Bottle(u8),
    /// A lamp's fabric shade.
    Shade,
    /// A dark stone worktop.
    Worktop,
    /// A mirror.
    Mirror,
    /// The thing's colour on a brace (a truss's diagonals): not outlined.
    Strut,
}

impl Finish {
    /// Its colour on a thing of colour `main`.
    pub fn colour(self, main: [u8; 3]) -> [u8; 3] {
        match self {
            Finish::Main | Finish::Soft => main,
            Finish::Under => main.map(|c| (c as f32 * 0.7) as u8),
            Finish::Metal => [0x86, 0x8D, 0x96],
            Finish::Dark => [0x26, 0x28, 0x2C],
            Finish::Screen => [0x1E, 0x2C, 0x48],
            Finish::Cone => [0x44, 0x48, 0x50],
            Finish::Glass => [0x7E, 0x9C, 0xB8],
            Finish::Leaf => [0x4E, 0x8E, 0x3C],
            Finish::DarkLeaf => [0x35, 0x66, 0x3A],
            Finish::Bark => [0xA8, 0x8C, 0x6A],
            Finish::Soil => [0x4A, 0x36, 0x28],
            Finish::Chrome => [0xA8, 0xB0, 0xBA],
            Finish::Bowl => main.map(|c| (c as f32 * 0.62) as u8),
            Finish::Mark => [0x70, 0x76, 0x80],
            Finish::Top => main,
            Finish::Hole => [0x2A, 0x2C, 0x30],
            Finish::Book(k) => [[0x8C, 0x3A, 0x34], [0x2E, 0x4C, 0x7A], [0x3E, 0x6A, 0x48], [0xC8, 0xA8, 0x60], [0x5A, 0x48, 0x6E], [0xD8, 0xD0, 0xC0]][k as usize % 6],
            Finish::Bottle(k) => [[0x2E, 0x6A, 0x3A], [0x8A, 0x52, 0x1E], [0xB8, 0xC8, 0xCC], [0x2A, 0x50, 0x8A]][k as usize % 4],
            Finish::Shade => [0xEC, 0xE0, 0xC8],
            Finish::Worktop => [0x3A, 0x3C, 0x42],
            Finish::Mirror => [0x9C, 0xAC, 0xBC],
            Finish::Strut => main,
        }
    }
}

/// One convex part of a thing: `unit` with its middle at `mid`, `half` its half sizes along its own axes, tipped by
/// `tilt` round its own x (radians: its own y towards up, a leaf rising) and then turned round the room's z by `yaw`
/// (radians, anticlockwise seen from above).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub unit: Unit,
    pub finish: Finish,
    pub mid: Vec3,
    pub half: Vec3,
    pub yaw: f32,
    pub tilt: f32,
}

/// Direction `v` turned round the room's z by `yaw` (anticlockwise seen from above).
fn turn_by(yaw: f32, v: Vec3) -> Vec3 {
    let (s, c) = yaw.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}

/// Direction `v` tipped round x by `tilt` (its y towards z).
fn tip_by(tilt: f32, v: Vec3) -> Vec3 {
    let (s, c) = tilt.sin_cos();
    [v[0], v[1] * c - v[2] * s, v[1] * s + v[2] * c]
}

impl Part {
    /// Direction `v` in the room turned into the part's own axes (not scaled).
    pub fn unturn(&self, v: Vec3) -> Vec3 {
        tip_by(-self.tilt, turn_by(-self.yaw, v))
    }

    /// The part's own direction `v` in the room.
    pub fn turned(&self, v: Vec3) -> Vec3 {
        turn_by(self.yaw, tip_by(self.tilt, v))
    }

    /// Whether the 3D views draw its hidden stretches dashed (not leaves: a plant would be a scribble).
    pub fn outlined(&self) -> bool {
        !matches!(self.finish, Finish::Leaf | Finish::DarkLeaf | Finish::Book(_) | Finish::Bottle(_) | Finish::Strut) && !self.decal()
    }

    /// Whether it lies flat on the solid part before it (a sink's bowl, a hob's marks): drawn over that part, never
    /// under it (the desktop draws parts far ones first).
    pub fn decal(&self) -> bool {
        matches!(self.finish, Finish::Mark | Finish::Bowl | Finish::Top | Finish::Hole)
    }

    /// A point of the unit shape (-1..1) in the room.
    pub fn point(&self, u: Vec3) -> Vec3 {
        let t = self.turned([u[0] * self.half[0], u[1] * self.half[1], u[2] * self.half[2]]);
        [self.mid[0] + t[0], self.mid[1] + t[1], self.mid[2] + t[2]]
    }

    /// How far along `r` a ray from `p` first goes into the part (in lengths of `r`); None when it misses or starts
    /// inside it.
    pub fn hit(&self, p: Vec3, r: Vec3) -> Option<f32> {
        let rel = self.unturn([p[0] - self.mid[0], p[1] - self.mid[1], p[2] - self.mid[2]]);
        let dir = self.unturn(r);
        let o: Vec3 = std::array::from_fn(|i| rel[i] / self.half[i].max(1e-4));
        let d: Vec3 = std::array::from_fn(|i| dir[i] / self.half[i].max(1e-4));
        // the stretch of the ray between two flat sides -1..1 along axis i
        let slab = |i: usize| -> Option<(f32, f32)> {
            if d[i].abs() < 1e-9 {
                return (o[i].abs() <= 1.0).then_some((f32::NEG_INFINITY, f32::INFINITY));
            }
            let (a, b) = ((-1.0 - o[i]) / d[i], (1.0 - o[i]) / d[i]);
            Some((a.min(b), a.max(b)))
        };
        // the stretch inside a round shape over the axes `ax` (two: a tube's or a disc's sides, all three: the ball)
        let round = |ax: &[usize]| -> Option<(f32, f32)> {
            let a: f32 = ax.iter().map(|&i| d[i] * d[i]).sum();
            let b: f32 = ax.iter().map(|&i| 2.0 * o[i] * d[i]).sum();
            let c: f32 = ax.iter().map(|&i| o[i] * o[i]).sum::<f32>() - 1.0;
            if a < 1e-12 {
                return (c <= 0.0).then_some((f32::NEG_INFINITY, f32::INFINITY));
            }
            let disc = b * b - 4.0 * a * c;
            if disc < 0.0 {
                return None;
            }
            let q = disc.sqrt();
            Some(((-b - q) / (2.0 * a), (-b + q) / (2.0 * a)))
        };
        let spans: Vec<(f32, f32)> = match self.unit {
            Unit::Cube => vec![slab(0)?, slab(1)?, slab(2)?],
            Unit::Ball => vec![round(&[0, 1, 2])?],
            Unit::Tube => vec![round(&[0, 1])?, slab(2)?],
            Unit::Disc => vec![round(&[0, 2])?, slab(1)?],
        };
        let near = spans.iter().map(|s| s.0).fold(f32::NEG_INFINITY, f32::max);
        let far = spans.iter().map(|s| s.1).fold(f32::INFINITY, f32::min);
        (near > 1e-5 && near <= far).then_some(near)
    }
}

/// How thick a table's top is.
fn table_top(p: &Prop) -> f32 {
    (p.size[2] * 0.2).min(0.04)
}

/// The parts of a thing as they are made, in its own axes from the middle of its bottom.
struct Build<'a> {
    p: &'a Prop,
    parts: Vec<Part>,
}

impl Build<'_> {
    /// A part over `x`, `y`, `z` (from .. to, in the thing's own axes); nothing when it would be too thin to see.
    fn put(&mut self, unit: Unit, finish: Finish, x: [f32; 2], y: [f32; 2], z: [f32; 2]) {
        if x[1] - x[0] < 0.005 || y[1] - y[0] < 0.005 || z[1] - z[0] < 0.005 {
            return;
        }
        let mid = self.p.world([(x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0, (z[0] + z[1]) / 2.0]);
        self.parts.push(Part { unit, finish, mid, half: [(x[1] - x[0]) / 2.0, (y[1] - y[0]) / 2.0, (z[1] - z[0]) / 2.0], yaw: self.p.yaw(), tilt: 0.0 });
    }

    /// A `unit` from `from` to `to` (in the thing's own axes) along its own `axis` (1: y, a leaf; 2: z, a stem), `r` its
    /// half sizes across.
    fn along(&mut self, unit: Unit, finish: Finish, from: Vec3, to: Vec3, r: [f32; 2], axis: usize) {
        let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if len < 0.005 {
            return;
        }
        let dir = d.map(|v| v / len);
        let flat = dir[0].hypot(dir[1]);
        // the tilt and yaw that put the own axis along `dir` (a level part keeps the yaw 0)
        let (tilt, yaw, half) = if axis == 2 {
            (dir[2].clamp(-1.0, 1.0).acos(), if flat > 1e-6 { dir[0].atan2(-dir[1]) } else { 0.0 }, [r[0], r[1], len / 2.0])
        } else {
            (dir[2].clamp(-1.0, 1.0).asin(), if flat > 1e-6 { (-dir[0]).atan2(dir[1]) } else { 0.0 }, [r[0], len / 2.0, r[1]])
        };
        let mid = self.p.world([(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0, (from[2] + to[2]) / 2.0]);
        self.parts.push(Part { unit, finish, mid, half, yaw: self.p.yaw() + yaw, tilt });
    }

    /// A part however thin (marks printed on a top: a hob's zones), over `x`, `y`, `z`.
    fn thin(&mut self, unit: Unit, finish: Finish, x: [f32; 2], y: [f32; 2], z: [f32; 2]) {
        let mid = self.p.world([(x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0, (z[0] + z[1]) / 2.0]);
        self.parts.push(Part { unit, finish, mid, half: [(x[1] - x[0]) / 2.0, (y[1] - y[0]) / 2.0, (z[1] - z[0]) / 2.0], yaw: self.p.yaw(), tilt: 0.0 });
    }

    /// A narrow leaf `len` long from `base`, heading `a` round from the thing's front (radians, clockwise seen from
    /// above) and rising at `rise` (radians, below 0: drooping), `wide` across.
    fn leaf(&mut self, finish: Finish, base: Vec3, a: f32, rise: f32, len: f32, wide: f32) {
        let (s, c) = rise.sin_cos();
        let to = [base[0] + len * c * a.sin(), base[1] + len * c * a.cos(), base[2] + len * s];
        self.along(Unit::Ball, finish, base, to, [wide / 2.0, (wide * 0.12).clamp(0.0015, 0.004)], 1);
    }

    /// A round pot `r` across its rim's half and `high` tall, filled with soil to the top.
    fn pot(&mut self, r: f32, high: f32) {
        let rim = (high * 0.1).clamp(0.008, 0.03);
        self.put(Unit::Tube, Finish::Main, [-r * 0.86, r * 0.86], [-r * 0.86, r * 0.86], [0.0, high - rim]);
        self.put(Unit::Tube, Finish::Main, [-r, r], [-r, r], [high - rim, high - 0.004]);
        self.put(Unit::Tube, Finish::Soil, [-r * 0.86, r * 0.86], [-r * 0.86, r * 0.86], [high - rim, high]);
    }

    /// A tuft of `n` narrow leaves `len` long round `at`: the middle ones standing up, the outer ones drooping.
    fn tuft(&mut self, at: Vec3, len: f32, n: usize, turn: f32) {
        for k in 0..n {
            let f = k as f32 / (n - 1).max(1) as f32;
            let jiggle = ((k * 37 + 11) % 13) as f32 / 12.0;
            let rise = (72.0 - 100.0 * f.powf(0.8) + 8.0 * (jiggle - 0.5)).to_radians();
            self.leaf(Finish::Leaf, at, turn + k as f32 * 2.399_963, rise, len * (0.78 + 0.22 * jiggle), (len * 0.06).clamp(0.008, 0.025));
        }
    }

    fn cube(&mut self, finish: Finish, x: [f32; 2], y: [f32; 2], z: [f32; 2]) {
        self.put(Unit::Cube, finish, x, y, z);
    }

    /// A round driver `dia` across, its middle at (`x`, `z`) on a front at `y`, standing out of it up to `t`: a metal
    /// rim, the cone in it, a dust cap in the middle.
    fn driver(&mut self, x: f32, z: f32, dia: f32, y: f32, t: f32) {
        let r = dia / 2.0;
        self.put(Unit::Disc, Finish::Metal, [x - r, x + r], [y, y + t * 0.45], [z - r, z + r]);
        self.put(Unit::Disc, Finish::Cone, [x - r * 0.86, x + r * 0.86], [y, y + t * 0.7], [z - r * 0.86, z + r * 0.86]);
        self.put(Unit::Disc, Finish::Dark, [x - r * 0.3, x + r * 0.3], [y, y + t], [z - r * 0.3, z + r * 0.3]);
    }

    /// A speaker cabinet over `x`, `y`, `z`, its drivers on its front (+y): cones stacked down from a horn (35 cm
    /// wide or more) or a dome tweeter at the top, a bass port under them when there is room.
    fn speaker(&mut self, x: [f32; 2], y: [f32; 2], z: [f32; 2]) {
        let (w, h) = (x[1] - x[0], z[1] - z[0]);
        let t = ((y[1] - y[0]) * 0.1).clamp(0.004, 0.025);
        let front = y[1] - t;
        self.cube(Finish::Main, x, [y[0], front], z);
        let mx = (x[0] + x[1]) / 2.0;
        let m = (w.min(h) * 0.08).clamp(0.008, 0.05);
        let dia = (w - 2.0 * m).min((h - 2.0 * m) * 0.62);
        if dia < 0.02 {
            return;
        }
        let gap = dia * 0.05;
        // the horn or tweeter's place at the top
        let tz = dia * 0.55;
        let tc = z[1] - m - tz / 2.0;
        if w >= 0.35 {
            let (hw, hh) = (dia * 0.42, tz * 0.4);
            self.cube(Finish::Under, [mx - hw, mx + hw], [front, front + t * 0.4], [tc - hh, tc + hh]);
            self.cube(Finish::Dark, [mx - hw * 0.8, mx + hw * 0.8], [front, front + t * 0.6], [tc - hh * 0.65, tc + hh * 0.65]);
        } else {
            self.driver(mx, tc, (tz * 0.8).min(dia * 0.4), front, t * 0.8);
        }
        let below = h - 2.0 * m - tz;
        let n = ((below + gap) / (dia + gap)).floor().clamp(1.0, 3.0) as usize;
        let mut low = z[1] - m - tz;
        for _ in 0..n {
            self.driver(mx, low - gap - dia / 2.0, dia, front, t);
            low -= gap + dia;
        }
        let left = low - gap - z[0] - m;
        if left > dia * 0.4 {
            let port = (dia * 0.35).min(left * 0.7);
            let pz = z[0] + m + left / 2.0;
            self.put(Unit::Disc, Finish::Dark, [mx - port / 2.0, mx + port / 2.0], [front, front + t * 0.3], [pz - port / 2.0, pz + port / 2.0]);
        }
    }

    /// Doors across `x` (as many as fit about 55 cm each) on a front at `front` standing out to `out`, over `z`, a
    /// small bar handle near the top of each.
    fn doors(&mut self, x: [f32; 2], front: f32, out: f32, z: [f32; 2]) {
        let n = ((x[1] - x[0]) / 0.55).round().clamp(1.0, 12.0) as usize;
        let step = (x[1] - x[0]) / n as f32;
        for k in 0..n {
            let (a, b) = (x[0] + k as f32 * step + 0.002, x[0] + (k + 1) as f32 * step - 0.002);
            self.cube(Finish::Main, [a, b], [front, out - 0.006], [z[0] + 0.004, z[1] - 0.004]);
            let mid = (a + b) / 2.0;
            let hz = (z[1] - 0.06).max(z[0] + 0.02);
            self.cube(Finish::Metal, [mid - 0.05, mid + 0.05], [out - 0.006, out], [hz - 0.008, hz + 0.008]);
        }
    }

    /// A low cupboard over `x`, `y` from the floor to `top`: a plinth set back, the body, doors, and a top `slab` thick
    /// in `finish` reaching to the front.
    fn cupboard(&mut self, x: [f32; 2], y: [f32; 2], top: f32, slab: f32, finish: Finish) {
        let kick = (top * 0.12).clamp(0.03, 0.1);
        let front = y[1] - 0.025;
        self.cube(Finish::Dark, [x[0] + 0.03, x[1] - 0.03], [y[0], front - 0.04], [0.0, kick]);
        self.cube(Finish::Main, x, [y[0], front], [kick, top - slab]);
        self.doors(x, front, y[1] - 0.004, [kick, top - slab]);
        self.cube(finish, x, y, [top - slab, top]);
    }

    /// A small dark foot under a sofa at (`x`, `y`).
    fn foot(&mut self, x: f32, y: f32, high: f32) {
        self.cube(Finish::Dark, [x - 0.025, x + 0.025], [y - 0.025, y + 0.025], [0.0, high]);
    }
}

/// `from..to` split into cushions about 65 cm long, a seam between them.
fn cushions(from: f32, to: f32) -> Vec<[f32; 2]> {
    let len = to - from;
    if len < 0.1 {
        return Vec::new();
    }
    let n = (len / 0.65).round().clamp(1.0, 8.0) as usize;
    let (step, gap) = (len / n as f32, 0.012);
    (0..n).map(|i| [from + i as f32 * step + gap / 2.0, from + (i + 1) as f32 * step - gap / 2.0]).collect()
}

/// A sofa's sizes, for seats `depth` deep, `high` to the top of its back, the shortest run of seats `run` long.
struct SofaSize {
    /// How high its feet are.
    foot: f32,
    /// How thick its back is.
    back: f32,
    /// How wide an arm is, and how high.
    arm: f32,
    arm_high: f32,
    /// The top of the seat cushions, and how thick they are.
    seat: f32,
    cushion: f32,
    /// How thick the back cushions are (0: no room for them).
    back_cushion: f32,
}

fn sofa_size(depth: f32, high: f32, run: f32) -> SofaSize {
    let foot = (high * 0.07).clamp(0.02, 0.06);
    let back = (depth * 0.18).clamp(0.08, 0.22);
    let seat = (high * 0.52).clamp(foot + 0.06, 0.48);
    let cushion = ((seat - foot) * 0.4).min(0.14);
    let back_cushion = if high - seat > 0.12 { (depth * 0.18).clamp(0.06, 0.2).min((depth - back) * 0.4) } else { 0.0 };
    SofaSize { foot, back, arm: (run * 0.1).clamp(0.06, 0.2), arm_high: (seat + 0.2).min(high), seat, cushion, back_cushion }
}

impl Prop {
    /// Its turn as a part's yaw (anticlockwise, radians).
    pub fn yaw(&self) -> f32 {
        -self.turn.to_radians()
    }

    /// Whether it is kept flat against a wall (a door, a TV on a wall).
    pub fn against_wall(&self) -> bool {
        matches!(self.kind, PropKind::Door | PropKind::Window | PropKind::AcWall) || (self.kind == PropKind::Tv && self.wall)
    }

    /// Whether it shows from `eye`: a thing flat on a wall shows only while that wall does (from inside the room; the
    /// 3D views leave out the near walls, so a door on one would stand in the way).
    pub fn seen_from(&self, eye: Vec3) -> bool {
        if !self.against_wall() {
            return true;
        }
        let inward = self.inward();
        inward[0] * (eye[0] - self.pos[0]) + inward[1] * (eye[1] - self.pos[1]) >= 0.0
    }

    /// Its own front (+y) in the room: for a thing on a wall, the way into the room.
    pub fn inward(&self) -> Vec3 {
        turn_by(self.yaw(), [0.0, 1.0, 0.0])
    }

    /// A door's leaves or a window's panes (1 to 3).
    pub fn leaf_count(&self) -> usize {
        self.leaves.clamp(1, 3) as usize
    }

    /// A sink: whether its bowl is on the left as you stand at it (facing its back, the drainer on the right).
    pub fn bowl_left(&self) -> bool {
        self.flip
    }

    /// A corner sofa's seat depth, kept to what fits.
    pub fn seat_depth(&self) -> f32 {
        let room = (self.size[0].min(self.size[1]) - 0.1).max(0.2);
        (if self.seat > 0.0 { self.seat } else { 0.9 }).clamp(0.2, room)
    }

    /// Its convex parts.
    pub fn parts(&self) -> Vec<Part> {
        use Finish::*;
        let [w, d, h] = self.size.map(|s| s.max(0.01));
        let (x0, x1, y0, y1) = (-w / 2.0, w / 2.0, -d / 2.0, d / 2.0);
        let mut b = Build { p: self, parts: Vec::new() };
        match self.kind {
            PropKind::Block => b.cube(Main, [x0, x1], [y0, y1], [0.0, h]),
            PropKind::Ball => b.put(Unit::Ball, Main, [x0, x1], [y0, y1], [0.0, h]),
            PropKind::Round => b.put(Unit::Tube, Main, [x0, x1], [y0, y1], [0.0, h]),
            PropKind::Table => {
                let top = table_top(self);
                let leg = (w.min(d) * 0.08).clamp(0.02, 0.06);
                let inset = leg / 2.0 + (w.min(d) * 0.05).min(0.05);
                b.cube(Main, [x0, x1], [y0, y1], [h - top, h]);
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let (x, y) = (sx * (w / 2.0 - inset).max(0.0), sy * (d / 2.0 - inset).max(0.0));
                    b.cube(Main, [x - leg / 2.0, x + leg / 2.0], [y - leg / 2.0, y + leg / 2.0], [0.0, h - top]);
                }
            }
            PropKind::Stool => {
                let (rx, ry) = (w / 2.0, d / 2.0);
                let seat = (h * 0.08).clamp(0.03, 0.08);
                let pole = (w.min(d) * 0.07).clamp(0.012, 0.035);
                b.put(Unit::Tube, Metal, [-rx * 0.8, rx * 0.8], [-ry * 0.8, ry * 0.8], [0.0, 0.025]);
                b.put(Unit::Tube, Metal, [-pole, pole], [-pole, pole], [0.025, h - seat]);
                if h > 0.45 {
                    let z = h * 0.4;
                    b.put(Unit::Tube, Metal, [-rx * 0.75, rx * 0.75], [-ry * 0.75, ry * 0.75], [z, z + 0.02]);
                }
                b.put(Unit::Tube, Soft, [-rx, rx], [-ry, ry], [h - seat, h]);
            }
            PropKind::Sofa => {
                // the back along its own back edge (its seats face its front), an arm at each end
                let s = sofa_size(d, h, w);
                let (ia, ib, yb) = (x0 + s.arm, x1 - s.arm, y0 + s.back);
                let base = s.seat - s.cushion;
                b.cube(Soft, [x0, x1], [y0, yb], [s.foot, h]);
                b.cube(Soft, [x0, ia], [yb, y1], [s.foot, s.arm_high]);
                b.cube(Soft, [ib, x1], [yb, y1], [s.foot, s.arm_high]);
                b.cube(Under, [ia, ib], [yb, y1], [s.foot, base]);
                for c in cushions(ia, ib) {
                    b.cube(Soft, c, [yb, y1 - 0.01], [base, s.seat]);
                    b.cube(Soft, c, [yb, yb + s.back_cushion], [s.seat, h - 0.03]);
                }
                for (x, y) in [(x0 + 0.05, y0 + 0.05), (x1 - 0.05, y0 + 0.05), (x1 - 0.05, y1 - 0.05), (x0 + 0.05, y1 - 0.05)] {
                    b.foot(x, y, s.foot);
                }
            }
            PropKind::Door => {
                // the frame (a post each side and the top) round the leaves, a handle on both faces of each leaf on
                // the side towards the middle of the doorway; a glass door's leaves are slim frames round a pane, its
                // handles upright bars on the frame
                let f = (w * 0.06).clamp(0.03, 0.07).min(h * 0.05);
                b.cube(Under, [x0, x0 + f], [y0, y1], [0.0, h]);
                b.cube(Under, [x1 - f, x1], [y0, y1], [0.0, h]);
                b.cube(Under, [x0 + f, x1 - f], [y0, y1], [h - f, h]);
                let n = self.leaf_count();
                let (ly0, ly1) = (y0 + d * 0.3, y1 - d * 0.3);
                let step = (w - 2.0 * f) / n as f32;
                for k in 0..n {
                    let (a, z) = (x0 + f + k as f32 * step + 0.003, x0 + f + (k + 1) as f32 * step - 0.003);
                    let (bottom, top) = (0.005, h - f);
                    // the handle's side: the right edge of a single door, the edges where a pair meets
                    let right = if n == 1 { true } else { (k as f32 + 0.5) < n as f32 / 2.0 };
                    let hz = (h * 0.5).min(1.0);
                    if self.glass {
                        let side = ((z - a) * 0.12).clamp(0.03, 0.08);
                        let (rail, kick) = (side, (side * 1.6).min((top - bottom) * 0.2));
                        b.cube(Main, [a, a + side], [ly0, ly1], [bottom, top]);
                        b.cube(Main, [z - side, z], [ly0, ly1], [bottom, top]);
                        b.cube(Main, [a + side, z - side], [ly0, ly1], [top - rail, top]);
                        b.cube(Main, [a + side, z - side], [ly0, ly1], [bottom, bottom + kick]);
                        let gy = (ly0 + ly1) / 2.0;
                        b.cube(Glass, [a + side, z - side], [gy - 0.004, gy + 0.004], [bottom + kick, top - rail]);
                        let at = if right { z - side / 2.0 } else { a + side / 2.0 };
                        let tall = ((top - bottom) * 0.12).min(0.25);
                        for (s0, s1) in [(ly0 - 0.03, ly0), (ly1, ly1 + 0.03)] {
                            b.cube(Metal, [at - 0.01, at + 0.01], [s0, s1], [hz - tall, hz + tall]);
                        }
                    } else {
                        b.cube(Main, [a, z], [ly0, ly1], [bottom, top]);
                        let at = if right { z - 0.09 } else { a + 0.09 };
                        for (s0, s1) in [(ly0 - 0.03, ly0), (ly1, ly1 + 0.03)] {
                            b.cube(Metal, [at - 0.06, at + 0.06], [s0, s1], [hz - 0.012, hz + 0.012]);
                        }
                    }
                }
            }
            PropKind::Window => {
                // a sill along the bottom standing out into the room, the frame round the opening near the wall, the
                // panes of glass in it split by mullions, a handle on the room side of each pane towards the middle
                let sill = self.sill();
                let f = (w.min(h) * 0.05).clamp(0.03, 0.06).min(w / 6.0);
                let (fy0, fy1) = (y0, y0 + self.frame_depth());
                b.cube(Main, [x0, x1], [y0, y1], [0.0, sill]);
                b.cube(Main, [x0, x0 + f], [fy0, fy1], [sill, h]);
                b.cube(Main, [x1 - f, x1], [fy0, fy1], [sill, h]);
                b.cube(Main, [x0 + f, x1 - f], [fy0, fy1], [h - f, h]);
                b.cube(Main, [x0 + f, x1 - f], [fy0, fy1], [sill, sill + f]);
                let n = self.leaf_count();
                let bar = f * 0.7;
                let step = (w - 2.0 * f - (n - 1) as f32 * bar) / n as f32;
                let (gy, hz) = ((fy0 + fy1) / 2.0, (sill + h) / 2.0);
                for k in 0..n {
                    let a = x0 + f + k as f32 * (step + bar);
                    if k > 0 {
                        b.cube(Main, [a - bar, a], [fy0, fy1], [sill + f, h - f]);
                    }
                    b.cube(Glass, [a, a + step], [gy - 0.004, gy + 0.004], [sill + f, h - f]);
                    let right = if n == 1 { true } else { (k as f32 + 0.5) < n as f32 / 2.0 };
                    let at = if right { a + step - 0.03 } else { a + 0.03 };
                    b.cube(Metal, [at - 0.012, at + 0.012], [fy1, fy1 + 0.02], [hz - 0.06, hz + 0.06]);
                }
            }
            PropKind::Tv => {
                // the panel (its frame in the TV's colour) with the glass on its front; on a stand, the screen at the
                // top over a neck and a foot plate, the panel in the middle of the stand's depth
                let t = d.min(0.045);
                let (py0, py1) = if self.wall { (y0, y0 + t) } else { (-t / 2.0, t / 2.0) };
                let screen_low = if self.wall { 0.0 } else { (h - (w * 9.0 / 16.0 + 0.03)).clamp(0.0, h * 0.8) };
                let bezel = (w.min(h - screen_low) * 0.012).clamp(0.004, 0.02);
                b.cube(Main, [x0, x1], [py0, py1], [screen_low, h]);
                b.cube(Screen, [x0 + bezel, x1 - bezel], [py1, py1 + 0.006], [screen_low + bezel, h - bezel]);
                if !self.wall && screen_low > 0.02 {
                    let foot = (w * 0.18).clamp(0.12, 0.4);
                    b.cube(Main, [-foot, foot], [y0, y1], [0.0, 0.015]);
                    b.cube(Main, [-0.03, 0.03], [-t / 2.0 - 0.02, -t / 2.0], [0.015, screen_low + 0.05]);
                }
            }
            PropKind::Speaker => b.speaker([x0, x1], [y0, y1], [0.0, h]),
            PropKind::Sub => {
                // cones side by side, as many as fit about one per its height across
                let t = (d * 0.1).clamp(0.004, 0.025);
                let front = y1 - t;
                b.cube(Main, [x0, x1], [y0, front], [0.0, h]);
                let m = (w.min(h) * 0.06).clamp(0.008, 0.05);
                let n = (w / h.max(0.01)).round().clamp(1.0, 4.0);
                let cell = (w - 2.0 * m) / n;
                let dia = (cell * 0.92).min(h - 2.0 * m);
                for k in 0..n as usize {
                    b.driver(x0 + m + cell * (k as f32 + 0.5), h / 2.0, dia, front, t);
                }
            }
            PropKind::PoleSpeaker => {
                // the cabinet at the top, the pole down from it to a round base (none on a sub: the pole goes in)
                let cab = (h * 0.45).min(w * 1.6).max(0.05);
                b.speaker([x0, x1], [y0, y1], [h - cab, h]);
                let pole = (w.min(d) * 0.04).clamp(0.01, 0.022);
                let base = if self.pos[2] < 0.01 { (h * 0.02).clamp(0.01, 0.03) } else { 0.0 };
                b.put(Unit::Tube, Metal, [-pole, pole], [-pole, pole], [base, h - cab]);
                let r = w.min(d) / 2.0 * 0.9;
                b.put(Unit::Tube, Dark, [-r, r], [-r, r], [0.0, base]);
            }
            PropKind::Column => {
                // small cones one over another from the bottom to the top
                let t = (d * 0.1).clamp(0.004, 0.02);
                let front = y1 - t;
                b.cube(Main, [x0, x1], [y0, front], [0.0, h]);
                let m = (w * 0.1).clamp(0.005, 0.03);
                let dia = w - 2.0 * m;
                if dia > 0.01 {
                    let gap = dia * 0.12;
                    let n = ((h - 2.0 * m + gap) / (dia + gap)).floor().clamp(1.0, 24.0) as usize;
                    let step = (h - 2.0 * m - dia) / (n.max(2) - 1) as f32;
                    for k in 0..n {
                        let z = if n == 1 { h / 2.0 } else { m + dia / 2.0 + step * k as f32 };
                        b.driver(0.0, z, dia, front, t);
                    }
                }
            }
            PropKind::DragonTree => {
                // three thin trunks leaning out of a big pot, a tuft of leaves on each, the tallest at the top
                let r = w.min(d) / 2.0;
                let ph = (h * 0.2).min(r * 0.9);
                b.pot(r * 0.5, ph);
                let top = r * 0.95;
                let trunks = [([-0.2, 0.0], [0.05, -0.05], h - top * 0.97 - 0.01, top, 22, 0.0), ([0.15, 0.1], [0.2, 0.08], h * 0.58, r * 0.75, 18, 1.0), ([0.0, -0.15], [0.15, -0.12], h * 0.38, r * 0.6, 14, 2.0)];
                for (base, lean, z, len, n, turn) in trunks {
                    let foot = [base[0] * r, base[1] * r, ph - 0.01];
                    let crown = [lean[0] * r, lean[1] * r, z.max(ph + 0.05)];
                    let thick = (r * 0.045).clamp(0.008, 0.022);
                    b.along(Unit::Tube, Bark, foot, crown, [thick, thick], 2);
                    b.tuft(crown, len.min(h - crown[2]), n, turn);
                }
            }
            PropKind::SnakePlant => {
                // upright sword leaves out of the soil, a little apart
                let r = w.min(d) / 2.0;
                let ph = (h * 0.3).min(r * 1.6);
                b.pot(r * 0.75, ph);
                for k in 0..9 {
                    let a = k as f32 * 2.399_963;
                    let jiggle = ((k * 29 + 5) % 11) as f32 / 10.0;
                    let base = [r * 0.22 * a.sin(), r * 0.22 * a.cos(), ph - 0.01];
                    let rise = (80.0 + 9.0 * jiggle).to_radians();
                    let len = (h - base[2]) * (0.7 + 0.3 * (1.0 - jiggle)) / rise.sin();
                    b.leaf(DarkLeaf, base, a, rise, len, (r * 0.18).clamp(0.015, 0.05));
                }
            }
            PropKind::SpiderPlant => {
                // narrow leaves arching out of a little pot, over its rim
                let r = w.min(d) / 2.0;
                let ph = (h * 0.45).min(r);
                b.pot(r * 0.5, ph);
                let at = [0.0, 0.0, ph - 0.005];
                for k in 0..20 {
                    let f = k as f32 / 19.0;
                    let jiggle = ((k * 37 + 3) % 13) as f32 / 12.0;
                    let rise = (60.0 - 85.0 * f + 10.0 * (jiggle - 0.5)).to_radians();
                    let reach = (r * 0.95).min((h - at[2]) / rise.sin().max(0.2)).min(at[2] / (-rise.sin()).max(0.2));
                    b.leaf(Leaf, at, k as f32 * 2.399_963, rise, reach * (0.75 + 0.25 * jiggle), (r * 0.06).clamp(0.006, 0.015));
                }
            }
            PropKind::Cactus => {
                // an upright body with a round top, two arms bent up from its sides
                let r = w.min(d) / 2.0;
                let ph = (h * 0.33).min(r * 1.4);
                b.pot(r * 0.75, ph);
                let body = r * 0.42;
                b.put(Unit::Tube, DarkLeaf, [-body, body], [-body, body], [ph - 0.01, h - body]);
                b.put(Unit::Ball, DarkLeaf, [-body, body], [-body, body], [h - 2.0 * body, h]);
                let arm = body * 0.5;
                for (side, z, up) in [(1.0, ph + (h - ph) * 0.35, (h - ph) * 0.3), (-1.0, ph + (h - ph) * 0.2, (h - ph) * 0.22)] {
                    let out = side * (r - arm * 1.1);
                    b.along(Unit::Tube, DarkLeaf, [side * body * 0.5, 0.0, z], [out, 0.0, z], [arm, arm], 2);
                    b.put(Unit::Tube, DarkLeaf, [out - arm, out + arm], [-arm, arm], [z - arm, z + up]);
                    b.put(Unit::Ball, DarkLeaf, [out - arm, out + arm], [-arm, arm], [z + up - arm, z + up + arm]);
                }
            }
            PropKind::Sink => {
                // the stainless top (an inset sink's rim), the bowl with its plug at its own -x end (on the right as you
                // stand at it; the other end when flipped), the drainer's ridges at the other, the mixer tap behind
                // the bowl: a base, a column, a swan-neck spout and a lever towards the drainer
                let s = if self.flip { -1.0 } else { 1.0 };
                let fx = |a: f32, z: f32| if self.flip { [-z, -a] } else { [a, z] };
                let top = 0.006;
                b.cube(Main, [x0, x1], [y0, y1], [0.0, top]);
                let edge = (w.min(d) * 0.08).clamp(0.02, 0.05);
                let back = (d * 0.2).clamp(0.05, 0.12);
                let bw = (w * 0.48).min(0.5).min(w - 2.0 * edge);
                let (bx0, bx1, by0, by1) = (x0 + edge, x0 + edge + bw, y0 + back, y1 - edge);
                b.thin(Unit::Cube, Bowl, fx(bx0, bx1), [by0, by1], [top, top + 0.002]);
                let (cx, cy) = ((bx0 + bx1) / 2.0, (by0 + by1) / 2.0);
                let plug = (bw.min(by1 - by0) * 0.08).clamp(0.015, 0.03);
                b.thin(Unit::Tube, Hole, fx(cx - plug, cx + plug), [cy - plug, cy + plug], [top, top + 0.003]);
                let (dx0, dx1) = (bx1 + edge, x1 - edge);
                if dx1 - dx0 > 0.1 {
                    let n = ((by1 - by0) / 0.05).floor().clamp(2.0, 9.0) as usize;
                    for k in 0..n {
                        let y = by0 + (by1 - by0) * (k as f32 + 0.5) / n as f32;
                        b.thin(Unit::Cube, Bowl, fx(dx0, dx1), [y - 0.004, y + 0.004], [top, top + 0.002]);
                    }
                }
                // the tap, as high as the thing is
                let (tx, ty) = (s * cx, y0 + back * 0.5);
                let reach = ((cy - ty) * 0.8).max(0.05);
                b.put(Unit::Tube, Chrome, [tx - 0.024, tx + 0.024], [ty - 0.024, ty + 0.024], [top, top + 0.025]);
                let neck = h - 0.025;
                if neck > top + 0.08 {
                    b.put(Unit::Tube, Chrome, [tx - 0.013, tx + 0.013], [ty - 0.013, ty + 0.013], [top + 0.02, neck]);
                    b.put(Unit::Ball, Chrome, [tx - 0.016, tx + 0.016], [ty - 0.016, ty + 0.016], [neck - 0.016, neck + 0.016]);
                    let spout = [tx, ty + reach, neck - 0.05];
                    b.along(Unit::Tube, Chrome, [tx, ty + 0.005, neck], spout, [0.011, 0.011], 2);
                    b.put(Unit::Tube, Chrome, [tx - 0.012, tx + 0.012], [spout[1] - 0.012, spout[1] + 0.012], [spout[2] - 0.04, spout[2]]);
                    b.along(Unit::Cube, Chrome, [tx + s * 0.012, ty, neck - 0.04], [tx + s * 0.06, ty - 0.01, neck - 0.02], [0.006, 0.01], 1);
                }
            }
            PropKind::Hob => {
                // the black glass, two zones down each side (the front ones bigger), touch controls along the front
                let glass = 0.006;
                b.cube(Main, [x0, x1], [y0, y1], [0.0, glass]);
                let cw = (w / 4.0).min(d / 4.0);
                for (sx, sy, big) in [(-1.0, 1.0, 1.0), (-1.0, -1.0, 0.8), (1.0, 1.0, 0.8), (1.0, -1.0, 1.0)] {
                    let (zx, zy) = (sx * w * 0.24, sy * d * 0.2 - d * 0.03);
                    let r = cw * 0.9 * big;
                    b.thin(Unit::Tube, Mark, [zx - r, zx + r], [zy - r, zy + r], [glass, glass + 0.002]);
                    let ri = r - 0.005;
                    b.thin(Unit::Tube, Top, [zx - ri, zx + ri], [zy - ri, zy + ri], [glass, glass + 0.003]);
                }
                let cy = y1 - (d * 0.06).max(0.02);
                for k in 0..7 {
                    let x = (k as f32 - 3.0) * w * 0.05;
                    b.thin(Unit::Tube, Mark, [x - 0.006, x + 0.006], [cy - 0.006, cy + 0.006], [glass, glass + 0.002]);
                }
            }
            PropKind::Fridge => {
                // the body, the freezer door at the bottom and the fridge's over it, a bar handle on each, a dark kick
                let kick = (h * 0.03).clamp(0.02, 0.05);
                let door = (d * 0.06).clamp(0.02, 0.05);
                let (front, out) = (y1 - door, y1 - 0.015);
                b.cube(Main, [x0, x1], [y0, front], [kick, h]);
                b.cube(Dark, [x0 + 0.03, x1 - 0.03], [y0 + 0.03, front], [0.0, kick]);
                let split = kick + (h - kick) * 0.38;
                b.cube(Main, [x0 + 0.003, x1 - 0.003], [front, out], [kick + 0.003, split - 0.005]);
                b.cube(Main, [x0 + 0.003, x1 - 0.003], [front, out], [split + 0.005, h - 0.003]);
                let hx = [x1 - 0.07, x1 - 0.05];
                b.cube(Metal, hx, [out, y1], [(split - 0.3).max(kick + 0.03), split - 0.06]);
                b.cube(Metal, hx, [out, y1], [split + 0.06, (split + 0.45).min(h - 0.05)]);
            }
            PropKind::Bookcase => {
                // a back, two sides, a top and a plinth; shelves, each with a few runs of books of different heights
                let t = (w * 0.025).clamp(0.012, 0.022);
                let plinth = (h * 0.035).clamp(0.03, 0.07);
                b.cube(Under, [x0, x1], [y0, y0 + 0.01], [0.0, h]);
                b.cube(Main, [x0, x0 + t], [y0, y1], [0.0, h]);
                b.cube(Main, [x1 - t, x1], [y0, y1], [0.0, h]);
                b.cube(Main, [x0 + t, x1 - t], [y0, y1], [h - t, h]);
                b.cube(Main, [x0 + t, x1 - t], [y0, y1], [0.0, plinth]);
                let n = ((h - plinth - t) / 0.33).round().max(1.0) as usize;
                let step = (h - plinth - t) / n as f32;
                for k in 0..n {
                    let floor = plinth + k as f32 * step;
                    if k > 0 {
                        b.cube(Main, [x0 + t, x1 - t], [y0 + 0.01, y1], [floor - t / 2.0, floor + t / 2.0]);
                    }
                    let (lo, hi) = (floor + if k > 0 { t / 2.0 } else { 0.0 }, floor + step - t / 2.0);
                    let mut at = x0 + t + 0.01;
                    let mut j = k * 7 + 3;
                    while at < x1 - t - 0.06 {
                        j = (j * 31 + 17) % 97;
                        let f = j as f32 / 96.0;
                        let wide = (0.06 + 0.14 * f).min(x1 - t - 0.005 - at);
                        let high = (hi - lo) * (0.6 + 0.32 * ((j * 13) % 10) as f32 / 9.0);
                        b.cube(Book((j % 6) as u8), [at, at + wide], [y0 + 0.02, y1 - 0.02 - 0.03 * f], [lo, lo + high]);
                        at += wide + if j % 4 == 0 { 0.05 } else { 0.004 };
                    }
                }
            }
            PropKind::Cabinet => b.cupboard([x0, x1], [y0, y1], h, (h * 0.03).clamp(0.015, 0.03), Main),
            PropKind::KitchenUnits => b.cupboard([x0, x1], [y0, y1], h, (h * 0.045).clamp(0.02, 0.04), Worktop),
            PropKind::FloorLamp => {
                let r = w.min(d) / 2.0;
                let shade = (h * 0.22).clamp(0.1, 0.4);
                b.put(Unit::Tube, Main, [-r * 0.6, r * 0.6], [-r * 0.6, r * 0.6], [0.0, 0.03]);
                b.put(Unit::Tube, Metal, [-0.012, 0.012], [-0.012, 0.012], [0.03, h - shade]);
                b.put(Unit::Tube, Shade, [-r, r], [-r, r], [h - shade, h]);
            }
            PropKind::Rug => {
                // the rug and a darker border a little in from its edge
                let t = h.min(0.012);
                b.cube(Main, [x0, x1], [y0, y1], [0.0, t]);
                let (i, bw) = ((w.min(d) * 0.05).min(0.08), (w.min(d) * 0.05).min(0.07));
                for (x, y) in [([x0 + i, x1 - i], [y0 + i, y0 + i + bw]), ([x0 + i, x1 - i], [y1 - i - bw, y1 - i]), ([x0 + i, x0 + i + bw], [y0 + i + bw, y1 - i - bw]), ([x1 - i - bw, x1 - i], [y0 + i + bw, y1 - i - bw])] {
                    b.thin(Unit::Cube, Bowl, x, y, [t, t + 0.002]);
                }
            }
            PropKind::Bar => {
                // the top overhangs the customers' side (its front), the front panel set back under it, a kick, a
                // foot rail on brackets along the front
                let top = (h * 0.045).clamp(0.03, 0.06);
                let over = (d * 0.3).clamp(0.08, 0.25);
                let kick = (h * 0.1).clamp(0.05, 0.12);
                b.cube(Under, [x0, x1], [y0, y1], [h - top, h]);
                b.cube(Main, [x0 + 0.02, x1 - 0.02], [y0 + 0.05, y1 - over], [kick, h - top]);
                b.cube(Dark, [x0 + 0.05, x1 - 0.05], [y0 + 0.05, y1 - over - 0.04], [0.0, kick]);
                let (ry, rz, rr) = (y1 - over * 0.45, (h * 0.2).clamp(0.12, 0.25), 0.022);
                if w > 0.3 && h > 0.4 {
                    b.along(Unit::Tube, Chrome, [x0 + 0.06, ry, rz], [x1 - 0.06, ry, rz], [rr, rr], 2);
                    let n = ((w - 0.12) / 1.0).ceil().max(1.0) as usize;
                    for k in 0..=n {
                        let x = x0 + 0.1 + (w - 0.2) * k as f32 / n as f32;
                        b.cube(Chrome, [x - 0.01, x + 0.01], [y1 - over, ry], [rz - 0.012, rz + 0.012]);
                    }
                }
            }
            PropKind::BackBar => {
                // a cupboard, a mirror over it between two uprights, shelves; bottles on the counter and the shelves
                let low = (h * 0.42).min(0.95);
                b.cupboard([x0, x1], [y0, y1], low, 0.03, Under);
                let deep = (d * 0.55).max(0.12);
                let side = 0.03;
                b.cube(Mirror, [x0 + side, x1 - side], [y0, y0 + 0.01], [low, h - 0.03]);
                b.cube(Main, [x0, x0 + side], [y0, y0 + deep], [low, h]);
                b.cube(Main, [x1 - side, x1], [y0, y0 + deep], [low, h]);
                b.cube(Main, [x0, x1], [y0, y0 + deep], [h - 0.03, h]);
                let n = 2;
                let gap = (h - 0.03 - low) / (n + 1) as f32;
                let mut levels = vec![low];
                for k in 1..=n {
                    let z = low + gap * k as f32;
                    b.cube(Main, [x0 + side, x1 - side], [y0 + 0.01, y0 + deep], [z, z + 0.02]);
                    levels.push(z + 0.02);
                }
                let by = y0 + deep * 0.5;
                for (l, z) in levels.iter().enumerate() {
                    let tall = (gap * 0.7).min(0.3);
                    let mut x = x0 + side + 0.06;
                    let mut j = l * 5 + 1;
                    while x < x1 - side - 0.05 {
                        j = (j * 29 + 7) % 89;
                        let f = j as f32 / 88.0;
                        let (body, neck) = (tall * (0.55 + 0.2 * f), tall * 0.25);
                        let r = 0.03 + 0.008 * f;
                        b.put(Unit::Tube, Bottle((j % 4) as u8), [x - r, x + r], [by - r, by + r], [*z, z + body]);
                        b.put(Unit::Tube, Bottle((j % 4) as u8), [x - 0.011, x + 0.011], [by - 0.011, by + 0.011], [z + body, z + body + neck]);
                        x += 0.1 + 0.05 * f;
                    }
                }
            }
            PropKind::DjBooth => {
                // the front panel to the crowd, sides, the desk top; on it two turntables (a platter, a record with
                // its label, a tone arm) either side of a mixer (knobs and faders), the DJ behind (its back)
                let desk = h - 0.095;
                b.cube(Main, [x0, x1], [y1 - 0.04, y1], [0.0, desk - 0.04]);
                b.cube(Main, [x0, x0 + 0.04], [y0 + 0.1, y1 - 0.04], [0.0, desk - 0.04]);
                b.cube(Main, [x1 - 0.04, x1], [y0 + 0.1, y1 - 0.04], [0.0, desk - 0.04]);
                b.cube(Main, [x0, x1], [y0, y1], [desk - 0.04, desk]);
                let tw = ((w - 0.1) * 0.34).min(0.45);
                let td = (d * 0.62).min(0.36);
                let cy = y0 + d * 0.45;
                if tw > 0.1 && td > 0.1 {
                    for cx in [-w * 0.3, w * 0.3] {
                        let cx = cx.clamp(x0 + tw / 2.0, x1 - tw / 2.0);
                        b.cube(Dark, [cx - tw / 2.0, cx + tw / 2.0], [cy - td / 2.0, cy + td / 2.0], [desk, desk + 0.07]);
                        let (px, r) = (cx - tw * 0.08, tw.min(td) * 0.42);
                        b.put(Unit::Tube, Metal, [px - r, px + r], [cy - r, cy + r], [desk + 0.07, desk + 0.082]);
                        b.thin(Unit::Tube, Hole, [px - r * 0.96, px + r * 0.96], [cy - r * 0.96, cy + r * 0.96], [desk + 0.082, desk + 0.085]);
                        b.thin(Unit::Tube, Mark, [px - r * 0.3, px + r * 0.3], [cy - r * 0.3, cy + r * 0.3], [desk + 0.082, desk + 0.087]);
                        let arm = [cx + tw * 0.4, cy + td * 0.35, desk + 0.085];
                        b.along(Unit::Tube, Metal, arm, [px + r * 0.6, cy - td * 0.1, desk + 0.085], [0.005, 0.005], 2);
                    }
                    let mw = (w * 0.16).min(0.32).min(w * 0.6 - tw - 0.02).max(0.08);
                    b.cube(Dark, [-mw / 2.0, mw / 2.0], [cy - td / 2.0, cy + td / 2.0], [desk, desk + 0.08]);
                    for row in 0..4 {
                        for col in 0..3 {
                            let (x, y) = (-mw * 0.3 + col as f32 * mw * 0.3, cy - td * 0.38 + row as f32 * td * 0.13);
                            b.thin(Unit::Tube, Mark, [x - 0.008, x + 0.008], [y - 0.008, y + 0.008], [desk + 0.08, desk + 0.083]);
                        }
                    }
                    for col in 0..3 {
                        let x = -mw * 0.3 + col as f32 * mw * 0.3;
                        b.thin(Unit::Cube, Mark, [x - 0.004, x + 0.004], [cy + td * 0.12, cy + td * 0.42], [desk + 0.08, desk + 0.082]);
                    }
                }
            }
            PropKind::PoserTable => {
                let r = w.min(d) / 2.0;
                b.put(Unit::Tube, Metal, [-r * 0.7, r * 0.7], [-r * 0.7, r * 0.7], [0.0, 0.02]);
                b.put(Unit::Tube, Metal, [-0.03, 0.03], [-0.03, 0.03], [0.02, h - 0.03]);
                b.put(Unit::Tube, Main, [-r, r], [-r, r], [h - 0.03, h]);
            }
            PropKind::Truss => {
                // four tubes along its length, a zigzag of braces on each side between them
                let cr = (d.min(h) * 0.085).clamp(0.01, 0.03);
                let (yc, zl, zh) = (d / 2.0 - cr, cr, h - cr);
                let corners = [[-yc, zl], [yc, zl], [yc, zh], [-yc, zh]];
                for c in corners {
                    b.along(Unit::Tube, Main, [x0, c[0], c[1]], [x1, c[0], c[1]], [cr, cr], 2);
                }
                let n = (w / h.max(0.15)).round().clamp(1.0, 80.0) as usize;
                for side in 0..4 {
                    let (p, q) = (corners[side], corners[(side + 1) % 4]);
                    for k in 0..n {
                        let (xa, xb) = (x0 + w * k as f32 / n as f32, x0 + w * (k + 1) as f32 / n as f32);
                        let (from, to) = if k % 2 == 0 { (p, q) } else { (q, p) };
                        b.along(Unit::Tube, Strut, [xa + cr, from[0], from[1]], [xb - cr, to[0], to[1]], [cr * 0.45, cr * 0.45], 2);
                    }
                }
            }
            PropKind::AcWall => {
                // the body against the wall (its back), a display on its front, the air outlet and its flap under it
                b.cube(Main, [x0, x1], [y0, y1 - 0.01], [h * 0.2, h]);
                b.thin(Unit::Cube, Mark, [x1 - 0.16, x1 - 0.08], [y1 - 0.01, y1 - 0.008], [h * 0.55, h * 0.62]);
                b.cube(Main, [x0 + 0.01, x1 - 0.01], [y0, y1 - 0.07], [0.0, h * 0.2]);
                b.cube(Dark, [x0 + 0.06, x1 - 0.06], [y1 - 0.07, y1 - 0.02], [0.005, h * 0.2]);
                b.cube(Main, [x0 + 0.06, x1 - 0.06], [y1 - 0.03, y1], [h * 0.1, h * 0.15]);
            }
            PropKind::AcCeiling => {
                // the panel under the ceiling (vents round a grille underneath), the body up into the ceiling
                let panel = (h * 0.25).clamp(0.015, 0.04);
                b.cube(Main, [x0, x1], [y0, y1], [0.004, 0.004 + panel]);
                let (i, s) = (w.min(d) * 0.1, w.min(d) * 0.06);
                for (x, y) in [([x0 + i * 1.6, x1 - i * 1.6], [y0 + i, y0 + i + s]), ([x0 + i * 1.6, x1 - i * 1.6], [y1 - i - s, y1 - i]), ([x0 + i, x0 + i + s], [y0 + i * 1.6, y1 - i * 1.6]), ([x1 - i - s, x1 - i], [y0 + i * 1.6, y1 - i * 1.6])] {
                    b.thin(Unit::Cube, Hole, x, y, [0.0, 0.004]);
                }
                let g = w.min(d) * 0.25;
                b.thin(Unit::Cube, Bowl, [-g, g], [-g, g], [0.0, 0.004]);
                b.cube(Main, [x0 + w * 0.08, x1 - w * 0.08], [y0 + d * 0.08, y1 - d * 0.08], [0.004 + panel, h]);
            }
            PropKind::CornerSofa => {
                // backs along its back and left edges; one side of seats runs along the back to an arm at the right
                // end, the other along the left to an arm at the front end
                let sd = self.seat_depth();
                let s = sofa_size(sd, h, (w.min(d) - sd).max(0.3));
                let (xb, yb) = (x0 + s.back, y0 + s.back);
                let (xs, ys) = (x0 + sd, y0 + sd);
                let (xa, ya) = (x1 - s.arm, y1 - s.arm);
                let (base, bc, top) = (s.seat - s.cushion, s.back_cushion, h - 0.03);
                b.cube(Soft, [x0, x1], [y0, yb], [s.foot, h]);
                b.cube(Soft, [x0, xb], [yb, y1], [s.foot, h]);
                b.cube(Soft, [xa, x1], [yb, ys], [s.foot, s.arm_high]);
                b.cube(Soft, [xb, xs], [ya, y1], [s.foot, s.arm_high]);
                b.cube(Under, [xb, xa], [yb, ys], [s.foot, base]);
                b.cube(Under, [xb, xs], [ys, ya], [s.foot, base]);
                // the corner seat, then the cushions along each side
                b.cube(Soft, [xb, xs - 0.006], [yb, ys - 0.006], [base, s.seat]);
                b.cube(Soft, [xb + bc, xs - 0.006], [yb, yb + bc], [s.seat, top]);
                b.cube(Soft, [xb, xb + bc], [yb, ys - 0.006], [s.seat, top]);
                for c in cushions(xs, xa) {
                    b.cube(Soft, c, [yb, ys - 0.01], [base, s.seat]);
                    b.cube(Soft, c, [yb, yb + bc], [s.seat, top]);
                }
                for c in cushions(ys, ya) {
                    b.cube(Soft, [xb, xs - 0.01], c, [base, s.seat]);
                    b.cube(Soft, [xb, xb + bc], c, [s.seat, top]);
                }
                let i = 0.05;
                for (x, y) in [(x0 + i, y0 + i), (x1 - i, y0 + i), (x1 - i, ys - i), (xs - i, ys - i), (xs - i, y1 - i), (x0 + i, y1 - i)] {
                    b.foot(x, y, s.foot);
                }
            }
        }
        b.parts
    }

    /// How far along `r` a ray from `p` first meets it.
    pub fn hit(&self, p: Vec3, r: Vec3) -> Option<f32> {
        self.parts().iter().filter_map(|q| q.hit(p, r)).min_by(f32::total_cmp)
    }

    /// A window's sill: how thick it is.
    pub fn sill(&self) -> f32 {
        (self.size[2] * 0.03).clamp(0.015, 0.04)
    }

    /// How deep a window's frame and glass are from the wall (the rest of its depth is sill).
    pub fn frame_depth(&self) -> f32 {
        (self.size[1] * 0.65).min(0.08)
    }

    /// Whether `other` can stand on it: anything on a table or a box; on a window's sill only what fits on it.
    pub fn holds(&self, other: &Prop) -> bool {
        self.kind != PropKind::Window || other.size[0].min(other.size[1]) <= self.size[1] + 0.1
    }

    /// The height of its top over the floor at `x`, `y` (None where it isn't there). A window's is its sill.
    pub fn top_at(&self, x: f32, y: f32) -> Option<f32> {
        if self.kind == PropKind::Window {
            let l = self.local([x, y, 0.0]);
            return (l[0].abs() <= self.size[0] / 2.0 && l[1].abs() <= self.size[1] / 2.0).then(|| self.pos[2] + self.sill());
        }
        let from = self.pos[2] + self.size[2] + 1.0;
        self.hit([x, y, from], [0.0, 0.0, -1.0]).map(|t| from - t)
    }

    /// Where point `p` of the room is in its own axes, from the middle of its bottom.
    pub fn local(&self, p: Vec3) -> Vec3 {
        turn_by(-self.yaw(), [p[0] - self.pos[0], p[1] - self.pos[1], p[2] - self.pos[2]])
    }

    /// Its own point `l` (from the middle of its bottom) in the room.
    pub fn world(&self, l: Vec3) -> Vec3 {
        let t = turn_by(self.yaw(), l);
        [self.pos[0] + t[0], self.pos[1] + t[1], self.pos[2] + t[2]]
    }

    /// The corners of what it covers on the floor (its own box, seen from above), anticlockwise.
    pub fn corners(&self) -> [Vec3; 4] {
        let (w, d) = (self.size[0] / 2.0, self.size[1] / 2.0);
        [[-w, -d, 0.0], [w, -d, 0.0], [w, d, 0.0], [-w, d, 0.0]].map(|c| self.world(c))
    }

    /// Its name, or what it is.
    pub fn title(&self) -> &str {
        if self.name.trim().is_empty() {
            self.kind.label()
        } else {
            self.name.trim()
        }
    }

    /// In a few words, for the AI ("a DJ booth 1.6 × 0.7 m, 1 m high, at the back").
    pub fn words(&self) -> String {
        format!("{} ({}), {:.1} × {:.1} m, {:.2} m high, its middle {:.1} m right and {:.1} m forward of the room's middle{}", self.title(), self.kind.label().to_lowercase(), self.size[0], self.size[1], self.size[2], self.pos[0], self.pos[1], if self.pos[2] > 0.05 { format!(", {:.1} m up", self.pos[2]) } else { String::new() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn rays_hit_each_shape() {
        let b = Prop { kind: PropKind::Block, pos: [0.0, 0.0, 0.0], size: [1.0, 1.0, 1.0], ..Default::default() };
        assert!(near(b.hit([0.0, 0.0, 3.0], [0.0, 0.0, -1.0]).unwrap(), 2.0));
        assert!(near(b.hit([-3.0, 0.0, 0.5], [1.0, 0.0, 0.0]).unwrap(), 2.5));
        assert_eq!(b.hit([0.0, 0.0, 0.5], [1.0, 0.0, 0.0]), None, "from inside it");
        assert_eq!(b.hit([2.0, 0.0, 3.0], [0.0, 0.0, -1.0]), None);
        let ball = Prop { kind: PropKind::Ball, pos: [1.0, 0.0, 1.0], size: [1.0, 1.0, 1.0], ..Default::default() };
        assert!(near(ball.hit([1.0, 0.0, 4.0], [0.0, 0.0, -1.0]).unwrap(), 2.0));
        assert_eq!(ball.hit([1.45, 0.45, 4.0], [0.0, 0.0, -1.0]), None, "past the round edge");
        let round = Prop { kind: PropKind::Round, size: [1.0, 1.0, 2.0], ..Default::default() };
        assert!(near(round.hit([0.0, -3.0, 1.0], [0.0, 1.0, 0.0]).unwrap(), 2.5));
        assert_eq!(round.hit([0.45, 0.45, 4.0], [0.0, 0.0, -1.0]), None, "a corner the box would have");
    }

    #[test]
    fn tables_have_a_top_and_legs() {
        let t = Prop { kind: PropKind::Table, size: [1.2, 0.7, 0.75], ..Default::default() };
        assert_eq!(t.parts().len(), 5);
        assert!(near(t.top_at(0.0, 0.0).unwrap(), 0.75));
        // under the top, between the legs, a beam goes through to the floor
        assert_eq!(t.hit([0.0, -2.0, 0.3], [0.0, 1.0, 0.0]), None);
    }

    #[test]
    fn sofas_get_more_cushions_as_they_stretch() {
        let seats = |p: &Prop| p.parts().iter().filter(|q| q.finish == Finish::Soft && (q.mid[2] - 0.35).abs() < 0.1).count();
        let sofa = Prop { kind: PropKind::Sofa, size: [2.0, 0.9, 0.85], ..Default::default() };
        let long = Prop { size: [3.4, 0.9, 0.85], ..sofa.clone() };
        assert!(seats(&long) > seats(&sofa), "{} then {}", seats(&sofa), seats(&long));
        // you sit on the seat, lean on the back: the back is higher, at its back edge
        let seat = sofa.top_at(0.3, 0.3).unwrap();
        let back = sofa.top_at(0.0, -0.4).unwrap();
        assert!(seat > 0.35 && seat < 0.5 && back > 0.8, "seat {seat}, back {back}");
    }

    #[test]
    fn a_corner_sofa_is_an_l() {
        let c = Prop { kind: PropKind::CornerSofa, size: [2.6, 2.0, 0.85], seat: 0.9, ..Default::default() };
        // seats along the back and down the left side; the corner away from them is empty
        assert!(c.top_at(0.5, -0.6).is_some());
        assert!(c.top_at(-0.9, 0.5).is_some());
        assert_eq!(c.top_at(0.8, 0.6), None);
        // the right side stretched: its seats go further, the left side stays where it is
        let longer = Prop { size: [3.6, 2.0, 0.85], pos: [0.5, 0.0, 0.0], ..c.clone() };
        assert!(longer.top_at(2.0, -0.6).is_some());
        assert!(longer.top_at(-0.9, 0.5).is_some());
        assert!(c.parts().iter().all(|p| p.half.iter().all(|h| *h > 0.0)));
    }

    #[test]
    fn a_bar_stool_has_a_seat_on_a_metal_pole() {
        let s = Prop { kind: PropKind::Stool, size: [0.38, 0.38, 0.75], ..Default::default() };
        assert!(near(s.top_at(0.0, 0.0).unwrap(), 0.75));
        assert!(s.parts().iter().any(|p| p.finish == Finish::Metal && p.half[2] > 0.25), "a pole");
        // beside the pole, under the seat, a level beam goes through
        assert_eq!(s.hit([-1.0, 0.1, 0.6], [1.0, 0.0, 0.0]), None);
    }

    #[test]
    fn doors_have_their_leaves_in_a_frame() {
        let leaves = |n: u8| {
            let d = Prop { kind: PropKind::Door, size: [2.4, 0.1, 2.05], leaves: n, ..Default::default() };
            d.parts().iter().filter(|p| p.finish == Finish::Main).count()
        };
        assert_eq!((leaves(0), leaves(1), leaves(2), leaves(3)), (1, 1, 2, 3));
        let d = Prop { kind: PropKind::Door, size: [0.9, 0.1, 2.05], ..Default::default() };
        // a beam at the door lands on it, in front of the wall behind it
        assert!(near(d.hit([0.0, -2.0, 1.5], [0.0, 1.0, 0.0]).unwrap(), 1.98));
        assert!(near(d.top_at(0.0, 0.0).unwrap(), 2.05));
    }

    #[test]
    fn a_tv_has_its_screen_on_its_front() {
        for wall in [false, true] {
            let t = tv(wall);
            let glass = t.parts().into_iter().find(|p| p.finish == Finish::Screen).unwrap();
            // the glass is in front of the panel, 16:9 near enough
            let panel = t.parts().into_iter().find(|p| p.finish == Finish::Main && p.half[0] > 0.5).unwrap();
            assert!(glass.mid[1] > panel.mid[1]);
            let ratio = glass.half[0] / glass.half[2];
            assert!((ratio - 16.0 / 9.0).abs() < 0.15, "{ratio}");
            // on its stand it stands on the floor; on a wall it is all screen
            let low = t.parts().iter().map(|p| p.mid[2] - p.half[2]).fold(f32::MAX, f32::min);
            assert!((low - t.pos[2]).abs() < 1e-3);
            assert_eq!(t.parts().len(), if wall { 2 } else { 4 });
        }
    }

    #[test]
    fn a_disc_faces_its_front() {
        let d = Part { unit: Unit::Disc, finish: Finish::Cone, mid: [0.0, 0.0, 1.0], half: [0.2, 0.02, 0.2], yaw: 0.0, tilt: 0.0 };
        assert!(near(d.hit([0.0, 3.0, 1.0], [0.0, -1.0, 0.0]).unwrap(), 2.98), "from the front");
        assert_eq!(d.hit([0.18, 3.0, 1.18], [0.0, -1.0, 0.0]), None, "past its round edge");
        assert!(near(d.hit([0.0, 0.0, 3.0], [0.0, 0.0, -1.0]).unwrap(), 1.8), "from above: its rim");
    }

    /// The cones on a speaker's front: (how many, the biggest one's diameter).
    fn cones(p: &Prop) -> (usize, f32) {
        let c: Vec<Part> = p.parts().into_iter().filter(|q| q.finish == Finish::Cone).collect();
        (c.len(), c.iter().map(|q| q.half[0] * 2.0).fold(0.0, f32::max))
    }

    #[test]
    fn speakers_have_their_cones_on_their_front() {
        for (name, _, q) in presets().into_iter().filter(|p| p.2.kind.speaker()) {
            let (n, dia) = cones(&q);
            assert!(n >= 1, "{name}");
            for c in q.parts().iter().filter(|c| c.unit == Unit::Disc) {
                // on the front, inside the thing's box
                assert!(c.mid[1] > q.size[1] / 2.0 - 0.03 && c.mid[1] + c.half[1] <= q.size[1] / 2.0 + 1e-4, "{name}");
                assert!(c.mid[0].abs() + c.half[0] <= q.size[0] / 2.0 + 1e-4, "{name}");
                assert!(c.mid[2] - c.half[2] >= -1e-4 && c.mid[2] + c.half[2] <= q.size[2] + 1e-4, "{name}");
            }
            // a beam at its front lands on a cone (or the cabinet), never goes through
            let mid = q.parts().iter().find(|c| c.finish == Finish::Cone).unwrap().mid;
            assert!(q.hit([mid[0], 3.0, mid[2]], [0.0, -1.0, 0.0]).is_some(), "{name}");
            assert!(dia > 0.03, "{name}: {dia}");
        }
        let get = |n: &str| presets().into_iter().find(|p| p.0 == n).unwrap().2;
        // a PA speaker: one big cone under a horn; a hi-fi tower: three smaller ones under a dome tweeter's cone
        let (pa, pa_dia) = cones(&get("PA speaker"));
        let (hifi, hifi_dia) = cones(&get("Hi-fi speaker"));
        assert_eq!((pa, hifi), (1, 4));
        assert!(pa_dia > 0.3 && hifi_dia < 0.2, "{pa_dia} {hifi_dia}");
        // a sub gets more cones as it gets wider; a column has a row of small ones
        assert_eq!(cones(&get("Subwoofer")).0, 1);
        assert_eq!(cones(&get("Double sub")).0, 2);
        assert!(cones(&get("Column speaker")).0 >= 6);
    }

    #[test]
    fn a_pole_goes_into_the_sub_it_stands_on() {
        let base = |z: f32| {
            let p = Prop { kind: PropKind::PoleSpeaker, pos: [0.0, 0.0, z], size: [0.48, 0.42, 1.9], ..Default::default() };
            p.parts().iter().filter(|q| q.finish == Finish::Dark && q.unit == Unit::Tube).count()
        };
        assert_eq!((base(0.0), base(0.6)), (1, 0));
        // the cabinet is up at the top: a level beam at knee height passes beside the pole
        let p = Prop { kind: PropKind::PoleSpeaker, size: [0.48, 0.42, 1.9], ..Default::default() };
        assert_eq!(p.hit([-2.0, 0.1, 0.5], [1.0, 0.0, 0.0]), None);
        assert!(p.hit([-2.0, 0.0, 1.6], [1.0, 0.0, 0.0]).is_some());
    }

    #[test]
    fn windows_have_their_panes_on_a_wall() {
        for (name, panes) in [("Window", 1), ("Double window", 2), ("Triple window", 3)] {
            let w = presets().into_iter().find(|p| p.0 == name).unwrap().2;
            assert!(w.against_wall() && w.pos[2] > 0.5, "{name}: on a wall, off the floor");
            let glass: Vec<Part> = w.parts().into_iter().filter(|p| p.finish == Finish::Glass).collect();
            assert_eq!(glass.len(), panes, "{name}");
            // every pane inside the frame, as tall as the other panes
            for g in &glass {
                assert!(g.mid[0].abs() + g.half[0] < w.size[0] / 2.0 && near(g.half[2], glass[0].half[2]), "{name}");
            }
            // a beam through the middle of a pane lands on the glass
            let g = glass[0];
            assert!(w.hit([g.mid[0], 2.0, g.mid[2]], [0.0, -1.0, 0.0]).is_some());
            // nothing of it sticks out of its box
            for p in w.parts() {
                assert!(p.mid[1] + p.half[1] <= w.size[1] / 2.0 + 1e-4 && p.mid[2] - p.half[2] >= w.pos[2] - 1e-4, "{name}");
            }
        }
    }

    #[test]
    fn a_tipped_part_lies_along_its_line() {
        // a stem from the middle of the floor leaning out to (0.3, 0.4, 1): the ray down its line goes in at its foot
        let p = Prop { kind: PropKind::Block, pos: [1.0, 0.0, 0.0], turn: 30.0, ..Default::default() };
        let mut b = Build { p: &p, parts: Vec::new() };
        b.along(Unit::Tube, Finish::Bark, [0.0, 0.0, 0.0], [0.3, 0.4, 1.0], [0.02, 0.02], 2);
        b.along(Unit::Ball, Finish::Leaf, [0.0, 0.0, 1.0], [-0.5, 0.0, 1.5], [0.02, 0.003], 1);
        for (q, from, to) in [(b.parts[0], [0.0, 0.0, 0.0], [0.3, 0.4, 1.0]), (b.parts[1], [0.0, 0.0, 1.0], [-0.5, 0.0, 1.5])] {
            let (a, z) = (p.world(from), p.world(to));
            // its ends are where its own axis ends
            let axis = if q.unit == Unit::Tube { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
            for (u, want) in [(axis.map(|v: f32| -v), a), (axis, z)] {
                let at = q.point(u);
                assert!((0..3).all(|k| near(at[k], want[k])), "{:?}: {at:?} vs {want:?}", q.unit);
            }
            // a ray across its middle hits it; one beside it misses
            let mid = q.point([0.0; 3]);
            assert!(q.hit([mid[0], mid[1], mid[2] + 2.0], [0.0, 0.0, -1.0]).is_some() || q.hit([mid[0] - 2.0, mid[1], mid[2]], [1.0, 0.0, 0.0]).is_some());
            assert_eq!(q.hit([mid[0] + 0.2, mid[1] + 0.2, mid[2] + 2.0], [0.0, 0.0, -1.0]), None);
            // turned and back
            let v = [0.3, -0.2, 0.7];
            let back = q.unturn(q.turned(v));
            assert!((0..3).all(|k| near(back[k], v[k])));
        }
    }

    #[test]
    fn plants_stay_in_their_box() {
        for (name, _, q) in presets().into_iter().filter(|p| p.2.kind.plant()) {
            let parts = q.parts();
            assert!(parts.iter().any(|p| p.finish == Finish::Soil), "{name}: a pot of soil");
            assert!(parts.iter().filter(|p| !p.outlined()).count() >= 2 || q.kind == PropKind::Cactus, "{name}: leaves");
            for p in &parts {
                for u in [[0.0, -1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]] {
                    let at = q.local(p.point(u));
                    assert!(at[0].abs() <= q.size[0] / 2.0 + 0.01 && at[1].abs() <= q.size[1] / 2.0 + 0.01, "{name}: {:?} out at {at:?}", p.finish);
                    assert!(at[2] >= -0.01 && at[2] <= q.size[2] + 0.01, "{name}: {:?} {at:?}", p.finish);
                }
            }
        }
    }

    #[test]
    fn small_things_stand_on_a_window_sill() {
        let w = window(1, "Window", 1.0);
        assert!(near(w.top_at(0.0, 0.1).unwrap(), 0.9 + w.sill()), "its top is its sill");
        let get = |n: &str| presets().into_iter().find(|p| p.0 == n).unwrap().2;
        assert!(w.holds(&get("Cactus")) && w.holds(&get("Spider plant")));
        assert!(!w.holds(&get("Dragon tree")), "a tree doesn't fit on a sill");
    }

    #[test]
    fn a_sink_and_a_hob_sit_on_their_top() {
        let get = |n: &str| presets().into_iter().find(|p| p.0 == n).unwrap().2;
        let sink = get("Kitchen sink");
        let parts = sink.parts();
        assert!(parts.iter().any(|p| p.finish == Finish::Bowl) && parts.iter().filter(|p| p.finish == Finish::Chrome).count() >= 4, "a bowl and a tap");
        // the tap stands behind the bowl and reaches over it
        let ends = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]];
        let tap_top = parts.iter().filter(|p| p.finish == Finish::Chrome).flat_map(|p| ends.map(|u| p.point(u)[2])).fold(0.0, f32::max);
        assert!(tap_top > 0.25 && tap_top <= sink.size[2] + 1e-3, "{tap_top}");
        let hob = get("Induction hob");
        assert_eq!(hob.parts().iter().filter(|p| p.unit == Unit::Tube && p.finish == Finish::Top).count(), 4, "four zones");
        // flipped, the bowl goes to the other end and the tap with it: the same parts, mirrored
        let flipped = Prop { flip: true, ..sink.clone() };
        let bowl = |q: &Prop| q.parts().into_iter().find(|p| p.finish == Finish::Bowl && p.half[1] > 0.1).unwrap().mid[0];
        assert!(bowl(&sink) < 0.0 && near(bowl(&flipped), -bowl(&sink)));
        let tap = |q: &Prop| q.parts().into_iter().find(|p| p.finish == Finish::Chrome).unwrap().mid[0];
        assert!(near(tap(&flipped), -tap(&sink)));
        assert_eq!(flipped.parts().len(), sink.parts().len());
        // the marks come after the solid they lie on
        for q in [&sink, &hob] {
            let parts = q.parts();
            assert!(!parts[0].decal() && parts.iter().skip(1).take_while(|p| p.decal()).count() >= 4);
        }
        assert!(hob.top_at(0.0, 0.0).unwrap() < 0.01, "flat");
    }

    #[test]
    fn glass_doors_have_a_pane_in_each_leaf() {
        for n in 1..=3u8 {
            let wood = Prop { kind: PropKind::Door, size: [0.8 * n as f32, 0.1, 2.05], leaves: n, ..Default::default() };
            let glass = Prop { glass: true, ..wood.clone() };
            let panes = |q: &Prop| q.parts().iter().filter(|p| p.finish == Finish::Glass).count();
            assert_eq!((panes(&wood), panes(&glass)), (0, n as usize));
            // a beam through the middle of a leaf lands on the glass, as on the wood
            let x = -wood.size[0] / 2.0 + wood.size[0] / (2.0 * n as f32);
            assert!(glass.hit([x, -2.0, 1.2], [0.0, 1.0, 0.0]).is_some() && wood.hit([x, -2.0, 1.2], [0.0, 1.0, 0.0]).is_some());
            // everything inside its box
            for p in glass.parts() {
                assert!(p.mid[0].abs() + p.half[0] <= glass.size[0] / 2.0 + 1e-4 && p.mid[2] + p.half[2] <= glass.size[2] + 1e-4);
            }
        }
    }

    #[test]
    fn every_ready_made_thing_stays_in_its_box() {
        let ends = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
        for (name, _, q) in presets() {
            let q = Prop { pos: [0.0, 0.0, 0.0], ..q };
            let parts = q.parts();
            assert!(!parts.is_empty(), "{name}");
            assert!(!parts[0].decal(), "{name}: a decal needs a solid under it");
            for p in &parts {
                for u in ends {
                    let at = q.local(p.point(u));
                    let ok = at[0].abs() <= q.size[0] / 2.0 + 0.011 && at[1].abs() <= q.size[1] / 2.0 + 0.011 && at[2] >= -0.011 && at[2] <= q.size[2] + 0.011;
                    assert!(ok, "{name}: {:?} {:?} reaches {at:?}", p.unit, p.finish);
                }
            }
        }
    }

    #[test]
    fn home_club_and_air_con_things() {
        let get = |n: &str| presets().into_iter().find(|p| p.0 == n).unwrap().2;
        // every group of the ribbon has things in it
        for g in ["Add to the room", "Home", "Kitchen", "Club & bar", "Speakers", "Plants", "Air con"] {
            assert!(presets().iter().filter(|p| group_of(p.0, &p.2) == g).count() >= 2, "{g}");
        }
        assert_eq!(group_of("Armchair", &get("Armchair")), "Home");
        assert_eq!(group_of("Mirror ball", &get("Mirror ball")), "Club & bar");
        // a bookcase gets more shelves of books as it gets taller
        let books = |h: f32| Prop { size: [0.8, 0.3, h], ..get("Bookcase") }.parts().iter().filter(|p| matches!(p.finish, Finish::Book(_))).count();
        assert!(books(2.4) > books(1.2), "{} {}", books(1.2), books(2.4));
        // a sideboard gets more doors as it gets longer; kitchen units have a worktop on top
        let doors = |w: f32| Prop { size: [w, 0.45, 0.8], ..get("Sideboard") }.parts().iter().filter(|p| p.finish == Finish::Metal).count();
        assert!(doors(2.4) > doors(1.0));
        let units = get("Kitchen units");
        assert!(units.parts().iter().any(|p| p.finish == Finish::Worktop && near(p.mid[2] + p.half[2], 0.9)));
        assert!(near(units.top_at(0.0, 0.0).unwrap(), 0.9));
        // a truss is braced on every side, hung up when added; lights stand on its top
        let truss = get("Truss");
        assert!(truss.pos[2] > 2.0 && truss.parts().iter().filter(|p| p.finish == Finish::Strut).count() >= 4 * 8);
        assert!(truss.top_at(0.0, -0.13).is_some_and(|z| z > truss.pos[2] + 0.25));
        // the bar's top overhangs its front, where the foot rail is
        let bar = get("Bar counter");
        assert!(bar.top_at(0.0, 0.33).is_some());
        assert_eq!(bar.hit([0.0, 2.0, 0.6], [0.0, -1.0, 0.0]).map(|t| t > 2.0 - 0.35 + 0.05), Some(true), "the panel is set back");
        // the DJ booth has two decks and a mixer on its desk; the back bar bottles
        let dj = get("DJ booth");
        assert_eq!(dj.parts().iter().filter(|p| p.finish == Finish::Dark && p.unit == Unit::Cube).count(), 3);
        assert!(get("Back bar").parts().iter().filter(|p| matches!(p.finish, Finish::Bottle(_))).count() >= 20);
        // air con: one on a wall, one in the ceiling
        assert!(get("Wall air con").against_wall() && get("Wall air con").pos[2] > 1.5);
        assert!(PropKind::AcCeiling.on_ceiling() && !get("Ceiling air con").against_wall());
    }

    #[test]
    fn a_door_on_the_near_wall_is_out_of_the_way() {
        // on the back wall, facing into the room
        let d = Prop { kind: PropKind::Door, pos: [0.0, -2.45, 0.0], size: [0.9, 0.1, 2.05], ..Default::default() };
        assert!(d.seen_from([0.0, 5.0, 3.0]), "from the front of the room");
        assert!(!d.seen_from([0.0, -8.0, 3.0]), "from behind the back wall");
        // turned onto the right wall (facing left, into the room)
        let r = Prop { pos: [2.95, 0.0, 0.0], turn: -90.0, ..d.clone() };
        assert!(r.seen_from([-6.0, 0.0, 3.0]) && !r.seen_from([8.0, 0.0, 3.0]));
        assert!(Prop { kind: PropKind::Block, ..d }.seen_from([0.0, -8.0, 3.0]), "anything else always shows");
    }

    #[test]
    fn turned_things_turn_clockwise() {
        let b = Prop { pos: [0.0, 0.0, 0.0], size: [2.0, 0.2, 0.5], turn: 90.0, ..Default::default() };
        // turned a quarter, its long side runs back to front
        assert!(b.top_at(0.0, 0.9).is_some());
        assert!(b.top_at(0.9, 0.0).is_none());
        // its own right is the room's back, seen from above clockwise
        let r = b.world([1.0, 0.0, 0.0]);
        assert!(near(r[0], 0.0) && near(r[1], -1.0), "{r:?}");
        let l = b.local(r);
        assert!(near(l[0], 1.0) && near(l[1], 0.0));
    }
}
