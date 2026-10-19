//! Real-time loop: ticks the engine at the configured refresh rate and pushes
//! frames to the selected interface.

use crate::engine::Engine;
use crate::output::{DmxOutput, InterfaceConfig, OutputStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Runtime {
    pub engine: Arc<Mutex<Engine>>,
    /// Listening to the music (for the Auto DJ), shared by the UI and the web API.
    pub sound: Arc<crate::sound::SoundService>,
    /// What plays and what the AI knows about it, for the Auto DJ (`start_songs`).
    pub songs: Mutex<Option<Arc<crate::songs::SongWatcher>>>,
    output: Arc<Mutex<Box<dyn DmxOutput>>>,
    /// The interface's name and status after the last frame. The UI reads this instead of locking `output`, which
    /// the output thread holds while it sends (an Open DMX frame takes ~25 ms), so frames don't stutter.
    info: Arc<Mutex<(String, OutputStatus)>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Runtime {
    pub fn start(engine: Engine) -> Self {
        let cfg = engine.show.settings.interface.clone();
        let output: Box<dyn DmxOutput> = cfg.open().unwrap_or_else(|_| InterfaceConfig::Virtual.open().unwrap());
        let engine = Arc::new(Mutex::new(engine));
        let info = Arc::new(Mutex::new((output.name(), output.status())));
        let output = Arc::new(Mutex::new(output));
        let stop = Arc::new(AtomicBool::new(false));
        let (e2, o2, s2, i2) = (engine.clone(), output.clone(), stop.clone(), info.clone());
        let thread = std::thread::Builder::new()
            .name("dmx-output".into())
            .spawn(move || {
                keep_running_in_background();
                let mut last = Instant::now();
                while !s2.load(Ordering::Relaxed) {
                    let hz = e2.lock().unwrap().show.settings.refresh_hz.clamp(1, 100);
                    let period = Duration::from_secs_f64(1.0 / hz as f64);
                    let now = Instant::now();
                    let dt = now.duration_since(last).as_secs_f64();
                    last = now;
                    let frames = {
                        let mut e = e2.lock().unwrap();
                        e.tick(dt);
                        e.universes()
                    };
                    let now_info = {
                        let mut o = o2.lock().unwrap();
                        o.send(&frames);
                        (o.name(), o.status())
                    };
                    *i2.lock().unwrap() = now_info;
                    let spent = now.elapsed();
                    if spent < period {
                        std::thread::sleep(period - spent);
                    }
                }
            })
            .expect("spawn output thread");
        Self { engine, sound: crate::sound::SoundService::new(), songs: Mutex::new(None), output, info, stop, thread: Some(thread) }
    }

    /// Watch what plays for the Auto DJ, keeping what the AI says about each song in `cache_file`.
    pub fn start_songs(&self, cache_file: Option<std::path::PathBuf>) -> Arc<crate::songs::SongWatcher> {
        let w = crate::songs::SongWatcher::start(self.engine.clone(), cache_file);
        *self.songs.lock().unwrap() = Some(w.clone());
        w
    }

    /// Start the Auto DJ: listen (to what the location's settings say) and play. It plays even when it can't listen
    /// (a soft glow, or to a tapped tempo); the error says why it can't.
    pub fn start_autodj(&self) -> Result<String, String> {
        let heard = self.sound.start(&self.engine);
        self.engine.lock().unwrap().start_autodj();
        heard
    }

    /// Stop the Auto DJ and the listening.
    pub fn stop_autodj(&self) {
        self.engine.lock().unwrap().stop_autodj();
        self.sound.stop(&self.engine);
    }

    /// Switch interface at runtime (Setup → Interface).
    pub fn set_interface(&self, cfg: InterfaceConfig) -> anyhow::Result<()> {
        let o = cfg.open()?;
        *self.info.lock().unwrap() = (o.name(), o.status());
        *self.output.lock().unwrap() = o;
        self.engine.lock().unwrap().show.settings.interface = cfg;
        Ok(())
    }

    pub fn output_name(&self) -> String {
        self.info.lock().unwrap().0.clone()
    }

    /// Shared handle to the active interface (for status pages).
    pub fn output_handle(&self) -> Arc<Mutex<Box<dyn DmxOutput>>> {
        self.output.clone()
    }

    pub fn output_status(&self) -> OutputStatus {
        self.info.lock().unwrap().1.clone()
    }
}

/// DMX output is real time: an Open DMX adapter is timed by this thread, and a late frame shows as flicker.
/// When MothDMX isn't the foreground window, Windows lowers the timer resolution and may put the process in
/// "efficiency mode" (EcoQoS), so opt out of both and run the output thread above normal priority.
#[cfg(windows)]
fn keep_running_in_background() {
    use windows_sys::Win32::System::Threading::*;
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        StateMask: 0,
    };
    unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &state as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

#[cfg(not(windows))]
fn keep_running_in_background() {}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
