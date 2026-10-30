//! The DMX engine: turns the show + runtime state into universes every tick.
//!
//! Layering (lowest → highest):
//!
//! 1. fixture defaults (startup values)
//! 2. cue playback – 20 sequence slots, LTP between them (latest started wins),
//!    per channel Off (transparent) / Snap / Fade
//! 2a. shows (timelines), the first started at the bottom
//! 2b. the Auto DJ (`autodj`, sound to light): a show to the music on the lights it plays
//! 3. programmable override buttons (first step of their sequence)
//! 4. programmer = manual override values from sliders / remote
//!    (buttons win instead when "highest priority" is set)
//! 5. external override values + mask (SendMessage function 2/3)
//! 5b. super overrides (`super_override`): every light at once, whatever plays underneath (not in the look)
//! 6. master intensity on every light (dimmers, else the colour mix, else a shutter closes below half), unless
//!    "ignore master"
//! 7. group blackout / blackout (unless "ignore blackout")
//! 8. inverse / swap pan-tilt, disabled fixtures
//! 9. external output values + mask (SendMessage function 1/4)
//! 10. freeze holds the last frame

use crate::autodj::AutoDj;
use crate::effects::Effect;
use crate::fixture::{ChannelRole, PatchedFixture};
use crate::music::{Hearing, Heard, WaveCol};
use crate::wave::{LightAt, Mark, Wave};
use crate::super_override::SuperOverride;
use crate::sequence::{flags, ChannelMode, Repeat, Step};
use crate::show::Show;
use crate::timeline::{scene_at, step_at};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Default)]
pub struct Playback {
    pub running: bool,
    pub step: usize,
    /// Seconds spent in the current step (already scaled by speed).
    pub elapsed: f64,
    /// Value each Fade channel started from when the step began.
    from: BTreeMap<usize, u8>,
    /// Ordering for LTP between playbacks.
    pub serial: u64,
    pub forward: bool,
    pub loops: u32,
    /// Seconds since it started, at its speed (the time its steps' effects run on).
    pub played: f64,
    /// Real seconds since it started (for a scene that plays for a set time).
    pub secs: f64,
    /// The scene it plays when that isn't the one the cue gives the slot: a scene tapped in Live, the scene set to
    /// come after another ("then"), a submaster's, "Try it". The cue the user made is never changed by playing.
    pub playing: Option<usize>,
}

/// A show (timeline) playing: which one, where in it (seconds) and whether it is moving.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ShowPlay {
    pub index: usize,
    pub pos: f64,
    pub running: bool,
    /// Whole rounds played and seconds played altogether (for `Repeat`).
    pub rounds: u32,
    pub played: f64,
}

#[derive(Debug, Clone, Default)]
pub struct ButtonState {
    pub active: bool,
    pub serial: u64,
}

pub struct Engine {
    pub show: Show,
    pub programmer: BTreeMap<usize, u8>,
    pub playbacks: Vec<Playback>,
    pub buttons: Vec<ButtonState>,
    pub selected: BTreeSet<u32>,
    /// A head being lined up with the room (the remote's wizard) and until when (the clock): its keep-out areas don't
    /// hold it back, so it can be pointed at the wall it is up against. Never saved.
    pub lining_up: Option<(u32, f64)>,
    pub master: u8,
    /// Master fade target (Fade In / Fade Out buttons) and rate per second.
    master_ramp: Option<(f64, f64)>,
    master_f: f64,
    pub master_speed: u8,
    pub blackout: bool,
    pub freeze: bool,
    pub favorite_on: bool,
    pub buttons_highest_priority: bool,
    pub group_blackout: HashSet<usize>,
    pub fog: bool,
    /// Submaster fader per cue slot (HTP intensity scale, 255 = full).
    pub slot_intensity: Vec<u8>,
    /// SendMessage function 2/3: external override values + mask (1 = apply).
    pub ext_override: Vec<u8>,
    pub ext_override_mask: Vec<bool>,
    /// SendMessage function 1/4: external output values + mask (1 = discard ours).
    pub ext_output: Vec<u8>,
    pub ext_output_mask: Vec<bool>,
    serial: u64,
    rng: u64,
    playback_values: Vec<Option<u8>>,
    output: Vec<u8>,
    /// Pan / tilt slots a light's Inverse Pan / Tilt or Swap Pan/Tilt turned round, with the value they had before
    /// (`as_set`).
    unflipped: Vec<(usize, u8)>,
    /// What the layers set before live effects and per-fixture processing (master, blackout, invert, keep-out areas,
    /// fog, tests): the values a channel "has" when it is recorded or nudged.
    look: Vec<u8>,
    tap_times: Vec<f64>,
    clock: f64,
    // ---- listening and the Auto DJ
    /// What the listener hears (`sound::SoundService` keeps it up to date), what it listens to (None: not listening)
    /// and when it last said.
    pub hearing: Hearing,
    pub listening: Option<String>,
    heard_at: f64,
    /// Beats heard (or tapped) so far, and when the last one was.
    pub beat_count: u64,
    last_beat: f64,
    /// The Auto DJ: MothDMX's sound to light (live only; its settings are `show.autodj`).
    pub autodj: AutoDj,
    /// The last minute of sound and light (the Auto DJ's timeline), and the look / song last marked in it.
    pub wave: Wave,
    wave_look: Option<(f64, u64)>,
    wave_kept: Option<usize>,
    wave_song: Option<String>,
    // ---- Submasters (submaster n drives cue slot n: submaster 1 goes with the 1st sequence)
    pub sub_pos: Vec<usize>,
    /// Slots started from a submaster combine intensity HTP instead of LTP.
    pub slot_htp: Vec<bool>,
    /// Submaster grand master (yellow fader in the Submaster window).
    pub sub_grand: u8,
    pub sub_page: usize,
    /// Raw test values (absolute slot -> value) from the Fixture Creator.
    /// Applied on top of everything, ignoring master, blackout and freeze.
    pub test_values: BTreeMap<usize, u8>,
    // ---- Cuelist buttons
    pub active_cuelist: Option<usize>,
    pub cuelist_page: usize,
    /// The shows (timelines) playing or paused, the first started at the bottom: a later one wins where two set
    /// the same channel.
    pub show_plays: Vec<ShowPlay>,
    /// Starting a show (`start_show`) plays it on top of the others instead of stopping the shows on the same lights.
    pub layer_shows: bool,
    /// Effects running live on lights while a look is being made (above the programmer's values); "Add as new
    /// step" records them (`capture_step`).
    pub fx: Vec<Effect>,
    /// Where each moving head really points: its motors follow the output at their own speed (`motion`), so the
    /// previews show a head swinging over instead of jumping. Nothing is sent from here.
    pub heads: HashMap<u32, crate::motion::Head>,
    /// Super overrides: every light at once, on top of everything (live only, never saved).
    pub super_override: SuperOverride,
}

fn lerp(a: u8, b: u8, t: f64) -> u8 {
    (a as f64 + (b as f64 - a as f64) * t.clamp(0.0, 1.0)).round() as u8
}

/// Speed sliders: 128 = 100 %, 255 ≈ 400 %, 0 ≈ 25 %.
pub fn speed_factor(v: u8) -> f64 {
    2f64.powf((v as f64 - 128.0) / 64.0)
}

impl Engine {
    pub fn new(mut show: Show) -> Self {
        // lasers copied from a library file that names their colour channels wrongly (`colours_from_presets`)
        for d in show.library.iter_mut() {
            d.colours_from_presets();
        }
        show.snap_switch_channels();
        show.walls_from_old_setting();
        let slots = show.settings.universes * 512;
        let mut e = Self {
            programmer: BTreeMap::new(),
            playbacks: vec![Playback::default(); show.cue.slots.len()],
            buttons: vec![ButtonState::default(); show.buttons.len()],
            selected: BTreeSet::new(),
            lining_up: None,
            master: 255,
            master_ramp: None,
            master_f: 255.0,
            master_speed: 128,
            blackout: false,
            freeze: false,
            favorite_on: false,
            buttons_highest_priority: false,
            group_blackout: HashSet::new(),
            fog: false,
            slot_intensity: Vec::new(),
            ext_override: vec![0; slots],
            ext_override_mask: vec![false; slots],
            ext_output: vec![0; slots],
            ext_output_mask: vec![false; slots],
            serial: 0,
            rng: 0x9E37_79B9_7F4A_7C15,
            playback_values: vec![None; slots],
            output: vec![0; slots],
            unflipped: Vec::new(),
            look: vec![0; slots],
            tap_times: Vec::new(),
            clock: 0.0,
            hearing: Hearing::default(),
            listening: None,
            heard_at: f64::NEG_INFINITY,
            beat_count: 0,
            last_beat: 0.0,
            autodj: AutoDj::default(),
            wave: Wave::default(),
            wave_look: None,
            wave_kept: None,
            wave_song: None,
            sub_pos: Vec::new(),
            slot_htp: Vec::new(),
            sub_grand: 255,
            sub_page: 0,
            active_cuelist: None,
            cuelist_page: 0,
            show_plays: Vec::new(),
            layer_shows: false,
            fx: Vec::new(),
            test_values: BTreeMap::new(),
            heads: HashMap::new(),
            super_override: SuperOverride::default(),
            show,
        };
        e.resize();
        e
    }

    /// Call after the show structure (universes, cue slots, buttons) changed.
    pub fn resize(&mut self) {
        let slots = self.show.settings.universes * 512;
        for v in [&mut self.ext_override, &mut self.ext_output, &mut self.output] {
            v.resize(slots, 0);
        }
        self.ext_override_mask.resize(slots, false);
        self.ext_output_mask.resize(slots, false);
        self.playback_values.resize(slots, None);
        self.playbacks.resize(self.show.cue.slots.len(), Playback::default());
        self.slot_intensity.resize(self.show.cue.slots.len(), 255);
        self.slot_htp.resize(self.show.cue.slots.len(), false);
        self.sub_pos.resize(self.show.cue.slots.len(), 0);
        if self.show.submasters.len() < self.show.cue.slots.len() {
            self.show.submasters.resize(self.show.cue.slots.len(), Vec::new());
        }
        self.buttons.resize(self.show.buttons.len(), ButtonState::default());
    }

    pub fn output(&self) -> &[u8] {
        &self.output
    }

    /// The value slot `s` is sent at as MothDMX means it: the output, with a light's Inverse Pan / Tilt and Swap
    /// Pan/Tilt undone (they only fix how the real light is wired). Read where a light points from this, never from
    /// `output`: the 3D views, pads and faders show where the light points in the room.
    pub fn as_set(&self, s: usize) -> u8 {
        match self.unflipped.iter().find(|u| u.0 == s) {
            Some(&(_, v)) => v,
            None => self.output.get(s).copied().unwrap_or(0),
        }
    }

    /// Every slot `as_set`.
    pub fn output_as_set(&self) -> Vec<u8> {
        (0..self.output.len()).map(|s| self.as_set(s)).collect()
    }

    pub fn universes(&self) -> Vec<[u8; 512]> {
        self.output
            .chunks(512)
            .map(|c| {
                let mut u = [0u8; 512];
                u[..c.len()].copy_from_slice(c);
                u
            })
            .collect()
    }

    fn next_serial(&mut self) -> u64 {
        self.serial += 1;
        self.serial
    }

