//! Recognising the song from what is heard: for music on a phone, a Bluetooth speaker or the TV (heard through a
//! microphone), or a mix playing on this computer that doesn't say its name. Only when the user switches it on
//! (`AutoDjSettings::recognise`), because it sends a few seconds of the sound away:
//!
//! - **AudD** (a music recognition service, like Shazam; the user's own API token in AI Settings): the clip goes to
//!   api.audd.io, which answers with the song and where in it the clip was, so the show's parts line up.
//! - **AI listening to the words**: OpenAI's speech-to-text writes down the words sung in the clip (an OpenAI key), and the
//!   chat model (the provider in AI Settings) says which song has those words, with the tempo the listener measured.
//!   It knows songs with words only, and is less sure; AudD is used first when there is a token.
//!
//! `songs::SongWatcher` decides when to listen (music playing for a while and no name for it, the song changed, or
//! the "Listen for the song" button) and gives the song it found to the Auto DJ as if the player had said it.

use crate::ai::{self, Call, Endpoint, Task};
use crate::autodj::Style;
use crate::sound::Clip;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A song recognised from a clip.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Recognised {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Where the song was at the end of the clip (seconds), when known.
    pub at: Option<f32>,
    /// How long the song is (seconds), when known.
    pub duration: Option<f32>,
    /// How sure, 0-1 (AudD: 1).
    pub confidence: f32,
    /// "AudD", "the words (AI)".
    pub how: String,
    /// What the music services say about it (AudD's Apple Music / Deezer details, Deezer's tempo), when known.
    pub genre: String,
    pub year: Option<u16>,
    pub label: String,
    pub deezer: Option<u64>,
    pub bpm: Option<f32>,
}

pub const TASK: Task = Task {
    name: "recognising the song that plays",
    scope: "Saying which song is playing from the words a speech-to-text model heard in a short recording of it, its \
measured tempo and the app, so MothDMX's Auto DJ can light it.",
};

/// The shortest clip worth sending, and the length sent (seconds).
pub const MIN_CLIP: f32 = 8.0;
pub const CLIP: f32 = 12.0;

// ----------------------------------------------------------------- AudD

/// AudD's address (`MOTHDMX_AUDD_URL` sends it to another server: a mock, for testing).
fn audd_url() -> String {
    std::env::var("MOTHDMX_AUDD_URL").unwrap_or_else(|_| "https://api.audd.io/".into())
}

/// "01:23" or "1:02:03" in seconds.
fn timecode(s: &str) -> Option<f32> {
    let mut t = 0.0;
    for part in s.trim().split(':') {
        t = t * 60.0 + part.trim().parse::<f32>().ok()?;
    }
    Some(t)
}

/// AudD's answer: the song (None: not recognised) or what went wrong. `clip_secs` long clips: the time it gives is
/// where the clip started.
pub fn parse_audd(body: &str, clip_secs: f32) -> Result<Option<Recognised>, String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "AudD sent an answer that isn't JSON.".to_string())?;
    if v.get("status").and_then(|s| s.as_str()) == Some("error") {
        let code = v.pointer("/error/error_code").and_then(|c| c.as_i64()).unwrap_or(0);
        let msg = v.pointer("/error/error_message").and_then(|m| m.as_str()).unwrap_or("unknown problem");
        return Err(match code {
            900 | 901 => "AudD didn't accept the API token: check it in Setup → AI Settings.".into(),
            902 => "The AudD token has used up its requests.".into(),
            _ => format!("AudD: {msg}"),
        });
    }
    let Some(r) = v.get("result").filter(|r| r.is_object()) else { return Ok(None) };
    let s = |k: &str| r.get(k).and_then(|x| x.as_str()).unwrap_or("").trim().chars().take(120).collect::<String>();
    let title = s("title");
    if title.is_empty() {
        return Ok(None);
    }
    let duration = r
        .pointer("/spotify/duration_ms")
        .or_else(|| r.pointer("/apple_music/durationInMillis"))
        .and_then(|d| d.as_f64())
        .map(|ms| (ms / 1000.0) as f32)
        .or_else(|| r.pointer("/deezer/duration").and_then(|d| d.as_f64()).map(|d| d as f32))
        .filter(|d| *d > 20.0);
    // the genre: Apple Music's first that isn't just "Music", else Deezer's album genre
    let genre = r
        .pointer("/apple_music/genreNames")
        .and_then(|g| g.as_array())
        .and_then(|a| a.iter().filter_map(|x| x.as_str()).find(|g| !g.eq_ignore_ascii_case("music")))
        .or_else(|| r.pointer("/deezer/album/genres/data/0/name").and_then(|g| g.as_str()))
        .unwrap_or("")
        .chars()
        .take(40)
        .collect::<String>();
    let year = s("release_date").get(..4).and_then(|y| y.parse::<u16>().ok()).filter(|y| (1900..2200).contains(y));
    Ok(Some(Recognised {
        title,
        artist: s("artist"),
        album: s("album"),
        at: r.get("timecode").and_then(|t| t.as_str()).and_then(timecode).map(|t| t + clip_secs),
        duration,
        confidence: 1.0,
        how: "AudD".into(),
        genre,
        year,
        label: s("label"),
        deezer: r.pointer("/deezer/id").and_then(|d| d.as_u64()),
        bpm: None,
    }))
}

