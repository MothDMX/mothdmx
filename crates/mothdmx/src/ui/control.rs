//! Fixture control: one panel on the right of the main window with everything the selected fixtures can do
//! (brightness, colour, movement, beam, gobos, effects, framing and every channel), and "Save this look" at the
//! bottom to record scenes without opening other windows. Anything the selection can't do is greyed out and says
//! why. Cards flow into one, two or three columns depending on the panel's width.
//!
//! It goes through the same engine calls as the other tool windows
//! (`set_role_selected`, `set_channel`, ...), so the mode channel and 16-bit pan/tilt keep working everywhere.

use super::assets::{self, Art};
use super::icons::{self, Dir, Icon};
use super::modern as m;
use super::stage;
use super::theme::*;
use super::wheels;
use super::windows::{self, WindowStates};
use super::App;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use mothdmx_core::beam::{self, Disc, Range, Vec3};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{ChannelRole as R, FixtureDef, GoboPic, GoboShape, Mount, PatchedFixture, WheelSlot, LASER_GREEN, LASER_RED};
use mothdmx_core::moves::{self as mv, PatternRef};
use mothdmx_core::sequence::{ChannelMode, Sequence, Step};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

mod fx;
mod quick;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Section {
    Light,
    Colour,
    /// Flashing, chases, waves (`fx.rs`).
    Fx,
    Move,
    Beam,
    Gobo,
    Effects,
    Framing,
    Channels,
}

impl Section {
    pub const ALL: [Section; 9] = [
        Section::Light,
        Section::Colour,
        Section::Fx,
        Section::Move,
        Section::Beam,
        Section::Gobo,
        Section::Effects,
        Section::Framing,
        Section::Channels,
    ];

    fn title(self) -> &'static str {
        match self {
            Section::Light => "Brightness & strobe",
            Section::Colour => "Colour",
            Section::Fx => "Effects: flash, chase, wave",
            Section::Move => "Movement",
            Section::Beam => "Beam",
            Section::Gobo => "Gobos",
            Section::Effects => "Programs & fog",
            Section::Framing => "Framing",
            Section::Channels => "All channels",
        }
    }

    /// Name in the Window menu.
    pub fn menu_name(self) -> &'static str {
        self.title()
    }

    fn chip(self) -> &'static str {
        match self {
            Section::Light => "Light",
            Section::Colour => "Colour",
            Section::Fx => "Effects",
            Section::Move => "Move",
            Section::Beam => "Beam",
            Section::Gobo => "Gobo",
            Section::Effects => "Programs",
            Section::Framing => "Framing",
            Section::Channels => "Channels",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Section::Light => Icon::Lamp,
            Section::Colour => Icon::Color,
            Section::Fx => Icon::Dmx400,
            Section::Move => Icon::PanTilt,
            Section::Beam => Icon::Beam,
            Section::Gobo => Icon::Gobo,
            Section::Effects => Icon::Special,
            Section::Framing => Icon::Framing,
            Section::Channels => Icon::Sliders,
        }
    }

    /// Why the section is greyed out, in plain words.
    fn missing(self) -> &'static str {
        match self {
            Section::Light => "No dimmer, shutter or strobe channel.",
            Section::Colour => "No colour channels or colour wheel: this light only makes white.",
            Section::Fx => "Nothing to flash, colour or move on this fixture.",
            Section::Move => "Can't move: no pan or tilt channel. Moving heads and scanners can.",
            Section::Beam => "No zoom, focus, iris, prism or frost.",
            Section::Gobo => "No gobo wheel. Gobos are the patterns a moving head projects.",
            Section::Effects => "No built-in programs, macros or fog.",
            Section::Framing => "No framing blades. Only some profile spots have them.",
            Section::Channels => "Select a fixture first.",
        }
    }

    /// Whether a fixture type has anything for this section.
    fn supported(self, d: &FixtureDef) -> bool {
        let any = |rs: &[R]| rs.iter().any(|r| d.find(*r).is_some());
        match self {
            Section::Light => any(&[R::Intensity, R::Shutter, R::Strobe, R::Lamp, R::Reset]) || d.mode_strobe().is_some(),
            Section::Colour => {
                !d.color_wheels.is_empty()
                    || any(&[R::Red, R::Green, R::Blue, R::White, R::White2, R::Amber, R::Uv, R::Cyan, R::Magenta, R::Yellow, R::Color1, R::Color2])
            }
            Section::Fx => {
                !d.color_wheels.is_empty() || any(&[R::Intensity, R::Shutter, R::Red, R::Green, R::Blue, R::White, R::Cyan, R::Pan, R::Tilt])
            }
            Section::Move => any(&[R::Pan, R::Tilt]),
            Section::Beam => any(&BEAM.map(|b| b.0)),
            Section::Gobo => !d.gobo_wheels.is_empty() || any(&[R::Gobo1, R::Gobo2, R::Gobo3, R::GoboRot1, R::GoboRot2]),
            Section::Effects => !d.macros.is_empty() || any(&[R::Program, R::ProgramSpeed, R::Fog, R::Fan]),
            Section::Framing => !framing_channels(d).0.is_empty(),
            Section::Channels => true,
        }
    }
}

const BEAM: [(R, &str); 7] = [
    (R::Zoom, "Zoom"),
    (R::Focus, "Focus"),
    (R::Iris, "Iris"),
    (R::Frost, "Frost"),
    (R::Frost2, "Frost 2"),
    (R::Prism, "Prism"),
    (R::PrismRot, "Prism rotation"),
];

const QUICK_COLOURS: [(&str, [u8; 3]); 10] = [
    ("Red", [255, 0, 0]),
    ("Orange", [255, 110, 0]),
    ("Yellow", [255, 210, 0]),
    ("Green", [0, 255, 0]),
    ("Cyan", [0, 255, 255]),
    ("Blue", [0, 0, 255]),
    ("Purple", [130, 0, 255]),
    ("Pink", [255, 0, 150]),
    ("Warm white", [255, 180, 100]),
    ("White", [255, 255, 255]),
];

/// The panel's own state (what it shares with the tool windows lives in `WindowStates`).
pub struct ControlState {
    pub open: bool,
    collapsed: HashSet<Section>,
    scroll_to: Option<Section>,
    /// Card heights from the last frame, to balance the columns.
    heights: HashMap<Section, f32>,
    /// "Save this look" open; None = automatic (closed on short screens until the user opens it).
    record_open: Option<bool>,
    had_selection: bool,
    hold: m::Hold,
    /// Fan out amount, -100..100 %.
    fan_amount: i32,
    /// Nudge step for pan/tilt arrows.
    nudge: i32,
    /// Fixture type shown in "All channels" when several types are selected.
    channels_def: Option<usize>,
    /// Show every macro instead of the first few.
    all_macros: bool,
    message: String,
    message_warn: bool,
    /// How the aiming pad looks (kept between runs in egui's memory).
    pub view: PadView,
    view_loaded: bool,
    /// The pointer is on the shape controls: the pad previews the shape's path.
    shape_preview: bool,
    /// "How far it moves" check open, and the angles it last sent.
    range_open: bool,
    range_check: Option<(f32, f32)>,
    /// What saving the changed range did (shown under the check).
    pub(super) range_saved: Option<(String, bool)>,
    /// Where the user is in setting up how the selected lights sit in the room (which hint to show), and for which
    /// lights.
    mount_step: (MountStep, Vec<u32>),
    /// The camera of the pad's 3D view.
    cam3d: stage::Cam,
    /// (step being edited, number of steps) the step strip last scrolled to.
    steps_seen: (usize, usize),
    /// DMX slots the quick "Fog" button holds at full while it is pressed.
    fog: Vec<usize>,
    /// Width the quick picks after the light group took on its line last frame (the dimmer fader gets the rest).
    quick_rest: f32,
    /// The effect the Effects card shows, the way of taking turns new effects start with, and tap times.
    fx_kind: mothdmx_core::effects::FxKind,
    fx_style: mothdmx_core::effects::FxStyle,
    fx_taps: Vec<Instant>,
}

/// Setting up how lights sit in the room: the last thing the user did, so the hint says what to do next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MountStep {
    Idle,
    FrontSaved,
    PointedRight,
    Swapped,
}

/// The aiming pad's view: "Where it points" (a disc seen from above) or a pan/tilt grid. How each light
/// sits in the room (standing or hanging, its front) is saved with the fixture (`PatchedFixture::mount`).
#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PadView {
    pub grid: bool,
    /// The room in 3D instead of the disc or the grid.
    pub three_d: bool,
}

impl Default for ControlState {
    fn default() -> Self {
        Self {
            open: true,
            collapsed: [Section::Channels].into_iter().collect(),
            scroll_to: None,
            heights: HashMap::new(),
            record_open: None,
            had_selection: false,
            hold: m::Hold::default(),
            fan_amount: 0,
            nudge: 4,
            channels_def: None,
            all_macros: false,
            message: String::new(),
            message_warn: false,
            view: PadView::default(),
            view_loaded: false,
            shape_preview: false,
            range_open: false,
            range_check: None,
            range_saved: None,
            mount_step: (MountStep::Idle, Vec::new()),
            cam3d: stage::Cam::default(),
            steps_seen: (usize::MAX, 0),
            fog: Vec::new(),
            quick_rest: 0.0,
            fx_kind: Default::default(),
            fx_style: Default::default(),
            fx_taps: Vec::new(),
        }
    }
}

impl ControlState {
    /// Open the panel at a section (toolbar buttons, Window menu).
    pub fn show_section(&mut self, s: Section) {
        self.open = true;
        self.collapsed.remove(&s);
        self.scroll_to = Some(s);
    }

    /// Open "Save this look" with a scene in it, saying what to do next.
    pub fn editing_scene(&mut self, name: &str) {
        self.open = true;
        self.record_open = Some(true);
        self.say(format!("Editing \"{name}\": change the look, then press \"Save scene\". The arrows go through its steps."), false);
    }

    /// The panel opens by itself when fixtures get selected.
    pub fn follow_selection(&mut self, has_selection: bool) {
        if has_selection && !self.had_selection {
            self.open = true;
        }
        self.had_selection = has_selection;
    }

    pub(super) fn say(&mut self, text: impl Into<String>, warn: bool) {
        self.message = text.into();
        self.message_warn = warn;
    }
}

/// Things the panel asks the app to do after drawing.
#[derive(Default)]
pub struct Actions {
    pub open_addfix: bool,
    pub open_creator: bool,
    pub open_cue: bool,
    /// Open the "Colours / Gobos of ..." window for this library entry (true = gobos).
    pub edit_wheels: Option<(usize, bool)>,
    /// This library entry changed (pan/tilt range): save it in My_Custom_Fixtures when it came from there.
    pub save_def: Option<usize>,
    /// Open the 3D stage window.
    pub open_stage: bool,
    /// Go to the Moves tab.
    pub open_moves: bool,
}

/// What the selected fixtures can do: how many of them have each role / section.
#[derive(Default)]
struct Caps {
    n: usize,
    roles: HashMap<R, usize>,
    sections: HashMap<Section, usize>,
    rgb: usize,
    cmy: usize,
    /// Lasers whose colours switch on and off (`FixtureDef::laser_switches`).
    lasers: usize,
    /// Fixture types in the selection: library index, name, how many.
    types: Vec<(usize, String, usize)>,
}

impl Caps {
    fn new(e: &Engine) -> Self {
        let mut c = Caps::default();
        for f in selected(e) {
            let d = e.show.def_of(f);
            c.n += 1;
            let mut seen = HashSet::new();
            for ch in &d.channels {
                if seen.insert(ch.role) {
                    *c.roles.entry(ch.role).or_default() += 1;
                }
            }
            for s in Section::ALL {
                if s.supported(d) {
                    *c.sections.entry(s).or_default() += 1;
                }
            }
            c.rgb += d.has_rgb() as usize;
            c.cmy += (!d.has_rgb() && d.find(R::Cyan).is_some()) as usize;
            c.lasers += !d.laser_switches().is_empty() as usize;
            match c.types.iter_mut().find(|t| t.0 == f.def) {
                Some(t) => t.2 += 1,
                None => c.types.push((f.def, d.display_name(), 1)),
            }
        }
        c
    }

    fn has(&self, r: R) -> usize {
        self.roles.get(&r).copied().unwrap_or(0)
    }

    fn count(&self, s: Section) -> usize {
        self.sections.get(&s).copied().unwrap_or(0)
    }

    fn available(&self, s: Section) -> bool {
        self.count(s) > 0
    }
}

/// Everything a section needs while it is drawn.
struct Cx<'a> {
    e: &'a mut Engine,
    s: &'a mut WindowStates,
    cs: &'a mut ControlState,
    assets: &'a mut assets::Assets,
    caps: &'a Caps,
    acts: Actions,
}

// ----------------------------------------------------------------- engine helpers

/// Selected fixtures in selection order.
fn selected(e: &Engine) -> impl Iterator<Item = &PatchedFixture> {
    e.selected.iter().filter_map(|id| e.show.fixture(*id))
}

/// The first selected fixture type that `f` accepts (library index and a copy).
fn first_with(e: &Engine, f: impl Fn(&FixtureDef) -> bool) -> Option<(usize, FixtureDef)> {
    selected(e).find(|p| f(e.show.def_of(p))).map(|p| (p.def, e.show.def_of(p).clone()))
}

/// Selected fixtures of one type.
fn ids_of(e: &Engine, def: usize) -> Vec<u32> {
    selected(e).filter(|f| f.def == def).map(|f| f.id).collect()
}

/// Value a channel has now: the user's value, else what is being sent.
fn current(e: &Engine, id: u32, ch: usize) -> Option<u8> {
    let s = e.fixture_slot(id, ch)?;
    Some(e.programmer.get(&s).copied().unwrap_or_else(|| e.output()[s]))
}

fn pct(v: u8) -> u32 {
    (v as u32 * 100 + 127) / 255
}

/// Name of the chart range `v` falls in on the first selected fixture with `role` ("Prism in", "Strobe").
fn range_label(e: &Engine, role: R, v: u8) -> Option<String> {
    let f = selected(e).find(|f| e.show.def_of(f).find(role).is_some())?;
    let d = e.show.def_of(f);
    d.channels[d.find(role)?].range_of(v).map(|r| r.label.trim().to_string()).filter(|l| !l.is_empty())
}

/// Framing blades: generic channels named "Frame..." / "Blade...", and their rotation.
fn framing_channels(d: &FixtureDef) -> (Vec<usize>, Option<usize>) {
    let is_frame = |n: &str| n.contains("fram") || n.contains("blade");
    let blades = d
        .channels
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            let n = c.name.to_lowercase();
            is_frame(&n) && !n.contains("rot") && !n.contains("macro")
        })
        .map(|(i, _)| i)
        .take(8)
        .collect();
    let rot = d.channels.iter().position(|c| {
        let n = c.name.to_lowercase();
        is_frame(&n) && n.contains("rot")
    });
    (blades, rot)
}

/// Pick a colour on the selected fixtures: RGB (or CMY), with white / amber / UV off so it shows as picked
/// ("White" turns the white LEDs on instead).
fn pick_colour(e: &mut Engine, c: [u8; 3], white: bool) {
    e.set_color_selected(c[0], c[1], c[2]);
    for role in [R::White, R::White2, R::Amber, R::Uv] {
        e.set_role_selected(role, if white && role == R::White { 255 } else { 0 });
    }
}

/// The colour choices of the selected lasers whose colours switch on and off: each colour alone, all of them
/// together, and off; with the colours each one turns on.
fn laser_choices(e: &Engine) -> Vec<(String, Vec<[u8; 3]>)> {
    let mut colours: Vec<[u8; 3]> = Vec::new();
    for f in selected(e) {
        for (_, c) in e.show.def_of(f).laser_switches() {
            if !colours.contains(&c) {
                colours.push(c);
            }
        }
    }
    let name = |c: &[u8; 3]| match *c {
        LASER_RED => "Red",
        LASER_GREEN => "Green",
        _ => "Blue",
    };
    let mut out: Vec<(String, Vec<[u8; 3]>)> = colours.iter().map(|c| (name(c).to_string(), vec![*c])).collect();
    // "Red and green", "Red, green and blue"
    let words: Vec<String> = colours.iter().enumerate().map(|(i, c)| if i == 0 { name(c).to_string() } else { name(c).to_lowercase() }).collect();
    if let Some((last, rest)) = words.split_last().filter(|(_, rest)| !rest.is_empty()) {
        out.push((format!("{} and {last}", rest.join(", ")), colours.clone()));
    }
    if !out.is_empty() {
        out.push(("Off".into(), Vec::new()));
    }
    out
}

/// The colours the first selected laser that switches its colours has on now.
fn laser_now(e: &Engine) -> Option<Vec<[u8; 3]>> {
    let f = selected(e).find(|f| !e.show.def_of(f).laser_switches().is_empty())?;
    let d = e.show.def_of(f);
    Some(d.laser_switches().into_iter().filter(|(c, _)| current(e, f.id, *c).is_some_and(|v| d.switched_on(*c, v))).map(|s| s.1).collect())
}

/// Switch the selected lasers' colours: the ones in `on` on, the others off.
fn set_laser(e: &mut Engine, on: &[[u8; 3]]) {
    let sets: Vec<(u32, usize, u8)> = selected(e)
        .flat_map(|f| {
            let d = e.show.def_of(f);
            d.laser_switches().into_iter().map(move |(c, col)| (f.id, c, d.switch_value(c, on.contains(&col)))).collect::<Vec<_>>()
        })
        .collect();
    for (id, c, v) in sets {
        e.set_channel(id, c, v);
    }
}

/// A tile's colour for laser colours `on` (their mix; dark grey for off).
fn laser_tile_colour(on: &[[u8; 3]]) -> Color32 {
    let sum = on.iter().fold([0u32; 3], |a, c| [a[0] + c[0] as u32, a[1] + c[1] as u32, a[2] + c[2] as u32]);
    match sum.iter().copied().max().filter(|t| *t > 0) {
        Some(top) => Color32::from_rgb((sum[0] * 255 / top) as u8, (sum[1] * 255 / top) as u8, (sum[2] * 255 / top) as u8),
        None => Color32::from_gray(40),
    }
}

/// The selected lasers' colour switches as pills ("Red", "Green", "Red and green", "Off").
fn laser_pills(ui: &mut Ui, cx: &mut Cx) {
    let now = laser_now(cx.e);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (name, on) in laser_choices(cx.e) {
            if m::pill(ui, &name, now.as_ref() == Some(&on)).clicked() {
                set_laser(cx.e, &on);
                if on.is_empty() {
                    cx.e.stop_light_fx_selected();
                }
            }
        }
    });
}

/// The colour the first selected coloured fixture makes, ignoring its dimmer.
fn current_colour(e: &Engine) -> Option<Color32> {
    let f = selected(e).find(|f| {
        let d = e.show.def_of(f);
        d.has_rgb() || d.find(R::Cyan).is_some() || !d.color_wheels.is_empty()
    })?;
    let d = e.show.def_of(f);
    let v = |c: usize| current(e, f.id, c).unwrap_or(0);
    let get = |r: R| d.find(r).map(v).unwrap_or(0) as f32;
    if let (Some((mc, p)), Some(w)) = (d.presets_mode(), d.color_wheels.first()) {
        if d.same_mode(mc, v(mc), p) {
            if let Some((r, g, b)) = d.wheel_colour(w, v(w.channel)) {
                return Some(Color32::from_rgb(r, g, b));
            }
        }
    }
    let rgb = if d.has_rgb() {
        // white, amber and UV LEDs add to the mix
        let (wh, a, u) = (get(R::White).max(get(R::White2)), get(R::Amber), get(R::Uv));
        [get(R::Red) + wh + a + u * 0.35, get(R::Green) + wh + a * 0.6, get(R::Blue) + wh + u * 0.6]
    } else if d.find(R::Cyan).is_some() {
        [255.0 - get(R::Cyan), 255.0 - get(R::Magenta), 255.0 - get(R::Yellow)]
    } else {
        let w = d.color_wheels.first()?;
        let (r, g, b) = d.wheel_colour(w, v(w.channel)).unwrap_or((255, 255, 255));
        [r as f32, g as f32, b as f32]
    };
    Some(Color32::from_rgb(rgb[0].min(255.0) as u8, rgb[1].min(255.0) as u8, rgb[2].min(255.0) as u8))
}

/// Aim the selected fixtures: `x` = pan, `y` = tilt, 0..1. Uses the fine channels too (16-bit fixtures move
/// smoothly), skips locked axes and applies the fan out.
fn aim(e: &mut Engine, s: &WindowStates, x: Option<f32>, y: Option<f32>) {
    let (x, y) = (x.filter(|_| !s.pt_lock_pan), y.filter(|_| !s.pt_lock_tilt));
    let ids: Vec<u32> = e.selected.iter().copied().collect();
    for id in ids {
        let Some(f) = e.show.fixture(id) else { continue };
        let d = e.show.def_of(f).clone();
        windows::write_axes(e, id, &d, x, y);
    }
    windows::apply_fanning(e, s);
}

