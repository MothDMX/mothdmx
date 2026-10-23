//! Listening to the music, for the Auto DJ (`autodj`) and scenes set to step to the beat.
//!
//! The audio comes from this computer's own sound — whatever Spotify, YouTube or BBC Sounds play here (Windows:
//! WASAPI loopback of the default speakers through cpal; Linux/WSL: PulseAudio's monitor of the default output) — or
//! from a microphone / line-in for music that plays somewhere else (a phone on a Bluetooth speaker, the TV).
//! `Listen::Auto` opens both and goes with whichever has the music: this computer's sound while something plays on it,
//! else the microphone.
//!
//! Each source has its own `music::Analyzer` on one analysis thread (a microphone's made for a noisy room:
//! `Analyzer::microphone`); what the chosen one hears goes into the engine (`Engine::hear`) and its beats and drops
//! into `Engine::music_beat` / `music_drop` as they come.

use crate::music::{Analyzer, Event, Heard};
use crate::soundcheck::{Meter, SourceCheck};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What to listen to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Listen {
    /// This computer's sound when something plays on it, else the microphone.
    #[default]
    Auto,
    /// What this computer plays (Spotify, YouTube, BBC Sounds ...).
    ThisComputer,
    /// A microphone or line-in, by name ("" = the default one).
    Microphone(String),
}

impl Listen {
    pub fn label(&self) -> String {
        match self {
            Listen::Auto => "Automatic".into(),
            Listen::ThisComputer => "This computer's sound".into(),
            Listen::Microphone(d) if d.is_empty() => "Microphone".into(),
            Listen::Microphone(d) => format!("Microphone: {d}"),
        }
    }
}

/// One audio source a capture thread reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Capture {
    /// What this computer plays.
    Loopback,
    /// A microphone or line-in ("" = the default).
    Input(String),
    /// A recording played in real time (testing: raw mono f32 at 44.1 kHz, `MOTHDMX_LISTEN_FILE`).
    File(std::path::PathBuf),
}

/// Microphones and line-ins to offer ("" first: the default one).
pub fn input_devices() -> Vec<String> {
    #[cfg(windows)]
    {
        use cpal::traits::{DeviceTrait, HostTrait};
        let host = cpal::default_host();
        let mut v = vec![String::new()];
        if let Ok(devs) = host.input_devices() {
            v.extend(devs.filter_map(|d| d.name().ok()));
        }
        v
    }
    #[cfg(not(windows))]
    {
        vec![String::new()]
    }
}

/// Windows' default microphone (None: none, or not known here).
pub fn default_input() -> Option<String> {
    #[cfg(windows)]
    {
        use cpal::traits::{DeviceTrait, HostTrait};
        cpal::default_host().default_input_device().and_then(|d| d.name().ok())
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// What a capture of `what` is called before it opens.
pub fn label(what: &Capture) -> String {
    match what {
        Capture::Loopback => "This computer's sound".into(),
        Capture::Input(d) if d.is_empty() => "The default microphone".into(),
        Capture::Input(d) => format!("Microphone ({d})"),
        Capture::File(p) => format!("Test recording ({})", p.display()),
    }
}

/// A running capture; dropping it stops the thread.
pub struct SoundInput {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub name: String,
    /// How it is doing (the sound check).
    pub meter: Meter,
}

impl Drop for SoundInput {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Start capturing `what`. `on_samples(mono, rate)` is called from the capture thread every ~10 ms. While nothing
/// plays, a loopback capture gets no audio at all from Windows; it gets the same time of silence instead, so a
/// listener hears the music stop. A microphone that stops sending sound (unplugged, a Remote Desktop session connected
/// again) is opened again by itself.
pub fn start_capture(what: Capture, mut on_samples: impl FnMut(&[f32], u32) + Send + 'static) -> Result<SoundInput, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let device = match &what {
        Capture::Input(d) if !d.is_empty() => Some(d.clone()),
        Capture::Input(_) => default_input(),
        _ => None,
    };
    let meter = Meter::new(&label(&what), device, what == Capture::Loopback);
    let m2 = meter.clone();
    let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
    let thread = std::thread::Builder::new()
        .name("sound-input".into())
        .spawn(move || {
            let mut on = |s: &[f32], rate: u32| {
                m2.feed(s);
                on_samples(s, rate)
            };
            let res = match &what {
                Capture::File(p) => play_file(p, &s2, &tx, &m2, &mut on),
                _ => backend::run(&what, &s2, &tx, &m2, &mut on),
            };
            if let Err(e) = res {
                m2.error(&e);
                let _ = tx.send(Err(e));
            }
        })
        .map_err(|e| e.to_string())?;
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(name)) => Ok(SoundInput { stop, thread: Some(thread), name, meter }),
        Ok(Err(e)) => {
            stop.store(true, Ordering::Relaxed);
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            stop.store(true, Ordering::Relaxed);
            Err("the audio input did not start".into())
        }
    }
}

