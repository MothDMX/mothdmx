//! Play a location's lights through the Auto DJ to steady made-up music and print, second by second, the look and
//! how far each light's pan / tilt went and how bright it was (to check every head takes part).
//!
//! Also how far behind a real head (a typical small LED head's motors, `motion`) falls from where the DMX sends it.
//!
//! usage: cargo run --release --example rig -- LOCATION.json [SECONDS] [BPM] [--heads slow|medium|fast]
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::ChannelRole as R;
use mothdmx_core::music::{Heard, Hearing};
use mothdmx_core::show::Show;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: rig LOCATION.json [SECONDS] [BPM]");
        return;
    };
    let secs: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let bpm: f32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(124.0);
    let show = Show::load(std::path::Path::new(path)).expect("load the location");
    let mut e = Engine::new(show);
    if let Some(k) = args.iter().position(|a| a == "--heads").and_then(|i| args.get(i + 1)) {
        let k = k[..1].to_uppercase() + &k[1..];
        e.show.autodj.head_speed = serde_json::from_value(serde_json::json!(k)).expect("--heads slow, medium or fast");
    }
    println!("heads: {}", e.show.autodj.head_speed.name());
    e.start_autodj();
    let h = Hearing { heard: Heard::Music, db: -12.0, level: 0.8, bpm, clarity: 0.8, energy: 0.75, ..Hearing::default() };
    let lights: Vec<(u32, String)> = e.show.patch.iter().map(|f| (f.id, f.label.clone())).collect();
    for (id, label) in &lights {
        println!("light {id}: {label}");
    }
    let dt = 0.025;
    let beat = 60.0 / bpm as f64;
    let mut next = e.clock() + beat;
    // degrees each light turned in all, from its pan / tilt output
    let st = e.show.stage.clone();
    let heads: Vec<[f32; 3]> = {
        let places = mothdmx_core::room::places(&e.show);
        e.show.patch.iter().zip(places).map(|(f, p)| mothdmx_core::room::head_of(&st, p, &f.mount)).collect()
    };
    // where each head's beam lands: frames on the floor / front / sides / back / ceiling, and floor cells (0.5 m) hit
    let mut lands = vec![[0usize; 5]; lights.len()];
    let mut cells: Vec<std::collections::BTreeSet<(i32, i32)>> = vec![Default::default(); lights.len()];
    // frames off the floor / ceiling (on a wall), per look and per head
    let mut on_walls: std::collections::BTreeMap<(u32, String), usize> = Default::default();
    let mut turned = vec![0.0f32; lights.len()];
    // a real head following the DMX: how far behind it is each frame (degrees), and the fastest the DMX asked for
    let mut real: Vec<Option<mothdmx_core::motion::Head>> = vec![None; lights.len()];
    let mut behind: Vec<Vec<f32>> = vec![Vec::new(); lights.len()];
    let mut fastest = vec![0.0f32; lights.len()];
    let mut last: Vec<Option<(f32, f32)>> = vec![None; lights.len()];
    for s in 0..secs {
        // per light: pan min/max, tilt min/max, brightest
        let mut seen: Vec<[u8; 5]> = vec![[255, 0, 255, 0, 0]; lights.len()];
        for _ in 0..40 {
            e.hear(h, "test");
            if e.clock() >= next {
                e.music_beat(None);
                next += beat;
            }
            let out = e.tick(dt).to_vec();
            for (k, (id, _)) in lights.iter().enumerate() {
                let f = e.show.fixture(*id).unwrap();
                let d = e.show.def_of(f);
                let v = |r: R| d.find(r).map(|c| out[f.slot(c)]);
                let x = &mut seen[k];
                if let Some(p) = v(R::Pan) {
                    x[0] = x[0].min(p);
                    x[1] = x[1].max(p);
                }
                if let Some(t) = v(R::Tilt) {
                    x[2] = x[2].min(t);
                    x[3] = x[3].max(t);
                }
                if let (Some(p), Some(t)) = (v(R::Pan), v(R::Tilt)) {
                    let a = mothdmx_core::beam::Range::of(d).angles((p as f32 / 255.0, t as f32 / 255.0));
                    if let Some(b) = last[k] {
                        turned[k] += (a.0 - b.0).abs() + (a.1 - b.1).abs();
                        fastest[k] = fastest[k].max((a.0 - b.0).abs().max((a.1 - b.1).abs()) / dt as f32);
                    }
                    let head = real[k].get_or_insert(mothdmx_core::motion::Head::at(a));
                    head.step(a, dt as f32, 1.0);
                    let r = head.angles();
                    behind[k].push((r.0 - a.0).abs().max((r.1 - a.1).abs()));
                    last[k] = Some(a);
                    let dir = mothdmx_core::beam::to_room(&f.mount, mothdmx_core::beam::direction(a));
                    if let Some(q) = st.exit(heads[k], dir) {
                        let (w, dp, h) = (st.width / 2.0 - 0.01, st.depth / 2.0 - 0.01, st.height - 0.01);
                        let at = if q[2] < 0.01 {
                            cells[k].insert(((q[0] / 0.5).floor() as i32, (q[1] / 0.5).floor() as i32));
                            0
                        } else if q[2] > h {
                            4
                        } else if q[1] > dp {
                            1
                        } else if q[1] < -dp {
                            3
                        } else if q[0].abs() > w {
                            2
                        } else {
                            0
                        };
                        lands[k][at] += 1;
                        if (1..=3).contains(&at) {
                            *on_walls.entry((*id, e.autodj.look.name())).or_default() += 1;
                        }
                    }
                }
                let lvl = v(R::Intensity).or(v(R::Shutter)).unwrap_or(0);
                x[4] = x[4].max(lvl);
            }
        }
        let mut line = format!("{s:>3}s {:<28}", e.autodj.look.name());
        for x in &seen {
            if x[1] >= x[0] {
                line += &format!(" | pan {:>3}-{:<3} tilt {:>3}-{:<3} lvl {:>3}", x[0], x[1], x[2], x[3], x[4]);
            } else {
                line += &format!(" | lvl {:>3}", x[4]);
            }
        }
        println!("{line}");
    }
    for ((id, label), t) in lights.iter().zip(&turned) {
        if *t > 0.0 {
            println!("light {id} {label}: turned {:.0}° a second on average", t / secs as f32);
        }
    }
    for (k, (id, label)) in lights.iter().enumerate() {
        let b = &mut behind[k];
        if b.is_empty() {
            continue;
        }
        b.sort_by(|x, y| x.total_cmp(y));
        let mean = b.iter().sum::<f32>() / b.len() as f32;
        let far = b.iter().filter(|x| **x > 20.0).count() as f32 / b.len() as f32 * 100.0;
        println!(
            "light {id} {label}: a real head is {mean:.1}° behind on average, {:.0}° at worst 5 %, over 20° behind {far:.0} % of the time; fastest asked {:.0}°/s",
            b[b.len() * 95 / 100],
            fastest[k]
        );
    }
    let all = ((st.width / 0.5).ceil() * (st.depth / 0.5).ceil()) as usize;
    for (k, (id, label)) in lights.iter().enumerate() {
        let n: usize = lands[k].iter().sum();
        if n > 0 {
            let pc = |i: usize| 100.0 * lands[k][i] as f32 / n as f32;
            println!(
                "light {id} {label}: lands on the floor {:.0} %, front wall {:.0} %, side walls {:.0} %, back wall {:.0} %, ceiling {:.0} %; \
                 floor covered {:.0} %",
                pc(0),
                pc(1),
                pc(2),
                pc(3),
                pc(4),
                100.0 * cells[k].len() as f32 / all as f32
            );
        }
    }
    for ((id, look), n) in &on_walls {
        println!("light {id} on a wall in \"{look}\": {:.1} s", *n as f32 * dt as f32);
    }
    let rig = e.autodj.refresh_rig(&e.show).clone();
    println!("rig: {}", rig.summary());
    for l in &rig.lights {
        println!("  {}: {} (gain {:.2})", l.label, rig.describe(l), l.gain);
    }
    for n in rig.notes() {
        println!("  note: {n}");
    }
}
