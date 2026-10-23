//! MothDMX front-end.
//!
//! At the top a menu row and a ribbon of picture buttons, laid out like a Microsoft app (ribbon.rs; its first group
//! switches the screen in the middle), on the left the kinds of lights as picture cards (rail.rs). The Lights screen
//! shows every light as a card (lights.rs: picture glowing in its colour, name, address, brightness); the Fixture
//! control panel is on the right (control.rs: every control for the selected fixtures in one place), and tool windows
//! float over them.

pub mod ai;
mod assets;
mod autodj;
mod bigscreen;
mod control;
mod gobo_ai;
pub mod creator;
mod icons;
mod licences;
mod lights;
mod live;
mod repeat;
mod manage;
mod modern;
mod movement;
mod overrides;
mod rail;
mod ribbon;
pub mod screens;
mod touch;
mod shows;
mod stage;
mod super_overrides;
pub mod theme;
mod titlebar;
mod update;
mod wheels;
mod web_gobos;
mod web_host;
mod widgets;

pub use web_gobos::pictures as gobo_pictures;
pub use web_gobos::{art as web_art, fixture_pictures};
pub use web_host::{host as remote_host, location_names};
mod windows;

use crate::Options;
use assets::Assets;
use eframe::egui::{self, vec2, Align2, Color32, Rect};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{FixtureDef, PatchedFixture};
use mothdmx_core::runtime::Runtime;
use mothdmx_core::show::Show;
use std::path::PathBuf;
use std::time::Duration;
use theme::*;
use widgets::WinState;

/// What the big area in the middle shows: the lights, Live, Shows, the override Buttons, Moves,
/// the Super Overrides or the Auto DJ (sound to light).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum MainView {
    #[default]
    Lights,
    Live,
    Shows,
    Buttons,
    Moves,
    Super,
    AutoDj,
}

#[derive(Default, Clone, Copy)]
pub struct Wins {
    pub sequence: WinState,
    pub cue: WinState,
    pub buttons: WinState,
    pub submaster: WinState,
    pub fog: WinState,
    pub master: WinState,
    pub output: WinState,
    pub groups: WinState,
    pub setup: WinState,
    pub addfix: WinState,
    /// Setup → DMX addresses: the lights as blocks on the DMX line, dragged to new addresses.
    pub dmxmap: WinState,
    pub locations: WinState,
    /// File → Share my setup / Open a shared setup.
    pub share: WinState,
    pub about: WinState,
    pub creator: WinState,
    pub ai: WinState,
    pub stage: WinState,
    /// Update → Check for updates / Update now / Update settings.
    pub update: WinState,
}

pub struct App {
    pub rt: Runtime,
    pub assets: Assets,
    pub library: Vec<FixtureDef>,
    pub fixtures_dir: PathBuf,
    pub w: Wins,
    /// The Fixture control panel on the right.
    pub control: control::ControlState,
    /// "Colours / Gobos of ..." window (opened from the control panel).
    pub wheel_win: Option<wheels::WheelWindow>,
    /// The 3D stage window's camera and mode.
    pub stage: stage::StageWin,
    /// Help → About → Open source licences.
    pub licences: licences::LicencesUi,
    /// The Share my setup window.
    pub share: windows::ShareUi,
    /// The DMX addresses window.
    pub dmx_map: windows::DmxMapUi,
    /// Looking for, fetching and installing new versions (the Update menu and window).
    pub update: update::UpdateUi,
    /// The middle of the window: Lights, Live, Shows or Buttons.
    pub view: MainView,
    /// Setup → Screen, and moving the window onto the screen picked there.
    pub screen: screens::ScreenUi,
    /// Touch mode: one page of big buttons over the whole window.
    pub touch: touch::TouchUi,
    /// The Auto DJ on a big screen: a full-screen show page for people to watch.
    pub big: bigscreen::BigScreen,
    pub live: live::LivePanel,
    pub shows: shows::ShowsPanel,
    pub buttons: overrides::ButtonsPanel,
    pub moves: movement::MovesPanel,
    pub supers: super_overrides::SuperPanel,
    /// Deleting something: the question being asked.
    confirm: Option<manage::Target>,
    /// The physical setup as last written to the location file, and when it last changed (`watch_rig`).
    rig_seen: Option<String>,
    rig_changed: Option<std::time::Instant>,
    /// Edit → Lock fixture places: the pictures on the Lights screen can't be dragged.
    pub lock_places: bool,
    pub status: String,
    pub show_path: PathBuf,
    /// "Autosave location on exit".
    pub autosave: bool,
    pub base_settings: mothdmx_core::show::Settings,
    pub cli: crate::config::CliOverrides,
    /// The port the phone remote / web API listens on (None: switched off or the port was taken).
    pub web_live: Option<u16>,
    /// The first TCP port other programs can drive MothDMX on (None: switched off or taken).
    pub tcp_live: Option<u16>,
    pub st: windows::WindowStates,
    /// Lights being dragged on the Lights screen.
    drag: Option<lights::Drag>,
    /// The box being dragged round lights on the Lights screen to pick them: where it started.
    band: Option<egui::Pos2>,
    /// The Lights screen's places before "Tidy up", for its Undo.
    tidy_undo: Option<Vec<(u32, Option<(f32, f32)>)>>,
    /// The Auto DJ screen (sound to light).
    pub dj: autodj::DjPanel,
    pub creator: creator::Creator,
    /// AI provider settings (Setup → AI Settings).
    pub ai: ai::AiUi,
    /// The Fixture Creator's AI helper chat.
    pub assistant: creator::assistant::Assistant,
    /// The location as last opened or saved (`content_key`), to know whether it has unsaved changes.
    saved_key: String,
    /// `show_path` holds this location (it was opened from or saved to it): only then the rig saves itself into it.
    rig_file: bool,
    /// The location at `show_path` couldn't be opened: it is never saved over.
    loc_broken: bool,
    /// Opening another location (or closing) waits for the answer to "save the changes first?".
    loc_pending: Option<LocSwitch>,
    /// Closing was answered: let it close (and with "Don't save", don't autosave).
    exit_ok: bool,
    discard_on_exit: bool,
    /// Whether the location had unsaved changes, and when that was checked (`unsaved_now`).
    unsaved_seen: Option<(std::time::Instant, bool)>,
    /// The location at `show_path` couldn't be opened: why, and its backup (`broken_question`).
    broken: Option<Broken>,
    /// The status message shown at the bottom of the window (`toast`), and since when.
    toast: Option<(String, std::time::Instant)>,
    toast_seen: String,
}

/// A location that couldn't be opened at start.
pub struct Broken {
    /// What went wrong reading it.
    error: String,
    /// Its last good copy (`show::backup_path`), how long ago that was saved, and how many lights it has.
    backup: Option<(Show, String)>,
    /// The question about it is showing.
    asking: bool,
}

impl Broken {
    fn new(path: &std::path::Path, error: &str) -> Self {
        let bak = mothdmx_core::show::backup_path(path);
        let backup = Show::load(&bak).ok().map(|s| {
            let when = std::fs::metadata(&bak).and_then(|m| m.modified()).ok().map(ago).unwrap_or_default();
            (s, when)
        });
        Self { error: error.to_string(), backup, asking: true }
    }

    /// The reason in plain words: where a damaged file is broken, or that it couldn't be read.
    fn reason(&self) -> String {
        match self.error.split(" at line ").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|n| n.parse::<usize>().ok()) {
            Some(line) => format!("The file is damaged near line {line}, so it can't be read."),
            None => "MothDMX couldn't read the file.".to_string(),
        }
    }
}

/// "2026-10-17 16.57" (UTC), for file names.
fn stamp(t: std::time::SystemTime) -> String {
    let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // days since 1970 to a calendar date (Howard Hinnant's civil_from_days)
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}.{:02}", secs % 86_400 / 3600, secs % 3600 / 60)
}