/// A recording as if it were heard: 10 ms at a time in real time, round and round.
fn play_file(path: &std::path::Path, stop: &AtomicBool, ready: &Sender<Result<String, String>>, meter: &Meter, on: &mut dyn FnMut(&[f32], u32)) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let audio: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    if audio.is_empty() {
        return Err("the recording is empty".into());
    }
    let name = format!("Test recording ({})", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    meter.opened(&name, "44100 Hz, 1 channel, f32 (a file)", 44_100);
    let _ = ready.send(Ok(name));
    let rate = 44_100usize;
    let start = Instant::now();
    let mut sent = 0usize;
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(10));
        let due = (start.elapsed().as_secs_f64() * rate as f64) as usize;
        if due > sent {
            let chunk: Vec<f32> = (sent..due).map(|i| audio[i % audio.len()]).collect();
            on(&chunk, rate as u32);
            sent = due;
        }
    }
    Ok(())
}

// ----------------------------------------------------------------- the last seconds heard

/// Sample rate of the clips kept for recognising songs (`recent_clip`).
pub const CLIP_RATE: u32 = 16_000;
/// Seconds kept.
pub const CLIP_SECS: usize = 15;

/// The last seconds the chosen source heard, at `CLIP_RATE`, mono.
struct ClipBuf {
    samples: std::collections::VecDeque<i16>,
    loopback: bool,
    source: String,
    /// The resampler: the sum and count of input samples for the next output one, and how far it is.
    acc: f32,
    n: u32,
    phase: u64,
}

static CLIP: Mutex<Option<ClipBuf>> = Mutex::new(None);

/// A few seconds of what it heard (to recognise the song).
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub samples: Vec<i16>,
    pub rate: u32,
    /// From this computer's sound (else a microphone or line-in).
    pub loopback: bool,
    /// The device's name.
    pub source: String,
}

impl Clip {
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / self.rate as f32
    }

    /// As a 16-bit mono WAV file.
    pub fn wav(&self) -> Vec<u8> {
        wav(&self.samples, self.rate)
    }
}

/// 16-bit mono PCM `samples` as a WAV file.
pub fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for x in samples {
        w.extend_from_slice(&x.to_le_bytes());
    }
    w
}

/// Keep `samples` (mono at `rate`) as the latest of what the chosen source heard.
pub fn clip_feed(samples: &[f32], rate: u32, loopback: bool, source: &str) {
    let Ok(mut g) = CLIP.lock() else { return };
    let fresh = g.as_ref().map(|c| c.source != source || c.loopback != loopback).unwrap_or(true);
    if fresh {
        *g = Some(ClipBuf { samples: Default::default(), loopback, source: source.to_string(), acc: 0.0, n: 0, phase: 0 });
    }
    let c = g.as_mut().unwrap();
    let rate = rate.max(1) as u64;
    for x in samples {
        // average the input samples that make each output one (a box filter is plenty for recognising a song)
        c.acc += *x;
        c.n += 1;
        c.phase += CLIP_RATE as u64;
        if c.phase >= rate {
            c.phase -= rate;
            let v = (c.acc / c.n as f32).clamp(-1.0, 1.0);
            c.samples.push_back((v * 32767.0) as i16);
            c.acc = 0.0;
            c.n = 0;
        }
    }
    let max = CLIP_RATE as usize * CLIP_SECS;
    while c.samples.len() > max {
        c.samples.pop_front();
    }
}

