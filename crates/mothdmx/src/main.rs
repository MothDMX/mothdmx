//! MothDMX – FreeStyler-inspired open source DMX software, partly compatible with FreeStyler, in Rust.
//!
//! usage:
//!   mothdmx [--show FILE] [--fixtures DIR] [--demo]
//!            [--artnet IP | --sacn [UNIVERSE] | --enttec PORT]
//!            [--headless] [--no-remote] [--remote-port N]
//!            [--web-port N] [--web-pin PIN] [--no-web]
//!            [--screens] [--sound-check] [--check-update] [--update]

mod config;
mod demo;
mod headless;
mod ui;
mod updating;

use mothdmx_core::engine::Engine;
use mothdmx_core::output::InterfaceConfig;
use mothdmx_core::remote;
use mothdmx_core::runtime::Runtime;
use mothdmx_core::show::Show;
use std::path::PathBuf;

pub struct Options {
    pub show: Option<PathBuf>,
    pub fixtures_dir: PathBuf,
    pub demo: bool,
    pub headless: bool,
    pub remote: bool,
    pub remote_port: Option<u16>,
    pub interface: Option<InterfaceConfig>,
    pub web_port: Option<u16>,
    pub web_pin: Option<String>,
    pub web: bool,
    /// Settings as stored, before command-line overrides (used when saving).
    pub base_settings: mothdmx_core::show::Settings,
    pub cli: config::CliOverrides,
    /// mothdmx.json still holds settings from an older version: save them into the location.
    pub migrate_settings: bool,
    /// The last location couldn't be opened (why): the app starts empty and never saves over that file.
    pub load_error: Option<String>,
    /// The port the phone remote / web API listens on, when it started.
    pub web_live: Option<u16>,
    /// The first port the FreeStyler-style TCP remote listens on, when it started.
    pub tcp_live: Option<u16>,
    /// Started by the copy it replaced (Update now): say so.
    pub updated: bool,
}

/// The .fxt fixture library: a `Fixtures` folder next to the program, else where a FreeStyler
/// library is usually installed (`--fixtures DIR` picks another).
fn default_fixtures_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("Fixtures")));
    if let Some(d) = beside.filter(|d| d.is_dir()) {
        return d;
    }
    for p in ["C:\\FreeStyler\\Fixtures", "/mnt/c/FreeStyler/Fixtures"] {
        if std::path::Path::new(p).is_dir() {
            return p.into();
        }
    }
    "Fixtures".into()
}

fn parse_args() -> anyhow::Result<Options> {
    let mut o = Options {
        load_error: None,
        show: None,
        fixtures_dir: default_fixtures_dir(),
        demo: false,
        headless: false,
        remote: true,
        remote_port: None,
        interface: None,
        web_port: None,
        web_pin: None,
        web: true,
        base_settings: Default::default(),
        cli: Default::default(),
        migrate_settings: false,
        web_live: None,
        tcp_live: None,
        updated: false,
    };
    let mut args = std::env::args().skip(1).peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--show" => o.show = args.next().map(PathBuf::from),
            "--fixtures" => o.fixtures_dir = args.next().map(PathBuf::from).unwrap_or(o.fixtures_dir),
            "--demo" => o.demo = true,
            "--headless" => o.headless = true,
            "--no-remote" => o.remote = false,
            "--remote-port" => o.remote_port = args.next().and_then(|v| v.parse().ok()),
            "--web-port" => o.web_port = args.next().and_then(|v| v.parse().ok()),
            "--web-pin" => o.web_pin = args.next(),
            "--no-web" => o.web = false,
            "--artnet" => {
                let ip = args.next().unwrap_or_else(|| "255.255.255.255".into()).parse()?;
                o.interface = Some(InterfaceConfig::ArtNet { target: ip, net: 0, subnet: 0, universe: 0 });
            }
            "--sacn" => {
                let uni = match args.peek() {
                    Some(v) if !v.starts_with("--") => args.next().unwrap().parse()?,
                    _ => 1,
                };
                o.interface = Some(InterfaceConfig::Sacn { universe: uni, unicast: None, priority: 100 });
            }
            "--enttec" => o.interface = Some(InterfaceConfig::EnttecPro { port: args.next().unwrap_or_default() }),
            // the new version, started by the copy it replaced: wait until that one has let go of the interface and ports
            "--after-update" => {
                if let Some(pid) = args.next().and_then(|p| p.parse().ok()) {
                    updating::wait_for(pid);
                }
                o.updated = true;
            }
            "--check-update" | "--update" => std::process::exit(updating::from_command_line(a == "--update")),
            "--screens" => {
                ui::screens::print_list();
                std::process::exit(0);
            }
            // listens to every source for a few seconds and says what each one hears (help with microphones)
            "--sound-check" => {
                use mothdmx_core::{sound, soundcheck};
                println!("Listening to this computer's sound and every microphone for 4 seconds: play some music...");
                let tested = sound::test_all(4.0);
                print!("{}", soundcheck::report(&[], &tested, &sound::input_devices(), None, soundcheck::remote_session()));
                std::process::exit(0);
            }
            "-h" | "--help" => {
                println!(
                    "mothdmx [--show FILE] [--fixtures DIR] [--demo] [--artnet IP | --sacn [UNI] | --enttec PORT] [--headless] [--no-remote] [--remote-port N] [--web-port N] [--web-pin PIN] [--no-web] [--screens] [--sound-check] [--check-update] [--update]"
                );
                std::process::exit(0);
            }
            other => anyhow::bail!("unknown argument {other}"),
        }
    }
    Ok(o)
}

