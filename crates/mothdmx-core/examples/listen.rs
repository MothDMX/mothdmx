//! Run the music analyzer over a recording and print what it hears, second by second (for tuning).
//!
//! usage: cargo run --release --example listen -- FILE.f32 [RATE] [--beats] [--mic]
//! FILE.f32 is raw mono 32-bit float audio, e.g. `ffmpeg -i song.mp3 -ac 1 -ar 44100 -f f32le song.f32`.
use mothdmx_core::music::{Analyzer, Event};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: listen FILE.f32 [RATE] [--beats] [--mic]");
        return;
    };
    let rate: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(44_100);
    let show_beats = args.iter().any(|a| a == "--beats");
    let bytes = std::fs::read(path).expect("read the file");
    let audio: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let mut a = if args.iter().any(|a| a == "--mic") { Analyzer::microphone() } else { Analyzer::new() };
    let mut ev = Vec::new();
    let chunk = (rate / 100) as usize;
    let mut next_print = 1.0;
    let mut beat_times: Vec<f64> = Vec::new();
    for (i, c) in audio.chunks(chunk).enumerate() {
        ev.clear();
        a.feed(c, rate, &mut ev);
        let t = (i + 1) as f64 * chunk as f64 / rate as f64;
        for e in &ev {
            match e {
                Event::Beat { bar_beat } => {
                    beat_times.push(t);
                    if show_beats {
                        println!("{t:8.3}  beat {bar_beat}");
                    }
                }
                Event::Drop => println!("{t:8.3}  *** DROP ***"),
            }
        }
        if t >= next_print {
            next_print += 1.0;
            let h = a.hearing();
            let f = a.features();
            println!(
                "{t:6.0}s {:7} {:6.1}dB bpm {:6.1} clar {:.2} energy {:.2} {:9} speech {:.2} | score {:6.1} bass-voice {:6.1} zcr {:.3} flat {:.3} busy {:.2} steady {:.2} beats {}",
                h.heard.name(),
                h.db,
                h.bpm,
                h.clarity,
                h.energy,
                h.section.name(),
                h.speech,
                f.score,
                f.bass_vs_voice,
                f.zcr_swing,
                f.flat_swing,
                f.busy,
                f.steady,
                h.beats
            );
        }
    }
    // how steady the beats were: the spread of the gaps between them
    let gaps: Vec<f64> = beat_times.windows(2).map(|w| w[1] - w[0]).collect();
    if !gaps.is_empty() {
        let m = gaps.iter().sum::<f64>() / gaps.len() as f64;
        let sd = (gaps.iter().map(|g| (g - m) * (g - m)).sum::<f64>() / gaps.len() as f64).sqrt();
        println!("beats {}  mean gap {:.3}s ({:.1} BPM)  spread {:.1} ms", beat_times.len(), m, 60.0 / m, sd * 1000.0);
    }
}
