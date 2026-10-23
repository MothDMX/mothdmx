//! The sound check: how each audio source is doing (does sound arrive at all, how loud, pure digital silence, the
//! device's errors), what that means in plain words and what to do about it. For the Auto DJ's "What it listens to"
//! card, `GET /api/sound` and `mothdmx --sound-check`.
//!
//! Every capture (`sound::start_capture`) has a `Meter`: the backend says when the device opened and in what format,
//! every block of samples goes through `feed`, and the device's errors through `error`.

use serde::Serialize;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Seconds of audio the level is measured over.
const WINDOW: f32 = 1.0;
/// A sample this close to 0 counts as nothing: digital silence is exactly 0 (dither is ~1e-5).
const NOTHING: f32 = 1e-7;
/// No sound for this long: nothing is arriving.
pub const NO_SOUND_SECS: f32 = 2.0;
/// Device errors and steps kept.
const KEEP_ERRORS: usize = 5;
const KEEP_LOG: usize = 30;

/// How one capture is doing, shared between its thread and whoever asks.
#[derive(Clone)]
pub struct Meter(Arc<Mutex<State>>);

struct State {
    name: String,
    device: Option<String>,
    loopback: bool,
    format: String,
    rate: u32,
    made: Instant,
    opened: Option<Instant>,
    samples: u64,
    last_audio: Option<Instant>,
    recent: VecDeque<Bit>,
    errors: VecDeque<String>,
    reopened: u32,
    log: VecDeque<String>,
}

/// One block of samples as it came.
struct Bit {
    at: Instant,
    n: u32,
    peak: f32,
    sq: f64,
    anything: bool,
}

impl Meter {
    /// A meter for `name` ("Microphone (USB Audio)"); `device` is the microphone's own name (None: this computer's
    /// sound).
    pub fn new(name: &str, device: Option<String>, loopback: bool) -> Meter {
        Meter(Arc::new(Mutex::new(State {
            name: name.to_string(),
            device,
            loopback,
            format: String::new(),
            rate: 0,
            made: Instant::now(),
            opened: None,
            samples: 0,
            last_audio: None,
            recent: VecDeque::new(),
            errors: VecDeque::new(),
            reopened: 0,
            log: VecDeque::new(),
        })))
    }

    fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let mut g = self.0.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut g)
    }

    /// The device is open: its name as Windows gives it and its format ("48000 Hz, 2 channels, F32").
    pub fn opened(&self, name: &str, format: &str, rate: u32) {
        self.with(|s| {
            s.name = name.to_string();
            s.format = format.to_string();
            s.rate = rate;
            if s.opened.is_some() {
                s.reopened += 1;
            }
            s.opened = Some(Instant::now());
            s.recent.clear();
            s.last_audio = None;
        });
        self.note(&format!("opened {name}: {format}"));
    }

    /// Samples arrived (mono, -1..1).
    pub fn feed(&self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut peak = 0f32;
        let mut sq = 0f64;
        for x in samples {
            peak = peak.max(x.abs());
            sq += (*x as f64) * (*x as f64);
        }
        self.with(|s| {
            s.samples += samples.len() as u64;
            s.last_audio = Some(now);
            s.recent.push_back(Bit { at: now, n: samples.len() as u32, peak, sq, anything: peak > NOTHING });
            while s.recent.front().is_some_and(|b| now.duration_since(b.at).as_secs_f32() > WINDOW) {
                s.recent.pop_front();
            }
        });
    }

    /// The device said something went wrong.
    pub fn error(&self, e: &str) {
        let again = self.with(|s| {
            let again = s.errors.back().is_some_and(|l| l == e);
            if !again {
                s.errors.push_back(e.to_string());
                while s.errors.len() > KEEP_ERRORS {
                    s.errors.pop_front();
                }
            }
            again
        });
        if !again {
            self.note(&format!("problem: {e}"));
        }
    }

    /// A step worth knowing ("no sound for 3 s: opening it again").
    pub fn note(&self, what: &str) {
        self.with(|s| {
            let t = s.made.elapsed().as_secs_f32();
            s.log.push_back(format!("{t:6.1} s  {what}"));
            while s.log.len() > KEEP_LOG {
                s.log.pop_front();
            }
        });
    }

    /// How it is doing now.
    pub fn check(&self) -> SourceCheck {
        self.with(|s| {
            let now = Instant::now();
            let open_secs = s.opened.map(|t| now.duration_since(t).as_secs_f32()).unwrap_or(0.0);
            let (mut n, mut peak, mut sq, mut anything) = (0u64, 0f32, 0f64, false);
            for b in &s.recent {
                n += b.n as u64;
                peak = peak.max(b.peak);
                sq += b.sq;
                anything |= b.anything;
            }
            let span = open_secs.clamp(0.05, WINDOW);
            SourceCheck {
                name: s.name.clone(),
                device: s.device.clone(),
                loopback: s.loopback,
                format: s.format.clone(),
                rate: s.rate,
                opened: s.opened.is_some(),
                open_secs,
                samples: s.samples,
                per_sec: n as f32 / span,
                since_audio: s.last_audio.map(|t| now.duration_since(t).as_secs_f32()),
                peak_db: db(peak),
                rms_db: if n > 0 { db((sq / n as f64).sqrt() as f32) } else { SILENT_DB },
                silent: n > 0 && !anything,
                errors: s.errors.iter().cloned().collect(),
                reopened: s.reopened,
                log: s.log.iter().cloned().collect(),
                chosen: false,
                default: false,
            }
        })
    }
}

