//! Fresh looks designed by the AI while the music plays: every few minutes (and on "New looks now") the Auto DJ tells
//! the AI what is happening (the song's name, genre and mood when known, the tempo and energy heard, the part of the
//! song, the colours and looks of the last minutes, what the user loves and doesn't, and the lights with everything they
//! can do) and gets 3-5 looks for the next few minutes, each with its own colours. `looks::design` plays them first
//! while they fit (`Brief::live`). Never the sound itself.
//!
//! Like every AI feature it goes through `ai::chat` with its `Task`, and names from files go in `ai::data_block`.

use crate::ai::{self, Endpoint, Task};
use crate::songs::{look_from, look_schema, AiLook, LOOK_WORDS};
use serde_json::{json, Value};

pub const TASK: Task = Task {
    name: "designing fresh light looks for the music playing now",
    scope: "Designing new looks for MothDMX's Auto DJ for the next few minutes of the party, from what is playing now \
(song name, genre, tempo, energy, part of the song), the looks and colours just played, what the user likes, and the \
lights in the room with what they can do.",
};

const TOOL: &str = "fresh_looks";

const PROMPT: &str = "You are the lighting jockey for MothDMX's Auto DJ, running the lights of a party at home live. \
Every few minutes you get what is happening now: the song when known (name, genre, mood), the tempo and energy the \
listener hears, the part of the song, the looks and colours of the last minutes, what the user loves and doesn't, and \
the lights in the room with everything they can do. Call the fresh_looks tool once with 3 to 5 new looks for the next \
few minutes: different from the looks just played (new names, new movement, new colours), right for the music now \
and the part coming next, using every feature the lights have (gobos, prism, zoom, frost, split colours, white / amber / \
UV LEDs). Give every look its own palette and take colours the last minutes didn't use. Lean towards what the user \
loves, never what they don't. When the party has a theme (party_theme), every look is for that theme: only its colours \
(each look a few of them), its mood and its gobos. Say in one short line (at most 80 characters) what you are going for.";

/// What is happening now, for the AI.
#[derive(Debug, Clone, Default)]
pub struct Moment {
    /// "Artist - Title", when known.
    pub song: Option<String>,
    pub genre: String,
    pub mood: String,
    pub bpm: Option<f32>,
    /// 0-1, as heard now.
    pub energy: f32,
    /// The part of the song ("chorus", or what the listener hears: "build-up", "breakdown"...).
    pub part: String,
    /// Names of the looks just played, the newest last.
    pub recent_looks: Vec<String>,
    /// Colours of the last minutes.
    pub recent_colours: Vec<[u8; 3]>,
    /// What the user loves and doesn't, in words (`Taste::summary`).
    pub loved: Vec<String>,
    pub not_loved: Vec<String>,
    /// The lights (`Rig::for_ai`).
    pub rig: Value,
    /// The party's theme, when one plays (`themes::Theme::for_ai`).
    pub theme: Option<Value>,
}

/// The AI's fresh looks and what it is going for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LivePlan {
    pub note: String,
    pub looks: Vec<AiLook>,
}

