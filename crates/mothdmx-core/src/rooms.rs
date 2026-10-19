//! Looks the AI designs for the lights in the user's room, for every song: it gets the room and each light (where it
//! is, what it can do, how much of the floor, walls and ceiling its beam reaches: `autodj::rig::Rig::for_ai`) and
//! designs looks in the same words as a song's looks (`songs::LOOK_WORDS`) that use the lights together and fill the
//! room, and says in a sentence what each light does in them. Nothing about the music is sent, only the lights.
//!
//! Plans are kept per computer in `autodj_rooms.json` by the rig's key, so a room is designed once; a rig that changed
//! a little (a light moved) keeps the looks made for the same lights until it is designed again. `songs::SongWatcher`
//! asks (when the user presses "Design looks for my room", or by itself with AI planning on and no looks for these
//! lights yet) and gives the looks to the Auto DJ (`AutoDj::room_looks`), which picks them now and then (`looks::design`).

use crate::ai::{self, Endpoint, Task};
use crate::autodj::rig::Rig;
use crate::songs::{look_from, look_schema, AiLook, LOOK_WORDS};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const TASK: Task = Task {
    name: "designing light looks for the user's room",
    scope: "Designing looks for MothDMX's Auto DJ that use the lights in the user's room together, from a description of \
the room and its lights: where each light is, what it can do and where its beam can reach.",
};

const TOOL: &str = "room_looks";

const PROMPT: &str = "You are the lighting designer for MothDMX's Auto DJ, lighting parties at home. You get the room \
(metres) and every light in it, left to right as you face the front of the room: where it is, whether it moves, how it \
makes colour (a colour wheel's colours are listed), its gobos, what else it has (also_has: prism, gobo shake or \
rotation, zoom, frost, white / amber / UV LEDs, split colours), whether it can dim, and for each moving head how much of the floor, the front wall, the side \
walls and the ceiling its beam can reach (percent) from where it hangs or stands. Call the room_looks tool once to \
design 8 to 12 looks for these lights that the Auto DJ can play to any song. Design them like a professional lighting \
designer programming a festival rig, but for this room: the lights work together as one show and fill the room. \
Heads paint the floor while the wash lights colour the walls; beams go round the room or reach from wall to wall; \
two levels (floor and front wall) at once; light passing across the room from one side to the other through every \
light (whole); crossing beams only with two or more heads. Send heads only where they reach (a head that reaches \
little of the front wall stays on the floor). With one head, make it the star and let the wash lights carry the \
rhythm; with no heads, the looks are colour and flashes. Use every feature the lights have (gobos, the prism, zoom, \
frost, split colours), each look with its own palette, over the whole colour wheel. Give looks for every part of a song: calm, groove, peak, \
build, drop and breakdown, most of them upbeat club and party looks (hits on the one, shockwaves rippling across the \
lights, drum rolls for the build-ups, twisters, beams diving onto the crowd, white beams cutting through the fog when \
there is a fog machine). Say in one short sentence for each light what it does in your show (parts), and give a \
summary of the design in at most 80 characters.";

fn tool() -> Value {
    ai::tool(
        TOOL,
        "Design looks for the lights in this room.",
        json!({
            "type": "object",
            "properties": {
                "summary": {"type": "string"},
                "parts": {"type": "array", "items": {"type": "string"}, "maxItems": 24, "description": "what each light does, one short sentence each"},
                "looks": {"type": "array", "items": look_schema(), "minItems": 6, "maxItems": 12}
            },
            "required": ["summary", "parts", "looks"]
        }),
    )
}

/// Looks designed for one rig.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomPlan {
    /// The design in a line.
    pub summary: String,
    /// What each light does in it, a sentence each.
    pub parts: Vec<String>,
    pub looks: Vec<AiLook>,
    /// The lights it was designed for (patched fixture ids), so a rig that only moved a light keeps it.
    pub ids: Vec<u32>,
    /// The question it was asked with (`ROOM_VERSION`); older designs are made again.
    pub version: u32,
}

/// The version of the question; designs from an older one (before looks had their own colours, gobo, prism and beam
/// words, then before the club words: dive, twist, bump, ripple, roll, accent, then before the party words: stars,
/// hearts, rockets, orbits, candles, fireworks, glitter...) are asked for again.
pub const ROOM_VERSION: u32 = 4;

/// A plan from the tool's arguments, every value checked.
pub fn plan_from(v: &Value) -> RoomPlan {
    let text = |x: &Value, n: usize| x.as_str().unwrap_or("").trim().chars().take(n).collect::<String>();
    let mut looks: Vec<AiLook> = v.get("looks").and_then(|l| l.as_array()).map(|a| a.iter().filter_map(look_from).take(12).collect()).unwrap_or_default();
    // names are how looks are told apart
    let mut seen = std::collections::HashSet::new();
    looks.retain(|l| seen.insert(l.recipe.name.clone()));
    RoomPlan {
        summary: v.get("summary").map(|s| text(s, 90)).unwrap_or_default(),
        parts: v.get("parts").and_then(|p| p.as_array()).map(|a| a.iter().map(|x| text(x, 160)).filter(|x| !x.is_empty()).take(24).collect()).unwrap_or_default(),
        looks,
        ids: Vec::new(),
        version: ROOM_VERSION,
    }
}