/// The level of nothing at all.
pub const SILENT_DB: f32 = -120.0;

fn db(x: f32) -> f32 {
    if x <= NOTHING {
        SILENT_DB
    } else {
        (20.0 * x.log10()).max(SILENT_DB)
    }
}

/// How one source is doing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SourceCheck {
    /// "Microphone (USB Audio and HID)", "This computer's sound (Speakers)".
    pub name: String,
    /// The microphone's own name, to pick it (None: this computer's sound).
    pub device: Option<String>,
    pub loopback: bool,
    /// "48000 Hz, 2 channels, F32" ("" = it never opened).
    pub format: String,
    pub rate: u32,
    pub opened: bool,
    /// Seconds since it opened.
    pub open_secs: f32,
    /// Samples so far, and a second over the last second (about the rate when sound arrives).
    pub samples: u64,
    pub per_sec: f32,
    /// Seconds since sound last arrived (None: never).
    pub since_audio: Option<f32>,
    /// The loudest sample and the average loudness over the last second, dBFS (`SILENT_DB`: nothing).
    pub peak_db: f32,
    pub rms_db: f32,
    /// Sound arrives but every sample in the last second was exactly 0.
    pub silent: bool,
    /// What the device said went wrong (last few).
    pub errors: Vec<String>,
    /// Times it was opened again after it stopped.
    pub reopened: u32,
    /// What happened, with the time since the check began.
    pub log: Vec<String>,
    /// The one the Auto DJ follows now.
    pub chosen: bool,
    /// Windows' default microphone.
    pub default: bool,
}

impl SourceCheck {
    /// A source that could not be opened.
    pub fn failed(name: &str, device: Option<String>, loopback: bool, error: &str) -> SourceCheck {
        let m = Meter::new(name, device, loopback);
        m.error(error);
        m.check()
    }

    /// Sound has stopped arriving (or never did), while it should.
    pub fn no_sound(&self) -> bool {
        self.opened && self.open_secs >= NO_SOUND_SECS && self.since_audio.is_none_or(|s| s > NO_SOUND_SECS)
    }
}

/// How it is going, from good to a problem to fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Health {
    /// It hears sound.
    Good,
    /// Just opened, or nothing plays (this computer's sound).
    Waiting,
    /// Sound arrives but hardly any.
    Quiet,
    /// No sound at all, pure silence, or it won't open.
    Problem,
}

/// What a check means, in plain words, and what to do.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verdict {
    pub health: Health,
    pub said: String,
    pub fixes: Vec<String>,
}

const RDP_AUDIO: &str = "Remote Desktop decides which microphones a session gets. In Remote Desktop Connection on the other computer: Show Options → Local Resources → Remote audio → Settings. \"Play on remote computer\" lets the session use this computer's own microphones; \"Record from this computer\" gives it the microphone of the computer you connect from (it shows here as \"Remote Audio\"). Connect again after changing it, then Test every source.";
const RDP_OWN: &str = "If this computer's own microphone stays silent in Remote Desktop, sign in at the computer itself (or use a screen-sharing tool such as Quick Assist instead of Remote Desktop) and MothDMX hears it as usual.";