/// Forget what was heard (listening stopped, or another source took over).
pub fn clip_clear() {
    if let Ok(mut g) = CLIP.lock() {
        *g = None;
    }
}

/// The last `secs` seconds heard (None: nothing yet).
pub fn recent_clip(secs: f32) -> Option<Clip> {
    let g = CLIP.lock().ok()?;
    let c = g.as_ref()?;
    let n = ((secs.max(0.5) * CLIP_RATE as f32) as usize).min(c.samples.len());
    if n == 0 {
        return None;
    }
    let samples: Vec<i16> = c.samples.iter().skip(c.samples.len() - n).copied().collect();
    Some(Clip { samples, rate: CLIP_RATE, loopback: c.loopback, source: c.source.clone() })
}

// ----------------------------------------------------------------- testing every source

/// Listens to this computer's sound and every microphone for `secs` at once and says how each did (the sound check's
/// "Test every source"). Takes about `secs` (more when a device is slow to open).
pub fn test_all(secs: f32) -> Vec<SourceCheck> {
    let def = default_input();
    let mut wanted = vec![Capture::Loopback];
    wanted.extend(input_devices().into_iter().filter(|d| !d.is_empty()).map(Capture::Input));
    if wanted.len() == 1 {
        // (no names here: the default one)
        wanted.push(Capture::Input(String::new()));
    }
    let threads: Vec<_> = wanted
        .into_iter()
        .map(|what| {
            std::thread::spawn(move || {
                let loopback = what == Capture::Loopback;
                let device = match &what {
                    Capture::Input(d) if !d.is_empty() => Some(d.clone()),
                    _ => None,
                };
                match start_capture(what.clone(), |_, _| {}) {
                    Ok(input) => {
                        std::thread::sleep(Duration::from_secs_f32(secs.max(0.5)));
                        input.meter.check()
                    }
                    Err(e) => SourceCheck::failed(&label(&what), device, loopback, &e),
                }
            })
        })
        .collect();
    let mut out: Vec<SourceCheck> = threads.into_iter().filter_map(|t| t.join().ok()).collect();
    for c in out.iter_mut() {
        c.default = !c.loopback && c.device.is_some() && c.device == def;
    }
    out
}

// ----------------------------------------------------------------- the service

/// Audio from one source, for the analysis thread.
struct Chunk {
    source: usize,
    samples: Vec<f32>,
    rate: u32,
}

struct Running {
    inputs: Vec<SoundInput>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// The name of the source the music comes from now (the analysis thread updates it).
    active: Arc<Mutex<String>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.inputs.clear();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Owns the listening, so the desktop app, the web remote and the TCP codes can all start and stop it.
#[derive(Default)]
pub struct SoundService {
    running: Mutex<Option<Running>>,
    pub last_error: Mutex<Option<String>>,
}

impl SoundService {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn running(&self) -> bool {
        self.running.lock().unwrap().is_some()
    }

    /// What it listens to now ("This computer's sound (Speakers)", "Microphone (USB Audio)").
    pub fn device_name(&self) -> Option<String> {
        self.running.lock().unwrap().as_ref().map(|r| r.active.lock().unwrap().clone())
    }

    /// How each source it listens to is doing (empty: not listening).
    pub fn check(&self) -> Vec<SourceCheck> {
        let g = self.running.lock().unwrap();
        let Some(r) = g.as_ref() else { return Vec::new() };
        let active = r.active.lock().unwrap().clone();
        let def = default_input();
        r.inputs
            .iter()
            .map(|i| {
                let mut c = i.meter.check();
                c.chosen = i.name == active;
                c.default = !c.loopback && c.device.is_some() && c.device == def;
                c
            })
            .collect()
    }

