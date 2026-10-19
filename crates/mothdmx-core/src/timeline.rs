//! Shows: scenes laid out on a timeline, in tracks stacked like tracks in music software.
//!
//! A `Timeline` ("show" in the app) has tracks; a track holds clips; a clip plays one scene (a `Sequence`) from its
//! start for its length, repeating the scene to fill it, at its own speed, fading in and out over what is below it.
//! The top track is on top: where two tracks set the same channel, the higher one wins (by its fade weight).
//! The engine plays a timeline as a layer above the cue (`Engine::play_show`), below override buttons and the
//! programmer. Times are in milliseconds; a tempo (BPM) gives the grid and snapping.

use crate::sequence::{ChannelMode, Repeat, Sequence, Step, StepValue};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    pub name: String,
    /// Top track first (it is drawn at the top and wins over the ones below).
    pub tracks: Vec<Track>,
    /// Beats per minute for the grid, snapping and "fit to the beat".
    #[serde(default = "default_bpm")]
    pub bpm: f32,
    /// Start again from the beginning at the end (files from before `repeat`; kept in step with it).
    #[serde(default)]
    pub looping: bool,
    /// How often it plays (`repeat()` reads it with `looping`).
    #[serde(default = "once")]
    pub repeat: Repeat,
    /// Show to play when it has finished (index into `Show::timelines`); None = stop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<usize>,
}

fn default_bpm() -> f32 {
    120.0
}

fn once() -> Repeat {
    Repeat::Once
}

