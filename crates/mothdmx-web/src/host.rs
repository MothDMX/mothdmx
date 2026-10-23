//! What the web remote asks of the program it runs in: the location (open, save, a new one), the fixture library for
//! adding lights, and the DMX output. The desktop app answers on its own thread, through the same code as its menus
//! (so the unsaved-changes rules are the same); headless MothDMX has a simpler one. Set once with `set_host`.
//!
//! The rest of this file is the remote's Setup: the endpoints for locations, adding / moving / removing lights, the
//! DMX output and a few settings.

use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{ChannelRole as R, FixtureDef};
use mothdmx_core::output::InterfaceConfig;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::{Arc, OnceLock};

/// The location open now.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct LocationNow {
    /// Its name (the file's name without .json); "" for a new one not saved yet.
    pub name: String,
    /// Changes not saved yet.
    pub unsaved: bool,
    /// It has a file it saves into (New Location / the demo don't until saved under a name).
    pub saved_before: bool,
    /// The file couldn't be opened: it is never saved over (Save as only).
    pub broken: bool,
    /// Saves itself when MothDMX closes.
    pub autosave: bool,
}

/// What replaces the location open now.
#[derive(Debug, Clone, PartialEq)]
pub enum Switch {
    Open(String),
    New,
    Demo,
}

/// What to do with unsaved changes when the location changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IfUnsaved {
    /// Don't switch: say there are unsaved changes (the remote asks).
    Ask,
    Save,
    Discard,
}

/// Switching was held back by unsaved changes (`IfUnsaved::Ask`).
pub const UNSAVED: &str = "unsaved changes";

pub trait Host: Send + Sync {
    fn location(&self) -> LocationNow;
    /// The saved locations' names.
    fn locations(&self) -> Vec<String>;
    /// Save (under `name` when given: Save as). Says what happened.
    fn save(&self, name: Option<String>) -> Result<String, String>;
    fn switch(&self, to: Switch, unsaved: IfUnsaved) -> Result<String, String>;
    /// The fixture library: the user's own fixtures first, then the library's.
    fn library(&self) -> Arc<Vec<FixtureDef>>;
    /// Whether a library fixture is one the user made (Fixture Creator).
    fn is_custom(&self, d: &FixtureDef) -> bool;
    /// Use another DMX interface and keep it in the location's settings.
    fn set_interface(&self, cfg: InterfaceConfig) -> Result<String, String>;
    /// Keep the settings (universes, autosave...) in the location file now.
    fn save_settings(&self) -> Result<(), String>;
    /// The user's own fixtures and AI gobo pictures (what a shared setup carries along).
    fn share_dirs(&self) -> (std::path::PathBuf, std::path::PathBuf);
    /// Open a setup someone shared (the .mothsetup file's bytes) as a new location.
    fn open_shared(&self, bytes: Vec<u8>, unsaved: IfUnsaved) -> Result<String, String>;
    /// Save a fixture made on the remote with the user's own (My_Custom_Fixtures) and load the library again; its file.
    fn save_fixture(&self, def: FixtureDef) -> Result<String, String>;
}

static HOST: OnceLock<Arc<dyn Host>> = OnceLock::new();

/// The program's answers to the remote's Setup (once, at start).
pub fn set_host(h: Arc<dyn Host>) {
    let _ = HOST.set(h);
}

fn host() -> Result<&'static Arc<dyn Host>, String> {
    HOST.get().ok_or_else(|| "This MothDMX can't change locations or lights from the remote".to_string())
}

/// The location part of the state (sent with every state).
pub fn state() -> Value {
    match HOST.get() {
        Some(h) => json!(h.location()),
        None => Value::Null,
    }
}

/// A name for a location file: no slashes or dots that would put it somewhere else.
fn file_name(name: &str) -> Result<String, String> {
    let n: String = name.trim().chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).take(60).collect();
    let n = n.trim().trim_start_matches('.').to_string();
    if n.is_empty() {
        return Err("Give the location a name".into());
    }
    Ok(n)
}

fn if_unsaved(b: &Value) -> IfUnsaved {
    match b.get("unsaved").and_then(|v| v.as_str()) {
        Some("save") => IfUnsaved::Save,
        Some("discard") => IfUnsaved::Discard,
        _ => IfUnsaved::Ask,
    }
}