    /// Start listening to what the location's Auto DJ settings say (already listening: nothing changes).
    pub fn start(&self, engine: &Arc<Mutex<crate::engine::Engine>>) -> Result<String, String> {
        if let Some(n) = self.device_name() {
            return Ok(n);
        }
        let listen = engine.lock().unwrap().show.autodj.listen.clone();
        let wanted: Vec<Capture> = match (&listen, std::env::var_os("MOTHDMX_LISTEN_FILE")) {
            // testing: a recording instead of the computer's sound or a microphone
            (_, Some(f)) => vec![Capture::File(f.into())],
            (Listen::Auto, _) => vec![Capture::Loopback, Capture::Input(String::new())],
            (Listen::ThisComputer, _) => vec![Capture::Loopback],
            (Listen::Microphone(d), _) => vec![Capture::Input(d.clone())],
        };
        let (tx, rx) = std::sync::mpsc::channel::<Chunk>();
        let mut inputs = Vec::new();
        let mut kinds = Vec::new();
        let mut errors = Vec::new();
        for (i, what) in wanted.into_iter().enumerate() {
            let tx2: Sender<Chunk> = tx.clone();
            let loopback = what == Capture::Loopback;
            match start_capture(what, move |s, rate| {
                let _ = tx2.send(Chunk { source: i, samples: s.to_vec(), rate });
            }) {
                Ok(input) => {
                    kinds.push((i, loopback, input.name.clone()));
                    inputs.push(input);
                }
                Err(e) => errors.push(e),
            }
        }
        if inputs.is_empty() {
            let e = match errors.first() {
                Some(e) => format!("Can't listen: {e}"),
                None => "Can't listen: no audio device".into(),
            };
            *self.last_error.lock().unwrap() = Some(e.clone());
            return Err(e);
        }
        let stop = Arc::new(AtomicBool::new(false));
        let first = kinds[0].2.clone();
        let active = Arc::new(Mutex::new(first.clone()));
        let (s2, a2, eng) = (stop.clone(), active.clone(), engine.clone());
        let thread = std::thread::Builder::new()
            .name("sound-analysis".into())
            .spawn(move || analyse(rx, kinds, s2, a2, eng))
            .map_err(|e| e.to_string())?;
        *self.running.lock().unwrap() = Some(Running { inputs, stop, thread: Some(thread), active });
        *self.last_error.lock().unwrap() = None;
        Ok(first)
    }

    pub fn stop(&self, engine: &Arc<Mutex<crate::engine::Engine>>) {
        let r = self.running.lock().unwrap().take();
        drop(r);
        clip_clear();
        engine.lock().unwrap().stop_hearing();
    }

