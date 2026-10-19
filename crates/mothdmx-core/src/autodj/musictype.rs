//! The kind of music playing, when the user says (`AutoDjSettings::music`). The show then always plays to that music's
//! tempo and feel: the tempo heard is taken only where it fits the music's range (half or double of it brought into
//! the range: drum & bass heard at 87 is 174), the beat clock carries on at the last good tempo when the listener loses
//! the beat or hears something else (a 2/3 rhythm, a breakdown, vocals it takes for talking), the vocals never turn the
//! show into the calm "someone's talking" light, and the looks never get calmer than the music.

use super::Style;
use serde::{Deserialize, Serialize};

/// What kind of music plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MusicType {
    /// It listens and works the music out by itself.
    #[default]
    Auto,
    DrumAndBass,
    Dance,
    Techno,
    Trance,
    Rave,
    Dubstep,
    HipHop,
    RnB,
    Pop,
    Rock,
    Disco,
    Latin,
    Chill,
}

/// How a kind of music is played: its tempos (BPM) and how big the show is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Feel {
    /// The tempos it has, and the usual one (played until a beat is heard).
    pub from: f32,
    pub to: f32,
    pub usual: f32,
    /// The show is never calmer than this while the music plays (0-1 energy), and this much bigger than it sounds.
    pub floor: f32,
    pub lift: f32,
    /// The style "Song by song" plays it in (when the AI doesn't know the song).
    pub style: Style,
}

const fn feel(from: f32, to: f32, usual: f32, floor: f32, lift: f32, style: Style) -> Feel {
    Feel { from, to, usual, floor, lift, style }
}