/// What `c` means. `remote`: MothDMX runs in a Remote Desktop session.
pub fn verdict(c: &SourceCheck, remote: bool) -> Verdict {
    let v = |health, said: String, fixes: Vec<String>| Verdict { health, said, fixes };
    let rdp = |fixes: &mut Vec<String>| {
        if remote {
            fixes.insert(0, RDP_AUDIO.into());
            fixes.insert(1, RDP_OWN.into());
        }
    };
    let last_error = c.errors.last().cloned().unwrap_or_default();
    if !c.opened {
        let mut fixes = vec![
            "Check it is plugged in and shows in Windows' Sound settings → Input.".to_string(),
            "Close other programs that may hold it on its own (a call, a recorder, a DJ program), then Test again.".to_string(),
        ];
        rdp(&mut fixes);
        let why = if last_error.is_empty() { String::new() } else { format!(": {last_error}") };
        return v(Health::Problem, format!("It couldn't open {}{why}.", c.name), fixes);
    }
    if c.open_secs < 1.0 {
        return v(Health::Waiting, "Starting to listen…".into(), vec![]);
    }
    if c.no_sound() {
        if c.loopback {
            return v(Health::Problem, "Windows sends nothing from the speakers.".into(), vec!["Check this computer has speakers or headphones set as its output in Sound settings.".into()]);
        }
        let mut said = "Nothing arrives from the microphone: Windows has it open (it shows \"in use\") but sends no sound at all.".to_string();
        if !last_error.is_empty() {
            said += &format!(" The device said: {last_error}.");
        }
        let mut fixes = vec![
            "Unplug the microphone and plug it in again, or pick another one in the list.".to_string(),
            "Another program may hold it on its own: Sound settings → the microphone → Properties → Advanced, untick \"Allow applications to take exclusive control of this device\".".to_string(),
        ];
        if c.reopened > 0 {
            fixes.push(format!("MothDMX opens it again by itself every few seconds (tried {} times so far).", c.reopened));
        }
        rdp(&mut fixes);
        return v(Health::Problem, said, fixes);
    }
    if c.silent {
        if c.loopback {
            return v(
                Health::Waiting,
                "Nothing is playing on this computer (or it plays through other speakers than the default ones).".into(),
                vec![
                    "Play some music here, or pick Microphone when the music plays somewhere else.".into(),
                    "Check the music player uses the default speakers (Sound settings → Output).".into(),
                ],
            );
        }
        let mut fixes = vec![
            format!("Check it isn't muted: Sound settings → Input → {} → Volume, and any mute switch on the microphone or mixer.", c.device.clone().unwrap_or_else(|| "the microphone".into())),
            "Privacy & security → Microphone: \"Microphone access\" and \"Let desktop apps access your microphone\" both on (Windows sends silence when they're off).".into(),
            "On a mixer or sound card, check the music goes into the input you picked (line-in or mic) and its level is up.".into(),
        ];
        if remote {
            fixes.insert(0, "This is a Remote Desktop session: Windows often blanks this computer's own microphones in one.".into());
        }
        rdp(&mut fixes);
        return v(Health::Problem, "Sound arrives but it is pure silence: every sample is exactly 0, so Windows (or the device) is blanking it.".into(), fixes);
    }
    let level = format!("{:.0} dB", c.peak_db);
    if c.peak_db < -60.0 {
        let fixes = vec![
            "Move the microphone closer to a speaker, or turn the music up.".into(),
            "Turn the input up: Sound settings → Input → the microphone → Volume (some have a Boost too).".into(),
            "Check you picked the input the music goes into (Test every source finds the loudest).".into(),
        ];
        return v(Health::Quiet, format!("Sound arrives but hardly any: the loudest is {level} (near nothing)."), fixes);
    }
    if c.peak_db < -45.0 {
        return v(Health::Good, format!("Hearing quiet sound (loudest {level}): the Auto DJ copes, closer or louder is better."), vec![]);
    }
    if c.peak_db > -0.5 && !c.loopback {
        return v(Health::Good, format!("Hearing sound, very loud (loudest {level}): turn the input down a little if it sounds distorted."), vec![]);
    }
    v(Health::Good, format!("Hearing sound: loudest {level}."), vec![])
}

/// MothDMX runs in a Remote Desktop session (`MOTHDMX_REMOTE=1` / `0` says so for testing).
pub fn remote_session() -> bool {
    if let Ok(v) = std::env::var("MOTHDMX_REMOTE") {
        return v == "1";
    }
    #[cfg(windows)]
    // SAFETY: plain query, no pointers
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
        GetSystemMetrics(SM_REMOTESESSION) != 0
    }
    #[cfg(not(windows))]
    false
}

/// Everything in words, to copy into a message or read in a console.
pub fn report(listening: &[SourceCheck], tested: &[SourceCheck], devices: &[String], error: Option<&str>, remote: bool) -> String {
    let mut o = String::new();
    o += &format!("MothDMX sound check ({} {})\n", std::env::consts::OS, env!("CARGO_PKG_VERSION"));
    o += &format!("Remote Desktop session: {}\n", if remote { "yes" } else { "no" });
    o += "Microphones listed:\n";
    for d in devices.iter().filter(|d| !d.is_empty()) {
        o += &format!("  - {d}\n");
    }
    if devices.iter().all(|d| d.is_empty()) {
        o += "  (none by name)\n";
    }
    if let Some(e) = error {
        o += &format!("Last problem starting to listen: {e}\n");
    }
    let mut section = |title: &str, list: &[SourceCheck]| {
        if list.is_empty() {
            return;
        }
        o += &format!("\n{title}\n");
        for c in list {
            o += &one(c, remote);
        }
    };
    section("Listening now:", listening);
    section("Tested:", tested);
    o
}

