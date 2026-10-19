//! The last minute of sound and light, for the Auto DJ's timeline: the waveform of what the listener heard (slices of
//! `music::WAVE_SECS`, with the beats, the drops and whether it was music, talking or quiet), the colour every light
//! showed at the time (and every channel, so a moment can be kept as a scene: `scene_at`), and what the Auto DJ did (a
//! new look, a new song). Times are the engine clock.

use crate::fixture::ChannelRole;
use crate::music::{WaveCol, WAVE_SECS};
use crate::sequence::{ChannelMode, Sequence, Step};
use crate::show::Show;
use std::collections::VecDeque;

/// Seconds kept.
pub const SPAN: f64 = 60.0;

/// One slice of the waveform and the lights at the time.
#[derive(Debug, Clone, PartialEq)]
pub struct Slice {
    /// When it was heard (engine clock, the end of the slice).
    pub at: f64,
    pub col: WaveCol,
    pub lights: Vec<LightAt>,
}

/// One light in a slice.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LightAt {
    pub id: u32,
    /// The colour it showed.
    pub colour: [u8; 3],
    /// Every channel's value (`Engine::look`: before master, blackout and the Super Overrides).
    pub values: Vec<u8>,
}

/// How a moment is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Keep {
    /// The lights as they were at that moment: one still step.
    #[default]
    Moment,
    /// The bar round it (first beat to the next first beat), moving: `BAR_STEPS` steps, colours and brightness switching
    /// on each, the heads gliding from one to the next.
    Bar,
}

/// Steps in a kept bar (four a beat).
pub const BAR_STEPS: usize = 16;

/// Something the Auto DJ did.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// A new look: its name and colours.
    Look { name: String, palette: Vec<[u8; 3]> },
    /// A new song started (its name).
    Song(String),
}

#[derive(Debug, Clone, Default)]
pub struct Wave {
    pub slices: VecDeque<Slice>,
    /// (when, what), oldest first.
    pub marks: VecDeque<(f64, Mark)>,
}

impl Wave {
    /// Slices that just came in at `now` (oldest first; they were heard one after another up to now). A batch that
    /// overlaps the last one is squeezed in after it (a few ms ahead of now at worst), so the times never go backwards.
    pub fn push(&mut self, now: f64, cols: &[WaveCol], lights: &[LightAt]) {
        let k = cols.len();
        for (i, col) in cols.iter().enumerate() {
            let mut at = now - (k - 1 - i) as f64 * WAVE_SECS;
            if let Some(last) = self.slices.back() {
                at = at.max(last.at + WAVE_SECS * 0.25);
            }
            self.slices.push_back(Slice { at, col: *col, lights: lights.to_vec() });
        }
        self.trim(now);
    }

    pub fn mark(&mut self, now: f64, m: Mark) {
        self.marks.push_back((now, m));
        self.trim(now);
    }

    /// Drops what is older than `SPAN` (but the look that was in force a minute ago stays).
    pub fn trim(&mut self, now: f64) {
        let cut = now - SPAN;
        while self.slices.front().is_some_and(|s| s.at < cut) {
            self.slices.pop_front();
        }
        let keep = self.marks.iter().rposition(|(at, m)| *at < cut && matches!(m, Mark::Look { .. }));
        let mut i = 0;
        self.marks.retain(|(at, _)| {
            let k = *at >= cut || Some(i) == keep;
            i += 1;
            k
        });
    }

    /// The look in force at `t` (the last look mark at or before it).
    pub fn look_at(&self, t: f64) -> Option<(&str, &[[u8; 3]])> {
        self.marks.iter().rev().filter(|(at, _)| *at <= t).find_map(|(_, m)| match m {
            Mark::Look { name, palette } => Some((name.as_str(), palette.as_slice())),
            Mark::Song(_) => None,
        })
    }

    /// The slice nearest `t`, if there is one within half a second.
    pub fn slice_at(&self, t: f64) -> Option<&Slice> {
        let i = self.slices.partition_point(|s| s.at < t);
        let near = [i.checked_sub(1), Some(i)].into_iter().flatten().filter_map(|j| self.slices.get(j));
        near.min_by(|a, b| (a.at - t).abs().total_cmp(&(b.at - t).abs())).filter(|s| (s.at - t).abs() < 0.5)
    }

    /// Something heard in the last `secs` seconds before `now`.
    pub fn recent(&self, now: f64, secs: f64) -> bool {
        self.slices.back().is_some_and(|s| s.at > now - secs)
    }

    /// The bar `t` is in: from the first beat of the bar at or before it to the next one (start, end). The bar still
    /// playing (no next first beat yet) gives the one before it. None without beats (talking, quiet) or when the bar
    /// is cut off by the left edge.
    pub fn bar_at(&self, t: f64) -> Option<(f64, f64)> {
        let firsts: Vec<f64> = self.slices.iter().filter(|s| s.col.beat == Some(0)).map(|s| s.at).collect();
        let i = firsts.partition_point(|&a| a <= t);
        let k = if i < firsts.len() { i } else { i.checked_sub(1)? };
        let (start, end) = (*firsts.get(k.checked_sub(1)?)?, firsts[k]);
        // a real bar: 4 beats from 60 to 200 BPM
        (1.1..=4.1).contains(&(end - start)).then_some((start, end))
    }