    /// Listen again from the start (the source setting changed).
    pub fn restart(&self, engine: &Arc<Mutex<crate::engine::Engine>>) -> Result<String, String> {
        let was = self.running();
        if was {
            let r = self.running.lock().unwrap().take();
            drop(r);
        }
        self.start(engine)
    }
}

/// The analysis thread: feeds each source's audio to its analyzer, picks the source with the music and passes what it
/// hears to the engine.
fn analyse(rx: Receiver<Chunk>, kinds: Vec<(usize, bool, String)>, stop: Arc<AtomicBool>, active: Arc<Mutex<String>>, engine: Arc<Mutex<crate::engine::Engine>>) {
    let n = kinds.iter().map(|k| k.0 + 1).max().unwrap_or(1);
    // a microphone hears the music through the room (its noise, people talking): it has its own way of listening
    let mic = |i: usize| kinds.iter().any(|k| k.0 == i && !k.1);
    let mut analyzers: Vec<Analyzer> = (0..n).map(|i| if mic(i) { Analyzer::microphone() } else { Analyzer::new() }).collect();
    let mut events: Vec<Vec<Event>> = vec![Vec::new(); n];
    // when each source last heard something (to choose in Automatic)
    let mut heard_at: Vec<Option<Instant>> = vec![None; n];
    let mut chosen = kinds[0].0;
    let mut last_publish = Instant::now();
    let mut hint: Option<f32> = None;
    while !stop.load(Ordering::Relaxed) {
        let got = rx.recv_timeout(Duration::from_millis(20));
        if let Ok(c) = got {
            if c.source < n {
                analyzers[c.source].feed(&c.samples, c.rate, &mut events[c.source]);
                if c.source == chosen {
                    if let Some(k) = kinds.iter().find(|k| k.0 == chosen) {
                        clip_feed(&c.samples, c.rate, k.1, &k.2);
                    }
                }
                // (a source's first second can hold old audio from the device's buffer)
                if analyzers[c.source].hearing().heard != Heard::Quiet && analyzers[c.source].seconds() > 1.0 {
                    heard_at[c.source] = Some(Instant::now());
                }
            }
        }
        // Automatic: this computer's sound while it has played in the last 3 s, else the microphone
        let loop_src = kinds.iter().find(|k| k.1).map(|k| k.0);
        let mic_src = kinds.iter().find(|k| !k.1).map(|k| k.0);
        let pick = match (loop_src, mic_src) {
            (Some(l), Some(m)) => {
                let recent = heard_at[l].is_some_and(|t| t.elapsed() < Duration::from_secs(3));
                if recent {
                    l
                } else {
                    m
                }
            }
            (Some(l), None) => l,
            (None, Some(m)) => m,
            (None, None) => chosen,
        };
        if pick != chosen {
            chosen = pick;
            if let Some(k) = kinds.iter().find(|k| k.0 == chosen) {
                *active.lock().unwrap() = k.2.clone();
            }
        }
        let has_events = !events[chosen].is_empty();
        if has_events || last_publish.elapsed() >= Duration::from_millis(40) {
            last_publish = Instant::now();
            let h = analyzers[chosen].hearing();
            let name = active.lock().unwrap().clone();
            let wave = analyzers[chosen].take_wave();
            let mut e = engine.lock().unwrap();
            e.hear_wave(&wave);
            e.hear(h, &name);
            for ev in events[chosen].drain(..) {
                match ev {
                    Event::Beat { bar_beat } => e.music_beat(Some(bar_beat)),
                    Event::Drop => e.music_drop(),
                }
            }
            // what is known about the song helps choose between half and double tempo
            let want = e.autodj.tempo_hint();
            drop(e);
            if want != hint {
                hint = want;
                for a in analyzers.iter_mut() {
                    a.set_hint(hint);
                }
            }
        }
        for (i, ev) in events.iter_mut().enumerate() {
            if i != chosen {
                ev.clear();
                analyzers[i].take_wave();
            }
        }
    }
}

// ----------------------------------------------------------------- backends

#[cfg(not(windows))]
mod backend {
    //! PulseAudio "simple" API, loaded with dlopen so no build-time dependency is needed. This computer's sound is the
    //! monitor of the default output.
    use super::Capture;
    use crate::soundcheck::Meter;
    use libloading::{Library, Symbol};
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;

    #[repr(C)]
    struct SampleSpec {
        format: c_int,
        rate: u32,
        channels: u8,
    }
    #[repr(C)]
    struct BufferAttr {
        maxlength: u32,
        tlength: u32,
        prebuf: u32,
        minreq: u32,
        fragsize: u32,
    }
    const PA_STREAM_RECORD: c_int = 2;
    const PA_SAMPLE_FLOAT32LE: c_int = 5;
    const RATE: u32 = 44_100;

    type NewFn = unsafe extern "C" fn(
        *const c_char,
        *const c_char,
        c_int,
        *const c_char,
        *const c_char,
        *const SampleSpec,
        *const c_void,
        *const BufferAttr,
        *mut c_int,
    ) -> *mut c_void;
    type ReadFn = unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_int) -> c_int;
    type FreeFn = unsafe extern "C" fn(*mut c_void);

