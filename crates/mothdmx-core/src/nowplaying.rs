//! What is playing on this computer, from Windows' media controls (the panel that shows the song when you press a
//! volume key): Spotify, a browser playing YouTube or BBC Sounds, Media Player... The Auto DJ uses the title and artist
//! to plan the show for the song (`songs`) and the play / pause state to know the music stopped on purpose.
//! Other systems have nothing to read: `read` gives None, and a song can be typed in instead.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct NowPlaying {
    /// The app it plays in ("Spotify", "Chrome").
    pub app: String,
    pub title: String,
    pub artist: String,
    /// Playing (not paused or stopped).
    pub playing: bool,
    /// Where the song is and how long it is (seconds), when the player says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f32>,
}

impl NowPlaying {
    /// A song typed in by hand ("Mr Brightside - The Killers" or just a title).
    pub fn typed(text: &str) -> Option<NowPlaying> {
        let t = text.trim();
        if t.is_empty() {
            return None;
        }
        let (title, artist) = match t.split_once(" - ").or_else(|| t.split_once(" – ")).or_else(|| t.split_once(" by ")) {
            Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
            None => (t.to_string(), String::new()),
        };
        Some(NowPlaying { app: "Typed in".into(), title: clip(&title, 120), artist: clip(&artist, 80), playing: true, position: None, duration: None })
    }

    /// "Mr Brightside · The Killers".
    pub fn label(&self) -> String {
        let title = clean_title(&self.title);
        if self.artist.trim().is_empty() {
            title
        } else {
            format!("{title} · {}", self.artist.trim())
        }
    }

    /// Which song it is, to remember what is known about it: lower case, without "(Official Video)" and the like.
    pub fn key(&self) -> String {
        let t = clean_title(&self.title).to_lowercase();
        let a = self.artist.trim().to_lowercase();
        // YouTube channels: "ArtistVEVO", "Artist - Topic"
        let a = a.trim_end_matches(" - topic").trim_end_matches("vevo").trim().to_string();
        format!("{a}|{t}")
    }

    /// Who made it, what it is called and who posted it, for the AI: a video titled "NGHTMRE & Jordin Sparks - No Air"
    /// posted by "UKF Drum & Bass" is "No Air" by NGHTMRE & Jordin Sparks, posted by a channel (which often says the
    /// version: a drum & bass channel posts drum & bass). Music players name the artist themselves: their "Song - 2019
    /// Remaster" stays as it is.
    pub fn credits(&self) -> (String, String, Option<String>) {
        const PLAYERS: [&str; 9] = ["Spotify", "Apple Music", "iTunes", "TIDAL", "Deezer", "Amazon Music", "Media Player", "Heard", "Typed in"];
        let title = clean_title(&self.title);
        let artist = self.artist.trim();
        let split = title.split_once(" - ").or_else(|| title.split_once(" – ")).map(|(a, b)| (a.trim(), b.trim()));
        let split = split.filter(|(a, b)| !a.is_empty() && !b.is_empty() && !version_label(b) && !PLAYERS.contains(&self.app.as_str()));
        let Some((left, right)) = split else {
            return (title.clone(), artist.to_string(), None);
        };
        // the artist's own channel ("TheKillersVEVO", "Artist - Topic") names the artist; any other posted it
        let squash = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let own = squash(artist.trim_end_matches(" - Topic"));
        let (own, named) = (own.trim_end_matches("vevo"), squash(left));
        let posted = (!own.is_empty() && !named.contains(own) && !own.contains(&named)).then(|| artist.to_string());
        (right.to_string(), left.to_string(), posted)
    }
}

/// "2019 Remaster", "Radio Edit", "Extended Mix": the part after a player's " - " that names the version, not the song.
fn version_label(s: &str) -> bool {
    const WORDS: [&str; 15] = [
        "remaster", "edit", "version", "mix", "live", "mono", "stereo", "acoustic", "instrumental", "demo", "bonus", "single", "from ",
        "soundtrack", "session",
    ];
    let low = s.to_lowercase();
    !low.contains('(') && !low.contains('[') && WORDS.iter().any(|w| low.contains(w))
}

fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// A video or track title without the bits that aren't the song's name: "(Official Video)", "[Lyrics]", "| 4K".
pub fn clean_title(t: &str) -> String {
    const NOISE: [&str; 14] = [
        "official", "video", "lyric", "audio", "visuali", "hd", "4k", "remaster", "explicit", "clean", "mv", "m/v", "live", "full",
    ];
    let mut out = String::new();
    let mut depth = 0usize;
    let mut bracket = String::new();
    for c in t.chars() {
        match c {
            '(' | '[' => {
                if depth == 0 {
                    bracket.clear();
                }
                depth += 1;
                if depth > 1 {
                    bracket.push(c);
                }
            }
            ')' | ']' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    let low = bracket.to_lowercase();
                    // keep "(feat. X)" and remix names; drop the video labels
                    if !NOISE.iter().any(|n| low.contains(n)) || low.contains("remix") || low.contains("feat") {
                        out.push('(');
                        out.push_str(&bracket);
                        out.push(')');
                    }
                } else {
                    bracket.push(c);
                }
            }
            _ if depth > 0 => bracket.push(c),
            _ => out.push(c),
        }
    }
    let out = out.split('|').next().unwrap_or("").to_string();
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A friendly name for the app a media session belongs to.
pub fn friendly_app(id: &str) -> String {
    let low = id.to_lowercase();
    let known = [
        ("spotify", "Spotify"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("firefox", "Firefox"),
        ("308046b0af4a39cb", "Firefox"),
        ("opera", "Opera"),
        ("brave", "Brave"),
        ("bbc", "BBC Sounds"),
        ("zunemusic", "Media Player"),
        ("vlc", "VLC"),
        ("itunes", "iTunes"),
        ("applemusic", "Apple Music"),
        ("tidal", "TIDAL"),
        ("deezer", "Deezer"),
        ("amazon", "Amazon Music"),
        ("youtube", "YouTube"),
    ];
    if let Some((_, n)) = known.iter().find(|(k, _)| low.contains(k)) {
        return n.to_string();
    }
    let base = id.rsplit(['\\', '/']).next().unwrap_or(id);
    let base = base.split('!').next().unwrap_or(base);
    let base = base.trim_end_matches(".exe").trim_end_matches(".EXE");
    let base = base.split('_').next().unwrap_or(base);
    base.rsplit('.').next().unwrap_or(base).to_string()
}

/// What is playing now, if Windows knows: the session that is playing, else the one Windows shows.
pub fn read() -> Option<NowPlaying> {
    try_read().ok().flatten()
}

/// `read`, saying why it couldn't ask Windows (Ok(None): nothing plays).
#[cfg(windows)]
pub fn try_read() -> Result<Option<NowPlaying>, String> {
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    let mgr = Manager::RequestAsync().and_then(|op| op.get()).map_err(|e| format!("media controls: {e}"))?;
    let playing = |s: &Session| s.GetPlaybackInfo().ok().and_then(|i| i.PlaybackStatus().ok()) == Some(Status::Playing);
    let mut chosen: Option<Session> = None;
    if let Ok(list) = mgr.GetSessions() {
        for s in &list {
            if playing(&s) {
                chosen = Some(s);
                break;
            }
        }
    }
    // no session at all: nothing plays
    let Some(s) = chosen.or_else(|| mgr.GetCurrentSession().ok()) else { return Ok(None) };
    let props = s.TryGetMediaPropertiesAsync().and_then(|op| op.get()).map_err(|e| format!("song details: {e}"))?;
    let title = props.Title().map(|t| t.to_string()).unwrap_or_default();
    if title.trim().is_empty() {
        return Ok(None);
    }
    // where the song is: the player says where it was when it last told Windows; add the time since while it plays
    let is_playing = playing(&s);
    let (mut position, mut duration) = (None, None);
    if let Ok(tl) = s.GetTimelineProperties() {
        let secs = |ticks: i64| ticks as f64 / 10_000_000.0;
        let start = tl.StartTime().map(|t| secs(t.Duration)).unwrap_or(0.0);
        let end = tl.EndTime().map(|t| secs(t.Duration)).unwrap_or(0.0);
        if end > start + 1.0 {
            duration = Some((end - start) as f32);
            if let Ok(p) = tl.Position() {
                let mut at = secs(p.Duration) - start;
                if is_playing {
                    if let Ok(when) = tl.LastUpdatedTime() {
                        // a Windows date counts 100 ns since 1601
                        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) + 11_644_473_600.0;
                        let since = now - secs(when.UniversalTime);
                        if (0.0..600.0).contains(&since) {
                            at += since;
                        }
                    }
                }
                position = Some(at.clamp(0.0, end - start) as f32);
            }
        }
    }
    Ok(Some(NowPlaying {
        app: friendly_app(&s.SourceAppUserModelId().map(|a| a.to_string()).unwrap_or_default()),
        title: clip(title.trim(), 160),
        artist: clip(props.Artist().map(|a| a.to_string()).unwrap_or_default().trim(), 100),
        playing: is_playing,
        position,
        duration,
    }))
}