/// The library as the remote lists it: brand, model, channels, mine.
fn library_list(h: &dyn Host) -> Value {
    let lib = h.library();
    let list: Vec<Value> = lib
        .iter()
        .enumerate()
        .map(|(i, d)| {
            json!({"i": i, "brand": d.manufacturer.trim(), "model": d.model, "name": d.display_name(), "channels": d.channel_count(),
                   "mine": h.is_custom(d), "moves": d.find(mothdmx_core::fixture::ChannelRole::Pan).is_some(), "rgb": d.has_rgb()})
        })
        .collect();
    json!({"count": list.len(), "fixtures": list})
}

/// The DMX interface in use and what can be chosen.
fn outputs(e: &Engine) -> Value {
    json!({
        "current": e.show.settings.interface,
        "ports": mothdmx_core::output::serial_ports(),
        "universes": e.show.settings.universes,
    })
}

/// GET requests: the locations, the fixture library, the outputs. (They don't need the engine locked for long.)
pub fn get(engine: &std::sync::Mutex<Engine>, seg: &[&str]) -> Option<Result<Value, String>> {
    Some(match seg {
        ["locations"] => host().map(|h| json!({"now": h.location(), "list": h.locations()})),
        ["library"] => host().map(|h| library_list(h.as_ref())),
        ["library", i] => host().and_then(|h| {
            let lib = h.library();
            let d = i.parse::<usize>().ok().and_then(|i| lib.get(i)).ok_or("no such fixture in the library")?;
            Ok(crate::maker::fixture(d))
        }),
        ["roles"] => Ok(crate::maker::roles()),
        ["outputs"] => Ok(outputs(&engine.lock().unwrap())),
        _ => return None,
    })
}

/// POST requests that need the program (not the engine locked: the desktop may need it to answer).
pub fn apply_unlocked(seg: &[&str], b: &Value) -> Option<Result<Value, String>> {
    let said = |r: Result<String, String>| r.map(|m| json!({"ok": true, "message": m}));
    Some(match seg {
        ["location", "save"] => (|| {
            let name = match b.get("name").and_then(|v| v.as_str()) {
                Some(n) => Some(file_name(n)?),
                None => None,
            };
            said(host()?.save(name))
        })(),
        ["location", "open"] => (|| {
            let name = file_name(b.get("name").and_then(|v| v.as_str()).unwrap_or(""))?;
            switched(host()?.switch(Switch::Open(name), if_unsaved(b)))
        })(),
        ["location", "new"] => (|| {
            let to = if b.get("demo").and_then(|v| v.as_bool()).unwrap_or(false) { Switch::Demo } else { Switch::New };
            switched(host()?.switch(to, if_unsaved(b)))
        })(),
        ["maker", "save"] => (|| {
            let mut def = crate::maker::def_from(b)?;
            let h = host()?;
            // never over another fixture of the user's that has the same name, unless that is the one being changed
            let file = mothdmx_core::custom::file_name(&def);
            let editing = b.get("replace").and_then(|v| v.as_bool()).unwrap_or(false);
            if !editing && h.library().iter().any(|d| h.is_custom(d) && mothdmx_core::custom::file_name(d) == file) {
                return Err(format!("You have a fixture called \"{}\" already: give this one another name, or change that one", def.display_name()));
            }
            let path = h.save_fixture(def.clone())?;
            def.source = Some(path);
            Ok(json!({"ok": true, "fixture": def, "message": format!("Saved \"{}\" with your own fixtures", def.display_name())}))
        })(),
        ["output"] => (|| {
            let cfg: InterfaceConfig = serde_json::from_value(b.get("interface").cloned().unwrap_or(Value::Null)).map_err(|e| format!("interface: {e}"))?;
            said(host()?.set_interface(cfg))
        })(),
        _ => return None,
    })
}

/// "Share my setup": the location as a .mothsetup file (what goes in: `inc`), and its file name.
pub fn share_file(e: &Engine, name: &str, note: &str, inc: mothdmx_core::share::Include) -> Result<(String, Vec<u8>), String> {
    use mothdmx_core::share;
    let (custom, gobos) = host()?.share_dirs();
    let name = if name.trim().is_empty() { "My setup" } else { name.trim() };
    let setup = share::make(&e.show, name, note, inc, &custom, &gobos);
    Ok((share::file_name(name), share::to_bytes(&setup).map_err(|e| e.to_string())?))
}

