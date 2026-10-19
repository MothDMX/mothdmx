//! Song memory: looks the user loved during a song ("Love it"), with where in the song they played, so they come back
//! at the same moment the next time the song plays. A favourite track builds its own show; other songs still get fresh
//! looks. Saved in the location with the taste (`AutoDjSettings::memory`, written with the rig).

use super::looks::{Cat, Recipe};
use super::LookKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most songs remembered (the least recently loved are forgotten first).
pub const MAX_SONGS: usize = 200;
/// Most loved looks in one song (the least loved go first).
pub const MAX_LOOKS: usize = 16;
/// Two loves this close (seconds into the song) are the same moment: the newer look takes the older one's place.
pub const SAME_MOMENT: f32 = 6.0;

/// One loved look and where in the song it started.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Loved {
    /// Seconds into the song the look started.
    pub at: f32,
    /// The song's part then ("Chorus"), when the AI knows the song.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    /// It came right after a drop: it waits for the drop's flash.
    pub after_drop: bool,
    pub kind: LookKind,
    pub recipe: Recipe,
    pub cat: Cat,
    pub palette: Vec<[u8; 3]>,
    pub seed: u64,
    /// Times it was loved.
    pub loves: u32,
}

impl Loved {
    /// "Crossfire", "Lightning".
    pub fn name(&self) -> String {
        if self.kind == LookKind::Show {
            self.recipe.name.clone()
        } else {
            self.kind.name().to_string()
        }
    }
}

/// The loved looks of one song.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SongLoves {
    /// "Mr Brightside · The Killers", for the screens.
    pub name: String,
    /// In song order.
    pub looks: Vec<Loved>,
    /// When it was last loved (higher = later), to forget the oldest songs first.
    pub stamp: u64,
}

/// Every song's loved looks, by `NowPlaying::key`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SongMemory {
    pub songs: BTreeMap<String, SongLoves>,
    pub stamp: u64,
}

impl SongMemory {
    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
    }

    /// The loved looks of song `key`, in song order.
    pub fn looks(&self, key: &str) -> &[Loved] {
        self.songs.get(key).map(|s| s.looks.as_slice()).unwrap_or(&[])
    }

    /// Remember look `l` loved in song `key` (named `name`). A love close to an older one replaces it (the same look
    /// loved again counts up). Gives where in the song it is remembered (the older time for the same look).
    pub fn love(&mut self, key: &str, name: &str, mut l: Loved) -> f32 {
        self.stamp += 1;
        let song = self.songs.entry(key.to_string()).or_default();
        song.name = name.to_string();
        song.stamp = self.stamp;
        let at = if let Some(old) = song.looks.iter_mut().find(|o| (o.at - l.at).abs() < SAME_MOMENT) {
            if old.kind == l.kind && old.recipe.name == l.recipe.name {
                l.loves = old.loves + 1;
                l.at = old.at;
                if l.part.is_empty() {
                    l.part = std::mem::take(&mut old.part);
                }
            } else {
                l.loves = 1;
            }
            *old = l;
            old.at
        } else {
            l.loves = 1;
            let at = l.at;
            song.looks.push(l);
            at
        };
        song.looks.sort_by(|a, b| a.at.total_cmp(&b.at));
        while song.looks.len() > MAX_LOOKS {
            // the least loved, the earliest of those
            let k = (0..song.looks.len()).filter(|k| song.looks[*k].at != at).min_by_key(|k| song.looks[*k].loves).unwrap_or(0);
            song.looks.remove(k);
        }
        while self.songs.len() > MAX_SONGS {
            let Some(oldest) = self.songs.iter().min_by_key(|(_, s)| s.stamp).map(|(k, _)| k.clone()) else { break };
            self.songs.remove(&oldest);
        }
        at
    }

    /// Forget the loved look at `at` in song `key`, or the whole song (None). True when something was forgotten.
    pub fn forget(&mut self, key: &str, at: Option<f32>) -> bool {
        self.stamp += 1;
        match at {
            None => self.songs.remove(key).is_some(),
            Some(at) => {
                let Some(song) = self.songs.get_mut(key) else { return false };
                let before = song.looks.len();
                song.looks.retain(|l| (l.at - at).abs() > 0.01);
                let gone = song.looks.len() != before;
                if song.looks.is_empty() {
                    self.songs.remove(key);
                }
                gone
            }
        }
    }

    /// The loved look of song `key` that is due `t` seconds into it and hasn't played yet this time through (`done`):
    /// one starting within `lead` seconds or up to `late` seconds ago. A look that came after a drop waits for the drop
    /// (`after_drop`: the drop's flash is over) unless the drop is 2 s late (the listener didn't hear one this time).
    pub fn due(&self, key: &str, t: f32, lead: f32, late: f32, after_drop: bool, done: &[f32]) -> Option<&Loved> {
        self.looks(key)
            .iter()
            .filter(|l| !done.iter().any(|d| (d - l.at).abs() < 0.01))
            .filter(|l| {
                if l.after_drop && after_drop {
                    (l.at - 10.0..=l.at + 10.0).contains(&t)
                } else if l.after_drop {
                    (l.at + 2.0..=l.at + late.max(4.0)).contains(&t)
                } else {
                    (l.at - lead..=l.at + late).contains(&t)
                }
            })
            .min_by(|a, b| (a.at - t).abs().total_cmp(&(b.at - t).abs()))
    }
}

