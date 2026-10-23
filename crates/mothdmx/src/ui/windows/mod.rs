//! Tool windows (cue, scenes, submasters, setup, add lights, ...) and the state they share with the Fixture control
//! panel. Each window is in its own file.

pub(super) mod about;
mod addfix;
mod cue;
mod dmxmap;
mod panels;
mod sequence;
mod setup;
mod share;

pub use dmxmap::DmxMapUi;
pub use share::ShareUi;


use super::icons::{self, Dir};
use super::theme::*;
use super::widgets::{self as w, tool_window};
use super::{assets, App};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use mothdmx_core::engine::{speed_factor, Engine};
use mothdmx_core::fixture::{ChannelRole as R, FixtureDef};
use mothdmx_core::output::InterfaceConfig;
use mothdmx_core::sequence::{flags, ChannelMode, OverrideButton, Sequence, Step};
use mothdmx_core::show::Group;
use mothdmx_core::beam::{self, ShapeRun};
use mothdmx_core::moves::{self as mv, Direction, MoveFx, PatternRef};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

pub struct WindowStates {
    pub flash_held: Vec<bool>,
    pub clipboard: Vec<u8>,
    pub loc_save: bool,
    pub loc_name: String,
    // Pan/Tilt
    pub pt_lock_pan: bool,
    pub pt_lock_tilt: bool,
    pub pt_inv_x: bool,
    pub pt_inv_y: bool,
    pub fan_tilt: bool,
    pub fan: [i32; 3],
    pub fan_offset: i32,
    /// Per light: (what the fan wrote, its position without the fan). Fanning again starts from the position without
    /// the fan unless the light was aimed somewhere else since (then that is its position without the fan).
    pub fan_base: std::cell::RefCell<HashMap<u32, (u8, u8)>>,
    pub shape_on: bool,
    /// The movement pattern (the six classic shapes are the first built-in ones).
    pub shape: PatternRef,
    /// Stretch left-right / up-down, turn (degrees), direction, spread over the lights (0..1), mirror every other
    /// light, and order the lights left to right in the room instead of as selected.
    pub shape_w: f32,
    pub shape_h: f32,
    pub shape_rot: f32,
    pub shape_dir: Direction,
    pub shape_spread: f32,
    pub shape_mirror: bool,
    pub shape_lr: bool,
    pub shape_ms: u32,
    pub shape_size: u8,
    /// Fixtures going round the shape, and the pan/tilt (16 bit) last sent to each, to notice when they're re-aimed.
    pub shape_runs: HashMap<u32, (ShapeRun, (u16, u16))>,
    pub shape_tick: Option<Instant>,
    /// The last colour picked in the control panel's colour picker.
    pub picked: Color32,
    // Sequence editor
    pub seq: Sequence,
    pub seq_index: Option<usize>,
    pub seq_step: usize,
    pub seq_global_fade: bool,
    pub seq_global_scene: bool,
    pub seq_sync: bool,
    pub seq_transparent: bool,
    pub seq_dialog: Option<bool>, // Some(true)=save, Some(false)=open
    /// The programmer and live effects as they were when step `seq_step` was last shown on the lights or recorded:
    /// what the user changed since then goes into the step (`keep_changes`). None = no step shown yet.
    pub seq_base: Option<(std::collections::BTreeMap<usize, u8>, Vec<mothdmx_core::effects::Effect>)>,
    /// Put another scene in "Save this look" (Some(None) = a new one): `App::switch_scenes` does it, asking first when
    /// the scene there has changes that aren't saved (then the switch waits in `seq_asking`).
    pub seq_open: Option<Option<usize>>,
    pub seq_asking: Option<Option<usize>>,
    /// The scene as it was saved when it was opened or last saved here, to follow changes made to it elsewhere
    /// (renamed from a menu, a button recorded again) that the draft hasn't changed itself (`follow_saved`).
    pub seq_saved: Option<Sequence>,
    /// "Try it" is playing the scene: the lights' own look was let go so the scene shows; changes made meanwhile still
    /// go into the step, and `end_try` puts the step back on the lights.
    pub seq_trying: bool,
    // Output
    pub out_universe: usize,
    // Buttons
    pub btn_page: usize,
    // Groups
    pub group_name: String,
    pub group_sel: Option<usize>,
    pub one_group: bool,
    // Setup
    pub setup_section: usize,
    pub setup_universe: usize,
    pub setup_iface: usize,
    pub setup_device: String,
    pub setup_ip: String,
    pub setup_uni: u16,
    pub setup_port: String,
    pub ports: Vec<String>,
    /// About → "Open source licences…" asks for the licences window.
    pub licences: bool,
    // Add/remove fixtures
    pub tree_open: HashSet<String>,
    pub lib_sel: Option<usize>,
    pub search: String,
    pub patch_row: Option<usize>,
    pub start_text: String,
    pub qty: String,
    pub qty_universe: String,
    pub qty_addr: String,
    pub qty_enable_addr: bool,
    pub qty_group: bool,
    // Fog
    pub fog_level: u8,
    pub fan_level: u8,
    // timers
    /// Values sent for a while (lamp on/off, reset): when to let go of which slots.
    pub release_at: Vec<(Instant, Vec<usize>)>,
}