    pub fn run(what: &Capture, stop: &AtomicBool, ready: &Sender<Result<String, String>>, meter: &Meter, on: &mut dyn FnMut(&[f32], u32)) -> Result<(), String> {
        let lib = unsafe { Library::new("libpulse-simple.so.0") }.map_err(|e| format!("PulseAudio not available: {e}"))?;
        let new: Symbol<NewFn> = unsafe { lib.get(b"pa_simple_new\0") }.map_err(|e| e.to_string())?;
        let read: Symbol<ReadFn> = unsafe { lib.get(b"pa_simple_read\0") }.map_err(|e| e.to_string())?;
        let free: Symbol<FreeFn> = unsafe { lib.get(b"pa_simple_free\0") }.map_err(|e| e.to_string())?;
        let spec = SampleSpec { format: PA_SAMPLE_FLOAT32LE, rate: RATE, channels: 1 };
        // ~10 ms fragments: beats arrive on time
        let attr = BufferAttr { maxlength: u32::MAX, tlength: u32::MAX, prebuf: u32::MAX, minreq: u32::MAX, fragsize: 441 * 4 };
        let (device, name) = match what {
            Capture::Loopback => ("@DEFAULT_MONITOR@".to_string(), "This computer's sound".to_string()),
            Capture::Input(d) if d.is_empty() => (String::new(), "Microphone".to_string()),
            Capture::Input(d) => (d.clone(), format!("Microphone ({d})")),
            Capture::File(_) => return Err("a recording isn't an audio device".into()),
        };
        let app = CString::new("MothDMX").unwrap();
        let stream = CString::new("Auto DJ").unwrap();
        let dev = CString::new(device.clone()).unwrap_or_default();
        let mut err: c_int = 0;
        let s = unsafe {
            new(
                std::ptr::null(),
                app.as_ptr(),
                PA_STREAM_RECORD,
                if device.is_empty() { std::ptr::null() } else { dev.as_ptr() },
                stream.as_ptr(),
                &spec,
                std::ptr::null(),
                &attr,
                &mut err,
            )
        };
        if s.is_null() {
            return Err(format!("could not open {} (PulseAudio error {err})", name.to_lowercase()));
        }
        meter.opened(&name, "44100 Hz, 1 channel, float (PulseAudio)", RATE);
        let _ = ready.send(Ok(name));
        let mut buf = vec![0f32; 441];
        while !stop.load(Ordering::Relaxed) {
            let r = unsafe { read(s, buf.as_mut_ptr() as *mut c_void, buf.len() * 4, &mut err) };
            if r < 0 {
                unsafe { free(s) };
                return Err(format!("reading the audio failed (error {err})"));
            }
            on(&buf, RATE);
        }
        unsafe { free(s) };
        Ok(())
    }
}

#[cfg(windows)]
mod backend {
    //! cpal (WASAPI). The stream is opened again when the device stops: it reports an error (unplugged, the default
    //! speakers changed, a Remote Desktop session connected again) or a microphone sends nothing for a while
    //! (capture devices send sound all the time, silence included).
    use super::Capture;
    use crate::soundcheck::{nap, Meter};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// A microphone that sends nothing for this long is opened again.
    const STALLED: Duration = Duration::from_secs(3);

    /// An open stream and what it collects.
    struct Open {
        _stream: cpal::Stream,
        name: String,
        rate: u32,
        queue: Arc<Mutex<Vec<f32>>>,
        /// The device reported an error.
        failed: Arc<AtomicBool>,
    }

    pub fn run(what: &Capture, stop: &AtomicBool, ready: &Sender<Result<String, String>>, meter: &Meter, on: &mut dyn FnMut(&[f32], u32)) -> Result<(), String> {
        let loopback = *what == Capture::Loopback;
        let mut started = false;
        while !stop.load(Ordering::Relaxed) {
            let open = match open(what, meter) {
                Ok(o) => o,
                Err(e) if !started => return Err(e),
                Err(e) => {
                    meter.error(&e);
                    nap(stop, Duration::from_secs(3));
                    continue;
                }
            };
            if !started {
                let _ = ready.send(Ok(open.name.clone()));
                started = true;
            }
            match pump(&open, loopback, stop, on) {
                Some(why) => {
                    meter.note(&why);
                    drop(open);
                    nap(stop, Duration::from_secs(1));
                }
                None => break,
            }
        }
        Ok(())
    }