/// Point the selected fixtures at point `p` of the "where it points" disc (rim = `edge` degrees), each through its
/// own mount (its front at the top), the nearest way it can reach. A locked axis stays put and the other gets as
/// close as it can.
pub(super) fn aim_dir(e: &mut Engine, s: &WindowStates, p: (f32, f32), edge: f32) {
    let ids: Vec<u32> = e.selected.iter().copied().collect();
    for id in ids {
        let Some(f) = e.show.fixture(id) else { continue };
        let def = e.show.def_of(f).clone();
        let d = Disc::mounted(edge, &f.mount).direction(p);
        let Some(pos) = aim_of(e, f) else { continue };
        let (mount, zones) = (f.mount, f.keep_out.clone());
        let r = Range::of(&def);
        let cur = r.angles(pos);
        let a = match (s.pt_lock_pan, s.pt_lock_tilt) {
            (true, true) => continue,
            (true, false) => (cur.0, beam::tilt_towards(d, cur.0)),
            (false, true) => (beam::pan_towards(d, cur.1, r, cur.0), cur.1),
            _ => beam::aim(d, r, cur),
        };
        // not into a keep-out area: on its edge
        let a = mv::keep_out_angles(&mount, &zones, r, a);
        windows::write_aim(e, id, &def, r.positions(a));
    }
    windows::apply_fanning(e, s);
}

/// Point the selected fixtures of library entry `di` at pan/tilt angles `a` (degrees from the middle).
fn aim_angles(e: &mut Engine, di: usize, a: (f32, f32)) {
    let Some(def) = e.show.library.get(di).cloned() else { return };
    let p = Range::of(&def).positions(a);
    for id in ids_of(e, di) {
        windows::write_aim(e, id, &def, p);
    }
}

/// Pan/tilt of a fixture as 0..1 (16-bit when it has fine channels).
fn aim_of(e: &Engine, f: &PatchedFixture) -> Option<(f32, f32)> {
    let d = e.show.def_of(f);
    (d.find(R::Pan).is_some() || d.find(R::Tilt).is_some()).then(|| windows::pos_of16(windows::aim16(e, f.id, d)))
}

/// A selected fixture that moves: its id, ranges, pan/tilt angles now and how it sits in the room.
pub(super) struct Mover {
    pub id: u32,
    pub range: Range,
    pub at: (f32, f32),
    pub mount: Mount,
}

impl Mover {
    pub fn disc(&self, edge: f32) -> Disc {
        Disc::mounted(edge, &self.mount)
    }

    pub fn facing(&self) -> Vec3 {
        beam::direction(self.at)
    }
}

pub(super) fn movers(e: &Engine) -> Vec<Mover> {
    selected(e)
        .filter_map(|f| {
            let range = Range::of(e.show.def_of(f));
            Some(Mover { id: f.id, range, at: range.angles(aim_of(e, f)?), mount: f.mount })
        })
        .collect()
}

/// Change how the selected moving lights sit in the room; `f` also gets the direction each one points now.
/// Saved with the location.
fn set_mount(e: &mut Engine, f: impl Fn(&mut Mount, Vec3)) {
    for m in movers(e) {
        if let Some(p) = e.show.patch.iter_mut().find(|p| p.id == m.id) {
            f(&mut p.mount, m.facing());
        }
    }
}

/// What the middle of the disc is for the selected lights: "up" (all stand), "down" (all hang) or None (both).
pub(super) fn middle_is(ms: &[Mover]) -> Option<&'static str> {
    let hanging = ms.iter().filter(|m| m.mount.hanging).count();
    match hanging {
        0 => Some("up"),
        h if h == ms.len() => Some("down"),
        _ => None,
    }
}

/// Send a value for a while (lamp on/off, reset) and let go after 6 seconds.
fn pulse(e: &mut Engine, s: &mut WindowStates, role: R, value_of: impl Fn(&FixtureDef) -> Option<u8>) -> usize {
    let mut slots = Vec::new();
    let ids: Vec<u32> = e.selected.iter().copied().collect();
    for id in ids {
        let Some(f) = e.show.fixture(id) else { continue };
        let d = e.show.def_of(f);
        let (Some(c), Some(v)) = (d.find(role), value_of(d)) else { continue };
        e.set_channel(id, c, v);
        slots.extend(e.fixture_slot(id, c));
    }
    let n = slots.len();
    if n > 0 {
        s.release_at.push((Instant::now() + Duration::from_secs(6), slots));
    }
    n
}

// ----------------------------------------------------------------- drawing helpers

/// A fader for the channel with `role` on every selected fixture, greyed out when none has it.
fn role_fader(ui: &mut Ui, cx: &mut Cx, role: R, label: &str, accent: Color32) {
    role_fader_as(ui, cx, role, label, accent, true);
}

/// `role_fader`; `counted` adds "(2 of 5)" to the name when only some of the selected fixtures have the channel.
fn role_fader_as(ui: &mut Ui, cx: &mut Cx, role: R, label: &str, accent: Color32, counted: bool) {
    let n = cx.caps.has(role);
    let enabled = n > 0;
    let (v, over) = windows::role_state(cx.e, role).unwrap_or((0, false));
    let label = if counted && enabled && n < cx.caps.n { format!("{label}  ({n} of {})", cx.caps.n) } else { label.to_string() };
    let text = if !enabled {
        "—".to_string()
    } else {
        match range_label(cx.e, role, v) {
            Some(l) => format!("{l} · {}%", pct(v)),
            None => format!("{}%", pct(v)),
        }
    };
    let ir = ui.add_enabled_ui(enabled, |ui| m::fader(ui, ("role", role), &label, v, &text, accent, over, false));
    if let Some(nv) = ir.inner.set {
        cx.e.set_role_selected(role, nv);
    }
    if ir.inner.release {
        windows::release_role(cx.e, role);
    }
    if !enabled {
        ir.response.on_disabled_hover_text(format!("The selected fixture has no {} channel.", role.label().to_lowercase()));
    }
}

/// The colour or gobo wheel of the first selected fixture type that has one, as picture tiles to click, with a
/// button to edit them. A fixture with a wheel channel but no slots gets a button to set them up instead.
/// Returns false when there is no wheel at all.
fn wheel_tiles(ui: &mut Ui, cx: &mut Cx, gobo: bool) -> bool {
    let ctx = ui.ctx().clone();
    let (folder, what) = if gobo { ("Gobos", "gobos") } else { ("Colors", "colours") };
    let role = if gobo { R::Gobo1 } else { R::Color1 };
    let Some((di, d)) = first_with(cx.e, |d| !(if gobo { &d.gobo_wheels } else { &d.color_wheels }).is_empty()) else {
        // a wheel channel whose slots were never set up
        let Some((di, _)) = first_with(cx.e, |d| d.find(role).is_some()) else { return false };
        m::sub_heading(ui, &format!("{}{}", if gobo { "Gobo wheel" } else { "Colour wheel" }, note_only(cx, di)));
        m::hint(ui, &format!("The {what} on this fixture's wheel aren't set up yet, so there is nothing to click here."));
        if m::pill(ui, &format!("Set up the {what}…"), false).clicked() {
            cx.acts.edit_wheels = Some((di, gobo));
        }
        return true;
    };
    let ids = ids_of(cx.e, di);
    let wheels = if gobo { &d.gobo_wheels } else { &d.color_wheels };
    for (wi, wh) in wheels.iter().enumerate().take(4) {
        let title = if !gobo && wi == 0 && d.presets_mode().is_some() {
            "Colour presets".to_string()
        } else if wheels.len() > 1 {
            format!("{} {}", if gobo { "Gobo wheel" } else { "Colour wheel" }, wi + 1)
        } else {
            (if gobo { "Gobo wheel" } else { "Colour wheel" }).to_string()
        };
        ui.horizontal(|ui| {
            m::sub_heading(ui, &format!("{title}{}", note_only(cx, di)));
            if wi == 0 {
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let tip = if gobo { "Draw a picture for each gobo, or pick one from the fixture library" } else { "Pick the colour each slot really gives" };
                    if m::pill(ui, &format!("Edit {what}…"), false).on_hover_text(tip).clicked() {
                        cx.acts.edit_wheels = Some((di, gobo));
                    }
                });
            }
        });
        let cur = ids.first().and_then(|id| current(cx.e, *id, wh.channel));
        let mut blank = 0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let (size, bg) = if gobo { (vec2(46.0, 46.0), themed(Color32::from_gray(235))) } else { (vec2(40.0, 32.0), themed(Color32::from_gray(210))) };
            for slot in wh.slots.iter().take(64) {
                let pic = cx.assets.get(&ctx, folder, &slot.image);
                if pic.is_none() && (if gobo { slot.gobo.is_none() } else { slot.colours().is_empty() }) {
                    blank += 1;
                }
                let r = wheels::tile(ui, size, cur == Some(slot.value), bg, |p, r| wheels::paint_slot(p, r, slot, pic.as_ref(), gobo));
                if r.on_hover_text(format!("{} (DMX {})", slot.name(), slot.value)).clicked() {
                    for id in &ids {
                        cx.e.set_channel(*id, wh.channel, slot.value);
                    }
                }
            }
        });
        if blank > 0 {
            m::hint(ui, &format!("{blank} of these have no {} yet: press Edit {what}… to give them one.", if gobo { "picture" } else { "colour" }));
        }
    }
    true
}

/// Pill with an arrow in it (nudge buttons).
fn arrow_pill(ui: &mut Ui, dir: Dir, enabled: bool) -> egui::Response {
    let r = m::pill_on(ui, "", false, 40.0, enabled);
    let col = if enabled && ui.is_enabled() { accent_dark() } else { faint() };
    icons::arrow(ui.painter(), Rect::from_center_size(r.rect.center(), vec2(16.0, 16.0)), dir, col);
    r
}

fn note_only(cx: &Cx, def: usize) -> String {
    if cx.caps.types.len() > 1 {
        let name = cx.caps.types.iter().find(|t| t.0 == def).map(|t| t.1.clone()).unwrap_or_default();
        format!("  ({name} only)")
    } else {
        String::new()
    }
}

// ----------------------------------------------------------------- the panel

/// Draw the panel (when open) as a side panel on the right of the main window.
pub fn show(app: &mut App, ctx: &egui::Context) -> Actions {
    let view_id = egui::Id::new("ctl-pad-view");
    if !app.control.view_loaded {
        app.control.view = ctx.data_mut(|d| d.get_persisted::<PadView>(view_id)).unwrap_or_default();
        app.control.view_loaded = true;
    }
    let view = app.control.view;
    let acts = panel_side(app, ctx);
    if app.control.view != view {
        ctx.data_mut(|d| d.insert_persisted(view_id, app.control.view));
    }
    acts
}

fn panel_side(app: &mut App, ctx: &egui::Context) -> Actions {
    if !app.control.open {
        return Actions::default();
    }
    let screen = ctx.screen_rect().width();
    // about a third of the window: one column on 1080p, two on 1440p, three on very wide screens
    let default_w = (screen * 0.36).clamp(400.0, 900.0);
    let mut acts = Actions::default();
    egui::SidePanel::right("control")
        .resizable(true)
        .default_width(default_w)
        .width_range(360.0..=(screen * 0.75).max(400.0))
        .frame(egui::Frame::default().fill(page()))
        .show(ctx, |ui| {
            let mut e = app.rt.engine.lock().unwrap();
            let caps = Caps::new(&e);
            let mut cx = Cx { e: &mut e, s: &mut app.st, cs: &mut app.control, assets: &mut app.assets, caps: &caps, acts: Actions::default() };
            panel(ui, &mut cx);
            acts = cx.acts;
        });
    acts
}

fn panel(ui: &mut Ui, cx: &mut Cx) {
    egui::TopBottomPanel::top("ctl-head")
        .frame(egui::Frame::default().fill(bg()).inner_margin(egui::Margin { left: 14, right: 12, top: 12, bottom: 10 }))
        .show_inside(ui, |ui| header(ui, cx));
    // quick picks between the chips and the cards
    if cx.caps.n > 0 {
        egui::TopBottomPanel::top("ctl-quick")
            .frame(egui::Frame::default().fill(bg()).inner_margin(egui::Margin { left: 14, right: 12, top: 8, bottom: 8 }))
            .show_inside(ui, |ui| quick::strip(ui, cx));
    } else {
        quick::let_go(cx);
    }
    egui::TopBottomPanel::bottom("ctl-rec")
        .frame(egui::Frame::default().fill(bg()).inner_margin(egui::Margin { left: 14, right: 12, top: 10, bottom: 12 }))
        .show_inside(ui, |ui| record(ui, cx));
    egui::CentralPanel::default().frame(egui::Frame::default().fill(page()).inner_margin(egui::Margin::same(10))).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("ctl-scroll").auto_shrink([false, false]).drag_to_scroll(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
            if cx.caps.n == 0 {
                empty(ui, cx);
            } else {
                cards(ui, cx);
            }
        });
    });
}

fn header(ui: &mut Ui, cx: &mut Cx) {
    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
    let ctx = ui.ctx().clone();
    let n = cx.caps.n;
    let first = selected(cx.e).next().cloned();
    let w = ui.available_width();
    let (top, _) = ui.allocate_exact_size(vec2(w, 52.0), Sense::hover());
    // picture of the (first) fixture type
    let pic = Rect::from_min_size(top.min, vec2(52.0, 52.0));
    ui.painter().rect_filled(pic, 10.0, page());
    let tex = match &first {
        Some(f) => {
            let d = cx.e.show.def_of(f);
            cx.assets.fixture(&ctx, &d.image.clone(), icons::fallback(d) == Icon::PanTilt)
        }
        None => cx.assets.art(&ctx, Art::MovingHead),
    };
    assets::paint_fit(ui.painter(), pic.shrink(5.0), &tex);
    let (title, sub) = match (&first, n) {
        (None, _) => ("Fixture control".to_string(), "Nothing selected: click a fixture on the left.".to_string()),
        (Some(f), 1) => {
            let d = cx.e.show.def_of(f);
            let last = f.address as usize + d.channel_count().max(1) - 1;
            (f.label.clone(), format!("{}  ·  universe {}  ·  DMX {}–{}", d.display_name(), f.universe + 1, f.address, last))
        }
        (Some(_), _) => {
            let types: Vec<String> = cx.caps.types.iter().map(|t| format!("{} × {}", t.2, t.1)).collect();
            (format!("{n} fixtures selected"), types.join(",  "))
        }
    };
    let tx = pic.right() + 12.0;
    let close = Rect::from_min_size(pos2(top.right() - 30.0, top.top()), vec2(30.0, 30.0));
    let g = m::clipped(ui, &title, bold(17.0), ink(), close.left() - tx - 8.0);
    ui.painter().galley(pos2(tx, top.top() + 4.0), g, ink());
    let g = m::clipped(ui, &sub, m::font(12.0), muted(), close.left() - tx - 8.0);
    ui.painter().galley(pos2(tx, top.top() + 30.0), g, muted());
    let cr = ui.interact(close, ui.id().with("ctl-close"), Sense::click()).on_hover_text("Hide this panel (it comes back when you select a fixture)");
    if cr.hovered() {
        ui.painter().rect_filled(close, 8.0, track());
    }
    icons::cross(ui.painter(), close.shrink(9.0), 1.6, if cr.hovered() { ink() } else { muted() });
    if cr.clicked() {
        cx.cs.open = false;
    }
    // quick actions
    ui.add_enabled_ui(n > 0, |ui| {
        ui.horizontal_wrapped(|ui| {
            if m::pill(ui, "Find it", false).on_hover_text("Full white, shutter open, pan and tilt in the middle (straight up), so you can see which light it is").clicked() {
                cx.e.locate_selected();
            }
            if m::pill(ui, "Undo my changes", false)
                .on_hover_text("Let go of everything you changed on these fixtures, so the cue or scene that is playing controls them again")
                .clicked()
            {
                windows::undo_selected(cx.e, cx.s);
            }
            if m::pill(ui, "Select none", false).clicked() {
                cx.e.selected.clear();
            }
        });
    });
    // section chips: jump to a card; greyed when the selection can't do it
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for s in Section::ALL {
            let avail = cx.caps.available(s);
            let r = m::pill_on(ui, s.chip(), false, 0.0, avail);
            if !avail {
                r.on_hover_text(if n == 0 { "Select a fixture first." } else { s.missing() });
            } else if r.clicked() {
                cx.cs.collapsed.remove(&s);
                cx.cs.scroll_to = Some(s);
            }
        }
    });
}

/// Nothing selected: say what to do and offer quick ways to pick fixtures.
fn empty(ui: &mut Ui, cx: &mut Cx) {
    let ctx = ui.ctx().clone();
    let pics = [cx.assets.art(&ctx, Art::MovingHead), cx.assets.art(&ctx, Art::LedPar)];
    m::card(ui, true, |ui| {
        ui.horizontal(|ui| {
            for t in &pics {
                let (r, _) = ui.allocate_exact_size(vec2(84.0, 84.0), Sense::hover());
                assets::paint_fit(ui.painter(), r, t);
            }
        });
        ui.label(egui::RichText::new("Pick a light to control").font(bold(17.0)).color(ink()));
        m::hint(
            ui,
            "1.  Click a fixture on the left. Ctrl+click or drag a box to pick several.\n\
             2.  Change its brightness, colour and position here: everything is in this one panel.\n\
             3.  Like the look? Press \"Add as new step\" at the bottom to save it as a scene.",
        );
        let patch: Vec<(usize, String)> = {
            let mut seen = Vec::new();
            for f in &cx.e.show.patch {
                if !seen.iter().any(|(d, _)| *d == f.def) {
                    seen.push((f.def, cx.e.show.def_of(f).display_name()));
                }
            }
            seen
        };
        if patch.is_empty() {
            m::sub_heading(ui, "Your rig is empty");
            m::hint(ui, "Add the lights you have first. If yours isn't in the library, make it with the Fixture Creator.");
            ui.horizontal_wrapped(|ui| {
                if m::action(ui, "Add fixtures…", true).clicked() {
                    cx.acts.open_addfix = true;
                }
                if m::action(ui, "Fixture Creator…", false).clicked() {
                    cx.acts.open_creator = true;
                }
            });
            return;
        }
        m::sub_heading(ui, "Quick select");
        ui.horizontal_wrapped(|ui| {
            if m::pill(ui, "All fixtures", false).clicked() {
                cx.e.selected = cx.e.show.patch.iter().map(|f| f.id).collect();
            }
            for g in 0..cx.e.show.groups.len() {
                let name = cx.e.show.groups[g].name.clone();
                if m::pill(ui, &name, false).on_hover_text("Group").clicked() {
                    cx.e.select_group(g);
                }
            }
            for (d, name) in &patch {
                if m::pill(ui, &format!("All {name}"), false).clicked() {
                    cx.e.selected = cx.e.show.patch.iter().filter(|f| f.def == *d).map(|f| f.id).collect();
                }
            }
        });
    });
}

/// The section cards, balanced over 1-3 columns, and "All channels" across the full width below them.
fn cards(ui: &mut Ui, cx: &mut Cx) {
    let width = ui.available_width();
    // columns of at least 330 px: two on a 1080p screen, more when the panel is dragged wider
    let cols = ((width + 10.0) / 340.0).floor().clamp(1.0, 3.0) as usize;
    let mut col_h = vec![0.0f32; cols];
    let mut assign: Vec<Vec<Section>> = vec![Vec::new(); cols];
    for s in Section::ALL.into_iter().filter(|s| *s != Section::Channels) {
        let h = cx.cs.heights.get(&s).copied().unwrap_or(if cx.caps.available(s) { 300.0 } else { 70.0 });
        // the shortest column so far, the leftmost on a tie
        let k = (0..cols).fold(0, |best, i| if col_h[i] < col_h[best] - 1.0 { i } else { best });
        assign[k].push(s);
        col_h[k] += h + 10.0;
    }
    ui.columns(cols, |uis| {
        for (k, cu) in uis.iter_mut().enumerate() {
            cu.spacing_mut().item_spacing = vec2(10.0, 10.0);
            for s in &assign[k] {
                section_card(cu, cx, *s);
            }
        }
    });
    section_card(ui, cx, Section::Channels);
}

fn section_card(ui: &mut Ui, cx: &mut Cx, sec: Section) {
    let avail = cx.caps.available(sec);
    let collapsed = cx.cs.collapsed.contains(&sec);
    let r = m::card(ui, avail, |ui| {
        let k = cx.caps.count(sec);
        let note = if avail && k < cx.caps.n { format!("{k} of {} fixtures", cx.caps.n) } else { String::new() };
        let h = m::card_header(ui, sec.icon(), sec.title(), &note, avail, avail.then_some(collapsed));
        if h.clicked() {
            if collapsed {
                cx.cs.collapsed.remove(&sec);
            } else {
                cx.cs.collapsed.insert(sec);
            }
        }
        if !avail {
            ui.add_enabled_ui(false, |ui| m::hint(ui, sec.missing()));
            return;
        }
        if collapsed {
            return;
        }
        match sec {
            Section::Light => light(ui, cx),
            Section::Colour => colour(ui, cx),
            Section::Fx => fx::card(ui, cx),
            Section::Move => movement(ui, cx),
            Section::Beam => {
                for (role, label) in BEAM {
                    // a second frost only when there is one
                    if role != R::Frost2 || cx.caps.has(role) > 0 {
                        role_fader(ui, cx, role, label, m::ACCENT);
                    }
                }
            }
            Section::Gobo => gobos(ui, cx),
            Section::Effects => effects(ui, cx),
            Section::Framing => framing(ui, cx),
            Section::Channels => channels(ui, cx),
        }
    });
    cx.cs.heights.insert(sec, r.response.rect.height());
    if cx.cs.scroll_to == Some(sec) {
        ui.scroll_to_rect(r.response.rect, Some(Align::TOP));
        cx.cs.scroll_to = None;
    }
}