impl WindowStates {
    /// "Save this look" starts a new, empty scene (nothing shown on the lights is part of it yet).
    pub fn forget_scene(&mut self) {
        self.seq = Sequence::new(String::new(), vec![Step::default()]);
        self.seq_index = None;
        self.seq_step = 0;
        self.seq_base = None;
        self.seq_saved = None;
        self.seq_trying = false;
        self.seq_asking = None;
        self.seq_open = None;
    }
}

impl Default for WindowStates {
    fn default() -> Self {
        Self {
            flash_held: Vec::new(),
            clipboard: Vec::new(),
            loc_save: false,
            loc_name: "default".into(),
            pt_lock_pan: false,
            pt_lock_tilt: false,
            pt_inv_x: false,
            pt_inv_y: false,
            fan_tilt: false,
            fan: [0, 0, 0],
            fan_offset: 50,
            fan_base: Default::default(),
            shape_on: false,
            shape: PatternRef::Builtin(0),
            shape_w: 1.0,
            shape_h: 1.0,
            shape_rot: 0.0,
            shape_dir: Direction::Forward,
            shape_spread: 0.0,
            shape_mirror: false,
            shape_lr: false,
            shape_ms: 1000,
            shape_size: 64,
            shape_runs: HashMap::new(),
            shape_tick: None,
            picked: Color32::WHITE,
            seq: Sequence::new(String::new(), vec![Step::default()]),
            seq_index: None,
            seq_step: 0,
            seq_global_fade: false,
            seq_global_scene: false,
            seq_sync: false,
            seq_transparent: true,
            seq_dialog: None,
            seq_base: None,
            seq_open: None,
            seq_asking: None,
            seq_saved: None,
            seq_trying: false,
            out_universe: 0,
            btn_page: 0,
            group_name: String::new(),
            group_sel: None,
            one_group: false,
            setup_section: 0,
            setup_universe: 0,
            setup_iface: usize::MAX,
            setup_device: String::new(),
            setup_ip: "2.255.255.255".into(),
            setup_uni: 1,
            setup_port: "3332".into(),
            ports: Vec::new(),
            licences: false,
            tree_open: HashSet::new(),
            lib_sel: None,
            search: String::new(),
            patch_row: None,
            start_text: String::new(),
            qty: "1".into(),
            qty_universe: "1".into(),
            qty_addr: String::new(),
            qty_enable_addr: false,
            qty_group: false,
            fog_level: 0,
            fan_level: 0,
            release_at: Vec::new(),
        }
    }
}

