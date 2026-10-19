//! Listening to music: where the beat is (tempo and when each beat falls, so lights can land on it), how big the
//! music is (energy), the big moments (a breakdown, a build-up, the drop), and whether it is music at all: someone
//! talking (a DJ between songs, people chatting) or quiet (the music stopped).
//!
//! `Analyzer::feed` takes mono audio at any sample rate. It works at 22 050 Hz on frames of 1024 samples every 256
//! (11.6 ms):
//! * an FFT per frame; the rise of each frequency's loudness (spectral flux, on a log scale so it doesn't depend on
//!   the volume) marks where notes and drums start: the onset curve. The bass band alone marks the kick drum.
//! * tempo: the onset curve over the last 6 s is compared with itself shifted (autocorrelation); the shift that
//!   matches best, weighted towards the tempos dance music has (118-140 BPM, faster rather than slower; or near a
//!   tempo hint), is the beat: first which beat (with only a gentle pull), then whether half, the same or double it.
//!   Between a fast tempo (140-200 BPM) and half of it, its eighths decide: drum & bass repeats strongly every eighth
//!   of 174 (its hats, and its drums without them), hip-hop and R&B at 87 hardly every sixteenth (`fast_weight`).
//!   How well it matches (`clarity`) says how clearly there is a beat at all.
//! * beats are predicted ahead of time (so the lights can be on the beat, not after it) and each prediction is
//!   checked against the onset curve once the audio is in: a small correction keeps the predictions locked on (a
//!   phase-locked loop), and a full re-sync when the beat turns out to be elsewhere. The beat with the most kick drum
//!   in the bar counts as its first beat.
//! * energy: loudness compared with the rest of the song, how busy it is (onsets a second) and how much bass.
//! * talking: music has a steady beat or deep bass (usually both), and its sounds are steady and tonal. Speech has
//!   neither beat nor bass, and jumps between voiced sounds and noisy ones (s, f, t): the zero-crossing rate and the
//!   flatness of the voice band swing a lot. Measured on recordings (house, hip-hop, indie, an audiobook, talk over a
//!   music bed), together these tell the two apart in 95-99 % of 3-second windows; single measures don't.
//! * through a microphone (`Analyzer::microphone`, a room or a club): its rumble is filtered out, the onsets are
//!   measured at the same level however loud it is, and a beat the tempo analysis keeps finding steadily is music
//!   however much the people near it talk (talking never keeps one beat). Tested on recordings played into a
//!   simulated room: reverb, three people talking as loud as the music, the crowd's noise, a phone's small speaker.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// The rate the analysis works at.
pub const RATE: f32 = 22_050.0;
const N: usize = 1024;
const HOP: usize = 256;
/// Analysis frames a second (~86).
pub const FPS: f32 = RATE / HOP as f32;
/// Frames of history kept (8 s).
const HIST: usize = 690;
/// Frames the tempo is worked out over (6 s).
const TEMPO_WIN: usize = 517;
pub const MIN_BPM: f32 = 60.0;
pub const MAX_BPM: f32 = 200.0;
/// Beats are announced this many frames (~58 ms) before they are due: the time the sound takes through the sound card,
/// the analysis, the DMX output and the light itself.
const LOOKAHEAD: f64 = 5.0;
/// When the loudest moment of the last 0.6 s is below this (dBFS, 1/300 of full scale), it counts as quiet.
pub const QUIET_DB: f32 = -50.0;
/// Rows of the slow history a second, and how many are kept (60 s).
const SLOW_EVERY: u64 = 8;
const SLOW_KEEP: usize = 646;
/// Frequency bands (FFT bins of 21.5 Hz): kick / bass, the voice, hats and cymbals.
const BASS: (usize, usize) = (2, 6);
const VOICE: (usize, usize) = (14, 139);
const HIGH: (usize, usize) = (117, 464);
const TOP: usize = 464;
/// Onsets below this bin (2.5 kHz: kick, bass, snare, not the hats) place the beats.
const BEAT_TOP: usize = 116;
/// The waveform's colours: lows up to this bin (215 Hz: kick, bass), mids up to `BEAT_TOP`, highs above.
const LOWS_TOP: usize = 10;
/// Frames in one slice of the waveform (~46 ms, ~21.5 a second).
pub const WAVE_FRAMES: u64 = 4;
/// Seconds one slice of the waveform covers.
pub const WAVE_SECS: f64 = WAVE_FRAMES as f64 / FPS as f64;
/// Slices kept for whoever reads them (`Analyzer::take_wave`) before the oldest go.
const WAVE_KEEP: usize = 1400;
/// Through a microphone, a beat found this steadily (`Features::steady`) is music whatever else is heard.
const STEADY: f32 = 0.75;
/// How far the beat tracker's own period may be from the tempo analysis's (to keep in step with the music).
const DRIFT: f64 = 0.015;
/// The loudness (RMS) a microphone's onsets are measured at.
const MIC_LEVEL: f32 = 0.025;
/// Below this a microphone hears quiet (dBFS; a microphone's own hiss is lower, music played far from it isn't).
const MIC_QUIET_DB: f32 = -58.0;
/// The edge the beat already found has over others in the tempo analysis.
const HOLD: f32 = 1.25;
/// Fast tempos (BPM) that could be heard at half (drum & bass, hardcore, hard trance): their eighths decide.
const FAST_BPM: (f64, f64) = (140.0, 200.0);

/// How much more (or less) a fast tempo counts than half of it, from how strongly the music repeats every eighth of
/// it (`Analyzer::eighths`): drum & bass, hardcore and trance 0.2-0.7 (up to three times), hip-hop and R&B at half of
/// it about 0 (half as much); in between (hip-hop through a microphone reaches 0.19) it says little.
fn fast_weight(eighths: f32) -> f32 {
    if eighths > 0.17 {
        1.0 + 2.0 * ((eighths - 0.17) / 0.06).min(1.0)
    } else if eighths < 0.08 {
        1.0 - 0.5 * ((0.08 - eighths) / 0.06).min(1.0)
    } else {
        1.0
    }
}

/// What it hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Heard {
    /// Nothing, or hardly anything: the music stopped.
    #[default]
    Quiet,
    Music,
    /// Someone talking (a DJ, people chatting) and no music to speak of.
    Talk,
}

impl Heard {
    pub fn name(self) -> &'static str {
        match self {
            Heard::Quiet => "Quiet",
            Heard::Music => "Music",
            Heard::Talk => "Talking",
        }
    }
}

/// Where the music is in a song.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Section {
    /// Playing along normally.
    #[default]
    Groove,
    /// The bass and drums dropped out.
    Breakdown,
    /// Getting bigger and busier towards a drop.
    BuildUp,
}

impl Section {
    pub fn name(self) -> &'static str {
        match self {
            Section::Groove => "Groove",
            Section::Breakdown => "Breakdown",
            Section::BuildUp => "Build-up",
        }
    }
}

/// Something that just happened in the music.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// A beat is due now (announced a moment early). `bar_beat` 0 is the first beat of a bar.
    Beat { bar_beat: u8 },
    /// The bass came back in after a breakdown or build-up: the drop.
    Drop,
}

/// The state of the music now (for the screens, and for the Auto DJ between events).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Hearing {
    pub heard: Heard,
    /// Loudness (dBFS, about the last half second) and the same as 0-1 for a meter.
    pub db: f32,
    pub level: f32,
    /// Beats per minute (0: no beat found yet).
    pub bpm: f32,
    /// How clearly there is a beat, 0-1.
    pub clarity: f32,
    /// How big the music is now compared with the rest of it, 0-1.
    pub energy: f32,
    pub section: Section,
    /// Seconds since the section began (a breakdown or the build-up after it: since the bass went).
    #[serde(default)]
    pub section_secs: f32,
    /// How much it sounds like talking, 0-1.
    pub speech: f32,
    /// Beats so far, and where the last one is in its bar (0 = first beat).
    pub beats: u64,
    pub bar_beat: u8,
    pub drops: u32,
}

/// One slice of the waveform (`WAVE_SECS`, ~46 ms): how loud it was and what the sound was made of, for the screens.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WaveCol {
    /// The loudest sample (0-1) and the average loudness (RMS) in the slice.
    pub peak: f32,
    pub rms: f32,
    /// How much of the sound is lows (kick, bass), mids (voices, instruments) and highs (hats, cymbals), weighted so
    /// that music has some of each; they add up to 1.
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    /// A beat was announced in the slice while it heard music: where it is in its bar (0 = the first beat).
    pub beat: Option<u8>,
    /// The drop was heard in the slice.
    pub drop: bool,
    pub heard: Heard,
}

/// The waveform slice being added up.
#[derive(Default)]
struct WaveAcc {
    frames: u64,
    peak: f32,
    sq: f32,
    bands: [f32; 3],
    beat: Option<u8>,
    drop: bool,
}

/// The measurements behind the talking / energy decisions (for tuning and the probe example).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Features {
    /// Bass loudness minus voice-band loudness over the last 3 s, dB.
    pub bass_vs_voice: f32,
    /// How much the zero-crossing rate swings (voiced / noisy sounds taking turns), over 3 s.
    pub zcr_swing: f32,
    /// How much the voice band's flatness (tonal / noisy) swings, over 3 s.
    pub flat_swing: f32,
    /// The music score the talking decision comes from (above 0: music).
    pub score: f32,
    /// Onsets a second (scaled 0-1).
    pub busy: f32,
    /// How steadily the tempo analysis keeps finding the same beat (0-1, over ~8 s): music holds one, people
    /// talking don't.
    pub steady: f32,
}