impl MusicType {
    pub const ALL: [MusicType; 14] = [
        MusicType::Auto,
        MusicType::DrumAndBass,
        MusicType::Dance,
        MusicType::Techno,
        MusicType::Trance,
        MusicType::Rave,
        MusicType::Dubstep,
        MusicType::HipHop,
        MusicType::RnB,
        MusicType::Pop,
        MusicType::Rock,
        MusicType::Disco,
        MusicType::Latin,
        MusicType::Chill,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MusicType::Auto => "Work it out",
            MusicType::DrumAndBass => "Drum & bass",
            MusicType::Dance => "Dance / house",
            MusicType::Techno => "Techno",
            MusicType::Trance => "Trance",
            MusicType::Rave => "Rave / hardcore",
            MusicType::Dubstep => "Dubstep",
            MusicType::HipHop => "Hip-hop",
            MusicType::RnB => "R&B",
            MusicType::Pop => "Pop",
            MusicType::Rock => "Rock / indie",
            MusicType::Disco => "Disco / funk",
            MusicType::Latin => "Reggaeton / Latin",
            MusicType::Chill => "Chill / lo-fi",
        }
    }

    /// What it plays like, for a tooltip.
    pub fn tip(self) -> String {
        let what = match self {
            MusicType::Auto => return "It listens and works out the tempo and how big the music is by itself, song by song".into(),
            MusicType::DrumAndBass => "Drum & bass and jungle: fast and big, never read at half speed",
            MusicType::Dance => "House and dance music: a steady four-to-the-floor groove",
            MusicType::Techno => "Techno: driving and dark, big all night",
            MusicType::Trance => "Trance: big build-ups and euphoric drops",
            MusicType::Rave => "Rave, hardcore and hardstyle: fast, loud and wild",
            MusicType::Dubstep => "Dubstep and bass music: heavy drops",
            MusicType::HipHop => "Hip-hop: a laid-back beat, the vocals never stop the show",
            MusicType::RnB => "R&B: smooth and slow, the vocals never stop the show",
            MusicType::Pop => "Pop: a bit of everything",
            MusicType::Rock => "Rock and indie: live drums, big choruses",
            MusicType::Disco => "Disco and funk: a bouncy groove",
            MusicType::Latin => "Reggaeton and Latin: a bouncy beat",
            MusicType::Chill => "Chill-out and lo-fi: slow and gentle",
        };
        let f = self.feel();
        format!("{what} ({:.0}-{:.0} BPM)", f.from, f.to)
    }

    /// How it is played (Automatic: what the listener can hear at all, played as the Party style).
    pub fn feel(self) -> Feel {
        match self {
            MusicType::Auto => feel(60.0, 200.0, 120.0, 0.0, 0.0, Style::Party),
            MusicType::DrumAndBass => feel(160.0, 180.0, 174.0, 0.5, 0.1, Style::Club),
            MusicType::Dance => feel(115.0, 132.0, 124.0, 0.4, 0.05, Style::Club),
            MusicType::Techno => feel(122.0, 150.0, 130.0, 0.45, 0.1, Style::Club),
            MusicType::Trance => feel(126.0, 145.0, 138.0, 0.4, 0.05, Style::Club),
            MusicType::Rave => feel(135.0, 185.0, 150.0, 0.55, 0.15, Style::Club),
            MusicType::Dubstep => feel(135.0, 150.0, 140.0, 0.45, 0.1, Style::Club),
            MusicType::HipHop => feel(75.0, 112.0, 92.0, 0.3, 0.0, Style::Party),
            MusicType::RnB => feel(60.0, 110.0, 86.0, 0.2, -0.1, Style::Party),
            MusicType::Pop => feel(92.0, 135.0, 118.0, 0.3, 0.0, Style::Party),
            MusicType::Rock => feel(90.0, 160.0, 122.0, 0.35, 0.05, Style::Party),
            MusicType::Disco => feel(105.0, 130.0, 118.0, 0.35, 0.0, Style::Party),
            MusicType::Latin => feel(85.0, 105.0, 95.0, 0.35, 0.0, Style::Party),
            MusicType::Chill => feel(60.0, 100.0, 82.0, 0.0, -0.2, Style::Chilled),
        }
    }

    /// The user said what plays.
    pub fn set(self) -> bool {
        self != MusicType::Auto
    }

    /// A tempo heard, brought into this music's range: itself, double, half (or four times / a quarter) of it, the
    /// one nearest the usual tempo when more than one fits. None when none fits (a misheard rhythm, no beat).
    pub fn fold(self, bpm: f32) -> Option<f32> {
        if !(bpm.is_finite() && bpm > 0.0) {
            return None;
        }
        let f = self.feel();
        let (lo, hi) = (f.from * 0.97, f.to * 1.03);
        [1.0, 2.0, 0.5, 4.0, 0.25]
            .into_iter()
            .map(|m| bpm * m)
            .filter(|b| (lo..=hi).contains(b))
            .min_by(|a, b| (a / f.usual).log2().abs().total_cmp(&(b / f.usual).log2().abs()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tempo_heard_is_brought_into_the_musics_range() {
        // drum & bass heard at half speed is played at its own
        assert_eq!(MusicType::DrumAndBass.fold(87.5), Some(175.0));
        assert_eq!(MusicType::DrumAndBass.fold(174.0), Some(174.0));
        // two thirds of it (a rhythm misheard after a heavy drop) fits nowhere: the tempo held carries on
        assert_eq!(MusicType::DrumAndBass.fold(116.7), None);
        // R&B heard at double is played at its own; a house intro's kick on every other beat is the house tempo
        assert_eq!(MusicType::RnB.fold(160.0), Some(80.0));
        assert_eq!(MusicType::Dance.fold(63.0), Some(126.0));
        // where two fit, the one nearer the usual tempo
        assert_eq!(MusicType::Rave.fold(80.0), Some(160.0));
        assert_eq!(MusicType::Chill.fold(0.0), None);
        // every music's usual tempo is in its range
        for m in MusicType::ALL {
            let f = m.feel();
            assert!(f.from <= f.usual && f.usual <= f.to, "{}", m.name());
            assert_eq!(m.fold(f.usual), Some(f.usual), "{}", m.name());
        }
    }
}