impl WindowStates {
    /// Fixtures that have values in the sequence step being edited.
    pub fn step_fixtures(&self) -> HashSet<u32> {
        self.seq.steps.get(self.seq_step).map(|s| s.values.iter().map(|v| v.fixture).collect()).unwrap_or_default()
    }
}


// ----------------------------------------------------------------- helpers

/// First selected fixture's definition and the value of `role` on it.
pub(super) fn role_state(e: &Engine, role: R) -> Option<(u8, bool)> {
    let id = *e.selected.iter().find(|id| e.show.fixture(**id).map(|f| e.show.def_of(f).find(role).is_some()).unwrap_or(false))?;
    let f = e.show.fixture(id)?;
    let c = e.show.def_of(f).find(role)?;
    let s = f.slot(c);
    Some((e.programmer.get(&s).copied().unwrap_or_else(|| e.output()[s]), e.programmer.contains_key(&s)))
}

pub(super) fn release_role(e: &mut Engine, role: R) {
    // pan and tilt go with their fine channels
    let roles: &[R] = match role {
        R::Pan => &[R::Pan, R::PanFine],
        R::Tilt => &[R::Tilt, R::TiltFine],
        _ => std::slice::from_ref(&role),
    };
    let slots: Vec<usize> = e
        .selected
        .iter()
        .filter_map(|id| e.show.fixture(*id))
        .flat_map(|f| roles.iter().filter_map(|r| e.show.def_of(f).find(*r).map(|c| f.slot(c))).collect::<Vec<_>>())
        .collect();
    for s in slots {
        e.programmer.remove(&s);
    }
}

/// "Undo my changes": let go of everything set on the selected lights, their live effects and the shape moving them
/// (it would set their pan and tilt again on the next frame).
pub(super) fn undo_selected(e: &mut Engine, s: &mut WindowStates) {
    e.release_selected();
    s.shape_runs.retain(|id, _| !e.selected.contains(id));
    if s.shape_runs.is_empty() {
        s.shape_on = false;
    }
}

// ----------------------------------------------------------------- windows

pub fn show_all(app: &mut App, ctx: &egui::Context) {
    cue::cue(app, ctx);
    sequence::sequence(app, ctx);
    panels::output(app, ctx);
    panels::submaster(app, ctx);
    panels::buttons(app, ctx);
    panels::groups(app, ctx);
    panels::fog(app, ctx);
    panels::master(app, ctx);
    setup::setup(app, ctx);
    addfix::addfix(app, ctx);
    dmxmap::dmxmap(app, ctx);
    about::locations(app, ctx);
    about::about(app, ctx);
    share::share_window(app, ctx);
    super::creator::show(app, ctx);
    super::ai::show_settings(app, ctx);
    tick(app);
}

/// What runs every frame whether the windows show or not (the Auto DJ's show page hides them): live shapes and timers.
pub fn tick(app: &mut App) {
    tick_shapes(app);
    tick_timers(app);
}

/// Spread pan (or tilt) across the selected fixtures: First/Center/Last offsets in %.
/// Where light `id` is on the fan's channel without the fan, and that channel.
fn fan_base(e: &Engine, s: &WindowStates, id: u32, role: R) -> Option<(usize, u8)> {
    let f = e.show.fixture(id)?;
    let c = e.show.def_of(f).find(role)?;
    let slot = e.fixture_slot(id, c)?;
    let now = e.programmer.get(&slot).copied().unwrap_or(e.output()[slot]);
    let base = match s.fan_base.borrow().get(&id) {
        Some(&(written, base)) if written == now => base,
        _ => now,
    };
    Some((c, base))
}