// ----------------------------------------------------------------- sections

fn light(ui: &mut Ui, cx: &mut Cx) {
    role_fader(ui, cx, R::Intensity, "Dimmer", m::ACCENT);
    // shutter
    let has_shutter = cx.caps.has(R::Shutter) > 0;
    // each light with its own open / closed values
    let (closed, open) = (shutter_sets(cx.e, false), shutter_sets(cx.e, true));
    let ir = ui.add_enabled_ui(has_shutter, |ui| {
        ui.horizontal(|ui| {
            m::sub_heading(ui, "Shutter");
            ui.add_space(8.0);
            if m::pill_sized(ui, "Closed", has_shutter && sets_on(cx.e, &closed), 76.0).on_hover_text("Close the shutter (also stops a flash or fade effect on it)").clicked() {
                apply_sets(cx.e, &closed);
                cx.e.stop_light_fx_selected();
            }
            if m::pill_sized(ui, "Open", has_shutter && sets_on(cx.e, &open), 76.0).clicked() {
                apply_sets(cx.e, &open);
            }
        });
    });
    if !has_shutter {
        ir.response.on_disabled_hover_text("No shutter channel: the light is always open.");
    }
    strobe(ui, cx);
    // lamp on/off and reset (discharge lamps and moving heads with a reset channel)
    let lamp_ok = selected(cx.e).any(|f| {
        let d = cx.e.show.def_of(f);
        d.find(R::Lamp).is_some() && d.lamp_values.is_some()
    });
    let reset_ok = selected(cx.e).any(|f| {
        let d = cx.e.show.def_of(f);
        d.find(R::Reset).is_some() && d.reset_value.is_some()
    });
    let ir = ui.add_enabled_ui(lamp_ok || reset_ok, |ui| {
        m::sub_heading(ui, "Lamp and reset (hold the button)");
        ui.horizontal_wrapped(|ui| {
            if m::hold_pill(ui, &mut cx.cs.hold, "Lamp on", 5.0, lamp_ok) {
                pulse(cx.e, cx.s, R::Lamp, |d| d.lamp_values.map(|v| v.0));
            }
            if m::hold_pill(ui, &mut cx.cs.hold, "Lamp off", 5.0, lamp_ok) {
                pulse(cx.e, cx.s, R::Lamp, |d| d.lamp_values.map(|v| v.1));
            }
            if m::hold_pill(ui, &mut cx.cs.hold, "Reset fixture", 3.0, reset_ok) {
                pulse(cx.e, cx.s, R::Reset, |d| d.reset_value);
            }
        });
    });
    if !(lamp_ok || reset_ok) {
        ir.response.on_disabled_hover_text("No lamp or reset channel (LED fixtures don't need one).");
    }
}

/// How the selection strobes: a strobe channel, the shutter, or (cheap LED PARs) the mode channel's strobe range with
/// the program speed.
#[derive(Default)]
struct StrobeInfo {
    role: R,
    /// The strobe now (for the mode channel: its speed, 0 when it isn't strobing) and whether the user set it.
    now: u8,
    over: bool,
    /// "Off": shutter open, the strobe channel's resting value, or the mode channel back to colour mixing (0).
    off: u8,
    /// The shutter's closed value (strobing through the shutter only).
    closed: u8,
    /// Slow, medium, fast.
    speeds: (u8, u8, u8),
    mode: Option<(usize, u8, Option<usize>)>,
}

impl StrobeInfo {
    fn strobing(&self) -> bool {
        self.now != self.off && !(self.role == R::Shutter && self.now == self.closed)
    }
}

/// None when nothing selected can strobe.
fn strobe_info(e: &Engine) -> Option<StrobeInfo> {
    let (di, d) = first_with(e, |d| d.find(R::Strobe).is_some() || d.mode_strobe().is_some() || d.find(R::Shutter).is_some())?;
    let first = ids_of(e, di).first().copied();
    let mode = d.mode_strobe();
    let strobe_ch = d.find(R::Strobe);
    let (closed, open) = d.shutter();
    let role = if strobe_ch.is_some() || mode.is_some() { R::Strobe } else { R::Shutter };
    let (now, over) = match mode {
        Some((mc, _, speed)) => {
            let over = first.map(|id| e.programmer_value(id, mc).is_some() || speed.and_then(|sp| e.programmer_value(id, sp)).is_some());
            (first.and_then(|id| e.strobe_value(id)).unwrap_or(0), over.unwrap_or(false))
        }
        None => windows::role_state(e, role).unwrap_or((0, false)),
    };
    let off = match (role, strobe_ch) {
        (R::Shutter, _) => open,
        (_, Some(c)) => d.channels[c].default,
        _ => 0,
    };
    Some(StrobeInfo { role, now, over, off, closed, speeds: d.strobe_speeds(), mode })
}

/// What strobe `level` (0 off, 1 slow, 2 medium, 3 fast) sets on each selected light, the way that light strobes: its
/// strobe channel, its mode channel (LED PARs) or its shutter, each with its own values.
pub(super) fn strobe_sets(e: &Engine, level: usize) -> Vec<(u32, usize, u8)> {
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

/// Open (or close) the shutter of every selected light, each with its own values.
fn shutter_sets(e: &Engine, open: bool) -> Vec<(u32, usize, u8)> {
    selected(e)
        .filter_map(|f| {
            let d = e.show.def_of(f);
            let (closed, op) = d.shutter();
            d.find(R::Shutter).map(|c| (f.id, c, if open { op } else { closed }))
        })
        .collect()
}

fn apply_sets(e: &mut Engine, sets: &[(u32, usize, u8)]) {
    for &(id, c, v) in sets {
        e.set_channel(id, c, v);
    }
}

fn sets_on(e: &Engine, sets: &[(u32, usize, u8)]) -> bool {
    !sets.is_empty() && sets.iter().all(|&(id, c, v)| e.fixture_slot(id, c).is_some_and(|s| e.programmer.get(&s).copied().unwrap_or(e.output()[s]) == v))
}

fn strobe(ui: &mut Ui, cx: &mut Cx) {
    let info = strobe_info(cx.e);
    let enabled = info.is_some();
    let StrobeInfo { role, now: sv, over, off: off_v, speeds: (lo, me, hi), mode: mode_strobe, .. } = info.unwrap_or_default();
    let text = if !enabled {
        "—".to_string()
    } else if sv == off_v {
        "Off".to_string()
    } else {
        range_label(cx.e, role, sv).unwrap_or_else(|| format!("{}%", pct(sv)))
    };
    let ir = ui.add_enabled_ui(enabled, |ui| {
        let out = m::fader(ui, "strobe", "Strobe", sv, &text, m::ACCENT, over, false);
        if let Some(v) = out.set {
            cx.e.set_role_selected(role, v);
        }
        if out.release {
            match mode_strobe {
                Some((mc, _, speed)) => {
                    let ids: Vec<u32> = cx.e.selected.iter().copied().collect();
                    for id in ids {
                        for c in std::iter::once(mc).chain(speed) {
                            if let Some(s) = cx.e.fixture_slot(id, c) {
                                cx.e.programmer.remove(&s);
                            }
                        }
                    }
                }
                None => windows::release_role(cx.e, role),
            }
        }
        ui.horizontal_wrapped(|ui| {
            for (level, (name, v)) in [("Off", off_v), ("Slow", lo), ("Medium", me), ("Fast", hi)].into_iter().enumerate() {
                if m::pill_sized(ui, name, enabled && sv == v, 64.0).clicked() {
                    // each light its own way (a mixed selection strobes on each one's channel)
                    let sets = strobe_sets(cx.e, level);
                    apply_sets(cx.e, &sets);
                }
            }
        });
    });
    if !enabled {
        ir.response.on_disabled_hover_text("This fixture can't strobe.");
    }
}

fn colour(ui: &mut Ui, cx: &mut Cx) {
    // lasers: each colour is on or off
    if cx.caps.lasers > 0 {
        m::sub_heading(ui, "Laser colours");
        laser_pills(ui, cx);
        m::hint(ui, "A laser's colours are either on or off: pick the ones that shine.");
        if cx.caps.lasers == cx.caps.n {
            return;
        }
        ui.add_space(6.0);
    }
    let mix = cx.caps.rgb + cx.caps.cmy > 0;
    // current colour + picker
    let ir = ui.add_enabled_ui(mix, |ui| {
        ui.horizontal(|ui| {
            let h = 120.0;
            let (sw, _) = ui.allocate_exact_size(vec2(64.0, h), Sense::hover());
            let col = current_colour(cx.e).unwrap_or(Color32::BLACK);
            ui.painter().rect(sw, 8.0, col, Stroke::new(1.0_f32, card_border()), StrokeKind::Inside);
            ui.painter().text(sw.center_bottom() - vec2(0.0, 12.0), Align2::CENTER_CENTER, "Now", m::font(11.0), m::text_on(col));
            let pk_w = ui.available_width();
            let (pk, resp) = ui.allocate_exact_size(vec2(pk_w, h), if mix { Sense::click_and_drag() } else { Sense::hover() });
            let mut mesh = egui::Mesh::default();
            let (nx, ny) = (36usize, 8usize);
            for j in 0..=ny {
                for i in 0..=nx {
                    let c: Color32 = egui::ecolor::Hsva::new(i as f32 / nx as f32, 1.0 - j as f32 / ny as f32, 1.0, 1.0).into();
                    mesh.colored_vertex(pk.min + vec2(pk.width() * i as f32 / nx as f32, pk.height() * j as f32 / ny as f32), c);
                }
            }
            for j in 0..ny {
                for i in 0..nx {
                    let a = (j * (nx + 1) + i) as u32;
                    mesh.add_triangle(a, a + 1, a + nx as u32 + 1);
                    mesh.add_triangle(a + 1, a + nx as u32 + 2, a + nx as u32 + 1);
                }
            }
            ui.painter().add(mesh);
            ui.painter().rect_stroke(pk, 2.0, Stroke::new(1.0_f32, card_border()), StrokeKind::Inside);
            // where the current colour sits on the picker
            let hsv = egui::ecolor::Hsva::from(col);
            if mix && hsv.v > 0.05 {
                let at = pk.min + vec2(hsv.h * pk.width(), (1.0 - hsv.s) * pk.height());
                ui.painter().circle_stroke(at, 7.0, Stroke::new(3.0_f32, Color32::from_black_alpha(140)));
                ui.painter().circle_stroke(at, 7.0, Stroke::new(1.5_f32, Color32::WHITE));
            }
            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on()) {
                let hue = ((p.x - pk.left()) / pk.width()).clamp(0.0, 1.0);
                let sat = 1.0 - ((p.y - pk.top()) / pk.height()).clamp(0.0, 1.0);
                let c: Color32 = egui::ecolor::Hsva::new(hue, sat, 1.0, 1.0).into();
                cx.s.picked = c;
                pick_colour(cx.e, [c.r(), c.g(), c.b()], false);
            }
            resp.on_hover_text("Click or drag to pick a colour");
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (name, c) in QUICK_COLOURS {
                let col = Color32::from_rgb(c[0], c[1], c[2]);
                let r = wheels::tile(ui, vec2(30.0, 30.0), false, col, |_, _| {}).on_hover_text(name);
                if r.clicked() {
                    pick_colour(cx.e, c, name == "White");
                }
            }
        });
    });
    if !mix {
        ir.response.on_disabled_hover_text("No colour mixing (red/green/blue or CMY) on this fixture: use its colour wheel below.");
    }
    // colour wheels and LED PAR colour presets
    wheel_tiles(ui, cx, false);
    // mixing faders: RGB LEDs (white/amber/UV greyed when missing), or CMY flags
    let any_rgb = [R::Red, R::Green, R::Blue, R::White, R::Amber, R::Uv].iter().any(|r| cx.caps.has(*r) > 0);
    if cx.caps.rgb > 0 || (any_rgb && cx.caps.cmy == 0) {
        m::sub_heading(ui, "Mix it yourself");
        for (role, label, col) in [
            (R::Red, "Red", Color32::from_rgb(0xE5, 0x2B, 0x2B)),
            (R::Green, "Green", Color32::from_rgb(0x1E, 0xA8, 0x40)),
            (R::Blue, "Blue", Color32::from_rgb(0x2A, 0x5C, 0xE6)),
            (R::White, "White", Color32::from_rgb(0xD5, 0xD9, 0xDE)),
            (R::Amber, "Amber", Color32::from_rgb(0xFF, 0xA8, 0x00)),
            (R::Uv, "UV", Color32::from_rgb(0x84, 0x3C, 0xDC)),
        ] {
            role_fader(ui, cx, role, label, col);
        }
        if cx.caps.has(R::White2) > 0 {
            role_fader(ui, cx, R::White2, "Warm white", Color32::from_rgb(0xFF, 0xD2, 0x96));
        }
    }
    if cx.caps.cmy > 0 {
        m::sub_heading(ui, "Colour mixing (CMY)");
        role_fader(ui, cx, R::Cyan, "Cyan", Color32::from_rgb(0x00, 0xC4, 0xD8));
        role_fader(ui, cx, R::Magenta, "Magenta", Color32::from_rgb(0xD8, 0x00, 0xB0));
        role_fader(ui, cx, R::Yellow, "Yellow", Color32::from_rgb(0xF0, 0xD0, 0x00));
        if cx.caps.rgb == 0 {
            role_fader(ui, cx, R::Amber, "CTO (warmer white)", Color32::from_rgb(0xFF, 0xB0, 0x50));
        }
    }
    if !mix && !any_rgb {
        ui.add_enabled_ui(false, |ui| m::hint(ui, "No colour mixing on this fixture: pick a colour from the wheel above."));
    }
}

fn movement(ui: &mut Ui, cx: &mut Cx) {
    scene_movement(ui, cx);
    let width = ui.available_width();
    // pad and controls side by side when there is room, else the pad above them
    let wide = width >= 480.0;
    let size = if wide { (width * 0.5).min(340.0) } else { width.min(360.0) };
    if wide {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(size);
                pad(ui, cx, size);
                pad_hint(ui, cx);
            });
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                move_controls(ui, cx);
            });
        });
    } else {
        pad(ui, cx, size);
        pad_hint(ui, cx);
        move_controls(ui, cx);
    }
    move_extras(ui, cx);
    move_range(ui, cx);
}

fn pad_hint(ui: &mut Ui, cx: &Cx) {
    let middle = match middle_is(&movers(cx.e)) {
        Some(up) => format!("straight {up}"),
        None => "straight out of the top of each light".into(),
    };
    m::hint(
        ui,
        &if cx.cs.view.three_d {
            "Drag on the floor, walls or ceiling to point the selected lights there. Right-drag turns the view, scroll zooms. \
             Set each light's place in the bigger 3D view."
                .to_string()
        } else if cx.cs.view.grid {
            format!(
                "Left-right turns the light (pan), up-down tilts it. The middle points {middle}, so a circle round \
                 the middle comes out as a figure 8. \"Where it points\" doesn't have that problem."
            )
        } else {
            format!("The dot is where the light points: the middle is {middle}, the dashed ring is level with the walls. Drag to aim.")
        },
    );
}

pub(super) const PAD_BG: Color32 = Color32::from_rgb(0x1E, 0x29, 0x36);
pub(super) const PAD_LINE: Color32 = Color32::from_rgb(0x2C, 0x3A, 0x4A);
pub(super) const PAD_TEXT: Color32 = Color32::from_rgb(0x8A, 0x9B, 0xAE);
pub(super) const PAD_DOT: Color32 = Color32::from_rgb(0x3F, 0xD0, 0xF0);

/// The aiming pad: drag to point every selected fixture. Dots show where each one points, and a line shows the
/// path the first one takes round the shape (while it runs, or while the shape controls are pointed at).
fn pad(ui: &mut Ui, cx: &mut Cx, size: f32) {
    let view = cx.cs.view;
    let movers = movers(cx.e);
    // the rim of the disc is the furthest any selected light leans; each light has its own disc (its front at the
    // top), so they all show the same way round
    let edge = movers.iter().map(|m| m.range.tilt / 2.0).fold(90.0, f32::max);
    let running = cx.s.shape_on;
    // the next round of the shape, as pan/tilt angles: a copy of the run goes on ahead (turning back at the end of
    // the pan range like the real one)
    let path = movers.first().filter(|_| running || cx.cs.shape_preview).map(|m| {
        let mut run = cx.s.shape_runs.get(&m.id).filter(|_| running).map(|r| r.0.clone()).unwrap_or_else(|| beam::ShapeRun::new(m.at));
        let size = windows::shape_degrees(cx.s.shape_size);
        let n = 160;
        let disc = m.disc(edge);
        let fx = windows::move_fx(cx.s);
        let customs = &cx.e.show.patterns;
        let point = |ph: f32| fx.point(customs, 0, 1, ph);
        let n = (n as f32 * fx.cycle()) as usize;
        let pts: Vec<(f32, f32)> = (0..n).map(|_| run.step_with(&disc, &point, size, 1.0 / 160.0, m.range)).collect();
        (m, pts)
    });
    if view.three_d {
        let path3 = path.as_ref().map(|(m, pts)| (m.id, pts.as_slice(), running));
        stage::view(ui, vec2(size, size), cx.e, cx.s, cx.assets, &mut cx.cs.cam3d, stage::Mode::Aim, path3);
        return;
    }
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 10.0, PAD_BG);
    let path_stroke = if running {
        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(0x3F, 0xD0, 0xF0, 150))
    } else {
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 140))
    };
    let small = m::font(11.0);
    let middle = middle_is(&movers);
    let dots: Vec<egui::Pos2>;
    let mut from = None;
    if view.grid {
        // the grid: x = pan, y = tilt
        let (fx, fy) = (cx.s.pt_inv_x, cx.s.pt_inv_y);
        let to_screen = |(x, y): (f32, f32)| {
            let x = if fx { 1.0 - x } else { x };
            let y = if fy { 1.0 - y } else { y };
            pos2(rect.left() + 8.0 + x * (rect.width() - 16.0), rect.top() + 8.0 + y * (rect.height() - 16.0))
        };
        for i in 1..8 {
            let t = i as f32 / 8.0;
            let col = if i == 4 { Color32::from_rgb(0x4A, 0x5E, 0x74) } else { PAD_LINE };
            p.line_segment([pos2(rect.left() + rect.width() * t, rect.top() + 4.0), pos2(rect.left() + rect.width() * t, rect.bottom() - 4.0)], Stroke::new(1.0_f32, col));
            p.line_segment([pos2(rect.left() + 4.0, rect.top() + rect.height() * t), pos2(rect.right() - 4.0, rect.top() + rect.height() * t)], Stroke::new(1.0_f32, col));
        }
        p.text(rect.center() + vec2(5.0, 4.0), Align2::LEFT_TOP, format!("straight {}", middle.unwrap_or("out")), small.clone(), PAD_TEXT);
        p.text(rect.left_bottom() + vec2(10.0, -10.0), Align2::LEFT_BOTTOM, "Pan ↔   Tilt ↕", small, PAD_TEXT);
        if let Some((m, path)) = &path {
            let pts: Vec<egui::Pos2> = path.iter().map(|a| to_screen(m.range.positions(*a))).collect();
            polyline(&p, &pts, path_stroke, rect.width() * 0.3, !running);
        }
        dots = movers.iter().map(|m| to_screen(m.range.positions(m.at))).collect();
        if let Some(pp) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on()) {
            let mut x = ((pp.x - rect.left() - 8.0) / (rect.width() - 16.0)).clamp(0.0, 1.0);
            let mut y = ((pp.y - rect.top() - 8.0) / (rect.height() - 16.0)).clamp(0.0, 1.0);
            if fx {
                x = 1.0 - x;
            }
            if fy {
                y = 1.0 - y;
            }
            aim(cx.e, cx.s, Some(x), Some(y));
        }
    } else {
        // where it points, seen from above: the middle is straight up, the rim the furthest it leans
        let c = rect.center();
        let rad = rect.width() / 2.0 - 12.0;
        let to_screen = |q: (f32, f32)| c + vec2(q.0, q.1) * rad;
        // lighter above level, darker below it, darkest past what the (first) light can reach
        let reach = movers.first().map_or(edge, |m| m.range.tilt / 2.0).min(edge);
        let level = rad * 90.0 / edge;
        p.circle_filled(c, rad, Color32::from_rgb(0x14, 0x1B, 0x24));
        p.circle_filled(c, rad * reach / edge, Color32::from_rgb(0x1D, 0x28, 0x35));
        p.circle_filled(c, level.min(rad * reach / edge), Color32::from_rgb(0x2B, 0x3C, 0x50));
        for deg in [30.0, 60.0, 120.0] {
            if deg < edge {
                p.circle_stroke(c, rad * deg / edge, Stroke::new(1.0_f32, PAD_LINE));
            }
        }
        p.line_segment([c - vec2(rad, 0.0), c + vec2(rad, 0.0)], Stroke::new(1.0_f32, PAD_LINE));
        p.line_segment([c - vec2(0.0, rad), c + vec2(0.0, rad)], Stroke::new(1.0_f32, PAD_LINE));
        // keep-out areas (Moves tab), in red
        let zones: Vec<Vec<mothdmx_core::fixture::Zone>> =
            movers.iter().filter_map(|m| cx.e.show.fixture(m.id)).map(|f| f.keep_out.clone()).filter(|z| !z.is_empty()).collect();
        super::movement::paint_zones(&p, c, rad, edge, &zones);
        // level with the walls
        let ring: Vec<egui::Pos2> = (0..=96).map(|i| c + egui::Vec2::angled(i as f32 / 96.0 * std::f32::consts::TAU) * level).collect();
        p.extend(egui::Shape::dashed_line(&ring, Stroke::new(1.5_f32, Color32::from_rgb(0x6A, 0x85, 0xA0)), 6.0, 5.0));
        let (centre, past) = match middle {
            Some("up") => ("Ceiling", "Below level"),
            Some(_) => ("Floor", "Above level"),
            None => ("Straight out", "Past level"),
        };
        p.text(c + vec2(0.0, 21.0), Align2::CENTER_TOP, centre, small.clone(), PAD_TEXT);
        // the front of the room, once every selected light knows where it is
        if !movers.is_empty() && movers.iter().all(|m| m.mount.front.is_some()) {
            p.text(c - vec2(0.0, rad - 4.0), Align2::CENTER_TOP, "Front", m::font(11.5), Color32::from_rgb(0xB8, 0xC6, 0xD4));
        }
        p.text(c + vec2(4.0, level - 4.0), Align2::LEFT_BOTTOM, "Walls", small.clone(), PAD_TEXT);
        if edge > 100.0 {
            p.text(c + vec2(4.0, (level + rad) / 2.0), Align2::LEFT_CENTER, past, small, PAD_TEXT);
        }
        if let Some((m, path)) = &path {
            let disc = m.disc(edge);
            let pts: Vec<egui::Pos2> = path.iter().map(|a| to_screen(disc.point(beam::direction(*a)))).collect();
            polyline(&p, &pts, path_stroke, rad, !running);
        }
        dots = movers.iter().map(|m| to_screen(m.disc(edge).point(m.facing()))).collect();
        // the (first) light itself in the middle, seen from above
        if let (Some(m), Some(d)) = (movers.first(), dots.first()) {
            light_icon(&p, c, *d - c, beam::lean(m.facing()));
        }
        from = Some(c);
        if let Some(pp) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on()) {
            let mut q = (pp - c) / rad;
            if q.length() > 1.0 {
                q = q.normalized();
            }
            aim_dir(cx.e, cx.s, (q.x, q.y), edge);
        }
    }
    // the light leans from the middle towards its dot
    if let (Some(c), Some(d)) = (from, dots.first()) {
        if c.distance(*d) > 14.0 {
            let start = c + (*d - c).normalized() * 15.0;
            p.line_segment([start, *d], Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(0x3F, 0xD0, 0xF0, 90)));
        }
    }
    for (i, d) in dots.iter().enumerate().rev() {
        if i == 0 {
            p.circle_filled(*d, 8.0, PAD_DOT);
            p.circle_stroke(*d, 8.0, Stroke::new(2.0_f32, Color32::WHITE));
        } else {
            p.circle_filled(*d, 5.0, Color32::from_rgba_unmultiplied(0x3F, 0xD0, 0xF0, 150));
        }
    }
    let tip = if view.grid { "Drag to aim. Every selected fixture follows." } else { "Drag to where the light should point. Every selected light follows." };
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::Crosshair);
}