// ----------------------------------------------------------------- FFT

/// A radix-2 complex FFT of a fixed size.
struct Fft {
    n: usize,
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<usize>,
}

impl Fft {
    fn new(n: usize) -> Fft {
        let bits = n.trailing_zeros();
        let rev = (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect();
        let a = |j: usize| std::f32::consts::TAU * j as f32 / n as f32;
        Fft { n, cos: (0..n / 2).map(|j| a(j).cos()).collect(), sin: (0..n / 2).map(|j| a(j).sin()).collect(), rev }
    }

    fn run(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        for i in 0..n {
            let j = self.rev[i];
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut size = 2;
        while size <= n {
            let half = size / 2;
            let step = n / size;
            for start in (0..n).step_by(size) {
                for k in 0..half {
                    let (c, s) = (self.cos[k * step], -self.sin[k * step]);
                    let (a, b) = (start + k, start + k + half);
                    let tr = re[b] * c - im[b] * s;
                    let ti = re[b] * s + im[b] * c;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            size *= 2;
        }
    }
}

// ----------------------------------------------------------------- resampling

/// Any input rate to `RATE`: a gentle low-pass against aliasing, then linear interpolation.
struct Resampler {
    /// Input samples per output sample.
    ratio: f64,
    pos: f64,
    prev: f32,
    lp: [f32; 2],
    a: f32,
}

impl Resampler {
    fn new(rate_in: u32) -> Resampler {
        let rate_in = rate_in.max(8_000) as f32;
        // below the output's Nyquist frequency; nothing to do when the input isn't faster
        let cut = (RATE * 0.42).min(rate_in * 0.45);
        Resampler { ratio: rate_in as f64 / RATE as f64, pos: 0.0, prev: 0.0, lp: [0.0; 2], a: 1.0 - (-std::f32::consts::TAU * cut / rate_in).exp() }
    }

    fn push(&mut self, x: f32, out: &mut Vec<f32>) {
        let y = if self.ratio > 1.01 {
            self.lp[0] += self.a * (x - self.lp[0]);
            self.lp[1] += self.a * (self.lp[0] - self.lp[1]);
            self.lp[1]
        } else {
            x
        };
        while self.pos <= 1.0 {
            out.push(self.prev + (y - self.prev) * self.pos as f32);
            self.pos += self.ratio;
        }
        self.pos -= 1.0;
        self.prev = y;
    }
}

// ----------------------------------------------------------------- helpers

fn db(power: f32) -> f32 {
    10.0 * power.max(1e-12).log10()
}

/// The `q` quantile (0-1) of `v` (copied and sorted).
fn quantile(v: &[f32], q: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    s[((s.len() - 1) as f32 * q.clamp(0.0, 1.0)).round() as usize]
}

fn mean(v: impl Iterator<Item = f32>) -> f32 {
    let (s, n) = v.fold((0.0, 0usize), |(s, n), x| (s + x, n + 1));
    if n == 0 {
        0.0
    } else {
        s / n as f32
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// A fixed-length history, oldest first.
#[derive(Default)]
struct Ring {
    v: VecDeque<f32>,
    cap: usize,
}

impl Ring {
    fn new(cap: usize) -> Ring {
        Ring { v: VecDeque::with_capacity(cap + 1), cap }
    }

    fn push(&mut self, x: f32) {
        self.v.push_back(x);
        if self.v.len() > self.cap {
            self.v.pop_front();
        }
    }

    fn len(&self) -> usize {
        self.v.len()
    }

    /// The last `n` values (fewer when there aren't that many), oldest first.
    fn last(&self, n: usize) -> impl Iterator<Item = f32> + '_ {
        self.v.iter().skip(self.v.len().saturating_sub(n)).copied()
    }

    /// The value `back` frames before the newest (0 = the newest), linearly between frames.
    fn at_back(&self, back: f64) -> f32 {
        let n = self.v.len();
        if n == 0 || back < 0.0 {
            return 0.0;
        }
        let i = back.floor() as usize;
        if i + 1 >= n {
            return if i < n { self.v[n - 1 - i] } else { 0.0 };
        }
        let f = (back - i as f64) as f32;
        self.v[n - 1 - i] * (1.0 - f) + self.v[n - 2 - i] * f
    }
}

/// The last `n` frames of an onset curve with its slow swell taken out (only the peaks stay), oldest first.
fn peaks_of(r: &Ring, n: usize) -> Vec<f32> {
    let o: Vec<f32> = r.last(n).collect();
    let m = o.len();
    let half = 10usize;
    let mut sum = 0.0f32;
    let mut prefix = Vec::with_capacity(m + 1);
    prefix.push(0.0);
    for x in &o {
        sum += x;
        prefix.push(sum);
    }
    (0..m)
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(m));
            let local = (prefix[b] - prefix[a]) / (b - a) as f32;
            (o[i] - local).max(0.0)
        })
        .collect()
}

/// How strongly a curve (its peaks, oldest first) repeats every `lag` frames, against how strong it is at all (0 = not
/// at all, 1 = exactly): the best of the frames round `lag`.
fn repeats(o: &[f32], lag: f64) -> f32 {
    let m = o.len();
    let avg = mean(o.iter().copied());
    let c: Vec<f32> = o.iter().map(|x| x - avg).collect();
    let r0 = c.iter().map(|x| x * x).sum::<f32>() / m.max(1) as f32;
    if r0 <= 1e-9 {
        return 0.0;
    }
    let at = |l: usize| if l == 0 || l >= m { 0.0 } else { (l..m).map(|t| c[t] * c[t - l]).sum::<f32>() / (m - l) as f32 };
    let l = lag.round() as usize;
    (l.saturating_sub(1)..=l + 1).map(at).fold(f32::MIN, f32::max) / r0
}

/// One row of the slow history (every `SLOW_EVERY` frames).
#[derive(Clone, Copy, Default)]
struct Slow {
    loud: f32,
    bass: f32,
    high: f32,
    music: bool,
}

/// How usual a tempo is for music played to dance to (0..1): house, techno and pop sit at 118-140 BPM, trance,
/// dubstep, drum & bass and hardstyle above, so faster tempos fall off slowly. Below 118 it falls off quickly: a
/// track whose kick only lands every other beat (an intro, a breakdown's half-time) is read at its real tempo, not
/// half of it. Hip-hop round 90 still counts as usual enough to stay there when its beat says so.
pub fn usual_tempo(bpm: f32) -> f32 {
    let (from, width) = if bpm < 118.0 { (118.0, 0.45) } else if bpm > 140.0 { (140.0, 0.8) } else { return 1.0 };
    (-0.5 * ((bpm / from).log2() / width).powi(2)).exp()
}

// ----------------------------------------------------------------- the analyzer

pub struct Analyzer {
    fft: Fft,
    window: Vec<f32>,
    rs: Resampler,
    rate_in: u32,
    buf: VecDeque<f32>,
    fresh: usize,
    tmp: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    prev_log: Vec<f32>,
    /// Frames analysed so far.
    frame: u64,
    // per-frame histories
    odf: Ring,
    /// Onsets of the kick, bass and snare (the bass counted twice): where the beats are. Hi-hats between the beats
    /// would pull the beat onto the off-beat.
    beat_odf: Ring,
    bass_flux: Ring,
    rms: Ring,
    zcr: Ring,
    flat: Ring,
    bass_p: Ring,
    voice_p: Ring,
    /// Frames since it last was quiet (talking is only decided after a few seconds of sound).
    sound_frames: u64,
    // smoothed band powers
    loud_pow: f32,
    bass_pow: f32,
    /// The bass over ~0.05 s (the drop is heard on its first kick).
    bass_fast: f32,
    voice_pow: f32,
    high_pow: f32,
    slow: VecDeque<Slow>,
    // tempo
    /// Frames per beat (0 = no beat found).
    period: f64,
    /// The period the tempo analysis gives (the beat tracker's own may drift slightly round it).
    period_est: f64,
    candidate: Option<(f64, u32)>,
    /// How strong the pulse of eighths is at a fast tempo (140-200 BPM: the hats and drums of drum & bass, hardcore,
    /// trance) over the last few seconds, and the beat (frames) it was measured for: it tells a fast beat from half of
    /// it (`fast_weight`).
    eighths: (f64, f32),
    clarity: f32,
    /// How clear the beat found has been while the analysis kept finding it.
    beat_clarity: f32,
    clear_since: u64,
    hint: Option<f32>,
    // beat tracker
    next_beat: f64,
    beat_no: u64,
    /// Predicted beats waiting to be checked against the onsets: (beat number, frame).
    checks: VecDeque<(u64, f64)>,
    off_count: u32,
    bar_acc: [f32; 4],
    downbeat: u64,
    last_bar_beat: u8,
    // the rest
    speech: f32,
    heard: Heard,
    section: Section,
    section_since: u64,
    energy: f32,
    drops: u32,
    /// The frame of the last drop.
    last_drop: u64,
    feat: Features,
    /// Listening through a microphone: its rumble is filtered out, the onsets are measured at the same level however
    /// loud it is, a quieter sound still counts as sound, and people talking over the music don't turn it into
    /// talking while its beat goes on.
    mic: bool,
    /// The onsets' loudness over the last few seconds (to even their level out).
    onset_level: f32,
    /// The microphone's last sample in and out of the filter that takes out its DC offset and rumble below ~20 Hz.
    dc: (f32, f32),
    wave_acc: WaveAcc,
    wave: VecDeque<WaveCol>,
}

impl Default for Analyzer {
    fn default() -> Self {
        Analyzer::new()
    }
}

impl Analyzer {
    pub fn new() -> Analyzer {
        let window = (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect();
        Analyzer {
            fft: Fft::new(N),
            window,
            rs: Resampler::new(44_100),
            rate_in: 44_100,
            buf: VecDeque::with_capacity(N + 1),
            fresh: 0,
            tmp: Vec::with_capacity(4096),
            re: vec![0.0; N],
            im: vec![0.0; N],
            prev_log: vec![0.0; N / 2 + 1],
            frame: 0,
            odf: Ring::new(HIST),
            beat_odf: Ring::new(HIST),
            bass_flux: Ring::new(HIST),
            rms: Ring::new(HIST),
            zcr: Ring::new(HIST),
            flat: Ring::new(HIST),
            bass_p: Ring::new(HIST),
            voice_p: Ring::new(HIST),
            sound_frames: 0,
            loud_pow: 0.0,
            bass_pow: 0.0,
            bass_fast: 0.0,
            voice_pow: 0.0,
            high_pow: 0.0,
            slow: VecDeque::with_capacity(SLOW_KEEP + 1),
            period: 0.0,
            period_est: 0.0,
            candidate: None,
            eighths: (0.0, 0.0),
            clarity: 0.0,
            beat_clarity: 0.0,
            clear_since: 0,
            hint: None,
            next_beat: 0.0,
            beat_no: 0,
            checks: VecDeque::new(),
            off_count: 0,
            bar_acc: [0.0; 4],
            downbeat: 0,
            last_bar_beat: 0,
            speech: 0.0,
            heard: Heard::Quiet,
            section: Section::Groove,
            section_since: 0,
            energy: 0.0,
            drops: 0,
            last_drop: 0,
            feat: Features::default(),
            mic: false,
            onset_level: 0.0,
            dc: (0.0, 0.0),
            wave_acc: WaveAcc::default(),
            wave: VecDeque::new(),
        }
    }

    /// An analyzer for music heard through a microphone (a room, a club): see `mic`.
    pub fn microphone() -> Analyzer {
        Analyzer { mic: true, ..Analyzer::new() }
    }

    /// The waveform slices made since the last call, oldest first (`WAVE_SECS` each).
    pub fn take_wave(&mut self) -> Vec<WaveCol> {
        self.wave.drain(..).collect()
    }

    /// A tempo the music probably has (from what is known about the song): of the tempos that fit the beat equally
    /// well (half or double), the one nearest this is taken.
    pub fn set_hint(&mut self, bpm: Option<f32>) {
        self.hint = bpm.filter(|b| (40.0..=250.0).contains(b));
    }

    /// Seconds of audio analysed.
    pub fn seconds(&self) -> f64 {
        self.frame as f64 / FPS as f64
    }

    /// Feed mono audio (-1..1) at `rate` samples a second. Beats and drops found in it are added to `events`.
    pub fn feed(&mut self, samples: &[f32], rate: u32, events: &mut Vec<Event>) {
        if rate != self.rate_in {
            self.rate_in = rate;
            self.rs = Resampler::new(rate);
        }
        let mut tmp = std::mem::take(&mut self.tmp);
        tmp.clear();
        // a microphone's DC offset (cheap ones have one) would count as sound: a gentle high-pass at ~20 Hz
        let pole = 1.0 - std::f32::consts::TAU * 20.0 / rate.max(1) as f32;
        for &x in samples {
            let mut x = if x.is_finite() { x } else { 0.0 };
            if self.mic {
                let y = x - self.dc.0 + pole * self.dc.1;
                self.dc = (x, y);
                x = y;
            }
            self.rs.push(x, &mut tmp);
        }
        for &x in &tmp {
            self.buf.push_back(x);
            if self.buf.len() > N {
                self.buf.pop_front();
            }
            self.fresh += 1;
            if self.fresh >= HOP && self.buf.len() == N {
                self.fresh = 0;
                self.frame_done(events);
            }
        }
        self.tmp = tmp;
    }

    /// The measurements behind the last decisions.
    pub fn features(&self) -> Features {
        self.feat
    }

    /// What it hears now.
    pub fn hearing(&self) -> Hearing {
        let d = db(self.loud_pow);
        Hearing {
            heard: self.heard,
            db: d,
            level: ((d + 60.0) / 60.0).clamp(0.0, 1.0),
            // the tempo analysis's (the beat tracker's own period wobbles round it to keep in step)
            bpm: if self.period > 0.0 { (60.0 * FPS as f64 / self.period_est) as f32 } else { 0.0 },
            clarity: self.clarity,
            energy: self.energy,
            section: self.section,
            section_secs: self.section_secs(),
            speech: self.speech,
            beats: self.beat_no,
            bar_beat: self.last_bar_beat,
            drops: self.drops,
        }
    }

    fn frame_done(&mut self, events: &mut Vec<Event>) {
        self.frame += 1;
        let events_before = events.len();
        let mut wave_bands = [0.0f32; 3];
        // spectrum
        for (i, x) in self.buf.iter().enumerate() {
            self.re[i] = x * self.window[i];
            self.im[i] = 0.0;
        }
        self.fft.run(&mut self.re, &mut self.im);
        let norm = 4.0 / N as f32;
        // through a microphone the onsets are measured as if the sound were at -32 dBFS however loud it is (a loud
        // microphone otherwise puts the noise's onsets on a par with the kick's, and the tempo goes wrong)
        let gain = if self.mic { (MIC_LEVEL / self.onset_level.sqrt().max(1e-6)).clamp(0.01, 300.0) } else { 1.0 };
        let (mut flux, mut bflux, mut low_flux) = (0.0f32, 0.0f32, 0.0f32);
        let (mut bass, mut voice, mut high) = (0.0f32, 0.0f32, 0.0f32);
        // flatness of the voice band: geometric over arithmetic mean of the magnitudes (1 = noise, near 0 = tones)
        let (mut log_sum, mut lin_sum) = (0.0f32, 0.0f32);
        for k in 1..=TOP {
            let m = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * norm;
            if (VOICE.0..=VOICE.1).contains(&k) {
                log_sum += (m + 1e-9).ln();
                lin_sum += m + 1e-9;
            }
            let l = (1.0 + 100.0 * gain * m).ln();
            let rise = (l - self.prev_log[k]).max(0.0);
            self.prev_log[k] = l;
            if k >= BASS.0 {
                flux += rise;
                if k <= BEAT_TOP {
                    low_flux += rise;
                }
            }
            let p = m * m;
            wave_bands[if k <= LOWS_TOP { 0 } else if k <= BEAT_TOP { 1 } else { 2 }] += p;
            if (BASS.0..=BASS.1).contains(&k) {
                bflux += rise;
                bass += p;
            }
            if (VOICE.0..=VOICE.1).contains(&k) {
                voice += p;
            }
            if (HIGH.0..=HIGH.1).contains(&k) {
                high += p;
            }
        }
        let bins = (VOICE.1 - VOICE.0 + 1) as f32;
        let flat = (log_sum / bins).exp() / (lin_sum / bins);
        let newest: Vec<f32> = self.buf.iter().skip(N - HOP).copied().collect();
        let rms = (newest.iter().map(|x| x * x).sum::<f32>() / HOP as f32).sqrt();
        let crossings = newest.windows(2).filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0)).count() as f32 / (HOP - 1) as f32;
        self.odf.push(flux);
        self.beat_odf.push(low_flux + bflux);
        self.bass_flux.push(bflux);
        self.rms.push(rms);
        self.zcr.push(crossings);
        self.flat.push(flat);
        self.bass_p.push(bass);
        self.voice_p.push(voice);
        // smoothed powers: loudness over ~0.4 s, bands over ~0.3 s
        let k = |tau: f32| 1.0 - (-1.0 / (FPS * tau)).exp();
        self.loud_pow += k(0.4) * (rms * rms - self.loud_pow);
        self.onset_level += k(3.0) * (rms * rms - self.onset_level);
        self.bass_pow += k(0.3) * (bass - self.bass_pow);
        self.bass_fast += k(0.05) * (bass - self.bass_fast);
        self.voice_pow += k(0.3) * (voice - self.voice_pow);
        self.high_pow += k(0.3) * (high - self.high_pow);
        if self.frame % SLOW_EVERY == 0 {
            let row = Slow { loud: db(self.loud_pow), bass: db(self.bass_pow), high: db(self.high_pow), music: self.heard == Heard::Music };
            self.slow.push_back(row);
            if self.slow.len() > SLOW_KEEP {
                self.slow.pop_front();
            }
        }
        if self.frame % 32 == 0 && self.odf.len() >= (FPS * 3.0) as usize {
            self.tempo();
        }
        if self.frame % 22 == 0 {
            self.listen();
        }
        if self.frame % 2 == 0 && self.drop_now() {
            events.push(Event::Drop);
        }
        self.track(events);
        let peak = newest.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        self.add_to_wave(peak, rms, wave_bands, &events[events_before..]);
    }

    /// Adds a frame to the waveform slice; every `WAVE_FRAMES` frames the slice is done.
    fn add_to_wave(&mut self, peak: f32, rms: f32, bands: [f32; 3], events: &[Event]) {
        let a = &mut self.wave_acc;
        a.frames += 1;
        a.peak = a.peak.max(peak);
        a.sq += rms * rms;
        for (sum, p) in a.bands.iter_mut().zip(bands) {
            *sum += p;
        }
        for ev in events {
            match ev {
                Event::Beat { bar_beat } => a.beat = Some(*bar_beat),
                Event::Drop => a.drop = true,
            }
        }
        if a.frames < WAVE_FRAMES {
            return;
        }
        let a = std::mem::take(&mut self.wave_acc);
        // the highs are much weaker than the lows in any music: weighted so a mix has some of each colour
        let [l, m, h] = [a.bands[0].sqrt(), 2.0 * a.bands[1].sqrt(), 5.0 * a.bands[2].sqrt()];
        let sum = (l + m + h).max(1e-9);
        self.wave.push_back(WaveCol {
            peak: a.peak.min(1.0),
            rms: (a.sq / a.frames as f32).sqrt().min(1.0),
            low: l / sum,
            mid: m / sum,
            high: h / sum,
            beat: a.beat.filter(|_| self.heard == Heard::Music),
            drop: a.drop,
            heard: self.heard,
        });
        if self.wave.len() > WAVE_KEEP {
            self.wave.pop_front();
        }
    }

    // ------------------------------------------------------------- tempo

    /// The onset curve of the last `n` frames with its slow swell taken out (only the peaks stay), oldest first.
    fn peaks(&self, n: usize) -> Vec<f32> {
        peaks_of(&self.odf, n)
    }

    fn prior(&self, bpm: f32) -> f32 {
        let usual = usual_tempo(bpm);
        match self.hint {
            Some(h) => 0.3 * usual + 0.7 * (-0.5 * ((bpm / h).log2() / 0.25).powi(2)).exp(),
            None => usual,
        }
    }

    fn tempo(&mut self) {
        let o = self.peaks(TEMPO_WIN);
        let m = o.len();
        let avg = mean(o.iter().copied());
        let c: Vec<f32> = o.iter().map(|x| x - avg).collect();
        let r0 = c.iter().map(|x| x * x).sum::<f32>() / m as f32;
        let lmin = (60.0 * FPS / MAX_BPM).floor() as usize;
        let lmax = (60.0 * FPS / MIN_BPM).ceil() as usize;
        let ac = |l: usize| -> f32 {
            if l >= m {
                return 0.0;
            }
            (l..m).map(|t| c[t] * c[t - l]).sum::<f32>() / (m - l) as f32
        };
        if r0 <= 1e-9 {
            self.clarity *= 0.5;
            return;
        }
        let r: Vec<f32> = (0..=2 * lmax + 2).map(ac).collect();
        let raw = |l: usize| (r[l] + 0.5 * r.get(2 * l).copied().unwrap_or(0.0)).max(0.0);
        let score = |l: usize| raw(l) * self.prior(60.0 * FPS / l as f32);
        // drum & bass at 174 or a beat at 87? A fast beat (`FAST_BPM`) has strong eighths too (its hats and the drums
        // between the beats, also without the hats); half of it, played as a slow beat (hip-hop, R&B), hardly has
        // sixteenths. Measured over a few seconds for the beat held, so a fill or a gap doesn't flip the tempo.
        let drums = peaks_of(&self.beat_odf, TEMPO_WIN);
        let fast_of = |p: f64| [p / 2.0, p, p * 2.0].into_iter().find(|l| *l > 0.0 && (FAST_BPM.0..=FAST_BPM.1).contains(&(60.0 * FPS as f64 / l)));
        let eighths_at = |l: f64| {
            let now = repeats(&o, l / 2.0).min(repeats(&drums, l / 2.0));
            match self.eighths {
                (was_l, was) if was_l > 0.0 && (l / was_l - 1.0).abs() < 0.05 => (l, was + 0.15 * (now - was)),
                _ => (l, now),
            }
        };
        let is_lag = |l: usize, x: Option<f64>| x.is_some_and(|x| (l as f64 / x - 1.0).abs() < 0.05);
        let held_fast = fast_of(self.period_est);
        let held_eighths = held_fast.map(eighths_at);
        let held_w = held_eighths.map_or(1.0, |(_, e)| fast_weight(e).max(1.0));
        // the beat's family first, with only a gentle pull towards 120 BPM (so a pull towards dance tempos can't
        // pick an echo or a triplet rhythm instead of the beat) ...
        // the beat found already (or half / double it) has an edge, so noise or a passing rhythm can't flip it; a fast
        // beat held with its eighths still there has more (after a heavy drop two thirds of it can sound stronger)
        let octave = |a: f64, b: f64| b > 0.0 && [0.5, 1.0, 2.0].iter().any(|m| (a / (b * m) - 1.0).abs() < 0.035);
        let held = |l: usize| if octave(l as f64, self.period_est) { HOLD * if is_lag(l, held_fast) { held_w } else { 1.0 } } else { 1.0 };
        let pull = |l: usize| (-0.5 * ((60.0 * FPS / l as f32 / 120.0).log2() / 0.85).powi(2)).exp();
        let gentle = |l: usize| raw(l) * held(l) * pull(l);
        let Some(family) = (lmin..=lmax).max_by(|a, b| gentle(*a).total_cmp(&gentle(*b))) else { return };
        // ... then half, the same or double of it: the one dance music (or the song's known tempo) would have
        let near = |l: f64| -> Option<usize> {
            let c = l.round() as usize;
            let fits = (c.saturating_sub(1)..=c + 1).filter(|x| (lmin..=lmax).contains(x));
            fits.max_by(|a, b| raw(*a).total_cmp(&raw(*b)))
        };
        let f = family as f64;
        let fast = fast_of(f);
        let eighths = match (fast, held_eighths) {
            (Some(l), Some(e)) if (l / e.0 - 1.0).abs() < 0.05 => Some(e),
            (Some(l), _) => Some(eighths_at(l)),
            _ => None,
        };
        let fast_w = eighths.map_or(1.0, |(_, e)| fast_weight(e));
        let kept = |l: usize| {
            let same = self.period_est > 0.0 && (l as f64 / self.period_est - 1.0).abs() < 0.035;
            score(l) * if same { HOLD } else { 1.0 } * if is_lag(l, fast) { fast_w } else { 1.0 }
        };
        let octaves = [f / 2.0, f, f * 2.0].into_iter().filter_map(near);
        let Some(best) = octaves.max_by(|a, b| kept(*a).total_cmp(&kept(*b))) else { return };
        // between frames: a parabola through the best and its neighbours
        let (y0, y1, y2) = (score(best - 1), score(best), score(best + 1));
        let den = y0 - 2.0 * y1 + y2;
        let shift = if den.abs() > 1e-12 { (0.5 * (y0 - y2) / den).clamp(-0.5, 0.5) } else { 0.0 };
        if let Some(e) = held_eighths.or(eighths) {
            self.eighths = e;
        }
        // finer still: beats 2, 3 and 4 periods apart line up only at the exact period (a frame is ~3 BPM at 128)
        // (between frames: a parabola through the nearest three, so the peak isn't pulled onto a frame)
        let at = |l: f64| {
            let i = l.round() as usize;
            let d = (l - i as f64) as f32;
            let (a, b, c) = (ac(i.saturating_sub(1)), ac(i), ac(i + 1));
            b + 0.5 * d * (c - a) + 0.5 * d * d * (c - 2.0 * b + a)
        };
        let comb = |l: f64| (1..=4).map(|k| at(l * k as f64)).sum::<f32>();
        let rough = best as f64 + shift as f64;
        let finer = (-20..=20).map(|i| rough + i as f64 * 0.025);
        let lag = finer.max_by(|a, b| comb(*a).total_cmp(&comb(*b))).unwrap_or(rough);
        // (the beat may be read at double the tempo its strongest pulse has: the pulse says how clear it is; a fast
        // beat's strongest pulse is often every other beat)
        let half_pulse = if is_lag(best, fast) { near(2.0 * best as f64).map_or(0.0, |l| r[l]) } else { 0.0 };
        let clarity = (r[best].max(r[family]).max(half_pulse) / r0).clamp(0.0, 1.0);
        self.clarity = 0.6 * self.clarity + 0.4 * clarity;
        // (how clear the beat found was fades: a new song with a weaker beat still gets its tempo, within ~30 s)
        self.beat_clarity *= 0.99;
        // the same beat as before (or half / double it) with a beat there at all
        let agree = if clarity >= 0.05 && octave(lag, self.period_est) { 1.0 } else { 0.0 };
        self.feat.steady += 0.045 * (agree - self.feat.steady);
        if self.clarity > 0.12 {
            self.clear_since = self.frame;
        }
        if clarity < 0.08 {
            return;
        }
        let same = |a: f64, b: f64| b > 0.0 && (a / b - 1.0).abs() < 0.035;
        if same(lag, self.period_est) {
            // the same beat: follow small drifts
            self.period_est = 0.85 * self.period_est + 0.15 * lag;
            self.candidate = None;
            self.beat_clarity += 0.1 * (clarity - self.beat_clarity);
        } else {
            let wins = match self.candidate {
                Some((p, w)) if same(lag, p) => w + 1,
                _ => 1,
            };
            self.candidate = Some((lag, wins));
            // a first beat after two agreeing looks, a new one after three (about a second) and at least half as clear
            // as the beat it replaces (in a breakdown with people talking, their rhythm isn't the music's new tempo)
            let needed = if self.period_est == 0.0 { 2 } else { 3 };
            if wins >= needed && clarity > 0.12f32.max(0.5 * self.beat_clarity) {
                self.beat_clarity = clarity;
                self.period_est = lag;
                self.period = lag;
                self.candidate = None;
                self.resync(true);
                return;
            }
        }
        if self.period > 0.0 {
            // the tracker's own period stays near the estimate
            let p = self.period_est;
            self.period = self.period.clamp(p * (1.0 - DRIFT), p * (1.0 + DRIFT));
            self.resync(false);
        }
    }

    /// Where the comb of beats at the current period fits the onsets of the last 4 s best: the frame the next beat is
    /// due, and how well it fits there and at the tracker's own phase. `force` moves the tracker there straight away;
    /// otherwise only when it has been off by a quarter of a beat or more three times running.
    fn resync(&mut self, force: bool) {
        let p = self.period;
        if p < 2.0 {
            return;
        }
        let len = self.odf.len().min((FPS * 4.0) as usize) as f64;
        let fit = |phase: f64| -> f32 {
            let mut s = 0.0;
            let mut back = phase;
            while back < len {
                s += self.beat_odf.at_back(back);
                back += p;
            }
            s
        };
        let steps = p.ceil() as usize;
        let Some(best) = (0..steps).map(|i| i as f64).max_by(|a, b| fit(*a).total_cmp(&fit(*b))) else { return };
        let now = self.frame as f64;
        // the last beat was `best` frames ago
        let mut next = now - best + p;
        while next < now {
            next += p;
        }
        if force || self.beat_no == 0 {
            self.next_beat = next;
            self.off_count = 0;
            return;
        }
        let ours = (self.next_beat - now).rem_euclid(p);
        let off = (next - now - ours + p / 2.0).rem_euclid(p) - p / 2.0;
        let mine = fit((p - ours).rem_euclid(p));
        if off.abs() > p * 0.25 && fit(best) > mine * 1.25 {
            self.off_count += 1;
            if self.off_count >= 3 {
                self.next_beat += off;
                self.off_count = 0;
            }
        } else {
            self.off_count = 0;
        }
    }

    // ------------------------------------------------------------- beats

    fn track(&mut self, events: &mut Vec<Event>) {
        let now = self.frame as f64;
        let p = self.period;
        // check predictions whose audio is in: the strongest onset round each, and pull towards it
        while let Some(&(k, at)) = self.checks.front() {
            let w = (p * 0.2).max(2.0);
            if now < at + w {
                break;
            }
            self.checks.pop_front();
            let (mut best, mut best_v) = (0.0f64, -1.0f32);
            let mut x = -w;
            while x <= w {
                let v = self.beat_odf.at_back(now - (at + x));
                if v > best_v {
                    best_v = v;
                    best = x;
                }
                x += 1.0;
            }
            let recent: Vec<f32> = self.beat_odf.last((FPS * 3.0) as usize).collect();
            let (mu, sd) = {
                let m = mean(recent.iter().copied());
                (m, (mean(recent.iter().map(|v| (v - m) * (v - m)))).sqrt())
            };
            if best_v > mu + 0.5 * sd && p > 0.0 {
                self.next_beat += 0.25 * best;
                let p = self.period_est;
                self.period = (self.period + 0.04 * best).clamp(p * (1.0 - DRIFT), p * (1.0 + DRIFT));
            }
            // how much kick drum this beat had: the first beat of the bar has the most
            let kick: f32 = (-2..=2).map(|d| self.bass_flux.at_back(now - at - d as f64)).sum();
            let slot = (k % 4) as usize;
            for (i, a) in self.bar_acc.iter_mut().enumerate() {
                *a *= if i == slot { 0.9 } else { 1.0 };
            }
            self.bar_acc[slot] += kick;
            let lead = (0..4).max_by(|a, b| self.bar_acc[*a].total_cmp(&self.bar_acc[*b])).unwrap_or(0) as u64;
            if self.bar_acc[lead as usize] > self.bar_acc[self.downbeat as usize] * 1.15 {
                self.downbeat = lead;
            }
        }
        if p <= 0.0 {
            return;
        }
        // a beat counts as found while it was clear in the last 8 s and there is sound
        let lost = self.frame.saturating_sub(self.clear_since) as f32 > FPS * 8.0;
        if self.heard == Heard::Quiet || lost {
            // keep the beat going in time without announcing it
            while self.next_beat < now {
                self.next_beat += p;
            }
            return;
        }
        if self.next_beat < now - p {
            self.next_beat += ((now - self.next_beat) / p).ceil() * p;
        }
        if now >= self.next_beat - LOOKAHEAD {
            let bar_beat = ((self.beat_no + 4 - self.downbeat % 4) % 4) as u8;
            events.push(Event::Beat { bar_beat });
            self.last_bar_beat = bar_beat;
            self.checks.push_back((self.beat_no, self.next_beat));
            self.beat_no += 1;
            self.next_beat += p;
        }
    }

    // ------------------------------------------------------------- music, talk or quiet; energy; sections

    fn listen(&mut self) {
        let loud = db(self.loud_pow);
        // the loudest moment of the last 0.6 s: quiet as soon as the music stops, not when the average has faded
        let top = self.rms.last((FPS * 0.6) as usize).fold(0.0f32, f32::max);
        let peak = db(top * top);
        // the usual loudness of the music here: it counts as quiet when far below it too
        let music_loud: Vec<f32> = self.slow.iter().filter(|s| s.music).map(|s| s.loud).collect();
        let usual = if music_loud.len() > 40 { quantile(&music_loud, 0.5) } else { 0.0 };
        let floor = if self.mic { MIC_QUIET_DB } else { QUIET_DB };
        let quiet = peak < floor || (music_loud.len() > 40 && peak < usual - 22.0);
        self.sound_frames = if quiet { 0 } else { self.sound_frames + 22 };
        // music or talking, once there is a little sound to tell from; the beat only counts after 4 s (it needs them)
        if self.sound_frames as f32 >= FPS * 1.2 {
            let w = (FPS * 3.0).min(self.sound_frames as f32) as usize;
            let beat_known = self.sound_frames as f32 >= FPS * 4.0;
            let swing = |r: &Ring| {
                let v: Vec<f32> = r.last(w).collect();
                let m = mean(v.iter().copied());
                mean(v.iter().map(|x| (x - m) * (x - m))).sqrt()
            };
            let bass_vs_voice = db(mean(self.bass_p.last(w))) - db(mean(self.voice_p.last(w)));
            let (zcr_swing, flat_swing) = (swing(&self.zcr), swing(&self.flat));
            let beat = if beat_known { (3.0 * (self.clarity - 0.3) / 0.15).clamp(-6.0, 6.0) } else { 0.0 };
            let bass = (2.0 * (bass_vs_voice + 3.0) / 4.0).clamp(-5.0, 5.0);
            let (zcr, flat) = (1.5 * (0.08 - zcr_swing) / 0.03, (0.17 - flat_swing) / 0.04);
            let score = if self.mic {
                // people talking near the microphone make the sound look like talking, but the music's beat goes on
                // (talking never keeps one beat for long): a steady beat wins over their voices
                let steady = if beat_known { ((self.feat.steady - STEADY) / 0.04).clamp(0.0, 5.0) } else { 0.0 };
                beat + bass + zcr.clamp(-4.0, 4.0) + flat.clamp(-4.0, 4.0) + steady
            } else {
                beat + bass + zcr + flat
            };
            let talk = 1.0 - sigmoid(score / 2.0);
            // back to music quickly (a song starting), to talking a little more carefully; through a microphone both
            // carefully (a room full of people talking has moments that sound like music)
            self.speech += (talk - self.speech) * if talk < self.speech && !self.mic { 0.25 } else { 0.12 };
            self.feat.bass_vs_voice = bass_vs_voice;
            self.feat.zcr_swing = zcr_swing;
            self.feat.flat_swing = flat_swing;
            self.feat.score = score;
        } else if quiet {
            // after a pause it could be either
            self.speech = 0.5;
        }
        // (through a microphone, sound that could be either is music: a room full of people talking is clearly talking)
        let stay = if self.mic { 0.5 } else { 0.35 };
        self.heard = match self.heard {
            _ if quiet => Heard::Quiet,
            Heard::Talk if self.speech > stay => Heard::Talk,
            _ if self.speech > 0.65 => Heard::Talk,
            _ => Heard::Music,
        };
        self.energy_now(loud);
        self.sections();
    }

    fn energy_now(&mut self, loud: f32) {
        if self.heard != Heard::Music {
            self.energy += (0.0 - self.energy) * 0.15;
            return;
        }
        let rows: Vec<&Slow> = self.slow.iter().filter(|s| s.music).collect();
        let louds: Vec<f32> = rows.iter().map(|s| s.loud).collect();
        // loudness compared with the rest of the music (the first seconds: middling)
        let rel = if louds.len() > 60 {
            let (lo, hi) = (quantile(&louds, 0.15), quantile(&louds, 0.95));
            ((loud - lo) / (hi - lo).max(6.0)).clamp(0.0, 1.0)
        } else {
            0.5
        };
        // how busy: onsets a second over the last 4 s
        let o = self.peaks((FPS * 4.0) as usize);
        let m = mean(o.iter().copied());
        let sd = mean(o.iter().map(|v| (v - m) * (v - m))).sqrt();
        let onsets = (1..o.len().saturating_sub(1)).filter(|&i| o[i] > m + 0.5 * sd && o[i] >= o[i - 1] && o[i] > o[i + 1]).count();
        let busy = (onsets as f32 / 4.0 / 7.0).clamp(0.0, 1.0);
        self.feat.busy = busy;
        let basses: Vec<f32> = rows.iter().map(|s| s.bass).collect();
        let bass_ref = if basses.len() > 60 { quantile(&basses, 0.8) } else { db(self.bass_pow) };
        let bass = ((db(self.bass_pow) - (bass_ref - 15.0)) / 15.0).clamp(0.0, 1.0);
        let mut raw = 0.5 * rel + 0.25 * busy + 0.25 * bass;
        // just after a drop the music is big (the onsets of the last 4 s still remember the breakdown)
        if self.drops > 0 && (self.frame.saturating_sub(self.last_drop) as f32) < FPS * 4.0 {
            raw = raw.max(0.85);
        }
        if self.section == Section::Breakdown {
            raw *= 0.6;
        }
        let k = if raw > self.energy { 0.25 } else { 0.12 };
        self.energy += (raw - self.energy) * k;
    }

    /// The drop: the bass jumps far above where it was over the last 8 s of music (after a breakdown, a build-up or an
    /// intro without bass). Checked every other frame on the bass of the last ~0.05 s, so it is heard on the first kick,
    /// with the smoother bass already well up too (a lone kick in a sparse groove isn't one). Not at the start of a song
    /// (the 8 s before weren't music), not twice in 20 s. The music is as big as it gets at once.
    fn drop_now(&mut self) -> bool {
        let back = |secs: f32| (secs * FPS / SLOW_EVERY as f32) as usize;
        let n = self.slow.len();
        if self.heard != Heard::Music || n <= back(9.0) || self.frame.saturating_sub(self.last_drop) as f32 <= FPS * 20.0 {
            return false;
        }
        let (fast, bass) = (db(self.bass_fast), db(self.bass_pow));
        let before = || self.slow.iter().skip(n - back(8.0)).take(back(8.0) - back(1.5));
        let level = mean(before().map(|r| r.bass));
        if fast - level < 10.0 || bass - level < 6.0 {
            return false;
        }
        let was_music = before().filter(|r| r.music).count() as f32 >= (back(8.0) - back(1.5)) as f32 * 0.9;
        let louds: Vec<f32> = self.slow.iter().filter(|r| r.music).map(|r| r.loud).collect();
        // loud now: the last ~0.1 s (the smoothed loudness is still catching up)
        let top = self.rms.last((FPS * 0.1) as usize).fold(0.0f32, f32::max);
        let loud_now = db(self.loud_pow).max(db(top * top) - 3.0);
        let big = louds.len() < 40 || loud_now > quantile(&louds, 0.5) - 6.0;
        if !(was_music && big) {
            return false;
        }
        self.drops += 1;
        self.last_drop = self.frame;
        self.section = Section::Groove;
        self.section_since = self.frame;
        self.energy = self.energy.max(0.85);
        true
    }

    /// Seconds since the section began. The bass is heard well under its usual level ~0.6 s after it goes (smoothed),
    /// so a breakdown began that much before.
    fn section_secs(&self) -> f32 {
        let secs = self.frame.saturating_sub(self.section_since) as f32 / FPS;
        if self.section == Section::Groove {
            secs
        } else {
            secs + 0.6
        }
    }

    fn sections(&mut self) {
        let bass = db(self.bass_pow);
        if self.heard != Heard::Music {
            self.section = Section::Groove;
            self.section_since = self.frame;
            return;
        }
        let rows_per_sec = FPS / SLOW_EVERY as f32;
        let back = |secs: f32| (secs * rows_per_sec) as usize;
        // a breakdown: the bass well below its usual level for a while; a build-up: then getting brighter and busier
        let rows: Vec<Slow> = self.slow.iter().rev().take(back(26.0)).filter(|s| s.music).copied().collect();
        if rows.len() < back(7.0) {
            return;
        }
        let basses: Vec<f32> = rows.iter().map(|s| s.bass).collect();
        let usual = quantile(&basses, 0.6);
        let secs = (self.frame - self.section_since) as f32 / FPS;
        match self.section {
            Section::Groove => {
                if bass < usual - 9.0 {
                    if secs >= 1.5 {
                        // (it began when the bass went: `section_since` stays)
                        self.section = Section::Breakdown;
                    }
                } else {
                    // `section_since` marks the last moment the bass was there
                    self.section_since = self.frame;
                }
            }
            Section::Breakdown | Section::BuildUp => {
                let highs: Vec<f32> = self.slow.iter().rev().take(back(6.0)).map(|s| s.high).collect();
                if self.section == Section::Breakdown && highs.len() == back(6.0) {
                    let k = back(2.0);
                    if mean(highs[..k].iter().copied()) > mean(highs[k..].iter().copied()) + 3.0 {
                        self.section = Section::BuildUp;
                    }
                }
                if bass > usual - 4.0 {
                    self.section = Section::Groove;
                    self.section_since = self.frame;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// A tiny noise generator (the same every run).
    struct Noise(u64);
    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
        }
    }

    /// Dance music at `bpm`: a kick on every beat, a bass note, a snare on 2 and 4, open hats on the off-beats.
    /// `kick` false leaves out the kick and the bass (a breakdown).
    fn dance(bpm: f32, secs: f32, rate: f32, kick: bool, seed: u64) -> Vec<f32> {
        let mut nz = Noise(seed);
        let beat = 60.0 / bpm;
        (0..(secs * rate) as usize)
            .map(|i| {
                let t = i as f32 / rate;
                let b = t / beat;
                let since = (b - b.floor()) * beat;
                let n = nz.next();
                let mut x = 0.0;
                if kick {
                    // a kick: a falling sine, and a bass note under the beat
                    let f = 50.0 + 90.0 * (-since * 30.0).exp();
                    x += 0.7 * (TAU * f * since).sin() * (-since * 9.0).exp();
                    x += 0.2 * (TAU * 55.0 * t).sin() * (1.0 - (-since * 20.0).exp());
                }
                // snare on 2 and 4
                if b.floor() as i64 % 2 == 1 {
                    x += 0.25 * n * (-since * 25.0).exp();
                }
                // an open hat on the off-beat
                let off = ((b + 0.5) - (b + 0.5).floor()) * beat;
                x += 0.12 * n * (-off * 18.0).exp() * if off < 0.2 { 1.0 } else { 0.0 };
                // a soft chord all along
                x += 0.05 * ((TAU * 220.0 * t).sin() + (TAU * 277.0 * t).sin() + (TAU * 330.0 * t).sin());
                x
            })
            .collect()
    }

    /// Something like speech: voiced syllables (a gliding voice with its harmonics) and noisy consonants taking turns
    /// irregularly, about four syllables a second, with pauses between words. No beat, no deep bass.
    fn talk(secs: f32, rate: f32, seed: u64) -> Vec<f32> {
        let mut nz = Noise(seed);
        let n = (secs * rate) as usize;
        let mut out = vec![0.0f32; n];
        let mut i = 0usize;
        let mut phase = 0.0f32;
        let mut hp = 0.0f32;
        while i < n {
            // a consonant, then a vowel, sometimes a pause
            let cons = (rate * (0.04 + 0.05 * (nz.next() * 0.5 + 0.5))) as usize;
            for k in 0..cons.min(n.saturating_sub(i)) {
                let w = nz.next();
                hp = 0.6 * hp + 0.4 * w;
                out[i + k] = 0.15 * (w - hp);
            }
            i += cons;
            let vowel = (rate * (0.1 + 0.12 * (nz.next() * 0.5 + 0.5))) as usize;
            let f0 = 130.0 + 40.0 * nz.next();
            for k in 0..vowel.min(n.saturating_sub(i)) {
                let u = k as f32 / vowel as f32;
                let f = f0 * (1.0 + 0.15 * (u - 0.5));
                phase += TAU * f / rate;
                let env = (u * std::f32::consts::PI).sin();
                // harmonics shaped like a vowel: strongest from 300 Hz to 3 kHz
                let mut v = 0.0;
                for h in 2..24 {
                    let fh = f * h as f32;
                    let g = if (300.0..3000.0).contains(&fh) { 1.0 } else { 0.15 };
                    v += g * (phase * h as f32).sin() / h as f32;
                }
                out[i + k] = 0.3 * env * v;
            }
            i += vowel;
            if nz.next() > 0.4 {
                i += (rate * (0.12 + 0.25 * (nz.next() * 0.5 + 0.5))) as usize;
            }
        }
        out
    }

    /// Feed audio in 10 ms chunks; the events with the time (seconds) they came at.
    fn run(a: &mut Analyzer, audio: &[f32], rate: u32, start: f32) -> Vec<(f32, Event)> {
        let mut all = Vec::new();
        let mut ev = Vec::new();
        let chunk = (rate / 100) as usize;
        for (i, c) in audio.chunks(chunk).enumerate() {
            ev.clear();
            a.feed(c, rate, &mut ev);
            let t = start + ((i + 1) * chunk) as f32 / rate as f32;
            all.extend(ev.iter().map(|e| (t, *e)));
        }
        all
    }

    fn beats(ev: &[(f32, Event)], after: f32) -> Vec<f32> {
        ev.iter().filter(|(t, e)| *t > after && matches!(e, Event::Beat { .. })).map(|(t, _)| *t).collect()
    }

    #[test]
    fn finds_the_beat_of_dance_music_and_lands_on_the_kick() {
        let mut a = Analyzer::new();
        let ev = run(&mut a, &dance(124.0, 24.0, 44_100.0, true, 1), 44_100, 0.0);
        let h = a.hearing();
        assert_eq!(h.heard, Heard::Music);
        assert!((h.bpm - 124.0).abs() < 1.0, "bpm {}", h.bpm);
        assert!(h.clarity > 0.4, "clarity {}", h.clarity);
        let b = beats(&ev, 10.0);
        let gaps: Vec<f32> = b.windows(2).map(|w| w[1] - w[0]).collect();
        let m = gaps.iter().sum::<f32>() / gaps.len() as f32;
        let sd = (gaps.iter().map(|g| (g - m) * (g - m)).sum::<f32>() / gaps.len() as f32).sqrt();
        assert!((m - 60.0 / 124.0).abs() < 0.01 && sd < 0.015, "gap {m} spread {sd}");
        // announced a little before each kick (not on the off-beat hats)
        let beat = 60.0 / 124.0;
        for t in &b {
            let to_kick = (t / beat).ceil() * beat - t;
            let off = if to_kick > beat / 2.0 { to_kick - beat } else { to_kick };
            assert!((-0.03..0.12).contains(&off), "beat at {t} is {off} s before a kick");
        }
    }

    /// Kicks only, every `every` seconds, under a soft chord (a house intro whose kick lands on every other beat).
    fn kicks(every: f32, secs: f32, rate: f32) -> Vec<f32> {
        (0..(secs * rate) as usize)
            .map(|i| {
                let t = i as f32 / rate;
                let since = t % every;
                let f = 50.0 + 90.0 * (-since * 30.0).exp();
                let chord = 0.05 * ((TAU * 220.0 * t).sin() + (TAU * 330.0 * t).sin());
                0.7 * (TAU * f * since).sin() * (-since * 9.0).exp() + chord
            })
            .collect()
    }

    /// `parts` mixed, each scaled to the loudness given (RMS), then the lot to `level` RMS with `dc` added.
    fn mix(parts: &[(&[f32], f32)], level: f32, dc: f32) -> Vec<f32> {
        let n = parts.iter().map(|p| p.0.len()).min().unwrap_or(0);
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt().max(1e-9);
        let mut out = vec![0.0f32; n];
        for (x, want) in parts {
            let g = want / rms(&x[..n]);
            for (o, v) in out.iter_mut().zip(x.iter()) {
                *o += g * v;
            }
        }
        let g = level / rms(&out);
        out.iter().map(|v| v * g + dc).collect()
    }

    /// A room's noise: air-con and the crowd's roar (noise, mostly low and mid).
    fn room_noise(secs: f32, rate: f32, seed: u64) -> Vec<f32> {
        let mut nz = Noise(seed);
        let mut lp = 0.0f32;
        (0..(secs * rate) as usize)
            .map(|_| {
                lp = 0.92 * lp + 0.08 * nz.next();
                lp
            })
            .collect()
    }

    #[test]
    fn dance_tempos_are_the_usual_ones() {
        assert_eq!(usual_tempo(124.0), 1.0);
        // half a house tempo is unusual, double it isn't
        assert!(usual_tempo(63.0) < 0.15 && usual_tempo(174.0) > 0.85);
        // faster rather than slower
        assert!(usual_tempo(160.0) > usual_tempo(100.0));
        assert!(usual_tempo(92.0) > 0.6);
    }

    #[test]
    fn a_kick_on_every_other_beat_is_read_at_the_dance_tempo() {
        let mut a = Analyzer::new();
        run(&mut a, &kicks(60.0 / 63.0, 20.0, 44_100.0), 44_100, 0.0);
        assert!((a.hearing().bpm - 126.0).abs() < 1.5, "bpm {}", a.hearing().bpm);
    }

    /// Hip-hop at `bpm`: a kick on 1 and 3 (and one before 3 now and then), a snare on 2 and 4, quiet closed hats on
    /// every eighth.
    fn hip_hop(bpm: f32, secs: f32, rate: f32, seed: u64) -> Vec<f32> {
        let mut nz = Noise(seed);
        let beat = 60.0 / bpm;
        (0..(secs * rate) as usize)
            .map(|i| {
                let t = i as f32 / rate;
                let b = t / beat;
                let n = nz.next();
                let in_bar = b % 4.0;
                // the last hit at or before now: the kicks at 0 and 2 (and 1.5 every other bar), the snares at 1 and 3
                let bar2 = (b / 4.0).floor() as i64 % 2 == 1;
                let since = |hits: &[f32]| hits.iter().filter(|k| **k <= in_bar).map(|k| in_bar - k).fold(f32::MAX, f32::min) * beat;
                let kick = if bar2 { since(&[0.0, 1.5, 2.0]) } else { since(&[0.0, 2.0]) };
                let snare = since(&[1.0, 3.0]);
                let hat = (b * 2.0).fract() * beat / 2.0;
                let mut x = 0.0;
                if kick < 1.0 {
                    let f = 45.0 + 80.0 * (-kick * 25.0).exp();
                    x += 0.8 * (TAU * f * kick).sin() * (-kick * 5.0).exp();
                }
                if snare < 1.0 {
                    x += 0.3 * n * (-snare * 22.0).exp();
                }
                x += 0.04 * n * (-hat * 60.0).exp();
                x + 0.04 * ((TAU * 196.0 * t).sin() + (TAU * 247.0 * t).sin())
            })
            .collect()
    }

    #[test]
    fn hip_hop_stays_at_its_own_tempo() {
        let mut a = Analyzer::new();
        run(&mut a, &hip_hop(92.0, 20.0, 44_100.0, 5), 44_100, 0.0);
        assert!((a.hearing().bpm - 92.0).abs() < 1.0, "bpm {}", a.hearing().bpm);
        // with hi-hats on every sixteenth (bright: noise with its lows taken out; the drums below them still say 92;
        // much louder hats can still double it: then the Auto DJ's music type keeps it at hip-hop tempos)
        let hats: Vec<f32> = {
            let mut nz = Noise(12);
            let sixteenth = 60.0 / 92.0 / 4.0;
            let (mut p1, mut p2) = (0.0f32, 0.0f32);
            (0..20 * 44_100)
                .map(|i| {
                    let w = nz.next();
                    let bright = w - 2.0 * p1 + p2;
                    (p2, p1) = (p1, w);
                    0.03 * bright * (-((i as f32 / 44_100.0) % sixteenth) * 70.0).exp()
                })
                .collect()
        };
        let audio: Vec<f32> = hip_hop(92.0, 20.0, 44_100.0, 5).iter().zip(&hats).map(|(x, h)| x + h).collect();
        let mut a = Analyzer::new();
        run(&mut a, &audio, 44_100, 0.0);
        assert!((a.hearing().bpm - 92.0).abs() < 1.0, "bpm with sixteenth hats {}", a.hearing().bpm);
    }

    /// Drum & bass at `bpm`: the two-step beat (a kick on 1 and the "and" of 3, a snare on 2 and 4), closed hats on
    /// every eighth, a sub bass under the kicks and a held chord.
    fn drum_and_bass(bpm: f32, secs: f32, rate: f32, seed: u64) -> Vec<f32> {
        let mut nz = Noise(seed);
        let beat = 60.0 / bpm;
        (0..(secs * rate) as usize)
            .map(|i| {
                let t = i as f32 / rate;
                let b = t / beat;
                let n = nz.next();
                let in_bar = b % 4.0;
                let since = |hits: &[f32]| hits.iter().filter(|k| **k <= in_bar).map(|k| in_bar - k).fold(f32::MAX, f32::min) * beat;
                let (kick, snare, hat) = (since(&[0.0, 2.5]), since(&[1.0, 3.0]), (b * 2.0).fract() * beat / 2.0);
                let mut x = 0.0;
                if kick < 1.0 {
                    let f = 50.0 + 100.0 * (-kick * 35.0).exp();
                    x += 0.7 * (TAU * f * kick).sin() * (-kick * 8.0).exp();
                    x += 0.25 * (TAU * 45.0 * t).sin() * (-kick * 2.5).exp();
                }
                if snare < 1.0 {
                    x += 0.35 * n * (-snare * 20.0).exp() + 0.2 * (TAU * 190.0 * snare).sin() * (-snare * 25.0).exp();
                }
                x += 0.08 * n * (-hat * 60.0).exp();
                x + 0.04 * ((TAU * 220.0 * t).sin() + (TAU * 261.6 * t).sin() + (TAU * 329.6 * t).sin())
            })
            .collect()
    }

    #[test]
    fn drum_and_bass_is_heard_at_its_own_tempo_not_at_half() {
        let mut a = Analyzer::new();
        run(&mut a, &drum_and_bass(174.0, 24.0, 44_100.0, 13), 44_100, 0.0);
        let h = a.hearing();
        assert!((h.bpm - 174.0).abs() < 2.0, "bpm {}", h.bpm);
        assert_eq!(h.heard, Heard::Music);
        // and through a microphone
        let mut a = Analyzer::microphone();
        run(&mut a, &mix(&[(&drum_and_bass(174.0, 24.0, 44_100.0, 14), 1.0)], 0.03, 0.0), 44_100, 0.0);
        assert!((a.hearing().bpm - 174.0).abs() < 2.0, "bpm through a microphone {}", a.hearing().bpm);
    }

    #[test]
    fn through_a_microphone_music_with_people_talking_over_it_is_still_music() {
        let secs = 30.0;
        let (music, voices, noise) = (dance(124.0, secs, 44_100.0, true, 6), talk(secs, 44_100.0, 7), room_noise(secs, 44_100.0, 8));
        // the people talking as loud as the music, the room's noise a quarter of it, a quiet microphone with a DC offset
        let audio = mix(&[(&music, 1.0), (&voices, 1.0), (&noise, 0.25)], 0.025, 0.02);
        let mut a = Analyzer::microphone();
        let mut heard = Vec::new();
        for (i, c) in audio.chunks(441 * 50).enumerate() {
            run(&mut a, c, 44_100, 0.0);
            if i >= 30 {
                heard.push(a.hearing());
            }
        }
        let music_share = heard.iter().filter(|h| h.heard == Heard::Music).count() as f32 / heard.len() as f32;
        assert!(music_share > 0.9, "music {music_share}");
        let h = a.hearing();
        assert!((h.bpm - 124.0).abs() < 1.5, "bpm {}", h.bpm);
    }

    #[test]
    fn through_a_microphone_people_talking_without_music_is_talking() {
        let secs = 30.0;
        let (one, two, noise) = (talk(secs, 44_100.0, 9), talk(secs, 44_100.0, 10), room_noise(secs, 44_100.0, 11));
        let audio = mix(&[(&one, 1.0), (&two, 0.7), (&noise, 0.25)], 0.025, 0.02);
        let mut a = Analyzer::microphone();
        let mut talking = 0;
        for (i, c) in audio.chunks(441 * 50).enumerate() {
            run(&mut a, c, 44_100, 0.0);
            if i >= 20 && a.hearing().heard == Heard::Talk {
                talking += 1;
            }
        }
        assert!(talking >= 36, "talking {talking} of 40 half-seconds");
    }

    #[test]
    fn other_sample_rates_give_the_same_tempo() {
        let mut a = Analyzer::new();
        run(&mut a, &dance(128.0, 16.0, 48_000.0, true, 2), 48_000, 0.0);
        assert!((a.hearing().bpm - 128.0).abs() < 1.0, "bpm {}", a.hearing().bpm);
    }

    #[test]
    fn silence_is_quiet_and_has_no_beats() {
        let mut a = Analyzer::new();
        let ev = run(&mut a, &vec![0.0; 44_100 * 5], 44_100, 0.0);
        assert!(ev.is_empty());
        assert_eq!(a.hearing().heard, Heard::Quiet);
    }

    #[test]
    fn it_hears_the_music_stop_within_a_second_and_the_beats_stop() {
        let mut a = Analyzer::new();
        run(&mut a, &dance(120.0, 12.0, 44_100.0, true, 3), 44_100, 0.0);
        assert_eq!(a.hearing().heard, Heard::Music);
        let mut stopped = None;
        let mut ev = Vec::new();
        for k in 0..300 {
            ev.clear();
            a.feed(&[0.0; 441], 44_100, &mut ev);
            if stopped.is_none() && a.hearing().heard == Heard::Quiet {
                stopped = Some(k as f32 * 0.01);
            }
            if k > 150 {
                assert!(ev.is_empty(), "no beats in the quiet");
            }
        }
        let s = stopped.expect("quiet");
        assert!(s < 1.0, "took {s} s");
    }

    #[test]
    fn talking_is_not_music() {
        let mut a = Analyzer::new();
        run(&mut a, &talk(14.0, 44_100.0, 4), 44_100, 0.0);
        let h = a.hearing();
        assert_eq!(h.heard, Heard::Talk, "speech {} features {:?}", h.speech, a.features());
        // and music after it is music again within a couple of seconds
        run(&mut a, &dance(124.0, 4.0, 44_100.0, true, 5), 44_100, 14.0);
        assert_eq!(a.hearing().heard, Heard::Music, "speech {} features {:?}", a.hearing().speech, a.features());
    }

    #[test]
    fn the_drop_is_when_the_bass_comes_back() {
        let mut a = Analyzer::new();
        let mut audio = dance(128.0, 12.0, 44_100.0, true, 6);
        audio.extend(dance(128.0, 10.0, 44_100.0, false, 7));
        let at = audio.len() as f32 / 44_100.0;
        audio.extend(dance(128.0, 6.0, 44_100.0, true, 8));
        let ev = run(&mut a, &audio, 44_100, 0.0);
        let drops: Vec<f32> = ev.iter().filter(|(_, e)| *e == Event::Drop).map(|(t, _)| *t).collect();
        assert_eq!(drops.len(), 1, "drops at {drops:?}");
        // on the first kick, and the music is big at once
        assert!((0.0..0.25).contains(&(drops[0] - at)), "drop at {} for {at}", drops[0]);
        assert_eq!(a.hearing().drops, 1);
        assert!(a.hearing().energy > 0.8, "energy {}", a.hearing().energy);
    }

    /// Drum and bass after a breakdown is heard just as fast; a slow half-time groove (kicks far apart) has no drops.
    #[test]
    fn the_drop_comes_on_the_first_kick_and_slow_kicks_are_not_drops() {
        let mut a = Analyzer::new();
        let mut audio = dance(174.0, 30.0, 44_100.0, true, 9);
        audio.extend(dance(174.0, 16.0, 44_100.0, false, 10));
        let at = audio.len() as f32 / 44_100.0;
        audio.extend(dance(174.0, 3.0, 44_100.0, true, 11));
        let ev = run(&mut a, &audio, 44_100, 0.0);
        let drops: Vec<f32> = ev.iter().filter(|(_, e)| *e == Event::Drop).map(|(t, _)| *t).collect();
        assert!(drops.len() == 1 && (0.0..0.25).contains(&(drops[0] - at)), "drops at {drops:?} for {at}");
        // before the drop it knew when the breakdown began (to count its bars)
        let mut a = Analyzer::new();
        run(&mut a, &audio[..(at as f64 * 44_100.0) as usize - 4410], 44_100, 0.0);
        let h = a.hearing();
        assert_ne!(h.section, Section::Groove);
        let began = at - 0.1 - h.section_secs;
        assert!((began - 30.0).abs() < 0.3, "the breakdown began at {began}, not 30 s");
        let mut a = Analyzer::new();
        let ev = run(&mut a, &dance(70.0, 60.0, 44_100.0, true, 12), 44_100, 0.0);
        assert!(!ev.iter().any(|(_, e)| *e == Event::Drop));
    }

    #[test]
    fn makes_a_waveform_with_the_beats_and_the_colours_of_the_sound() {
        let mut a = Analyzer::new();
        let secs = 20.0;
        run(&mut a, &dance(120.0, secs, 44_100.0, true, 3), 44_100, 0.0);
        let w = a.take_wave();
        assert!(a.take_wave().is_empty(), "taken once");
        let want = secs as f64 / WAVE_SECS;
        assert!((w.len() as f64 - want).abs() < 3.0, "{} slices for {want}", w.len());
        // the last 10 s: about 2 beats a second, a bar's first beat every 4, loud with the kick in the lows
        let late = &w[w.len() / 2..];
        let beats: Vec<u8> = late.iter().filter_map(|c| c.beat).collect();
        assert!((beats.len() as f64 - 20.0).abs() <= 2.0, "{} beats", beats.len());
        let firsts = beats.iter().filter(|&&b| b == 0).count();
        assert!((4..=6).contains(&firsts), "{firsts} bars");
        assert!(late.iter().all(|c| c.heard == Heard::Music));
        let avg = |f: fn(&WaveCol) -> f32| late.iter().map(f).sum::<f32>() / late.len() as f32;
        assert!(avg(|c| c.peak) > 0.3 && avg(|c| c.rms) > 0.05, "peak {} rms {}", avg(|c| c.peak), avg(|c| c.rms));
        assert!(late.iter().all(|c| (c.low + c.mid + c.high - 1.0).abs() < 1e-3 && c.peak >= c.rms));
        assert!(avg(|c| c.low) > avg(|c| c.high), "low {} high {}", avg(|c| c.low), avg(|c| c.high));

        // talking: no beats, more mids than lows
        let mut a = Analyzer::new();
        run(&mut a, &talk(12.0, 44_100.0, 5), 44_100, 0.0);
        let w = a.take_wave();
        let late = &w[w.len() / 2..];
        assert!(late.iter().filter(|c| c.beat.is_some()).count() <= 2);
        let avg = |f: fn(&WaveCol) -> f32| late.iter().map(f).sum::<f32>() / late.len() as f32;
        assert!(avg(|c| c.mid) > avg(|c| c.low), "mid {} low {}", avg(|c| c.mid), avg(|c| c.low));
    }
}
