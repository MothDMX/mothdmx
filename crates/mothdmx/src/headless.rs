//! The web remote's Setup (`mothdmx_web::Host`) when MothDMX runs without its window (`--headless`): the remote is
//! then the only screen, so it opens, saves and starts locations itself, keeps the settings in them and switches the
//! DMX interface. Unsaved changes are found the way the window finds them (the show without its settings).

use crate::config::{self, CliOverrides};
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::FixtureDef;
use mothdmx_core::output::{DmxOutput, InterfaceConfig};
use mothdmx_core::show::{Settings, Show};
use mothdmx_web::{Host, IfUnsaved, LocationNow, Switch, UNSAVED};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Headless {
    engine: Arc<Mutex<Engine>>,
    output: Arc<Mutex<Box<dyn DmxOutput>>>,
    fixtures_dir: PathBuf,
    /// The file the location saves into; None for the demo / a new one until saved under a name.
    path: Mutex<Option<PathBuf>>,
    /// The location's content when it was opened or saved, and the last look at whether it changed since.
    saved: Mutex<(String, Option<(Instant, bool)>)>,
    library: Mutex<Option<Arc<Vec<FixtureDef>>>>,
    /// Settings as stored and the command-line flags (they apply to this run only, never saved).
    base: Mutex<Settings>,
    cli: CliOverrides,
}

/// The show without what saves itself (settings, AI) and the empty pages of buttons.
fn content_key(show: &Show) -> String {
    let mut s = show.clone();
    s.settings = Default::default();
    s.ai = None;
    while s.buttons.last().is_some_and(|b| *b == mothdmx_core::sequence::OverrideButton::default()) {
        s.buttons.pop();
    }
    serde_json::to_string(&s).unwrap_or_default()
}