fn one(c: &SourceCheck, remote: bool) -> String {
    let v = verdict(c, remote);
    let mut o = format!(
        "* {}{}{}\n    {:?}: {}\n",
        c.name,
        if c.default { " (Windows' default)" } else { "" },
        if c.chosen { " (the Auto DJ follows this one)" } else { "" },
        v.health,
        v.said
    );
    if c.opened {
        let since = c.since_audio.map(|s| format!("{s:.1} s ago")).unwrap_or_else(|| "never".into());
        o += &format!(
            "    format {} | open {:.1} s | {} samples, {:.0}/s | last sound {since} | loudest {:.1} dB, average {:.1} dB{}{}\n",
            c.format,
            c.open_secs,
            c.samples,
            c.per_sec,
            c.peak_db,
            c.rms_db,
            if c.silent { " | ALL ZEROS" } else { "" },
            if c.reopened > 0 { format!(" | reopened {}x", c.reopened) } else { String::new() }
        );
    }
    for e in &c.errors {
        o += &format!("    error: {e}\n");
    }
    for f in &v.fixes {
        o += &format!("    try: {f}\n");
    }
    for l in &c.log {
        o += &format!("    {l}\n");
    }
    o
}

/// Wait up to `d`, a little at a time, until `stop`.
pub fn nap(stop: &std::sync::atomic::AtomicBool, d: Duration) {
    let end = Instant::now() + d;
    while Instant::now() < end && !stop.load(std::sync::atomic::Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(name: &str, loopback: bool) -> Meter {
        let m = Meter::new(name, (!loopback).then(|| name.to_string()), loopback);
        m.opened(name, "48000 Hz, 2 channels, F32", 48_000);
        // as if it had been open a while
        m.with(|s| s.opened = Some(Instant::now() - Duration::from_secs(5)));
        m
    }

    #[test]
    fn sound_arriving_is_measured() {
        let m = opened("Mic", false);
        let tone: Vec<f32> = (0..480).map(|i| 0.1 * (i as f32 * 0.3).sin()).collect();
        for _ in 0..10 {
            m.feed(&tone);
        }
        let c = m.check();
        assert!(!c.silent && !c.no_sound());
        assert!((c.peak_db - -20.0).abs() < 0.5, "{}", c.peak_db);
        assert!(c.rms_db < c.peak_db);
        assert_eq!(c.samples, 4800);
        assert_eq!(verdict(&c, false).health, Health::Good);
    }

    #[test]
    fn pure_zeros_are_a_problem_with_remote_desktop_tips() {
        let m = opened("Mic", false);
        m.feed(&[0.0; 480]);
        let c = m.check();
        assert!(c.silent);
        let v = verdict(&c, true);
        assert_eq!(v.health, Health::Problem);
        assert!(v.fixes.iter().any(|f| f.contains("Remote Desktop")), "{v:?}");
        assert!(!verdict(&c, false).fixes.iter().any(|f| f.contains("Remote Desktop")));
        // this computer's sound being silent only means nothing plays
        let l = opened("Speakers", true);
        l.feed(&[0.0; 480]);
        assert_eq!(verdict(&l.check(), false).health, Health::Waiting);
    }

    #[test]
    fn nothing_arriving_says_so() {
        let m = opened("Mic", false);
        m.error("The requested device is no longer available");
        m.error("The requested device is no longer available");
        let c = m.check();
        assert!(c.no_sound());
        assert_eq!(c.errors.len(), 1, "the same error is kept once");
        let v = verdict(&c, false);
        assert_eq!(v.health, Health::Problem);
        assert!(v.said.contains("no longer available"), "{}", v.said);
    }

    #[test]
    fn quiet_and_failed() {
        let m = opened("Mic", false);
        m.feed(&[0.0001; 480]);
        assert_eq!(verdict(&m.check(), false).health, Health::Quiet);
        let f = SourceCheck::failed("Microphone (X)", Some("X".into()), false, "not found");
        assert!(!f.opened);
        assert_eq!(verdict(&f, false).health, Health::Problem);
        let r = report(&[], &[f], &["".into(), "X".into()], None, true);
        assert!(r.contains("Remote Desktop session: yes") && r.contains("- X") && r.contains("not found"), "{r}");
    }
}