/// "1:23".
pub fn mmss(secs: f32) -> String {
    let s = secs.max(0.0).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(at: f32, name: &str) -> Loved {
        Loved { at, kind: LookKind::Show, recipe: Recipe { name: name.into(), ..Recipe::default() }, ..Loved::default() }
    }

    #[test]
    fn loves_close_together_are_one_moment() {
        let mut m = SongMemory::default();
        assert_eq!(m.love("a|b", "B · A", look(60.0, "Crossfire")), 60.0);
        // the same look loved again a little later: counts up, keeps its time
        assert_eq!(m.love("a|b", "B · A", look(63.0, "Crossfire")), 60.0);
        assert_eq!(m.looks("a|b")[0].loves, 2);
        // another look at that moment takes its place
        m.love("a|b", "B · A", look(61.0, "Ballyhoo"));
        assert_eq!(m.looks("a|b").len(), 1);
        assert_eq!(m.looks("a|b")[0].recipe.name, "Ballyhoo");
        m.love("a|b", "B · A", look(20.0, "Wall chase"));
        assert_eq!(m.looks("a|b").iter().map(|l| l.at).collect::<Vec<_>>(), vec![20.0, 61.0], "in song order");
        assert!(m.forget("a|b", Some(20.0)));
        assert_eq!(m.looks("a|b").len(), 1);
        assert!(m.forget("a|b", None));
        assert!(m.is_empty());
    }

    #[test]
    fn a_loved_look_is_due_at_its_moment_once() {
        let mut m = SongMemory::default();
        m.love("s", "S", look(30.0, "Crossfire"));
        let mut drop = look(90.0, "Fireworks");
        drop.after_drop = true;
        m.love("s", "S", drop);
        assert!(m.due("s", 25.0, 2.0, 8.0, false, &[]).is_none(), "too early");
        assert_eq!(m.due("s", 29.0, 2.0, 8.0, false, &[]).unwrap().at, 30.0);
        assert!(m.due("s", 29.0, 2.0, 8.0, false, &[30.0]).is_none(), "played already this time");
        assert!(m.due("s", 40.0, 2.0, 8.0, false, &[]).is_none(), "too late");
        // after the drop: when the drop comes, or a little after its time when none is heard
        assert!(m.due("s", 89.5, 2.0, 8.0, false, &[]).is_none());
        assert_eq!(m.due("s", 87.0, 2.0, 8.0, true, &[]).unwrap().at, 90.0);
        assert_eq!(m.due("s", 92.5, 2.0, 8.0, false, &[]).unwrap().at, 90.0);
        assert!(m.due("other", 30.0, 2.0, 8.0, false, &[]).is_none());
    }

    #[test]
    fn old_songs_are_forgotten_first() {
        let mut m = SongMemory::default();
        for k in 0..MAX_SONGS + 3 {
            m.love(&format!("song {k}"), "", look(10.0, "x"));
        }
        assert_eq!(m.songs.len(), MAX_SONGS);
        assert!(!m.songs.contains_key("song 0") && m.songs.contains_key(&format!("song {}", MAX_SONGS + 2)));
        for k in 0..MAX_LOOKS + 4 {
            m.love("big", "", look(k as f32 * 10.0, "x"));
        }
        assert_eq!(m.looks("big").len(), MAX_LOOKS);
    }
}