    /// The step of the lights at `t`: every channel of every light that is still patched (not lamp, reset or fog: a
    /// scene shouldn't switch those). The fixture's switch channels (wheels, gobos, modes) snap; with `glide_only` so
    /// does everything but pan / tilt, zoom and focus (a moving bar: flashes stay sharp, the heads glide).
    fn step_at(&self, t: f64, show: &Show, glide_only: bool) -> Option<Step> {
        use ChannelRole::*;
        let slice = self.slice_at(t)?;
        let mut st = Step { scene_ms: 1000, fade_ms: 0, ..Step::default() };
        for l in &slice.lights {
            let Some(f) = show.fixture(l.id) else { continue };
            let def = show.def_of(f);
            for (c, &v) in l.values.iter().enumerate().take(def.channel_count()) {
                let role = def.channels[c].role;
                if matches!(role, Lamp | Reset | Fog) {
                    continue;
                }
                let glides = matches!(role, Pan | PanFine | Tilt | TiltFine | Zoom | Focus);
                let snap = def.snaps(c) || (glide_only && !glides);
                st.set(l.id, c, v, if snap { ChannelMode::Snap } else { ChannelMode::Fade });
            }
        }
        (!st.values.is_empty()).then_some(st)
    }

    /// The lights at `t` as a scene called `name` (`Keep`). None when that moment (or its bar) isn't on the timeline.
    pub fn scene_at(&self, t: f64, show: &Show, keep: Keep, name: &str) -> Option<Sequence> {
        let steps = match keep {
            Keep::Moment => vec![self.step_at(t, show, false)?],
            Keep::Bar => {
                let (start, end) = self.bar_at(t)?;
                let len = (end - start) / BAR_STEPS as f64;
                let ms = (len * 1000.0).round() as u32;
                (0..BAR_STEPS)
                    .map(|k| {
                        let mut st = self.step_at(start + (k as f64 + 0.5) * len, show, true)?;
                        st.scene_ms = ms;
                        st.fade_ms = ms;
                        Some(st)
                    })
                    .collect::<Option<Vec<Step>>>()?
            }
        };
        let mut seq = Sequence::new(name, steps);
        seq.kept = true;
        Some(seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(peak: f32) -> WaveCol {
        WaveCol { peak, ..WaveCol::default() }
    }

    #[test]
    fn slices_are_spaced_back_from_now_and_keep_a_minute() {
        let mut w = Wave::default();
        w.push(10.0, &[col(0.1), col(0.2), col(0.3)], &[LightAt { id: 1, colour: [255, 0, 0], values: vec![255, 255, 0, 0] }]);
        let at: Vec<f64> = w.slices.iter().map(|s| s.at).collect();
        assert!((at[2] - 10.0).abs() < 1e-9 && (at[0] - (10.0 - 2.0 * WAVE_SECS)).abs() < 1e-9, "{at:?}");
        assert_eq!(w.slices[0].lights[0].colour, [255, 0, 0]);
        // a batch that came in late never goes back in time
        w.push(10.01, &[col(0.4), col(0.5)], &[]);
        let at: Vec<f64> = w.slices.iter().map(|s| s.at).collect();
        assert!(at.windows(2).all(|p| p[1] > p[0]), "{at:?}");
        assert!(at.iter().all(|&t| t <= 10.01 + WAVE_SECS), "{at:?}");
        // a minute later only the new ones are left
        let mut t = 10.0;
        while t < 75.0 {
            t += WAVE_SECS;
            w.push(t, &[col(0.6)], &[]);
        }
        assert!(w.slices.front().unwrap().at >= t - SPAN);
        let n = w.slices.len() as f64;
        assert!((n - SPAN / WAVE_SECS).abs() < 2.0, "{n}");
    }

    #[test]
    fn the_look_in_force_and_the_nearest_slice() {
        let mut w = Wave::default();
        w.mark(1.0, Mark::Look { name: "Pulse".into(), palette: vec![[255, 0, 0]] });
        w.mark(5.0, Mark::Song("Song".into()));
        w.mark(8.0, Mark::Look { name: "Wave".into(), palette: vec![[0, 0, 255]] });
        assert_eq!(w.look_at(0.5), None);
        assert_eq!(w.look_at(6.0).unwrap().0, "Pulse");
        assert_eq!(w.look_at(9.0).unwrap().0, "Wave");
        // the old look is still known a minute later while it is the one at the left edge
        w.trim(65.0);
        assert_eq!(w.look_at(6.0).unwrap().0, "Pulse");
        w.trim(66.0);
        assert_eq!(w.look_at(7.0).unwrap().0, "Pulse", "the song mark went, the look before it stays");
        w.trim(70.0);
        assert_eq!(w.look_at(69.0).unwrap().0, "Wave");
        assert_eq!(w.marks.len(), 1);

        w.push(70.0, &[col(0.1), col(0.9)], &[]);
        assert_eq!(w.slice_at(70.01).unwrap().col.peak, 0.9);
        assert_eq!(w.slice_at(70.0 - WAVE_SECS).unwrap().col.peak, 0.1);
        assert!(w.slice_at(80.0).is_none());
        assert!(w.recent(70.5, 1.0) && !w.recent(72.0, 1.0));
    }

    /// A head with pan, tilt, dimmer, lamp and a colour wheel channel; and 6 s of slices with a bar every 2 s, the
    /// pan going up with the time and the dimmer flashing on and off.
    fn rig() -> (Show, u32, Wave) {
        use crate::fixture::{ChannelDef, FixtureDef};
        let ch = |n: &str, role| ChannelDef { name: n.into(), role, ..Default::default() };
        let def = FixtureDef {
            model: "Head".into(),
            channels: vec![ch("Pan", ChannelRole::Pan), ch("Tilt", ChannelRole::Tilt), ch("Dimmer", ChannelRole::Intensity), ch("Lamp", ChannelRole::Lamp), ch("Colour", ChannelRole::Color1)],
            ..Default::default()
        };
        let mut show = Show::default();
        let d = show.add_def(def);
        let id = show.patch_fixtures(d, 1, 0, Some(1))[0];
        let mut w = Wave::default();
        let n = (6.0 / WAVE_SECS) as usize;
        for k in 0..n {
            let t = k as f64 * WAVE_SECS;
            let first = (t % 2.0) < WAVE_SECS && k > 0;
            let c = WaveCol { peak: 0.5, beat: first.then_some(0), ..WaveCol::default() };
            let pan = (t * 40.0) as u8;
            let dim = if (t * 4.0) as i64 % 2 == 0 { 255 } else { 0 };
            w.push(t, &[c], &[LightAt { id, colour: [255, 255, 255], values: vec![pan, 100, dim, 255, 30] }]);
        }
        (show, id, w)
    }

    #[test]
    fn a_moment_becomes_a_still_scene_without_lamp_or_reset() {
        let (show, id, w) = rig();
        let sc = w.scene_at(1.0, &show, Keep::Moment, "Big swing").unwrap();
        assert_eq!(sc.name, "Big swing");
        assert_eq!(sc.steps.len(), 1);
        let st = &sc.steps[0];
        assert_eq!(st.get(id, 0).unwrap().value, 40, "pan at 1 s");
        assert_eq!(st.get(id, 1).unwrap().value, 100);
        assert!(st.get(id, 3).is_none(), "the lamp isn't in a scene");
        assert_eq!(st.get(id, 4).unwrap().mode, ChannelMode::Snap, "the wheel switches");
        assert_eq!(st.get(id, 0).unwrap().mode, ChannelMode::Fade);
        // gone off the timeline, or a light that isn't patched any more
        assert!(w.scene_at(-5.0, &show, Keep::Moment, "x").is_none());
        let mut other = show.clone();
        other.patch.clear();
        assert!(w.scene_at(1.0, &other, Keep::Moment, "x").is_none());
    }

    #[test]
    fn a_bar_becomes_a_moving_scene_in_time_with_it() {
        let (show, id, w) = rig();
        let bar = w.bar_at(3.0).unwrap();
        assert!((bar.0 - 2.0).abs() < 0.1 && (bar.1 - 4.0).abs() < 0.1, "{bar:?}");
        // the bar still playing gives the last whole one
        assert_eq!(w.bar_at(5.5), w.bar_at(3.0));
        // before the first whole bar: none
        assert!(w.bar_at(1.0).is_none());
        let sc = w.scene_at(3.0, &show, Keep::Bar, "Bar").unwrap();
        assert_eq!(sc.steps.len(), BAR_STEPS);
        let step_ms = sc.steps[0].scene_ms;
        assert!((step_ms as i64 - 125).abs() <= 6, "{step_ms} ms a step");
        assert!(sc.steps.iter().all(|s| s.fade_ms == s.scene_ms));
        let pans: Vec<u8> = sc.steps.iter().map(|s| s.get(id, 0).unwrap().value).collect();
        assert!(pans.windows(2).all(|p| p[1] >= p[0]) && pans[0] >= 80 && pans[15] <= 160, "{pans:?}");
        assert_eq!(sc.steps[0].get(id, 0).unwrap().mode, ChannelMode::Fade, "the head glides");
        assert_eq!(sc.steps[0].get(id, 2).unwrap().mode, ChannelMode::Snap, "flashes stay sharp");
        let dims: Vec<u8> = sc.steps.iter().map(|s| s.get(id, 2).unwrap().value).collect();
        assert!(dims.contains(&0) && dims.contains(&255), "{dims:?}");

        // no beats (talking): no bar
        let mut talk = w.clone();
        for s in talk.slices.iter_mut() {
            s.col.beat = None;
        }
        assert!(talk.scene_at(3.0, &show, Keep::Bar, "x").is_none());
        assert!(talk.scene_at(3.0, &show, Keep::Moment, "x").is_some());
    }
}
