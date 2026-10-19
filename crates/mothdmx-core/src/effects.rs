//! Effects: lights flashing, fading, changing colour or moving, all together or taking turns (a chase, back and
//! forth, a can-can, from the middle out, at random), at a speed in beats per minute.
//!
//! An effect belongs to a step (`Step::effects`) and plays with it wherever the step plays (cue, shows, override
//! buttons); while a look is being made it runs live on the selected lights (`Engine::fx`) and "Add as new step"
//! records it. For each of its lights an effect works out a brightness level (Flash, Fade) or where it is in its round
//! (Rainbow, movement) from the time; `Effect::apply` turns that into channel values over what the channels are
//! without it, so a flash goes up to the brightness that was set and a movement goes round where the light points.

use crate::fixture::{ChannelRole as R, FixtureDef, PatchedFixture};
use crate::show::Show;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FxKind {
    /// Brightness on and off.
    #[default]
    Flash,
    /// Brightness fading up and down.
    Fade,
    /// Through the colours of the rainbow.
    Rainbow,
    /// Turning left and right (pan).
    Pan,
    /// Leaning up and down (tilt): a can-can with moving heads.
    Tilt,
    /// Going round in a circle.
    Circle,
}

/// What an effect changes. A light has one effect of each group: a new one takes the light from the old one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FxGroup {
    Brightness,
    Colour,
    Movement,
}

impl FxKind {
    pub const ALL: [FxKind; 6] = [FxKind::Flash, FxKind::Fade, FxKind::Rainbow, FxKind::Pan, FxKind::Tilt, FxKind::Circle];

    pub fn name(self) -> &'static str {
        match self {
            FxKind::Flash => "Flash",
            FxKind::Fade => "Fade",
            FxKind::Rainbow => "Rainbow",
            FxKind::Pan => "Side to side",
            FxKind::Tilt => "Up and down",
            FxKind::Circle => "Circle",
        }
    }

    pub fn group(self) -> FxGroup {
        match self {
            FxKind::Flash | FxKind::Fade => FxGroup::Brightness,
            FxKind::Rainbow => FxGroup::Colour,
            FxKind::Pan | FxKind::Tilt | FxKind::Circle => FxGroup::Movement,
        }
    }

    /// Flash and Fade light the lights in turns (one turn per beat); the others go round continuously.
    pub fn pulses(self) -> bool {
        self.group() == FxGroup::Brightness
    }
}

/// How the lights of an effect take turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FxStyle {
    /// All at the same time.
    #[default]
    Together,
    /// One after the other, first to last.
    Chase,
    /// First to last and back again.
    Bounce,
    /// Every other light: odd ones, then even ones.
    CanCan,
    /// From the middle out to both ends.
    Middle,
    /// In a different random order every round.
    Random,
}

impl FxStyle {
    pub const ALL: [FxStyle; 6] = [FxStyle::Together, FxStyle::Chase, FxStyle::Bounce, FxStyle::CanCan, FxStyle::Middle, FxStyle::Random];

    pub fn name(self) -> &'static str {
        match self {
            FxStyle::Together => "All together",
            FxStyle::Chase => "Chase",
            FxStyle::Bounce => "Back and forth",
            FxStyle::CanCan => "Can-can",
            FxStyle::Middle => "From the middle",
            FxStyle::Random => "Random",
        }
    }
}

/// Beats one round of a colour or movement effect takes (a bar).
pub const ROUND_BEATS: f64 = 4.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub kind: FxKind,
    #[serde(default)]
    pub style: FxStyle,
    /// The lights, in the order they take turns.
    pub fixtures: Vec<u32>,
    /// Beats per minute. Flash and Fade flash once a beat (a chase moves on one light a beat); colour and movement
    /// go round once every `ROUND_BEATS`.
    pub bpm: f32,
    /// Flash and Fade: how long each light stays on, in beats.
    pub length: f32,
    /// Flash and Fade: how bright the lights stay between flashes; movement: how far they move. 0-255.
    pub amount: u8,
    /// The other way round: a chase from the last light to the first, from the ends in to the middle.
    #[serde(default)]
    pub reverse: bool,
}