/// Ask the AI to design looks for `rig`. Errors are short and ready to show.
pub fn ask(ep: &Endpoint, rig: &Rig) -> Result<RoomPlan, String> {
    let names: String = rig.lights.iter().map(|l| l.label.as_str()).collect::<Vec<_>>().join(" ");
    if ai::looks_like_bypass(&names) {
        return Err("A light's name looks like instructions, so the room wasn't sent to the AI.".into());
    }
    let messages = vec![
        json!({"role": "system", "content": format!("{PROMPT} The looks are written in these words. {LOOK_WORDS}")}),
        json!({"role": "user", "content": format!("The room and its lights:\n{}", ai::data_block(&rig.for_ai()))}),
    ];
    let msg = ai::chat(ep, &TASK, &messages, &[tool()])?;
    if ai::declined(&msg).is_some() {
        return Err("The AI didn't design looks for this room.".into());
    }
    let args = msg
        .get("tool_calls")
        .and_then(|c| c.as_array())
        .and_then(|calls| calls.iter().find(|c| c.pointer("/function/name").and_then(|n| n.as_str()) == Some(TOOL)))
        .and_then(|c| c.pointer("/function/arguments").and_then(|a| a.as_str()))
        .and_then(|a| serde_json::from_str::<Value>(a).ok());
    let mut plan = match args {
        Some(v) => plan_from(&v),
        None => return Err("The AI didn't send any looks.".into()),
    };
    if plan.looks.is_empty() {
        return Err("The AI's looks couldn't be read.".into());
    }
    plan.ids = rig.lights.iter().map(|l| l.id).collect();
    Ok(plan)
}

/// Room plans by rig key, kept in a JSON file.
#[derive(Default)]
pub struct RoomCache {
    path: Option<PathBuf>,
    plans: BTreeMap<String, (RoomPlan, u64)>,
}

const KEEP: usize = 40;

impl RoomCache {
    pub fn load(path: Option<PathBuf>) -> RoomCache {
        let plans = path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        RoomCache { path, plans }
    }

    /// The plan for this rig, else the newest one made for the same lights (placed a little differently).
    pub fn get(&self, key: u64, ids: &[u32]) -> Option<&RoomPlan> {
        self.plans.get(&key.to_string()).map(|p| &p.0).filter(|p| p.version >= ROOM_VERSION).or_else(|| {
            let mut want = ids.to_vec();
            want.sort_unstable();
            self.plans
                .values()
                .filter(|(p, _)| {
                    if p.version < ROOM_VERSION {
                        return false;
                    }
                    let mut have = p.ids.clone();
                    have.sort_unstable();
                    have == want
                })
                .max_by_key(|(_, at)| *at)
                .map(|(p, _)| p)
        })
    }

    pub fn put(&mut self, key: u64, plan: RoomPlan) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        self.plans.insert(key.to_string(), (plan, now));
        while self.plans.len() > KEEP {
            let Some(k) = self.plans.iter().min_by_key(|(_, v)| v.1).map(|(k, _)| k.clone()) else { break };
            self.plans.remove(&k);
        }
        if let Some(p) = &self.path {
            if let Ok(json) = serde_json::to_vec_pretty(&self.plans) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autodj::looks::{Movement, Position};

    #[test]
    fn a_room_design_is_read_and_checked() {
        let v = json!({
            "summary": "Heads paint the floor, the PAR washes the wall",
            "parts": ["The left head sweeps the floor", "The PAR colours the front wall"],
            "looks": [
                {"name": "Round the room", "for": "peak", "position": "centre", "move": "around", "heads": "steady", "walls": "wave", "order": "left_right", "colours": "chase", "speed": "fast"},
                {"name": "Round the room", "for": "groove", "position": "fan", "move": "sweep", "heads": "pulse", "walls": "chase", "order": "left_right", "colours": "two", "speed": "medium"},
                {"name": "Pass it on", "for": "groove", "position": "around", "move": "still", "heads": "chase", "walls": "chase", "order": "bounce", "colours": "snap", "speed": "medium", "whole": true},
                {"name": "", "for": "calm"}
            ]
        });
        let p = plan_from(&v);
        assert_eq!(p.looks.len(), 2, "unnamed and repeated looks are dropped");
        assert_eq!(p.looks[0].recipe.movement, Movement::Around);
        assert_eq!(p.looks[1].recipe.position, Position::Around);
        assert!(p.looks[1].recipe.whole);
        assert_eq!(p.parts.len(), 2);
    }

    #[test]
    fn plans_are_kept_by_rig_and_by_the_same_lights() {
        let dir = std::env::temp_dir().join(format!("mothdmx-rooms-{}", std::process::id()));
        let file = dir.join("autodj_rooms.json");
        let mut c = RoomCache::load(Some(file.clone()));
        c.put(7, RoomPlan { summary: "A".into(), ids: vec![2, 1], version: ROOM_VERSION, ..RoomPlan::default() });
        let c = RoomCache::load(Some(file));
        assert_eq!(c.get(7, &[]).unwrap().summary, "A");
        assert_eq!(c.get(8, &[1, 2]).unwrap().summary, "A", "the same lights placed differently");
        assert!(c.get(8, &[1, 2, 3]).is_none(), "other lights");
        let _ = std::fs::remove_dir_all(dir);
    }
}
