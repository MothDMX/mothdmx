//! The web remote's Setup (`mothdmx_web::Host`) answered by the desktop app: opening, saving and starting locations
//! go through the same calls as the File menu, on the window's own thread (`serve`, every frame), so unsaved changes
//! are kept or dropped by the same rules; the remote asks the person holding the phone instead of a question popping
//! up on the PC. What the remote shows of the location is published here once a frame.

use super::{windows, App, LocSwitch};
use mothdmx_core::fixture::FixtureDef;
use mothdmx_core::output::InterfaceConfig;
use mothdmx_web::{Host, IfUnsaved, LocationNow, Switch, UNSAVED};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

enum Ask {
    Save(Option<String>),
    Switch(Switch, IfUnsaved),
    Interface(InterfaceConfig),
    Settings,
    Shared(Vec<u8>, IfUnsaved),
    Fixture(FixtureDef),
}

type Reply = Sender<Result<String, String>>;

/// What the window and the web server share.
struct Shared {
    now: Mutex<LocationNow>,
    library: Mutex<Arc<Vec<FixtureDef>>>,
    ctx: Mutex<Option<eframe::egui::Context>>,
    custom_dir: PathBuf,
}

struct GuiHost {
    tx: Mutex<Sender<(Ask, Reply)>>,
    shared: Arc<Shared>,
}

/// The window's end: requests to answer.
struct Link {
    rx: Receiver<(Ask, Reply)>,
    shared: Arc<Shared>,
}

static LINK: OnceLock<Mutex<Link>> = OnceLock::new();

/// The host to give the web server (`mothdmx_web::set_host`); the window answers it once it runs.
pub fn host(custom_dir: PathBuf) -> Arc<dyn Host> {
    let (tx, rx) = channel();
    let shared = Arc::new(Shared { now: Mutex::new(LocationNow::default()), library: Mutex::new(Arc::new(Vec::new())), ctx: Mutex::new(None), custom_dir });
    let _ = LINK.set(Mutex::new(Link { rx, shared: shared.clone() }));
    Arc::new(GuiHost { tx: Mutex::new(tx), shared })
}

/// The saved locations' names (Locations folder, *.json).
pub fn location_names() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(crate::config::locations_dir())
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .filter_map(|p| p.file_stem().map(|n| n.to_string_lossy().to_string()))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

impl GuiHost {
    fn ask(&self, a: Ask) -> Result<String, String> {
        let (tx, rx) = channel();
        self.tx.lock().unwrap().send((a, tx)).map_err(|_| "MothDMX's window is closed".to_string())?;
        if let Some(c) = self.shared.ctx.lock().unwrap().as_ref() {
            c.request_repaint();
        }
        rx.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|_| Err("MothDMX's window didn't answer: is it showing a question?".into()))
    }
}

impl Host for GuiHost {
    fn location(&self) -> LocationNow {
        self.shared.now.lock().unwrap().clone()
    }
    fn locations(&self) -> Vec<String> {
        location_names()
    }
    fn save(&self, name: Option<String>) -> Result<String, String> {
        self.ask(Ask::Save(name))
    }
    fn switch(&self, to: Switch, unsaved: IfUnsaved) -> Result<String, String> {
        self.ask(Ask::Switch(to, unsaved))
    }
    fn library(&self) -> Arc<Vec<FixtureDef>> {
        self.shared.library.lock().unwrap().clone()
    }
    fn is_custom(&self, d: &FixtureDef) -> bool {
        mothdmx_core::custom::is_custom(d, &self.shared.custom_dir)
    }
    fn set_interface(&self, cfg: InterfaceConfig) -> Result<String, String> {
        self.ask(Ask::Interface(cfg))
    }
    fn save_settings(&self) -> Result<(), String> {
        self.ask(Ask::Settings).map(|_| ())
    }
    fn share_dirs(&self) -> (PathBuf, PathBuf) {
        (self.shared.custom_dir.clone(), super::gobo_ai::dir())
    }
    fn save_fixture(&self, def: FixtureDef) -> Result<String, String> {
        self.ask(Ask::Fixture(def))
    }
    fn open_shared(&self, bytes: Vec<u8>, unsaved: IfUnsaved) -> Result<String, String> {
        // (read here: a file that isn't one never reaches the window)
        mothdmx_core::share::read(&bytes).map_err(|e| format!("That isn't a setup MothDMX can open: {e}"))?;
        self.ask(Ask::Shared(bytes, unsaved))
    }
}