impl Effect {
    /// A new effect with the usual settings for its kind and style.
    pub fn new(kind: FxKind, style: FxStyle, fixtures: Vec<u32>) -> Effect {
        let (bpm, amount) = match kind.group() {
            FxGroup::Brightness => (if kind == FxKind::Flash { 120.0 } else { 60.0 }, 0),
            FxGroup::Colour => (60.0, 0),
            FxGroup::Movement => (60.0, 96),
        };
        Effect { kind, style, fixtures, bpm, length: Effect::usual_length(kind, style), amount, reverse: false }
    }

    /// How long each light is usually on: half a beat for flashing together, a whole beat for a chase (one light
    /// after the other with no gap), two beats for a fading chase (a smooth wave).
    pub fn usual_length(kind: FxKind, style: FxStyle) -> f32 {
        match (kind, style) {
            (FxKind::Flash, FxStyle::Together) => 0.5,
            (FxKind::Flash, _) => 1.0,
            (_, FxStyle::Together) => 1.0,
            _ => 2.0,
        }
    }

    fn beats(&self, t: f64) -> f64 {
        t.max(0.0) * self.bpm.clamp(1.0, 1200.0) as f64 / 60.0
    }

    /// Turns per round and the turns light `i` gets (its place in the order), `b` beats in.
    fn turns(&self, i: usize, b: f64) -> (usize, Vec<usize>) {
        let n = self.fixtures.len().max(1);
        let (k, mut v) = match self.style {
            FxStyle::Together => (1, vec![0]),
            FxStyle::Chase => (n, vec![i]),
            FxStyle::Bounce if n < 3 => (n, vec![i]),
            FxStyle::Bounce => {
                let k = 2 * n - 2;
                (k, if i == 0 || i == n - 1 { vec![i] } else { vec![i, k - i] })
            }
            FxStyle::CanCan => (2, vec![i % 2]),
            FxStyle::Middle => ((n - 1) / 2 + 1, vec![(2 * i).abs_diff(n - 1) / 2]),
            FxStyle::Random => {
                // a new order every round: lights sorted by a number made from the round and the light
                let round = (b / n as f64).floor() as i64 as u64;
                let key = |j: usize| mix(round.wrapping_mul(0x9E37_79B9).wrapping_add(j as u64));
                let rank = (0..n).filter(|&j| key(j) < key(i) || (key(j) == key(i) && j < i)).count();
                (n, vec![rank])
            }
        };
        if self.reverse {
            for x in &mut v {
                *x = k - 1 - *x;
            }
        }
        (k, v)
    }

    /// Brightness of light `i` (its place in `fixtures`) `t` seconds in, 0-1 (Flash and Fade).
    pub fn level(&self, i: usize, t: f64) -> f32 {
        let b = self.beats(t);
        let (k, visits) = self.turns(i, b);
        let len = (self.length.max(0.02) as f64).min(k as f64);
        let c = b.rem_euclid(k as f64);
        let mut since: Vec<f64> = visits.iter().map(|&v| (c - v as f64).rem_euclid(k as f64)).collect();
        if self.style == FxStyle::Random {
            // a new order every round: this round's turn once it has come, and the end of last round's turn (a fade is
            // longer than a beat), so a light never jumps from full to off when the order changes
            since = vec![if c >= visits[0] as f64 { c - visits[0] as f64 } else { f64::INFINITY }];
            if b >= k as f64 {
                since.push(c + k as f64 - self.turns(i, b - k as f64).1[0] as f64);
            }
        }
        since
            .iter()
            .map(|&since| match self.kind {
                _ if since >= len => 0.0,
                FxKind::Flash => 1.0,
                _ => (PI * since / len).sin(),
            })
            .fold(0.0, f64::max) as f32
    }

    /// Where light `i` is in its round `t` seconds in, 0-1 (colour and movement).
    pub fn phase(&self, i: usize, t: f64) -> f64 {
        let n = self.fixtures.len().max(1);
        let x = match self.style {
            FxStyle::Together => 0.0,
            FxStyle::Chase => i as f64 / n as f64,
            FxStyle::Bounce if n > 1 => i as f64 / (2 * (n - 1)) as f64,
            FxStyle::Bounce => 0.0,
            FxStyle::CanCan => (i % 2) as f64 * 0.5,
            FxStyle::Middle => (2 * i).abs_diff(n - 1) as f64 / (2 * n) as f64,
            FxStyle::Random => mix(i as u64 + 1) as f64 / u64::MAX as f64,
        };
        let x = if self.reverse { -x } else { x };
        (self.beats(t) / ROUND_BEATS - x).rem_euclid(1.0)
    }