/// What a shared setup holds, before opening it.
pub fn share_peek(bytes: &[u8]) -> Result<Value, String> {
    let setup = mothdmx_core::share::read(bytes).map_err(|e| format!("That isn't a setup MothDMX can open: {e}"))?;
    let s = mothdmx_core::share::summary(&setup);
    Ok(json!({"name": setup.name, "note": setup.note, "made_with": setup.made_with, "lights": s.lights,
              "kinds": s.kinds.iter().map(|(k, n)| json!({"name": k, "count": n})).collect::<Vec<_>>(),
              "scenes": s.scenes, "shows": s.shows, "buttons": s.buttons, "moves": s.moves, "votes": s.votes, "songs": s.songs, "custom": s.custom, "gobos": s.gobos}))
}

/// Open a shared setup as a new location (the remote asks about unsaved changes first).
pub fn share_open(bytes: Vec<u8>, unsaved: &str) -> Result<Value, String> {
    let how = match unsaved {
        "save" => IfUnsaved::Save,
        "discard" => IfUnsaved::Discard,
        _ => IfUnsaved::Ask,
    };
    switched(host()?.open_shared(bytes, how))
}

/// Unsaved changes held the switch back: the remote asks what to do.
fn switched(r: Result<String, String>) -> Result<Value, String> {
    match r {
        Ok(m) => Ok(json!({"ok": true, "message": m})),
        Err(e) if e == UNSAVED => Ok(json!({"ok": false, "unsaved": true})),
        Err(e) => Err(e),
    }
}

/// POST requests on the lights in the location: add from the library, move, remove; settings.
pub fn apply(e: &mut Engine, seg: &[&str], b: &Value) -> Option<Result<Value, String>> {
    Some(match seg {
        ["patch", "add"] => (|| {
            let h = host()?;
            let lib = h.library();
            let i = b.get("lib").and_then(|v| v.as_u64()).ok_or("missing 'lib' (the library fixture)")? as usize;
            let d = lib.get(i).ok_or("no such fixture in the library")?.clone();
            let count = b.get("count").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 64) as usize;
            let universe = b.get("universe").and_then(|v| v.as_u64()).unwrap_or(1).max(1) as usize - 1;
            if universe >= e.show.settings.universes.max(1) {
                return Err(format!("There are {} universes: set more in Setup first", e.show.settings.universes.max(1)));
            }
            let address = b.get("address").and_then(|v| v.as_u64()).map(|a| a.clamp(1, 512) as u16);
            let model = d.model.clone();
            let n = d.channel_count().max(1);
            let di = e.show.add_def(d);
            let ids = e.show.patch_fixtures(di, count, universe, address);
            if ids.is_empty() {
                return Err(format!("There is no room for {model} in universe {}: it needs {n} free channels in a row", universe + 1));
            }
            if b.get("group").and_then(|v| v.as_bool()).unwrap_or(false) && ids.len() > 1 {
                e.show.groups.push(mothdmx_core::show::Group { name: model.clone(), fixtures: ids.clone() });
            }
            e.resize();
            let first = e.show.fixture(ids[0]).map(|f| f.address).unwrap_or(1);
            let what = if ids.len() == 1 { format!("1 {model}") } else { format!("{} × {model}", ids.len()) };
            let msg = if ids.len() < count { format!("Added {what}: only {} of {count} fit in universe {}", ids.len(), universe + 1) } else { format!("Added {what}") };
            Ok(json!({"ok": true, "ids": ids, "message": format!("{msg}. Set the first one's DMX address to {first} on the light itself.")}))
        })(),
        ["patch", id, "remove"] => (|| {
            let id: u32 = id.parse().map_err(|_| "bad fixture id")?;
            let r = e.show.patch.iter().position(|f| f.id == id).ok_or("no such light")?;
            e.selected.remove(&id);
            e.show.patch.remove(r);
            for g in &mut e.show.groups {
                g.fixtures.retain(|x| *x != id);
            }
            for fx in &mut e.fx {
                fx.fixtures.retain(|x| *x != id);
            }
            e.fx.retain(|f| !f.fixtures.is_empty());
            e.resize();
            Ok(json!({"ok": true}))
        })(),
        ["patch", id, "copy"] => (|| {
            let id: u32 = id.parse().map_err(|_| "bad fixture id")?;
            let new = e.show.add_another(id)?;
            e.resize();
            Ok(json!({"ok": true, "id": new}))
        })(),
        ["patch", id, "address"] => (|| {
            let id: u32 = id.parse().map_err(|_| "bad fixture id")?;
            let universes = e.show.settings.universes.max(1);
            let f = e.show.patch.iter_mut().find(|f| f.id == id).ok_or("no such light")?;
            if let Some(u) = b.get("universe").and_then(|v| v.as_u64()) {
                if u < 1 || u as usize > universes {
                    return Err(format!("universe must be 1-{universes}"));
                }
                f.universe = u as usize - 1;
            }
            if let Some(a) = b.get("address").and_then(|v| v.as_u64()) {
                if !(1..=512).contains(&a) {
                    return Err("the address must be 1-512".into());
                }
                f.address = a as u16;
            }
            let n = { let f = e.show.fixture(id).unwrap(); e.show.def_of(f).channel_count().max(1) };
            let f = e.show.fixture(id).unwrap();
            if f.address as usize + n - 1 > 512 {
                return Err(format!("This light needs {n} channels: use an address up to {}", 512 - n + 1));
            }
            e.resize();
            Ok(json!({"ok": true}))
        })(),
        ["settings"] => (|| {
            let s = &mut e.show.settings;
            if let Some(u) = b.get("universes").and_then(|v| v.as_u64()) {
                s.universes = u.clamp(1, 16) as usize;
            }
            if let Some(v) = b.get("autosave_on_exit").and_then(|v| v.as_bool()) {
                s.autosave_on_exit = v;
            }
            e.resize();
            Ok(json!({"ok": true, "save_settings": true}))
        })(),
        _ => return None,
    })
}