    fn rand(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    // ------------------------------------------------------------------ programmer

    pub fn fixture_slot(&self, id: u32, ch: usize) -> Option<usize> {
        let f = self.show.fixture(id)?;
        (ch < self.show.def_of(f).channel_count()).then(|| f.slot(ch)).filter(|&s| s < self.output.len())
    }

    fn is_intensity(&self, id: u32, ch: usize) -> bool {
        self.show
            .fixture(id)
            .and_then(|f| self.show.def_of(f).channels.get(ch))
            .map(|c| c.role == ChannelRole::Intensity)
            .unwrap_or(false)
    }

    /// Output intensity of a fixture in percent (shown on each light's card).
    pub fn intensity_pct(&self, id: u32) -> u8 {
        let Some(f) = self.show.fixture(id) else { return 0 };
        let def = self.show.def_of(f);
        let v = match def.find(ChannelRole::Intensity) {
            Some(c) => self.output.get(f.slot(c)).copied().unwrap_or(0),
            None if def.has_rgb() => [ChannelRole::Red, ChannelRole::Green, ChannelRole::Blue]
                .iter()
                .filter_map(|r| def.find(*r))
                .map(|c| self.output.get(f.slot(c)).copied().unwrap_or(0))
                .max()
                .unwrap_or(0),
            None => 0,
        };
        ((v as u32 * 100 + 127) / 255) as u8
    }

    /// Approximate light colour of a fixture (for icons and the web UI).
    pub fn fixture_color(&self, id: u32) -> (u8, u8, u8) {
        self.fixture_color_with(id, |_| None)
    }

    /// The colour a fixture would show with some of its channels at other values: `value(channel)`, None = the
    /// live output. Previews of recorded steps use it.
    pub fn fixture_color_with(&self, id: u32, value: impl Fn(usize) -> Option<u8>) -> (u8, u8, u8) {
        let Some(f) = self.show.fixture(id) else { return (0, 0, 0) };
        let def = self.show.def_of(f);
        let out = |c: usize| value(c).unwrap_or_else(|| self.output.get(f.slot(c)).copied().unwrap_or(0));
        let get = |r: ChannelRole| def.find(r).map(out);
        let int = get(ChannelRole::Intensity).unwrap_or(255) as f32 / 255.0;
        let closed = match get(ChannelRole::Shutter) {
            Some(v) if def.shutter_values.is_some() => v == def.shutter().0,
            _ => false,
        };
        // an LED PAR showing one of its colour presets
        let preset = def.presets_mode().and_then(|(mc, p)| {
            let w = def.color_wheels.first()?;
            def.same_mode(mc, out(mc), p).then(|| def.wheel_colour(w, out(w.channel))).flatten()
        });
        let (r, g, b) = if let Some((r, g, b)) = preset {
            (r as f32, g as f32, b as f32)
        } else if def.has_rgb() {
            // white, amber and UV LEDs add to the mix
            let l = |r: ChannelRole| get(r).unwrap_or(0) as f32;
            let (w, a, u) = (l(ChannelRole::White).max(l(ChannelRole::White2)), l(ChannelRole::Amber), l(ChannelRole::Uv));
            (l(ChannelRole::Red) + w + a + u * 0.35, l(ChannelRole::Green) + w + a * 0.6, l(ChannelRole::Blue) + w + u * 0.6)
        } else if let (Some(c), Some(m), Some(y)) = (get(ChannelRole::Cyan), get(ChannelRole::Magenta), get(ChannelRole::Yellow)) {
            (255.0 - c as f32, 255.0 - m as f32, 255.0 - y as f32)
        } else {
            (255.0, 240.0, 200.0)
        };
        // a moving head's colour wheel: the lamp (or the CMY mix) shines through the slot's colour
        let wheel = def.color_wheels.first().filter(|_| preset.is_none() && def.presets_mode().is_none() && !def.has_rgb());
        let (r, g, b) = match wheel.and_then(|w| def.wheel_colour(w, out(w.channel))) {
            Some((wr, wg, wb)) => (r * wr as f32 / 255.0, g * wg as f32 / 255.0, b * wb as f32 / 255.0),
            None => (r, g, b),
        };
        let k = if closed { 0.0 } else { int };
        let c = |v: f32| (v.min(255.0) * k) as u8;
        (c(r), c(g), c(b))
    }

    /// Set a colour on the selected fixtures (RGB, or CMY = 255 - RGB).
    pub fn set_color_selected(&mut self, r: u8, g: u8, b: u8) {
        let ids: Vec<u32> = self.selected.iter().copied().collect();
        for id in ids {
            let Some(f) = self.show.fixture(id) else { continue };
            let def = self.show.def_of(f).clone();
            let mut set = |role: ChannelRole, v: u8| {
                if let Some(c) = def.find(role) {
                    self.set_channel(id, c, v);
                }
            };
            if def.has_rgb() {
                set(ChannelRole::Red, r);
                set(ChannelRole::Green, g);
                set(ChannelRole::Blue, b);
            } else {
                set(ChannelRole::Cyan, 255 - r);
                set(ChannelRole::Magenta, 255 - g);
                set(ChannelRole::Yellow, 255 - b);
            }
        }
    }

    /// SendMessage function 7 "Sequence go to step".
    pub fn goto_step(&mut self, slot: usize, step: usize) {
        if slot >= self.playbacks.len() {
            return;
        }
        let len = self.slot_len(slot);
        if len == 0 {
            return;
        }
        if !self.playbacks[slot].running {
            self.start_slot(slot);
        }
        self.playbacks[slot].step = step.min(len - 1);
        self.playbacks[slot].elapsed = 0.0;
        self.enter_step(slot);
    }

    /// SendMessage function 5 "Load sequence into cue": by sequence name (extension ignored).
    pub fn load_sequence_named(&mut self, slot: usize, name: &str) -> bool {
        let stem = std::path::Path::new(name.trim()).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        let Some(idx) = self.show.sequences.iter().position(|q| q.name.to_lowercase() == stem) else { return false };
        if slot >= self.show.cue.slots.len() {
            return false;
        }
        self.stop_slot(slot);
        self.show.cue.slots[slot].sequence = Some(idx);
        true
    }

    pub fn clock(&self) -> f64 {
        self.clock
    }

    /// Progress (0..1) of the current step of a running slot.
    pub fn step_progress(&self, slot: usize) -> f32 {
        let Some(p) = self.playbacks.get(slot).filter(|p| p.running) else { return 0.0 };
        let Some(st) = self.slot_scene(slot).and_then(|q| self.show.sequences.get(q)).and_then(|q| q.steps.get(p.step)) else {
            return 0.0;
        };
        (p.elapsed * 1000.0 / st.scene_ms.max(1) as f64).clamp(0.0, 1.0) as f32
    }

    /// Give lights new places on the DMX line (`(id, universe, start address)`). The values set on them now go with
    /// them (the programmer is kept by DMX channel), so nothing jumps onto the lights that take their old channels.
    pub fn readdress(&mut self, moves: &[(u32, usize, u16)]) {
        let mut carried = Vec::new();
        for &(id, ..) in moves {
            let Some(f) = self.show.fixture(id) else { continue };
            for c in 0..self.show.def_of(f).channel_count() {
                if let Some(v) = self.programmer.remove(&f.slot(c)) {
                    carried.push((id, c, v));
                }
            }
        }
        for &(id, universe, address) in moves {
            if let Some(f) = self.show.patch.iter_mut().find(|f| f.id == id) {
                f.universe = universe;
                f.address = address.max(1);
            }
        }
        for (id, c, v) in carried {
            if let Some(s) = self.fixture_slot(id, c) {
                self.programmer.insert(s, v);
            }
        }
    }

    pub fn set_channel(&mut self, id: u32, ch: usize, value: u8) {
        if let Some(s) = self.fixture_slot(id, ch) {
            self.programmer.insert(s, value);
            self.follow_mode(id, ch);
        }
    }

    /// Several values for one fixture at once (a macro, pasted values, a recorded step). A value given for the mode
    /// channel stays as given; `set_channel` alone would move it when a later preset or colour value follows.
    pub fn set_channels(&mut self, id: u32, values: &[(usize, u8)]) {
        for &(c, v) in values {
            self.set_channel(id, c, v);
        }
        for &(c, v) in values {
            if let Some(s) = self.fixture_slot(id, c) {
                self.programmer.insert(s, v);
            }
        }
    }

    /// A step recorded from the programmer (transparent) or from every channel of the selected fixtures (static).
    /// Mode and colour preset channels snap. A fixture with a mode channel whose colours are recorded gets its
    /// mode too, so the step shows those colours even when another sequence left it in a preset or program.
    pub fn capture_step(&self, transparent: bool, scene_ms: u32, fade_ms: u32) -> Step {
        let mut st = Step { scene_ms, fade_ms, effects: self.fx.clone(), ..Default::default() };
        for f in &self.show.patch {
            let def = self.show.def_of(f);
            let mode = |c: usize| if def.snaps(c) { ChannelMode::Snap } else { ChannelMode::Fade };
            let out = |s: usize| self.look.get(s).copied().unwrap_or(0);
            let mut colours = false;
            for c in 0..def.channel_count() {
                let s = f.slot(c);
                let v = match self.programmer.get(&s) {
                    Some(v) => *v,
                    None if !transparent && self.selected.contains(&f.id) => out(s),
                    None => continue,
                };
                st.set(f.id, c, v, mode(c));
                colours |= def.channels[c].role.is_color_mix();
            }
            if let Some(m) = def.mode_channel.filter(|m| colours && m.channel < def.channel_count()) {
                if st.get(f.id, m.channel).is_none() {
                    st.set(f.id, m.channel, out(f.slot(m.channel)), ChannelMode::Snap);
                }
            }
        }
        st
    }

    /// LED PARs with a mode channel: after channel `ch` was set, put the mode channel where it has to be.
    /// A colour preset needs "static colour"; mixing red/green/blue/white takes it back to colour mixing
    /// (the mode channel's default).
    fn follow_mode(&mut self, id: u32, ch: usize) {
        let Some(f) = self.show.fixture(id) else { return };
        let def = self.show.def_of(f);
        let Some((mc, presets)) = def.presets_mode() else { return };
        let Some(ms) = self.fixture_slot(id, mc).filter(|_| ch != mc) else { return };
        let v = if def.color_wheels.first().map(|w| w.channel) == Some(ch) {
            presets
        } else if def.channels.get(ch).map(|c| c.role.is_color_mix()).unwrap_or(false) {
            let cur = self.programmer.get(&ms).copied().unwrap_or(self.look[ms]);
            if !def.same_mode(mc, cur, presets) {
                return;
            }
            def.channels[mc].default
        } else {
            return;
        };
        self.programmer.insert(ms, v);
    }

    /// Strobe of a fixture: its strobe channel, or for LED PARs that strobe through their mode channel, the
    /// speed while the mode is "strobe" (0 when it isn't strobing). None when it can't strobe.
    pub fn strobe_value(&self, id: u32) -> Option<u8> {
        let f = self.show.fixture(id)?;
        let def = self.show.def_of(f);
        let get = |c: usize| self.fixture_slot(id, c).map(|s| self.programmer.get(&s).copied().unwrap_or(self.look[s]));
        if let Some(c) = def.find(ChannelRole::Strobe) {
            return get(c);
        }
        let (mc, strobe, speed) = def.mode_strobe()?;
        Some(if def.same_mode(mc, get(mc)?, strobe) { speed.and_then(get).unwrap_or(255).max(1) } else { 0 })
    }

    pub fn programmer_value(&self, id: u32, ch: usize) -> Option<u8> {
        self.fixture_slot(id, ch).and_then(|s| self.programmer.get(&s).copied())
    }

    /// Set the channel with `role` on every selected fixture ("Faders" codes 124-144).
    /// Fixtures that strobe through their mode channel get Strobe as: 0 = off (colour mixing), else strobe at
    /// that speed.
    pub fn set_role_selected(&mut self, role: ChannelRole, value: u8) {
        let mut sets: Vec<(u32, usize, u8)> = Vec::new();
        for &id in &self.selected {
            let Some(f) = self.show.fixture(id) else { continue };
            let def = self.show.def_of(f);
            if let Some(ch) = def.find(role) {
                sets.push((id, ch, value));
            } else if let Some((mc, strobe, speed)) = def.mode_strobe().filter(|_| role == ChannelRole::Strobe) {
                if value == 0 {
                    sets.push((id, mc, def.channels[mc].default));
                } else {
                    sets.push((id, mc, strobe));
                    sets.extend(speed.map(|sp| (id, sp, value)));
                }
            }
        }
        for (id, ch, v) in sets {
            self.set_channel(id, ch, v);
        }
    }

    pub fn nudge_role_selected(&mut self, role: ChannelRole, delta: i32) {
        let targets: Vec<(u32, usize)> = self
            .selected
            .iter()
            .filter_map(|id| {
                let f = self.show.fixture(*id)?;
                Some((*id, self.show.def_of(f).find(role)?))
            })
            .collect();
        for (id, ch) in targets {
            let Some(s) = self.fixture_slot(id, ch) else { continue };
            let cur = self.programmer.get(&s).copied().unwrap_or(self.look[s]) as i32;
            self.set_channel(id, ch, (cur + delta).clamp(0, 255) as u8);
        }
    }

    /// Step through a wheel (Next/Previous gobo/colour, codes 16-19, 177-180).
    pub fn step_wheel_selected(&mut self, gobo: bool, wheel: usize, dir: i32) {
        let mut sets = Vec::new();
        for id in &self.selected {
            let Some(f) = self.show.fixture(*id) else { continue };
            let def = self.show.def_of(f);
            let wheels = if gobo { &def.gobo_wheels } else { &def.color_wheels };
            let Some(w) = wheels.get(wheel) else { continue };
            if w.slots.is_empty() {
                continue;
            }
            let Some(s) = self.fixture_slot(*id, w.channel) else { continue };
            let cur = self.programmer.get(&s).copied().unwrap_or(self.look[s]);
            let idx = w.slots.iter().position(|x| x.value == cur).unwrap_or(0) as i32;
            let n = w.slots.len() as i32;
            sets.push((*id, w.channel, w.slots[((idx + dir).rem_euclid(n)) as usize].value));
        }
        for (id, ch, v) in sets {
            self.set_channel(id, ch, v);
        }
    }

    /// "Locate selected fixtures": shutter open, full intensity, open gobo, white, pan/tilt centre.
    pub fn locate_selected(&mut self) {
        let ids: Vec<u32> = self.selected.iter().copied().collect();
        for id in ids {
            let Some(f) = self.show.fixture(id).cloned() else { continue };
            let def = self.show.def_of(&f).clone();
            for (i, c) in def.channels.iter().enumerate() {
                let v = match c.role {
                    ChannelRole::Intensity => Some(255),
                    ChannelRole::Shutter => Some(def.shutter().1),
                    ChannelRole::Pan | ChannelRole::Tilt => Some(128),
                    ChannelRole::PanFine | ChannelRole::TiltFine => Some(0),
                    ChannelRole::Red | ChannelRole::Green | ChannelRole::Blue | ChannelRole::White => Some(255),
                    ChannelRole::Gobo1 | ChannelRole::Color1 => Some(0),
                    _ => c.locate,
                };
                if let Some(v) = v {
                    self.programmer.insert(f.slot(i), v);
                }
            }
            // LED PARs with a mode channel: back to colour mixing so the white shows
            if let Some(m) = def.mode_channel.filter(|m| m.channel < def.channel_count()) {
                self.programmer.insert(f.slot(m.channel), def.channels[m.channel].default);
            }
        }
    }

    /// Moving heads the user's own values hold in place (pan / tilt set from the panel, the pad or the 3D stage):
    /// nothing below the programmer (scenes, shows, the Auto DJ) can move them until they are let go.
    pub fn held_heads(&self) -> Vec<u32> {
        self.show
            .patch
            .iter()
            .filter(|f| {
                let d = self.show.def_of(f);
                d.channels.iter().enumerate().any(|(c, ch)| {
                    matches!(ch.role, ChannelRole::Pan | ChannelRole::PanFine | ChannelRole::Tilt | ChannelRole::TiltFine)
                        && self.programmer.contains_key(&f.slot(c))
                })
            })
            .map(|f| f.id)
            .collect()
    }

    /// Let go of the user's pan / tilt values on lights `ids` (their other values stay).
    pub fn release_aim(&mut self, ids: &[u32]) {
        let slots: Vec<usize> = ids
            .iter()
            .filter_map(|id| self.show.fixture(*id))
            .flat_map(|f| {
                let d = self.show.def_of(f);
                d.channels
                    .iter()
                    .enumerate()
                    .filter(|(_, ch)| matches!(ch.role, ChannelRole::Pan | ChannelRole::PanFine | ChannelRole::Tilt | ChannelRole::TiltFine))
                    .map(|(c, _)| f.slot(c))
                    .collect::<Vec<_>>()
            })
            .collect();
        for s in slots {
            self.programmer.remove(&s);
        }
    }

    pub fn release_selected(&mut self) {
        let slots: Vec<usize> = self
            .selected
            .iter()
            .filter_map(|id| self.show.fixture(*id))
            .flat_map(|f| (0..self.show.def_of(f).channel_count()).map(move |c| f.slot(c)))
            .collect();
        for s in slots {
            self.programmer.remove(&s);
        }
        let sel = self.selected.clone();
        for fx in &mut self.fx {
            fx.fixtures.retain(|id| !sel.contains(id));
        }
        self.fx.retain(|fx| !fx.fixtures.is_empty());
    }

    /// The selected lights were turned off by hand (Off, shutter closed): they leave their brightness and colour
    /// effects, which would light them again; movement effects go on.
    pub fn stop_light_fx_selected(&mut self) {
        let sel = self.selected.clone();
        for fx in &mut self.fx {
            if fx.kind.group() != crate::effects::FxGroup::Movement {
                fx.fixtures.retain(|id| !sel.contains(id));
            }
        }
        self.fx.retain(|fx| !fx.fixtures.is_empty());
    }

    /// Run effect `fx` live on its lights. They leave the effect of the same group (brightness, colour or movement)
    /// they were in: one of each per light.
    pub fn set_fx(&mut self, fx: Effect) {
        crate::effects::add_effect(&mut self.fx, fx);
    }

    /// Favorite on or off (toolbar, code 1, web): on puts the saved favorite look (Edit → Save as favorite) into the
    /// user's values.
    pub fn set_favorite(&mut self, on: bool) {
        self.favorite_on = on;
        if on {
            if let Some(f) = self.show.favorite.clone() {
                for (s, v) in f.iter().enumerate().filter(|(_, v)| **v != 0) {
                    self.programmer.insert(s, *v);
                }
            }
        }
    }

    /// Super overrides or the blackout are on: the lights aren't showing what plays underneath.
    pub fn super_on(&self) -> bool {
        self.blackout || self.super_override.active()
    }

    /// Let go of every super override and the blackout: the lights go straight back to what plays underneath.
    pub fn release_super(&mut self) {
        self.super_override.release();
        self.blackout = false;
    }

    /// A colour picked on a rig where nothing plays: the lights are dark, so turn them all on too ("All on"). True when
    /// it did, so the screen can say so.
    pub fn super_light_up(&mut self) -> bool {
        let dark = !self.anything_playing() && self.super_override.level.is_none();
        if dark {
            self.super_override.level = Some(255);
        }
        dark
    }

    /// Something drives the lights: a show, a scene, the Auto DJ, an override button, or the user's own values or effects.
    pub fn anything_playing(&self) -> bool {
        !self.show_plays.is_empty()
            || self.playbacks.iter().any(|p| p.running)
            || self.buttons.iter().any(|b| b.active)
            || !self.programmer.is_empty()
            || !self.fx.is_empty()
            || self.autodj.playing()
    }

    /// "Release all" (code 24): drop every manual override.
    pub fn release_all(&mut self) {
        self.programmer.clear();
        self.fx.clear();
        self.ext_override_mask.iter_mut().for_each(|m| *m = false);
    }

    // ------------------------------------------------------------------ selection

    pub fn select_group(&mut self, g: usize) {
        if let Some(gr) = self.show.groups.get(g) {
            self.selected = gr.fixtures.iter().copied().collect();
        }
    }

    pub fn toggle_all(&mut self) {
        if self.selected.len() == self.show.patch.len() {
            self.selected.clear();
        } else {
            self.selected = self.show.patch.iter().map(|f| f.id).collect();
        }
    }

    pub fn select_step(&mut self, dir: i32) {
        let ids: Vec<u32> = self.show.patch.iter().map(|f| f.id).collect();
        if ids.is_empty() {
            return;
        }
        let cur = self.selected.iter().next().and_then(|s| ids.iter().position(|i| i == s));
        let next = match cur {
            Some(i) => (i as i32 + dir).rem_euclid(ids.len() as i32) as usize,
            None => 0,
        };
        self.selected = [ids[next]].into_iter().collect();
    }

    pub fn select_parity(&mut self, even: bool) {
        self.selected =
            self.show.patch.iter().enumerate().filter(|(i, _)| (i % 2 == 1) == even).map(|(_, f)| f.id).collect();
    }

    // ------------------------------------------------------------------ playback

    /// The scene slot `i` plays (or would play): what it was given to play, else the cue's.
    pub fn slot_scene(&self, i: usize) -> Option<usize> {
        self.playbacks.get(i).and_then(|p| p.playing).or_else(|| self.show.cue.slots.get(i)?.sequence)
    }

    /// Start cue slot `i` with the scene the cue gives it.
    pub fn start_slot(&mut self, i: usize) {
        if let Some(p) = self.playbacks.get_mut(i) {
            p.playing = None;
        }
        self.run_slot(i);
    }

    /// Play scene `seq` in slot `i` without changing the cue.
    pub fn play_in_slot(&mut self, i: usize, seq: usize) {
        if let Some(p) = self.playbacks.get_mut(i) {
            p.playing = (self.show.cue.slots[i].sequence != Some(seq)).then_some(seq);
        }
        self.run_slot(i);
    }

    fn run_slot(&mut self, i: usize) {
        if i >= self.playbacks.len() || self.slot_scene(i).is_none() {
            return;
        }
        let opts = self.show.cue.slots[i].options;
        if opts.has(flags::RELEASE_ALL) {
            for p in self.playbacks.iter_mut() {
                p.running = false;
            }
        }
        let serial = self.next_serial();
        let len = self.slot_len(i);
        if let Some(h) = self.slot_htp.get_mut(i) {
            *h = false;
        }
        let p = &mut self.playbacks[i];
        p.running = true;
        p.forward = !opts.has(flags::REVERSE);
        p.step = if p.forward { 0 } else { len.saturating_sub(1) };
        p.elapsed = 0.0;
        p.serial = serial;
        p.loops = 0;
        p.played = 0.0;
        p.secs = 0.0;
        self.enter_step(i);
    }

    /// A scene in slot `i` has played as often as it should: the scene set to come after it plays in the slot, or
    /// the slot stops.
    fn finish_slot(&mut self, i: usize) {
        let next = self.slot_scene(i).and_then(|q| self.show.sequences.get(q)).and_then(|q| q.then);
        match next.filter(|&q| q < self.show.sequences.len()) {
            // already playing somewhere else: it goes on there
            Some(q) if self.scene_slot(q).is_some_and(|k| k != i) => self.stop_slot(i),
            Some(q) => self.play_in_slot(i, q),
            None => self.stop_slot(i),
        }
    }

    pub fn stop_slot(&mut self, i: usize) {
        if let Some(p) = self.playbacks.get_mut(i) {
            p.running = false;
            p.playing = None;
        }
    }

    /// Stop scene `seq` wherever it plays. Returns how many slots were playing it.
    pub fn stop_scene(&mut self, seq: usize) -> usize {
        let slots: Vec<usize> = (0..self.playbacks.len()).filter(|&i| self.playbacks[i].running && self.slot_scene(i) == Some(seq)).collect();
        for &i in &slots {
            self.stop_slot(i);
        }
        slots.len()
    }

    pub fn toggle_slot(&mut self, i: usize) {
        if self.playbacks.get(i).map(|p| p.running).unwrap_or(false) {
            self.stop_slot(i)
        } else {
            self.start_slot(i)
        }
    }

    pub fn stop_all(&mut self) {
        for p in self.playbacks.iter_mut() {
            p.running = false;
        }
    }

    fn slot_len(&self, i: usize) -> usize {
        self.slot_scene(i).and_then(|s| self.show.sequences.get(s)).map(|s| s.steps.len()).unwrap_or(0)
    }

    /// Snapshot fade start values from what the playback layer currently outputs.
    fn enter_step(&mut self, i: usize) {
        let Some(seq) = self.slot_scene(i).and_then(|s| self.show.sequences.get(s)) else { return };
        let Some(step) = seq.steps.get(self.playbacks[i].step) else { return };
        let mut from = BTreeMap::new();
        for v in &step.values {
            if v.mode == ChannelMode::Fade {
                if let Some(s) = self.fixture_slot(v.fixture, v.channel) {
                    from.insert(s, self.playback_values[s].unwrap_or(self.output[s]));
                }
            }
        }
        self.playbacks[i].from = from;
    }

    /// Advance every running sequence by one step ("Manual trigger", code 207).
    pub fn manual_trigger(&mut self) {
        for i in 0..self.playbacks.len() {
            if self.playbacks[i].running {
                self.advance(i);
            }
        }
    }

    fn advance(&mut self, i: usize) {
        let len = self.slot_len(i);
        if len == 0 {
            self.playbacks[i].running = false;
            return;
        }
        let opts = self.show.cue.slots[i].options;
        // the scene's own repeat wins; "forever" leaves it to the slot's Loop option
        let repeat = self.slot_scene(i).and_then(|q| self.show.sequences.get(q)).map(|q| q.repeat).unwrap_or_default();
        let again = |loops: u32| if repeat == Repeat::Forever { opts.has(flags::LOOP) } else { repeat.again(loops) };
        let rnd = self.rand() as usize;
        let p = &mut self.playbacks[i];
        p.elapsed = 0.0;
        if opts.has(flags::RANDOM) {
            p.step = rnd % len;
        } else if p.forward {
            if p.step + 1 >= len {
                p.loops += 1;
                if again(p.loops) {
                    p.step = 0;
                } else {
                    self.finish_slot(i);
                    return;
                }
            } else {
                p.step += 1;
            }
        } else if p.step == 0 {
            p.loops += 1;
            if again(p.loops) {
                p.step = len - 1;
            } else {
                self.finish_slot(i);
                return;
            }
        } else {
            p.step -= 1;
        }
        self.enter_step(i);
    }

    // ------------------------------------------------------------------ shows (timelines)

    /// Show `i` while it plays or is paused.
    pub fn show_state(&self, i: usize) -> Option<ShowPlay> {
        self.show_plays.iter().find(|p| p.index == i).copied()
    }

    /// Play show `i` from `from` seconds, alongside the shows already playing (on top of them). A paused show
    /// carries on from `from`.
    pub fn play_show(&mut self, i: usize, from: f64) {
        if i >= self.show.timelines.len() {
            return;
        }
        match self.show_plays.iter_mut().find(|p| p.index == i) {
            Some(p) => {
                // from the start: a new run (its rounds and time count again)
                if from <= 0.0 {
                    *p = ShowPlay { index: i, ..Default::default() };
                }
                p.pos = from.max(0.0);
                p.running = true;
            }
            None => self.show_plays.push(ShowPlay { index: i, pos: from.max(0.0), running: true, ..Default::default() }),
        }
    }

    /// Start show `i` from `from` seconds the way the user chose: instead of the shows on the same lights
    /// (`swap_show`), or on top of everything (`layer_shows`).
    pub fn start_show(&mut self, i: usize, from: f64) {
        if self.layer_shows {
            self.play_show(i, from);
        } else {
            self.swap_show(i, from);
        }
    }

    /// Play show `i` instead of the playing shows that use any of the same lights (they stop); shows on other
    /// lights carry on.
    pub fn swap_show(&mut self, i: usize, from: f64) {
        for k in self.shows_sharing(i) {
            self.stop_show(k);
        }
        self.play_show(i, from);
    }

    /// The other shows playing or paused that use any of the lights show `i` uses.
    pub fn shows_sharing(&self, i: usize) -> Vec<usize> {
        let mine = self.show.show_fixtures(i);
        self.show_plays.iter().map(|p| p.index).filter(|&k| k != i && !self.show.show_fixtures(k).is_disjoint(&mine)).collect()
    }

    /// Stop moving but keep the look where show `i` is.
    pub fn pause_show(&mut self, i: usize) {
        if let Some(p) = self.show_plays.iter_mut().find(|p| p.index == i) {
            p.running = false;
        }
    }

    /// Stop show `i`: its scenes let go.
    pub fn stop_show(&mut self, i: usize) {
        self.show_plays.retain(|p| p.index != i);
    }

    pub fn stop_shows(&mut self) {
        self.show_plays.clear();
    }

    /// Jump to `pos` seconds in show `i` when it is playing or paused (it keeps doing that). A show that isn't playing
    /// is left alone: it would take the lights from the shows that are (the Shows tab keeps where it will start).
    pub fn seek_show(&mut self, i: usize, pos: f64) {
        if let Some(p) = self.show_plays.iter_mut().find(|p| p.index == i) {
            p.pos = pos.max(0.0);
        }
    }

    /// Show at `k` in `show_plays` has played as often as it should: the show set to come after it takes its place,
    /// or it stops.
    fn finish_show(&mut self, k: usize) {
        let next = self.show.timelines.get(self.show_plays[k].index).and_then(|t| t.then).filter(|&j| j < self.show.timelines.len());
        match next {
            Some(j) => {
                let cur = self.show_plays[k].index;
                // like starting it: unless shows play on top of each other, the shows on its lights stop
                let replaced = if self.layer_shows { Vec::new() } else { self.shows_sharing(j) };
                self.show_plays[k] = ShowPlay { index: j, running: true, ..Default::default() };
                // a show is in the list once: an older copy of the next one goes
                let plays = std::mem::take(&mut self.show_plays);
                self.show_plays = plays
                    .into_iter()
                    .enumerate()
                    .filter(|(n, p)| *n == k || (p.index != j && (p.index == cur || !replaced.contains(&p.index))))
                    .map(|(_, p)| p)
                    .collect();
            }
            None => {
                self.show_plays.remove(k);
            }
        }
    }

    /// Pan and tilt of fixture `id` now, 0..1 (the user's value, else what is sent; 16 bit with fine channels).
    pub fn pan_tilt(&self, id: u32) -> Option<(f32, f32)> {
        let f = self.show.fixture(id)?;
        let d = self.show.def_of(f);
        let v = |ch: Option<usize>| ch.and_then(|c| self.fixture_slot(id, c)).map(|s| self.programmer.get(&s).copied().unwrap_or(self.look[s]));
        let axis = |coarse: ChannelRole, fine: ChannelRole| v(d.find(coarse)).map(|hi| ((hi as u32) << 8 | v(d.find(fine)).unwrap_or(0) as u32) as f32 / 65535.0);
        let (p, t) = (axis(ChannelRole::Pan, ChannelRole::PanFine), axis(ChannelRole::Tilt, ChannelRole::TiltFine));
        (p.is_some() || t.is_some()).then(|| (p.unwrap_or(0.5), t.unwrap_or(0.5)))
    }

    /// Delete scene `i` everywhere (`Show::remove_sequence`); what was playing it stops.
    pub fn remove_scene(&mut self, i: usize) {
        for k in 0..self.playbacks.len() {
            if self.slot_scene(k) == Some(i) {
                self.stop_slot(k);
            }
            if let Some(q) = self.playbacks[k].playing.filter(|&q| q > i) {
                self.playbacks[k].playing = Some(q - 1);
            }
        }
        for (k, b) in self.buttons.iter_mut().enumerate() {
            if self.show.buttons.get(k).is_some_and(|x| x.sequence == Some(i)) {
                b.active = false;
            }
        }
        self.show.remove_sequence(i);
        // a kept moment the Auto DJ plays follows its scene, or stops with it
        if let Some(kp) = self.autodj.kept.as_mut() {
            if kp.scene == i {
                self.autodj.kept = None;
            } else if kp.scene > i {
                kp.scene -= 1;
            }
        }
        for (k, p) in self.sub_pos.iter_mut().enumerate() {
            let n = self.show.submasters.get(k).map(|l| l.len()).unwrap_or(0);
            *p = (*p).min(n.saturating_sub(1));
        }
    }

    /// Delete show (timeline) `i`; it stops if it was playing.
    pub fn remove_show(&mut self, i: usize) {
        if i >= self.show.timelines.len() {
            return;
        }
        self.show_plays.retain(|p| p.index != i);
        for p in &mut self.show_plays {
            if p.index > i {
                p.index -= 1;
            }
        }
        self.show.timelines.remove(i);
        for t in &mut self.show.timelines {
            t.show_removed(i);
        }
    }

    /// Scenes started on their own (Live tab): the cue slot playing scene `seq`, if one is.
    pub fn scene_slot(&self, seq: usize) -> Option<usize> {
        (0..self.playbacks.len()).find(|&i| self.playbacks[i].running && self.slot_scene(i) == Some(seq))
    }

    /// Play scene `seq` in a cue slot: the one it is already in, else the first free one (not slot 20, which
    /// "Try it" uses). Returns the slot, or None when the cue is full.
    pub fn play_scene(&mut self, seq: usize) -> Option<usize> {
        // where it plays already (it starts again), its own cue slot, a free slot, any slot that isn't playing; never
        // slot 20 (Try it). The cue isn't changed.
        let slots = &self.show.cue.slots;
        let n = slots.len().saturating_sub(1);
        let idle = |i: usize| !self.playbacks[i].running;
        let i = (0..n)
            .find(|&i| !idle(i) && self.slot_scene(i) == Some(seq))
            .or_else(|| (0..n).find(|&i| idle(i) && slots[i].sequence == Some(seq)))
            .or_else(|| (0..n).find(|&i| idle(i) && slots[i].sequence.is_none()))
            .or_else(|| (0..n).find(|&i| idle(i)))?;
        self.play_in_slot(i, seq);
        Some(i)
    }

    // ------------------------------------------------------------------ submasters

    fn sub_start(&mut self, i: usize) {
        let Some(&seq) = self.show.submasters.get(i).and_then(|l| l.get(self.sub_pos[i])) else { return };
        self.play_in_slot(i, seq);
        self.slot_htp[i] = true;
    }

    pub fn sub_run(&mut self, i: usize) {
        if i < self.sub_pos.len() {
            self.sub_start(i);
        }
    }

    pub fn sub_stop(&mut self, i: usize) {
        self.stop_slot(i);
    }

    pub fn sub_toggle(&mut self, i: usize) {
        if self.playbacks.get(i).map(|p| p.running).unwrap_or(false) {
            self.sub_stop(i)
        } else {
            self.sub_run(i)
        }
    }

    /// "Go": next sequence in the submaster's list.
    pub fn sub_go(&mut self, i: usize) {
        let n = self.show.submasters.get(i).map(|l| l.len()).unwrap_or(0);
        if n == 0 {
            return;
        }
        self.sub_pos[i] = (self.sub_pos[i] + 1) % n;
        self.sub_start(i);
    }

    /// "Back": previous sequence in the list.
    pub fn sub_back(&mut self, i: usize) {
        let n = self.show.submasters.get(i).map(|l| l.len()).unwrap_or(0);
        if n == 0 {
            return;
        }
        self.sub_pos[i] = (self.sub_pos[i] + n - 1) % n;
        self.sub_start(i);
    }

    /// "Submaster list change" (codes 595-614): pick a list entry with a 0-255 value.
    pub fn sub_select(&mut self, i: usize, v: u8) {
        let n = self.show.submasters.get(i).map(|l| l.len()).unwrap_or(0);
        if n == 0 {
            return;
        }
        let pos = (v as usize * n / 256).min(n - 1);
        if pos != self.sub_pos[i] {
            self.sub_pos[i] = pos;
            if self.playbacks[i].running {
                self.sub_start(i);
            }
        }
    }

    pub fn sub_level(&mut self, i: usize, v: u8) {
        if let Some(l) = self.slot_intensity.get_mut(i) {
            *l = v;
        }
    }

    /// "RUN": start every submaster that has a list.
    pub fn sub_run_all(&mut self) {
        for i in 0..self.sub_pos.len() {
            if self.show.submasters.get(i).map(|l| !l.is_empty()).unwrap_or(false) {
                self.sub_start(i);
            }
        }
    }

    // ------------------------------------------------------------------ cuelist buttons

    /// Store the current cue on cuelist button `idx`.
    pub fn store_cuelist(&mut self, idx: usize) {
        if self.show.cuelists.len() <= idx {
            self.show.cuelists.resize(idx + 1, None);
        }
        let mut c = self.show.cue.clone();
        if c.name.trim().is_empty() || c.name == "Cue 1" {
            c.name = format!("Cue {}", idx + 1);
        }
        self.show.cuelists[idx] = Some(c);
    }

    /// Load a stored cue into the cue window without starting it ("Fast cue switcher").
    pub fn load_cuelist(&mut self, idx: usize) -> bool {
        let Some(c) = self.show.cuelists.get(idx).cloned().flatten() else { return false };
        self.stop_all();
        self.show.cue = c;
        self.resize();
        true
    }

    /// Cuelist button (codes 272-287, 671-686): start the whole stored cue, or stop it when active.
    pub fn toggle_cuelist(&mut self, idx: usize) {
        if self.active_cuelist == Some(idx) {
            self.stop_all();
            self.active_cuelist = None;
            return;
        }
        if self.load_cuelist(idx) {
            for i in 0..self.show.cue.slots.len() {
                if self.show.cue.slots[i].sequence.is_some() {
                    self.start_slot(i);
                }
            }
            self.active_cuelist = Some(idx);
        }
    }

    // ------------------------------------------------------------------ listening and the Auto DJ

    /// What the listener hears now, listening to `source`.
    pub fn hear(&mut self, h: Hearing, source: &str) {
        self.hearing = h;
        if self.listening.as_deref() != Some(source) {
            self.listening = Some(source.to_string());
        }
        self.heard_at = self.clock;
    }

    /// Waveform slices the listener just made: into the timeline, with every light's colour and channels now (from
    /// `look`, so a kept moment never has master, blackout or a Super Override in it).
    pub fn hear_wave(&mut self, cols: &[WaveCol]) {
        if cols.is_empty() {
            return;
        }
        let lights: Vec<LightAt> = self
            .show
            .patch
            .iter()
            .map(|f| {
                let (r, g, b) = self.fixture_color(f.id);
                let n = self.show.def_of(f).channel_count();
                let values = (0..n).map(|c| self.look.get(f.slot(c)).copied().unwrap_or(0)).collect();
                LightAt { id: f.id, colour: [r, g, b], values }
            })
            .collect();
        self.wave.push(self.clock, cols, &lights);
    }

    /// Marks a new look or a new song of the Auto DJ in the timeline.
    fn mark_wave(&mut self) {
        if !self.autodj.playing() {
            self.wave_look = None;
            self.wave.trim(self.clock);
            return;
        }
        let look = &self.autodj.look;
        let key = (look.start, look.seed);
        if self.wave_look != Some(key) {
            self.wave_look = Some(key);
            let m = Mark::Look { name: look.name(), palette: look.palette.clone() };
            self.wave.mark(self.clock, m);
        }
        // a kept moment tapped: marked with its own name and colours
        let kept = self.autodj.kept.map(|k| k.scene);
        if kept != self.wave_kept {
            self.wave_kept = kept;
            if let Some(seq) = kept.and_then(|q| self.show.sequences.get(q)) {
                let mut palette: Vec<[u8; 3]> = Vec::new();
                if let Some(st) = seq.steps.first() {
                    for f in &self.show.patch {
                        let (r, g, b) = self.fixture_color_with(f.id, |c| st.get(f.id, c).map(|v| v.value));
                        if r.max(g).max(b) > 40 && !palette.contains(&[r, g, b]) && palette.len() < 3 {
                            palette.push([r, g, b]);
                        }
                    }
                }
                let m = Mark::Look { name: format!("Kept: {}", seq.name), palette };
                self.wave.mark(self.clock, m);
            }
        }
        // a typed song wins
        let song = match (&self.autodj.typed, &self.autodj.song) {
            (Some(t), _) => Some(t.label()),
            (None, Some(s)) if s.playing => Some(s.label()),
            _ => None,
        };
        if song != self.wave_song {
            if let Some(s) = &song {
                self.wave.mark(self.clock, Mark::Song(s.clone()));
            }
            self.wave_song = song;
        }
    }

    /// The listener stopped.
    pub fn stop_hearing(&mut self) {
        self.listening = None;
        self.hearing = Hearing::default();
    }

    /// Listening, and the listener said something in the last second.
    pub fn hearing_live(&self) -> bool {
        self.listening.is_some() && self.clock - self.heard_at < 1.0
    }

    /// Scenes set to follow the beat (cue slots flagged "react to sound") step on the beats heard while there is music;
    /// otherwise on their own timing.
    fn beat_driven(&self) -> bool {
        self.hearing_live() && self.hearing.heard == Heard::Music
    }

    /// A beat from the listener (`bar_beat`: where it is in its bar, when known): scenes set to follow the beat step on,
    /// and the Auto DJ's beat clock follows it.
    pub fn music_beat(&mut self, bar_beat: Option<u8>) {
        self.last_beat = self.clock;
        self.beat_count += 1;
        if self.beat_driven() {
            self.step_to_beat();
        }
        self.autodj.beat(bar_beat);
    }

    fn step_to_beat(&mut self) {
        for i in 0..self.playbacks.len() {
            if self.playbacks[i].running && self.show.cue.slots[i].options.has(flags::REACT_TO_SOUND) {
                self.advance(i);
            }
        }
    }

    /// A beat given by hand ("Sound To Light trigger", code 232; the Auto DJ's Tap): scenes set to follow the beat step
    /// on, and the Auto DJ takes the tempo from the taps.
    pub fn manual_beat(&mut self) {
        self.last_beat = self.clock;
        self.beat_count += 1;
        self.step_to_beat();
        self.autodj.tap(self.clock);
    }

    /// The listener heard the drop.
    /// The lights a step sets, left to right in the room, in the colour the step gives them; channels it leaves out at
    /// their defaults, so the picture never depends on what plays now (scene tiles: the desktop's and the web remote's
    /// kept moments).
    pub fn step_colours(&self, step: &crate::sequence::Step) -> Vec<(u32, [u8; 3])> {
        crate::room::left_to_right(&self.show)
            .into_iter()
            .filter(|id| step.values.iter().any(|v| v.fixture == *id))
            .filter_map(|id| {
                let def = self.show.def_of(self.show.fixture(id)?);
                let value = |c: usize| Some(step.get(id, c).map(|v| v.value).unwrap_or_else(|| def.channels.get(c).map_or(0, |ch| ch.default)));
                let (r, g, b) = self.fixture_color_with(id, value);
                Some((id, [r, g, b]))
            })
            .collect()
    }

    /// Tap on a kept moment: the Auto DJ plays scene `q` for the next phrase (false when it isn't playing).
    pub fn autodj_play_kept(&mut self, q: usize) -> bool {
        let set = self.show.autodj.clone();
        q < self.show.sequences.len() && self.autodj.play_kept(q, &set)
    }

    pub fn music_drop(&mut self) {
        self.autodj.heard_drop(self.clock);
        let set = self.show.autodj.clone();
        self.autodj.drop_now(self.clock, &set);
    }

    pub fn start_autodj(&mut self) {
        self.autodj.start(self.clock);
    }

    pub fn stop_autodj(&mut self) {
        self.autodj.stop();
    }

    /// The Auto DJ's Tap button.
    pub fn autodj_tap(&mut self) {
        self.autodj.tap(self.clock);
    }

    /// "Enable sound selected fixtures" (code 295): the selected lights take part in the Auto DJ again, or are left
    /// out when they all take part already.
    pub fn autodj_toggle_selected(&mut self) {
        use crate::autodj::Role;
        let sel: Vec<u32> = self.selected.iter().copied().collect();
        let all_in = sel.iter().all(|id| self.show.autodj.roles.get(id) != Some(&Role::Out));
        for id in sel {
            if all_in {
                self.show.autodj.roles.insert(id, Role::Out);
            } else if self.show.autodj.roles.get(&id) == Some(&Role::Out) {
                self.show.autodj.roles.remove(&id);
            }
        }
    }

    /// "Love it" (`love`) or "Not this one" on the look the Auto DJ plays: it learns the user's taste (saved with the
    /// location). A loved look stays a phrase longer; one that isn't wanted makes way for another straight away. What it
    /// did, in words (also kept in `autodj.vote_note` for the screens); an error when no look can be voted on now.
    pub fn autodj_vote(&mut self, love: bool) -> Result<String, String> {
        let keys = self.autodj.vote_keys();
        if keys.is_empty() {
            return Err("Vote while the Auto DJ plays to the music".into());
        }
        let name = self.autodj.look.name();
        self.show.autodj.taste.vote(&keys, love);
        // the song memory: a loved look comes back at this moment of the song; one said no to is forgotten there
        let entry = self.autodj.memory_entry(self.clock);
        let was = self.autodj.look.remembered;
        let mut remembered = None;
        if let Some((key, song, l)) = entry {
            if love {
                let at = self.show.autodj.memory.love(&key, &song, l);
                remembered = Some((at, self.show.autodj.memory.looks(&key).iter().find(|l| l.at == at).map(|l| l.loves).unwrap_or(1)));
            } else if let Some(at) = was {
                self.show.autodj.memory.forget(&key, Some(at));
            }
        }
        let set = self.show.autodj.clone();
        let msg = if love {
            self.autodj.keep_longer(&set);
            match remembered {
                Some((at, n)) if n > 1 => format!("Loved {name} again: this song's moment at {} (loved {n} times)", crate::autodj::memory::mmss(at)),
                Some((at, _)) => format!("Loved {name}: more like it, and it comes back at {} when this song plays again", crate::autodj::memory::mmss(at)),
                None => format!("Loved {name}: more like it from now on"),
            }
        } else {
            self.autodj.next_look(self.clock, &set);
            if was.is_some() {
                format!("Not {name}: forgotten for this song, something else now")
            } else {
                format!("Not {name}: something else now, and less like it from now on")
            }
        };
        self.autodj.vote_note = Some((msg.clone(), self.clock));
        Ok(msg)
    }

    /// Forget what the Auto DJ learned of the user's taste in this location.
    pub fn autodj_forget_taste(&mut self) {
        self.show.autodj.taste = Default::default();
        self.autodj.vote_note = Some(("Forgot what it learned: every look is as likely again".into(), self.clock));
    }

    /// Play a look the AI designed for this song now (by its name).
    /// Ask the AI to design looks for the lights in this room (`rooms`; the song watcher does it).
    pub fn autodj_design_room(&mut self) {
        self.autodj.activity.design_room = true;
    }

    /// Play party theme `t` (None: no theme). While the Auto DJ plays, a new look in its colours comes at once.
    pub fn autodj_set_theme(&mut self, t: Option<crate::autodj::themes::Theme>) {
        self.show.autodj.theme = t;
        self.autodj_next();
    }

    /// Ask the AI for a party theme made from the user's words (the song watcher asks; the theme plays when it comes,
    /// and is kept with the user's own). False while one is being made.
    pub fn autodj_make_theme(&mut self, words: &str) -> bool {
        let a = &mut self.autodj.activity;
        if a.theme_busy || a.make_theme.is_some() {
            return false;
        }
        a.make_theme = Some(words.trim().chars().take(300).collect());
        a.theme_said = None;
        true
    }

    /// Keep theme `t` with the user's own (in place of one with the same name).
    pub fn autodj_keep_theme(&mut self, t: crate::autodj::themes::Theme) {
        let mine = &mut self.show.autodj.my_themes;
        match mine.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&t.name)) {
            Some(x) => *x = t,
            None => mine.push(t),
        }
    }

    pub fn autodj_play_look(&mut self, name: &str) -> bool {
        let set = self.show.autodj.clone();
        self.autodj.play_look(name, self.clock, &set)
    }

    /// Play the look loved `at` seconds into the song playing now (from the song memory).
    pub fn autodj_play_remembered(&mut self, at: f32) -> bool {
        let set = self.show.autodj.clone();
        self.autodj.play_remembered(at, self.clock, &set)
    }

    /// Forget a loved look of the song playing now (`at`), or all of them (None). False when nothing was remembered.
    pub fn autodj_forget_song(&mut self, at: Option<f32>) -> bool {
        let Some(key) = self.autodj.song_key() else { return false };
        let gone = self.show.autodj.memory.forget(&key, at);
        if gone {
            if at.is_none() || self.autodj.look.remembered == at {
                self.autodj.look.remembered = None;
            }
            let msg = if at.is_some() { "Forgot that moment of this song" } else { "Forgot this song's loved looks" };
            self.autodj.vote_note = Some((msg.into(), self.clock));
        }
        gone
    }

    /// "Change it up": a new look now.
    pub fn autodj_next(&mut self) {
        let set = self.show.autodj.clone();
        self.autodj.next_look(self.clock, &set);
    }

    /// Seconds since the last beat (for the beat LED).
    pub fn since_beat(&self) -> f64 {
        if self.beat_count == 0 {
            f64::INFINITY
        } else {
            self.clock - self.last_beat
        }
    }

    // ------------------------------------------------------------------ buttons

    /// Override button press. Flash buttons are released by `button_up`.
    pub fn button_down(&mut self, i: usize) {
        let Some(cfg) = self.show.buttons.get(i).cloned() else { return };
        if cfg.sequence.is_none() {
            return;
        }
        if cfg.exclusive {
            for (j, b) in self.buttons.iter_mut().enumerate() {
                if j != i {
                    b.active = false;
                }
            }
        }
        let serial = self.next_serial();
        let b = &mut self.buttons[i];
        if cfg.flash {
            b.active = true;
        } else {
            b.active = !b.active;
        }
        b.serial = serial;
    }

    pub fn button_up(&mut self, i: usize) {
        if self.show.buttons.get(i).map(|b| b.flash).unwrap_or(false) {
            self.buttons[i].active = false;
        }
    }

    pub fn disable_all_buttons(&mut self) {
        for b in self.buttons.iter_mut() {
            b.active = false;
        }
    }

    // ------------------------------------------------------------------ master

    pub fn set_master(&mut self, v: u8) {
        self.master = v;
        self.master_f = v as f64;
        self.master_ramp = None;
    }

    /// "Fade In"/"Fade Out" (codes 153/154): ramp the master over `secs`.
    pub fn fade_master(&mut self, to: u8, secs: f64) {
        let rate = (to as f64 - self.master_f).abs() / secs.max(0.01);
        self.master_ramp = Some((to as f64, rate));
    }

    /// Tap sync (code 9): three taps set the master speed so a 1 s step follows the beat.
    pub fn tap(&mut self) {
        let now = self.clock;
        self.tap_times.retain(|t| now - t < 3.0);
        self.tap_times.push(now);
        if self.tap_times.len() >= 3 {
            let n = self.tap_times.len();
            let avg = (self.tap_times[n - 1] - self.tap_times[0]) / (n - 1) as f64;
            if avg > 0.05 {
                let factor = 1.0 / avg; // 1000 ms steps -> beat period
                self.master_speed = (128.0 + 64.0 * factor.log2()).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    // ------------------------------------------------------------------ tick

    /// Advance time by `dt` seconds and recompute the output.
    pub fn tick(&mut self, dt: f64) -> &[u8] {
        self.clock += dt;
        if let Some((to, rate)) = self.master_ramp {
            let step = rate * dt;
            if (self.master_f - to).abs() <= step {
                self.master_f = to;
                self.master_ramp = None;
            } else if self.master_f < to {
                self.master_f += step;
            } else {
                self.master_f -= step;
            }
            self.master = self.master_f.round() as u8;
        }
        // advance sequences
        let ms = speed_factor(self.master_speed);
        for i in 0..self.playbacks.len() {
            if !self.playbacks[i].running {
                continue;
            }
            let slot = &self.show.cue.slots[i];
            let factor = ms * speed_factor(slot.speed);
            self.playbacks[i].elapsed += dt * factor;
            self.playbacks[i].played += dt * factor;
            self.playbacks[i].secs += dt;
            // a scene that plays for a set time
            let repeat = self.slot_scene(i).and_then(|q| self.show.sequences.get(q)).map(|q| q.repeat).unwrap_or_default();
            if repeat.time_up(self.playbacks[i].secs) {
                self.finish_slot(i);
                continue;
            }
            let scene = self
                .slot_scene(i)
                .and_then(|s| self.show.sequences.get(s))
                .and_then(|s| s.steps.get(self.playbacks[i].step))
                .map(|st| st.scene_ms.max(1) as f64 / 1000.0);
            let manual = slot.options.has(flags::REACT_TO_TAP) || (slot.options.has(flags::REACT_TO_SOUND) && self.beat_driven());
            match scene {
                Some(t) if !manual && self.playbacks[i].elapsed >= t => {
                    // the time past the end of the step counts in the next one, so steps keep to the beat
                    let rest = self.playbacks[i].elapsed - t;
                    self.advance(i);
                    if self.playbacks[i].running {
                        self.playbacks[i].elapsed += rest;
                    }
                }
                None => self.playbacks[i].running = false,
                _ => {}
            }
        }
        // shows move in real time, so they stay with the music
        // the shows (by index) that ended: finishing one can take others out of the list
        let mut ended = Vec::new();
        for p in self.show_plays.iter_mut() {
            let k = p.index;
            let Some(tl) = self.show.timelines.get(p.index) else {
                ended.push(k);
                continue;
            };
            if !p.running {
                continue;
            }
            p.pos += dt;
            p.played += dt;
            let (len, repeat) = (tl.length_ms() as f64 / 1000.0, tl.repeat());
            if repeat.time_up(p.played) {
                ended.push(k);
            } else if p.pos >= len {
                p.rounds += 1;
                if len > 0.0 && repeat.again(p.rounds) {
                    p.pos = p.pos.rem_euclid(len);
                } else {
                    ended.push(k);
                }
            }
        }
        for i in ended {
            if let Some(k) = self.show_plays.iter().position(|p| p.index == i) {
                self.finish_show(k);
            }
        }
        self.super_override.tick(dt, self.clock);
        let live = self.hearing_live();
        self.autodj.tick(dt, self.clock, &self.hearing, live, &self.show.autodj);
        // super override patterns going with the music: on the Auto DJ's beat clock
        if self.super_override.with_music && self.autodj.playing() {
            self.super_override.follow(self.autodj.bpm, self.autodj.beats, self.clock);
        }
        self.mark_wave();
        self.compute();
        self.move_heads(dt);
        &self.output
    }

    /// Turn every moving head's motors towards what the output sends it, for `dt` seconds (`heads`). A head seen for
    /// the first time starts where it is sent.
    fn move_heads(&mut self, dt: f64) {
        use ChannelRole::*;
        let targets: Vec<(u32, (f32, f32), f32)> = self
            .show
            .patch
            .iter()
            .filter_map(|f| {
                let d = self.show.def_of(f);
                if d.find(Pan).is_none() && d.find(Tilt).is_none() {
                    return None;
                }
                let v = |r: ChannelRole| d.find(r).and_then(|c| self.fixture_slot(f.id, c)).map(|s| self.as_set(s));
                let axis = |c, fine| v(c).map(|hi| ((hi as u32) << 8 | v(fine).unwrap_or(0) as u32) as f32 / 65535.0).unwrap_or(0.5);
                let at = crate::beam::Range::of(d).angles((axis(Pan, PanFine), axis(Tilt, TiltFine)));
                Some((f.id, at, crate::motion::speed_of(v(PtSpeed))))
            })
            .collect();
        self.heads.retain(|id, _| targets.iter().any(|t| t.0 == *id));
        // a stalled frame (the window dragged, the PC busy) doesn't make a head jump either
        let dt = dt.min(0.25) as f32;
        for (id, at, speed) in targets {
            self.heads.entry(id).or_insert_with(|| crate::motion::Head::at(at)).step(at, dt, speed);
        }
    }

    /// Pan/tilt angles (degrees from the middle) fixture `id`'s head is really at now: following the output at motor
    /// speed. None before the first tick, or for a light that doesn't move.
    pub fn head_angles(&self, id: u32) -> Option<(f32, f32)> {
        self.heads.get(&id).map(|h| h.angles())
    }

    fn compute(&mut self) {
        let n = self.output.len();
        if self.freeze {
            // FreezeOn: output keeps the last frame (fixture tests still go through)
            for (&s, &v) in &self.test_values {
                if s < n {
                    self.output[s] = v;
                }
            }
            return;
        }
        let mut out = vec![0u8; n];
        let mut no_playback: Vec<bool> = vec![false; n];
        // 1. defaults
        for f in &self.show.patch {
            let def = self.show.def_of(f);
            for (c, ch) in def.channels.iter().enumerate() {
                let s = f.slot(c);
                if s < n {
                    out[s] = ch.default;
                    no_playback[s] = f.options.no_playback;
                }
            }
        }
        // 2. playback, LTP by start order; submaster slots combine intensity HTP
        let mut order: Vec<usize> = (0..self.playbacks.len()).filter(|&i| self.playbacks[i].running).collect();
        order.sort_by_key(|&i| self.playbacks[i].serial);
        let mut pb: Vec<Option<u8>> = vec![None; n];
        for i in order {
            let p = &self.playbacks[i];
            let Some(seq) = self.slot_scene(i).and_then(|s| self.show.sequences.get(s)) else { continue };
            let Some(step) = seq.steps.get(p.step) else { continue };
            let no_fade = self.show.cue.slots[i].options.has(flags::DISABLE_FADES);
            let sub = self.slot_intensity.get(i).copied().unwrap_or(255);
            let htp = self.slot_htp.get(i).copied().unwrap_or(false);
            let sub = if htp { ((sub as u32 * self.sub_grand as u32 + 127) / 255) as u8 } else { sub };
            for v in &step.values {
                let Some(s) = self.fixture_slot(v.fixture, v.channel) else { continue };
                let val = match v.mode {
                    ChannelMode::Off => continue,
                    ChannelMode::Snap => v.value,
                    ChannelMode::Fade if no_fade || step.fade_ms == 0 => v.value,
                    ChannelMode::Fade => {
                        let from = p.from.get(&s).copied().unwrap_or(v.value);
                        lerp(from, v.value, p.elapsed * 1000.0 / step.fade_ms as f64)
                    }
                };
                let is_int = self.is_intensity(v.fixture, v.channel);
                let val = if sub < 255 && is_int { ((val as u32 * sub as u32 + 127) / 255) as u8 } else { val };
                pb[s] = if htp && is_int { Some(pb[s].map(|o| o.max(val)).unwrap_or(val)) } else { Some(val) };
            }
            // the step's effects, over its values
            for fx in &step.effects {
                for (s, v) in fx.apply(p.played, &self.show, |s| if s < n { pb[s].unwrap_or(out[s]) } else { 0 }) {
                    if s < n {
                        pb[s] = Some(v);
                    }
                }
            }
        }
        for s in 0..n {
            if let Some(v) = pb[s] {
                if !no_playback[s] {
                    out[s] = v;
                }
            }
        }
        self.playback_values = pb;
        // 2a. shows, the first started at the bottom: each scene over what is below it, by its fade in / out, with its
        // step's effects
        for sp in &self.show_plays {
            let Some(tl) = self.show.timelines.get(sp.index) else { continue };
            let mut acc: BTreeMap<usize, f32> = BTreeMap::new();
            for (clip, w, local) in tl.playing(sp.pos) {
                let Some(seq) = self.show.sequences.get(clip.scene) else { continue };
                scene_at(seq, local, |fx, ch, v, snap| {
                    if let Some(s) = self.fixture_slot(fx, ch).filter(|&s| s < n) {
                        // wheels, gobos, strobe and modes jump to the clip's value; the rest fades
                        let now = if snap {
                            v as f32
                        } else {
                            let below = acc.get(&s).copied().unwrap_or(out[s] as f32);
                            below + (v as f32 - below) * w
                        };
                        acc.insert(s, now);
                    }
                });
                let Some(step) = step_at(seq, local).and_then(|(k, _)| seq.steps.get(k)) else { continue };
                for fx in &step.effects {
                    let now = |s: usize| acc.get(&s).map(|v| v.round().clamp(0.0, 255.0) as u8).unwrap_or(if s < n { out[s] } else { 0 });
                    for (s, v) in fx.apply(local, &self.show, now) {
                        if s < n {
                            let below = acc.get(&s).copied().unwrap_or(out[s] as f32);
                            acc.insert(s, below + (v as f32 - below) * w);
                        }
                    }
                }
            }
            for (s, v) in acc {
                if !no_playback[s] {
                    out[s] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        // 2b. the Auto DJ: its show on the lights it plays
        if self.autodj.playing() {
            let mut dj = std::mem::take(&mut self.autodj);
            dj.render(&self.show, &mut out, self.clock);
            self.autodj = dj;
        }
        // 3/4. override buttons and programmer (their effects run on the clock)
        let apply_fx = |list: &[Effect], out: &mut Vec<u8>| {
            for fx in list {
                for (s, v) in fx.apply(self.clock, &self.show, |s| out.get(s).copied().unwrap_or(0)) {
                    if s < n {
                        out[s] = v;
                    }
                }
            }
        };
        let apply_buttons = |out: &mut Vec<u8>| {
            let mut act: Vec<usize> = (0..self.buttons.len()).filter(|&i| self.buttons[i].active).collect();
            act.sort_by_key(|&i| self.buttons[i].serial);
            for i in act {
                let Some(seq) = self.show.buttons[i].sequence.and_then(|s| self.show.sequences.get(s)) else { continue };
                let Some(step) = seq.steps.first() else { continue };
                for v in &step.values {
                    if v.mode == ChannelMode::Off {
                        continue;
                    }
                    if let Some(s) = self.fixture_slot(v.fixture, v.channel) {
                        out[s] = v.value;
                    }
                }
                apply_fx(&step.effects, out);
            }
        };
        let apply_programmer = |out: &mut Vec<u8>, fx: bool| {
            for (&s, &v) in &self.programmer {
                if s < n {
                    out[s] = v;
                }
            }
            if fx {
                apply_fx(&self.fx, out);
            }
        };
        // the look: the same without the live effects
        let mut look = out.clone();
        if self.buttons_highest_priority {
            apply_programmer(&mut look, false);
            apply_buttons(&mut look);
            apply_programmer(&mut out, true);
            apply_buttons(&mut out);
        } else {
            apply_buttons(&mut look);
            apply_programmer(&mut look, false);
            apply_buttons(&mut out);
            apply_programmer(&mut out, true);
        }
        self.look = look;
        // 5. external override
        for s in 0..n {
            if self.ext_override_mask[s] {
                out[s] = self.ext_override[s];
            }
        }
        // 5b. super overrides: every light, whatever plays underneath (after the look: never recorded)
        self.super_override.apply(&self.show, &mut out, self.clock);
        // 6-8. per-fixture processing
        let mut unflipped = Vec::new();
        for f in &self.show.patch {
            self.fixture_post(f, &mut out, &mut unflipped);
        }
        // fog button (code 176) drives every Fog channel to full while held
        if self.fog {
            for f in &self.show.patch {
                if let Some(c) = self.show.def_of(f).find(ChannelRole::Fog) {
                    if f.slot(c) < n {
                        out[f.slot(c)] = 255;
                    }
                }
            }
        }
        // 9. external output
        for s in 0..n {
            if self.ext_output_mask[s] {
                out[s] = self.ext_output[s];
            }
        }
        // 10. Fixture Creator test values (raw, top priority)
        for (&s, &v) in &self.test_values {
            if s < n {
                out[s] = v;
            }
        }
        unflipped.retain(|&(s, _)| !self.ext_output_mask[s] && !self.test_values.contains_key(&s));
        self.unflipped = unflipped;
        self.output = out;
    }

    /// Master, blackout, keep-out areas, Inverse / Swap pan-tilt of one light; `unflipped` gets the pan / tilt values
    /// from before the inverse / swap.
    fn fixture_post(&self, f: &PatchedFixture, out: &mut [u8], unflipped: &mut Vec<(usize, u8)>) {
        let def = self.show.def_of(f);
        let n = out.len();
        let slot = |c: usize| f.slot(c);
        if f.slot(def.channel_count().saturating_sub(1)) >= n {
            return;
        }
        let o = &f.options;
        if o.disabled {
            for c in 0..def.channel_count() {
                out[slot(c)] = 0;
            }
            return;
        }
        // keep-out areas: whatever asked for it, a moving head never points into one; it stays on the edge (except the
        // head being lined up with the room for a while)
        let lining = self.lining_up.is_some_and(|(id, until)| id == f.id && self.clock() < until);
        if !f.keep_out.is_empty() && !lining {
            crate::moves::guard(f, def, out);
        }
        // master intensity, over whatever set the light (cues, shows, the Auto DJ, buttons, super overrides): the
        // dimmers (towards their dark end), else the colour mix; a light that can only switch (a shutter, no dimmer,
        // no colour LEDs) goes dark below half
        let has_int = def.find(ChannelRole::Intensity).is_some();
        if !o.ignore_master && self.master < 255 {
            let (zero, _) = def.intensity_range;
            let scale = |v: u8, zero: u8| {
                (zero as i32 + ((v as i32 - zero as i32) * self.master as i32 + if v >= zero { 127 } else { -127 }) / 255) as u8
            };
            for (c, ch) in def.channels.iter().enumerate() {
                if ch.role == ChannelRole::Intensity {
                    out[slot(c)] = scale(out[slot(c)], zero);
                } else if !has_int && ch.role.is_color_mix() {
                    out[slot(c)] = scale(out[slot(c)], 0);
                }
            }
            if self.master < 128 && crate::super_override::only_switches(def) {
                if let Some(c) = def.find(ChannelRole::Shutter) {
                    out[slot(c)] = def.shutter().0;
                }
            }
        }
        // blackout (global or any of the fixture's groups)
        let grp_bo = self
            .show
            .groups
            .iter()
            .enumerate()
            .any(|(gi, g)| self.group_blackout.contains(&gi) && g.fixtures.contains(&f.id));
        if (self.blackout || grp_bo) && !o.ignore_blackout {
            for (c, ch) in def.channels.iter().enumerate() {
                match ch.role {
                    ChannelRole::Intensity => out[slot(c)] = def.intensity_range.0,
                    ChannelRole::Shutter => {
                        if def.shutter_values.is_some() {
                            out[slot(c)] = def.shutter().0;
                        }
                    }
                    r if !has_int && r.is_color_mix() => out[slot(c)] = 0,
                    _ => {}
                }
            }
        }
        // swap / inverse pan-tilt
        let (p, t) = (def.find(ChannelRole::Pan), def.find(ChannelRole::Tilt));
        if o.swap_pan_tilt || o.invert_pan || o.invert_tilt {
            for r in [ChannelRole::Pan, ChannelRole::PanFine, ChannelRole::Tilt, ChannelRole::TiltFine] {
                if let Some(c) = def.find(r) {
                    unflipped.push((slot(c), out[slot(c)]));
                }
            }
        }
        if o.swap_pan_tilt {
            if let (Some(p), Some(t)) = (p, t) {
                out.swap(slot(p), slot(t));
            }
        }
        if o.invert_pan {
            for r in [ChannelRole::Pan, ChannelRole::PanFine] {
                if let Some(c) = def.find(r) {
                    out[slot(c)] = 255 - out[slot(c)];
                }
            }
        }
        if o.invert_tilt {
            for r in [ChannelRole::Tilt, ChannelRole::TiltFine] {
                if let Some(c) = def.find(r) {
                    out[slot(c)] = 255 - out[slot(c)];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// Turning lights off by hand stops their flash / fade / colour effects (they would light them again), not their
    /// movement, and leaves the other lights' effects alone.
    #[test]
    fn off_stops_the_effects_that_light_them() {
        use crate::effects::{Effect, FxKind, FxStyle};
        let mut show = crate::show::Show::default();
        let d = show.add_def(crate::fixture::FixtureDef::generic_rgb());
        let ids = show.patch_fixtures(d, 2, 0, Some(1));
        let mut e = super::Engine::new(show);
        e.set_fx(Effect::new(FxKind::Flash, FxStyle::Together, ids.clone()));
        e.set_fx(Effect::new(FxKind::Pan, FxStyle::Together, ids.clone()));
        e.selected.insert(ids[0]);
        e.stop_light_fx_selected();
        let on = |k: FxKind| e.fx.iter().find(|f| f.kind == k).map(|f| f.fixtures.clone()).unwrap_or_default();
        assert_eq!(on(FxKind::Flash), vec![ids[1]]);
        assert_eq!(on(FxKind::Pan), ids);
    }

    use super::*;

    /// Inverse Tilt / Pan and Swap Pan/Tilt only turn round what goes out to the real light: the previews, faders and
    /// the favourite still see where MothDMX means it to point.
    #[test]
    fn inverse_tilt_turns_the_dmx_round_not_where_the_light_points() {
        let ch = |n: &str, r| crate::fixture::ChannelDef { name: n.into(), role: r, ..Default::default() };
        let mut show = Show::default();
        let d = show.add_def(FixtureDef {
            model: "Head".into(),
            channels: vec![ch("Pan", ChannelRole::Pan), ch("Tilt", ChannelRole::Tilt), ch("Dimmer", ChannelRole::Intensity)],
            ..Default::default()
        });
        let id = show.patch_fixtures(d, 1, 0, Some(1))[0];
        let mut e = Engine::new(show);
        e.set_channel(id, 0, 40);
        e.set_channel(id, 1, 200);
        e.tick(0.05);
        let free = e.head_angles(id).unwrap();
        e.show.patch[0].options.invert_tilt = true;
        e.tick(0.05);
        assert_eq!(&e.output()[0..2], &[40, 55], "the real light gets the tilt turned round");
        assert_eq!((e.as_set(0), e.as_set(1), e.as_set(2)), (40, 200, 0));
        assert_eq!(e.head_angles(id).unwrap(), free, "the preview head doesn't move");
        e.show.patch[0].options.swap_pan_tilt = true;
        e.show.patch[0].options.invert_pan = true;
        e.tick(0.05);
        assert_eq!(&e.output()[0..2], &[55, 215]);
        assert_eq!(&e.output_as_set()[0..2], &[40, 200]);
        // a value an outside program sends is the output as it is
        e.ext_output_mask[1] = true;
        e.ext_output[1] = 9;
        e.tick(0.05);
        assert_eq!(e.as_set(1), 9);
    }

    /// A light moved on the DMX line takes the values set on it along, and the light now on its old channels
    /// doesn't get them.
    #[test]
    fn values_set_on_a_light_go_with_it_to_new_addresses() {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_rgb());
        let ids = show.patch_fixtures(d, 2, 0, Some(1));
        let mut e = Engine::new(show);
        e.set_channel(ids[0], 0, 200);
        e.readdress(&[(ids[0], 0, 4), (ids[1], 0, 1)]);
        assert_eq!(e.show.fixture(ids[0]).unwrap().address, 4);
        assert_eq!(e.programmer.get(&3), Some(&200));
        assert_eq!(e.programmer.get(&0), None);
    }

    /// A show on a timeline plays its scenes as time goes by, fading the top track in over the one below.
    #[test]
    fn a_show_plays_its_timeline() {
        use crate::sequence::{Sequence, StepValue};
        use crate::timeline::{Clip, Timeline};
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_dimmer(1));
        let id = show.patch_fixtures(d, 1, 0, Some(1))[0];
        // a dimmer is recorded as Fade (it blends); wheels, gobos and modes as Snap
        let scene = |v: u8| {
            Sequence::new(
                format!("{v}"),
                vec![Step { values: vec![StepValue { fixture: id, channel: 0, value: v, mode: ChannelMode::Fade }], ..Default::default() }],
            )
        };
        show.sequences = vec![scene(100), scene(200)];
        let mut tl = Timeline::default();
        tl.tracks[1].clips.push(Clip::new(0, 0, 3000));
        tl.tracks[0].clips.push(Clip { fade_in_ms: 1000, ..Clip::new(1, 1000, 2000) });
        show.timelines.push(tl);
        let mut e = Engine::new(show);
        e.play_show(0, 0.0);
        let mut at = |t: f64| {
            let now = e.show_state(0).map(|p| p.pos).unwrap_or(0.0);
            e.tick(t - now)[0]
        };
        assert_eq!(at(0.5), 100);
        assert_eq!(at(1.5), 150);
        assert_eq!(at(2.5), 200);
        // the end: the show stops and lets go
        assert_eq!(at(3.1), 0);
        assert!(e.show_plays.is_empty());
        // a channel recorded as Snap (a colour wheel) jumps when the clip starts instead of sweeping through the
        // wheel while the dimmer fades
        let mut wheel = scene(200);
        wheel.steps[0].values.push(StepValue { fixture: id, channel: 0, value: 40, mode: ChannelMode::Snap });
        wheel.steps[0].values.remove(0);
        e.show.sequences.push(wheel);
        e.show.timelines[0].tracks[0].clips = vec![Clip { fade_in_ms: 1000, ..Clip::new(2, 0, 2000) }];
        e.show.timelines[0].tracks[1].clips.clear();
        e.play_show(0, 0.0);
        assert_eq!(e.tick(0.25)[0], 40, "no in-between value during the fade");
        e.stop_show(0);
        // a scene on its own plays in a free cue slot, without changing the cue
        let cue = e.show.cue.clone();
        let slot = e.play_scene(1).unwrap();
        assert_eq!(e.scene_slot(1), Some(slot));
        assert_eq!(e.tick(0.01)[0], 200);
        assert_eq!(e.show.cue, cue, "playing a scene leaves the cue as it was");
        e.show.cue.slots[slot].sequence = Some(1);
        // deleting a scene: what played it lets go, later scenes move down everywhere
        e.show.timelines[0].tracks[1].clips = vec![Clip::new(0, 0, 1000), Clip::new(1, 1000, 1000), Clip::new(2, 2000, 1000)];
        e.show.buttons[0].sequence = Some(2);
        e.show.buttons[1].sequence = Some(1);
        let uses = e.show.scene_uses(1);
        assert_eq!((uses.shows.len(), uses.buttons.len(), uses.cue_slots), (1, 1, 1));
        assert!(uses.describe().contains("1 clip in"), "{}", uses.describe());
        e.remove_scene(1);
        assert_eq!(e.show.sequences.len(), 2);
        assert!(!e.playbacks[slot].running && e.show.cue.slots[slot].sequence.is_none() && e.slot_scene(slot).is_none());
        assert_eq!((e.show.buttons[0].sequence, e.show.buttons[1].sequence), (Some(1), None));
        let scenes: Vec<usize> = e.show.timelines[0].tracks[1].clips.iter().map(|c| c.scene).collect();
        assert_eq!(scenes, vec![0, 1]);
        // deleting the show that plays stops it
        e.play_show(0, 0.0);
        e.remove_show(0);
        assert!(e.show_plays.is_empty() && e.show.timelines.is_empty());
    }

    /// Two dimmers (slots 0, 1) and two PARs (dimmer + RGB, slots 10-13 and 14-17), a scene each: "heads" on the
    /// dimmers, "pars" and "pars 2" on the PARs.
    fn two_rigs() -> (Engine, Vec<u32>, Vec<u32>) {
        use crate::sequence::StepValue;
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_dimmer(1));
        let heads = show.patch_fixtures(d, 2, 0, Some(1));
        let p = show.add_def(FixtureDef::generic_rgb());
        let pars = show.patch_fixtures(p, 2, 0, Some(11));
        let step = |ids: &[u32], v: u8| Step {
            values: ids.iter().map(|&f| StepValue { fixture: f, channel: 0, value: v, mode: ChannelMode::Snap }).collect(),
            ..Default::default()
        };
        show.sequences = vec![Sequence::new("heads", vec![step(&heads, 100)]), Sequence::new("pars", vec![step(&pars, 200)]), Sequence::new("pars 2", vec![step(&pars, 50)])];
        (Engine::new(show), heads, pars)
    }

    #[test]
    fn several_shows_play_and_a_show_on_the_same_lights_swaps() {
        use crate::timeline::{Clip, Timeline};
        let (mut e, _, _) = two_rigs();
        for (q, name) in [(0, "Heads"), (1, "Pars"), (2, "Pars 2")] {
            let mut tl = Timeline::named(name);
            tl.tracks[0].clips.push(Clip::new(q, 0, 10_000));
            e.show.timelines.push(tl);
        }
        e.play_show(0, 0.0);
        e.play_show(1, 0.0);
        let out = e.tick(0.1).to_vec();
        assert_eq!((out[0], out[1], out[10], out[14]), (100, 100, 200, 200), "both shows play");
        assert_eq!(e.shows_sharing(2), vec![1]);
        e.swap_show(2, 0.0);
        let out = e.tick(0.1).to_vec();
        assert_eq!((out[0], out[10]), (100, 50), "the PAR show swapped, the other carries on");
        assert!(e.show_state(1).is_none() && e.show_state(0).is_some());
        e.pause_show(0);
        let at = e.show_state(0).unwrap().pos;
        e.tick(1.0);
        assert_eq!(e.show_state(0).unwrap().pos, at, "paused");
    }

    #[test]
    fn shows_repeat_a_number_of_times_or_for_a_time_then_move_on() {
        use crate::timeline::{Clip, Timeline};
        let (mut e, _, _) = two_rigs();
        for q in [0, 1] {
            let mut tl = Timeline::named("s");
            tl.tracks[0].clips.push(Clip::new(q, 0, 1000));
            e.show.timelines.push(tl);
        }
        e.show.timelines[0].set_repeat(Repeat::Times(3));
        e.show.timelines[0].then = Some(1);
        e.play_show(0, 0.0);
        for _ in 0..29 {
            e.tick(0.1);
        }
        assert_eq!(e.show_state(0).map(|p| p.rounds), Some(2), "in its third round");
        for _ in 0..2 {
            e.tick(0.1);
        }
        assert!(e.show_state(0).is_none() && e.show_state(1).is_some(), "three times, then the next show");
        // for a time: ends where it is
        e.stop_shows();
        e.show.timelines[1].set_repeat(Repeat::For(2500));
        e.play_show(1, 0.0);
        for _ in 0..24 {
            e.tick(0.1);
        }
        assert!(e.show_state(1).is_some());
        e.tick(0.2);
        assert!(e.show_state(1).is_none(), "2.5 s, then it stops");
        // "Loop" from older files still repeats forever
        e.show.timelines[1].repeat = Repeat::Once;
        e.show.timelines[1].looping = true;
        assert_eq!(e.show.timelines[1].repeat(), Repeat::Forever);
        // deleting a show fixes what comes after the others
        e.show.timelines[0].then = Some(1);
        e.remove_show(0);
        assert_eq!(e.show.timelines[0].then, None);
    }

    #[test]
    fn scenes_repeat_then_move_on_to_the_next_scene() {
        let (mut e, _, _) = two_rigs();
        e.show.sequences[0].steps[0].scene_ms = 500;
        e.show.sequences[0].repeat = Repeat::Times(2);
        e.show.sequences[0].then = Some(1);
        let slot = e.play_scene(0).unwrap();
        e.tick(0.6);
        assert_eq!(e.slot_scene(slot), Some(0));
        e.tick(0.5);
        assert_eq!(e.slot_scene(slot), Some(1), "twice through, then the next scene");
        assert_eq!(e.show.cue.slots[slot].sequence, None, "the cue isn't changed");
        assert!(e.playbacks[slot].running);
        // for a time, then stop
        e.show.sequences[1].repeat = Repeat::For(1500);
        e.tick(1.0);
        assert!(e.playbacks[slot].running);
        e.tick(0.6);
        assert!(!e.playbacks[slot].running);
        // deleting a scene fixes what comes after the others
        e.show.sequences[2].then = Some(1);
        e.remove_scene(0);
        assert_eq!(e.show.sequences[1].then, Some(0));
    }

    #[test]
    fn effects_run_live_are_recorded_and_play_in_scenes_and_shows() {
        use crate::effects::{Effect, FxKind, FxStyle};
        use crate::timeline::{Clip, Timeline};
        let (mut e, heads, pars) = two_rigs();
        // a chase on the two dimmers, a beat a second: first one, then the other
        let mut fx = Effect::new(FxKind::Flash, FxStyle::Chase, heads.clone());
        fx.bpm = 60.0;
        e.selected = heads.iter().copied().collect();
        e.set_fx(fx.clone());
        e.tick(0.1);
        assert_eq!((e.output()[0], e.output()[1]), (255, 0));
        e.tick(1.0);
        assert_eq!((e.output()[0], e.output()[1]), (0, 255));
        // a new brightness effect takes the light from the old one
        e.set_fx(Effect::new(FxKind::Fade, FxStyle::Together, vec![heads[0]]));
        assert_eq!(e.fx.len(), 2);
        assert_eq!(e.fx[0].fixtures, vec![heads[1]]);
        e.set_fx(fx.clone());
        // recorded into a step, and gone with "Undo my changes"
        let st = e.capture_step(true, 1000, 0);
        assert_eq!(st.effects, vec![fx.clone()]);
        e.release_selected();
        assert!(e.fx.is_empty());
        // a scene plays its step's effect, on its own clock
        e.show.sequences.push(Sequence::new("chase", vec![st]));
        let q = e.show.sequences.len() - 1;
        let slot = e.play_scene(q).unwrap();
        e.tick(0.1);
        assert_eq!((e.output()[0], e.output()[1]), (255, 0));
        e.tick(1.0);
        assert_eq!((e.output()[0], e.output()[1]), (0, 255));
        e.stop_slot(slot);
        // so does a show; a rainbow on the PARs, red at the start
        let mut rainbow = Effect::new(FxKind::Rainbow, FxStyle::Together, pars.clone());
        rainbow.bpm = 60.0;
        e.show.sequences[1].steps[0].effects.push(rainbow);
        let mut tl = Timeline::named("show");
        tl.tracks[0].clips.push(Clip::new(q, 0, 4000));
        tl.tracks[1].clips.push(Clip::new(1, 0, 4000));
        e.show.timelines.push(tl);
        e.play_show(0, 0.0);
        let out = e.tick(0.01).to_vec();
        assert_eq!((out[0], out[1]), (255, 0));
        assert!(out[10] == 200 && out[11] == 255 && out[12] < 10 && out[13] == 0, "the PAR's dimmer from the scene, red from the rainbow: {:?}", &out[10..14]);
        e.tick(4.0 / 3.0);
        let out = e.output().to_vec();
        assert!(out[12] > 200 && out[11] < 60, "a third of the way round: green {:?}", &out[10..14]);
    }
    use crate::fixture::FixtureDef;
    use crate::sequence::{Cue, CueSlot, PlaybackOptions, Sequence, Step};

    fn rig() -> Engine {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_rgb());
        show.patch_fixtures(d, 2, 0, Some(1));
        Engine::new(show)
    }

    /// Lixada 12 LED PAR, 8ch: Mode, Colour preset, Effect speed, Dimmer, R, G, B, W.
    fn lixada() -> FixtureDef {
        use crate::fixture::{ChannelDef, ChannelRange, ModeChannel, Wheel, WheelSlot};
        let rs = |v: &[(u8, u8, &str)]| v.iter().map(|(a, b, l)| ChannelRange::new(*a, *b, l)).collect::<Vec<_>>();
        let ch = |n: &str, role, ranges| ChannelDef { name: n.into(), role, ranges, ..Default::default() };
        let modes = rs(&[(0, 10, "Off"), (11, 50, "Static colour"), (51, 100, "Jump"), (101, 150, "Gradual fade"), (151, 200, "Sound active"), (201, 255, "Strobe")]);
        let presets = rs(&[(0, 39, "All colours"), (40, 49, "Red"), (50, 59, "Green"), (120, 129, "Red + Blue"), (210, 255, "Red + Green + Blue + White")]);
        let channels = vec![
            ch("Operating mode", ChannelRole::Program, modes),
            ch("Colour preset", ChannelRole::Color1, presets.clone()),
            ch("Effect speed", ChannelRole::ProgramSpeed, vec![]),
            ch("Master dimmer", ChannelRole::Intensity, vec![]),
            ch("Red", ChannelRole::Red, vec![]),
            ch("Green", ChannelRole::Green, vec![]),
            ch("Blue", ChannelRole::Blue, vec![]),
            ch("White", ChannelRole::White, vec![]),
        ];
        let slots = presets.iter().map(|r| WheelSlot::new(r.value(), &r.label)).collect();
        FixtureDef {
            model: "12 LED PAR".into(),
            mode_channel: ModeChannel::detect(&channels),
            pan_range: None,
            tilt_range: None,
            color_wheels: vec![Wheel { channel: 1, slots }],
            channels,
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    /// A rainbow on an LED PAR left on a colour preset takes it back to colour mixing, so the rainbow shows.
    #[test]
    fn effects_take_a_par_off_its_colour_preset() {
        let mut show = Show::default();
        let d = show.add_def(lixada());
        show.patch_fixtures(d, 1, 0, Some(1));
        let mut e = Engine::new(show);
        e.selected = [1].into_iter().collect();
        e.set_role_selected(ChannelRole::Intensity, 255);
        e.set_channel(1, 1, 44);
        e.tick(0.0);
        assert_eq!(e.output()[0], 30, "on the red preset");
        e.set_fx(crate::effects::Effect::new(crate::effects::FxKind::Rainbow, crate::effects::FxStyle::Together, vec![1]));
        e.tick(0.4);
        assert_eq!(e.output()[0], 0, "colour mixing");
        assert_ne!(e.fixture_color(1), (255, 0, 0), "the rainbow shows");
    }

    #[test]
    fn mode_channel_follows_presets_mixing_and_strobe() {
        let mut show = Show::default();
        let d = show.add_def(lixada());
        show.patch_fixtures(d, 2, 0, Some(1));
        let mut e = Engine::new(show);
        assert_eq!(e.show.library[0].mode_channel, Some(crate::fixture::ModeChannel { channel: 0, presets: Some(30), strobe: Some(228) }));
        e.selected = [1, 2].into_iter().collect();
        e.set_role_selected(ChannelRole::Intensity, 255);
        e.tick(0.0);
        assert_eq!(e.output()[0], 0, "rests in colour mixing");

        // a colour preset (Colours window, web remote, wheel codes) switches the mode to "Static colour"
        e.set_channel(1, 1, 44);
        e.tick(0.0);
        assert_eq!(&e.output()[0..2], &[30, 44]);
        assert_eq!(e.fixture_color(1), (255, 0, 0), "the icon shows the preset");
        assert_eq!(e.output()[8], 0, "only fixture 1");
        e.step_wheel_selected(false, 0, 1);
        e.tick(0.0);
        assert_eq!(e.output()[8], 30, "Next colour on fixture 2 too");

        // mixing a colour goes back to colour mixing
        e.set_color_selected(0, 0, 255);
        e.tick(0.0);
        assert_eq!(e.output()[0], 0);
        assert_eq!(&e.output()[4..7], &[0, 0, 255]);
        assert_eq!(e.fixture_color(1), (0, 0, 255));
        // ... but doesn't cancel a program the user chose
        e.set_channel(1, 0, 75);
        e.set_channel(1, 4, 9);
        assert_eq!(e.programmer_value(1, 0), Some(75));

        // strobe goes through the mode channel; the speed channel sets the rate
        e.set_role_selected(ChannelRole::Strobe, 200);
        e.tick(0.0);
        assert_eq!(&e.output()[0..3], &[228, 54, 200], "Next colour stepped CH2 from Red to Green");
        assert_eq!(e.strobe_value(1), Some(200));
        e.set_role_selected(ChannelRole::Strobe, 0);
        e.tick(0.0);
        assert_eq!(e.output()[0], 0);
        assert_eq!(e.strobe_value(1), Some(0));

        // locate: white, full, colour mixing
        e.set_channel(1, 1, 44);
        e.locate_selected();
        e.tick(0.0);
        assert_eq!(&e.output()[0..2], &[0, 0]);
        assert_eq!(&e.output()[3..8], &[255; 5]);
    }

    #[test]
    fn programmer_master_blackout() {
        let mut e = rig();
        e.set_channel(1, 0, 200);
        e.set_channel(1, 1, 100);
        e.tick(0.0);
        assert_eq!(&e.output()[0..2], &[200, 100]);
        e.set_master(128);
        e.tick(0.0);
        assert_eq!(e.output()[0], 100); // intensity scaled
        assert_eq!(e.output()[1], 100); // colour untouched (fixture has a dimmer)
        e.blackout = true;
        e.tick(0.0);
        assert_eq!(e.output()[0], 0);
        e.show.patch[0].options.ignore_blackout = true;
        e.tick(0.0);
        assert_eq!(e.output()[0], 100);
    }

    #[test]
    fn sequence_fade_and_ltp() {
        let mut e = rig();
        let mut s1 = Step { scene_ms: 1000, fade_ms: 1000, ..Default::default() };
        s1.set(1, 0, 255, ChannelMode::Fade);
        let mut s0 = Step { scene_ms: 1000, fade_ms: 0, ..Default::default() };
        s0.set(1, 0, 0, ChannelMode::Snap);
        e.show.sequences.push(Sequence::new("fade", vec![s0, s1]));
        e.show.cue.slots[0] = CueSlot { sequence: Some(0), options: PlaybackOptions(flags::LOOP), speed: 128 };
        e.start_slot(0);
        e.tick(0.0);
        assert_eq!(e.output()[0], 0);
        e.tick(1.0); // advance into step 1, fade begins from 0
        e.tick(0.5);
        let mid = e.output()[0];
        assert!((120..=135).contains(&mid), "half-way fade, got {mid}");
        // a later-started sequence wins (LTP)
        let mut st = Step::default();
        st.set(1, 0, 42, ChannelMode::Snap);
        e.show.sequences.push(Sequence::new("snap", vec![st]));
        e.show.cue.slots[1] = CueSlot { sequence: Some(1), options: PlaybackOptions(flags::LOOP), speed: 128 };
        e.start_slot(1);
        e.tick(0.0);
        assert_eq!(e.output()[0], 42);
        // programmer overrides playback
        e.set_channel(1, 0, 7);
        e.tick(0.0);
        assert_eq!(e.output()[0], 7);
    }

    #[test]
    fn freeze_holds_frame() {
        let mut e = rig();
        e.set_channel(2, 0, 99);
        e.tick(0.0);
        e.freeze = true;
        e.set_channel(2, 0, 1);
        e.tick(0.0);
        assert_eq!(e.output()[4], 99);
    }

    fn seq_dimmer(e: &mut Engine, name: &str, id: u32, v: u8) -> usize {
        let mut st = Step::default();
        st.set(id, 0, v, ChannelMode::Snap);
        e.show.sequences.push(Sequence::new(name, vec![st]));
        e.show.sequences.len() - 1
    }

    #[test]
    fn submasters_are_htp_and_scaled() {
        let mut e = rig();
        let a = seq_dimmer(&mut e, "a", 1, 200);
        let b = seq_dimmer(&mut e, "b", 1, 100);
        e.show.submasters[0] = vec![a, b];
        e.show.submasters[1] = vec![b];
        e.sub_run(0);
        e.sub_run(1);
        e.tick(0.0);
        assert_eq!(e.output()[0], 200, "HTP: the higher submaster wins even though it started first");
        e.sub_level(0, 64);
        e.tick(0.0);
        assert_eq!(e.output()[0], 100, "sub 0 scaled to 50, sub 1 = 100");
        e.sub_grand = 0;
        e.tick(0.0);
        assert_eq!(e.output()[0], 0);
        e.sub_grand = 255;
        e.sub_level(0, 255);
        e.sub_go(0);
        assert_eq!(e.slot_scene(0), Some(b));
        e.sub_stop(1);
        e.sub_stop(0);
        e.tick(0.0);
        assert_eq!(e.output()[0], 0);
    }

    #[test]
    fn cuelist_buttons_toggle_whole_cues() {
        let mut e = rig();
        let a = seq_dimmer(&mut e, "a", 1, 180);
        e.show.cue.slots[3] = CueSlot { sequence: Some(a), options: PlaybackOptions(flags::LOOP), speed: 128 };
        e.store_cuelist(5);
        e.show.cue = Cue::default();
        e.resize();
        e.toggle_cuelist(5);
        e.tick(0.0);
        assert!(e.playbacks[3].running);
        assert_eq!(e.output()[0], 180);
        assert_eq!(e.active_cuelist, Some(5));
        e.toggle_cuelist(5);
        e.tick(0.0);
        assert!(!e.playbacks[3].running);
        assert_eq!(e.active_cuelist, None);
    }

    /// Music at 120 BPM for `secs` (a beat every half second), ticking 25 ms at a time; the output at the end.
    fn dance_for(e: &mut Engine, secs: f64) -> Vec<u8> {
        let music = Hearing { heard: Heard::Music, bpm: 120.0, energy: 0.7, level: 0.8, ..Hearing::default() };
        let mut t = 0.0;
        while t < secs {
            e.hear(music, "test");
            if (e.clock() * 2.0).fract() < 0.05 {
                e.music_beat(None);
            }
            e.tick(0.025);
            t += 0.025;
        }
        e.output.clone()
    }

    #[test]
    fn a_kept_moment_plays_for_a_phrase_then_the_auto_dj_carries_on() {
        let mut e = rig();
        let ids: Vec<u32> = e.show.patch.iter().map(|f| f.id).collect();
        let slot = |e: &Engine, id: u32, c: usize| e.show.fixture(id).unwrap().slot(c);
        e.start_autodj();
        dance_for(&mut e, 12.0);
        assert_eq!(e.autodj.mode, crate::autodj::Mode::Music);
        // a still moment: both lights full red
        let mut red = Step::default();
        for &id in &ids {
            for (c, v) in [(0, 255), (1, 255), (2, 0), (3, 0)] {
                red.set(id, c, v, ChannelMode::Fade);
            }
        }
        let mut seq = Sequence::new("Red moment", vec![red.clone()]);
        seq.kept = true;
        e.show.sequences.push(seq);
        let q = e.show.sequences.len() - 1;
        assert!(e.autodj_play_kept(q));
        let looks = e.autodj.looks_played;
        let out = dance_for(&mut e, 2.0);
        for &id in &ids {
            assert_eq!((out[slot(&e, id, 1)], out[slot(&e, id, 2)], out[slot(&e, id, 3)]), (255, 0, 0), "red over the look");
        }
        let (playing, done) = e.autodj.kept_now().unwrap();
        assert!(playing == q && done > 0.0 && done < 0.5, "{done}");
        // it plays its phrase (32 beats = 16 s at 120 BPM, from the bar it started in) and then a new look comes
        dance_for(&mut e, 10.0);
        assert!(e.autodj.kept.is_some(), "still in its phrase");
        assert_eq!(e.autodj.looks_played, looks, "nothing else changed the look");
        dance_for(&mut e, 8.0);
        assert!(e.autodj.kept.is_none(), "the phrase is over");
        assert!(e.autodj.looks_played > looks, "and the Auto DJ carries on with a new look");

        // a moving bar: red then blue, in time with the beat; the drop cuts it short
        let mut blue = Step::default();
        for &id in &ids {
            for (c, v) in [(0, 255), (1, 0), (2, 0), (3, 255)] {
                blue.set(id, c, v, ChannelMode::Snap);
            }
        }
        let mut red_snap = red.clone();
        red_snap.values.iter_mut().for_each(|v| v.mode = ChannelMode::Snap);
        e.show.sequences.push(Sequence::new("Bar", vec![red_snap, blue]));
        let bar = e.show.sequences.len() - 1;
        assert!(e.autodj_play_kept(bar));
        dance_for(&mut e, 1.0);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..40 {
            let out = dance_for(&mut e, 0.1);
            seen.insert((out[slot(&e, ids[0], 1)], out[slot(&e, ids[0], 3)]));
        }
        assert!(seen.contains(&(255, 0)) && seen.contains(&(0, 255)), "both halves of the bar: {seen:?}");
        // deleting a scene before it keeps it playing; deleting it stops it
        e.remove_scene(0);
        assert_eq!(e.autodj.kept.unwrap().scene, bar - 1);
        e.music_drop();
        assert!(e.autodj.kept.is_none(), "the drop takes over");
        assert!(e.autodj_play_kept(bar - 1));
        e.remove_scene(bar - 1);
        assert!(e.autodj.kept.is_none());
        // not while the Auto DJ is off
        e.stop_autodj();
        assert!(!e.autodj_play_kept(0));
    }

    #[test]
    fn the_timeline_keeps_the_sound_the_lights_and_each_new_look_once() {
        use crate::music::{WaveCol, WAVE_SECS};
        use crate::wave::Mark;
        let mut e = rig();
        e.start_autodj();
        let music = Hearing { heard: Heard::Music, bpm: 120.0, energy: 0.7, level: 0.8, ..Hearing::default() };
        let (dt, mut t, mut next_beat, mut next_col) = (0.025, 0.0, 0.0, 0.0);
        let mut changes = 0;
        let mut last = None;
        while t < 90.0 {
            e.hear(music, "test");
            if t >= next_beat {
                e.music_beat(None);
                next_beat += 0.5;
            }
            if t >= next_col {
                e.hear_wave(&[WaveCol { peak: 0.5, rms: 0.2, low: 0.6, mid: 0.3, high: 0.1, heard: Heard::Music, ..WaveCol::default() }]);
                next_col += WAVE_SECS;
            }
            e.tick(dt);
            t += dt;
            let key = (e.autodj.look.start, e.autodj.look.seed);
            if last != Some(key) {
                changes += 1;
                last = Some(key);
            }
        }
        let looks = e.wave.marks.iter().filter(|(at, m)| matches!(m, Mark::Look { .. }) && *at >= e.clock() - 60.0).count();
        assert!(looks >= 1 && looks <= changes, "{looks} look marks for {changes} looks");
        assert!(looks < 20, "{looks} look marks in a minute");
        let n = e.wave.slices.len() as f64;
        assert!((n - 60.0 / WAVE_SECS).abs() < 3.0, "{n} slices");
        assert_eq!(e.wave.slices.back().unwrap().lights.len(), e.show.patch.len());
        // stopped: nothing new is marked
        e.stop_autodj();
        let before = e.wave.marks.len();
        e.tick(1.0);
        assert!(e.wave.marks.len() <= before);
    }

    #[test]
    fn heard_beats_step_scenes_set_to_follow_the_beat() {
        let mut e = rig();
        let mut s0 = Step::default();
        s0.set(1, 0, 10, ChannelMode::Snap);
        let mut s1 = Step::default();
        s1.set(1, 0, 20, ChannelMode::Snap);
        e.show.sequences.push(Sequence::new("s", vec![s0, s1]));
        e.show.cue.slots[0] = CueSlot { sequence: Some(0), options: PlaybackOptions(flags::LOOP | flags::REACT_TO_SOUND), speed: 128 };
        e.start_slot(0);
        e.tick(0.0);
        let music = Hearing { heard: Heard::Music, bpm: 120.0, ..Hearing::default() };
        e.hear(music, "test");
        e.music_beat(None);
        e.tick(0.5);
        e.hear(music, "test");
        // time alone does not move it (scene_ms 1000)
        e.tick(0.6);
        assert_eq!(e.output()[0], 20, "the beat moved it to step 2 and the clock did not");
        // not listening: the scene runs on its own timing again
        e.stop_hearing();
        e.tick(1.1);
        assert_eq!(e.output()[0], 10);
        // a beat given by hand (code 232) steps it, whatever is heard
        e.manual_beat();
        e.tick(0.0);
        assert_eq!(e.output()[0], 20);
    }

    /// "Record every channel" records what the layers set, not what the master, blackout or a running flash did to it
    /// on the way out.
    #[test]
    fn recording_every_channel_ignores_master_blackout_and_flashes() {
        let mut e = rig();
        let id = e.show.patch[0].id;
        e.selected = [id].into_iter().collect();
        e.set_channel(id, 0, 255);
        e.set_channel(id, 1, 200);
        e.master = 128;
        e.blackout = true;
        e.tick(0.025);
        assert_eq!(e.output()[0], 0, "blacked out");
        let st = e.capture_step(false, 1000, 0);
        assert_eq!((st.get(id, 0).map(|v| v.value), st.get(id, 1).map(|v| v.value)), (Some(255), Some(200)));
        e.blackout = false;
        e.master = 255;
        e.set_fx(crate::effects::Effect::new(crate::effects::FxKind::Flash, crate::effects::FxStyle::Together, vec![id]));
        for _ in 0..7 {
            e.tick(0.05);
            assert_eq!(e.capture_step(false, 1000, 0).get(id, 0).map(|v| v.value), Some(255), "the dimmer under the flash");
        }
    }

    /// A scene that plays once and then another: tapping the first again doesn't leave the second running in two
    /// slots for good, and stopping a scene stops it everywhere.
    #[test]
    fn a_then_chain_never_leaves_a_scene_running_twice() {
        let (mut e, _, _) = two_rigs();
        e.show.sequences[0].steps[0].scene_ms = 500;
        e.show.sequences[0].repeat = Repeat::Once;
        e.show.sequences[0].then = Some(1);
        e.play_scene(0).unwrap();
        e.tick(0.6);
        assert!(e.scene_slot(1).is_some());
        e.play_scene(0).unwrap();
        e.tick(0.6);
        let playing = (0..e.playbacks.len()).filter(|&i| e.playbacks[i].running && e.slot_scene(i) == Some(1)).count();
        assert_eq!(playing, 1, "the second chain finds it playing already");
        assert_eq!(e.stop_scene(1), 1);
        assert!(e.scene_slot(1).is_none());
    }

    /// Steps keep to the beat at the output rate: time past the end of a step counts in the next one.
    #[test]
    fn steps_do_not_drift_at_the_output_rate() {
        let (mut e, _, _) = two_rigs();
        e.show.sequences[0].steps = vec![Step { scene_ms: 500, ..e.show.sequences[0].steps[0].clone() }; 2];
        e.show.sequences[0].repeat = Repeat::Forever;
        e.show.cue.slots[0].options = crate::sequence::PlaybackOptions(flags::LOOP);
        e.show.cue.slots[0].sequence = Some(0);
        e.start_slot(0);
        let mut steps = 0;
        let mut last = e.playbacks[0].step;
        for _ in 0..2000 {
            e.tick(0.03);
            if e.playbacks[0].step != last {
                steps += 1;
                last = e.playbacks[0].step;
            }
        }
        assert_eq!(steps, 120, "60 s of 500 ms steps (it used to lose a few)");
    }
}