/// The light seen from above, in the middle of the disc: its base with a notch on the front side (the top of the
/// disc), and its head turned towards the dot (`toward`, from the middle) and leaning `lean` degrees.
pub(super) fn light_icon(p: &egui::Painter, c: egui::Pos2, toward: egui::Vec2, lean: f32) {
    let base = Rect::from_center_size(c, vec2(30.0, 30.0));
    let rim = Color32::from_rgb(0x8A, 0x9B, 0xAE);
    p.rect(base, 6.0, Color32::from_rgb(0x34, 0x44, 0x56), Stroke::new(1.0_f32, rim), StrokeKind::Inside);
    // the front of the room
    let front = vec![pos2(c.x - 5.0, base.top()), pos2(c.x + 5.0, base.top()), pos2(c.x, base.top() - 6.0)];
    p.add(egui::Shape::convex_polygon(front, Color32::from_rgb(0xB8, 0xC6, 0xD4), Stroke::NONE));
    // the head: turned towards the dot, its lens further out the more it leans (seen from above)
    let dir = if toward.length() > 1.0 { toward.normalized() } else { vec2(0.0, -1.0) };
    let side = vec2(-dir.y, dir.x);
    for k in [-1.0, 1.0] {
        p.line_segment([c + side * 9.5 * k - dir * 4.0, c + side * 9.5 * k + dir * 4.0], Stroke::new(2.5_f32, rim));
    }
    let out = 7.0 * lean.to_radians().sin().max(0.0);
    let head = Color32::from_rgb(0x55, 0x68, 0x7D);
    p.line_segment([c - dir * 2.5, c + dir * out], Stroke::new(11.0_f32, head));
    p.circle_filled(c - dir * 2.5, 5.5, head);
    p.circle_filled(c + dir * out, 5.5, head);
    p.circle_filled(c + dir * out, if lean < 15.0 { 4.5 } else { 3.5 }, PAD_DOT);
}

/// A line through `pts`, broken where it jumps further than `max_jump` (pan going the other way round).
fn polyline(p: &egui::Painter, pts: &[egui::Pos2], stroke: Stroke, max_jump: f32, dashed: bool) {
    let mut run: Vec<egui::Pos2> = Vec::new();
    let flush = |run: &mut Vec<egui::Pos2>| {
        if run.len() > 1 {
            if dashed {
                p.extend(egui::Shape::dashed_line(run, stroke, 5.0, 4.0));
            } else {
                p.add(egui::Shape::line(run.clone(), stroke));
            }
        }
        run.clear();
    };
    for &q in pts {
        if run.last().is_some_and(|l| l.distance(q) > max_jump) {
            flush(&mut run);
        }
        run.push(q);
    }
    flush(&mut run);
}

fn move_controls(ui: &mut Ui, cx: &mut Cx) {
    role_fader(ui, cx, R::Pan, "Pan (turn)", m::ACCENT);
    role_fader(ui, cx, R::Tilt, "Tilt (lean)", m::ACCENT);
    let view = cx.cs.view;
    let ms = movers(cx.e);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let (name, tip) = if middle_is(&ms) == Some("down") {
            ("Straight down", "Point straight down at the floor (pan and tilt in the middle)")
        } else {
            ("Straight up", "Point straight up at the ceiling (pan and tilt in the middle)")
        };
        if m::pill(ui, name, false).on_hover_text(tip).clicked() {
            aim(cx.e, cx.s, Some(0.5), Some(0.5));
        }
        if m::pill(ui, "Lock pan", cx.s.pt_lock_pan).on_hover_text("Only tilt: the light leans but doesn't turn").clicked() {
            cx.s.pt_lock_pan = !cx.s.pt_lock_pan;
        }
        if m::pill(ui, "Lock tilt", cx.s.pt_lock_tilt).on_hover_text("Only pan: the light turns but doesn't lean").clicked() {
            cx.s.pt_lock_tilt = !cx.s.pt_lock_tilt;
        }
    });
    m::sub_heading(ui, "Pad");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        if m::pill(ui, "Where it points", !view.grid && !view.three_d)
            .on_hover_text("A map of where the light points, seen from above: the middle is straight up, the ring is the walls")
            .clicked()
        {
            cx.cs.view = PadView { grid: false, three_d: false };
        }
        if m::pill(ui, "Pan & tilt", view.grid && !view.three_d).on_hover_text("Left-right is pan, up-down is tilt").clicked() {
            cx.cs.view = PadView { grid: true, three_d: false };
        }
        if m::pill(ui, "3D", view.three_d).on_hover_text("The room in 3D: every light at its place with its beam").clicked() {
            cx.cs.view = PadView { grid: false, three_d: true };
        }
        if view.three_d && m::pill(ui, "Bigger 3D view…", false).on_hover_text("Open the 3D stage window: place the lights and set the room size").clicked() {
            cx.acts.open_stage = true;
        }
    });
    if view.grid && !view.three_d {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if m::pill(ui, "Flip ↔", cx.s.pt_inv_x).on_hover_text("Turn the pad round left-right, to match where you stand").clicked() {
                cx.s.pt_inv_x = !cx.s.pt_inv_x;
            }
            if m::pill(ui, "Flip ↕", cx.s.pt_inv_y).on_hover_text("Turn the pad round up-down").clicked() {
                cx.s.pt_inv_y = !cx.s.pt_inv_y;
            }
        });
    }
    where_it_is(ui, cx, &ms);
    m::sub_heading(ui, "Nudge");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let step = cx.cs.nudge;
        for (dir, role, delta) in [(Dir::Left, R::Pan, -step), (Dir::Right, R::Pan, step), (Dir::Up, R::Tilt, -step), (Dir::Down, R::Tilt, step)] {
            let locked = if role == R::Pan { cx.s.pt_lock_pan } else { cx.s.pt_lock_tilt };
            let tip = if role == R::Pan { "Turn a little (pan)" } else { "Lean a little (tilt)" };
            if arrow_pill(ui, dir, true).on_hover_text(tip).clicked() && !locked {
                cx.e.nudge_role_selected(role, delta);
            }
        }
        ui.add_space(6.0);
        for (name, v) in [("Fine", 1), ("Normal", 4), ("Big", 16)] {
            if m::pill(ui, name, cx.cs.nudge == v).on_hover_text("How far one click moves").clicked() {
                cx.cs.nudge = v;
            }
        }
    });
    role_fader(ui, cx, R::PtSpeed, "Movement speed", m::ACCENT);
}

/// How the selected lights sit in the room: standing or hanging, which way is the front, and which way pan turns.
/// Saved per fixture in the location, so the pad shows every light the same way round.
fn where_it_is(ui: &mut Ui, cx: &mut Cx, ms: &[Mover]) {
    let n = ms.len();
    if n == 0 {
        return;
    }
    let count = |f: fn(&Mount) -> bool| ms.iter().filter(|m| f(&m.mount)).count();
    let (hanging, fronts, swapped) = (count(|m| m.hanging), count(|m| m.front.is_some()), count(|m| m.mirror));
    let ids: Vec<u32> = ms.iter().map(|m| m.id).collect();
    m::sub_heading(ui, if n > 1 { "Where these lights are" } else { "Where this light is" });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        if m::pill(ui, "On the floor", hanging == 0).on_hover_text("Stands on the floor or a table: straight up lights the ceiling").clicked() {
            set_mount(cx.e, |m, _| m.hanging = false);
        }
        if m::pill(ui, "Hanging", hanging == n).on_hover_text("Hangs upside down from a bar: straight down lights the floor").clicked() {
            set_mount(cx.e, |m, _| m.hanging = true);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        // straight up has no direction to call the front
        let can = ms.iter().any(|m| Disc::facing(m.facing()).is_some());
        let r = m::pill_on(ui, "This is the front", fronts == n, 0.0, can);
        if !can {
            r.on_hover_text("Lean the light towards the front wall first (drag the dot away from the middle).");
        } else if r
            .on_hover_text("Point the light at the front of the room (the wall you face), then press this. Each light remembers its own front.")
            .clicked()
        {
            set_mount(cx.e, |m, d| {
                if let Some(f) = Disc::facing(d) {
                    m.set_front(f);
                }
            });
            cx.cs.mount_step = (MountStep::FrontSaved, ids.clone());
        }
        let r = m::pill_on(ui, "Point right", false, 0.0, fronts == n);
        if fronts < n {
            r.on_hover_text("Set the front first.");
        } else if r.on_hover_text("Level, to your right as you face the front: checks that left and right match the room").clicked() {
            let edge = ms.iter().map(|m| m.range.tilt / 2.0).fold(90.0, f32::max);
            aim_dir(cx.e, cx.s, (90.0 / edge, 0.0), edge);
            cx.cs.mount_step = (MountStep::PointedRight, ids.clone());
        }
        if m::pill(ui, "Swap left ↔ right", swapped == n)
            .on_hover_text("The dot shows the light on the wrong side (left instead of right)? Press this. Saved for the selected lights.")
            .clicked()
        {
            let on = swapped < n;
            set_mount(cx.e, |m, _| m.mirror = on);
            cx.cs.mount_step = (MountStep::Swapped, ids.clone());
        }
    });
    let lights = if n > 1 { "the lights" } else { "the light" };
    let hint = if fronts < n {
        if n > 1 {
            "1.  Set the front of each light: select it, drag the dot until it points at the front wall, then press \"This is the front\".".to_string()
        } else {
            "1.  Drag the dot until the light points at the front wall (the one you face), then press \"This is the front\".".to_string()
        }
    } else {
        // the step goes with the lights it was for
        let step = if cx.cs.mount_step.1 == ids { cx.cs.mount_step.0 } else { MountStep::Idle };
        match step {
            MountStep::FrontSaved => format!("Front saved.  2.  Press \"Point right\": {lights} should turn to your right as you face the front."),
            MountStep::PointedRight => {
                format!("Is {lights} pointing to your right? Then left and right are set. If it points left, press \"Swap left ↔ right\".")
            }
            MountStep::Swapped => "Swapped: the dot now shows the other side. Press \"Point right\" again to check.".to_string(),
            MountStep::Idle => String::new(),
        }
    };
    if !hint.is_empty() {
        m::hint(ui, &format!("{hint} It's saved with the location."));
    }
    up_against(ui, cx.e, &ids);
}

/// The walls the lights are up against (the 3D stage's right-click menu has the same): they never shine at them, the
/// red part of the pad. Saved on each light with the rig.
fn up_against(ui: &mut Ui, e: &mut Engine, ids: &[u32]) {
    let zones: Vec<Vec<mothdmx_core::fixture::Zone>> = ids.iter().filter_map(|id| e.show.fixture(*id)).map(|f| f.keep_out.clone()).collect();
    let set = |e: &mut Engine, what: &dyn Fn(&mut Vec<mothdmx_core::fixture::Zone>)| {
        for f in e.show.patch.iter_mut().filter(|f| ids.contains(&f.id)) {
            what(&mut f.keep_out);
        }
    };
    m::sub_heading(ui, "Up against a wall");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let free = zones.iter().all(|z| !mv::Against::of(z).any());
        if m::pill(ui, "No: shines all round", free).on_hover_text("Nothing right next to it: it may point anywhere, behind it too").clicked() {
            set(e, &|z| mv::Against::WALLS.iter().for_each(|w| mv::set_against(z, *w, false)));
        }
        for w in mv::Against::WALLS {
            let on = zones.iter().all(|z| z.contains(&w.zone()));
            let name = w.wall_name();
            let label = format!("{}{}", name[..1].to_uppercase(), &name[1..]);
            if m::pill(ui, &label, on).on_hover_text(format!("It never shines at the {name} (nor at the floor or ceiling between it and that wall)")).clicked() {
                set(e, &|z| mv::set_against(z, w, !on));
            }
        }
    });
    m::hint(ui, "It never points at a wall it's up against (the red part of the pad). Draw areas of your own on the Moves tab.");
}


/// Pan, tilt and their fine channels: where a light points.
fn is_aim(d: &FixtureDef, ch: usize) -> bool {
    matches!(d.channels.get(ch).map(|c| c.role), Some(R::Pan | R::PanFine | R::Tilt | R::TiltFine))
}

/// Whether scene `seq` moves lights: where they point changes from step to step (a movement saved from the Moves tab),
/// or a step has a movement effect.
fn scene_moves(e: &Engine, seq: &Sequence) -> bool {
    let aim = |st: &Step| {
        let mut v: Vec<(u32, usize, u8)> = st
            .values
            .iter()
            .filter(|v| v.mode != ChannelMode::Off && e.show.fixture(v.fixture).is_some_and(|f| is_aim(e.show.def_of(f), v.channel)))
            .map(|v| (v.fixture, v.channel, v.value))
            .collect();
        v.sort_unstable();
        v
    };
    let first = seq.steps.first().map(aim).unwrap_or_default();
    seq.steps.iter().any(|st| st.effects.iter().any(|fx| fx.kind.group() == mothdmx_core::effects::FxGroup::Movement))
        || seq.steps.iter().skip(1).any(|st| aim(st) != first)
}

/// Make scene `seq` stand still: every light keeps pointing where the scene starts (its first pan / tilt), in every
/// step, and movement effects go; a light that only moved by an effect keeps pointing where the effect went round
/// (its value set now, else the channel's resting value), so the scene never ends up empty. Steps left with nothing
/// else in them, or the same as the step before, join that step, so the scene lasts as long as it did. Returns how
/// many steps it has now.
fn hold_still(e: &Engine, seq: &mut Sequence) -> usize {
    use mothdmx_core::sequence::StepValue;
    let aim = |v: &StepValue| e.show.fixture(v.fixture).is_some_and(|f| is_aim(e.show.def_of(f), v.channel));
    let mut start: Vec<StepValue> = Vec::new();
    for v in seq.steps.iter().flat_map(|st| st.values.iter()).filter(|v| v.mode != ChannelMode::Off && aim(v)) {
        if !start.iter().any(|s| (s.fixture, s.channel) == (v.fixture, v.channel)) {
            start.push(*v);
        }
    }
    let moved: Vec<u32> = seq
        .steps
        .iter()
        .flat_map(|st| st.effects.iter())
        .filter(|fx| fx.kind.group() == mothdmx_core::effects::FxGroup::Movement)
        .flat_map(|fx| fx.fixtures.iter().copied())
        .collect();
    for id in moved {
        let Some(f) = e.show.fixture(id) else { continue };
        let d = e.show.def_of(f);
        for c in (0..d.channel_count()).filter(|&c| is_aim(d, c)) {
            if !start.iter().any(|s| (s.fixture, s.channel) == (id, c)) {
                let value = e.programmer_value(id, c).unwrap_or(d.channels[c].default);
                start.push(StepValue { fixture: id, channel: c, value, mode: ChannelMode::Fade });
            }
        }
    }
    let mut kept: Vec<Step> = Vec::new();
    for mut st in std::mem::take(&mut seq.steps) {
        st.values.retain(|v| !aim(v));
        st.effects.retain(|fx| fx.kind.group() != mothdmx_core::effects::FxGroup::Movement);
        let same = |a: &Step, b: &Step| {
            let key = |s: &Step| {
                let mut v: Vec<(u32, usize, u8)> = s.values.iter().map(|v| (v.fixture, v.channel, v.value)).collect();
                v.sort_unstable();
                v
            };
            key(a) == key(b) && a.effects == b.effects
        };
        match kept.last_mut() {
            Some(prev) if st.is_empty() || same(prev, &st) => prev.scene_ms += st.scene_ms,
            _ => kept.push(st),
        }
    }
    if kept.is_empty() {
        kept.push(Step::default());
    }
    for st in &mut kept {
        for v in &start {
            st.set(v.fixture, v.channel, v.value, v.mode);
        }
    }
    seq.steps = kept;
    seq.steps.len()
}

/// Every light scene `seq` uses (in its values and its effects).
fn scene_lights(seq: &Sequence) -> HashSet<u32> {
    seq.steps.iter().flat_map(|st| st.values.iter().map(|v| v.fixture).chain(st.effects.iter().flat_map(|fx| fx.fixtures.iter().copied()))).collect()
}