/// "5 minutes ago", "3 hours ago", "2 days ago".
fn ago(t: std::time::SystemTime) -> String {
    let s = std::time::SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
    let (n, unit) = match s {
        0..=89 => return "just now".into(),
        90..=5399 => ((s + 30) / 60, "minute"),
        5400..=129_599 => ((s + 1800) / 3600, "hour"),
        _ => ((s + 43_200) / 86_400, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// What replaces the open location.
#[derive(Clone)]
pub enum LocSwitch {
    Open(PathBuf),
    /// A setup file someone shared, opened as a new location.
    Shared(PathBuf),
    New,
    Demo,
    Exit,
}

/// A location file in the locations folder that doesn't exist yet: "untitled.json", else "untitled 2.json", ...
fn free_location(stem: &str) -> PathBuf {
    let dir = crate::config::locations_dir();
    (1..)
        .map(|k| if k == 1 { stem.to_string() } else { format!("{stem} {k}") })
        .map(|n| dir.join(format!("{n}.json")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{stem}.json")))
}

pub fn run(rt: Runtime, opts: Options) -> anyhow::Result<()> {
    let pair = |name: &str| {
        let v = std::env::var(name).ok()?;
        let (a, b) = v.split_once(',')?;
        Some([a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?])
    };
    // MOTHDMX_SIZE=w,h sets the window size instead of maximising it (screenshots at a given resolution);
    // MOTHDMX_POS=x,y places the main window (e.g. on a particular monitor)
    let size = pair("MOTHDMX_SIZE");
    let pos = pair("MOTHDMX_POS");
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(size.map_or(START_SIZE, egui::Vec2::from))
        .with_min_inner_size([1024.0, 640.0])
        // the menu row is the title bar (titlebar.rs), with the light / dark switch beside the window buttons
        .with_decorations(false)
        .with_title("MothDMX");
    if let Ok(img) = image::load_from_memory(assets::Art::AppIcon.bytes()) {
        let img = img.to_rgba8();
        let (width, height) = img.dimensions();
        viewport = viewport.with_icon(egui::IconData { rgba: img.into_raw(), width, height });
    }
    let native = eframe::NativeOptions {
        viewport,
        // The app always opens on the primary monitor (eframe centres it there instead of where it was last time)...
        centered: true,
        // ...and maximised. This runs after eframe has applied the saved window state, which would win otherwise
        // (a saved fullscreen would even beat maximised). The screen picked in Setup → Screen wins over the primary one.
        window_builder: Some(Box::new(move |vb| {
            let vb = vb.with_fullscreen(false);
            let vb = match size {
                Some(s) => vb.with_inner_size(s).with_maximized(false),
                None => match screens::start_place() {
                    Some((size, at)) => vb.with_inner_size(size).with_position(at).with_maximized(true),
                    None => on_primary(vb).with_maximized(true),
                },
            };
            match pos {
                Some(p) => vb.with_position(p),
                None => vb,
            }
        })),
        ..Default::default()
    };
    eframe::run_native(
        "MothDMX",
        native,
        Box::new(move |cc| {
            // MOTHDMX_THEME=light|dark|auto|show for one run (screenshots), else the last choice
            let mode = match std::env::var("MOTHDMX_THEME").as_deref() {
                Ok("light") => theme::Mode::Light,
                Ok("dark") => theme::Mode::Dark,
                Ok("auto") => theme::Mode::Auto,
                Ok("show") => theme::Mode::Show,
                _ => crate::config::AppConfig::load().theme_mode(),
            };
            theme::set_mode(&cc.egui_ctx, mode);
            theme::install(&cc.egui_ctx);
            Ok(Box::new(App::new(rt, &opts, &cc.egui_ctx)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

/// The window size before it's maximised (what Restore goes back to).
const START_SIZE: egui::Vec2 = egui::vec2(1400.0, 900.0);

/// eframe centres the window on the primary monitor at the size it had last time: a big window from a larger
/// monitor then starts with its corner on the monitor next to the primary one, and Windows maximises it on the
/// monitor holding most of it. Take the primary monitor's size back out of eframe's centring
/// (position = (monitor - size) / 2) and centre a window that fits on it instead.
fn on_primary(vb: egui::ViewportBuilder) -> egui::ViewportBuilder {
    let (Some(pos), Some(size)) = (vb.position, vb.inner_size) else { return vb };
    let screen = pos.to_vec2() * 2.0 + size;
    if screen.x < 320.0 || screen.y < 240.0 {
        return vb; // no monitor was found to centre on
    }
    let fit = START_SIZE.min(screen * 0.9);
    vb.with_inner_size(fit).with_position(((screen - fit) / 2.0).to_pos2())
}

/// Custom fixtures (My_Custom_Fixtures) first, then the fixture library.
pub(crate) fn load_library(fixtures_dir: &std::path::Path) -> Vec<FixtureDef> {
    let mut lib = mothdmx_core::custom::load_dir(&crate::config::data_dir().join(mothdmx_core::custom::FOLDER));
    lib.extend(mothdmx_core::fxt::load_dir(fixtures_dir).0);
    lib
}

impl App {
    fn new(rt: Runtime, opts: &Options, ctx: &egui::Context) -> Self {
        let library = load_library(&opts.fixtures_dir);
        let root = opts.fixtures_dir.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
        // Locations live in a fixed folder so saving and reopening work however the app is started.
        let show_path = opts.show.clone().unwrap_or_else(|| {
            crate::config::locations_dir().join(if opts.demo { "demo.json" } else { "default.json" })
        });
        let (autosave, ai_settings) = {
            let e = rt.engine.lock().unwrap();
            (e.show.settings.autosave_on_exit, e.show.ai.clone().unwrap_or_default())
        };
        let nb = rt.engine.lock().unwrap().show.buttons.len();
        let mut st = windows::WindowStates::default();
        st.flash_held = vec![false; nb];
        let mut w = Wins::default();
        // MOTHDMX_OPEN=cue,lamp,... opens tool windows at start-up (handy for kiosks and screenshots)
        let mut ctl = control::ControlState::default();
        let mut open_assistant = false;
        let mut screen_page = false;
        let mut ai_log = false;
        let mut touch_on = crate::config::AppConfig::load().touch == Some(true);
        let mut big_on = false;
        let mut licences_on = false;
        for name in std::env::var("MOTHDMX_OPEN").unwrap_or_default().split(',') {
            let st = match name.trim() {
                "sequence" => &mut w.sequence,
                "cue" => &mut w.cue,
                "buttons" => &mut w.buttons,
                "submaster" => &mut w.submaster,
                "fog" => &mut w.fog,
                "master" => &mut w.master,
                "output" => &mut w.output,
                "groups" => &mut w.groups,
                "setup" => &mut w.setup,
                "locations" => &mut w.locations,
                "share" | "shared" => &mut w.share,
                "about" => &mut w.about,
                "addfix" => &mut w.addfix,
                "dmxmap" => &mut w.dmxmap,
                "creator" => &mut w.creator,
                "ai" => &mut w.ai,
                "stage" => &mut w.stage,
                "update" => &mut w.update,
                "assistant" => {
                    w.creator.open = true;
                    open_assistant = true;
                    continue;
                }
                "control" => {
                    ctl.open = true;
                    continue;
                }
                "panel" => {
                    ctl.show_section(control::Section::Channels);
                    continue;
                }
                "touch" => {
                    touch_on = true;
                    continue;
                }
                "bigscreen" => {
                    big_on = true;
                    continue;
                }
                "licences" => {
                    licences_on = true;
                    continue;
                }
                // Setup at its Screen page
                "screen" => {
                    screen_page = true;
                    &mut w.setup
                }
                "ailog" => {
                    ai_log = true;
                    &mut w.ai
                }
                _ => continue,
            };
            st.open = true;
        }
        let mut app = Self {
            rt,
            assets: Assets::new(root),
            library,
            fixtures_dir: opts.fixtures_dir.clone(),
            w,
            control: ctl,
            wheel_win: None,
            stage: stage::StageWin::default(),
            licences: licences::LicencesUi::new(licences_on),
            share: {
                let mut share = windows::ShareUi::default();
                // MOTHDMX_OPEN=shared: on "Open one I was given"
                share.open_on(std::env::var("MOTHDMX_OPEN").unwrap_or_default().split(',').any(|n| n.trim() == "shared"));
                share
            },
            dmx_map: windows::DmxMapUi::default(),
            update: update::UpdateUi::new(mothdmx_core::update::updater().cloned().unwrap_or_else(crate::updating::start), ctx),
            // MOTHDMX_VIEW=live|shows|buttons opens that tab (screenshots)
            view: match std::env::var("MOTHDMX_VIEW").unwrap_or_default().as_str() {
                "live" => MainView::Live,
                "shows" => MainView::Shows,
                "buttons" => MainView::Buttons,
                "moves" => MainView::Moves,
                "super" => MainView::Super,
                "autodj" => MainView::AutoDj,
                _ => MainView::Lights,
            },
            live: live::LivePanel::default(),
            shows: shows::ShowsPanel::default(),
            buttons: overrides::ButtonsPanel::default(),
            moves: movement::MovesPanel::default(),
            supers: super_overrides::SuperPanel::default(),
            confirm: None,
            rig_seen: None,
            rig_changed: None,
            lock_places: false,
            status: String::new(),
            show_path,
            autosave,
            base_settings: opts.base_settings.clone(),
            cli: opts.cli,
            web_live: opts.web_live,
            tcp_live: opts.tcp_live,
            st,
            drag: None,
            band: None,
            tidy_undo: None,
            dj: autodj::DjPanel::default(),
            creator: creator::Creator::default(),
            ai: ai::AiUi::new(ai_settings),
            assistant: creator::assistant::Assistant::new(open_assistant),
            saved_key: String::new(),
            screen: Default::default(),
            touch: touch::TouchUi::new(touch_on),
            big: bigscreen::BigScreen::new(big_on),
            rig_file: false,
            loc_broken: false,
            loc_pending: None,
            exit_ok: false,
            discard_on_exit: false,
            unsaved_seen: None,
            broken: None,
            toast: None,
            toast_seen: String::new(),
        };
        if screen_page {
            app.st.setup_section = 3;
        }
        app.ai.log = ai_log;
        app.loc_broken = opts.load_error.is_some();
        app.rig_file = !app.loc_broken && opts.show.as_ref().is_some_and(|p| p.exists());
        if let Some(err) = &opts.load_error {
            app.broken = Some(Broken::new(&app.show_path, err));
            app.status = format!("Could not open {}: {err}. It is left as it is; this empty location isn't saved over it.", app.show_path.display());
            // the question says it; no toast as well
            app.toast_seen = app.status.clone();
        }
        app.saved_key = app.content_key();
        if app.rt.engine.lock().unwrap().show.autodj.start_with_app && !app.loc_broken {
            app.start_autodj();
        }
        if opts.updated {
            app.status = format!("MothDMX is updated: this is {}.", crate::updating::version_words());
        }
        if opts.migrate_settings {
            // settings from mothdmx.json (old versions) now belong to the location
            match app.persist_settings() {
                Ok(()) => {
                    if let Err(e) = crate::config::AppConfig::clear_legacy() {
                        app.status = e;
                    }
                }
                Err(e) => app.status = e,
            }
        }
        app
    }

    /// Closing for an update: start the new version, which waits for this one to close.
    fn start_new_version(&mut self) {
        if let Some(exe) = self.update.restart.take() {
            if let Err(e) = crate::updating::relaunch(&exe) {
                eprintln!("could not start the new version {}: {e}", exe.display());
            }
        }
    }

    /// Folder holding fixtures made with the Fixture Creator.
    pub fn custom_dir(&self) -> PathBuf {
        crate::config::data_dir().join(mothdmx_core::custom::FOLDER)
    }

    /// A fixture type of the open location changed (control panel): save it in My_Custom_Fixtures too when it came
    /// from there, so fixtures added later get the change. Says what happened under the range check.
    pub fn save_custom_def(&mut self, di: usize) {
        let def = self.rt.engine.lock().unwrap().show.library.get(di).cloned();
        let custom_dir = self.custom_dir();
        let (text, warn) = match def.filter(|d| mothdmx_core::custom::is_custom(d, &custom_dir)) {
            Some(d) => match mothdmx_core::custom::update(&custom_dir, &d, |f| {
                f.pan_range = d.pan_range;
                f.tilt_range = d.tilt_range;
            }) {
                Ok(_) => {
                    self.reload_library();
                    ("Saved for this location and in My_Custom_Fixtures.".to_string(), false)
                }
                Err(e) => (format!("Changed for this location, but not saved in My_Custom_Fixtures: {e}"), true),
            },
            None => ("Changed for this location. Save the location to keep it.".to_string(), false),
        };
        self.control.range_saved = Some((text, warn));
    }

    /// Where the lights are (place in the room and on the Lights screen, front, hanging, keep-out areas, the room) is saved into the location file soon
    /// after it changes, whatever else is unsaved (`Show::save_rig_into`), so it is never lost by opening the
    /// location again or closing the app some other way.
    fn watch_rig(&mut self, ctx: &egui::Context) {
        if !self.rig_file || self.loc_broken {
            // a new location, the demo, or one that couldn't be opened: nothing to write into
            return;
        }
        let key = self.rt.engine.lock().unwrap().show.rig_key();
        let Some(seen) = &self.rig_seen else {
            // just opened: this is what the file has
            self.rig_seen = Some(key);
            return;
        };
        if *seen == key {
            self.rig_changed = None;
            return;
        }
        let since = *self.rig_changed.get_or_insert_with(std::time::Instant::now);
        // wait until the mouse is let go and things settle
        if ctx.input(|i| i.pointer.any_down()) || since.elapsed() < Duration::from_millis(600) {
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        }
        let show = self.show_to_save();
        match show.save_rig_into(&self.show_path) {
            Ok(_) => {}
            Err(e) => self.status = format!("Could not save where the lights are: {e}"),
        }
        self.rig_seen = Some(key);
        self.rig_changed = None;
    }

    /// Put the scene asked for (`WindowStates::seq_open`) in "Save this look", asking first when the scene there has
    /// changes that aren't saved.
    fn switch_scenes(&mut self, ctx: &egui::Context) {
        windows::follow_saved(&self.rt.engine.lock().unwrap(), &mut self.st);
        if let Some(to) = self.st.seq_open.take() {
            let unsaved = windows::unsaved(&self.rt.engine.lock().unwrap(), &self.st);
            if unsaved && to.is_some() && to == self.st.seq_index {
                // already being edited: keep its changes
                let name = self.st.seq.name.clone();
                self.control.editing_scene(&name);
            } else if unsaved {
                self.st.seq_asking = Some(to);
            } else {
                self.open_scene(to);
            }
        }
        let Some(to) = self.st.seq_asking else { return };
        let name = match self.st.seq.name.trim() {
            "" => "the new scene".to_string(),
            n => format!("\"{n}\""),
        };
        let mut answer = None;
        let resp = egui::Modal::new(egui::Id::new("scene-unsaved")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
            ui.label(egui::RichText::new(format!("Save the changes to {name} first?")).font(bold(16.0)).color(ink()));
            modern::hint(ui, "You changed it in \"Save this look\" since it was last saved. If you don't save, those changes are lost.");
            ui.horizontal(|ui| {
                let save = egui::Button::new(egui::RichText::new("Save").color(Color32::WHITE).strong()).fill(modern::ACCENT).min_size(egui::vec2(90.0, 30.0));
                if ui.add(save).clicked() {
                    answer = Some(Some(true));
                }
                if ui.add(egui::Button::new("Don't save").min_size(egui::vec2(90.0, 30.0))).clicked() {
                    answer = Some(Some(false));
                }
                if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(90.0, 30.0))).clicked() {
                    answer = Some(None);
                }
            });
        });
        if resp.should_close() && answer.is_none() {
            answer = Some(None);
        }
        let Some(answer) = answer else { return };
        self.st.seq_asking = None;
        match answer {
            Some(save) => {
                if save {
                    let mut e = self.rt.engine.lock().unwrap();
                    windows::keep_changes(&e, &mut self.st);
                    if self.st.seq.name.trim().is_empty() {
                        self.st.seq.name = e.show.free_scene_name("Scene");
                    }
                    windows::upsert_seq(&mut e, &mut self.st);
                }
                self.open_scene(to);
            }
            None => {}
        }
    }

    /// Put scene `to` (None = a new, empty one) in "Save this look"; a saved scene is shown on the lights.
    fn open_scene(&mut self, to: Option<usize>) {
        let mut e = self.rt.engine.lock().unwrap();
        match to {
            Some(q) => {
                let Some(seq) = e.show.sequences.get(q).cloned() else { return };
                // a shape running live would move the scene's lights: stop it without putting them back, so the
                // scene shows as it was recorded
                self.st.shape_on = false;
                self.st.shape_runs.clear();
                self.st.seq = seq.clone();
                self.st.seq_index = Some(q);
                self.st.seq_step = 0;
                self.st.seq_saved = Some(seq.clone());
                self.st.seq_trying = false;
                windows::load_step(&mut e, &mut self.st);
                self.control.editing_scene(&seq.name);
            }
            None => {
                windows::end_try(&mut e, &mut self.st);
                self.st.forget_scene();
                self.control.say("New scene: set up a look, then press \"Add as new step\".", false);
            }
        }
    }

    /// Do what the right-click menus asked (`manage`), and ask before deleting.
    fn handle_manage(&mut self, ctx: &egui::Context) {
        use manage::{Act, Target};
        use mothdmx_core::moves::PatternRef;
        for act in manage::take(ctx) {
            let e = self.rt.engine.lock().unwrap();
            match act {
                Act::EditScene(q) => self.st.seq_open = Some(Some(q)),
                Act::EditShow(i) => {
                    self.view = MainView::Shows;
                    self.shows.current = i;
                }
                Act::UsePattern(r) => {
                    self.st.shape = r;
                    self.view = MainView::Moves;
                }
                Act::EditPattern(r) => {
                    self.view = MainView::Moves;
                    match r {
                        PatternRef::Builtin(i) => {
                            let name = format!("My {}", mothdmx_core::moves::BUILTINS.get(i).map(|b| b.0).unwrap_or("pattern"));
                            self.moves.edit_pattern(&name, manage::builtin_points(i), true, false, None);
                        }
                        PatternRef::Custom(k) => {
                            if let Some(p) = e.show.patterns.get(k) {
                                self.moves.edit_pattern(&p.name, p.points.clone(), p.closed, p.smooth, Some(k));
                            }
                        }
                    }
                }
                Act::EditButton(i) => {
                    self.view = MainView::Buttons;
                    self.buttons.editing = true;
                    self.buttons.picked = Some(i);
                    self.buttons.page = i / overrides::PER_PAGE;
                }
                Act::Delete(t) => self.confirm = Some(t),
            }
        }
        let Some(t) = self.confirm else { return };
        let answer = {
            let e = self.rt.engine.lock().unwrap();
            manage::confirm(ctx, &e, t)
        };
        match answer {
            Some(true) => {
                self.confirm = None;
                let mut e = self.rt.engine.lock().unwrap();
                match t {
                    Target::Scene(q) => {
                        e.remove_scene(q);
                        windows::scene_removed(&mut self.st, q);
                    }
                    Target::Show(i) => {
                        e.remove_show(i);
                        self.shows.show_removed(i, e.show.timelines.len());
                    }
                    Target::Pattern(k) => {
                        if k < e.show.patterns.len() {
                            e.show.patterns.remove(k);
                        }
                        self.moves.pattern_removed(k);
                        self.st.shape = match self.st.shape {
                            PatternRef::Custom(j) if j == k => PatternRef::Builtin(1),
                            PatternRef::Custom(j) if j > k => PatternRef::Custom(j - 1),
                            other => other,
                        };
                    }
                    Target::Button(i) => {
                        let own = e.show.buttons.get(i).and_then(|b| b.sequence).filter(|&q| {
                            e.show.sequences.get(q).is_some_and(|s| s.name.starts_with(&format!("Button {}:", i + 1))) && e.show.scene_uses(q).buttons.len() == 1
                        });
                        if let Some(b) = e.show.buttons.get_mut(i) {
                            *b = mothdmx_core::sequence::OverrideButton::default();
                        }
                        if let Some(x) = e.buttons.get_mut(i) {
                            x.active = false;
                        }
                        if let Some(q) = own {
                            e.remove_scene(q);
                            windows::scene_removed(&mut self.st, q);
                        }
                    }
                }
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }

    /// Re-read the fixture library (after the Fixture Creator saved a fixture).
    pub fn reload_library(&mut self) {
        self.library = load_library(&self.fixtures_dir);
    }

    // ------------------------------------------------------------- menus

    /// File, Setup, Edit, Lights, Window, Update and Help, in the menu row (`ribbon::show`).
    fn menus(&mut self, ui: &mut egui::Ui) {
        use assets::Art;
        use ribbon::{art_check, art_item, check, item};
        ui.menu_button("File", |ui| {
            ribbon::menu_style(ui);
            if item(ui, "New Location").clicked() {
                self.request_location(LocSwitch::New);
                ui.close_menu();
            }
            ui.separator();
            if art_item(ui, &mut self.assets, Art::RibbonOpen, "Open Location…").clicked() {
                self.st.loc_save = false;
                self.w.locations.open = true;
                ui.close_menu();
            }
            if art_item(ui, &mut self.assets, Art::RibbonSave, "Save Location").clicked() {
                self.save_show();
                self.unsaved_seen = None;
                ui.close_menu();
            }
            if item(ui, "Save Location as…").clicked() {
                self.st.loc_save = true;
                self.w.locations.open = true;
                ui.close_menu();
            }
            ui.separator();
            if art_item(ui, &mut self.assets, Art::Location, "Share my setup…").clicked() {
                self.share.open_on(false);
                self.w.share.open = true;
                ui.close_menu();
            }
            if item(ui, "Open a shared setup…").clicked() {
                self.share.open_on(true);
                self.w.share.open = true;
                ui.close_menu();
            }
            ui.separator();
            if art_item(ui, &mut self.assets, Art::RibbonLights, "Load demo rig").clicked() {
                self.request_location(LocSwitch::Demo);
                ui.close_menu();
            }
            ui.separator();
            if check(ui, self.autosave, "Autosave location on exit").clicked() {
                self.autosave = !self.autosave;
                self.rt.engine.lock().unwrap().show.settings.autosave_on_exit = self.autosave;
                if let Err(e) = self.persist_settings() {
                    self.status = e;
                }
            }
            ui.separator();
            if item(ui, "Exit").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        // everything set up once: the lights, how MothDMX reaches them and other programs, the AI
        ui.menu_button("Setup", |ui| {
            ribbon::menu_style(ui);
            if art_item(ui, &mut self.assets, Art::AddLights, "Add/Remove fixtures…").clicked() {
                self.w.addfix.open = true;
                ui.close_menu();
            }
            if item(ui, "DMX addresses: drag lights to new addresses…").clicked() {
                self.w.dmxmap.open = true;
                ui.close_menu();
            }
            if art_item(ui, &mut self.assets, Art::MakeFixture, "Fixture Creator…").clicked() {
                self.w.creator.open = true;
                ui.close_menu();
            }
            ui.separator();
            let pages: [(Option<Art>, &str, usize); 4] = [
                (Some(Art::IfaceUsb), "DMX interface…", 0),
                (Some(Art::Remote), "Remote control: phone, web API, other programs…", 1),
                (None, "Preferences…", 2),
                (None, "Screen: where MothDMX opens…", 3),
            ];
            for (art, name, page) in pages {
                let clicked = match art {
                    Some(art) => art_item(ui, &mut self.assets, art, name).clicked(),
                    None => item(ui, name).clicked(),
                };
                if clicked {
                    self.st.setup_section = page;
                    self.w.setup.open = true;
                    ui.close_menu();
                }
            }
            ui.separator();
            if art_item(ui, &mut self.assets, Art::AiConnect, "AI Settings…").clicked() {
                self.w.ai.open = true;
                ui.close_menu();
            }
            if art_item(ui, &mut self.assets, Art::AiHelper, "Fixture Creator with AI helper…").clicked() {
                self.w.creator.open = true;
                self.assistant.open = true;
                ui.close_menu();
            }
            let s = &self.ai.settings;
            ribbon::note(ui, &if s.ready() { format!("AI: {}", s.summary()) } else { "AI is not set up yet".into() });
        });
        // what the lights are sent, for every light
        ui.menu_button("Edit", |ui| {
            ribbon::menu_style(ui);
            if item(ui, "Let go of every value I set").on_hover_text("Every light goes back to what the scenes, shows and defaults say").clicked() {
                self.rt.engine.lock().unwrap().release_all();
                ui.close_menu();
            }
            let frozen = self.rt.engine.lock().unwrap().freeze;
            if art_check(ui, &mut self.assets, Art::RibbonFreeze, frozen, "Freeze output").on_hover_text("Hold the output as it is now; nothing changes until you click again").clicked() {
                let mut e = self.rt.engine.lock().unwrap();
                e.freeze = !e.freeze;
                ui.close_menu();
            }
            ui.separator();
            if art_item(ui, &mut self.assets, Art::RibbonFavorite, "Save as favorite").on_hover_text("Keep what the lights show now: the Favourite button puts it out again").clicked() {
                let mut e = self.rt.engine.lock().unwrap();
                let snap = e.output().to_vec();
                e.show.favorite = Some(snap);
                ui.close_menu();
            }
            if item(ui, "Save as startup values").on_hover_text("What you set on the lights becomes what they show when nothing plays").clicked() {
                let mut e = self.rt.engine.lock().unwrap();
                let prog: Vec<(usize, u8)> = e.programmer.iter().map(|(k, v)| (*k, *v)).collect();
                let patch = e.show.patch.clone();
                for f in &patch {
                    let n = e.show.library[f.def].channel_count();
                    for c in 0..n {
                        if let Some((_, v)) = prog.iter().find(|(s, _)| *s == f.slot(c)) {
                            e.show.library[f.def].channels[c].default = *v;
                        }
                    }
                }
                ui.close_menu();
            }
            ui.separator();
            if check(ui, self.lock_places, "Lock fixture places")
                .on_hover_text("Stop the fixture pictures on the Lights screen moving when you drag them")
                .clicked()
            {
                self.lock_places = !self.lock_places;
                ui.close_menu();
            }
            if item(ui, "Rearrange all").on_hover_text("Put every light on the Lights screen back in tidy rows").clicked() {
                for f in self.rt.engine.lock().unwrap().show.patch.iter_mut() {
                    f.pos = None;
                }
                ui.close_menu();
            }
        });
        // the picked lights (the same menu as a right-click on them)
        ui.menu_button("Lights", |ui| {
            ribbon::menu_style(ui);
            let has_sel = !self.rt.engine.lock().unwrap().selected.is_empty();
            if !has_sel {
                ribbon::note(ui, "Pick lights first: these change the picked ones");
            }
            ui.add_enabled_ui(has_sel, |ui| self.fixture_menu(ui));
        });
        ui.menu_button("Window", |ui| {
            ribbon::menu_style(ui);
            // wide enough that the sub-menus' titles stay on one line (egui wraps them to the menu's width)
            ui.set_min_width(250.0);
            if art_check(ui, &mut self.assets, Art::RibbonControl, self.control.open, "Fixture control panel").clicked() {
                self.control.open = !self.control.open;
                ui.close_menu();
            }
            ui.menu_button("Open the control panel at", |ui| {
                ribbon::menu_style(ui);
                for sec in control::Section::ALL {
                    if ribbon::icon_item(ui, sec.icon(), sec.menu_name()).clicked() {
                        self.control.show_section(sec);
                        ui.close_menu();
                    }
                }
            });
            ui.separator();
            let items: [(Art, &str, fn(&mut Wins) -> &mut WinState); 9] = [
                (Art::RibbonStage, "3D stage", |w| &mut w.stage),
                (Art::RibbonCue, "Create sequence", |w| &mut w.sequence),
                (Art::RibbonCue, "Cue", |w| &mut w.cue),
                (Art::RibbonGroups, "Groups", |w| &mut w.groups),
                (Art::RibbonButtons, "Override buttons", |w| &mut w.buttons),
                (Art::RibbonSubmaster, "Submasters", |w| &mut w.submaster),
                (Art::RibbonMaster, "Master intensity", |w| &mut w.master),
                (Art::RibbonOutput, "Output", |w| &mut w.output),
                (Art::QuickFog, "Fog", |w| &mut w.fog),
            ];
            for (art, name, f) in items {
                let on = f(&mut self.w).open;
                if art_check(ui, &mut self.assets, art, on, name).clicked() {
                    f(&mut self.w).open = true;
                    ui.close_menu();
                }
            }
            ui.separator();
            let slim = ribbon::is_slim(ui.ctx(), ribbon::MAIN);
            if check(ui, slim, "Slim ribbon (Ctrl+F1)").on_hover_text("One line of small buttons at the top, more room for the screens").clicked() {
                ribbon::set_slim(ui.ctx(), ribbon::MAIN, !slim);
                ui.close_menu();
            }
            if check(ui, self.touch.on, "Touch mode (big buttons)").on_hover_text("For a touchscreen next to your decks. Hold \"Leave touch mode\" or press Esc to come back.").clicked() {
                self.touch.on = true;
                ui.close_menu();
            }
            if item(ui, "Auto DJ on a big screen").on_hover_text("A full-screen show page for a TV or a wall: the 3D stage filmed from moving angles, the music and what the Auto DJ does. Esc comes back.").clicked() {
                self.big.open();
                ui.close_menu();
            }
            if item(ui, "Auto DJ big screen in a web browser")
                .on_hover_text("The same big screen in this computer's web browser: for a TV with a browser, or a second screen")
                .clicked()
            {
                bigscreen::open_in_browser(self, ui.ctx());
                ui.close_menu();
            }
            ui.menu_button("Light, dark or show mode", |ui| {
                ribbon::menu_style(ui);
                if let Some(m) = titlebar::theme_choices(ui) {
                    self.set_theme(ui.ctx(), m);
                    ui.close_menu();
                }
            });
            ui.separator();
            if item(ui, "Reset windows positions").clicked() {
                ui.ctx().memory_mut(|m| m.reset_areas());
                ui.close_menu();
            }
        });
        update::menu(self, ui);
        ui.menu_button("Help", |ui| {
            ribbon::menu_style(ui);
            if art_item(ui, &mut self.assets, Art::AppIcon, "About").clicked() {
                self.w.about.open = true;
                ui.close_menu();
            }
            if item(ui, "Get help on Discord").on_hover_text("Opens the MothDMX community on Discord in your browser").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(windows::about::DISCORD));
                ui.close_menu();
            }
            if item(ui, "Open source licences").clicked() {
                self.st.licences = true;
                ui.close_menu();
            }
        });
    }

    /// The Lights menu for the selected fixtures (also the right-click menu on the lights and the rail).
    fn fixture_menu(&mut self, ui: &mut egui::Ui) {
        use ribbon::{check, item};
        ribbon::menu_style(ui);
        let mut e = self.rt.engine.lock().unwrap();
        let picked: Vec<u32> = e.selected.iter().copied().collect();
        let (label, tip) = if picked.len() > 1 {
            (format!("Add another of each ({})", picked.len()), "One more light like each picked one, at the next free DMX addresses")
        } else {
            ("Add another".to_string(), "One more light like this one, at the next free DMX address")
        };
        if !picked.is_empty() && item(ui, &label).on_hover_text(tip).clicked() {
            let mut added = Vec::new();
            let mut problem = None;
            for id in picked {
                match e.show.add_another(id) {
                    Ok(n) => added.push(n),
                    Err(m) => problem = Some(m),
                }
            }
            let at: Vec<(String, u16)> = added.iter().filter_map(|id| e.show.fixture(*id)).map(|f| (f.label.clone(), f.address)).collect();
            let named = at.iter().map(|(l, a)| format!("{l} at DMX {a}")).collect::<Vec<_>>().join(", ");
            self.status = match (at.as_slice(), problem) {
                ([], Some(m)) => m,
                (_, Some(m)) => format!("Added {named}. {m}"),
                ([(_, a)], None) => format!("Added {named}. Set the new light's DMX address to {a} on the light itself."),
                _ => format!("Added {named}. Set each new light's DMX address on the light itself."),
            };
            if !added.is_empty() {
                e.selected = added.into_iter().collect();
            }
            ui.close_menu();
        }
        ui.separator();
        if item(ui, "Locate selected fixtures").on_hover_text("Point them straight ahead at full white, to find them in the room").clicked() {
            e.locate_selected();
            ui.close_menu();
        }
        ui.separator();
        if item(ui, "Copy channel values").clicked() {
            if let Some(id) = e.selected.iter().next().copied() {
                let f = e.show.fixture(id).cloned().unwrap();
                let n = e.show.def_of(&f).channel_count();
                self.st.clipboard = (0..n).map(|c| e.output()[f.slot(c)]).collect();
            }
            ui.close_menu();
        }
        if item(ui, "Paste channel values").clicked() {
            let ids: Vec<u32> = e.selected.iter().copied().collect();
            let vals: Vec<(usize, u8)> = self.st.clipboard.iter().copied().enumerate().collect();
            for id in ids {
                e.set_channels(id, &vals);
            }
            ui.close_menu();
        }
        ui.separator();
        let sel: Vec<u32> = e.selected.iter().copied().collect();
        let all = |e: &Engine, f: fn(&PatchedFixture) -> bool| sel.iter().filter_map(|id| e.show.fixture(*id)).all(f);
        let toggles: [(&str, fn(&PatchedFixture) -> bool, fn(&mut PatchedFixture)); 7] = [
            ("Inverse Pan", |f| f.options.invert_pan, |f| f.options.invert_pan = !f.options.invert_pan),
            ("Inverse Tilt", |f| f.options.invert_tilt, |f| f.options.invert_tilt = !f.options.invert_tilt),
            ("Swap Pan/Tilt", |f| f.options.swap_pan_tilt, |f| f.options.swap_pan_tilt = !f.options.swap_pan_tilt),
            ("Ignore blackout", |f| f.options.ignore_blackout, |f| f.options.ignore_blackout = !f.options.ignore_blackout),
            ("Ignore master intensity", |f| f.options.ignore_master, |f| f.options.ignore_master = !f.options.ignore_master),
            ("Disable fixture", |f| f.options.disabled, |f| f.options.disabled = !f.options.disabled),
            ("Remove fixture from playback", |f| f.options.no_playback, |f| f.options.no_playback = !f.options.no_playback),
        ];
        for (name, get, flip) in toggles {
            let on = !sel.is_empty() && all(&e, get);
            if check(ui, on, name).clicked() {
                for f in e.show.patch.iter_mut().filter(|f| sel.contains(&f.id)) {
                    flip(f);
                }
                ui.close_menu();
            }
        }
        if item(ui, "Release override settings").clicked() {
            windows::undo_selected(&mut e, &mut self.st);
            ui.close_menu();
        }
        // "react to sound": taking part in the Auto DJ (sound to light)
        let left_out = |e: &Engine, id: u32| e.show.autodj.roles.get(&id) == Some(&mothdmx_core::autodj::Role::Out);
        let dj_on = !sel.is_empty() && sel.iter().all(|id| !left_out(&e, *id));
        if check(ui, dj_on, "Take part in the Auto DJ").on_hover_text("The Auto DJ (sound to light) plays its show on this light").clicked() {
            for id in &sel {
                if dj_on {
                    e.show.autodj.roles.insert(*id, mothdmx_core::autodj::Role::Out);
                } else if left_out(&e, *id) {
                    e.show.autodj.roles.remove(id);
                }
            }
            ui.close_menu();
        }
        drop(e);
        ui.separator();
        if item(ui, "Change patch startaddress").clicked() {
            self.w.addfix.open = true;
            ui.close_menu();
        }
        if item(ui, "Show it on the DMX line…").clicked() {
            self.dmx_map.pick(sel.first().copied());
            self.w.dmxmap.open = true;
            ui.close_menu();
        }
    }

    /// The engine works with the AI settings as the AI window has them now (the Auto DJ's song watcher and the web
    /// remote read them there). AI settings aren't part of the location's unsaved changes.
    fn sync_ai(&mut self) {
        let mut e = self.rt.engine.lock().unwrap();
        if e.show.ai.as_ref() != Some(&self.ai.settings) {
            e.show.ai = Some(self.ai.settings.clone());
        }
    }

    /// Start the Auto DJ (sound to light): it listens and plays; when it can't listen it says why.
    pub fn start_autodj(&mut self) {
        self.dj.error = self.rt.start_autodj().err();
    }

    pub fn stop_autodj(&mut self) {
        self.rt.stop_autodj();
        self.dj.error = None;
    }

    /// The location as it should be written: settings without this run's command-line flags, plus AI.
    fn show_to_save(&self) -> Show {
        let e = self.rt.engine.lock().unwrap();
        let mut show = e.show.clone();
        show.settings = crate::config::persistable(&e.show.settings, &self.base_settings, &self.cli);
        show.ai = Some(self.ai.settings.clone());
        show
    }

    /// Remember the current location for the next start.
    fn remember_location(&self) -> Result<(), String> {
        let path = self.show_path.clone();
        crate::config::AppConfig::update(|c| c.last_location = Some(path))
    }

    /// Save the location into `show_path`. False (and the reason in the status line) when it couldn't.
    pub fn save_show(&mut self) -> bool {
        if self.loc_broken {
            self.status = format!(
                "{} couldn't be opened, so it isn't saved over. Use File → Save Location as… to save under another name.",
                self.show_path.display()
            );
            return false;
        }
        let (status, ok) = match self.show_to_save().save(&self.show_path) {
            Ok(()) => match self.remember_location() {
                Ok(()) => (format!("Saved {}", self.show_path.display()), true),
                Err(e) => (e, true),
            },
            Err(e) => (format!("Save failed: {e}"), false),
        };
        self.status = status;
        if ok {
            self.rig_file = true;
            self.saved_key = self.content_key();
        }
        ok
    }

    /// "Save Location as": save into `path`; the location stays where it was when that fails.
    pub fn save_show_as(&mut self, path: PathBuf) {
        let (old, broken) = (std::mem::replace(&mut self.show_path, path), self.loc_broken);
        self.loc_broken = false;
        if !self.save_show() {
            self.show_path = old;
            self.loc_broken = broken;
        }
    }

    /// The location's content to compare with what was opened or saved: without settings and AI (they are saved
    /// when they change) and, when the rig saves itself into this file, without where the lights are.
    fn content_key(&self) -> String {
        let mut s = self.rt.engine.lock().unwrap().show.clone();
        s.settings = Default::default();
        s.ai = None;
        // the Buttons tab adds empty pages: not a change
        while s.buttons.last().is_some_and(|b| *b == mothdmx_core::sequence::OverrideButton::default()) {
            s.buttons.pop();
        }
        if self.rig_file {
            for f in &mut s.patch {
                f.mount = Default::default();
                f.keep_out.clear();
                f.pos = None;
            }
            s.stage = Default::default();
            // what the Auto DJ learned saves itself with the rig
            s.autodj.taste = Default::default();
            s.autodj.memory = Default::default();
        }
        serde_json::to_string(&s).unwrap_or_default()
    }

    /// The location has changes that aren't saved (or the scene in "Save this look" has).
    fn location_unsaved(&self) -> (bool, bool) {
        let draft = windows::unsaved(&self.rt.engine.lock().unwrap(), &self.st);
        (self.saved_key != self.content_key(), draft)
    }

    /// `location_unsaved` for the menu row, worked out at most once a second (it serialises the whole show).
    fn unsaved_now(&mut self) -> bool {
        let now = std::time::Instant::now();
        match self.unsaved_seen {
            Some((t, v)) if now.duration_since(t) < Duration::from_secs(1) => v,
            _ => {
                let (loc, draft) = self.location_unsaved();
                self.unsaved_seen = Some((now, loc || draft));
                loc || draft
            }
        }
    }

    /// Open another location, start a new one, load the demo or close: first save or ask when there are unsaved
    /// changes (with "Autosave location on exit" on, the location is saved without asking).
    pub fn request_location(&mut self, to: LocSwitch) {
        let (loc, draft) = self.location_unsaved();
        if self.loc_broken || (!loc && !draft) {
            return self.switch_location(to);
        }
        if !draft && self.autosave {
            if matches!(to, LocSwitch::Exit) || self.save_show() {
                self.switch_location(to);
            }
            return;
        }
        self.loc_pending = Some(to);
    }

    fn switch_location(&mut self, to: LocSwitch) {
        match to {
            LocSwitch::Open(path) => match Show::load(&path) {
                Ok(show) => self.open_location(show, path),
                Err(err) => self.status = format!("Open failed: {err}"),
            },
            LocSwitch::Shared(path) => self.open_shared(&path),
            LocSwitch::New => {
                self.replace_show(Show::default());
                self.show_path = free_location("untitled");
            }
            LocSwitch::Demo => {
                let s = crate::demo::demo_show();
                self.replace_show(s);
                self.show_path = free_location("demo");
            }
            LocSwitch::Exit => self.exit_ok = true,
        }
    }

    /// Open a setup someone shared as a new location, saved in the Locations folder under its name: its Fixture
    /// Creator fixtures and gobo pictures join the user's own, this computer's settings (interface, ports, AI) stay.
    fn open_shared(&mut self, path: &std::path::Path) {
        use mothdmx_core::share;
        let res = std::fs::read(path).map_err(anyhow::Error::from).and_then(|b| share::read(&b)).and_then(|s| {
            let name = if s.name.trim().is_empty() { path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() } else { s.name.clone() };
            share::unpack(s, &self.custom_dir(), &gobo_ai::dir()).map(|u| (name, u))
        });
        let (name, got) = match res {
            Ok(r) => r,
            Err(e) => {
                self.status = format!("The shared setup couldn't be opened: {e}");
                return;
            }
        };
        self.replace_show(got.show);
        if !got.fixtures.is_empty() {
            self.reload_library();
        }
        let file = share::file_name(&name);
        self.save_show_as(free_location(file.trim_end_matches(&format!(".{}", share::EXT))));
        let plural = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        let mut added = Vec::new();
        if !got.fixtures.is_empty() {
            added.push(format!("{} to your fixtures", plural(got.fixtures.len(), "fixture")));
        }
        if got.gobos > 0 {
            added.push(format!("{} to My_Gobos", plural(got.gobos, "gobo picture")));
        }
        let added = if added.is_empty() { String::new() } else { format!(" Added {}.", added.join(" and ")) };
        self.status = format!("Opened \"{name}\" as a new location.{added} Check each light's DMX address matches the Lights screen.");
    }

    /// The "save the changes first?" question, and closing the window.
    fn location_question(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.exit_ok {
            let (loc, draft) = self.location_unsaved();
            if !self.loc_broken && (draft || (loc && !self.autosave)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.loc_pending = Some(LocSwitch::Exit);
            }
        }
        let Some(to) = self.loc_pending.clone() else { return };
        let (loc, draft) = self.location_unsaved();
        let name = self.show_path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let mut answer = None;
        let resp = egui::Modal::new(egui::Id::new("location-unsaved")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
            ui.label(egui::RichText::new(format!("Save the changes to \"{name}\" first?")).font(bold(16.0)).color(ink()));
            if draft {
                let scene = match self.st.seq.name.trim() {
                    "" => "The new scene".to_string(),
                    n => format!("The scene \"{n}\""),
                };
                modern::hint(ui, &format!("{scene} in \"Save this look\" has changes that aren't saved."));
            }
            if loc {
                modern::hint(ui, "Scenes, shows, buttons or lights changed since the location was last saved.");
            }
            modern::hint(ui, "If you don't save, those changes are lost.");
            ui.horizontal(|ui| {
                let save = egui::Button::new(egui::RichText::new("Save").color(Color32::WHITE).strong()).fill(modern::ACCENT).min_size(egui::vec2(90.0, 30.0));
                if ui.add(save).clicked() {
                    answer = Some(Some(true));
                }
                if ui.add(egui::Button::new("Don't save").min_size(egui::vec2(90.0, 30.0))).clicked() {
                    answer = Some(Some(false));
                }
                if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(90.0, 30.0))).clicked() {
                    answer = Some(None);
                }
            });
        });
        if resp.should_close() && answer.is_none() {
            answer = Some(None);
        }
        let Some(answer) = answer else { return };
        self.loc_pending = None;
        let Some(save) = answer else { return };
        if save {
            if draft {
                let mut e = self.rt.engine.lock().unwrap();
                windows::keep_changes(&e, &mut self.st);
                if self.st.seq.name.trim().is_empty() {
                    self.st.seq.name = e.show.free_scene_name("Scene");
                }
                windows::upsert_seq(&mut e, &mut self.st);
            }
            if !self.save_show() {
                return;
            }
        } else if matches!(to, LocSwitch::Exit) {
            self.discard_on_exit = true;
        }
        let exit = matches!(to, LocSwitch::Exit);
        self.switch_location(to);
        if exit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Save the settings (interface, ports, web, autosave, AI) into the current location right away,
    /// without saving unsaved show changes.
    pub fn persist_settings(&mut self) -> Result<(), String> {
        if self.loc_broken {
            return Err(format!("{} couldn't be opened, so the settings aren't saved into it.", self.show_path.display()));
        }
        self.show_to_save()
            .save_settings_into(&self.show_path)
            .map_err(|e| format!("Could not save settings to {}: {e}", self.show_path.display()))?;
        self.remember_location()
    }

    /// New location / demo rig: swap in another show but keep the current settings.
    pub fn replace_show(&mut self, mut show: Show) {
        self.rig_seen = None;
        let mut e = self.rt.engine.lock().unwrap();
        show.settings = e.show.settings.clone();
        show.ai = Some(self.ai.settings.clone());
        *e = Engine::new(show);
        self.st.flash_held = vec![false; e.show.buttons.len()];
        drop(e);
        self.forget_show_state();
        self.rig_file = false;
        self.loc_broken = false;
        self.saved_key = self.content_key();
    }

    /// Another show was loaded: drop what the screens held of the old one (the scene being edited, a pattern being
    /// drawn, selected clips, a running shape, an open wheel editor), so nothing is written into the new show by mistake.
    fn forget_show_state(&mut self) {
        self.st.forget_scene();
        self.st.shape_on = false;
        self.st.shape_runs.clear();
        self.live = live::LivePanel::default();
        self.shows = shows::ShowsPanel::default();
        self.buttons = overrides::ButtonsPanel::default();
        self.moves = movement::MovesPanel::default();
        self.supers = super_overrides::SuperPanel::default();
        self.wheel_win = None;
        self.confirm = None;
        self.stage.new_location();
    }

    /// Open a saved location with its own settings: interface, ports, autosave and AI.
    pub fn open_location(&mut self, mut show: Show, path: PathBuf) {
        self.rig_seen = None;
        let mut notes = Vec::new();
        let mut iface_err = None;
        {
            let mut e = self.rt.engine.lock().unwrap();
            let current = e.show.settings.clone();
            let saved = show.settings.clone();
            // values given on the command line stay in force for this run
            show.settings = crate::config::persistable(&saved, &current, &self.cli);
            self.base_settings = saved;
            if show.settings.remote_port != current.remote_port || show.settings.remote_enabled != current.remote_enabled {
                notes.push("remote port");
            }
            if show.settings.web_port != current.web_port || show.settings.web_enabled != current.web_enabled || show.settings.web_pin != current.web_pin {
                notes.push("web server");
            }
            // locations saved before AI settings existed keep the AI set up as it is
            match show.ai.clone() {
                Some(ai) => self.ai.load(ai),
                None => show.ai = Some(self.ai.settings.clone()),
            }
            self.autosave = show.settings.autosave_on_exit;
            let iface = (show.settings.interface != current.interface).then(|| show.settings.interface.clone());
            *e = Engine::new(show);
            self.st.flash_held = vec![false; e.show.buttons.len()];
            drop(e);
            self.forget_show_state();
            if let Some(i) = iface {
                iface_err = self.rt.set_interface(i).err();
            }
        }
        self.show_path = path;
        self.rig_file = true;
        self.loc_broken = false;
        self.saved_key = self.content_key();
        let name = self.show_path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.status = if let Some(err) = iface_err {
            format!("Opened {name}, but its DMX interface failed: {err}")
        } else if notes.is_empty() {
            format!("Opened {name} (output: {})", self.rt.output_name())
        } else {
            format!("Opened {name}. Its {} settings apply after a restart.", notes.join(" and "))
        };
        if let Err(e) = self.remember_location() {
            self.status = e;
        }
    }

    /// Persist the settings right away (Setup → Save, exit without autosave).
    /// The normal screens: the ribbon, the rail of lights, the Fixture control panel and the middle (touch mode
    /// replaces them all).
    fn main_screens(&mut self, ctx: &egui::Context) {
        ribbon::show(self, ctx);
        rail::show(self, ctx);
        let has_sel = !self.rt.engine.lock().unwrap().selected.is_empty();
        self.control.follow_selection(has_sel);
        let acts = control::show(self, ctx);
        if acts.open_addfix {
            self.w.addfix.open = true;
        }
        if acts.open_creator {
            self.w.creator.open = true;
        }
        if acts.open_cue {
            self.w.cue.open = true;
        }
        if acts.open_stage {
            self.w.stage.open = true;
        }
        if acts.open_moves {
            self.view = MainView::Moves;
        }
        if let Some(di) = acts.save_def {
            self.save_custom_def(di);
        }
        if let Some((di, gobo)) = acts.edit_wheels {
            let def = self.rt.engine.lock().unwrap().show.library.get(di).cloned();
            if let Some(d) = def {
                self.wheel_win = Some(wheels::WheelWindow::new(di, &d, gobo));
            }
        }
        if self.view != MainView::Super {
            super_overrides::let_go(self);
        }
        if self.view == MainView::Lights {
            egui::CentralPanel::default().frame(egui::Frame::default().fill(page())).show(ctx, |ui| self.lights_screen(ui));
        } else {
            egui::CentralPanel::default().frame(egui::Frame::default().fill(page()).inner_margin(egui::Margin::same(14))).show(ctx, |ui| {
                egui::ScrollArea::vertical().id_salt(("view", self.view as u8)).auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    match self.view {
                        MainView::Live => live::panel(self, ui),
                        MainView::Shows => shows::panel(self, ui),
                        MainView::Buttons => overrides::panel(self, ui),
                        MainView::Moves => movement::panel(self, ui),
                        MainView::Super => super_overrides::panel(self, ui),
                        MainView::AutoDj => autodj::panel(self, ui),
                        MainView::Lights => {}
                    }
                });
            });
        }
    }

    /// Change how the app looks (light, dark, automatic, show mode) and remember it for next time (on this computer).
    pub fn set_theme(&mut self, ctx: &egui::Context, m: theme::Mode) {
        theme::set_mode(ctx, m);
        if let Err(e) = crate::config::AppConfig::update(|c| {
            c.theme = Some(m);
            c.dark = None;
        }) {
            self.status = e;
        }
    }

    pub fn save_settings(&mut self) {
        if let Err(e) = self.persist_settings() {
            self.status = e;
        }
    }

}

impl App {
    /// The location couldn't be opened at start: say so and offer its backup, another location or an empty one.
    fn broken_question(&mut self, ctx: &egui::Context) {
        if !self.loc_broken {
            self.broken = None;
        }
        let Some(b) = self.broken.as_ref().filter(|b| b.asking) else { return };
        let name = self.show_path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let (reason, error, backup) = (b.reason(), b.error.clone(), b.backup.as_ref().map(|(s, when)| (s.patch.len(), when.clone())));
        let mut answer = None;
        let resp = egui::Modal::new(egui::Id::new("location-broken")).show(ctx, |ui| {
            ui.set_width(470.0);
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
            ui.label(egui::RichText::new(format!("Your location \"{name}\" couldn't be opened")).font(bold(16.0)).color(ink()));
            modern::hint(
                ui,
                &format!(
                    "{reason} MothDMX started with an empty location instead. Your lights, scenes and settings (like the DMX \
                     interface) are still in the file, and nothing is saved over it."
                ),
            );
            match &backup {
                Some((n, when)) => modern::hint(ui, &format!("There is a backup of it from {when}, with {n} light{}.", if *n == 1 { "" } else { "s" })),
                None => modern::hint(ui, "There is no backup of it yet (MothDMX keeps one from now on, each time it saves)."),
            }
            ui.horizontal_wrapped(|ui| {
                if backup.is_some() && modern::action(ui, "Open the backup", true).clicked() {
                    answer = Some(0);
                }
                if modern::action(ui, "Open another location…", backup.is_none()).clicked() {
                    answer = Some(1);
                }
                if modern::action(ui, "Start empty", false).on_hover_text("The damaged file stays as it is. Save under another name to keep what you do.").clicked() {
                    answer = Some(2);
                }
            });
            ui.label(egui::RichText::new(format!("{}\n{error}", self.show_path.display())).size(11.0).color(muted()));
        });
        if resp.should_close() && answer.is_none() {
            answer = Some(2);
        }
        let Some(answer) = answer else { return };
        if let Some(b) = self.broken.as_mut() {
            b.asking = false;
        }
        match answer {
            0 => {
                let Some((show, _)) = self.broken.take().and_then(|b| b.backup) else { return };
                // keep the damaged file beside it, then the backup becomes the location again
                let path = self.show_path.clone();
                let damaged = path.with_file_name(format!("{name} (damaged {}).json.bak", stamp(std::time::SystemTime::now())));
                if let Err(e) = std::fs::copy(&path, &damaged) {
                    self.status = format!("Could not keep a copy of the damaged file: {e}");
                    return;
                }
                self.open_location(show, path);
                if self.save_show() {
                    self.status = format!("Opened the backup of {name}. The damaged file is kept as {}.", damaged.display());
                }
            }
            1 => {
                self.st.loc_save = false;
                self.w.locations.open = true;
            }
            _ => {}
        }
    }

    /// The latest status message ("Saved …", "Save failed …") at the bottom of the window for a few seconds; a problem
    /// stays (in red) until it is clicked.
    fn toast(&mut self, ctx: &egui::Context) {
        if self.status != self.toast_seen {
            self.toast_seen = self.status.clone();
            self.toast = (!self.status.trim().is_empty()).then(|| (self.status.clone(), std::time::Instant::now()));
        }
        let Some((text, since)) = self.toast.clone() else { return };
        let low = text.to_lowercase();
        let problem = ["fail", "could not", "couldn't", "problem", "error"].iter().any(|w| low.contains(w));
        if !problem && since.elapsed() > Duration::from_secs(6) {
            self.toast = None;
            return;
        }
        let screen = ctx.screen_rect();
        let resp = egui::Area::new(egui::Id::new("toast"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -18.0))
            .show(ctx, |ui| {
                egui::Frame::default()
                    .fill(if problem { Color32::from_rgb(0xC6, 0x28, 0x28) } else if is_dark() { Color32::from_rgb(0x3A, 0x46, 0x56) } else { Color32::from_rgb(0x26, 0x32, 0x41) })
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .shadow(egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(50) })
                    .show(ui, |ui| {
                        ui.set_max_width((screen.width() - 80.0).min(720.0));
                        let more = if problem { "   (click to close)" } else { "" };
                        ui.add(egui::Label::new(egui::RichText::new(format!("{text}{more}")).size(12.5).color(Color32::WHITE)).wrap());
                    });
            })
            .response;
        if ui_clicked(ctx, resp.rect) {
            self.toast = None;
        }
        if !problem {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }
}

/// A click inside `r` this frame (for painted areas without their own response).
fn ui_clicked(ctx: &egui::Context, r: Rect) -> bool {
    ctx.input(|i| i.pointer.primary_clicked() && i.pointer.interact_pos().is_some_and(|p| r.contains(p)))
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.rt.stop_autodj();
        if self.loc_broken {
            self.start_new_version();
            return;
        }
        if self.autosave && !self.discard_on_exit && self.location_unsaved().0 {
            self.save_show();
        } else if self.show_path.exists() {
            // only the settings; a location that was never saved isn't created (or remembered) on the way out
            self.save_settings();
        }
        self.start_new_version();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        icons::publish(ctx, &mut self.assets);
        // the phone remote's Setup: open / save locations, the library to add lights from
        web_host::serve(self, ctx);
        ctx.request_repaint_after(Duration::from_millis(40));
        if !self.big.on {
            titlebar::edges(ctx);
        }
        if let Some(on) = self.screen.tick(ctx) {
            self.touch.on = on;
        }
        theme::follow_system(ctx);
        self.sync_ai();
        // the big screens (here and on the web) say which location this is
        mothdmx_core::bigscreen::set_location(&self.show_path.file_stem().map(|n| n.to_string_lossy()).unwrap_or_default());
        if self.big.on {
            // the Auto DJ on a big screen: the whole window, no tool windows over it
            super_overrides::let_go(self);
            bigscreen::show(self, ctx);
            windows::tick(self);
        } else {
            if self.touch.on {
                if self.view == MainView::Super {
                    super_overrides::let_go(self);
                }
                touch::show(self, ctx);
            } else {
                self.main_screens(ctx);
            }
            windows::show_all(self, ctx);
            licences::show(self, ctx);
            wheels::show_window(self, ctx);
            stage::show_window(self, ctx);
        }
        update::tick(self, ctx);
        if !self.big.on {
            update::window(self, ctx);
        }
        self.handle_manage(ctx);
        self.switch_scenes(ctx);
        self.broken_question(ctx);
        self.location_question(ctx);
        self.watch_rig(ctx);
        self.toast(ctx);
        // last: Show mode turns everything painted this frame red
        theme::night_filter(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    /// The damaged copy's name carries the date, and the backup says how old it is.
    #[test]
    fn dates_for_damaged_copies_and_backups() {
        assert_eq!(stamp(UNIX_EPOCH), "1970-01-01 00.00");
        assert_eq!(stamp(UNIX_EPOCH + Duration::from_secs(1_792_252_667)), "2026-10-17 15.57");
        assert_eq!(stamp(UNIX_EPOCH + Duration::from_secs(951_782_400)), "2000-02-29 00.00");
        let now = SystemTime::now();
        assert_eq!(ago(now), "just now");
        assert_eq!(ago(now - Duration::from_secs(60)), "just now");
        assert_eq!(ago(now - Duration::from_secs(5 * 60)), "5 minutes ago");
        assert_eq!(ago(now - Duration::from_secs(2 * 3600)), "2 hours ago");
        assert_eq!(ago(now - Duration::from_secs(3 * 86_400)), "3 days ago");
    }

    /// A damaged file says where; anything else just that it couldn't be read.
    #[test]
    fn broken_location_reason_in_plain_words() {
        let b = |e: &str| Broken { error: e.into(), backup: None, asking: true }.reason();
        assert_eq!(b("expected `,` or `]` at line 3915 column 29"), "The file is damaged near line 3915, so it can't be read.");
        assert_eq!(b("Access is denied. (os error 5)"), "MothDMX couldn't read the file.");
    }

    #[test]
    fn opens_centred_on_the_primary_monitor() {
        // what eframe hands the hook: centred on a 2560 x 1440 primary monitor at the size saved last time
        let centred = |size: egui::Vec2| {
            let pos = ((egui::vec2(2560.0, 1440.0) - size) / 2.0).to_pos2();
            on_primary(egui::ViewportBuilder::default().with_inner_size(size).with_position(pos))
        };
        // a big window from a larger monitor would start with its corner on the monitor next to it
        let vb = centred(egui::vec2(3840.0, 2100.0));
        assert_eq!(vb.inner_size, Some(START_SIZE));
        assert_eq!(vb.position, Some(egui::pos2(580.0, 270.0)));
        // last closed maximised: same window
        assert_eq!(centred(egui::vec2(2560.0, 1392.0)).position, Some(egui::pos2(580.0, 270.0)));
        // a small primary monitor (1920 x 1080 at 150 %): the window fits on it
        let pos = ((egui::vec2(1280.0, 720.0) - START_SIZE) / 2.0).to_pos2();
        let vb = on_primary(egui::ViewportBuilder::default().with_inner_size(START_SIZE).with_position(pos));
        assert_eq!(vb.inner_size, Some(egui::vec2(1152.0, 648.0)));
        assert_eq!(vb.position, Some(egui::pos2(64.0, 36.0)));
        // nothing to centre on: left alone
        assert_eq!(on_primary(egui::ViewportBuilder::default()).position, None);
    }
}