fn main() -> anyhow::Result<()> {
    let mut opts = parse_args()?;
    mothdmx_core::secret::set_key_dir(config::data_dir());
    // Update: looking for new versions (the window, the web remote and headless MothDMX share it)
    let updater = updating::start();
    let cfg = config::AppConfig::load();
    // Which location to open: --show, else --demo, else the last location.
    let mut show = match &opts.show {
        Some(p) if p.exists() => Show::load(p)?,
        Some(_) => Show::default(),
        None if opts.demo => demo::demo_show(),
        None => match cfg.last_location.as_ref().filter(|p| p.exists()) {
            Some(p) => match Show::load(p) {
                Ok(s) => {
                    eprintln!("location: {}", p.display());
                    opts.show = Some(p.clone());
                    s
                }
                Err(e) => {
                    eprintln!("could not open last location {}: {e}", p.display());
                    opts.load_error = Some(e.to_string());
                    opts.show = Some(p.clone());
                    Show::default()
                }
            },
            None => Show::default(),
        },
    };
    // The demo rig is built in code; its settings live in demo.json like any location's.
    if opts.demo && opts.show.is_none() {
        if let Ok(saved) = Show::load(&config::locations_dir().join("demo.json")) {
            show.settings = saved.settings;
            show.ai = saved.ai;
        }
    }
    // Settings come from the location. Older versions kept them in mothdmx.json: move them in once.
    if let Some(g) = cfg.settings.clone() {
        show.settings = g;
    }
    if let Some(a) = cfg.autosave_on_exit {
        show.settings.autosave_on_exit = a;
    }
    if let Some(ai) = cfg.ai.clone() {
        show.ai = Some(ai);
    }
    opts.migrate_settings = cfg.has_legacy();
    // command-line flags apply to this run only (see config::persistable)
    opts.base_settings = show.settings.clone();
    if let Some(i) = &opts.interface {
        show.settings.interface = i.clone();
        opts.cli.interface = true;
    }
    if let Some(p) = opts.remote_port {
        show.settings.remote_port = p;
        opts.cli.remote_port = true;
    }
    if !opts.remote {
        show.settings.remote_enabled = false;
        opts.cli.remote_enabled = true;
    }
    if let Some(p) = opts.web_port {
        show.settings.web_port = p;
        opts.cli.web_port = true;
    }
    if let Some(pin) = &opts.web_pin {
        show.settings.web_pin = pin.clone();
        opts.cli.web_pin = true;
    }
    if !opts.web {
        show.settings.web_enabled = false;
        opts.cli.web_enabled = true;
    }
    let remote_port = show.settings.remote_enabled.then_some(show.settings.remote_port);
    let web = show.settings.web_enabled.then(|| (show.settings.web_port, show.settings.web_pin.clone()));
    let rt = Runtime::start(Engine::new(show));
    // the Auto DJ: what plays on this computer and what the AI said about each song (kept between runs)
    rt.start_songs(Some(config::data_dir().join("autodj_songs.json")));
    // models that take tools only with their reasoning off, so they aren't refused once every run
    mothdmx_core::ai::remember_models_in(config::data_dir().join("ai_models.json"));
    if let Some(port) = remote_port {
        // the FreeStyler-style remote listens on TCP 3332 and 3333 with the same protocol
        for p in [port, port + 1] {
            match remote::spawn_server(p, rt.engine.clone()) {
                Ok(_) => {
                    eprintln!("FreeStyler-style remote listening on TCP {p}");
                    opts.tcp_live = opts.tcp_live.or(Some(p));
                }
                Err(e) => eprintln!("remote port {p} unavailable: {e}"),
            }
        }
    }
    // Windows: the hidden "FS" window for SendMessage / WM_COPYDATA clients
    if let Err(e) = mothdmx_core::sendmessage::spawn(rt.engine.clone()) {
        eprintln!("SendMessage window unavailable: {e}");
    }
    let mut headless_host: Option<std::sync::Arc<headless::Headless>> = None;
    if let Some((port, pin)) = web {
        // the big screen in the browser says which location this is (the window keeps it up to date) and shows the
        // gobos' pictures from the fixture library, as the 3D stage does
        let location = opts.show.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().to_string());
        mothdmx_core::bigscreen::set_location(&location.unwrap_or_else(|| if opts.demo { "demo".into() } else { String::new() }));
        let pictures = opts.fixtures_dir.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| std::path::PathBuf::from("."));
        mothdmx_web::set_gobo_pictures(ui::gobo_pictures(pictures.clone()));
        // the remote's light cards show each light's own picture, and its buttons the app's pictures
        mothdmx_web::set_fixture_pictures(ui::fixture_pictures(pictures));
        mothdmx_web::set_art(ui::web_art());
        // the remote's Setup (locations, adding lights, the output): the window answers it, or headless MothDMX itself
        let host: std::sync::Arc<dyn mothdmx_web::Host> = if opts.headless {
            // (a location that couldn't be opened is never saved over)
            let path = opts.show.clone().filter(|_| opts.load_error.is_none());
            let h = headless::Headless::new(&rt, opts.fixtures_dir.clone(), path, opts.base_settings.clone(), opts.cli.clone());
            headless_host = Some(h.clone());
            h
        } else {
            ui::remote_host(config::data_dir().join(mothdmx_core::custom::FOLDER))
        };
        mothdmx_web::set_host(host);
        match mothdmx_web::spawn(port, pin, rt.engine.clone(), rt.sound.clone(), rt.output_handle()) {
            Ok(()) => {
                opts.web_live = Some(port);
                for u in mothdmx_web::local_urls(port) {
                    eprintln!("Web remote and API: {u}");
                }
            }
            Err(e) => eprintln!("web server port {port} unavailable: {e}"),
        }
    }
    eprintln!("output: {}", rt.output_name());
    if opts.headless {
        let mut restart_tried = false;
        for n in 1u64.. {
            std::thread::sleep(std::time::Duration::from_secs(1));
            if n % 5 == 0 {
                let st = rt.output_status();
                eprintln!("frames sent: {}  {}", st.frames_sent, st.last_error.unwrap_or_default());
            }
            updater.tick();
            if let Err(e) = updating::keep_settings(&updater) {
                updater.problem(e);
            }
            // a new version put in place from the remote: keep the location as the remote said, then start it
            let Some(done) = updater.view().ready.filter(|_| !restart_tried) else { continue };
            restart_tried = true;
            let how = match updater.leave() {
                // nobody to ask here: changes are kept
                mothdmx_core::update::Leave::Discard => mothdmx_web::IfUnsaved::Discard,
                _ => mothdmx_web::IfUnsaved::Save,
            };
            let left = headless_host.as_ref().map_or(Ok(()), |h| h.leave(how));
            match left.map_err(|e| format!("the location couldn't be saved: {e}")).and_then(|()| {
                rt.stop_autodj();
                updating::relaunch(&done.program).map_err(|e| format!("the new version couldn't be started: {e}"))
            }) {
                Ok(()) => {
                    eprintln!("starting the new version");
                    std::process::exit(0);
                }
                Err(e) => updater.problem(format!("The new version is in place, but {e}. Start MothDMX again to use it.")),
            }
        }
    }
    ui::run(rt, opts)
}