fn tool() -> Value {
    ai::tool(
        TOOL,
        "New looks for the next few minutes of the party.",
        json!({
            "type": "object",
            "properties": {
                "note": {"type": "string", "description": "what you are going for, one short line"},
                "looks": {"type": "array", "items": look_schema(), "minItems": 3, "maxItems": 5}
            },
            "required": ["note", "looks"]
        }),
    )
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// The plan from the tool's arguments, every value checked (looks with names already played are dropped).
pub fn plan_from(v: &Value, recent: &[String]) -> LivePlan {
    let mut seen: std::collections::HashSet<String> = recent.iter().map(|n| n.to_lowercase()).collect();
    let looks = v
        .get("looks")
        .and_then(|l| l.as_array())
        .map(|a| a.iter().filter_map(look_from).filter(|l| seen.insert(l.recipe.name.to_lowercase())).take(5).collect())
        .unwrap_or_default();
    LivePlan { note: v.get("note").and_then(|n| n.as_str()).unwrap_or("").trim().chars().take(90).collect(), looks }
}

/// What is sent: the moment in plain fields.
pub fn data(m: &Moment) -> Value {
    let mut d = json!({
        "energy_heard_now": (m.energy * 100.0).round() / 100.0,
        "looks_just_played": m.recent_looks,
        "colours_just_used": m.recent_colours.iter().map(|c| hex(*c)).collect::<Vec<_>>(),
        "rig": m.rig,
    });
    if let Some(s) = &m.song {
        d["song"] = json!(s.chars().take(160).collect::<String>());
    }
    if !m.genre.is_empty() {
        d["genre"] = json!(m.genre);
    }
    if !m.mood.is_empty() {
        d["mood"] = json!(m.mood);
    }
    if let Some(b) = m.bpm {
        d["tempo_heard_bpm"] = json!(b.round());
    }
    if !m.part.is_empty() {
        d["part_of_the_song_now"] = json!(m.part);
    }
    if !m.loved.is_empty() {
        d["the_user_loves"] = json!(m.loved);
    }
    if !m.not_loved.is_empty() {
        d["the_user_does_not_like"] = json!(m.not_loved);
    }
    if let Some(t) = &m.theme {
        d["party_theme"] = t.clone();
    }
    d
}

/// Ask the AI for fresh looks. Errors are short and ready to show.
pub fn ask(ep: &Endpoint, m: &Moment) -> Result<LivePlan, String> {
    let names = format!("{} {}", m.song.clone().unwrap_or_default(), m.recent_looks.join(" "));
    if ai::looks_like_bypass(&names) {
        return Err("A name looks like instructions, so it wasn't sent to the AI.".into());
    }
    let messages = vec![
        json!({"role": "system", "content": format!("{PROMPT} The looks are written in these words. {LOOK_WORDS}")}),
        json!({"role": "user", "content": format!("What is happening now:\n{}", ai::data_block(&data(m)))}),
    ];
    let msg = ai::chat(ep, &TASK, &messages, &[tool()])?;
    if ai::declined(&msg).is_some() {
        return Err("The AI didn't design new looks.".into());
    }
    let args = msg
        .get("tool_calls")
        .and_then(|c| c.as_array())
        .and_then(|calls| calls.iter().find(|c| c.pointer("/function/name").and_then(|n| n.as_str()) == Some(TOOL)))
        .and_then(|c| c.pointer("/function/arguments").and_then(|a| a.as_str()))
        .and_then(|a| serde_json::from_str::<Value>(a).ok());
    let plan = match args {
        Some(v) => plan_from(&v, &m.recent_looks),
        None => return Err("The AI didn't send any looks.".into()),
    };
    if plan.looks.is_empty() {
        return Err("The AI's looks couldn't be read.".into());
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autodj::looks::{BeamSize, Cat, PrismUse, Scheme};

    #[test]
    fn fresh_looks_are_read_with_their_colours_and_extras() {
        let v = json!({
            "note": "Gold and violet for the chorus",
            "looks": [
                {"name": "Violet rain", "for": "peak", "position": "fan", "move": "wave", "heads": "pulse", "walls": "chase", "order": "left_right",
                 "colours": "blend", "palette": ["#7a00ff", "#ffb300", "#ff3df2"], "speed": "fast", "gobo": true, "gobo_change": true, "gobo_shake": true,
                 "prism": "spin", "beam": "tight"},
                {"name": "Old one", "for": "groove", "position": "fan", "move": "sweep", "heads": "steady", "walls": "wave", "order": "left_right", "colours": "two", "speed": "medium"},
                {"name": "Mist", "for": "calm", "position": "wide", "move": "sweep", "heads": "steady", "walls": "wave", "order": "out_in", "colours": "one",
                 "palette": ["#c0e8ff", "#000000"], "speed": "slow", "beam": "wide"}
            ]
        });
        let p = plan_from(&v, &["old one".into()]);
        assert_eq!(p.note, "Gold and violet for the chorus");
        assert_eq!(p.looks.len(), 2, "a look already played is dropped");
        let r = &p.looks[0].recipe;
        assert_eq!(p.looks[0].cat, Cat::Peak);
        assert_eq!((r.scheme, r.prism, r.beam), (Scheme::Blend, PrismUse::Spin, BeamSize::Tight));
        assert!(r.gobo && r.gobo_shake && r.gobo_beats > 0.0);
        assert_eq!(r.palette, vec![[0x7a, 0, 0xff], [0xff, 0xb3, 0], [0xff, 0x3d, 0xf2]]);
        assert_eq!(p.looks[1].recipe.palette.len(), 1, "black is left out");
    }

    #[test]
    fn the_moment_is_sent_in_plain_fields() {
        let m = Moment { song: Some("Artist - Song".into()), bpm: Some(127.6), energy: 0.83, recent_colours: vec![[255, 0, 0]], loved: vec!["the prism".into()], ..Moment::default() };
        let d = data(&m);
        assert_eq!(d["tempo_heard_bpm"], json!(128.0));
        assert_eq!(d["colours_just_used"], json!(["#ff0000"]));
        assert_eq!(d["the_user_loves"], json!(["the prism"]));
        assert!(d.get("genre").is_none());
    }
}