fn one() -> f32 {
    1.0
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline {
            name: "Show 1".into(),
            tracks: vec![Track::named("Track 1"), Track::named("Track 2")],
            bpm: 120.0,
            looping: false,
            repeat: Repeat::Once,
            then: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Track {
    pub name: String,
    pub clips: Vec<Clip>,
    /// Muted tracks don't play.
    #[serde(default)]
    pub mute: bool,
}

impl Track {
    pub fn named(name: &str) -> Track {
        Track { name: name.into(), ..Default::default() }
    }
}

/// A scene on a track.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    /// Index into `Show::sequences`.
    pub scene: usize,
    pub start_ms: u32,
    /// How long it plays; the scene repeats to fill it.
    pub len_ms: u32,
    #[serde(default)]
    pub fade_in_ms: u32,
    #[serde(default)]
    pub fade_out_ms: u32,
    /// How fast the scene runs (1 = as recorded; "fit to the beat" sets it).
    #[serde(default = "one")]
    pub speed: f32,
}

impl Clip {
    pub fn new(scene: usize, start_ms: u32, len_ms: u32) -> Clip {
        Clip { scene, start_ms, len_ms: len_ms.max(100), fade_in_ms: 0, fade_out_ms: 0, speed: 1.0 }
    }

    pub fn end_ms(&self) -> u32 {
        self.start_ms + self.len_ms
    }

    /// Keep the fades inside the clip (after its length changed): the fade in first, the fade out in what is left.
    pub fn fit_fades(&mut self) {
        self.fade_in_ms = self.fade_in_ms.min(self.len_ms);
        self.fade_out_ms = self.fade_out_ms.min(self.len_ms - self.fade_in_ms);
    }

    /// How much the clip shows at `t_ms` (0 outside it, rising over the fade in, falling over the fade out).
    pub fn weight(&self, t_ms: f64) -> f32 {
        let (s, e) = (self.start_ms as f64, self.end_ms() as f64);
        if t_ms < s || t_ms >= e {
            return 0.0;
        }
        let up = if self.fade_in_ms > 0 { ((t_ms - s) / self.fade_in_ms as f64).min(1.0) } else { 1.0 };
        let down = if self.fade_out_ms > 0 { ((e - t_ms) / self.fade_out_ms as f64).min(1.0) } else { 1.0 };
        up.min(down) as f32
    }
}

/// One round of a scene, in ms.
pub fn scene_ms(seq: &Sequence) -> u32 {
    seq.steps.iter().map(|s| s.scene_ms.max(1)).sum::<u32>().max(1)
}

fn lerp(a: u8, b: u8, t: f64) -> u8 {
    (a as f64 + (b as f64 - a as f64) * t.clamp(0.0, 1.0)).round() as u8
}

/// The step a scene is on `t` seconds into it (it loops), and how far into that step it is (seconds).
pub fn step_at(seq: &Sequence, t: f64) -> Option<(usize, f64)> {
    let n = seq.steps.len();
    if n == 0 {
        return None;
    }
    let mut tt = t.rem_euclid(scene_ms(seq) as f64 / 1000.0);
    let mut i = 0;
    while i + 1 < n && tt >= seq.steps[i].scene_ms.max(1) as f64 / 1000.0 {
        tt -= seq.steps[i].scene_ms.max(1) as f64 / 1000.0;
        i += 1;
    }
    Some((i, tt))
}

/// What a scene sets `t` seconds into it (it loops): `set(fixture, channel, value, snap)` for every channel of the
/// step it is on. Fade channels fade from what the step before gave them, over the step's fade time; `snap` channels
/// (wheels, gobos, strobe, modes: recorded as Snap) jump.
pub fn scene_at(seq: &Sequence, t: f64, mut set: impl FnMut(u32, usize, u8, bool)) {
    let n = seq.steps.len();
    let Some((i, tt)) = step_at(seq, t) else { return };
    let step = &seq.steps[i];
    let prev = &seq.steps[(i + n - 1) % n];
    for v in &step.values {
        let val = match v.mode {
            ChannelMode::Off => continue,
            ChannelMode::Snap => v.value,
            ChannelMode::Fade if step.fade_ms == 0 => v.value,
            ChannelMode::Fade => {
                let from = prev.get(v.fixture, v.channel).filter(|p| p.mode != ChannelMode::Off).map(|p| p.value).unwrap_or(v.value);
                lerp(from, v.value, tt * 1000.0 / step.fade_ms as f64)
            }
        };
        set(v.fixture, v.channel, val, v.mode == ChannelMode::Snap);
    }
}

impl Timeline {
    pub fn named(name: &str) -> Timeline {
        Timeline { name: name.into(), ..Default::default() }
    }

    /// How often it plays (a show saved with "Loop" on repeats forever).
    pub fn repeat(&self) -> Repeat {
        if self.looping {
            Repeat::Forever
        } else {
            self.repeat
        }
    }

    pub fn set_repeat(&mut self, r: Repeat) {
        self.repeat = r;
        self.looping = r == Repeat::Forever;
    }

    /// The clips playing at `t` seconds, bottom track first, each with its weight (fade in / out) and how far into its
    /// scene it is (seconds, at the clip's speed).
    pub fn playing(&self, t: f64) -> Vec<(&Clip, f32, f64)> {
        let ms = t * 1000.0;
        let mut out = Vec::new();
        for track in self.tracks.iter().rev().filter(|tr| !tr.mute) {
            let mut on: Vec<&Clip> = track.clips.iter().filter(|c| c.weight(ms) > 0.0).collect();
            on.sort_by_key(|c| c.start_ms);
            out.extend(on.into_iter().map(|c| (c, c.weight(ms), (ms - c.start_ms as f64) / 1000.0 * c.speed.max(0.05) as f64)));
        }
        out
    }

    /// Where the last clip ends, in ms.
    pub fn length_ms(&self) -> u32 {
        self.tracks.iter().flat_map(|t| t.clips.iter().map(|c| c.end_ms())).max().unwrap_or(0)
    }

    pub fn beat_ms(&self) -> f64 {
        60_000.0 / self.bpm.clamp(20.0, 300.0) as f64
    }

    /// `ms` on the nearest beat.
    pub fn snap(&self, ms: f64) -> u32 {
        let b = self.beat_ms();
        ((ms / b).round() * b).max(0.0) as u32
    }

    /// What the show sets at `t` seconds: `set(fixture, channel, value, weight, snap)` for every clip playing, bottom
    /// track first, so each one goes over what came before it by its weight (fade in / out). `snap` channels (wheels,
    /// gobos, strobe, modes) shouldn't be blended: they take the clip's value for as long as it plays, so a colour
    /// wheel doesn't sweep through the other colours during a fade.
    pub fn sample(&self, t: f64, scenes: &[Sequence], mut set: impl FnMut(u32, usize, u8, f32, bool)) {
        for (c, w, local) in self.playing(t) {
            let Some(seq) = scenes.get(c.scene) else { continue };
            scene_at(seq, local, |f, ch, v, snap| set(f, ch, v, w, snap));
        }
    }

    /// The speed that makes one round of `seq` last a whole number of beats (at least one).
    pub fn beat_speed(&self, seq: &Sequence) -> f32 {
        let round = scene_ms(seq) as f64;
        let beats = (round / self.beat_ms()).round().max(1.0);
        (round / (beats * self.beat_ms())) as f32
    }

    /// Clips `idx` of track `track` (sorted by start) joined, one after the other, into one scene: each clip's
    /// scene repeated over its length at its speed, a pause where there is a gap. The caller adds the scene and
    /// calls `replace_with`.
    pub fn merged_scene(&self, track: usize, idx: &[usize], scenes: &[Sequence], name: &str) -> Option<Sequence> {
        let tr = self.tracks.get(track)?;
        let mut clips: Vec<&Clip> = idx.iter().filter_map(|&i| tr.clips.get(i)).collect();
        if clips.len() < 2 {
            return None;
        }
        clips.sort_by_key(|c| c.start_ms);
        let mut steps: Vec<Step> = Vec::new();
        let mut at = clips[0].start_ms;
        for c in clips {
            if c.start_ms > at {
                // a gap: nothing set
                steps.push(Step { scene_ms: c.start_ms - at, ..Default::default() });
            }
            let seq = scenes.get(c.scene)?;
            let speed = c.speed.max(0.05);
            // the scene's steps, repeated until the clip ends (a clip starting before the last one ended is cut short)
            let mut left = c.end_ms().saturating_sub(c.start_ms.max(at));
            'fill: while left > 0 && !seq.steps.is_empty() {
                for st in &seq.steps {
                    let len = ((st.scene_ms.max(1) as f32 / speed).round() as u32).max(1).min(left);
                    let fade = ((st.fade_ms as f32 / speed).round() as u32).min(len);
                    let values: Vec<StepValue> = st.values.clone();
                    steps.push(Step { values, scene_ms: len, fade_ms: fade, effects: st.effects.clone() });
                    left -= len;
                    if left == 0 {
                        break 'fill;
                    }
                }
            }
            at = at.max(c.end_ms());
        }
        Some(Sequence::new(name, steps))
    }

    /// Put one clip of scene `scene` where clips `idx` of `track` were (from the first start to the last end), keeping
    /// the first one's fade in and the last one's fade out.
    pub fn replace_with(&mut self, track: usize, idx: &[usize], scene: usize) -> Option<usize> {
        let tr = self.tracks.get_mut(track)?;
        let mut picked: Vec<Clip> = idx.iter().filter_map(|&i| tr.clips.get(i).copied()).collect();
        if picked.is_empty() {
            return None;
        }
        picked.sort_by_key(|c| c.start_ms);
        let (first, last) = (picked[0], picked[picked.len() - 1]);
        let end = picked.iter().map(|c| c.end_ms()).max().unwrap_or(last.end_ms());
        let mut keep: Vec<Clip> = tr.clips.iter().enumerate().filter(|(i, _)| !idx.contains(i)).map(|(_, c)| *c).collect();
        let merged = Clip { scene, start_ms: first.start_ms, len_ms: end - first.start_ms, fade_in_ms: first.fade_in_ms, fade_out_ms: last.fade_out_ms, speed: 1.0 };
        keep.push(merged);
        keep.sort_by_key(|c| c.start_ms);
        let at = keep.iter().position(|c| *c == merged);
        tr.clips = keep;
        at
    }

    /// Show `removed` was deleted: what comes after this one follows it.
    pub fn show_removed(&mut self, removed: usize) {
        self.then = match self.then {
            Some(i) if i == removed => None,
            Some(i) if i > removed => Some(i - 1),
            other => other,
        };
    }

    /// Scene indices above `removed` move down by one (a scene was deleted); clips of the deleted scene go.
    pub fn scene_removed(&mut self, removed: usize) {
        for tr in &mut self.tracks {
            tr.clips.retain(|c| c.scene != removed);
            for c in &mut tr.clips {
                if c.scene > removed {
                    c.scene -= 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(steps: &[(u8, ChannelMode, u32, u32)]) -> Sequence {
        Sequence::new(
            "S",
            steps
                .iter()
                .map(|&(v, mode, scene_ms, fade_ms)| Step { values: vec![StepValue { fixture: 1, channel: 0, value: v, mode }], scene_ms, fade_ms, ..Default::default() })
                .collect(),
        )
    }

    fn value_at(seq: &Sequence, t: f64) -> Option<u8> {
        let mut out = None;
        scene_at(seq, t, |_, _, v, _| out = Some(v));
        out
    }

    #[test]
    fn scenes_step_fade_and_loop() {
        let s = scene(&[(0, ChannelMode::Snap, 1000, 0), (200, ChannelMode::Fade, 1000, 500)]);
        assert_eq!(scene_ms(&s), 2000);
        assert_eq!(value_at(&s, 0.5), Some(0));
        // half way through the fade from 0 to 200
        assert_eq!(value_at(&s, 1.25), Some(100));
        assert_eq!(value_at(&s, 1.9), Some(200));
        // loops
        assert_eq!(value_at(&s, 2.5), Some(0));
        let off = scene(&[(10, ChannelMode::Off, 1000, 0)]);
        assert_eq!(value_at(&off, 0.1), None, "Off channels are left alone");
    }

    #[test]
    fn clips_fade_in_and_out() {
        let c = Clip { fade_in_ms: 1000, fade_out_ms: 500, ..Clip::new(0, 1000, 4000) };
        assert_eq!(c.weight(500.0), 0.0);
        assert_eq!(c.weight(1500.0), 0.5);
        assert_eq!(c.weight(3000.0), 1.0);
        assert_eq!(c.weight(4750.0), 0.5);
        assert_eq!(c.weight(5000.0), 0.0);
    }

    #[test]
    fn the_top_track_goes_over_the_ones_below() {
        let scenes = vec![scene(&[(100, ChannelMode::Snap, 1000, 0)]), scene(&[(200, ChannelMode::Snap, 1000, 0)])];
        let mut tl = Timeline::default();
        tl.tracks[1].clips.push(Clip::new(0, 0, 4000));
        tl.tracks[0].clips.push(Clip { fade_in_ms: 1000, ..Clip::new(1, 1000, 2000) });
        let at = |tl: &Timeline, t: f64| {
            let mut v = 0.0f32;
            tl.sample(t, &scenes, |_, _, x, w, _| v += (x as f32 - v) * w);
            v.round() as u8
        };
        assert_eq!(at(&tl, 0.5), 100);
        assert_eq!(at(&tl, 1.5), 150, "half way through the top clip's fade in");
        assert_eq!(at(&tl, 2.5), 200);
        assert_eq!(at(&tl, 3.5), 100, "the top clip has ended");
        assert_eq!(tl.length_ms(), 4000);
        tl.tracks[1].mute = true;
        assert_eq!(at(&tl, 0.5), 0, "a muted track plays nothing");
    }

    #[test]
    fn merging_joins_clips_one_after_the_other() {
        let scenes = vec![scene(&[(10, ChannelMode::Snap, 1000, 0), (20, ChannelMode::Snap, 1000, 0)]), scene(&[(30, ChannelMode::Snap, 500, 0)])];
        let mut tl = Timeline::default();
        // scene 0 for 3 s (one and a half rounds), a 1 s gap, scene 1 for 1 s at double speed
        tl.tracks[0].clips.push(Clip { fade_in_ms: 200, ..Clip::new(0, 1000, 3000) });
        tl.tracks[0].clips.push(Clip { fade_out_ms: 300, speed: 2.0, ..Clip::new(1, 5000, 1000) });
        let m = tl.merged_scene(0, &[0, 1], &scenes, "A + B").unwrap();
        let lens: Vec<u32> = m.steps.iter().map(|s| s.scene_ms).collect();
        assert_eq!(lens, vec![1000, 1000, 1000, 1000, 250, 250, 250, 250]);
        assert!(m.steps[3].values.is_empty(), "the gap is a pause");
        let before = |t: f64| {
            let mut v = None;
            tl.sample(t, &scenes, |_, _, x, _, _| v = Some(x));
            v
        };
        let samples: Vec<Option<u8>> = [1.5, 2.5, 3.5, 5.1, 5.4].iter().map(|&t| before(t)).collect();
        let idx = tl.replace_with(0, &[0, 1], 2).unwrap();
        let c = tl.tracks[0].clips[idx];
        assert_eq!((c.start_ms, c.len_ms, c.fade_in_ms, c.fade_out_ms), (1000, 5000, 200, 300));
        // the merged scene plays the same as the two clips did
        let all = [scenes[0].clone(), scenes[1].clone(), m];
        for (t, want) in [1.5, 2.5, 3.5, 5.1, 5.4].iter().zip(samples) {
            let mut v = None;
            tl.sample(*t, &all, |_, _, x, _, _| v = Some(x));
            assert_eq!(v, want, "at {t}");
        }
    }

    #[test]
    fn snapping_and_fitting_to_the_beat() {
        let tl = Timeline { bpm: 120.0, ..Timeline::default() };
        assert_eq!(tl.snap(1260.0), 1500);
        assert_eq!(tl.snap(1240.0), 1000);
        // a 1.2 s scene fits two beats (1 s) when it runs 1.2× faster
        let s = scene(&[(1, ChannelMode::Snap, 1200, 0)]);
        assert!((tl.beat_speed(&s) - 1.2).abs() < 1e-4);
    }

    #[test]
    fn deleting_a_scene_updates_the_clips() {
        let mut tl = Timeline::default();
        tl.tracks[0].clips = vec![Clip::new(0, 0, 1000), Clip::new(1, 1000, 1000), Clip::new(2, 2000, 1000)];
        tl.scene_removed(1);
        let s: Vec<usize> = tl.tracks[0].clips.iter().map(|c| c.scene).collect();
        assert_eq!(s, vec![0, 1]);
    }
}