#[cfg(not(windows))]
pub fn try_read() -> Result<Option<NowPlaying>, String> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_titles_lose_their_labels() {
        assert_eq!(clean_title("The Killers - Mr. Brightside (Official Music Video)"), "The Killers - Mr. Brightside");
        assert_eq!(clean_title("Levitating [Lyrics] | 4K"), "Levitating");
        assert_eq!(clean_title("Titanium (feat. Sia)"), "Titanium (feat. Sia)");
        assert_eq!(clean_title("Strobe (Club Edit Remix)"), "Strobe (Club Edit Remix)");
    }

    #[test]
    fn the_same_song_from_two_places_is_one_song() {
        let a = NowPlaying { app: "Spotify".into(), title: "Mr. Brightside".into(), artist: "The Killers".into(), playing: true, ..Default::default() };
        let b = NowPlaying { app: "Chrome".into(), title: "Mr. Brightside (Official Video)".into(), artist: "TheKillersVEVO".into(), playing: true, ..Default::default() };
        assert_eq!(a.key(), "the killers|mr. brightside");
        assert_eq!(b.key(), "thekillers|mr. brightside");
        assert_eq!(NowPlaying::typed("Mr. Brightside - The Killers").unwrap().key(), a.key());
    }

    /// A video's title names the artist and song; the channel that posted it is kept apart, not taken for the artist.
    #[test]
    fn the_artist_comes_from_a_video_title() {
        let np = |title: &str, artist: &str| NowPlaying { app: "Chrome".into(), title: title.into(), artist: artist.into(), ..Default::default() };
        let c = np("NGHTMRE & Jordin Sparks - No Air", "UKF Drum & Bass").credits();
        assert_eq!(c, ("No Air".into(), "NGHTMRE & Jordin Sparks".into(), Some("UKF Drum & Bass".into())));
        // the artist's own channel
        let c = np("The Killers - Mr. Brightside (Official Music Video)", "TheKillersVEVO").credits();
        assert_eq!(c, ("Mr. Brightside".into(), "The Killers".into(), None));
        // a player's own version label, and a title with no artist in it
        let c = NowPlaying { app: "Spotify".into(), title: "Mr. Brightside - 2019 Remaster".into(), artist: "The Killers".into(), ..Default::default() }.credits();
        assert_eq!(c, ("Mr. Brightside - 2019 Remaster".into(), "The Killers".into(), None));
        assert_eq!(np("Strobe", "deadmau5").credits(), ("Strobe".into(), "deadmau5".into(), None));
        assert_eq!(np("Artist - Song (Extended Mix)", "").credits(), ("Song (Extended Mix)".into(), "Artist".into(), None));
    }

    #[test]
    fn app_names() {
        assert_eq!(friendly_app("Spotify.exe"), "Spotify");
        assert_eq!(friendly_app("MSEdge"), "Edge");
        assert_eq!(friendly_app("308046B0AF4A39CB"), "Firefox");
        assert_eq!(friendly_app("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
        assert_eq!(friendly_app("C:\\Program Files\\Foo\\Bar.exe"), "Bar");
    }
}
