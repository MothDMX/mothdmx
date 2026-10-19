//! The shape of a song, learned by listening: the first time a song plays (with its place in the song known: Windows'
//! player or recognising it), the Auto DJ writes down how big the music is every second, where the listener heard a
//! breakdown or a build-up and the exact moments of the drops (`Recorder`). From that it works out the song's parts
//! (`SongMap::parts`: intro, groove, peak, build, drop, breakdown, outro, with their start times). The next time the
//! song plays, the Auto DJ knows when every drop and breakdown comes, even for songs the AI doesn't know: the build-up
//! starts four bars before a drop and the flash lands on it (`AutoDj::parts`).
//!
//! Maps are kept per computer next to the AI's song plans (`MapCache`, `autodj_maps.json`); each play is merged in
//! (`SongMap::merge`), so a drop heard twice is surer than one heard once.

use crate::autodj::part_cat;
use crate::autodj::looks::Cat;
use crate::songs::SongSection;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The version maps are worked out with (older ones are worked out again from their seconds).
pub const MAP_VERSION: u32 = 1;
/// Seconds of music heard before a play is worth keeping.
pub const MIN_HEARD: usize = 30;
/// Two drops this close (seconds) are the same drop.
const SAME_DROP: f32 = 3.0;
/// The longest song kept (seconds).
const LONGEST: usize = 1800;

/// What the listener said a second was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Kind {
    /// Not heard (skipped, not music, the position wasn't known).
    #[default]
    None = 0,
    Groove = 1,
    Build = 2,
    Breakdown = 3,
}

impl Kind {
    fn from_u8(v: u8) -> Kind {
        match v {
            1 => Kind::Groove,
            2 => Kind::Build,
            3 => Kind::Breakdown,
            _ => Kind::None,
        }
    }
}

/// A drop and how many plays heard it.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Drop {
    /// Seconds into the song.
    pub at: f32,
    pub heard: u32,
}

/// The shape of one song.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SongMap {
    pub version: u32,
    /// "Deeper · Kanine", for the screens.
    pub name: String,
    /// Times it was heard (merged).
    pub plays: u32,
    /// How big the music was each second, 1-255 (0: never heard).
    pub energy: Vec<u8>,
    /// What each second was (`Kind` as a number).
    pub kinds: Vec<u8>,
    /// How many plays heard each second (a drop counts against the plays that were there to hear it).
    pub seen: Vec<u8>,
    pub drops: Vec<Drop>,
    /// Its tempo as heard.
    pub bpm: f32,
    /// The song's length, when the player said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<f32>,
    /// Its parts, worked out from the above.
    pub parts: Vec<SongSection>,
    /// When it was last heard (seconds since 1970), to forget the oldest songs first.
    pub stamp: u64,
}

impl SongMap {
    /// Seconds heard.
    pub fn heard(&self) -> usize {
        self.energy.iter().filter(|e| **e > 0).count()
    }

    /// The drops sure enough to light (heard in at least half the plays that heard that moment of the song), in order.
    pub fn sure_drops(&self) -> Vec<f32> {
        let there = |at: f32| -> u32 {
            let (a, b) = ((at - 2.0).max(0.0) as usize, (at + 2.0) as usize);
            match self.seen.get(a..=b.min(self.seen.len().saturating_sub(1))) {
                Some(s) if !s.is_empty() => s.iter().copied().max().unwrap_or(0) as u32,
                // (maps from before `seen`)
                _ => self.plays,
            }
        };
        let mut v: Vec<f32> = self.drops.iter().filter(|d| d.heard >= there(d.at).div_ceil(2).max(1)).map(|d| d.at).collect();
        v.sort_by(f32::total_cmp);
        v
    }

    /// The song has a shape worth following: a drop or a breakdown, or parts of clearly different sizes.
    pub fn useful(&self) -> bool {
        self.parts.iter().any(|p| matches!(part_cat(&p.part, p.energy), Some(Cat::Drop | Cat::Breakdown | Cat::Build)))
    }

    /// "2 drops (0:46, 2:31) · 1 breakdown · 3 plays".
    pub fn summary(&self) -> String {
        let count = |name: &str| self.parts.iter().filter(|p| p.part == name).count();
        let drops = self.parts.iter().filter(|p| p.part == "drop").map(|p| mmss(p.at)).collect::<Vec<_>>();
        let mut bits = Vec::new();
        match drops.len() {
            0 => bits.push("no drops".to_string()),
            1 => bits.push(format!("a drop at {}", drops[0])),
            n => bits.push(format!("{n} drops ({})", drops.join(", "))),
        }
        match count("breakdown") {
            0 => {}
            1 => bits.push("1 breakdown".into()),
            n => bits.push(format!("{n} breakdowns")),
        }
        bits.push(if self.plays == 1 { "heard once".into() } else { format!("heard {} times", self.plays) });
        bits.join(" · ")
    }