/// One of the user's own fixtures changed in the location (a wheel slot): its file in My_Custom_Fixtures follows, the
/// other fields of the file left as they are.
pub fn keep_custom(def: &FixtureDef) {
    let Ok(h) = host() else { return };
    let (dir, _) = h.share_dirs();
    if mothdmx_core::custom::is_custom(def, &dir) {
        let (cw, gw) = (def.color_wheels.clone(), def.gobo_wheels.clone());
        let _ = mothdmx_core::custom::update(&dir, def, |d| {
            d.color_wheels = cw;
            d.gobo_wheels = gw;
        });
    }
}

/// How far one of the user's own fixtures turns and tilts, or which channels aim it, changed in the location: its
/// file follows (its other fields as the file has them).
pub fn keep_ranges(def: &FixtureDef) -> Result<(), String> {
    let h = host()?;
    let (dir, _) = h.share_dirs();
    if !mothdmx_core::custom::is_custom(def, &dir) {
        return Ok(());
    }
    let (pan, tilt) = (def.pan_range, def.tilt_range);
    let aim = [R::Pan, R::PanFine, R::Tilt, R::TiltFine];
    let roles: Vec<R> = def.channels.iter().map(|c| c.role).collect();
    mothdmx_core::custom::update(&dir, def, |d| {
        d.pan_range = pan;
        d.tilt_range = tilt;
        // the aiming channels as the location has them (one may have become "Generic": it did nothing)
        for (c, r) in d.channels.iter_mut().zip(roles) {
            if aim.contains(&c.role) || aim.contains(&r) {
                c.role = r;
            }
        }
    })
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// After `settings` changed the engine: keep them in the location file (outside the engine lock).
pub fn keep_settings() -> Result<(), String> {
    host()?.save_settings()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::show::Show;

    /// A program with a library of one light and a location that is never saved.
    struct Fake(Arc<Vec<FixtureDef>>);
    impl Host for Fake {
        fn location(&self) -> LocationNow {
            LocationNow { name: "Test".into(), ..Default::default() }
        }
        fn locations(&self) -> Vec<String> {
            vec!["Test".into()]
        }
        fn save(&self, name: Option<String>) -> Result<String, String> {
            Ok(format!("Saved {}", name.unwrap_or_default()))
        }
        fn switch(&self, _: Switch, how: IfUnsaved) -> Result<String, String> {
            if how == IfUnsaved::Ask { Err(UNSAVED.into()) } else { Ok("Opened".into()) }
        }
        fn library(&self) -> Arc<Vec<FixtureDef>> {
            self.0.clone()
        }
        fn is_custom(&self, _: &FixtureDef) -> bool {
            false
        }
        fn set_interface(&self, _: InterfaceConfig) -> Result<String, String> {
            Ok("Output: x".into())
        }
        fn save_settings(&self) -> Result<(), String> {
            Ok(())
        }
        fn share_dirs(&self) -> (std::path::PathBuf, std::path::PathBuf) {
            ("/nonexistent/c".into(), "/nonexistent/g".into())
        }
        fn open_shared(&self, _: Vec<u8>, _: IfUnsaved) -> Result<String, String> {
            Ok("Opened".into())
        }
        fn save_fixture(&self, _: FixtureDef) -> Result<String, String> {
            Ok("/nonexistent/c/x.json".into())
        }
    }

    /// Lights added from the library from the phone, given addresses, copied and removed; the location's questions.
    #[test]
    fn lights_and_locations_from_the_phone() {
        set_host(Arc::new(Fake(Arc::new(vec![FixtureDef::generic_rgb()]))));
        let mut e = Engine::new(Show::default());
        let post = |e: &mut Engine, path: &str, b: Value| apply(e, &path.split('/').collect::<Vec<_>>(), &b).unwrap();
        let r = post(&mut e, "patch/add", json!({"lib": 0, "count": 3, "group": true})).unwrap();
        assert_eq!(r["ids"].as_array().unwrap().len(), 3);
        assert_eq!(e.show.groups.len(), 1);
        assert!(post(&mut e, "patch/add", json!({"lib": 5})).is_err());
        assert!(post(&mut e, "patch/add", json!({"lib": 0, "universe": 9})).is_err());
        let id = e.show.patch[1].id;
        post(&mut e, &format!("patch/{id}/address"), json!({"address": 100})).unwrap();
        assert_eq!(e.show.fixture(id).unwrap().address, 100);
        assert!(post(&mut e, &format!("patch/{id}/address"), json!({"address": 511})).is_err(), "4 channels don't fit at 511");
        let copy = post(&mut e, &format!("patch/{id}/copy"), json!({})).unwrap()["id"].as_u64().unwrap() as u32;
        assert!(e.show.fixture(copy).is_some());
        e.selected.insert(id);
        post(&mut e, &format!("patch/{id}/remove"), json!({})).unwrap();
        assert!(e.show.fixture(id).is_none() && e.selected.is_empty() && !e.show.groups[0].fixtures.contains(&id));
        post(&mut e, "settings", json!({"universes": 3})).unwrap();
        assert_eq!(e.show.settings.universes, 3);
        let r = apply_unlocked(&["location", "open"], &json!({"name": "Test"})).unwrap().unwrap();
        assert_eq!(r["unsaved"], true, "unsaved changes: the remote asks first");
        let r = apply_unlocked(&["location", "open"], &json!({"name": "Test", "unsaved": "discard"})).unwrap().unwrap();
        assert_eq!(r["ok"], true);
        assert!(apply_unlocked(&["location", "save"], &json!({"name": "../x"})).unwrap().unwrap()["message"].as_str().unwrap().ends_with("x"));
        assert!(apply_unlocked(&["output"], &json!({"interface": {"kind": "Virtual"}})).unwrap().is_ok());
        assert_eq!(get(&std::sync::Mutex::new(e), &["library"]).unwrap().unwrap()["count"], 1);
    }

    #[test]
    fn location_names_stay_in_their_folder() {
        assert_eq!(file_name("  Party at Sam's ").unwrap(), "Party at Sam's");
        assert_eq!(file_name("../../etc/passwd").unwrap(), "etcpasswd");
        assert_eq!(file_name("C:\\x").unwrap(), "Cx");
        assert!(file_name(" .. ").is_err());
    }
}