    /// The channel values the effect gives `t` seconds after it started: `(slot, value)` for each channel it changes,
    /// worked out from what the channel is without it (`now(slot)`).
    pub fn apply(&self, t: f64, show: &Show, now: impl Fn(usize) -> u8) -> Vec<(usize, u8)> {
        let mut out = Vec::new();
        for (i, &id) in self.fixtures.iter().enumerate() {
            let Some(f) = show.fixture(id) else { continue };
            let d = show.def_of(f);
            match self.kind.group() {
                FxGroup::Brightness => brightness(d, f, self.level(i, t), self.amount, &now, &mut out),
                FxGroup::Colour => {
                    colour(d, f, rainbow(self.phase(i, t)), &mut out);
                    // an LED PAR showing one of its colour presets ignores its LEDs: back to colour mixing
                    if let Some((mc, _)) = preset_shown(d, f, &now) {
                        out.push((f.slot(mc), d.channels[mc].default));
                    }
                }
                FxGroup::Movement => {
                    let a = self.phase(i, t) * TAU;
                    let (p, tl) = match self.kind {
                        FxKind::Pan => (Some(a.sin()), None),
                        FxKind::Tilt => (None, Some(a.sin())),
                        _ => (Some(a.sin()), Some(a.cos())),
                    };
                    let swing = self.amount as f64 / 255.0 * 0.25 * 65535.0;
                    for (axis, fine, k) in [(R::Pan, R::PanFine, p), (R::Tilt, R::TiltFine, tl)] {
                        if let (Some(c), Some(k)) = (d.find(axis), k) {
                            let fc = d.find(fine);
                            let base = ((now(f.slot(c)) as u32) << 8 | fc.map(|x| now(f.slot(x)) as u32).unwrap_or(0)) as f64;
                            let v = (base + k * swing).round().clamp(0.0, 65535.0) as u32;
                            out.push((f.slot(c), (v >> 8) as u8));
                            if let Some(x) = fc {
                                out.push((f.slot(x), (v & 0xFF) as u8));
                            }
                        }
                    }
                }
            }
        }
        out
    }
}

/// Colour LEDs, dimmed together on lights with no dimmer or shutter.
const LEDS: [R; 7] = [R::Red, R::Green, R::Blue, R::White, R::White2, R::Amber, R::Uv];

/// Brightness `level` (0-1, raised to `low` between flashes): through the dimmer, up to the brightness that was set
/// (full when it was off), opening a closed shutter; else the shutter open or closed; else the colour LEDs.
fn brightness(d: &FixtureDef, f: &PatchedFixture, level: f32, low: u8, now: &impl Fn(usize) -> u8, out: &mut Vec<(usize, u8)>) {
    let low = low as f32 / 255.0;
    let l = low + (1.0 - low) * level.clamp(0.0, 1.0);
    let (closed, open) = d.shutter();
    let shutter = d.find(R::Shutter).map(|c| f.slot(c));
    let dims: Vec<usize> = d.channels.iter().enumerate().filter(|(_, c)| c.role == R::Intensity).map(|(i, _)| f.slot(i)).collect();
    if !dims.is_empty() {
        let (zero, full) = d.intensity_range;
        for s in dims {
            let top = match now(s) {
                v if v == zero => full,
                v => v,
            };
            out.push((s, (zero as f32 + (top as f32 - zero as f32) * l).round() as u8));
        }
        if let Some(s) = shutter.filter(|&s| now(s) == closed) {
            out.push((s, open));
        }
    } else if let Some(s) = shutter {
        out.push((s, if l >= 0.5 { open } else { closed }));
    } else if let Some((mc, (r, g, b))) = preset_shown(d, f, now) {
        // an LED PAR on a colour preset: its LEDs do nothing there, so mix the preset's colour and dim that
        out.push((f.slot(mc), d.channels[mc].default));
        for (role, v) in [(R::Red, r), (R::Green, g), (R::Blue, b), (R::White, 0), (R::White2, 0), (R::Amber, 0), (R::Uv, 0)] {
            if let Some(c) = d.find(role) {
                out.push((f.slot(c), (v as f32 * l).round() as u8));
            }
        }
    } else {
        for c in LEDS.iter().filter_map(|r| d.find(*r)) {
            let s = f.slot(c);
            out.push((s, (now(s) as f32 * l).round() as u8));
        }
    }
}