    /// Take in another play of the same song: energies averaged (the newer play counts as much as two older ones at
    /// most), what each second was from the newer play where it heard it, drops matched up.
    pub fn merge(&mut self, new: &SongMap) {
        let n = self.plays.clamp(1, 2) as u32;
        let len = self.energy.len().max(new.energy.len());
        // (maps from before `seen`: every heard second was heard by all its plays)
        if self.seen.len() < self.energy.len() {
            self.seen = self.energy.iter().map(|e| if *e > 0 { self.plays.min(255) as u8 } else { 0 }).collect();
        }
        self.energy.resize(len, 0);
        self.kinds.resize(len, 0);
        self.seen.resize(len, 0);
        for i in 0..new.energy.len() {
            let (a, b) = (self.energy[i], new.energy[i]);
            if b == 0 {
                continue;
            }
            self.energy[i] = if a == 0 { b } else { ((a as u32 * n + b as u32) / (n + 1)).max(1) as u8 };
            self.seen[i] = self.seen[i].saturating_add(1);
            if new.kinds.get(i).copied().unwrap_or(0) != 0 {
                self.kinds[i] = new.kinds[i];
            }
        }
        for d in &new.drops {
            match self.drops.iter_mut().find(|x| (x.at - d.at).abs() < SAME_DROP) {
                Some(x) => {
                    x.at = (x.at * x.heard as f32 + d.at * d.heard as f32) / (x.heard + d.heard) as f32;
                    x.heard += d.heard;
                }
                None => self.drops.push(*d),
            }
        }
        self.drops.sort_by(|a, b| a.at.total_cmp(&b.at));
        self.plays += new.plays.max(1);
        if new.bpm > 0.0 {
            self.bpm = new.bpm;
        }
        if new.duration.is_some() {
            self.duration = new.duration;
        }
        if !new.name.is_empty() {
            self.name = new.name.clone();
        }
        self.stamp = self.stamp.max(new.stamp);
        self.work_out();
    }

