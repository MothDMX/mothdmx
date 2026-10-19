//! Play a location's lights through the Auto DJ to made-up music (calm, groove and peaks in turn) and print what each
//! light used: how many colours, the gobos, the prism, zoom / frost / iris, split slots and the white / amber / UV
//! LEDs (to check the show uses everything the lights have).
//!
//! usage: cargo run --release --example features -- LOCATION.json [MINUTES]
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::ChannelRole as R;
use mothdmx_core::music::{Heard, Hearing};
use mothdmx_core::show::Show;
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: features LOCATION.json [MINUTES]");
        return;
    };
    let minutes: f64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10.0);
    let show = Show::load(std::path::Path::new(path)).expect("load the location");
    let mut e = Engine::new(show);
    e.start_autodj();
    let dt = 0.025;
    let bpm = 126.0f32;
    let beat = 60.0 / bpm as f64;
    let mut next = e.clock() + beat;
    // per light, per channel: the values sent
    let mut seen: BTreeMap<(u32, usize), BTreeSet<u8>> = BTreeMap::new();
    let mut looks = BTreeSet::new();
    let mut palettes = BTreeSet::new();
    let steps = (minutes * 60.0 / dt) as usize;
    for k in 0..steps {
        // a minute calm, two grooving, one at the peak, round again
        let energy = [0.25, 0.55, 0.55, 0.9][(k as f64 * dt / 60.0) as usize % 4];
        let h = Hearing { heard: Heard::Music, db: -12.0, level: 0.8, bpm, clarity: 0.8, energy, ..Hearing::default() };
        e.hear(h, "test");
        if e.clock() >= next {
            e.music_beat(None);
            next += beat;
        }
        let out = e.tick(dt).to_vec();
        looks.insert(e.autodj.look.name());
        palettes.insert(format!("{:?}", e.autodj.look.palette));
        for f in &e.show.patch {
            let d = e.show.def_of(f);
            for c in 0..d.channels.len() {
                if let Some(v) = out.get(f.slot(c)) {
                    seen.entry((f.id, c)).or_default().insert(*v);
                }
            }
        }
    }
    println!("{} looks, {} palettes in {minutes} minutes", looks.len(), palettes.len());
    for f in &e.show.patch {
        let d = e.show.def_of(f);
        println!("{}:", f.label);
        for (c, ch) in d.channels.iter().enumerate() {
            let vals = seen.get(&(f.id, c)).cloned().unwrap_or_default();
            let interesting = matches!(ch.role, R::Color1 | R::Color2 | R::Gobo1 | R::Gobo2 | R::GoboRot1 | R::Prism | R::PrismRot | R::Zoom | R::Frost | R::Iris | R::White | R::Amber | R::Uv);
            if interesting {
                let list: Vec<String> = vals.iter().map(|v| v.to_string()).collect();
                println!("  {:<14} {:>3} values: {}", ch.name, vals.len(), list.join(" "));
            }
        }
    }
}