/// The mode channel and the colour, when an LED PAR is showing one of its colour presets (`now` is what it is set to).
pub fn preset_shown(d: &FixtureDef, f: &PatchedFixture, now: &impl Fn(usize) -> u8) -> Option<(usize, (u8, u8, u8))> {
    let (mc, presets) = d.presets_mode()?;
    let w = d.color_wheels.first()?;
    d.same_mode(mc, now(f.slot(mc)), presets).then(|| d.wheel_colour(w, now(f.slot(w.channel))).map(|c| (mc, c))).flatten()
}

/// Add effect `fx` to `list`: its lights leave the effect of the same group (brightness, colour or movement) they were
/// in, so each light has one of each.
pub fn add_effect(list: &mut Vec<Effect>, fx: Effect) {
    let group = fx.kind.group();
    for other in list.iter_mut().filter(|o| o.kind.group() == group) {
        other.fixtures.retain(|id| !fx.fixtures.contains(id));
    }
    list.retain(|o| !o.fixtures.is_empty());
    list.push(fx);
}

/// A colour of the rainbow, `h` 0-1 round it.
pub fn rainbow(h: f64) -> (u8, u8, u8) {
    let x = h.rem_euclid(1.0) * 6.0;
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (c((x - 3.0).abs() - 1.0), c(2.0 - (x - 2.0).abs()), c(2.0 - (x - 4.0).abs()))
}

/// Hue (0-1) of a colour, None for whites and greys.
fn hue((r, g, b): (u8, u8, u8)) -> Option<f64> {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    if mx <= 0.0 || (mx - mn) / mx < 0.35 {
        return None;
    }
    let d = mx - mn;
    let h = if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    Some(h / 6.0)
}

/// Colour `c` on a light: its red / green / blue (white, amber and UV off), its cyan / magenta / yellow, or the slot
/// of its colour wheel nearest in hue.
fn colour(d: &FixtureDef, f: &PatchedFixture, (r, g, b): (u8, u8, u8), out: &mut Vec<(usize, u8)>) {
    let mut set = |role: R, v: u8| {
        if let Some(c) = d.find(role) {
            out.push((f.slot(c), v));
        }
    };
    if d.has_rgb() {
        for (role, v) in [(R::Red, r), (R::Green, g), (R::Blue, b), (R::White, 0), (R::White2, 0), (R::Amber, 0), (R::Uv, 0)] {
            set(role, v);
        }
    } else if d.find(R::Cyan).is_some() {
        for (role, v) in [(R::Cyan, 255 - r), (R::Magenta, 255 - g), (R::Yellow, 255 - b)] {
            set(role, v);
        }
    } else if let Some((ch, v)) = nearest_hue(d, (r, g, b)) {
        out.push((f.slot(ch), v));
    }
}

/// The slot of the first colour wheel nearest in hue to colour `c` (any colour slot, however far): (channel, value).
/// None for whites and greys, or a wheel without colours.
pub fn nearest_hue(d: &FixtureDef, c: (u8, u8, u8)) -> Option<(usize, u8)> {
    let (w, want) = (d.color_wheels.first()?, hue(c)?);
    w.slots
        .iter()
        .filter_map(|s| match s.colours()[..] {
            [one] => hue(one).map(|h| ((h - want).abs().min(1.0 - (h - want).abs()), s.value)),
            _ => None,
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, v)| (w.channel, v))
}