/// Fan the selected lights out (`WindowStates::fan`) round where each one points without the fan.
pub(super) fn apply_fanning(e: &mut Engine, s: &WindowStates) {
    if s.fan == [0, 0, 0] {
        return;
    }
    let role = if s.fan_tilt { R::Tilt } else { R::Pan };
    let ids: Vec<u32> = e.show.patch.iter().filter(|f| e.selected.contains(&f.id)).map(|f| f.id).collect();
    let n = ids.len();
    if n < 2 {
        return;
    }
    let center_pos = s.fan_offset as f32 / 100.0;
    for (i, id) in ids.iter().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        let off = if t <= center_pos {
            let u = if center_pos > 0.0 { t / center_pos } else { 1.0 };
            s.fan[0] as f32 + (s.fan[1] - s.fan[0]) as f32 * u
        } else {
            let u = (t - center_pos) / (1.0 - center_pos);
            s.fan[1] as f32 + (s.fan[2] - s.fan[1]) as f32 * u
        };
        if let Some((c, base)) = fan_base(e, s, *id, role) {
            let v = (base as f32 + off * 1.28).round().clamp(0.0, 255.0) as u8;
            e.set_channel(*id, c, v);
            s.fan_base.borrow_mut().insert(*id, (v, base));
        }
    }
}

/// No fan: every selected light back where it points without it.
pub(super) fn unfan(e: &mut Engine, s: &WindowStates) {
    let role = if s.fan_tilt { R::Tilt } else { R::Pan };
    let ids: Vec<u32> = e.selected.iter().copied().collect();
    for id in ids {
        if let Some((c, base)) = fan_base(e, s, id, role) {
            e.set_channel(id, c, base);
        }
    }
    s.fan_base.borrow_mut().clear();
}

/// Shape size: degrees from the middle of the shape to its edge.
pub(super) fn shape_degrees(size: u8) -> f32 {
    size as f32 / 255.0 * 120.0
}

// pan and tilt of a fixture now (the user's value, else what is sent), 16 bit, and as 0..1: in the core, which the 3D
// views share
pub(super) use mothdmx_core::view3d::{aim16, pos_of16};

/// Set pan (`x`) and/or tilt (`y`) of a fixture, 0..1, on the fine channels too.
pub(super) fn write_axes(e: &mut Engine, id: u32, d: &FixtureDef, x: Option<f32>, y: Option<f32>) {
    for (pos, coarse, fine) in [(x, R::Pan, R::PanFine), (y, R::Tilt, R::TiltFine)] {
        let (Some(p), Some(c)) = (pos, d.find(coarse)) else { continue };
        let t = (p.clamp(0.0, 1.0) * 65535.0).round() as u16;
        e.set_channel(id, c, (t >> 8) as u8);
        if let Some(fc) = d.find(fine) {
            e.set_channel(id, fc, (t & 0xFF) as u8);
        }
    }
}

pub(super) fn write_aim(e: &mut Engine, id: u32, d: &FixtureDef, p: (f32, f32)) {
    write_axes(e, id, d, Some(p.0), Some(p.1));
}

/// The movement the shape controls describe.
pub(super) fn move_fx(s: &WindowStates) -> MoveFx {
    MoveFx {
        pattern: s.shape,
        size: shape_degrees(s.shape_size),
        round_ms: s.shape_ms.max(100),
        width: s.shape_w,
        height: s.shape_h,
        rotate: s.shape_rot,
        dir: s.shape_dir,
        spread: s.shape_spread,
        mirror: s.shape_mirror,
    }
}

/// The selected moving lights in the order the movement spreads over them: as patched, or left to right in the
/// room (3D stage places) for waves across.
pub(super) fn move_order(e: &Engine, s: &WindowStates) -> Vec<u32> {
    let mut ids: Vec<u32> = e.show.patch.iter().filter(|f| e.selected.contains(&f.id)).map(|f| f.id).collect();
    if s.shape_lr {
        ids.sort_by(|a, b| super::stage::place_of(e, *a)[0].total_cmp(&super::stage::place_of(e, *b)[0]));
    }
    ids
}