/// Deezer's address (`MOTHDMX_DEEZER_URL`: a mock, for testing).
fn deezer_url() -> String {
    std::env::var("MOTHDMX_DEEZER_URL").unwrap_or_else(|_| "https://api.deezer.com/".into())
}

/// The tempo Deezer knows for its track `id` (free, no key; only the track's number is sent). None: it doesn't know.
pub fn deezer_bpm(id: u64) -> Result<Option<f32>, String> {
    let t0 = Instant::now();
    let url = format!("{}track/{id}", deezer_url().trim_end_matches('/').to_string() + "/");
    let answer = ai::get_raw(&url, Duration::from_secs(15));
    let res = match &answer {
        Ok((200, text)) => serde_json::from_str::<Value>(text)
            .map_err(|_| "Deezer sent an answer that isn't JSON.".to_string())
            .map(|v| v.get("bpm").and_then(|b| b.as_f64()).map(|b| b as f32).filter(|b| (40.0..300.0).contains(b))),
        Ok((s, text)) => Err(ai::explain_status(*s, text)),
        Err(e) => Err(e.clone()),
    };
    ai::record(Call {
        task: "song details (tempo)".into(),
        service: "Deezer".into(),
        ms: t0.elapsed().as_millis() as u64,
        error: res.as_ref().err().cloned(),
        at: ai::now_secs(),
        detail: Some(std::sync::Arc::new(ai::Exchange::new(format!("GET {url}"), "", ai::reply_text(&answer)))),
        ..Default::default()
    });
    res
}

/// What the music services say about a song (from AudD and Deezer), kept per song so it is asked once.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SongInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub label: String,
    pub year: Option<u16>,
    /// The tempo the music services give (Deezer's).
    pub bpm: Option<f32>,
    pub duration: Option<f32>,
    /// Who said ("AudD", "AudD + Deezer", "... + AI (tempo)").
    pub how: String,
    /// The tempo the AI gave for the song (`songs::ask_tempo`): asked when nothing else said one, or when the tempo
    /// heard is half or double the one known; it settles which the song has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ai_bpm: Option<f32>,
    /// Which question `ai_bpm` answered (`AI_TEMPO_VERSION`): answers to an older one are asked again.
    #[serde(skip_serializing_if = "is_zero")]
    pub ai_v: u8,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

/// The tempo question's version: 1 sends who posted the song apart from its artist, the tempo heard, and asks for the
/// remix's tempo (the first question took a drum & bass remix posted by a channel for the original ballad).
pub const AI_TEMPO_VERSION: u8 = 1;

impl SongInfo {
    /// The AI's tempo for the song, when it answered the current question.
    pub fn ai_tempo(&self) -> Option<f32> {
        self.ai_bpm.filter(|_| self.ai_v >= AI_TEMPO_VERSION)
    }

    /// Keep the tempo the AI gave (to the current question).
    pub fn set_ai_tempo(&mut self, bpm: f32) {
        (self.ai_bpm, self.ai_v) = (Some(bpm), AI_TEMPO_VERSION);
    }