    /// Work out the song's parts from what was heard each second and the drops.
    pub fn work_out(&mut self) {
        self.version = MAP_VERSION;
        let len = self.energy.len();
        if len == 0 {
            self.parts.clear();
            return;
        }
        let energy = |i: usize| -> Option<f32> { self.energy.get(i).filter(|e| **e > 0).map(|e| (*e - 1) as f32 / 254.0) };
        // what each second was, a short wobble (under 3 s) smoothed out; unheard seconds take their neighbours' kind
        let mut kind: Vec<Kind> = (0..len).map(|i| Kind::from_u8(self.kinds.get(i).copied().unwrap_or(0))).collect();
        let mut last = Kind::Groove;
        for k in kind.iter_mut() {
            if *k == Kind::None {
                *k = last;
            } else {
                last = *k;
            }
        }
        let runs = |kind: &[Kind]| -> Vec<(usize, usize, Kind)> {
            let mut out: Vec<(usize, usize, Kind)> = Vec::new();
            for (i, k) in kind.iter().enumerate() {
                match out.last_mut() {
                    Some(r) if r.2 == *k => r.1 = i + 1,
                    _ => out.push((i, i + 1, *k)),
                }
            }
            out
        };
        for (a, b, _) in runs(&kind) {
            if b - a < 3 {
                let around = if a > 0 { Some(kind[a - 1]) } else { kind.get(b).copied() };
                if let Some(k) = around {
                    kind[a..b].fill(k);
                }
            }
        }
        let drops = self.sure_drops();
        // a part starts at every change of kind and at every drop
        let mut cuts: Vec<(f32, &'static str)> = Vec::new();
        for (a, _, k) in runs(&kind) {
            let name = match k {
                Kind::Build => "build",
                Kind::Breakdown => "breakdown",
                _ => "groove",
            };
            cuts.push((a as f32, name));
        }
        for d in &drops {
            // the drop ends a breakdown or build-up: its part starts on the drop itself
            cuts.retain(|(at, name)| !(*name == "groove" && (*at - d).abs() < 4.0));
            cuts.push((*d, "drop"));
        }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        // a groove that goes on long after a drop: the drop's part ends where the music settles (8 s below 0.6)
        let mut parts: Vec<SongSection> = Vec::new();
        for (k, (at, name)) in cuts.iter().enumerate() {
            let end = cuts.get(k + 1).map(|c| c.0).unwrap_or(len as f32);
            let mean = |a: f32, b: f32| {
                let v: Vec<f32> = (a.max(0.0) as usize..(b as usize).min(len)).filter_map(energy).collect();
                if v.is_empty() {
                    0.5
                } else {
                    v.iter().sum::<f32>() / v.len() as f32
                }
            };
            if *name == "drop" {
                // where it settles
                let mut settle = None;
                let mut low = 0;
                for i in (*at as usize + 8)..(end as usize).min(len) {
                    if energy(i).is_some_and(|e| e < 0.6) {
                        low += 1;
                        if low >= 8 {
                            settle = Some((i + 1 - 8) as f32);
                            break;
                        }
                    } else {
                        low = 0;
                    }
                }
                parts.push(SongSection { at: *at, part: "drop".into(), energy: mean(*at, settle.unwrap_or(end)).max(0.85), look: String::new() });
                if let Some(s) = settle {
                    parts.push(SongSection { at: s, part: "groove".into(), energy: mean(s, end), look: String::new() });
                }
            } else {
                parts.push(SongSection { at: *at, part: name.to_string(), energy: mean(*at, end), look: String::new() });
            }
        }
        // grooves by how big they are: peaks, calm parts, the intro and the outro
        let n = parts.len();
        for i in 0..n {
            if parts[i].part != "groove" {
                continue;
            }
            let e = parts[i].energy;
            parts[i].part = if i == 0 && e < 0.6 && n > 1 {
                "intro".into()
            } else if i == n - 1 && i > 0 && e < 0.45 {
                "outro".into()
            } else if e >= 0.75 {
                "peak".into()
            } else {
                "groove".into()
            };
        }
        // a groove that fades into the end of the song: the outro starts where it gets quiet
        if let Some(last) = parts.last().cloned() {
            if matches!(last.part.as_str(), "groove" | "peak") {
                let mut start = None;
                for i in (last.at as usize..len).rev() {
                    match energy(i) {
                        Some(e) if e < 0.4 => start = Some(i),
                        Some(_) => break,
                        None => {}
                    }
                }
                if let Some(s) = start.filter(|s| len - s >= 8 && *s as f32 > last.at + 8.0) {
                    parts.push(SongSection { at: s as f32, part: "outro".into(), energy: 0.3, look: String::new() });
                }
            }
        }
        // the same part twice in a row is one part
        parts.dedup_by(|b, a| {
            if a.part == b.part && a.part != "drop" {
                a.energy = (a.energy + b.energy) / 2.0;
                true
            } else {
                false
            }
        });
        for p in parts.iter_mut() {
            p.at = (p.at * 10.0).round() / 10.0;
            p.energy = (p.energy * 100.0).round() / 100.0;
        }
        self.parts = parts;
    }
}

/// 83 → "1:23".
pub fn mmss(s: f32) -> String {
    let s = s.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

// ----------------------------------------------------------------- recording

/// One play being written down.
#[derive(Debug, Clone, Default)]
pub struct Recorder {
    /// The song's key and name.
    pub key: String,
    pub name: String,
    /// Each second: the energy heard added up, how many times, and how often it was each kind.
    secs: Vec<(f32, u16, [u16; 4])>,
    drops: Vec<f32>,
    bpm: f32,
    duration: Option<f32>,
    /// Where the song was last (a jump back is another play).
    last_t: f64,
}

impl Recorder {
    pub fn new(key: &str, name: &str, duration: Option<f32>) -> Recorder {
        Recorder { key: key.to_string(), name: name.to_string(), duration, ..Recorder::default() }
    }

    /// The song went back to an earlier place (`t`, seconds): another play from here.
    pub fn went_back(&self, t: f64) -> bool {
        t + 5.0 < self.last_t
    }

    /// The song is `t` seconds in (nothing heard to write down).
    pub fn at(&mut self, t: f64) {
        self.last_t = t;
    }

    /// What was heard at `t` seconds into the song.
    pub fn hear(&mut self, t: f64, energy: f32, kind: Kind, bpm: f32) {
        self.last_t = t;
        if !(0.0..LONGEST as f64).contains(&t) {
            return;
        }
        let i = t as usize;
        if self.secs.len() <= i {
            self.secs.resize(i + 1, (0.0, 0, [0; 4]));
        }
        let s = &mut self.secs[i];
        s.0 += energy.clamp(0.0, 1.0);
        s.1 += 1;
        s.2[kind as usize] += 1;
        if bpm > 0.0 {
            self.bpm = bpm;
        }
    }

    /// A drop heard at `t` seconds into the song.
    pub fn drop_at(&mut self, t: f64) {
        if (0.0..LONGEST as f64).contains(&t) && !self.drops.iter().any(|d| (d - t as f32).abs() < SAME_DROP) {
            self.drops.push(t as f32);
        }
    }

    /// Seconds heard so far.
    pub fn heard(&self) -> usize {
        self.secs.iter().filter(|s| s.1 > 0).count()
    }

    /// The play written down as a map (None: too little heard to keep).
    pub fn finish(&self, stamp: u64) -> Option<SongMap> {
        if self.heard() < MIN_HEARD {
            return None;
        }
        let energy = self.secs.iter().map(|s| if s.1 == 0 { 0 } else { 1 + (s.0 / s.1 as f32 * 254.0).round().clamp(0.0, 254.0) as u8 }).collect();
        let seen = self.secs.iter().map(|s| u8::from(s.1 > 0)).collect();
        let kinds = self
            .secs
            .iter()
            .map(|s| if s.1 == 0 { 0 } else { (1..4).max_by_key(|k| s.2[*k]).filter(|k| s.2[*k] > 0).unwrap_or(1) as u8 })
            .collect();
        let mut m = SongMap {
            version: MAP_VERSION,
            name: self.name.clone(),
            plays: 1,
            energy,
            kinds,
            seen,
            drops: self.drops.iter().map(|d| Drop { at: *d, heard: 1 }).collect(),
            bpm: self.bpm,
            duration: self.duration,
            parts: Vec::new(),
            stamp,
        };
        m.work_out();
        Some(m)
    }
}

// ----------------------------------------------------------------- kept on this computer

/// Maps of the songs heard, by `NowPlaying::key`, in a JSON file.
#[derive(Default)]
pub struct MapCache {
    path: Option<PathBuf>,
    maps: BTreeMap<String, SongMap>,
}

/// Most songs kept (the least recently heard go first).
const KEEP: usize = 2000;

impl MapCache {
    pub fn load(path: Option<PathBuf>) -> MapCache {
        let mut maps: BTreeMap<String, SongMap> = path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        for m in maps.values_mut() {
            if m.version < MAP_VERSION {
                m.work_out();
            }
        }
        MapCache { path, maps }
    }

    pub fn get(&self, key: &str) -> Option<&SongMap> {
        self.maps.get(key)
    }

    pub fn len(&self) -> usize {
        self.maps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.maps.is_empty()
    }

    /// Take in a play of `key` (merged with the plays before) and write the file. The map as it is now.
    pub fn add(&mut self, key: &str, play: SongMap) -> SongMap {
        let m = match self.maps.get_mut(key) {
            Some(m) => {
                m.merge(&play);
                m.clone()
            }
            None => {
                self.maps.insert(key.to_string(), play.clone());
                play
            }
        };
        while self.maps.len() > KEEP {
            let oldest = self.maps.iter().min_by_key(|(_, v)| v.stamp).map(|(k, _)| k.clone());
            match oldest {
                Some(k) => self.maps.remove(&k),
                None => break,
            };
        }
        self.save();
        m
    }

    /// Forget a song's shape.
    pub fn forget(&mut self, key: &str) {
        if self.maps.remove(key).is_some() {
            self.save();
        }
    }

    fn save(&self) {
        let Some(p) = &self.path else { return };
        if let Ok(json) = serde_json::to_vec(&self.maps) {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A song like the D&B track the listener was tried on: a groove, a breakdown from 0:32, the drop at 0:46, big to
    /// 1:30, a second breakdown and drop, and a fade-out.
    fn play(drop2: f32) -> SongMap {
        let mut r = Recorder::new("dj|tune", "Tune · DJ", Some(200.0));
        let mut t = 0.0;
        while t < 200.0 {
            let (e, k) = match t {
                t if t < 8.0 => (0.4, Kind::Groove),
                t if t < 32.0 => (0.55, Kind::Groove),
                t if t < 46.0 => (0.12, Kind::Breakdown),
                t if t < 90.0 => (0.92, Kind::Groove),
                t if t < 120.0 => (0.55, Kind::Groove),
                t if t < 130.0 => (0.15, Kind::Breakdown),
                t if t < drop2 as f64 => (0.6, Kind::Build),
                t if t < 180.0 => (0.93, Kind::Groove),
                _ => (0.25, Kind::Groove),
            };
            // a wobble now and then
            let k = if (t as usize) % 37 == 0 && k == Kind::Groove { Kind::Build } else { k };
            r.hear(t, e, k, 174.0);
            t += 0.25;
        }
        r.drop_at(46.02);
        r.drop_at(drop2 as f64);
        r.finish(1).unwrap()
    }

    #[test]
    fn a_play_becomes_the_songs_parts() {
        let m = play(140.0);
        let names: Vec<(String, f32)> = m.parts.iter().map(|p| (p.part.clone(), p.at)).collect();
        let at = |n: &str| m.parts.iter().filter(|p| p.part == n).map(|p| p.at).collect::<Vec<_>>();
        assert_eq!(at("drop"), vec![46.0, 140.0], "{names:?}");
        assert_eq!(at("breakdown"), vec![32.0, 120.0], "{names:?}");
        assert_eq!(at("build"), vec![130.0], "{names:?}");
        assert_eq!(m.parts[0].part, "intro", "{names:?}");
        assert!(at("groove").iter().any(|t| (88.0..=92.0).contains(t)), "the drop settles into the groove: {names:?}");
        assert_eq!(m.parts.last().unwrap().part, "outro", "{names:?}");
        assert!(m.useful());
        assert!(m.summary().contains("2 drops (0:46, 2:20)"), "{}", m.summary());
        // energies kept: big after the drop, small in the breakdown
        assert!(m.parts.iter().find(|p| p.part == "drop").unwrap().energy > 0.85);
        assert!(m.parts.iter().find(|p| p.part == "breakdown").unwrap().energy < 0.2);
    }

    #[test]
    fn plays_are_merged_and_drops_heard_once_of_three_dont_count() {
        let mut m = play(140.0);
        m.merge(&play(140.6));
        assert_eq!(m.plays, 2);
        let d: Vec<f32> = m.sure_drops();
        assert_eq!(d.len(), 2);
        assert!((d[1] - 140.3).abs() < 0.01, "averaged: {d:?}");
        // a third play hears a stray drop at 1:00
        let mut third = play(140.3);
        third.drops.push(Drop { at: 60.0, heard: 1 });
        m.merge(&third);
        assert_eq!(m.plays, 3);
        assert_eq!(m.sure_drops().len(), 2, "heard once in three plays: not lit");
        assert!(m.summary().contains("heard 3 times"));
        // two plays stopped before the first drop (skipped through): it is still as sure
        let mut short = Recorder::new("dj|tune", "Tune · DJ", None);
        for i in 0..40 {
            short.hear(i as f64, 0.5, Kind::Groove, 174.0);
        }
        let short = short.finish(2).unwrap();
        m.merge(&short);
        m.merge(&short);
        assert_eq!(m.plays, 5);
        assert_eq!(m.sure_drops().len(), 2, "the plays that weren't there don't count against it: {:?}", m.drops);
    }

    #[test]
    fn too_little_isnt_kept_and_maps_are_saved() {
        let mut r = Recorder::new("a|b", "B · A", None);
        for i in 0..20 {
            r.hear(i as f64, 0.5, Kind::Groove, 120.0);
        }
        assert!(r.finish(1).is_none());
        assert!(r.went_back(3.0) && !r.went_back(18.0));
        let dir = std::env::temp_dir().join(format!("mothdmx-maps-{}", std::process::id()));
        let file = dir.join("autodj_maps.json");
        let mut c = MapCache::load(Some(file.clone()));
        c.add("dj|tune", play(140.0));
        let m = c.add("dj|tune", play(140.0));
        assert_eq!(m.plays, 2);
        let again = MapCache::load(Some(file));
        assert_eq!(again.get("dj|tune").map(|m| m.plays), Some(2));
        assert_eq!(again.get("dj|tune").unwrap().parts, m.parts);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A song that grooves along the whole way (like the house track tried): no drops or breakdowns, so nothing to
    /// follow; the fade at the end is its outro.
    #[test]
    fn a_flat_song_has_no_shape_to_follow() {
        let mut r = Recorder::new("x|y", "Y · X", None);
        for i in 0..300 {
            let e = if i > 285 { 0.2 } else { 0.55 };
            r.hear(i as f64, e, Kind::Groove, 129.0);
        }
        let m = r.finish(1).unwrap();
        assert!(!m.useful(), "{:?}", m.parts);
        assert_eq!(m.parts.last().unwrap().part, "outro");
    }
}