/// Move the selected fixtures round the shape. Shapes are made in real angles round where each light points
/// (`beam::ShapeRun`), so a circle is a circle on the ceiling too, spread over the lights and kept out of their
/// keep-out areas (`moves`). Aiming a light while it runs moves the shape there; stopping puts each light back where
/// it was aimed.
fn tick_shapes(app: &mut App) {
    let now = Instant::now();
    let s = &mut app.st;
    let dt = s.shape_tick.map_or(0.0, |t| (now - t).as_secs_f32()).min(0.25);
    s.shape_tick = Some(now);
    if !s.shape_on && s.shape_runs.is_empty() {
        return;
    }
    let mut e = app.rt.engine.lock().unwrap();
    if !s.shape_on {
        for (id, (run, _)) in s.shape_runs.drain() {
            let Some(f) = e.show.fixture(id) else { continue };
            let d = e.show.def_of(f).clone();
            let r = beam::Range::of(&d);
            let a = mv::keep_out_angles(&f.mount, &f.keep_out, r, beam::aim(run.centre, r, run.last));
            write_aim(&mut e, id, &d, r.positions(a));
        }
        return;
    }
    let ids = move_order(&e, s);
    s.shape_runs.retain(|id, _| ids.contains(id));
    let fx = move_fx(s);
    let customs = e.show.patterns.clone();
    let n = ids.len().max(1);
    let rounds = dt * 1000.0 / fx.round_ms as f32;
    for (i, id) in ids.iter().enumerate() {
        let Some(f) = e.show.fixture(*id) else { continue };
        let d = e.show.def_of(f).clone();
        if d.find(R::Pan).is_none() && d.find(R::Tilt).is_none() {
            continue;
        }
        let (mount, zones) = (f.mount, f.keep_out.clone());
        let r = beam::Range::of(&d);
        let sent = aim16(&e, *id, &d);
        let at = r.angles(pos_of16(sent));
        let (run, last) = s.shape_runs.entry(*id).or_insert_with(|| (ShapeRun::new(at), sent));
        if *last != sent {
            // aimed somewhere else (pad, faders, nudge): the shape goes round the new place
            run.centre = beam::direction(at);
            run.last = at;
        }
        // shapes line up with the room (each light's front); the disc's edge only sets the pad's scale
        let disc = beam::Disc::mounted(90.0, &mount);
        let point = |ph: f32| fx.point(&customs, i, n, ph);
        let a = run.step_with(&disc, &point, fx.size, rounds, r);
        let a = mv::keep_out_angles(&mount, &zones, r, a);
        run.last = a;
        write_aim(&mut e, *id, &d, r.positions(a));
        *last = aim16(&e, *id, &d);
    }
}

fn tick_timers(app: &mut App) {
    let now = Instant::now();
    if app.st.release_at.iter().any(|(t, _)| now >= *t) {
        let mut e = app.rt.engine.lock().unwrap();
        app.st.release_at.retain(|(t, slots)| {
            if now >= *t {
                for s in slots {
                    e.programmer.remove(s);
                }
            }
            now < *t
        });
    }
}

pub(super) fn capture_step(e: &Engine, s: &mut WindowStates, append: bool) {
    let cur = &s.seq.steps[s.seq_step];
    let st = e.capture_step(s.seq_transparent, cur.scene_ms, cur.fade_ms);
    if append && !(s.seq.steps.len() == 1 && s.seq.steps[0].is_empty()) {
        s.seq.steps.insert(s.seq_step + 1, st);
        s.seq_step += 1;
    } else {
        s.seq.steps[s.seq_step] = st;
    }
    mark_shown(e, s);
}

/// The lights show step `seq_step` as it is stored now: changes count from here.
pub(super) fn mark_shown(e: &Engine, s: &mut WindowStates) {
    s.seq_base = Some((e.programmer.clone(), e.fx.clone()));
}

