//! What the AI does for the Auto DJ, for the screens: what it is doing right now, and a log of what it did, how it went
//! and why (recognising the song, planning its show, the plan's parts and looks playing), with the tokens each step
//! used (`ai::Call`). Live only, never saved.

use crate::ai::{self, Call};
use std::collections::VecDeque;

/// What a step was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Listening for the song's name (recording a clip).
    Listen,
    /// Recognising the song.
    Recognise,
    /// Planning the song's show.
    Plan,
    /// The plan at work on the lights (a part of the song, a look designed for it, a drop on time).
    Show,
    /// The song's shape learned by listening (`songmap`).
    Shape,
    /// Something went wrong.
    Problem,
    Info,
}

/// One step.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// When (seconds since 1970).
    pub at: f64,
    pub kind: Kind,
    /// What happened ("Recognised: Deeper · Kanine").
    pub text: String,
    /// Why, or how it went.
    pub why: String,
    /// What was sent to the services ("12 s of this computer's sound to AudD"), when anything was.
    pub sent: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cost: Option<f64>,
    /// Time the services took, ms.
    pub ms: u64,
    /// The services used ("AudD", "OpenAI · gpt-4.1-mini").
    pub services: Vec<String>,
}

/// Most steps kept.
const KEEP: usize = 60;

#[derive(Debug, Clone, Default)]
pub struct Activity {
    /// What it is doing now and since when (seconds since 1970); None: waiting.
    pub now: Option<(String, f64)>,
    /// Newest last.
    pub events: VecDeque<Event>,
    /// The user asked to recognise the song now ("Listen for the song" button).
    pub listen_now: bool,
    /// The user asked to forget the shape learned for the song playing.
    pub forget_map: bool,
    /// The user asked the AI to design looks for the room ("Design looks for my room").
    pub design_room: bool,
    /// The user asked the AI for fresh looks for what is playing now (`livelooks`).
    pub design_live: bool,
    /// The user asked the AI for a party theme made from these words (`themes::ask`, the song watcher does it), whether
    /// it is being made, and how the last one went (made, and what to say).
    pub make_theme: Option<String>,
    pub theme_busy: bool,
    pub theme_said: Option<(bool, String)>,
    /// Tokens and calls since the Auto DJ started (this run).
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub calls: u32,
    pub cost: f64,
}

impl Activity {
    /// Start doing `what` (shown until `done`).
    pub fn busy(&mut self, what: &str) {
        self.now = Some((what.to_string(), ai::now_secs()));
    }

    pub fn done(&mut self) {
        self.now = None;
    }

    pub fn log(&mut self, kind: Kind, text: impl Into<String>, why: impl Into<String>) {
        self.log_calls(kind, text, why, &[]);
    }

    /// A step that made `calls` to AI services (their tokens and times added up).
    pub fn log_calls(&mut self, kind: Kind, text: impl Into<String>, why: impl Into<String>, calls: &[Call]) {
        self.log_sent(kind, text, why, String::new(), calls);
    }

    /// A step that sent `sent` to services (`calls`).
    pub fn log_sent(&mut self, kind: Kind, text: impl Into<String>, why: impl Into<String>, sent: impl Into<String>, calls: &[Call]) {
        let mut e = Event { at: ai::now_secs(), kind, text: text.into(), why: why.into(), sent: sent.into(), tokens_in: 0, tokens_out: 0, cost: None, ms: 0, services: Vec::new() };
        for c in calls {
            e.tokens_in += c.tokens_in;
            e.tokens_out += c.tokens_out;
            e.ms += c.ms;
            if let Some(x) = c.cost {
                e.cost = Some(e.cost.unwrap_or(0.0) + x);
                self.cost += x;
            }
            if !e.services.contains(&c.service) {
                e.services.push(c.service.clone());
            }
        }
        self.tokens_in += e.tokens_in;
        self.tokens_out += e.tokens_out;
        self.calls += calls.len() as u32;
        // the same thing again (a look named twice in a row): keep one
        if let Some(last) = self.events.back() {
            if calls.is_empty() && last.text == e.text && last.why == e.why {
                return;
            }
        }
        self.events.push_back(e);
        while self.events.len() > KEEP {
            self.events.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_add_up_their_tokens() {
        let mut a = Activity::default();
        let call = |i, o| Call { task: "x".into(), service: "OpenAI · m".into(), tokens_in: i, tokens_out: o, ms: 100, ..Default::default() };
        a.log_calls(Kind::Plan, "Planned", "", &[call(1000, 200), call(50, 5)]);
        a.log(Kind::Show, "Chorus", "from the plan");
        a.log(Kind::Show, "Chorus", "from the plan");
        assert_eq!(a.events.len(), 2, "the same step twice in a row is kept once");
        assert_eq!((a.events[0].tokens_in, a.events[0].tokens_out, a.events[0].ms), (1050, 205, 200));
        assert_eq!(a.events[0].services, vec!["OpenAI · m".to_string()]);
        assert_eq!((a.tokens_in, a.tokens_out, a.calls), (1050, 205, 2));
    }
}