/// While the scene in "Save this look" moves the lights: say so (the shape buttons are for moving them live, not the
/// scene), and offer to make it stand still.
fn scene_movement(ui: &mut Ui, cx: &mut Cx) {
    if cx.s.seq.steps.iter().all(|st| st.is_empty()) || !scene_moves(cx.e, &cx.s.seq) {
        return;
    }
    let name = match cx.s.seq.name.trim() {
        "" => "The scene you're making".to_string(),
        n => format!("\"{n}\""),
    };
    egui::Frame::default().fill(themed(Color32::from_rgb(0xFF, 0xF4, 0xDC))).corner_radius(8).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        ui.label(egui::RichText::new(format!("{name} moves the lights")).font(bold(13.0)).color(ink()));
        m::hint(ui, "Its steps point the lights at different places (or it has a movement effect). The shape buttons below move the lights live; they don't change the scene.");
        let r = m::action(ui, "Stop the scene moving", true)
            .on_hover_text("Every light keeps pointing where the scene starts, in every step. Its colours and other changes stay.");
        if r.clicked() {
            let lights = scene_lights(&cx.s.seq);
            let n = hold_still(cx.e, &mut cx.s.seq);
            cx.s.seq_step = cx.s.seq_step.min(n - 1);
            // on the lights now: the movement stops and they point where the scene keeps them; other changes you made
            // (a colour you just picked) stay
            cx.s.shape_on = false;
            for fx in cx.e.fx.iter_mut().filter(|fx| fx.kind.group() == mothdmx_core::effects::FxGroup::Movement) {
                fx.fixtures.retain(|id| !lights.contains(id));
            }
            cx.e.fx.retain(|fx| !fx.fixtures.is_empty());
            let at: Vec<(u32, usize, u8)> = cx.s.seq.steps[cx.s.seq_step]
                .values
                .iter()
                .filter(|v| cx.e.show.fixture(v.fixture).is_some_and(|f| is_aim(cx.e.show.def_of(f), v.channel)))
                .map(|v| (v.fixture, v.channel, v.value))
                .collect();
            for (id, c, v) in at {
                cx.e.set_channel(id, c, v);
            }
            cx.cs.record_open = Some(true);
            let steps = if n == 1 { "1 step".to_string() } else { format!("{n} steps") };
            cx.cs.say(format!("The scene stands still now ({steps}). Press \"Save scene\" to keep it that way."), false);
        }
    });
}

/// Shapes (circle, figure eight, ...) and fanning several fixtures out.
fn move_extras(ui: &mut Ui, cx: &mut Cx) {
    let top = ui.cursor().top();
    m::sub_heading(ui, "Move in a shape");
    m::hint(ui, "Click a shape to start it, click it again to stop. It goes round where the light points: aim it first. The pad shows the path.");
    let customs = cx.e.show.patterns.clone();
    let s = &mut *cx.s;
    let mut more = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        // a pattern picked in the Moves tab gets a button too
        let picked = (!matches!(s.shape, PatternRef::Builtin(i) if i < beam::SHAPE_COUNT)).then(|| (s.shape, s.shape.name(&customs)));
        // a shape is lit while it runs: click it to start, click the running one to stop
        let mut switch = |ui: &mut Ui, name: &str, shape: PatternRef| {
            let running = s.shape_on && s.shape == shape;
            let tip = if running { "Moving in this shape: click to stop" } else { "Click to start moving in this shape" };
            if m::pill(ui, name, running).on_hover_text(tip).clicked() {
                s.shape = shape;
                s.shape_on = !running;
            }
        };
        for i in 0..beam::SHAPE_COUNT {
            switch(ui, mv::BUILTINS[i].0, PatternRef::Builtin(i));
        }
        if let Some((shape, name)) = picked {
            switch(ui, &name, shape);
        }
        let live_fx = cx.e.fx.iter().any(|fx| fx.kind.group() == mothdmx_core::effects::FxGroup::Movement && fx.fixtures.iter().any(|id| cx.e.selected.contains(id)));
        let r = m::pill_on(ui, "■ Stop moving", false, 0.0, s.shape_on || live_fx);
        if !(s.shape_on || live_fx) {
            r.on_hover_text(if scene_moves(cx.e, &s.seq) {
                "Nothing moves these lights live. The scene you're editing moves them when it plays: press \"Stop the scene moving\" at the top of this card."
            } else {
                "Nothing is moving these lights."
            });
        } else if r.on_hover_text("Stop the shape and any movement effect (side to side, up and down, circle) on these lights").clicked() {
            s.shape_on = false;
            let sel = cx.e.selected.clone();
            for fx in cx.e.fx.iter_mut().filter(|fx| fx.kind.group() == mothdmx_core::effects::FxGroup::Movement) {
                fx.fixtures.retain(|id| !sel.contains(id));
            }
            cx.e.fx.retain(|fx| !fx.fixtures.is_empty());
        }
        more = m::pill(ui, "More patterns & settings…", false)
            .on_hover_text("The Moves tab: 25 patterns, draw your own, spread over several lights, keep-out areas, save as a scene")
            .clicked();
    });
    if more {
        cx.acts.open_moves = true;
    }
    let s = &mut *cx.s;
    let sp = (255.0 - (s.shape_ms as f32 - 200.0) / 5000.0 * 255.0).clamp(0.0, 255.0) as u8;
    let out = m::fader(ui, "shape-speed", "Shape speed", sp, &format!("{:.1} s per round", s.shape_ms as f32 / 1000.0), m::ACCENT, false, false);
    if let Some(v) = out.set {
        s.shape_ms = (200.0 + (255 - v) as f32 / 255.0 * 5000.0) as u32;
    }
    let across = (windows::shape_degrees(s.shape_size) * 2.0).round();
    let out = m::fader(ui, "shape-size", "Shape size", s.shape_size, &format!("{across}° across"), m::ACCENT, false, false);
    if let Some(v) = out.set {
        s.shape_size = v;
    }
    // pointing at the shape controls previews the path on the pad
    let area = Rect::from_min_max(pos2(ui.min_rect().left(), top), pos2(ui.max_rect().right(), ui.cursor().top()));
    cx.cs.shape_preview = ui.rect_contains_pointer(area);
    // fan out: spread pan or tilt over the selected fixtures, first one way, last the other
    let can_fan = cx.caps.n >= 2;
    let ir = ui.add_enabled_ui(can_fan, |ui| {
        m::sub_heading(ui, "Fan out");
        ui.horizontal(|ui| {
            if m::pill(ui, "Pan", !cx.s.fan_tilt).clicked() {
                cx.s.fan_tilt = false;
            }
            if m::pill(ui, "Tilt", cx.s.fan_tilt).clicked() {
                cx.s.fan_tilt = true;
            }
            if m::pill(ui, "No fan", false).clicked() {
                cx.cs.fan_amount = 0;
                set_fan(cx);
            }
        });
        let a = cx.cs.fan_amount;
        let v = ((a + 100) as f32 * 255.0 / 200.0).round() as u8;
        let out = m::fader(ui, "fan", "Spread", v, &format!("{a:+}%"), m::ACCENT, false, true);
        if let Some(nv) = out.set {
            cx.cs.fan_amount = ((nv as f32 / 255.0 * 200.0).round() as i32 - 100).clamp(-100, 100);
            set_fan(cx);
        }
    });
    if !can_fan {
        ir.response.on_disabled_hover_text("Select two or more moving lights to spread them out.");
    }
}

fn set_fan(cx: &mut Cx) {
    let a = cx.cs.fan_amount;
    cx.s.fan = [-a, 0, a];
    cx.s.fan_offset = 50;
    if a == 0 {
        // back where each one points without the fan
        windows::unfan(cx.e, cx.s);
    } else {
        windows::apply_fanning(cx.e, cx.s);
    }
}

/// Pan/tilt angles the range check sends: leaning level, and level the other way round.
const LEVEL: (f32, f32) = (0.0, 90.0);
const HALF_TURN: (f32, f32) = (180.0, 90.0);

/// "How far it moves": the pan/tilt ranges the pad works with, and a check that they match the real light.
fn move_range(ui: &mut Ui, cx: &mut Cx) {
    let Some((di, d)) = first_with(cx.e, |d| d.find(R::Pan).is_some() || d.find(R::Tilt).is_some()) else { return };
    let r = Range::of(&d);
    ui.horizontal(|ui| {
        m::sub_heading(ui, &format!("How far it moves{}", note_only(cx, di)));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            let open = cx.cs.range_open;
            if m::pill(ui, if open { "Done" } else { "Check…" }, open).on_hover_text("Check that the dot and the real light agree").clicked() {
                cx.cs.range_open = !open;
                cx.cs.range_check = None;
                cx.cs.range_saved = None;
            }
        });
    });
    let usual = if d.pan_range.is_none() && d.tilt_range.is_none() { " (the usual values; press Check if the light and the dot don't agree)" } else { "" };
    m::hint(ui, &format!("Turns {}° and tilts {}°{usual}.", r.pan, r.tilt));
    if !cx.cs.range_open {
        return;
    }
    let check = cx.cs.range_check;
    m::hint(ui, "1.  Press \"Lean level\". The light should point flat at a wall, not up or down.");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (name, a) in [("Lean level", LEVEL), ("Half turn", HALF_TURN)] {
            if m::pill(ui, name, check == Some(a)).clicked() {
                cx.cs.range_check = Some(a);
                aim_angles(cx.e, di, a);
            }
        }
    });
    m::hint(ui, "2.  Not level? Pick the tilt number that makes it level: bigger if it went past level, smaller if it didn't get there.");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        row_label(ui, "Tilt");
        for t in [180u16, 190, 200, 210, 240, 270] {
            if m::pill(ui, &format!("{t}°"), r.tilt == t as f32).clicked() {
                set_range(cx, di, None, Some(t));
            }
        }
    });
    m::hint(ui, "3.  Press \"Half turn\". It should face exactly the other way. If not, pick another pan number: bigger if it turned too far, smaller if not far enough.");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        row_label(ui, "Pan");
        for p in [360u16, 450, 540, 630] {
            if m::pill(ui, &format!("{p}°"), r.pan == p as f32).clicked() {
                set_range(cx, di, Some(p), None);
            }
        }
    });
    if let Some((text, warn)) = &cx.cs.range_saved {
        ui.label(egui::RichText::new(text).font(m::font(12.0)).color(if *warn { themed(RED) } else { themed(TEAL) }));
    }
}

/// A label lined up with the pills after it.
fn row_label(ui: &mut Ui, text: &str) {
    ui.add_sized(vec2(28.0, 28.0), egui::Label::new(egui::RichText::new(text).font(m::font(12.0)).color(muted())));
}

/// Change the pan/tilt range of library entry `di` (and the copies of the same fixture file in this location),
/// send the check again with it, and have the app save the fixture.
fn set_range(cx: &mut Cx, di: usize, pan: Option<u16>, tilt: Option<u16>) {
    let lib = &mut cx.e.show.library;
    let src = lib.get(di).and_then(|d| d.source.clone());
    for (i, d) in lib.iter_mut().enumerate() {
        if i == di || (src.is_some() && d.source == src) {
            d.pan_range = pan.or(d.pan_range);
            d.tilt_range = tilt.or(d.tilt_range);
        }
    }
    if let Some(a) = cx.cs.range_check {
        aim_angles(cx.e, di, a);
    }
    cx.acts.save_def = Some(di);
}

fn gobos(ui: &mut Ui, cx: &mut Cx) {
    if !wheel_tiles(ui, cx, true) {
        role_fader(ui, cx, R::Gobo1, "Gobo", m::ACCENT);
    }
    m::sub_heading(ui, "Rotation");
    role_fader(ui, cx, R::GoboRot1, "Gobo rotation", m::ACCENT);
    if cx.caps.has(R::Gobo2) > 0 || cx.caps.has(R::GoboRot2) > 0 {
        role_fader(ui, cx, R::GoboRot2, "Gobo 2 rotation", m::ACCENT);
    }
}

fn effects(ui: &mut Ui, cx: &mut Cx) {
    // built-in programs: one button per range of the program channel's chart
    if let Some((di, d)) = first_with(cx.e, |d| d.find(R::Program).is_some()) {
        let pc = d.find(R::Program).unwrap_or(0);
        let ch = &d.channels[pc];
        let ids = ids_of(cx.e, di);
        let cur = ids.first().and_then(|id| current(cx.e, *id, pc)).unwrap_or(0);
        if !ch.ranges.is_empty() {
            m::sub_heading(ui, &format!("{}{}", if ch.name.trim().is_empty() { "Programs" } else { ch.name.trim() }, note_only(cx, di)));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for r in &ch.ranges {
                    let label = if r.label.trim().is_empty() { format!("{}–{}", r.from, r.to) } else { r.label.trim().to_string() };
                    if m::pill(ui, &label, r.contains(cur)).on_hover_text(format!("DMX {}–{}", r.from, r.to)).clicked() {
                        for id in &ids {
                            cx.e.set_channel(*id, pc, r.value());
                        }
                    }
                }
            });
        }
        role_fader(ui, cx, R::Program, "Program", m::ACCENT);
    }
    if cx.caps.has(R::ProgramSpeed) > 0 {
        role_fader(ui, cx, R::ProgramSpeed, "Program speed", m::ACCENT);
    }
    if let Some((di, d)) = first_with(cx.e, |d| !d.macros.is_empty()) {
        m::sub_heading(ui, &format!("Macros{}", note_only(cx, di)));
        let ids = ids_of(cx.e, di);
        let ctx = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let few = 12;
            let shown = if cx.cs.all_macros { d.macros.len() } else { few.min(d.macros.len()) };
            for mac in &d.macros[..shown] {
                // library macros are often named after a picture in the Gobos folder ("Effects\\strobe")
                let pic = cx.assets.get(&ctx, "Gobos", &format!("{}.bmp", mac.label));
                let name = mothdmx_core::fixture::WheelSlot::new(0, &mac.label).name();
                let r = match &pic {
                    Some(t) => wheels::tile(ui, vec2(72.0, 46.0), false, bg(), |p, r| assets::paint_fit(p, r.shrink(3.0), t)).on_hover_text(&name),
                    None => m::pill(ui, &name, false),
                };
                if r.clicked() {
                    let vals: Vec<(usize, u8)> = mac.values.iter().enumerate().filter_map(|(c, v)| v.map(|v| (c, v))).collect();
                    for id in &ids {
                        cx.e.set_channels(*id, &vals);
                    }
                }
            }
            if d.macros.len() > few {
                let label = if cx.cs.all_macros { "Show fewer".to_string() } else { format!("Show all {}", d.macros.len()) };
                if m::pill(ui, &label, false).clicked() {
                    cx.cs.all_macros = !cx.cs.all_macros;
                }
            }
        });
    }
    if cx.caps.has(R::Fog) > 0 || cx.caps.has(R::Fan) > 0 {
        m::sub_heading(ui, "Fog machine");
        role_fader(ui, cx, R::Fog, "Fog", Color32::from_rgb(0x9A, 0xA8, 0xB8));
        role_fader(ui, cx, R::Fan, "Fan", Color32::from_rgb(0x9A, 0xA8, 0xB8));
    }
}

fn framing(ui: &mut Ui, cx: &mut Cx) {
    let Some((di, d)) = first_with(cx.e, |d| !framing_channels(d).0.is_empty()) else { return };
    let (blades, rot) = framing_channels(&d);
    let ids = ids_of(cx.e, di);
    if cx.caps.types.len() > 1 {
        m::hint(ui, &format!("For the {}{}", d.display_name(), " fixtures only."));
    }
    for c in blades.into_iter().chain(rot) {
        let v = ids.first().and_then(|id| current(cx.e, *id, c)).unwrap_or(0);
        let over = ids.iter().any(|id| cx.e.programmer_value(*id, c).is_some());
        let out = m::fader(ui, ("frame", c), &d.channels[c].name, v, &format!("{}%", pct(v)), m::ACCENT, over, false);
        for id in &ids {
            if let Some(nv) = out.set {
                cx.e.set_channel(*id, c, nv);
            }
            if out.release {
                if let Some(s) = cx.e.fixture_slot(*id, c) {
                    cx.e.programmer.remove(&s);
                }
            }
        }
    }
}

/// Every channel of one fixture type, as raw DMX values with the chart's range names.
fn channels(ui: &mut Ui, cx: &mut Cx) {
    if cx.caps.types.len() > 1 {
        let chosen = cx.cs.channels_def.filter(|d| cx.caps.types.iter().any(|t| t.0 == *d)).unwrap_or(cx.caps.types[0].0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (d, name, n) in &cx.caps.types {
                if m::pill(ui, &format!("{n} × {name}"), *d == chosen).clicked() {
                    cx.cs.channels_def = Some(*d);
                }
            }
        });
        cx.cs.channels_def = Some(chosen);
    }
    let di = cx.cs.channels_def.filter(|d| cx.caps.types.iter().any(|t| t.0 == *d)).unwrap_or(cx.caps.types[0].0);
    let ids = ids_of(cx.e, di);
    let d = cx.e.show.library[di].clone();
    m::hint(ui, "Raw DMX values for each channel. The orange dot means you changed it: click the dot to let it go.");
    let cols = if ui.available_width() >= 640.0 { 2 } else { 1 };
    let per = d.channels.len().div_ceil(cols);
    ui.columns(cols, |uis| {
        for (k, cu) in uis.iter_mut().enumerate() {
            cu.spacing_mut().item_spacing = vec2(8.0, 6.0);
            for c in (k * per)..((k + 1) * per).min(d.channels.len()) {
                let ch = &d.channels[c];
                let v = ids.first().and_then(|id| current(cx.e, *id, c)).unwrap_or(0);
                let over = ids.iter().any(|id| cx.e.programmer_value(*id, c).is_some());
                let text = match ch.range_of(v).map(|r| r.label.trim()).filter(|l| !l.is_empty()) {
                    Some(l) => format!("{l} · {v}"),
                    None => v.to_string(),
                };
                let name = if ch.name.trim().is_empty() { ch.role.label().to_string() } else { ch.name.clone() };
                let out = m::fader(cu, ("chan", c), &format!("{}  {}", c + 1, name), v, &text, m::ACCENT, over, false);
                for id in &ids {
                    if let Some(nv) = out.set {
                        cx.e.set_channel(*id, c, nv);
                    }
                    if out.release {
                        if let Some(s) = cx.e.fixture_slot(*id, c) {
                            cx.e.programmer.remove(&s);
                        }
                    }
                }
            }
        }
    });
}

// ----------------------------------------------------------------- Save this look