/// Step `seq_step` with what the user changed on the lights since it was shown or recorded: channels set or changed
/// since then go in (each with its fade/snap mode), the live effects replace the step's when they changed. Channels
/// the user let go of stay in the step. None when nothing changed.
pub(super) fn step_with_changes(e: &Engine, s: &WindowStates) -> Option<Step> {
    let (prog, fx) = s.seq_base.as_ref()?;
    let mut st = s.seq.steps.get(s.seq_step)?.clone();
    let mut changed = false;
    for v in e.capture_step(true, st.scene_ms, st.fade_ms).values {
        let Some(slot) = e.fixture_slot(v.fixture, v.channel) else { continue };
        if e.programmer.contains_key(&slot) && prog.get(&slot) != Some(&v.value) && st.get(v.fixture, v.channel).map(|x| x.value) != Some(v.value) {
            st.set(v.fixture, v.channel, v.value, v.mode);
            changed = true;
        }
    }
    if e.fx != *fx {
        // while "Try it" plays, the live effects are only the ones started since: they join the step's
        let fx = if s.seq_trying {
            let mut all = st.effects.clone();
            for f in &e.fx {
                mothdmx_core::effects::add_effect(&mut all, f.clone());
            }
            all
        } else {
            e.fx.clone()
        };
        if st.effects != fx {
            st.effects = fx;
            changed = true;
        }
    }
    changed.then_some(st)
}

/// "Try it": save the scene (with what was changed on the lights) and play it in cue slot 20. The lights' own values
/// on the scene's channels and the live effects are let go so the scene shows (they are in the scene now). Returns
/// how many values were let go.
pub(super) fn start_try(e: &mut Engine, s: &mut WindowStates) -> usize {
    keep_changes(e, s);
    let idx = upsert_seq(e, s);
    e.play_in_slot(19, idx);
    let slots: HashSet<usize> = s.seq.steps.iter().flat_map(|st| st.values.iter()).filter_map(|v| e.fixture_slot(v.fixture, v.channel)).collect();
    let n = slots.into_iter().filter(|x| e.programmer.remove(x).is_some()).count();
    e.fx.clear();
    if let Some(base) = &mut s.seq_base {
        base.1.clear();
    }
    s.seq_trying = true;
    n
}

/// After "Try it" (stopped, finished, or the user went on editing): stop it and put the step back on the lights, with
/// what was changed while it played still waiting to go into the step.
pub(super) fn end_try(e: &mut Engine, s: &mut WindowStates) {
    if !s.seq_trying {
        return;
    }
    let pending = step_with_changes(e, s);
    if s.seq_index.is_some() && e.slot_scene(19) == s.seq_index {
        e.stop_slot(19);
    }
    s.seq_trying = false;
    load_step(e, s);
    let Some(st) = pending else { return };
    for v in &st.values {
        if let Some(slot) = e.fixture_slot(v.fixture, v.channel).filter(|_| v.mode != ChannelMode::Off) {
            if e.programmer.get(&slot) != Some(&v.value) {
                e.programmer.insert(slot, v.value);
            }
        }
    }
    e.fx = st.effects;
}

/// Scene `q` was deleted: the scene being edited moves down with the others (and is a new, unsaved scene when it was
/// the one deleted); its "then" follows like the saved scenes' do.
pub(super) fn scene_removed(s: &mut WindowStates, q: usize) {
    let fix = |x: &mut Option<usize>| match *x {
        Some(i) if i == q => *x = None,
        Some(i) if i > q => *x = Some(i - 1),
        _ => {}
    };
    if s.seq_index == Some(q) {
        s.seq_saved = None;
    }
    fix(&mut s.seq_index);
    fix(&mut s.seq.then);
    if let Some(saved) = &mut s.seq_saved {
        fix(&mut saved.then);
    }
}