fn free_location(stem: &str) -> PathBuf {
    let dir = config::locations_dir();
    (1..)
        .map(|k| if k == 1 { stem.to_string() } else { format!("{stem} {k}") })
        .map(|n| dir.join(format!("{n}.json")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{stem}.json")))
}

impl Headless {
    pub fn new(rt: &mothdmx_core::runtime::Runtime, fixtures_dir: PathBuf, path: Option<PathBuf>, base: Settings, cli: CliOverrides) -> Arc<Headless> {
        let key = content_key(&rt.engine.lock().unwrap().show);
        Arc::new(Headless {
            engine: rt.engine.clone(),
            output: rt.output_handle(),
            fixtures_dir,
            path: Mutex::new(path),
            saved: Mutex::new((key, None)),
            library: Mutex::new(None),
            base: Mutex::new(base),
            cli,
        })
    }

    fn unsaved(&self) -> bool {
        let mut s = self.saved.lock().unwrap();
        if let Some((at, v)) = s.1 {
            if at.elapsed() < Duration::from_secs(1) {
                return v;
            }
        }
        let v = content_key(&self.engine.lock().unwrap().show) != s.0;
        s.1 = Some((Instant::now(), v));
        v
    }

    fn mark_saved(&self) {
        *self.saved.lock().unwrap() = (content_key(&self.engine.lock().unwrap().show), None);
    }

    /// The location as it is written: without this run's command-line flags.
    fn to_save(&self) -> Show {
        let e = self.engine.lock().unwrap();
        let mut show = e.show.clone();
        show.settings = config::persistable(&e.show.settings, &self.base.lock().unwrap(), &self.cli);
        show
    }

    fn save_to(&self, path: &Path) -> Result<String, String> {
        self.to_save().save(path).map_err(|e| format!("Save failed: {e}"))?;
        *self.path.lock().unwrap() = Some(path.to_path_buf());
        self.mark_saved();
        let _ = config::AppConfig::update(|c| c.last_location = Some(path.to_path_buf()));
        Ok(format!("Saved \"{}\"", path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))
    }

    /// Another show in the engine, with this location's settings (a new one / the demo keep the current settings).
    fn put(&self, mut show: Show, own_settings: bool) -> Option<String> {
        let mut e = self.engine.lock().unwrap();
        let current = e.show.settings.clone();
        let ai = e.show.ai.clone();
        if own_settings {
            let saved = show.settings.clone();
            show.settings = config::persistable(&saved, &current, &self.cli);
            *self.base.lock().unwrap() = saved;
        } else {
            show.settings = current.clone();
        }
        if show.ai.is_none() {
            show.ai = ai;
        }
        let iface = (show.settings.interface != current.interface).then(|| show.settings.interface.clone());
        *e = Engine::new(show);
        drop(e);
        let problem = iface.and_then(|i| self.use_interface(i).err());
        self.mark_saved();
        problem
    }

    /// Before another location comes: unsaved changes saved, dropped or held back (`UNSAVED`: the remote asks).
    pub fn leave(&self, how: IfUnsaved) -> Result<(), String> {
        // (looked at now, not a second ago)
        self.saved.lock().unwrap().1 = None;
        let autosave = self.engine.lock().unwrap().show.settings.autosave_on_exit;
        // with autosave on, the location is saved without asking (as the window does)
        let how = if how == IfUnsaved::Ask && autosave && self.path.lock().unwrap().is_some() { IfUnsaved::Save } else { how };
        if self.unsaved() {
            match how {
                IfUnsaved::Ask => return Err(UNSAVED.into()),
                IfUnsaved::Save => {
                    self.save(None)?;
                }
                IfUnsaved::Discard => {}
            }
        }
        Ok(())
    }

    fn use_interface(&self, cfg: InterfaceConfig) -> Result<String, String> {
        let o = cfg.open().map_err(|e| format!("Interface error: {e}"))?;
        let name = o.name();
        *self.output.lock().unwrap() = o;
        self.engine.lock().unwrap().show.settings.interface = cfg;
        Ok(format!("Output: {name}"))
    }
}

impl Host for Headless {
    fn location(&self) -> LocationNow {
        let path = self.path.lock().unwrap().clone();
        LocationNow {
            name: path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            unsaved: self.unsaved(),
            saved_before: path.is_some(),
            broken: false,
            autosave: self.engine.lock().unwrap().show.settings.autosave_on_exit,
        }
    }

    fn locations(&self) -> Vec<String> {
        crate::ui::location_names()
    }

    fn save(&self, name: Option<String>) -> Result<String, String> {
        let path = match name {
            Some(n) => config::locations_dir().join(format!("{n}.json")),
            None => self.path.lock().unwrap().clone().unwrap_or_else(|| free_location("untitled")),
        };
        self.save_to(&path)
    }

    fn switch(&self, to: Switch, how: IfUnsaved) -> Result<String, String> {
        self.leave(how)?;
        let (problem, said) = match to {
            Switch::Open(name) => {
                let path = config::locations_dir().join(format!("{name}.json"));
                let show = Show::load(&path).map_err(|e| format!("Open failed: {e}"))?;
                let p = self.put(show, true);
                *self.path.lock().unwrap() = Some(path.clone());
                let _ = config::AppConfig::update(|c| c.last_location = Some(path));
                (p, format!("Opened \"{name}\""))
            }
            Switch::New => {
                let p = self.put(Show::default(), false);
                *self.path.lock().unwrap() = None;
                (p, "A new, empty location: add your lights".to_string())
            }
            Switch::Demo => {
                let p = self.put(crate::demo::demo_show(), false);
                *self.path.lock().unwrap() = None;
                (p, "The demo rig is open".to_string())
            }
        };
        Ok(match problem {
            Some(p) => format!("{said}, but its DMX interface failed: {p}"),
            None => said,
        })
    }

    fn library(&self) -> Arc<Vec<FixtureDef>> {
        let mut l = self.library.lock().unwrap();
        l.get_or_insert_with(|| Arc::new(crate::ui::load_library(&self.fixtures_dir))).clone()
    }

    fn is_custom(&self, d: &FixtureDef) -> bool {
        mothdmx_core::custom::is_custom(d, &config::data_dir().join(mothdmx_core::custom::FOLDER))
    }

    fn set_interface(&self, cfg: InterfaceConfig) -> Result<String, String> {
        let said = self.use_interface(cfg)?;
        self.save_settings().map(|_| format!("{said}, kept in this location")).or(Ok(said))
    }

    fn share_dirs(&self) -> (PathBuf, PathBuf) {
        (config::data_dir().join(mothdmx_core::custom::FOLDER), config::data_dir().join(mothdmx_core::share::GOBO_FOLDER))
    }

    fn open_shared(&self, bytes: Vec<u8>, how: IfUnsaved) -> Result<String, String> {
        use mothdmx_core::share;
        let setup = share::read(&bytes).map_err(|e| format!("That isn't a setup MothDMX can open: {e}"))?;
        self.leave(how)?;
        let name = if setup.name.trim().is_empty() { "Shared setup".to_string() } else { setup.name.clone() };
        let (custom, gobos) = self.share_dirs();
        let got = share::unpack(setup, &custom, &gobos).map_err(|e| format!("The shared setup couldn't be opened: {e}"))?;
        if !got.fixtures.is_empty() {
            *self.library.lock().unwrap() = None;
        }
        // this computer's settings (interface, ports, AI) stay
        let problem = self.put(got.show, false);
        let file = share::file_name(&name);
        let said = self.save_to(&free_location(file.trim_end_matches(&format!(".{}", share::EXT))))?;
        Ok(match problem {
            Some(p) => format!("Opened \"{name}\" as a new location ({said}), but the DMX interface failed: {p}"),
            None => format!("Opened \"{name}\" as a new location. Check each light's DMX address matches."),
        })
    }

    fn save_fixture(&self, def: FixtureDef) -> Result<String, String> {
        let path = mothdmx_core::custom::save(&config::data_dir().join(mothdmx_core::custom::FOLDER), &def).map_err(|e| format!("Couldn't save the fixture: {e}"))?;
        *self.library.lock().unwrap() = None;
        Ok(path.display().to_string())
    }

    fn save_settings(&self) -> Result<(), String> {
        let Some(path) = self.path.lock().unwrap().clone() else { return Ok(()) };
        self.to_save().save_settings_into(&path).map_err(|e| format!("Could not save settings to {}: {e}", path.display()))
    }
}
