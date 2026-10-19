//! Run a recording through the listener and the Auto DJ on a test rig (four hanging heads, two PARs, a head on a
//! table) and print what the Auto DJ does, second by second (for tuning).
//!
//! usage: cargo run --release --example autodj -- FILE.f32 [RATE] [--twice] [--music TYPE]
//! FILE.f32 is raw mono 32-bit float audio, e.g. `ffmpeg -i song.mp3 -ac 1 -ar 44100 -f f32le song.f32`.
//! `--twice` plays it as a song the player gives the place of, learns its shape (`songmap`), then plays it again and
//! prints the shape and when the build-up, getting ready and the drop flash come against the drops heard.
//! `--music DrumAndBass` (or another `MusicType`) plays it as that kind of music.
//! `--theme halloween` (a built-in party theme's key) plays it in that theme.
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{ChannelDef, ChannelRole as R, FixtureDef, Mount};
use mothdmx_core::autodj::LookKind;
use mothdmx_core::music::{Analyzer, Event};
use mothdmx_core::nowplaying::NowPlaying;
use mothdmx_core::show::{Show, Stage};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: autodj FILE.f32 [RATE]");
        return;
    };
    let rate: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(44_100);
    let twice = args.iter().any(|a| a == "--twice");
    let bytes = std::fs::read(path).expect("read the file");
    let audio: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let mut e = Engine::new(rig());
    if let Some(m) = args.iter().position(|a| a == "--music").and_then(|i| args.get(i + 1)) {
        e.show.autodj.music = serde_json::from_value(serde_json::json!(m)).expect("a music type, e.g. DrumAndBass");
    }
    if let Some(k) = args.iter().position(|a| a == "--theme").and_then(|i| args.get(i + 1)) {
        e.show.autodj.theme = Some(mothdmx_core::autodj::themes::built_in(k).expect("a built-in theme, e.g. halloween"));
    }
    e.start_autodj();
    if twice {
        println!("first play: learning its shape");
        run(&mut e, &audio, rate, Some(false));
        let c = e.clock();
        e.autodj.set_song(None, c);
        let Some((_, map)) = e.autodj.learned.pop() else {
            println!("nothing learned (too short?)");
            return;
        };
        println!("shape: {}", map.summary());
        for p in &map.parts {
            println!("  {:>6}  {:10} energy {:.2}", mothdmx_core::songmap::mmss(p.at), p.part, p.energy);
        }
        println!("second play:");
        e.autodj.set_song(Some(song(0.0)), c);
        e.autodj.set_map(Some(map));
        run(&mut e, &audio, rate, Some(true));
        return;
    }
    run(&mut e, &audio, rate, None);
}

fn song(t: f32) -> NowPlaying {
    NowPlaying { app: "Test".into(), title: "Recording".into(), artist: "File".into(), playing: true, position: Some(t), duration: None }
}

/// Play `audio` through a new listener into the Auto DJ. `song`: as a song with its place known (Some(true): print the
/// build-ups, getting ready and the drop flashes only); None: print every second.
fn run(e: &mut Engine, audio: &[f32], rate: u32, song_mode: Option<bool>) {
    let mut a = Analyzer::new();
    let mut last_kind = LookKind::Glow;
    let mut ev = Vec::new();
    // 25 ms of audio a tick, like the 40 Hz output
    let chunk = (rate / 40) as usize;
    let mut next_print = 1.0;
    let mut beats = 0;
    // how far the first head turns (degrees) in each second, from its pan / tilt output
    let mut moved = 0.0f32;
    let mut last: Option<(u8, u8)> = None;
    for (i, c) in audio.chunks(chunk).enumerate() {
        ev.clear();
        if song_mode.is_some() && i % 40 == 0 {
            let clock = e.clock();
            e.autodj.set_song(Some(song(i as f32 * 0.025)), clock);
        }
        a.feed(c, rate, &mut ev);
        e.hear(a.hearing(), "file");
        // (what is known of the tempo helps the listener, as in the sound service)
        a.set_hint(e.autodj.tempo_hint());
        for x in &ev {
            match x {
                Event::Beat { bar_beat } => {
                    beats += 1;
                    e.music_beat(Some(*bar_beat));
                }
                Event::Drop => {
                    if song_mode != Some(false) {
                        println!("{:7.2}s  DROP heard", i as f64 * 0.025);
                    }
                    e.music_drop();
                }
            }
        }
        let out = e.tick(0.025);
        let now = (out[0], out[1]);
        if let Some(l) = last {
            moved += (now.0 as f32 - l.0 as f32).abs() * 540.0 / 255.0 + (now.1 as f32 - l.1 as f32).abs() * 270.0 / 255.0;
        }
        last = Some(now);
        let t = (i + 1) as f64 * 0.025;
        let kind = e.autodj.look.kind;
        if song_mode == Some(true) && kind != last_kind && matches!(kind, LookKind::Riser | LookKind::Ready | LookKind::Blast) {
            println!("{:7.2}s  {:9} {}", t, kind.name(), e.autodj.why_note);
        }
        last_kind = kind;
        if song_mode.is_some() {
            continue;
        }
        if t >= next_print {
            next_print += 1.0;
            let h = a.hearing();
            let dj = &e.autodj;
            let pal: Vec<String> = dj.look.palette.iter().map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])).collect();
            println!(
                "{t:6.0}s heard {:7} bpm {:5.1} energy {:.2} {:9} | dj {:13} {:5.1} BPM energy {:.2} | {:16} {:15} {:4.0}°/s round {:4.1}s {}",
                h.heard.name(),
                h.bpm,
                h.energy,
                h.section.name(),
                dj.mode.name(),
                dj.bpm,
                dj.energy,
                dj.look.name(),
                dj.look.colours_text(),
                moved,
                dj.look.recipe.move_beats * 60.0 / dj.bpm.max(30.0) as f64,
                pal.join(" ")
            );
            moved = 0.0;
        }
    }
    if song_mode.is_none() {
        println!("beats heard {beats}");
    }
}

fn rig() -> Show {
    let ch = |n: &str, r| ChannelDef { name: n.into(), role: r, ..Default::default() };
    let head = FixtureDef {
        model: "Head".into(),
        channels: vec![ch("Pan", R::Pan), ch("Tilt", R::Tilt), ch("Dimmer", R::Intensity), ch("Colour", R::Color1)],
        intensity_range: (0, 255),
        ..Default::default()
    };
    let par = FixtureDef {
        model: "Par".into(),
        channels: vec![ch("Dimmer", R::Intensity), ch("Red", R::Red), ch("Green", R::Green), ch("Blue", R::Blue)],
        intensity_range: (0, 255),
        ..Default::default()
    };
    let mut show = Show::default();
    show.stage = Stage { width: 5.0, depth: 4.0, height: 2.5, ..Stage::default() };
    let (h, p) = (show.add_def(head), show.add_def(par));
    for k in 0..4 {
        let id = show.patch_fixtures(h, 1, 0, Some(1 + 10 * k as u16))[0];
        show.patch.iter_mut().find(|f| f.id == id).unwrap().mount = Mount { hanging: true, pos: Some([-1.8 + 1.2 * k as f32, -1.7, 2.45]), ..Mount::default() };
    }
    for k in 0..2 {
        show.patch_fixtures(p, 1, 0, Some(101 + 10 * k as u16));
    }
    show.patch_fixtures(h, 1, 0, Some(201));
    show
}