/// The scene being edited was changed elsewhere (renamed from a menu, its button recorded again): take those changes
/// into the draft, for each part (name, steps, how often it plays, what comes after) the draft hasn't changed itself.
pub(super) fn follow_saved(e: &Engine, s: &mut WindowStates) {
    let (Some(i), Some(old)) = (s.seq_index, s.seq_saved.as_ref()) else { return };
    let Some(now) = e.show.sequences.get(i) else {
        s.seq_index = None;
        s.seq_saved = None;
        return;
    };
    if now == old {
        return;
    }
    if s.seq.name == old.name {
        s.seq.name = now.name.clone();
    }
    if s.seq.steps == old.steps {
        s.seq.steps = now.steps.clone();
        if s.seq.steps.is_empty() {
            s.seq.steps.push(Step::default());
        }
        s.seq_step = s.seq_step.min(s.seq.steps.len() - 1);
    }
    if s.seq.repeat == old.repeat {
        s.seq.repeat = now.repeat;
    }
    if s.seq.then == old.then {
        s.seq.then = now.then;
    }
    s.seq_saved = Some(now.clone());
}

/// The scene being edited has changes that aren't saved: changes on the lights that aren't in its step yet, steps
/// that differ from the saved scene, or a new scene with something recorded.
pub(super) fn unsaved(e: &Engine, s: &WindowStates) -> bool {
    step_with_changes(e, s).is_some()
        || match s.seq_index.and_then(|i| e.show.sequences.get(i)) {
            Some(saved) => *saved != s.seq,
            None => s.seq.steps.iter().any(|st| !st.is_empty()),
        }
}

/// Put what the user changed since the step was shown into it (`step_with_changes`). True when something changed.
pub(super) fn keep_changes(e: &Engine, s: &mut WindowStates) -> bool {
    let st = step_with_changes(e, s);
    mark_shown(e, s);
    match st {
        Some(st) => {
            s.seq.steps[s.seq_step] = st;
            true
        }
        None => false,
    }
}

/// Show step `s.seq_step` of the scene being edited on the lights (its values and effects, live), with every light the
/// scene uses selected, so the Fixture control panel shows their controls.
pub(super) fn load_step(e: &mut Engine, s: &mut WindowStates) {
    e.programmer.clear();
    e.fx.clear();
    if let Some(st) = s.seq.steps.get(s.seq_step) {
        let ids: HashSet<u32> = st.values.iter().map(|v| v.fixture).collect();
        for id in ids {
            let vals: Vec<(usize, u8)> =
                st.values.iter().filter(|v| v.fixture == id && v.mode != ChannelMode::Off).map(|v| (v.channel, v.value)).collect();
            e.set_channels(id, &vals);
        }
        e.fx = st.effects.clone();
    }
    let used: std::collections::BTreeSet<u32> = s
        .seq
        .steps
        .iter()
        .flat_map(|st| st.values.iter().map(|v| v.fixture).chain(st.effects.iter().flat_map(|fx| fx.fixtures.iter().copied())))
        .filter(|id| e.show.fixture(*id).is_some())
        .collect();
    if !used.is_empty() {
        e.selected = used;
    }
    mark_shown(e, s);
}

pub(super) fn upsert_seq(e: &mut Engine, s: &mut WindowStates) -> usize {
    if s.seq.name.trim().is_empty() {
        s.seq.name = e.show.free_scene_name("Sequence");
    }
    let i = match s.seq_index {
        Some(i) if i < e.show.sequences.len() => {
            e.show.sequences[i] = s.seq.clone();
            i
        }
        _ => {
            e.show.sequences.push(s.seq.clone());
            let i = e.show.sequences.len() - 1;
            s.seq_index = Some(i);
            i
        }
    };
    s.seq_saved = Some(s.seq.clone());
    i
}


fn set_role_all(e: &mut Engine, role: R, v: u8) {
    let t: Vec<(u32, usize)> = e.show.patch.iter().filter_map(|f| e.show.def_of(f).find(role).map(|c| (f.id, c))).collect();
    for (id, c) in t {
        e.set_channel(id, c, v);
    }
}