/// Each frame: say how the location is, and answer what the remote asked.
pub fn serve(app: &mut App, ctx: &eframe::egui::Context) {
    let Some(link) = LINK.get() else { return };
    let link = link.lock().unwrap();
    let sh = &link.shared;
    if sh.ctx.lock().unwrap().is_none() {
        *sh.ctx.lock().unwrap() = Some(ctx.clone());
    }
    {
        let mut lib = sh.library.lock().unwrap();
        if lib.len() != app.library.len() || lib.first().map(|d| &d.model) != app.library.first().map(|d| &d.model) {
            *lib = Arc::new(app.library.clone());
        }
    }
    // the remote's "save it by itself" switch changes the location's setting: the window follows it
    app.autosave = app.rt.engine.lock().unwrap().show.settings.autosave_on_exit;
    let now = LocationNow {
        name: app.show_path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        unsaved: app.unsaved_now(),
        saved_before: app.rig_file,
        broken: app.loc_broken,
        autosave: app.autosave,
    };
    *sh.now.lock().unwrap() = now;
    while let Ok((a, reply)) = link.rx.try_recv() {
        let r = answer(app, a);
        // what changed shows at once
        app.unsaved_seen = None;
        let _ = reply.send(r);
    }
}

fn answer(app: &mut App, a: Ask) -> Result<String, String> {
    match a {
        Ask::Save(None) => {
            if app.save_show() {
                Ok(app.status.clone())
            } else {
                Err(app.status.clone())
            }
        }
        Ask::Save(Some(name)) => {
            let path = crate::config::locations_dir().join(format!("{name}.json"));
            app.save_show_as(path.clone());
            if app.show_path == path && !app.loc_broken && app.status.starts_with("Saved") {
                Ok(format!("Saved as \"{name}\""))
            } else {
                Err(app.status.clone())
            }
        }
        Ask::Shared(bytes, how) => {
            leave(app, how)?;
            let path = crate::config::data_dir().join("from the remote.mothsetup");
            std::fs::write(&path, &bytes).map_err(|e| format!("Couldn't keep the file: {e}"))?;
            app.status.clear();
            app.open_shared(&path);
            let _ = std::fs::remove_file(&path);
            if app.status.starts_with("The shared setup couldn't") {
                Err(app.status.clone())
            } else {
                Ok(app.status.clone())
            }
        }
        Ask::Switch(to, how) => {
            leave(app, how)?;
            app.status.clear();
            let what = switch(app, to)?;
            Ok(if app.status.is_empty() { what } else { app.status.clone() })
        }
        Ask::Interface(cfg) => {
            app.rt.set_interface(cfg).map_err(|e| format!("Interface error: {e}"))?;
            let msg = format!("Output: {}", app.rt.output_name());
            app.persist_settings().map(|_| format!("{msg}, kept in this location"))
        }
        Ask::Settings => app.persist_settings().map(|_| "Settings kept in this location".to_string()),
        Ask::Fixture(def) => {
            let path = mothdmx_core::custom::save(&app.custom_dir(), &def).map_err(|e| format!("Couldn't save the fixture: {e}"))?;
            app.reload_library();
            Ok(path.display().to_string())
        }
    }
}

/// Before another location comes: unsaved changes are saved, dropped or held back (`UNSAVED`: the remote asks).
pub(super) fn leave(app: &mut App, how: IfUnsaved) -> Result<(), String> {
    let (loc, draft) = app.location_unsaved();
    if app.loc_broken || !(loc || draft) {
        return Ok(());
    }
    // with autosave on, the location is saved without asking (as the File menu does)
    let how = if how == IfUnsaved::Ask && app.autosave && !draft { IfUnsaved::Save } else { how };
    match how {
        IfUnsaved::Ask => Err(UNSAVED.into()),
        IfUnsaved::Discard => Ok(()),
        IfUnsaved::Save => {
            if draft {
                let mut e = app.rt.engine.lock().unwrap();
                windows::keep_changes(&e, &mut app.st);
                if app.st.seq.name.trim().is_empty() {
                    app.st.seq.name = e.show.free_scene_name("Scene");
                }
                windows::upsert_seq(&mut e, &mut app.st);
            }
            if app.save_show() {
                Ok(())
            } else {
                Err(app.status.clone())
            }
        }
    }
}

/// Open, start or load the demo (unsaved changes dealt with already).
fn switch(app: &mut App, to: Switch) -> Result<String, String> {
    Ok(match to {
        Switch::Open(name) => {
            let path = crate::config::locations_dir().join(format!("{name}.json"));
            if !path.is_file() {
                return Err(format!("There is no location called \"{name}\""));
            }
            app.switch_location(LocSwitch::Open(path));
            if app.status.starts_with("Open failed") {
                return Err(app.status.clone());
            }
            format!("Opened \"{name}\"")
        }
        Switch::New => {
            app.switch_location(LocSwitch::New);
            "A new, empty location: add your lights".to_string()
        }
        Switch::Demo => {
            app.switch_location(LocSwitch::Demo);
            "The demo rig is open".to_string()
        }
    })
}