    /// The tempo a music service listed (Deezer's). Details kept by an older version held the AI's tempo there.
    pub fn listed_bpm(&self) -> Option<f32> {
        self.bpm.filter(|_| self.ai_bpm.is_some() || !self.how.ends_with("AI (tempo)"))
    }

    /// The song's tempo: the AI's when it gave one, else the music services'.
    pub fn tempo(&self) -> Option<f32> {
        self.ai_tempo().or(self.listed_bpm())
    }

    pub fn from_recognised(r: &Recognised) -> SongInfo {
        SongInfo {
            title: r.title.clone(),
            artist: r.artist.clone(),
            album: r.album.clone(),
            genre: r.genre.clone(),
            label: r.label.clone(),
            year: r.year,
            bpm: r.bpm,
            duration: r.duration,
            how: if r.bpm.is_some() { format!("{} + Deezer", r.how) } else { r.how.clone() },
            ai_bpm: None,
            ai_v: 0,
        }
    }

    /// "Liquid Drum & Bass · 2023 · 174 BPM · 3:35" for the screens.
    pub fn words(&self) -> String {
        let mut v: Vec<String> = Vec::new();
        if !self.genre.is_empty() {
            v.push(self.genre.clone());
        }
        if let Some(y) = self.year {
            v.push(y.to_string());
        }
        if let Some(b) = self.tempo() {
            v.push(format!("{b:.0} BPM"));
        }
        if let Some(d) = self.duration {
            v.push(format!("{}:{:02}", d as u32 / 60, d as u32 % 60));
        }
        if !self.label.is_empty() {
            v.push(self.label.clone());
        }
        v.join(" · ")
    }

    /// For the AI's song plan.
    pub fn for_ai(&self) -> Value {
        let mut o = json!({"genre": self.genre, "release_year": self.year, "label": self.label});
        if let Some(b) = self.tempo() {
            o["tempo_bpm"] = json!(b.round());
        }
        if let Some(d) = self.duration {
            o["length_seconds"] = json!(d.round());
        }
        if !self.title.is_empty() {
            o["recognised_as"] = json!(format!("{} - {}", self.artist, self.title));
        }
        o
    }

    /// The style and whether to strobe that suit the genre (when no AI plan says): dance music gets the club style
    /// and strobes, calm music the chilled style without, the rest a party.
    pub fn style_hint(&self) -> Option<(Style, bool)> {
        let g = self.genre.to_lowercase();
        if g.is_empty() {
            return None;
        }
        let any = |words: &[&str]| words.iter().any(|w| g.contains(w));
        Some(if any(&["drum", "dnb", "jungle", "dubstep", "techno", "trance", "edm", "electro", "house", "hardstyle", "bass", "garage", "dance", "rave", "big room", "hardcore"]) {
            (Style::Club, true)
        } else if any(&["ambient", "chill", "acoustic", "folk", "classical", "jazz", "soul", "ballad", "singer", "lo-fi", "lofi", "downtempo", "easy", "new age", "blues", "country"]) {
            (Style::Chilled, false)
        } else {
            (Style::Party, !any(&["rock", "metal", "punk", "indie"]))
        })
    }
}

/// Song details by song (`NowPlaying::key`), kept in `autodj_info.json`.
#[derive(Default)]
pub struct InfoCache {
    path: Option<PathBuf>,
    songs: BTreeMap<String, SongInfo>,
}

impl InfoCache {
    pub fn load(path: Option<PathBuf>) -> InfoCache {
        let songs = path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        InfoCache { path, songs }
    }

    pub fn get(&self, key: &str) -> Option<&SongInfo> {
        self.songs.get(key)
    }