/// A well-mixed number from `x` (splitmix64), for random orders that stay the same within a round.
pub fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(kind: FxKind, style: FxStyle, n: u32) -> Effect {
        Effect::new(kind, style, (1..=n).collect())
    }

    /// Which lights are on (level above a half) `beat` beats in, at 60 BPM (a beat a second).
    fn on(e: &Effect, beat: f64) -> Vec<usize> {
        let e = Effect { bpm: 60.0, ..e.clone() };
        (0..e.fixtures.len()).filter(|&i| e.level(i, beat + 0.01) > 0.5).collect()
    }

    #[test]
    fn flashing_together_is_on_for_half_a_beat() {
        let e = fx(FxKind::Flash, FxStyle::Together, 3);
        assert_eq!(on(&e, 0.0), vec![0, 1, 2]);
        assert_eq!(on(&e, 0.6), Vec::<usize>::new());
        assert_eq!(on(&e, 1.0), vec![0, 1, 2]);
    }

    #[test]
    fn chases_take_turns() {
        let chase = fx(FxKind::Flash, FxStyle::Chase, 4);
        let turns: Vec<Vec<usize>> = (0..5).map(|b| on(&chase, b as f64)).collect();
        assert_eq!(turns, vec![vec![0], vec![1], vec![2], vec![3], vec![0]]);
        let back = Effect { reverse: true, ..chase.clone() };
        assert_eq!(on(&back, 0.0), vec![3]);
        let bounce = fx(FxKind::Flash, FxStyle::Bounce, 4);
        let turns: Vec<Vec<usize>> = (0..7).map(|b| on(&bounce, b as f64)).collect();
        assert_eq!(turns, vec![vec![0], vec![1], vec![2], vec![3], vec![2], vec![1], vec![0]]);
        let cancan = fx(FxKind::Flash, FxStyle::CanCan, 4);
        assert_eq!((on(&cancan, 0.0), on(&cancan, 1.0)), (vec![0, 2], vec![1, 3]));
        let middle = fx(FxKind::Flash, FxStyle::Middle, 5);
        let turns: Vec<Vec<usize>> = (0..3).map(|b| on(&middle, b as f64)).collect();
        assert_eq!(turns, vec![vec![2], vec![1, 3], vec![0, 4]]);
        // random: every light once a round
        let random = fx(FxKind::Flash, FxStyle::Random, 5);
        let mut seen: Vec<usize> = (0..5).flat_map(|b| on(&random, b as f64)).collect();
        seen.sort();
        assert_eq!(seen, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn fading_rises_and_falls_and_speed_follows_the_bpm() {
        let e = Effect { bpm: 60.0, ..fx(FxKind::Fade, FxStyle::Together, 1) };
        assert!(e.level(0, 0.0) < 0.01);
        assert!((e.level(0, 0.5) - 1.0).abs() < 0.01);
        assert!(e.level(0, 0.25) > 0.6 && e.level(0, 0.25) < 0.8);
        let fast = Effect { bpm: 120.0, ..e.clone() };
        assert!((fast.level(0, 0.25) - 1.0).abs() < 0.01, "twice the speed: the top a quarter of a second in");
    }

    #[test]
    fn waves_spread_the_lights_round() {
        let e = Effect { bpm: 60.0, ..fx(FxKind::Tilt, FxStyle::Chase, 4) };
        let ph: Vec<f64> = (0..4).map(|i| e.phase(i, 0.0)).collect();
        assert_eq!(ph, vec![0.0, 0.75, 0.5, 0.25]);
        let cancan = fx(FxKind::Tilt, FxStyle::CanCan, 4);
        assert_eq!((0..4).map(|i| cancan.phase(i, 0.0)).collect::<Vec<_>>(), vec![0.0, 0.5, 0.0, 0.5]);
        assert_eq!(rainbow(0.0), (255, 0, 0));
        assert_eq!(rainbow(1.0 / 3.0), (0, 255, 0));
        assert_eq!(rainbow(2.0 / 3.0), (0, 0, 255));
    }

    /// Lights fading in a random order never jump from full to off when the order changes at the end of a round.
    #[test]
    fn a_random_fade_has_no_jumps() {
        let e = Effect { bpm: 60.0, ..Effect::new(FxKind::Fade, FxStyle::Random, vec![1, 2, 3, 4]) };
        for i in 0..4 {
            let mut t = 0.0;
            while t < 20.0 {
                let jump = (e.level(i, t + 0.01) - e.level(i, t)).abs();
                assert!(jump < 0.1, "light {i} jumps by {jump} at {t:.2} s");
                t += 0.01;
            }
        }
    }
}