/// Record what is set now as a step of a scene (sequence), try it and put it in the cue: the same scene the
/// Create sequence window edits.
fn record(ui: &mut Ui, cx: &mut Cx) {
    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
    let open = cx.cs.record_open.unwrap_or(ui.ctx().screen_rect().height() >= 760.0);
    let s = &mut *cx.s;
    if s.seq.steps.is_empty() {
        s.seq.steps.push(Step::default());
    }
    s.seq_step = s.seq_step.min(s.seq.steps.len() - 1);
    let empty = s.seq.steps.len() == 1 && s.seq.steps[0].is_empty();
    // what the user changed on the lights since the step was shown, not in it yet
    let changed = windows::step_with_changes(cx.e, s).is_some();
    let note = if empty && !changed {
        "nothing recorded yet".to_string()
    } else {
        let unsaved = if windows::unsaved(cx.e, s) { "  ·  not saved" } else { "" };
        format!("{}  ·  step {} of {}{unsaved}", if s.seq.name.is_empty() { "new scene" } else { s.seq.name.as_str() }, s.seq_step + 1, s.seq.steps.len())
    };
    if m::card_header(ui, Icon::CreateSeq, "Save this look", &note, true, Some(!open)).clicked() {
        cx.cs.record_open = Some(!open);
    }
    if !open {
        return;
    }
    let e = &mut *cx.e;
    let mut message: Option<(String, bool)> = None;
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(&mut s.seq.name).hint_text("Scene name").desired_width(170.0));
        if arrow_pill(ui, Dir::Left, !empty).on_hover_text("Previous step (shows its values)").clicked() && s.seq_step > 0 {
            message = go_to_step(e, s, s.seq_step - 1);
        }
        if arrow_pill(ui, Dir::Right, !empty).on_hover_text("Next step (shows its values)").clicked() && s.seq_step + 1 < s.seq.steps.len() {
            message = go_to_step(e, s, s.seq_step + 1);
        }
        if m::pill(ui, "New scene", false).on_hover_text("Start a new, empty scene. What you have set now stays as it is.").clicked() {
            s.seq_open = Some(None);
        }
        if m::pill(ui, "Open…", false).on_hover_text("Edit a scene you saved before").clicked() {
            s.seq_dialog = Some(false);
        }
    });
    ui.horizontal_wrapped(|ui| {
        let st = &mut s.seq.steps[s.seq_step];
        let mut fade = st.fade_ms as f32 / 1000.0;
        let mut hold = st.scene_ms as f32 / 1000.0;
        ui.label(egui::RichText::new("Fade").color(muted()));
        if ui
            .add(egui::DragValue::new(&mut fade).speed(0.05).range(0.0..=600.0).suffix(" s").fixed_decimals(1))
            .on_hover_text("How long this step takes to fade in")
            .changed()
        {
            st.fade_ms = (fade * 1000.0).round() as u32;
        }
        ui.label(egui::RichText::new("Hold").color(muted()));
        if ui
            .add(egui::DragValue::new(&mut hold).speed(0.05).range(0.01..=3600.0).suffix(" s").fixed_decimals(1))
            .on_hover_text("How long this step stays before the next one")
            .changed()
        {
            st.scene_ms = ((hold * 1000.0).round() as u32).max(10);
        }
        let mut all = !s.seq_transparent;
        if ui
            .checkbox(&mut all, "Record every channel of the selected fixtures")
            .on_hover_text("Off: only what you changed goes into the step, so other scenes can still control the rest")
            .changed()
        {
            s.seq_transparent = !all;
        }
    });
    // how often the scene plays, and what comes after it
    let others: Vec<(usize, String)> = e
        .show
        .sequences
        .iter()
        .enumerate()
        .filter(|(q, x)| Some(*q) != s.seq_index && !is_button_scene(&x.name))
        .map(|(q, x)| (q, x.name.clone()))
        .collect();
    super::repeat::rows(ui, "rec-repeat", &mut s.seq.repeat, &mut s.seq.then, &others, "scene");
    let nothing = e.programmer.is_empty() && e.fx.is_empty() && (s.seq_transparent || e.selected.is_empty());
    let running = e.playbacks.get(19).map(|p| p.running).unwrap_or(false);
    if s.seq_trying && !running {
        // "Try it" ended (or was stopped from the cue): the step goes back on the lights
        windows::end_try(e, s);
    }
    ui.horizontal_wrapped(|ui| {
        let change_first = "Change something first (colour, brightness, position...), then record it.";
        let r = m::action_on(ui, "+  Add as new step", true, !nothing);
        if nothing {
            r.on_hover_text(change_first);
        } else if r.clicked() {
            windows::end_try(e, s);
            windows::capture_step(e, s, true);
            message = Some((format!("Recorded step {} of {}.", s.seq_step + 1, s.seq.steps.len()), false));
        }
        // always shown (greyed while there is no step), so the buttons never move
        let r = m::action_on(ui, "Update this step", false, !empty && !nothing);
        if r.on_hover_text(if nothing { change_first } else { "Replace this step with what is set now" }).clicked() {
            windows::end_try(e, s);
            windows::capture_step(e, s, false);
            message = Some((format!("Step {} updated.", s.seq_step + 1), false));
        }
        let r = m::action_on(ui, if running { "■  Stop" } else { "▶  Try it" }, false, !empty);
        let tip = if running { "Stop playing it: the step you are editing comes back on the lights" } else { "Save the scene and play it (in cue slot 20)" };
        if r.on_hover_text(tip).clicked() {
            if running {
                e.stop_slot(19);
                windows::end_try(e, s);
            } else {
                name_scene(e, s);
                let n = windows::start_try(e, s);
                message = Some((
                    if n > 0 {
                        "Playing. Your changes on these channels were let go so you can see the scene.".to_string()
                    } else {
                        "Playing.".to_string()
                    },
                    false,
                ));
            }
        }
        let r = m::action_on(ui, "Save scene", false, !empty || changed);
        let tip = if changed {
            format!("Save the scene, with what you changed on the lights in step {}", s.seq_step + 1)
        } else {
            "Save the scene".to_string()
        };
        if r.on_hover_text(tip).clicked() {
            let kept = windows::keep_changes(e, s);
            name_scene(e, s);
            windows::upsert_seq(e, s);
            let steps = if s.seq.steps.len() == 1 { "1 step".to_string() } else { format!("{} steps", s.seq.steps.len()) };
            let what = if kept { format!(", with your changes in step {}", s.seq_step + 1) } else { String::new() };
            message = Some((format!("Saved \"{}\" ({steps}){what}.", s.seq.name), false));
        }
        let r = m::action_on(ui, "Put in cue", false, !empty);
        if r.on_hover_text("Save it and put it in the first free slot of the cue").clicked() {
            windows::keep_changes(e, s);
            name_scene(e, s);
            let idx = windows::upsert_seq(e, s);
            let slots = &mut e.show.cue.slots;
            message = Some(match slots.iter().take(19).position(|sl| sl.sequence == Some(idx)) {
                Some(k) => (format!("\"{}\" is already in cue slot {}.", s.seq.name, k + 1), false),
                None => match slots.iter().take(19).position(|sl| sl.sequence.is_none()) {
                    Some(k) => {
                        slots[k].sequence = Some(idx);
                        cx.acts.open_cue = true;
                        (format!("\"{}\" is in cue slot {}: press its ▶ in the Cue window to play it.", s.seq.name, k + 1), false)
                    }
                    None => ("The cue is full (19 slots). Clear a slot in the Cue window first.".to_string(), true),
                },
            });
        }
    });
    if let Some((m, warn)) = message {
        cx.cs.say(m, warn);
    }
    // always one line here, so the buttons above don't jump when a message appears
    let (text, col) = if !cx.cs.message.is_empty() {
        (cx.cs.message.as_str(), if cx.cs.message_warn { themed(RED) } else { themed(TEAL) })
    } else if empty {
        ("Set up a look above, then press \"Add as new step\". Add more steps for a chase.", muted())
    } else {
        ("Add more steps, try it, then save it or put it in the cue.", muted())
    };
    let g = m::clipped(ui, text, m::font(12.0), col, ui.available_width());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, col);
    if let Some((m, warn)) = steps_strip(ui, e, s, cx.cs, cx.assets, empty, nothing) {
        cx.cs.say(m, warn);
        ui.ctx().request_repaint();
    }
}

/// Go to step `i` of the scene being edited and show it on the lights. What the user changed in the step they leave is
/// kept in it (and said so).
fn go_to_step(e: &mut Engine, s: &mut WindowStates, i: usize) -> Option<(String, bool)> {
    windows::end_try(e, s);
    let from = s.seq_step;
    let kept = windows::keep_changes(e, s);
    s.seq_step = i.min(s.seq.steps.len() - 1);
    windows::load_step(e, s);
    kept.then(|| (format!("Your changes are kept in step {}. Press \"Save scene\" to save the scene.", from + 1), false))
}

/// Unnamed scenes get "Scene N".
fn name_scene(e: &Engine, s: &mut WindowStates) {
    if s.seq.name.trim().is_empty() {
        s.seq.name = e.show.free_scene_name("Scene");
    }
}

// ----------------------------------------------------------------- the scene's steps

const STAGE: Color32 = Color32::from_rgb(0x1A, 0x23, 0x36);
const STEP_H: f32 = 80.0;
const STEP_GAP: f32 = 16.0;
const ADD_W: f32 = 60.0;
/// Lights drawn in a step's preview; more show as "+N".
const MAX_LIGHTS: usize = 12;

/// One light in a step's picture: its colour, and the gobo slot it projects (None = open, or no gobo wheel).
#[derive(Clone, Debug, PartialEq)]
struct StepLight {
    colour: Color32,
    gobo: Option<WheelSlot>,
}

/// How a gobo is drawn in a step's picture: one made with the gobo maker, or a library picture.
pub(super) enum GoboLook {
    Drawn(GoboPic),
    Picture(egui::TextureHandle),
}

/// What a step looks like: each light's colour and gobo (the first `MAX_LIGHTS`), and how many lights it sets.
pub(super) type Look = (Vec<(Color32, Option<GoboLook>)>, usize);

/// The look of `st`, ready to paint (gobo pictures loaded).
pub(super) fn look_of(e: &Engine, st: &Step, pics: &mut assets::Assets, ctx: &egui::Context) -> Look {
    let (ls, total) = step_lights(e, st);
    let looks = ls
        .into_iter()
        .map(|l| {
            // a picture first (the library's or made with AI), else the drawn shape
            let look = l.gobo.and_then(|g| pics.get(ctx, "Gobos", &g.image).map(GoboLook::Picture).or(g.gobo.map(GoboLook::Drawn)));
            (l.colour, look)
        })
        .collect();
    (looks, total)
}

/// One colour for a step: its lights' colours mixed (grey when it sets no light).
pub(super) fn step_colour(e: &Engine, st: &Step) -> Color32 {
    let (ls, _) = step_lights(e, st);
    let lit: Vec<Color32> = ls.iter().map(|l| l.colour).filter(|c| c.r().max(c.g()).max(c.b()) > 18).collect();
    if lit.is_empty() {
        return Color32::from_rgb(0x6A, 0x78, 0x8A);
    }
    let n = lit.len() as u32;
    let sum = lit.iter().fold((0u32, 0u32, 0u32), |a, c| (a.0 + c.r() as u32, a.1 + c.g() as u32, a.2 + c.b() as u32));
    Color32::from_rgb((sum.0 / n) as u8, (sum.1 / n) as u8, (sum.2 / n) as u8)
}

/// Scenes made for override buttons ("Button 5: Red") are not shown with the other scenes.
pub(super) fn is_button_scene(name: &str) -> bool {
    name.strip_prefix("Button ").and_then(|r| r.split_once(':')).is_some_and(|(n, _)| n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty())
}

/// A gobo slot that lets the whole beam through ("Open", or nothing to show).
pub(super) fn is_open(slot: &WheelSlot) -> bool {
    match slot.gobo {
        Some(g) => g.shape == GoboShape::Open,
        None => slot.image.trim().is_empty() || slot.name().to_lowercase().contains("open"),
    }
}

/// What a step looks like: the light colour and gobo of each fixture it sets (the first `MAX_LIGHTS`) and how many
/// it sets. Channels the step doesn't record are at the fixture's default (the dimmer counts as full, a light whose
/// colour the step doesn't set is white), never what the lights show now: the picture is what the step itself does.
fn step_lights(e: &Engine, st: &Step) -> (Vec<StepLight>, usize) {
    let vals: HashMap<(u32, usize), u8> =
        st.values.iter().filter(|v| v.mode != ChannelMode::Off).map(|v| ((v.fixture, v.channel), v.value)).collect();
    // the lights it sets, and the lights its effects run on
    let mut ids: Vec<u32> = vals.keys().map(|k| k.0).chain(st.effects.iter().flat_map(|fx| fx.fixtures.iter().copied())).collect();
    ids.sort_unstable();
    ids.dedup();
    let lights = ids
        .iter()
        .take(MAX_LIGHTS)
        .filter_map(|&id| {
            let def = e.show.def_of(e.show.fixture(id)?);
            let dim = def.find(R::Intensity);
            // a colour effect shows where each light starts in it (a rainbow chase: the colours of the rainbow)
            let rainbow = st.effects.iter().filter(|fx| fx.kind.group() == mothdmx_core::effects::FxGroup::Colour).find_map(|fx| {
                let i = fx.fixtures.iter().position(|&f| f == id)?;
                Some(mothdmx_core::effects::rainbow(fx.phase(i, 0.0)))
            });
            let default = |c: usize| def.channels.get(c).map(|ch| ch.default).unwrap_or(0);
            // a step that doesn't set the light's colour (only where it points, or only its brightness) shows it white
            let colour_role = |r: R| r.is_color_mix() || matches!(r, R::Cyan | R::Magenta | R::Yellow);
            let colour_set = def.channels.iter().enumerate().any(|(c, ch)| {
                vals.contains_key(&(id, c))
                    && (colour_role(ch.role) || def.color_wheels.iter().any(|w| w.channel == c) || def.mode_channel.is_some_and(|m| m.channel == c))
            });
            let unset = |c: usize| match def.channels.get(c).map(|ch| ch.role) {
                _ if Some(c) == dim => 255,
                Some(R::Red | R::Green | R::Blue) if !colour_set => 255,
                Some(r) if !colour_set && colour_role(r) => 0,
                _ => default(c),
            };
            let (r, g, b) = match rainbow {
                Some(c) => c,
                None => e.fixture_color_with(id, |c| Some(vals.get(&(id, c)).copied().unwrap_or_else(|| unset(c)))),
            };
            let gobo = def.gobo_wheels.first().and_then(|w| {
                let v = vals.get(&(id, w.channel)).copied().unwrap_or(default(w.channel));
                def.wheel_slot(w, v).filter(|s| !is_open(s)).cloned()
            });
            Some(StepLight { colour: Color32::from_rgb(r, g, b), gobo })
        })
        .collect();
    (lights, ids.len())
}

fn secs(ms: u32) -> String {
    let s = ms as f32 / 1000.0;
    if s < 100.0 {
        format!("{s:.1} s")
    } else {
        format!("{s:.0} s")
    }
}

/// Move step `from` into gap `to` (0 = before the first step, len = after the last). The step being edited stays
/// the one being edited.
fn move_step(s: &mut WindowStates, from: usize, to: usize) {
    let len = s.seq.steps.len();
    if from >= len || to > len || to == from || to == from + 1 {
        return;
    }
    let st = s.seq.steps.remove(from);
    let dest = if to > from { to - 1 } else { to };
    s.seq.steps.insert(dest, st);
    let cur = s.seq_step;
    s.seq_step = if cur == from {
        dest
    } else if from < cur && dest >= cur {
        cur - 1
    } else if from > cur && dest <= cur {
        cur + 1
    } else {
        cur
    };
}

/// Delete step `i` (the last one is emptied instead). Returns true when the step being edited is a different one now.
fn delete_step(s: &mut WindowStates, i: usize) -> bool {
    if s.seq.steps.len() <= 1 {
        let st = &mut s.seq.steps[0];
        st.values.clear();
        st.effects.clear();
        return false;
    }
    s.seq.steps.remove(i);
    let was = s.seq_step;
    if i < was {
        s.seq_step -= 1;
    }
    s.seq_step = s.seq_step.min(s.seq.steps.len() - 1);
    i == was
}

/// A rounded rectangle as a closed path (for dashed outlines).
pub(super) fn rounded_path(r: Rect, rad: f32) -> Vec<egui::Pos2> {
    let mut pts = Vec::new();
    let corners = [
        (pos2(r.right() - rad, r.top() + rad), -90.0_f32),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), 90.0),
        (pos2(r.left() + rad, r.top() + rad), 180.0),
    ];
    for (c, start) in corners {
        for k in 0..=6 {
            let a = (start + 15.0 * k as f32).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * rad);
        }
    }
    pts.push(pts[0]);
    pts
}

/// What a step looks like, in `stage`: a dark stage with a glowing light (and its gobo) per fixture.
pub(super) fn paint_lights(p: &egui::Painter, stage: Rect, lights: &Look) {
    p.rect_filled(stage, 7.0, STAGE);
    let (cols, total) = lights;
    if cols.is_empty() {
        p.text(stage.center(), Align2::CENTER_CENTER, "empty", m::font(11.0), Color32::from_rgb(0x8A, 0x96, 0xA8));
    } else {
        let more = *total > cols.len();
        let inner = stage.shrink2(vec2(8.0, 3.0));
        let rows = if cols.len() <= 6 { 1 } else { 2 };
        let per_row = cols.len().div_ceil(rows);
        let cell_h = inner.height() / rows as f32;
        // bigger when a gobo has to show
        let any_gobo = cols.iter().any(|c| c.1.is_some());
        let rad = ((inner.width() / per_row as f32).min(cell_h) * 0.5 - 2.5).clamp(2.5, if any_gobo { 12.0 } else { 5.5 });
        let spacing = (inner.width() / per_row as f32).min(rad * if any_gobo { 2.6 } else { 3.6 } + 2.0);
        for (k, (c, gobo)) in cols.iter().enumerate() {
            let (row, col) = (k / per_row, k % per_row);
            let in_row = (cols.len() - row * per_row).min(per_row);
            let x = inner.center().x + (col as f32 - (in_row as f32 - 1.0) / 2.0) * spacing;
            let y = inner.top() + (row as f32 + 0.5) * cell_h;
            let ctr = pos2(x, y);
            if c.r().max(c.g()).max(c.b()) < 18 {
                // a light that is off
                p.circle_stroke(ctr, rad, Stroke::new(1.2_f32, Color32::from_rgb(0x4A, 0x56, 0x6E)));
            } else {
                // a soft glow around the light
                let glow: &[(f32, u8)] = if gobo.is_some() { &[(1.35, 14), (1.15, 30)] } else { &[(2.3, 10), (1.9, 16), (1.55, 26), (1.25, 44)] };
                for &(k, a) in glow {
                    p.circle_filled(ctr, rad * k, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a));
                }
                let disc = Rect::from_center_size(ctr, vec2(rad * 2.0, rad * 2.0));
                match gobo {
                    // the gobo's pattern, in the light's colour
                    Some(GoboLook::Drawn(g)) => wheels::paint_gobo_in(p, disc, g, *c),
                    Some(GoboLook::Picture(t)) => {
                        p.circle_filled(ctr, rad, Color32::BLACK);
                        // the square picture inside the round light
                        let inside = Rect::from_center_size(ctr, vec2(rad * 1.414, rad * 1.414));
                        p.image(t.id(), inside, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), *c);
                    }
                    None => {
                        p.circle_filled(ctr, rad, *c);
                        p.circle_filled(ctr - vec2(rad * 0.3, rad * 0.3), rad * 0.35, Color32::from_white_alpha(90));
                    }
                }
            }
        }
        if more {
            p.text(stage.right_bottom() - vec2(4.0, 1.0), Align2::RIGHT_BOTTOM, format!("+{}", total - cols.len()), m::font(9.5), Color32::from_white_alpha(170));
        }
    }
}

/// One step: a dark "stage" with a glowing dot per light, its number and time, and the timing drawn as a ramp
/// (fade) and a flat line (the rest of the step). `play` = how far a playing step is (0..1).
/// Orange: the lights were changed since the step being edited was shown.
const CHANGED: Color32 = Color32::from_rgb(0xE6, 0x8A, 0x00);

