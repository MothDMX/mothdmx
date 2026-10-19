//! What the Auto DJ can hear on this computer: whether Windows' media controls say something plays (the app only), and
//! 3 s of this computer's sound and of the default microphone (levels only; nothing is kept).
//!
//! usage: cargo run --release --example probe
use mothdmx_core::sound::{start_capture, Capture};
use std::sync::{Arc, Mutex};

fn main() {
    match mothdmx_core::nowplaying::try_read() {
        Ok(Some(n)) => println!("now playing: something in {} ({})", n.app, if n.playing { "playing" } else { "paused" }),
        Ok(None) => println!("now playing: nothing plays (the media controls answered)"),
        Err(e) => println!("now playing: can't ask Windows: {e}"),
    }
    for what in [Capture::Loopback, Capture::Input(String::new())] {
        let stats = Arc::new(Mutex::new((0usize, 0u32, 0f32)));
        let s2 = stats.clone();
        let label = format!("{what:?}");
        match start_capture(what, move |buf, rate| {
            let mut s = s2.lock().unwrap();
            s.0 += buf.len();
            s.1 = rate;
            s.2 = buf.iter().fold(s.2, |m, x| m.max(x.abs()));
        }) {
            Ok(input) => {
                std::thread::sleep(std::time::Duration::from_secs(3));
                let name = input.name.clone();
                drop(input);
                let s = stats.lock().unwrap();
                println!("{label}: '{name}' {} samples at {} Hz, peak {:.3}", s.0, s.1, s.2);
            }
            Err(e) => println!("{label}: can't listen: {e}"),
        }
    }
}