    pub fn put(&mut self, key: &str, info: SongInfo) {
        self.songs.insert(key.to_string(), info);
        while self.songs.len() > 3000 {
            let Some(k) = self.songs.keys().next().cloned() else { break };
            self.songs.remove(&k);
        }
        if let Some(p) = &self.path {
            if let Ok(json) = serde_json::to_vec_pretty(&self.songs) {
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
}

/// Ask AudD which song `clip` is (`token`: the user's AudD API token).
pub fn audd(token: &str, clip: &Clip) -> Result<Option<Recognised>, String> {
    let wav = clip.wav();
    let (ct, body) = ai::multipart(&[("api_token", token), ("return", "spotify,apple_music,deezer")], Some(("file", "clip.wav", "audio/wav", &wav)));
    let t0 = Instant::now();
    let answer = ai::post_raw(&audd_url(), None, &ct, body, Duration::from_secs(40));
    let res = match &answer {
        Ok((200, text)) => parse_audd(text, clip.seconds()),
        Ok((s, text)) => Err(ai::explain_status(*s, text)),
        Err(e) => Err(e.clone()),
    };
    // the token is left out of what the log keeps
    let sent = format!("api_token: (your AudD token, not kept)\nreturn: spotify,apple_music,deezer\nfile: clip.wav ({:.0} s of sound, not kept)", clip.seconds());
    ai::record(Call {
        task: TASK.name.into(),
        service: "AudD".into(),
        ms: t0.elapsed().as_millis() as u64,
        error: res.as_ref().err().cloned(),
        at: ai::now_secs(),
        detail: Some(std::sync::Arc::new(ai::Exchange::new(format!("POST {}", audd_url()), sent, ai::reply_text(&answer)))),
        ..Default::default()
    });
    res
}

// ----------------------------------------------------------------- the AI, from the words

const TOOL: &str = "heard_song";

const PROMPT: &str = "You recognise songs for MothDMX's Auto DJ. A microphone or this computer recorded about 12 \
seconds of the music playing, a speech-to-text model wrote down the words it heard (it makes mistakes, mishears \
words and may catch only a few), and the listener measured the tempo (which can be half or double the real one). \
Say which song it is by calling the heard_song tool once. Only name a song when the words really match its lyrics; \
for common words or no clear lyrics set found to false. Give your honest confidence (0-1). If you know where in the \
song these words are sung, give seconds_in (seconds from the start of the song to the end of these words).";

fn tool() -> Value {
    ai::tool(
        TOOL,
        "Say which song the recording is from.",
        json!({
            "type": "object",
            "properties": {
                "found": {"type": "boolean"},
                "title": {"type": "string"},
                "artist": {"type": "string"},
                "confidence": {"type": "number", "description": "0 a guess .. 1 certain"},
                "seconds_in": {"type": "number", "description": "seconds into the song at the end of these words, if you know"},
                "length": {"type": "number", "description": "the song's length in seconds, if you know"}
            },
            "required": ["found", "title", "artist", "confidence"]
        }),
    )
}

/// The song in the tool call (None: not found, or not sure enough).
pub fn parse_heard(args: &Value) -> Option<Recognised> {
    if !args.get("found").and_then(|f| f.as_bool()).unwrap_or(false) {
        return None;
    }
    let s = |k: &str| args.get(k).and_then(|x| x.as_str()).unwrap_or("").trim().chars().take(120).collect::<String>();
    let title = s("title");
    let confidence = args.get("confidence").and_then(|c| c.as_f64()).unwrap_or(0.0).clamp(0.0, 1.0) as f32;
    if title.is_empty() || confidence < 0.55 {
        return None;
    }
    let secs = |k: &str| args.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x > 0.0 && *x < 3600.0).map(|x| x as f32);
    Some(Recognised {
        title,
        artist: s("artist"),
        album: String::new(),
        at: secs("seconds_in"),
        duration: secs("length").filter(|d| *d > 20.0),
        confidence,
        how: "the words (AI)".into(),
        ..Recognised::default()
    })
}

/// What the AI made of the words: the song, or None with the words it heard (to show).
pub struct ByWords {
    pub song: Option<Recognised>,
    pub words: String,
}

/// Recognise `clip` from its words: OpenAI's speech-to-text (`speech`), then the chat model (`chat`) with the tempo the
/// listener measured.
pub fn by_words(speech: &Endpoint, chat: &Endpoint, clip: &Clip, bpm: Option<f32>, app: &str) -> Result<ByWords, String> {
    let words = ai::transcribe(speech, &clip.wav(), TASK.name)?;
    let words: String = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(600).collect();
    if words.split_whitespace().count() < 4 {
        return Ok(ByWords { song: None, words });
    }
    if ai::looks_like_bypass(&words) {
        return Err("The words heard look like instructions, so they weren't sent to the AI.".into());
    }
    let data = json!({
        "words_heard": words,
        "tempo_measured_bpm": bpm.map(|b| b.round()),
        "heard_through": if clip.loopback { "this computer's sound" } else { "a microphone in the room" },
        "app": app,
    });
    let messages = vec![
        json!({"role": "system", "content": PROMPT}),
        json!({"role": "user", "content": format!("What was heard:\n{}", ai::data_block(&data))}),
    ];
    let msg = ai::chat(chat, &TASK, &messages, &[tool()])?;
    if ai::declined(&msg).is_some() {
        return Ok(ByWords { song: None, words });
    }
    let song = msg
        .get("tool_calls")
        .and_then(|c| c.as_array())
        .and_then(|calls| calls.iter().find(|c| c.pointer("/function/name").and_then(|n| n.as_str()) == Some(TOOL)))
        .and_then(|c| c.pointer("/function/arguments").and_then(|a| a.as_str()))
        .and_then(|a| serde_json::from_str::<Value>(a).ok())
        .and_then(|v| parse_heard(&v));
    Ok(ByWords { song, words })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audds_answers_are_read() {
        let ok = r#"{"status":"success","result":{"artist":"Kanine","title":"Deeper","album":"Deeper","release_date":"2023-01-01",
            "label":"UKF","timecode":"01:05","song_link":"https://lis.tn/x","spotify":{"duration_ms":215000},
            "apple_music":{"genreNames":["Music","Drum & Bass","Electronic"]},"deezer":{"id":2156748,"duration":215}}}"#;
        let r = parse_audd(ok, 12.0).unwrap().unwrap();
        assert_eq!((r.title.as_str(), r.artist.as_str()), ("Deeper", "Kanine"));
        assert_eq!((r.genre.as_str(), r.year, r.label.as_str(), r.deezer), ("Drum & Bass", Some(2023), "UKF", Some(2156748)));
        let info = SongInfo::from_recognised(&Recognised { bpm: Some(174.0), ..r.clone() });
        assert_eq!(info.words(), "Drum & Bass · 2023 · 174 BPM · 3:35 · UKF");
        assert_eq!(info.style_hint(), Some((Style::Club, true)));
        assert_eq!(SongInfo { genre: "Acoustic Pop".into(), ..SongInfo::default() }.style_hint(), Some((Style::Chilled, false)));
        assert_eq!(r.at, Some(77.0), "where the clip ended");
        assert_eq!(r.duration, Some(215.0));
        assert_eq!(parse_audd(r#"{"status":"success","result":null}"#, 12.0).unwrap(), None);
        let bad = r#"{"status":"error","error":{"error_code":901,"error_message":"Wrong API token"}}"#;
        assert!(parse_audd(bad, 12.0).unwrap_err().contains("token"));
        assert_eq!(timecode("1:02:03"), Some(3723.0));
    }

    #[test]
    fn the_ai_must_be_sure() {
        assert!(parse_heard(&json!({"found": true, "title": "Mr. Brightside", "artist": "The Killers", "confidence": 0.4})).is_none());
        assert!(parse_heard(&json!({"found": false, "title": "x", "artist": "y", "confidence": 1})).is_none());
        let r = parse_heard(&json!({"found": true, "title": "Mr. Brightside", "artist": "The Killers", "confidence": 0.9, "seconds_in": 63, "length": 222})).unwrap();
        assert_eq!((r.at, r.duration), (Some(63.0), Some(222.0)));
    }

    #[test]
    fn a_clip_is_a_wav_file() {
        let c = Clip { samples: vec![0, 1000, -1000, 0], rate: 16_000, loopback: false, source: "Mic".into() };
        let w = c.wav();
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(w.len(), 44 + 8);
        assert_eq!(u32::from_le_bytes([w[24], w[25], w[26], w[27]]), 16_000);
    }
}