    fn open(what: &Capture, meter: &Meter) -> Result<Open, String> {
        let host = cpal::default_host();
        let loopback = *what == Capture::Loopback;
        let (dev, cfg) = match what {
            // an input stream on the speakers records what they play (WASAPI loopback)
            Capture::Loopback => {
                let d = host.default_output_device().ok_or("no speakers or headphones to listen to")?;
                let c = d.default_output_config().map_err(|e| e.to_string())?;
                (d, c)
            }
            Capture::Input(name) => {
                let d = if name.is_empty() {
                    host.default_input_device().ok_or("no microphone or line-in")?
                } else {
                    host.input_devices()
                        .map_err(|e| e.to_string())?
                        .find(|d| d.name().map(|n| n == *name).unwrap_or(false))
                        .ok_or_else(|| format!("the microphone '{name}' isn't connected"))?
                };
                let c = d.default_input_config().map_err(|e| e.to_string())?;
                (d, c)
            }
            Capture::File(_) => return Err("a recording isn't an audio device".into()),
        };
        let dev_name = dev.name().unwrap_or_else(|_| "audio".into());
        let name = if loopback { format!("This computer's sound ({dev_name})") } else { format!("Microphone ({dev_name})") };
        let rate = cfg.sample_rate().0;
        let format = format!("{rate} Hz, {} channel{}, {:?}", cfg.channels(), if cfg.channels() == 1 { "" } else { "s" }, cfg.sample_format());
        let queue: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
        let failed = Arc::new(AtomicBool::new(false));
        let (f2, m2) = (failed.clone(), meter.clone());
        let err = move |e: cpal::StreamError| {
            f2.store(true, Ordering::Relaxed);
            m2.error(&e.to_string());
        };
        let q = queue.clone();
        let sc: cpal::StreamConfig = cfg.config();
        use cpal::SampleFormat as F;
        let stream = match cfg.sample_format() {
            F::F32 => build::<f32>(&dev, &sc, q, err),
            F::I16 => build::<i16>(&dev, &sc, q, err),
            F::I32 => build::<i32>(&dev, &sc, q, err),
            F::U16 => build::<u16>(&dev, &sc, q, err),
            F::U8 => build::<u8>(&dev, &sc, q, err),
            F::I8 => build::<i8>(&dev, &sc, q, err),
            F::F64 => build::<f64>(&dev, &sc, q, err),
            other => return Err(format!("{name} gives sound as {other:?}, which MothDMX can't read")),
        }
        .map_err(|e| format!("{name} wouldn't open: {e}"))?;
        stream.play().map_err(|e| format!("{name} wouldn't start: {e}"))?;
        meter.opened(&name, &format, rate);
        Ok(Open { _stream: stream, name, rate, queue, failed })
    }

    /// An input stream that mixes each frame down to mono into `q`.
    fn build<T>(dev: &cpal::Device, cfg: &cpal::StreamConfig, q: Arc<Mutex<Vec<f32>>>, err: impl FnMut(cpal::StreamError) + Send + 'static) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        T: cpal::SizedSample + Send + 'static,
        f32: cpal::FromSample<T>,
    {
        let channels = (cfg.channels as usize).max(1);
        dev.build_input_stream(
            cfg,
            move |d: &[T], _: &_| {
                let mut q = q.lock().unwrap();
                q.extend(d.chunks(channels).map(|f| f.iter().map(|v| <f32 as cpal::FromSample<T>>::from_sample_(*v)).sum::<f32>() / channels as f32));
            },
            err,
            None,
        )
    }

    /// Passes the sound on every ~10 ms until asked to stop (None) or the stream stops working (why).
    fn pump(open: &Open, loopback: bool, stop: &AtomicBool, on: &mut dyn FnMut(&[f32], u32)) -> Option<String> {
        let mut last_audio = Instant::now();
        let mut last_loop = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(10));
            let now = Instant::now();
            let elapsed = now.duration_since(last_loop);
            last_loop = now;
            let chunk: Vec<f32> = std::mem::take(&mut *open.queue.lock().unwrap());
            if !chunk.is_empty() {
                last_audio = now;
                on(&chunk, open.rate);
            } else if loopback && now.duration_since(last_audio) > Duration::from_millis(60) {
                // Windows sends nothing while nothing plays: that is silence
                let n = (elapsed.as_secs_f64() * open.rate as f64) as usize;
                on(&vec![0.0; n.min(open.rate as usize)], open.rate);
            }
            if open.failed.load(Ordering::Relaxed) {
                return Some("the device stopped working: opening it again".into());
            }
            if !loopback && now.duration_since(last_audio) > STALLED {
                return Some(format!("no sound came from it for {} s: opening it again", STALLED.as_secs()));
            }
        }
        None
    }
}