/// A step tile. `changed`: the lights don't look like this step any more (an orange edge and "changed" for its time).
#[allow(clippy::too_many_arguments)]
fn paint_step(p: &egui::Painter, r: Rect, i: usize, st: &Step, lights: &Look, selected: bool, hovered: bool, play: Option<f32>, changed: bool) {
    if selected {
        p.add(egui::Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(28) }.as_shape(r, 10.0));
    }
    let (fill, stroke) = if changed {
        (accent_soft(), Stroke::new(2.0_f32, CHANGED))
    } else if selected {
        (accent_soft(), Stroke::new(2.0_f32, m::ACCENT))
    } else if hovered {
        (bg(), Stroke::new(1.0_f32, m::ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    // the look
    let stage = Rect::from_min_max(r.min + vec2(6.0, 6.0), pos2(r.right() - 6.0, r.top() + 38.0));
    paint_lights(p, stage, lights);
    // its effects, as a label on the picture: "Flash", "Flash +1"
    if let Some(fx) = st.effects.first() {
        let more = if st.effects.len() > 1 { format!(" +{}", st.effects.len() - 1) } else { String::new() };
        let g = p.layout_no_wrap(format!("{}{more}", fx.kind.name()), bold(9.5), Color32::WHITE);
        let tag = Rect::from_min_size(stage.left_bottom() + vec2(3.0, -g.size().y - 5.0), g.size() + vec2(8.0, 2.0)).intersect(stage);
        p.rect_filled(tag, 4.0, Color32::from_rgba_unmultiplied(0xC2, 0x1E, 0x8C, 230));
        p.with_clip_rect(tag).galley(tag.min + vec2(4.0, 1.0), g, Color32::WHITE);
    }
    // number and time
    let y = r.top() + 53.0;
    let badge = pos2(r.left() + 15.0, y);
    let (bfill, bcol) = if selected { (m::ACCENT, Color32::WHITE) } else { (track(), ink()) };
    p.circle_filled(badge, 9.0, bfill);
    p.text(badge, Align2::CENTER_CENTER, format!("{}", i + 1), bold(11.0), bcol);
    let playing = play.is_some();
    if changed {
        p.text(pos2(r.right() - 8.0, y), Align2::RIGHT_CENTER, "changed", bold(11.0), CHANGED);
    } else {
        let time = if playing { format!("▶ {}", secs(st.scene_ms)) } else { secs(st.scene_ms) };
        p.text(pos2(r.right() - 8.0, y), Align2::RIGHT_CENTER, time, m::font(11.5), if selected || playing { ink() } else { muted() });
    }
    // timing: fade in, then stay
    let (x0, x1) = (r.left() + 10.0, r.right() - 10.0);
    let (base, top) = (r.bottom() - 6.0, r.bottom() - 14.0);
    let f = (st.fade_ms as f32 / st.scene_ms.max(1) as f32).min(1.0);
    let xf = x0 + f * (x1 - x0);
    let shape = vec![pos2(x0, base), pos2(xf, top), pos2(x1, top), pos2(x1, base)];
    let (area, line) = if selected {
        (Color32::from_rgba_unmultiplied(0x24, 0xA0, 0xCD, 60), accent_dark())
    } else {
        (track(), themed(Color32::from_rgb(0xB4, 0xBE, 0xCA)))
    };
    p.add(egui::Shape::convex_polygon(shape.clone(), area, Stroke::NONE));
    if let Some(t) = play {
        let xp = x0 + t.clamp(0.0, 1.0) * (x1 - x0);
        let clip = Rect::from_min_max(pos2(x0, top - 1.0), pos2(xp, base + 1.0));
        p.with_clip_rect(clip.intersect(p.clip_rect())).add(egui::Shape::convex_polygon(shape, m::ACCENT, Stroke::NONE));
    }
    p.line(vec![pos2(x0, base), pos2(xf, top), pos2(x1, top)], Stroke::new(1.5_f32, line));
    if let Some(t) = play {
        let xp = x0 + t.clamp(0.0, 1.0) * (x1 - x0);
        let yp = if xp < xf { base + (top - base) * (xp - x0) / (xf - x0).max(0.1) } else { top };
        p.circle(pos2(xp, yp), 3.5, Color32::WHITE, Stroke::new(1.5_f32, accent_dark()));
    }
}

enum StepAct {
    Go(usize),
    Delete(usize),
    Duplicate(usize),
    Move(usize, usize),
    Add,
}

/// The scene's steps as a strip of pictures under "Save this look": what each step looks like, how long it lasts,
/// the step being edited and, while the scene plays, a playhead. Click a step to edit it, drag it to change the order,
/// right-click for more. The "+" at the end adds what is set now as the last step. Returns a message to show.
fn steps_strip(
    ui: &mut Ui,
    e: &mut Engine,
    s: &mut WindowStates,
    cs: &mut ControlState,
    pics: &mut assets::Assets,
    empty: bool,
    nothing: bool,
) -> Option<(String, bool)> {
    let n = if empty { 0 } else { s.seq.steps.len() };
    let avail = ui.available_width();
    let tile_w = if n == 0 { 0.0 } else { ((avail - ADD_W - STEP_GAP * n as f32) / n as f32).clamp(76.0, 116.0) };
    let total = n as f32 * (tile_w + STEP_GAP) + ADD_W;
    // the scene playing in the test slot (Try it), when it is this one
    let scene = e.slot_scene(19);
    let playing = e
        .playbacks
        .get(19)
        .filter(|p| p.running && scene.is_some() && scene == s.seq_index)
        .map(|p| (p.step, e.step_progress(19)));
    if playing.is_some() {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
    let ctx = ui.ctx().clone();
    let lights: Vec<Look> = s.seq.steps.iter().take(n).map(|st| look_of(e, st, pics, &ctx)).collect();
    // the lights were changed since the step being edited was shown: it gets a "changed" tag
    let changed = windows::step_with_changes(e, s).is_some();
    let mut act = None;
    ui.add_space(2.0);
    // the mouse wheel scrolls the strip sideways
    ui.style_mut().always_scroll_the_only_direction = true;
    let out = egui::ScrollArea::horizontal().id_salt("ctl-steps").auto_shrink([false, true]).show(ui, |ui| {
        let (area, _) = ui.allocate_exact_size(vec2(total.max(ui.available_width()), STEP_H + 8.0), Sense::hover());
        let tile = |i: usize| Rect::from_min_size(pos2(area.left() + i as f32 * (tile_w + STEP_GAP), area.top()), vec2(tile_w, STEP_H));
        let pointer = ui.ctx().pointer_latest_pos();
        let any_drag = ui.ctx().dragged_id().is_some();
        // the place under the pointer, for a step being dragged
        let place = |pt: egui::Pos2| (((pt.x - area.left()) / (tile_w + STEP_GAP)).floor().max(0.0) as usize).min(n.max(1) - 1);
        let mut dragging = None;
        for i in 0..n {
            let resp = ui.interact(tile(i), ui.id().with(("step", i)), Sense::click_and_drag());
            if resp.dragged() {
                dragging = Some(i);
            }
            if resp.drag_stopped() {
                if let Some(d) = pointer.map(place) {
                    act = Some(StepAct::Move(i, if d > i { d + 1 } else { d }));
                }
            }
            if resp.clicked() {
                act = Some(StepAct::Go(i));
            }
            resp.context_menu(|ui| {
                if ui.button("Show this step").clicked() {
                    act = Some(StepAct::Go(i));
                    ui.close_menu();
                }
                if ui.button("Copy it (adds the copy after it)").clicked() {
                    act = Some(StepAct::Duplicate(i));
                    ui.close_menu();
                }
                if ui.add_enabled(i > 0, egui::Button::new("Move earlier")).clicked() {
                    act = Some(StepAct::Move(i, i - 1));
                    ui.close_menu();
                }
                if ui.add_enabled(i + 1 < n, egui::Button::new("Move later")).clicked() {
                    act = Some(StepAct::Move(i, i + 2));
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Delete this step").clicked() {
                    act = Some(StepAct::Delete(i));
                    ui.close_menu();
                }
            });
            if !any_drag {
                let st = &s.seq.steps[i];
                let fade = if st.fade_ms > 0 {
                    format!(", fading in over the first {}", secs(st.fade_ms))
                } else {
                    " (no fade: it changes at once)".to_string()
                };
                let edit = if changed && i == s.seq_step {
                    "\nChanged: your lights don't look like this step any more. \"Save scene\" (or going to another step) puts \
                     the change in this step; \"Add as new step\" makes it a new step instead."
                } else {
                    ""
                };
                resp.on_hover_text(format!(
                    "Step {}: lasts {}{fade}.\nClick to see it on your lights and change it. Drag to move it, right-click for more.{edit}",
                    i + 1,
                    secs(st.scene_ms)
                ))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        }
        let p = ui.painter();
        // while a step is dragged the others make room where it would go (and are numbered as they would be)
        let mut order: Vec<usize> = (0..n).collect();
        let drop_at = dragging.zip(pointer).map(|(i, pt)| (i, place(pt)));
        if let Some((i, d)) = drop_at {
            order.remove(i);
            order.insert(d, i);
        }
        for (k, &i) in order.iter().enumerate() {
            let r = tile(k);
            // arrow to the next step (or to "+")
            let c = pos2(r.right() + STEP_GAP / 2.0, r.top() + 22.0);
            icons::chevron(p, Rect::from_center_size(c, vec2(10.0, 10.0)), Dir::Right, 1.5, faint());
            if dragging == Some(i) {
                p.rect_filled(r, 10.0, accent_soft());
                p.extend(egui::Shape::dashed_line(&rounded_path(r.shrink(1.0), 9.0), Stroke::new(1.3_f32, m::ACCENT), 5.0, 3.5));
                continue;
            }
            let over = pointer.is_some_and(|pt| r.contains(pt)) && dragging.is_none();
            let play = playing.filter(|pl| pl.0 == i).map(|pl| pl.1);
            paint_step(p, r, k, &s.seq.steps[i], &lights[i], i == s.seq_step, over, play, changed && i == s.seq_step);
            // delete button on the step under the pointer
            if over && act.is_none() {
                let xr = Rect::from_center_size(pos2(r.right() - 15.0, r.top() + 15.0), vec2(16.0, 16.0));
                let xresp = ui.interact(xr, ui.id().with(("step-del", i)), Sense::click());
                let hot = xresp.hovered();
                p.circle_filled(xr.center(), 8.0, if hot { RED } else { themed(Color32::from_white_alpha(225)) });
                icons::cross(p, xr.shrink(4.5), 1.4, if hot { Color32::WHITE } else { muted() });
                if xresp.on_hover_text("Delete this step").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    act = Some(StepAct::Delete(i));
                }
            }
        }
        // "+": add what is set now at the end
        let a = Rect::from_min_size(pos2(area.left() + n as f32 * (tile_w + STEP_GAP), area.top()), vec2(ADD_W, STEP_H));
        let ar = ui.interact(a, ui.id().with("step-add"), if nothing { Sense::hover() } else { Sense::click() });
        let hot = !nothing && ar.hovered();
        if hot {
            p.rect_filled(a, 10.0, accent_soft());
        }
        let col = if nothing { faint() } else if hot { accent_dark() } else { m::ACCENT };
        p.extend(egui::Shape::dashed_line(&rounded_path(a.shrink(1.0), 9.0), Stroke::new(1.3_f32, col), 5.0, 3.5));
        p.text(a.center() - vec2(0.0, 9.0), Align2::CENTER_CENTER, "+", bold(22.0), col);
        p.text(a.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, format!("Step {}", n + 1), m::font(11.0), if nothing { faint() } else { muted() });
        let tip = if nothing {
            "Change something first (colour, brightness, position...), then add it as a step.".to_string()
        } else {
            format!("Add what is set now as step {}, at the end", n + 1)
        };
        if ar.on_hover_text(tip).on_hover_cursor(if nothing { egui::CursorIcon::Default } else { egui::CursorIcon::PointingHand }).clicked() {
            act = Some(StepAct::Add);
        }
        if n == 0 {
            let w = area.right() - a.right() - 16.0;
            if w > 60.0 {
                let g = ui.painter().layout(
                    "Your steps show up here, one picture for each look. A scene plays them one after the other.".to_string(),
                    m::font(12.0),
                    muted(),
                    w,
                );
                p.galley(pos2(a.right() + 16.0, a.center().y - g.size().y / 2.0), g, muted());
            }
        }
        // the step being dragged follows the pointer
        if let (Some((i, d)), Some(pt)) = (drop_at, pointer) {
            let lp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, ui.id().with("step-drag")));
            let r = Rect::from_center_size(pos2(pt.x, area.top() + STEP_H / 2.0 - 4.0), vec2(tile_w, STEP_H));
            lp.add(egui::Shadow { offset: [0, 6], blur: 16, spread: 0, color: Color32::from_black_alpha(50) }.as_shape(r, 10.0));
            paint_step(&lp, r, d, &s.seq.steps[i], &lights[i], i == s.seq_step, true, None, changed && i == s.seq_step);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        // keep the step being edited in view (and "+" after the last one)
        if cs.steps_seen != (s.seq_step, n) && n > 0 {
            cs.steps_seen = (s.seq_step, n);
            let sel = s.seq_step.min(n - 1);
            ui.scroll_to_rect(if sel + 1 == n { tile(sel).union(a) } else { tile(sel) }, None);
        }
    });
    // fade the edges when there are more steps to scroll to
    let more_left = out.state.offset.x > 0.5;
    let more_right = out.state.offset.x < out.content_size.x - out.inner_rect.width() - 0.5;
    for (show, left) in [(more_left, true), (more_right, false)] {
        if show {
            // the content is drawn a few pixels past the scroll area (egui's clip margin): cover those too
            let r = out.inner_rect.expand2(vec2(4.0, 0.0));
            let x = if left { r.left() } else { r.right() - 32.0 };
            let edge = Rect::from_min_size(pos2(x, r.top()), vec2(32.0, r.height()));
            let (a, b) = if left { (bg(), Color32::TRANSPARENT) } else { (Color32::TRANSPARENT, bg()) };
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(edge.left_top(), a);
            mesh.colored_vertex(edge.right_top(), b);
            mesh.colored_vertex(edge.right_bottom(), b);
            mesh.colored_vertex(edge.left_bottom(), a);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(mesh);
        }
    }
    match act? {
        StepAct::Go(i) => (i != s.seq_step).then(|| go_to_step(e, s, i)).flatten(),
        StepAct::Delete(i) => {
            let single = s.seq.steps.len() == 1;
            if delete_step(s, i) {
                windows::load_step(e, s);
            }
            if single {
                // nothing recorded any more: what is on the lights is the start of a new step, not a change
                s.seq_base = None;
            }
            Some((if single { "Step deleted: the scene is empty again.".to_string() } else { format!("Step {} deleted.", i + 1) }, false))
        }
        StepAct::Duplicate(i) => {
            windows::keep_changes(e, s);
            let st = s.seq.steps[i].clone();
            s.seq.steps.insert(i + 1, st);
            if s.seq_step > i {
                s.seq_step += 1;
            }
            Some((format!("Step {} copied: the copy is step {}.", i + 1, i + 2), false))
        }
        StepAct::Move(from, to) => {
            windows::keep_changes(e, s);
            move_step(s, from, to);
            None
        }
        StepAct::Add => {
            s.seq_step = s.seq.steps.len() - 1;
            windows::capture_step(e, s, true);
            Some((format!("Recorded step {} of {}.", s.seq_step + 1, s.seq.steps.len()), false))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::ChannelDef;
    use mothdmx_core::show::Show;

    fn head() -> FixtureDef {
        let ch = |n: &str, r| ChannelDef { name: n.into(), role: r, ..Default::default() };
        FixtureDef {
            manufacturer: "Test".into(),
            model: "Head".into(),
            channels: vec![
                ch("Pan", R::Pan),
                ch("Pan fine", R::PanFine),
                ch("Tilt", R::Tilt),
                ch("Tilt fine", R::TiltFine),
                ch("Dimmer", R::Intensity),
                ch("Zoom", R::Zoom),
                ch("Gobo", R::Gobo1),
            ],
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    fn rgbw() -> FixtureDef {
        let mut d = FixtureDef::generic_rgb();
        d.channels.push(ChannelDef { name: "White".into(), role: R::White, ..Default::default() });
        d
    }

    fn engine() -> (Engine, Vec<u32>, Vec<u32>) {
        let mut show = Show::default();
        let h = show.add_def(head());
        let p = show.add_def(rgbw());
        let heads = show.patch_fixtures(h, 2, 0, Some(1));
        let pars = show.patch_fixtures(p, 2, 0, Some(101));
        (Engine::new(show), heads, pars)
    }

    /// A made-up laser with a red and a green laser switched on and off (0-127 off, 128-255 on).
    fn red_green_laser() -> FixtureDef {
        use mothdmx_core::fixture::ChannelRange;
        let switch = |n: &str, r| ChannelDef { name: n.into(), role: r, ranges: vec![ChannelRange::new(0, 127, "Off"), ChannelRange::new(128, 255, "On")], ..Default::default() };
        FixtureDef { manufacturer: "Test".into(), model: "Party laser".into(), channels: vec![switch("Red laser", R::Red), switch("Green laser", R::Green)], ..Default::default() }
    }

    #[test]
    fn a_lasers_colours_switch() {
        let mut show = Show::default();
        let l = show.add_def(red_green_laser());
        let ids = show.patch_fixtures(l, 1, 0, Some(1));
        let mut e = Engine::new(show);
        e.selected.insert(ids[0]);
        assert_eq!(Caps::new(&e).lasers, 1);
        let choices = laser_choices(&e);
        let names: Vec<&str> = choices.iter().map(|c| c.0.as_str()).collect();
        assert_eq!(names, ["Red", "Green", "Red and green", "Off"]);
        set_laser(&mut e, &choices[2].1);
        assert_eq!((current(&e, ids[0], 0), current(&e, ids[0], 1)), (Some(255), Some(255)));
        assert_eq!(laser_now(&e), Some(vec![LASER_RED, LASER_GREEN]));
        set_laser(&mut e, &choices[1].1);
        assert_eq!(laser_now(&e), Some(vec![LASER_GREEN]));
        assert_eq!(current(&e, ids[0], 0), Some(0));
    }

    #[test]
    fn sections_follow_what_the_selection_can_do() {
        let (mut e, heads, pars) = engine();
        e.selected = pars.iter().copied().collect();
        let c = Caps::new(&e);
        assert!(c.available(Section::Light) && c.available(Section::Colour) && c.available(Section::Channels));
        assert!(!c.available(Section::Move) && !c.available(Section::Beam) && !c.available(Section::Gobo));
        // a mixed selection: movement only for the heads, colour only for the PARs
        e.selected.extend(heads.iter().copied());
        let c = Caps::new(&e);
        assert_eq!((c.n, c.count(Section::Move), c.count(Section::Colour), c.types.len()), (4, 2, 2, 2));
        assert_eq!(c.has(R::Zoom), 2);
        e.selected.clear();
        assert!(Section::ALL.iter().all(|s| !Caps::new(&e).available(*s)));
    }

    #[test]
    fn aiming_uses_the_fine_channels() {
        let (mut e, heads, _) = engine();
        e.selected = heads.iter().copied().collect();
        let s = WindowStates::default();
        aim(&mut e, &s, Some(0.5), Some(0.25));
        let id = heads[0];
        assert_eq!(e.programmer_value(id, 0), Some(0x80)); // 0.5 * 65535 = 0x8000
        assert_eq!(e.programmer_value(id, 1), Some(0x00));
        assert_eq!(e.programmer_value(id, 2), Some(0x40)); // 0.25 * 65535 = 0x3FFF..0x4000
        let lock = WindowStates { pt_lock_pan: true, ..WindowStates::default() };
        aim(&mut e, &lock, Some(1.0), Some(1.0));
        assert_eq!(e.programmer_value(id, 0), Some(0x80), "pan is locked");
        assert_eq!(e.programmer_value(id, 2), Some(0xFF));
    }

    #[test]
    fn the_disc_points_the_light_where_the_dot_is() {
        let (mut e, heads, _) = engine();
        e.selected = heads.iter().copied().collect();
        let s = WindowStates::default();
        let disc = Disc::mounted(135.0, &Mount::default());
        // a third of the way out to the rim (45° off vertical), to the right
        let target = disc.direction((1.0 / 3.0, 0.0));
        aim_dir(&mut e, &s, (1.0 / 3.0, 0.0), 135.0);
        let m = movers(&e);
        assert_eq!(m.len(), 2);
        for m in &m {
            assert!(beam::angle_between(m.facing(), target) < 0.5, "{:?}", m.at);
            assert!((beam::lean(m.facing()) - 45.0).abs() < 0.5);
        }
        // the middle is straight up
        aim_dir(&mut e, &s, (0.0, 0.0), 135.0);
        assert!(movers(&e).iter().all(|m| beam::lean(m.facing()) < 0.5));
        // lock pan: only leans, along the way pan already faces
        let lock = WindowStates { pt_lock_pan: true, ..WindowStates::default() };
        let pan_before: Vec<f32> = movers(&e).iter().map(|m| m.at.0).collect();
        aim_dir(&mut e, &lock, (0.0, -0.5), 135.0);
        let pan_after: Vec<f32> = movers(&e).iter().map(|m| m.at.0).collect();
        assert_eq!(pan_before, pan_after);
    }

    /// Two lights set up facing different ways both point at the front when the dot goes to the top.
    #[test]
    fn each_light_remembers_its_front() {
        let (mut e, heads, _) = engine();
        // the first light: the front of the room is at its pan -60°; the second one is turned round, at +120°
        for (id, pan) in [(heads[0], -60.0), (heads[1], 120.0)] {
            e.selected = [id].into_iter().collect();
            let p = Range::default().positions((pan, 70.0));
            aim(&mut e, &WindowStates::default(), Some(p.0), Some(p.1));
            set_mount(&mut e, |m, d| m.front = Disc::facing(d));
        }
        assert!((e.show.fixture(heads[1]).unwrap().mount.front.unwrap() - 120.0).abs() < 0.5);
        // both selected, dot at the top of the disc, level: each turns to its own front
        e.selected = heads.iter().copied().collect();
        aim_dir(&mut e, &WindowStates::default(), (0.0, -90.0 / 135.0), 135.0);
        for (m, front) in movers(&e).iter().zip([-60.0, 120.0]) {
            assert!(beam::angle_between(m.facing(), beam::direction((front, 90.0))) < 0.5, "{:?}", m.at);
        }
        // saved with the location
        let json = serde_json::to_value(&e.show).unwrap();
        assert_eq!(json["patch"][1]["mount"]["front"].as_f64().map(|f| f.round()), Some(120.0));
    }

    /// "Point right" is a quarter turn clockwise from the front (seen from above); swapped, the other way.
    #[test]
    fn point_right_follows_the_front_and_the_swap() {
        let (mut e, heads, _) = engine();
        e.selected = [heads[0]].into_iter().collect();
        set_mount(&mut e, |m, _| m.front = Some(-60.0));
        let right = |e: &mut Engine| {
            aim_dir(e, &WindowStates::default(), (90.0 / 135.0, 0.0), 135.0);
            movers(e)[0].facing()
        };
        assert!(beam::angle_between(right(&mut e), beam::direction((30.0, 90.0))) < 0.5);
        set_mount(&mut e, |m, _| m.mirror = true);
        assert!(beam::angle_between(right(&mut e), beam::direction((-150.0, 90.0))) < 0.5);
    }

    #[test]
    fn picking_a_colour_turns_the_white_leds_off() {
        let (mut e, _, pars) = engine();
        e.selected = pars.iter().copied().collect();
        e.set_role_selected(R::White, 200);
        pick_colour(&mut e, [255, 0, 0], false);
        let id = pars[0];
        assert_eq!((e.programmer_value(id, 1), e.programmer_value(id, 2), e.programmer_value(id, 4)), (Some(255), Some(0), Some(0)));
        pick_colour(&mut e, [255, 255, 255], true);
        assert_eq!(e.programmer_value(id, 4), Some(255));
    }

    #[test]
    fn recording_a_scene_and_putting_it_in_the_cue() {
        let (mut e, _, pars) = engine();
        e.selected = pars.iter().copied().collect();
        let mut s = WindowStates::default();
        pick_colour(&mut e, [0, 0, 255], false);
        windows::capture_step(&e, &mut s, true);
        assert_eq!(s.seq.steps.len(), 1, "the first recording fills the empty step");
        pick_colour(&mut e, [255, 0, 0], false);
        windows::capture_step(&e, &mut s, true);
        assert_eq!((s.seq.steps.len(), s.seq_step), (2, 1));
        name_scene(&e, &mut s);
        let idx = windows::upsert_seq(&mut e, &mut s);
        assert_eq!(e.show.sequences[idx].name, "Scene 1");
        assert_eq!(e.show.sequences[idx].steps[1].get(pars[0], 1).map(|v| v.value), Some(255));
        // trying it lets go of the user's values on the scene's channels, so playback shows
        e.set_role_selected(R::Intensity, 255);
        windows::mark_shown(&e, &mut s);
        assert!(windows::start_try(&mut e, &mut s) > 0);
        assert_eq!(e.programmer_value(pars[0], 1), None);
        assert_eq!(e.programmer_value(pars[0], 0), Some(255), "the dimmer isn't in the scene, so it stays (the light stays on)");
    }

    /// A scene that moves the lights (positions saved from the Moves tab, a movement effect) can be made to stand still:
    /// the lights keep pointing where it starts, the rest of the scene stays, and it lasts as long.
    #[test]
    fn a_moving_scene_can_be_made_to_stand_still() {
        use mothdmx_core::effects::{Effect, FxKind, FxStyle};
        use mothdmx_core::sequence::StepValue;
        let (e, heads, _) = engine();
        let at = |pan: u8, tilt: u8| {
            heads.iter().flat_map(|&f| [(0, pan), (2, tilt)].map(|(c, v)| StepValue { fixture: f, channel: c, value: v, mode: ChannelMode::Fade })).collect::<Vec<_>>()
        };
        let step = |pan: u8, tilt: u8| Step { values: at(pan, tilt), scene_ms: 250, fade_ms: 250, ..Default::default() };
        let mut seq = Sequence::new("Box", vec![step(100, 100), step(150, 100), step(150, 150), step(100, 150)]);
        seq.steps[1].set(heads[0], 4, 255, ChannelMode::Snap);
        seq.steps[2].effects.push(Effect::new(FxKind::Circle, FxStyle::Together, heads.clone()));
        assert!(scene_moves(&e, &seq));
        assert_eq!(hold_still(&e, &mut seq), 2, "the step with the dimmer stays; the ones with only positions join it");
        assert!(!scene_moves(&e, &seq));
        assert_eq!(seq.steps.iter().map(|s| s.scene_ms).sum::<u32>(), 1000, "it lasts as long");
        for st in &seq.steps {
            assert_eq!((st.get(heads[1], 0).map(|v| v.value), st.get(heads[1], 2).map(|v| v.value)), (Some(100), Some(100)), "pointing where it started");
            assert!(st.effects.is_empty());
        }
        assert_eq!(seq.steps[1].get(heads[0], 4).map(|v| v.value), Some(255));
        // steps that are the same once they stop moving (a light on all the time) become one
        let mut lit = Sequence::new("Lit box", vec![step(100, 100), step(150, 100), step(150, 150)]);
        for st in &mut lit.steps {
            st.set(heads[0], 4, 255, ChannelMode::Snap);
        }
        assert_eq!(hold_still(&e, &mut lit), 1);
        assert_eq!(lit.steps[0].scene_ms, 750);
        // a scene with only a position doesn't move
        assert!(!scene_moves(&e, &Sequence::new("Still", vec![step(10, 20)])));
        // a scene that only has a movement effect keeps a step: the lights point where the effect went round
        let mut swing = Sequence::new("Swing", vec![Step { effects: vec![Effect::new(FxKind::Pan, FxStyle::Chase, heads.clone())], ..Default::default() }]);
        assert!(scene_moves(&e, &swing));
        assert_eq!(hold_still(&e, &mut swing), 1);
        assert!(!swing.steps[0].is_empty(), "the scene doesn't vanish");
    }

    /// Opening a scene to edit it selects its lights (so this panel shows their controls) and puts its effects back on.
    #[test]
    fn editing_a_scene_selects_its_lights_and_runs_its_effects() {
        use mothdmx_core::effects::{Effect, FxKind, FxStyle};
        let (mut e, heads, pars) = engine();
        e.selected = pars.iter().copied().collect();
        let mut s = WindowStates::default();
        pick_colour(&mut e, [255, 0, 0], false);
        e.set_fx(Effect::new(FxKind::Flash, FxStyle::Chase, pars.clone()));
        windows::capture_step(&e, &mut s, true);
        assert_eq!(s.seq.steps[0].effects.len(), 1, "the effect is recorded with the step");
        // somewhere else, later: nothing selected, nothing running
        e.release_all();
        e.selected = heads.iter().copied().collect();
        windows::load_step(&mut e, &mut s);
        assert_eq!(e.selected.iter().copied().collect::<Vec<_>>(), pars);
        assert_eq!(e.fx.len(), 1);
        assert_eq!(e.programmer_value(pars[0], 1), Some(255));
    }

    /// A moving head's colour wheel and gobo show in the step's picture (they used to show as plain white).
    #[test]
    fn step_pictures_show_the_colour_wheel_and_the_gobo() {
        use mothdmx_core::fixture::Wheel;
        let ch = |n: &str, r| ChannelDef { name: n.into(), role: r, ..Default::default() };
        let stars = WheelSlot { image: "star-gobo.png".into(), ..WheelSlot::new(40, "Stars") };
        let spot = FixtureDef {
            model: "Spot".into(),
            channels: vec![ch("Dimmer", R::Intensity), ch("Colour", R::Color1), ch("Gobo", R::Gobo1)],
            color_wheels: vec![Wheel { channel: 1, slots: vec![WheelSlot::new(0, "White"), WheelSlot::new(20, "Red")] }],
            gobo_wheels: vec![Wheel { channel: 2, slots: vec![WheelSlot::new(0, "Open"), stars] }],
            intensity_range: (0, 255),
            ..Default::default()
        };
        let mut show = Show::default();
        let d = show.add_def(spot);
        let id = show.patch_fixtures(d, 1, 0, Some(1))[0];
        let mut e = Engine::new(show);
        e.selected = [id].into_iter().collect();
        let mut s = WindowStates::default();
        e.set_channel(id, 1, 20);
        e.set_channel(id, 2, 40);
        windows::capture_step(&e, &mut s, true);
        let (lights, _) = step_lights(&e, &s.seq.steps[0]);
        assert_eq!(lights[0].colour, Color32::from_rgb(255, 0, 0));
        assert_eq!(lights[0].gobo.as_ref().map(|g| g.value), Some(40));
        // the white slot and the open gobo: a plain (warm) white light
        e.set_channel(id, 1, 0);
        e.set_channel(id, 2, 0);
        windows::capture_step(&e, &mut s, true);
        let (lights, _) = step_lights(&e, &s.seq.steps[1]);
        assert_eq!((lights[0].colour, lights[0].gobo.clone()), (Color32::from_rgb(255, 240, 200), None));
        // the live colour (3D beams, the web remote) goes through the wheel too
        e.set_channel(id, 0, 255);
        e.set_channel(id, 1, 20);
        e.tick(0.025);
        assert_eq!(e.fixture_color(id), (255, 0, 0));
    }

    #[test]
    fn steps_move_delete_and_preview() {
        let (mut e, _, pars) = engine();
        e.selected = pars.iter().copied().collect();
        let mut s = WindowStates::default();
        for c in [[255, 0, 0], [0, 255, 0], [0, 0, 255]] {
            pick_colour(&mut e, c, false);
            windows::capture_step(&e, &mut s, true);
        }
        let red = |s: &WindowStates, i: usize| s.seq.steps[i].get(pars[0], 1).map(|v| v.value);
        // the preview shows the colour at full when the step doesn't set the dimmer
        let (lights, n) = step_lights(&e, &s.seq.steps[0]);
        assert_eq!((lights[0].colour, n), (Color32::from_rgb(255, 0, 0), 2));
        // drag the red step (0) to the end; the blue step being edited (2) is now step 1
        assert_eq!(s.seq_step, 2);
        move_step(&mut s, 0, 3);
        assert_eq!((red(&s, 2), s.seq_step), (Some(255), 1));
        move_step(&mut s, 2, 2);
        assert_eq!(red(&s, 2), Some(255), "dropping a step next to itself changes nothing");
        move_step(&mut s, 1, 0);
        assert_eq!(s.seq_step, 0, "the step being edited moves with it");
        // deleting another step keeps the one being edited
        assert!(!delete_step(&mut s, 2));
        assert_eq!((s.seq.steps.len(), s.seq_step), (2, 0));
        assert!(delete_step(&mut s, 0), "deleting the step being edited moves to another one");
        assert!(!delete_step(&mut s, 0));
        assert_eq!(s.seq.steps.len(), 1);
        assert!(s.seq.steps[0].values.is_empty(), "the last step is emptied, not removed");
    }

    #[test]
    fn framing_blades_are_found_by_name() {
        let ch = |n: &str| ChannelDef { name: n.into(), ..Default::default() };
        let d = FixtureDef { channels: vec![ch("Dimmer"), ch("Frame 1 A"), ch("Blade 2"), ch("Framing rotation"), ch("Frame macro")], ..Default::default() };
        assert_eq!(framing_channels(&d), (vec![1, 2], Some(3)));
    }

    /// The user's cheap moving head: pan, tilt, shutter (open by default), a colour wheel starting at "Open / White".
    fn wheel_head() -> (Engine, u32) {
        use mothdmx_core::fixture::{Wheel, WheelSlot};
        let ch = |n: &str, r, d: u8| ChannelDef { name: n.into(), role: r, default: d, ..Default::default() };
        let slot = |v: u8, l: &str| WheelSlot { value: v, label: l.into(), ..Default::default() };
        let def = FixtureDef {
            manufacturer: "Mini".into(),
            model: "Old Style (7ch)".into(),
            channels: vec![ch("Pan", R::Pan, 128), ch("Tilt", R::Tilt, 128), ch("Shutter", R::Shutter, 255), ch("Colour wheel", R::Color1, 0)],
            color_wheels: vec![Wheel { channel: 3, slots: vec![slot(8, "Open / White"), slot(17, "Red"), slot(31, "Blue")] }],
            shutter_values: Some((0, 255)),
            ..Default::default()
        };
        let mut show = Show::default();
        let d = show.add_def(def);
        let id = show.patch_fixtures(d, 1, 0, Some(1))[0];
        let mut e = Engine::new(show);
        e.selected = [id].into_iter().collect();
        (e, id)
    }

    /// What the user did: a scene that points the light up; open it to edit, pick red, press "Save scene". The red must
    /// be in the saved scene, and opening the scene again must show red.
    #[test]
    fn a_change_made_while_editing_is_saved_by_save_scene() {
        let (mut e, id) = wheel_head();
        let mut s = WindowStates::default();
        e.set_channel(id, 0, 128);
        e.set_channel(id, 1, 128);
        windows::capture_step(&e, &mut s, true);
        name_scene(&e, &mut s);
        let q = windows::upsert_seq(&mut e, &mut s);
        assert_eq!(e.show.sequences[q].steps[0].values.len(), 2, "only pan and tilt");
        // later: open it from the Live tab (the lights show it), pick red
        e.programmer.clear();
        s.seq = e.show.sequences[q].clone();
        s.seq_index = Some(q);
        s.seq_step = 0;
        windows::load_step(&mut e, &mut s);
        assert!(!windows::unsaved(&e, &s), "just opened");
        e.set_channel(id, 3, 17);
        assert!(windows::unsaved(&e, &s), "the red isn't saved yet");
        assert!(windows::step_with_changes(&e, &s).is_some_and(|st| st.get(id, 3).map(|v| v.value) == Some(17)));
        // "Save scene"
        assert!(windows::keep_changes(&e, &mut s));
        windows::upsert_seq(&mut e, &mut s);
        assert!(!windows::unsaved(&e, &s));
        let saved = &e.show.sequences[q].steps[0];
        assert_eq!((saved.get(id, 0).map(|v| v.value), saved.get(id, 3).map(|v| v.value)), (Some(128), Some(17)), "pan kept, red added");
        // opening it again shows red
        e.programmer.clear();
        s.seq = e.show.sequences[q].clone();
        windows::load_step(&mut e, &mut s);
        assert_eq!(e.programmer_value(id, 3), Some(17));
    }

    #[test]
    fn going_to_another_step_keeps_the_change_in_the_step_you_left() {
        let (mut e, id) = wheel_head();
        let mut s = WindowStates::default();
        e.set_channel(id, 3, 17);
        windows::capture_step(&e, &mut s, true);
        e.set_channel(id, 3, 31);
        windows::capture_step(&e, &mut s, true);
        assert_eq!((s.seq.steps.len(), s.seq_step), (2, 1));
        go_to_step(&mut e, &mut s, 0);
        e.set_channel(id, 0, 10);
        assert!(go_to_step(&mut e, &mut s, 1).is_some(), "says the change was kept");
        assert_eq!(s.seq.steps[0].get(id, 0).map(|v| v.value), Some(10));
        assert_eq!(s.seq.steps[0].get(id, 3).map(|v| v.value), Some(17), "the rest of step 1 is unchanged");
        assert_eq!(s.seq.steps[1].get(id, 0), None, "step 2 didn't get it");
        assert_eq!(e.programmer_value(id, 3), Some(31), "the lights show step 2");
    }

    /// "Add as new step" turns the change into a new step and leaves the step you were on as it was.
    #[test]
    fn adding_a_step_does_not_change_the_one_before() {
        let (mut e, id) = wheel_head();
        let mut s = WindowStates::default();
        e.set_channel(id, 3, 17);
        windows::capture_step(&e, &mut s, true);
        e.set_channel(id, 3, 31);
        windows::capture_step(&e, &mut s, true);
        assert_eq!(s.seq.steps[0].get(id, 3).map(|v| v.value), Some(17));
        assert!(!windows::keep_changes(&e, &mut s), "nothing left over for the new step");
    }

    /// "Try it" lets go of the user's values on the scene's channels and its live effects; that isn't a change to the
    /// step. A colour picked while it plays goes in without losing the rest of the step, "Update this step" afterwards
    /// keeps the rest too, and the step's effects stay.
    #[test]
    fn trying_a_scene_then_changing_it_keeps_the_step() {
        use mothdmx_core::effects::{Effect, FxKind, FxStyle};
        let (mut e, id) = wheel_head();
        let mut s = WindowStates::default();
        e.set_channel(id, 0, 40);
        e.set_channel(id, 3, 17);
        e.set_fx(Effect::new(FxKind::Flash, FxStyle::Together, vec![id]));
        windows::capture_step(&e, &mut s, true);
        s.seq.steps.push(Step::default());
        windows::start_try(&mut e, &mut s);
        assert!(e.fx.is_empty(), "step 1's flash doesn't run over the other steps");
        assert!(!windows::unsaved(&e, &s), "letting go isn't a change");
        e.set_channel(id, 3, 31);
        assert!(windows::keep_changes(&e, &mut s));
        let st = &s.seq.steps[0];
        assert_eq!((st.get(id, 0).map(|v| v.value), st.get(id, 3).map(|v| v.value), st.effects.len()), (Some(40), Some(31), 1));
        // after it stops, the step is back on the lights, and Update keeps all of it
        e.set_channel(id, 3, 17);
        windows::end_try(&mut e, &mut s);
        assert_eq!((e.programmer_value(id, 0), e.programmer_value(id, 3), e.fx.len()), (Some(40), Some(17), 1));
        assert!(windows::unsaved(&e, &s), "the colour picked while it played is still waiting");
        windows::capture_step(&e, &mut s, false);
        let st = &s.seq.steps[0];
        assert_eq!((st.get(id, 0).map(|v| v.value), st.get(id, 3).map(|v| v.value), st.effects.len()), (Some(40), Some(17), 1));
    }

    /// Deleting another scene (or a button's own scene) while one is being edited: saving still writes the scene being
    /// edited, and its "then" still points at the same scene. Renaming it from a menu meanwhile isn't undone by saving.
    #[test]
    fn the_scene_being_edited_follows_deletes_and_renames() {
        use mothdmx_core::sequence::Repeat;
        let (mut e, id) = wheel_head();
        let mut s = WindowStates::default();
        for name in ["X", "Main", "Intro"] {
            e.set_channel(id, 3, 17);
            s.forget_scene();
            windows::capture_step(&e, &mut s, true);
            s.seq.name = name.into();
            windows::upsert_seq(&mut e, &mut s);
        }
        // editing Intro: plays once, then Main
        s.seq_open = None;
        s.seq = e.show.sequences[2].clone();
        s.seq_index = Some(2);
        s.seq_saved = Some(s.seq.clone());
        s.seq.repeat = Repeat::Once;
        s.seq.then = Some(1);
        e.remove_scene(0);
        windows::scene_removed(&mut s, 0);
        assert_eq!((s.seq_index, s.seq.then), (Some(1), Some(0)));
        e.show.sequences[1].name = "Opening".into();
        windows::follow_saved(&e, &mut s);
        windows::upsert_seq(&mut e, &mut s);
        let names: Vec<&str> = e.show.sequences.iter().map(|q| q.name.as_str()).collect();
        assert_eq!(names, ["Main", "Opening"]);
        assert_eq!(e.show.sequences[1].then, Some(0), "then: Main");
        // deleting the scene being edited makes it a new, unsaved scene
        e.remove_scene(1);
        windows::scene_removed(&mut s, 1);
        assert_eq!(s.seq_index, None);
        assert!(windows::unsaved(&e, &s));
    }

    /// Strobe and shutter on a mixed selection: each light gets its own channel and values, and speeds a file leaves
    /// empty come from the channel's strobe range instead of sending "off".
    #[test]
    fn strobe_and_shutter_work_per_light_on_a_mixed_selection() {
        use mothdmx_core::fixture::ChannelRange;
        let ch = |n: &str, r| ChannelDef { name: n.into(), role: r, ..Default::default() };
        // a head that strobes on its shutter: closed 0, open 255, strobe 16-131; its file has no strobe speeds
        let mut shutter = ch("Shutter", R::Shutter);
        shutter.ranges = vec![ChannelRange::new(0, 15, "Closed"), ChannelRange::new(16, 131, "Strobe slow-fast"), ChannelRange::new(132, 255, "Open")];
        let head = FixtureDef { model: "Head".into(), channels: vec![ch("Pan", R::Pan), shutter], shutter_values: Some((0, 255)), strobe_values: Some((0, 0, 0)), ..Default::default() };
        // a PAR with a strobe channel, and a shutter that opens at 0 and closes at 7
        let par = FixtureDef {
            model: "Par".into(),
            channels: vec![ch("Dimmer", R::Intensity), ch("Strobe", R::Strobe), ch("Shutter", R::Shutter)],
            shutter_values: Some((7, 0)),
            strobe_values: Some((10, 100, 200)),
            ..Default::default()
        };
        let mut show = Show::default();
        let (h, p) = (show.add_def(head), show.add_def(par));
        let hid = show.patch_fixtures(h, 1, 0, Some(1))[0];
        let pid = show.patch_fixtures(p, 1, 0, Some(10))[0];
        let mut e = Engine::new(show);
        e.selected = [hid, pid].into_iter().collect();
        let sets = strobe_sets(&e, 2);
        apply_sets(&mut e, &sets);
        assert_eq!((e.programmer_value(hid, 1), e.programmer_value(pid, 1)), (Some(73), Some(100)), "medium, each its own way");
        assert_eq!(e.programmer_value(pid, 2), None, "the PAR's shutter isn't used to strobe");
        let sets = shutter_sets(&e, true);
        apply_sets(&mut e, &sets);
        assert_eq!((e.programmer_value(hid, 1), e.programmer_value(pid, 2)), (Some(255), Some(0)), "each one's open value");
    }

    /// Dragging the Spread fader fans the lights round where each one points; it doesn't drift, and "No fan" puts each
    /// back where it was.
    #[test]
    fn spreading_does_not_drift() {
        let (mut e, heads, _) = engine();
        e.selected = heads.iter().copied().collect();
        let mut s = WindowStates::default();
        e.set_channel(heads[0], 0, 100);
        e.set_channel(heads[1], 0, 150);
        for a in [10, 20, 20, 10] {
            s.fan = [-a, 0, a];
            s.fan_offset = 50;
            windows::apply_fanning(&mut e, &s);
        }
        assert_eq!((e.programmer_value(heads[0], 0), e.programmer_value(heads[1], 0)), (Some(87), Some(163)), "10 % each way, from each light's own place");
        // aimed somewhere else meanwhile: that is where it fans from
        e.set_channel(heads[0], 0, 60);
        windows::apply_fanning(&mut e, &s);
        assert_eq!(e.programmer_value(heads[0], 0), Some(47));
        windows::unfan(&mut e, &s);
        assert_eq!((e.programmer_value(heads[0], 0), e.programmer_value(heads[1], 0)), (Some(60), Some(150)));
    }

    /// A step's picture is what the step does, not what the lights show now: a step that only points the light shows
    /// the wheel's default (white), even while the light is red.
    #[test]
    fn step_pictures_do_not_borrow_the_live_colour() {
        let (mut e, id) = wheel_head();
        let st = {
            let mut st = Step::default();
            st.set(id, 0, 128, ChannelMode::Fade);
            st
        };
        e.set_channel(id, 3, 17);
        e.tick(0.025);
        let (red, _) = step_lights(&e, &{
            let mut r = st.clone();
            r.set(id, 3, 17, ChannelMode::Snap);
            r
        });
        let (plain, _) = step_lights(&e, &st);
        assert_ne!(plain[0].colour, red[0].colour, "the step without a colour isn't drawn red");
        let c = plain[0].colour;
        assert!(c.r() > 200 && c.g() > 200, "white: {c:?}");
        // an RGB light: a step with only its dimmer is white at that brightness, with a colour it is that colour
        let (e, _, pars) = engine();
        let mut st = Step::default();
        st.set(pars[0], 0, 255, ChannelMode::Fade);
        assert_eq!(step_lights(&e, &st).0[0].colour, Color32::from_rgb(255, 255, 255));
        st.set(pars[0], 1, 255, ChannelMode::Fade);
        assert_eq!(step_lights(&e, &st).0[0].colour, Color32::from_rgb(255, 0, 0));
    }
}
