//! "Share my setup": one file holding a location's lights, room and looks, to give to a friend or post on Discord.
//! It never holds what belongs to this computer or this person: API keys and AI settings, the DMX interface, ports and
//! web PIN, the microphone's name, folders on this computer, or song recognition (it sends sound away, so the other
//! person switches it on themselves). Reading one back treats it as a stranger's file: those parts are wiped again,
//! the lights are checked, and only plain PNG pictures with plain names are written.

use crate::custom;
use crate::fixture::FixtureDef;
use crate::show::{Settings, Show};
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file's extension: "Home.mothsetup".
pub const EXT: &str = "mothsetup";
/// What the file says it is, so another JSON file is never taken for one.
const KIND: &str = "MothDMX setup";
/// The newest file version this MothDMX reads.
pub const VERSION: u32 = 1;
/// A setup file bigger than this isn't read (a big rig with gobo pictures is a few MB).
pub const MAX_BYTES: usize = 64 << 20;
/// A gobo picture bigger than this is left out.
const MAX_PICTURE: usize = 4 << 20;
/// The folder gobo pictures made with AI are kept in, as wheel slots name it ("My_Gobos\name.png").
pub const GOBO_FOLDER: &str = "My_Gobos";

/// What goes into the file besides the lights and the room (those always go).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Include {
    /// Scenes, shows, override buttons, drawn moves, the touch page.
    pub looks: bool,
    /// The Auto DJ's style and what it learned the user loves.
    pub autodj: bool,
    /// Looks loved during songs, by song name.
    pub songs: bool,
    /// Gobo pictures made with AI that the lights' wheels use.
    pub gobos: bool,
}

impl Default for Include {
    fn default() -> Self {
        Include { looks: true, autodj: true, songs: false, gobos: true }
    }
}

/// A shared setup, as the file holds it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Setup {
    pub kind: String,
    pub version: u32,
    /// The MothDMX version that made it.
    #[serde(default)]
    pub made_with: String,
    #[serde(default)]
    pub name: String,
    /// A line from the person sharing it ("4 heads over the decks, PARs on the walls").
    #[serde(default)]
    pub note: String,
    pub show: Show,
    /// Which of `show.library` were made in the Fixture Creator: they go into the other person's own fixtures too.
    #[serde(default)]
    pub custom: Vec<usize>,
    #[serde(default)]
    pub gobos: Vec<Picture>,
}

/// A gobo picture carried in the file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Picture {
    /// The file name in My_Gobos ("Swoosh 1.png").
    pub name: String,
    /// The PNG, base64.
    pub png: String,
}

/// Make a setup from the location `show`. `custom_dir` is My_Custom_Fixtures (to tell which fixtures were made here),
/// `gobo_dir` My_Gobos.
pub fn make(show: &Show, name: &str, note: &str, inc: Include, custom_dir: &Path, gobo_dir: &Path) -> Setup {
    let mut s = show.clone();
    let custom: Vec<usize> = s.library.iter().enumerate().filter(|(_, d)| custom::is_custom(d, custom_dir)).map(|(i, _)| i).collect();
    if !inc.looks {
        let empty = Show::default();
        s.sequences = empty.sequences;
        s.cue = empty.cue;
        s.buttons = empty.buttons;
        s.cuelists = empty.cuelists;
        s.submasters = empty.submasters;
        s.timelines = empty.timelines;
        s.patterns = empty.patterns;
        s.touch = empty.touch;
        s.favorite = None;
    }
    // what each light does in the Auto DJ belongs to the rig, so it always goes
    let roles = std::mem::take(&mut s.autodj.roles);
    if !inc.autodj {
        let memory = std::mem::take(&mut s.autodj.memory);
        s.autodj = Default::default();
        s.autodj.memory = memory;
    }
    s.autodj.roles = roles;
    if !inc.songs {
        s.autodj.memory = Default::default();
    }
    let gobos = if inc.gobos { pictures_used(&s.library, gobo_dir) } else { Vec::new() };
    Setup {
        kind: KIND.into(),
        version: VERSION,
        made_with: env!("CARGO_PKG_VERSION").into(),
        name: name.trim().into(),
        note: note.trim().into(),
        show: private_parts_out(s),
        custom,
        gobos,
    }
}

/// Wipe everything that belongs to one computer or one person.
fn private_parts_out(mut s: Show) -> Show {
    s.ai = None;
    s.settings = Settings::default();
    s.autodj.listen = Default::default();
    s.autodj.recognise = false;
    for d in &mut s.library {
        // the file it came from names a folder on this computer (and so the user's name)
        d.source = None;
    }
    s
}

/// The My_Gobos pictures the wheels of `library` use, read from `gobo_dir`.
fn pictures_used(library: &[FixtureDef], gobo_dir: &Path) -> Vec<Picture> {
    let mut names: Vec<String> = library
        .iter()
        .flat_map(|d| d.gobo_wheels.iter().chain(&d.color_wheels))
        .flat_map(|w| &w.slots)
        .filter_map(|s| my_gobo(&s.image))
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .filter_map(|name| {
            let bytes = std::fs::read(gobo_dir.join(&name)).ok()?;
            (bytes.len() <= MAX_PICTURE && is_png(&bytes)).then(|| Picture { png: b64_encode(&bytes), name })
        })
        .collect()
}

/// "My_Gobos\Swoosh 1.png" → "Swoosh 1.png".
fn my_gobo(image: &str) -> Option<String> {
    let mut parts = image.split(['\\', '/']).filter(|p| !p.is_empty());
    let (folder, name) = (parts.next()?, parts.next()?);
    (folder.eq_ignore_ascii_case(GOBO_FOLDER) && parts.next().is_none() && safe_picture_name(name)).then(|| name.to_string())
}

/// A plain picture file name: no folders, nothing Windows refuses, ends in .png.
fn safe_picture_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 120
        && !name.starts_with('.')
        && name.to_ascii_lowercase().ends_with(".png")
        && !name.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// The file's bytes.
pub fn to_bytes(setup: &Setup) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec_pretty(setup)?)
}

/// Read a setup file someone gave us. Errors say what is wrong in plain words.
pub fn read(bytes: &[u8]) -> Result<Setup> {
    if bytes.len() > MAX_BYTES {
        bail!("The file is too big to be a MothDMX setup ({} MB).", bytes.len() >> 20);
    }
    let v: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| anyhow!("This isn't a MothDMX setup file (it can't be read)."))?;
    if v.get("kind").and_then(|k| k.as_str()) != Some(KIND) {
        bail!("This isn't a MothDMX setup file.");
    }
    let version = v.get("version").and_then(|k| k.as_u64()).unwrap_or(0);
    if version > VERSION as u64 {
        bail!("This setup was made with a newer MothDMX. Update MothDMX to open it.");
    }
    let mut setup: Setup = serde_json::from_value(v).map_err(|e| anyhow!("The setup file is damaged: {e}"))?;
    setup.show = private_parts_out(setup.show);
    let n = setup.show.library.len();
    // a light pointing at a fixture the file doesn't have would have no channels
    setup.show.patch.retain(|f| f.def < n);
    setup.custom.retain(|&i| i < n);
    setup.custom.sort_unstable();
    setup.custom.dedup();
    for d in setup.show.library.iter_mut().filter(|d| d.mode_channel.is_none() && !d.mode_checked) {
        d.mode_channel = crate::fixture::ModeChannel::detect(&d.channels);
    }
    let next = setup.show.patch.iter().map(|f| f.id + 1).max().unwrap_or(1);
    setup.show.next_fixture_id = setup.show.next_fixture_id.max(next);
    setup.name = clip(&setup.name, 80);
    setup.note = clip(&setup.note, 600);
    Ok(setup)
}

fn clip(s: &str, n: usize) -> String {
    let s: String = s.chars().filter(|c| !c.is_control() || *c == '\n').collect();
    match s.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", s[..i].trim_end()),
        None => s.trim().to_string(),
    }
}

/// What a setup holds, in numbers, for "What's in it".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub lights: usize,
    /// Kinds of light and how many of each, most first.
    pub kinds: Vec<(String, usize)>,
    pub scenes: usize,
    pub shows: usize,
    pub buttons: usize,
    pub moves: usize,
    /// Auto DJ votes ("Love it" / "Not this one").
    pub votes: u32,
    /// Songs with loved looks.
    pub songs: usize,
    /// Fixtures made in the Fixture Creator.
    pub custom: usize,
    pub gobos: usize,
}

pub fn summary(setup: &Setup) -> Summary {
    let s = &setup.show;
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for f in &s.patch {
        if let Some(d) = s.library.get(f.def) {
            *kinds.entry(d.display_name()).or_default() += 1;
        }
    }
    let mut kinds: Vec<(String, usize)> = kinds.into_iter().collect();
    kinds.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Summary {
        lights: s.patch.len(),
        kinds,
        scenes: s.sequences.len(),
        shows: s.timelines.len(),
        buttons: s.buttons.iter().filter(|b| b.sequence.is_some()).count(),
        moves: s.patterns.len(),
        votes: s.autodj.taste.votes,
        songs: s.autodj.memory.songs.len(),
        custom: setup.custom.len(),
        gobos: setup.gobos.len(),
    }
}

/// What opening a setup put on this computer.
#[derive(Debug, Default)]
pub struct Unpacked {
    pub show: Show,
    /// Fixtures added to My_Custom_Fixtures, by name.
    pub fixtures: Vec<String>,
    /// Gobo pictures added to My_Gobos.
    pub gobos: usize,
}

/// Turn a setup into a location: its Fixture Creator fixtures go into `custom_dir` and its gobo pictures into
/// `gobo_dir`. Nothing of the user's is overwritten: a different fixture or picture with the same name is saved
/// beside it as "… (shared)" and the setup points at that one.
pub fn unpack(setup: Setup, custom_dir: &Path, gobo_dir: &Path) -> Result<Unpacked> {
    let Setup { mut show, custom, gobos, .. } = setup;
    let mut out = Unpacked::default();
    for p in gobos {
        if !safe_picture_name(&p.name) {
            continue;
        }
        let Some(bytes) = b64_decode(&p.png).filter(|b| b.len() <= MAX_PICTURE && is_png(b)) else { continue };
        let Some((name, new)) = place(gobo_dir, &p.name, |old| old == bytes.as_slice()) else { continue };
        if new {
            std::fs::create_dir_all(gobo_dir)?;
            std::fs::write(gobo_dir.join(&name), &bytes)?;
            out.gobos += 1;
        }
        if name != p.name {
            let to = format!("{GOBO_FOLDER}\\{name}");
            for slot in show.library.iter_mut().flat_map(|d| d.gobo_wheels.iter_mut().chain(d.color_wheels.iter_mut())).flat_map(|w| w.slots.iter_mut()) {
                if my_gobo(&slot.image).as_deref() == Some(p.name.as_str()) {
                    slot.image = to.clone();
                }
            }
        }
    }
    for i in custom {
        let def = &mut show.library[i];
        let wanted = custom::file_name(def);
        let same = |old: &[u8]| serde_json::from_slice::<FixtureDef>(old).map(|mut o| {
            o.source = None;
            serde_json::to_value(&o).ok() == serde_json::to_value(&*def).ok()
        });
        let Some((name, new)) = place(custom_dir, &wanted, |old| same(old).unwrap_or(false)) else { continue };
        let path = custom_dir.join(&name);
        if new {
            std::fs::create_dir_all(custom_dir)?;
            let mut d = def.clone();
            d.source = Some(path.display().to_string());
            std::fs::write(&path, serde_json::to_vec_pretty(&d)?)?;
            out.fixtures.push(def.display_name());
        }
        def.source = Some(path.display().to_string());
    }
    out.show = show;
    Ok(out)
}

/// Where `name` goes in `dir`: itself when it's free or holds the same thing (`same`), else "stem (shared).ext",
/// "stem (shared 2).ext"... The bool says whether it still has to be written.
fn place(dir: &Path, name: &str, same: impl Fn(&[u8]) -> bool) -> Option<(String, bool)> {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    (0..100).find_map(|k| {
        let n = match k {
            0 => name.to_string(),
            1 => format!("{stem} (shared).{ext}"),
            _ => format!("{stem} (shared {k}).{ext}"),
        };
        let path: PathBuf = dir.join(&n);
        match std::fs::read(&path) {
            Ok(old) if same(&old) => Some((n, false)),
            Ok(_) => None,
            Err(_) if path.exists() => None,
            Err(_) => Some((n, true)),
        }
    })
}

/// A name for the setup's file: the setup's name without characters file names can't have.
pub fn file_name(name: &str) -> String {
    let clean: String = name.trim().chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect();
    let clean = clean.trim_matches(['.', ' ']).to_string();
    format!("{}.{EXT}", if clean.is_empty() { "My setup".to_string() } else { clean })
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            s.push(if i <= c.len() { B64[(n >> shift & 63) as usize] as char } else { '=' });
        }
    }
    s
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let vals: Vec<u8> = s
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .take_while(|&b| b != b'=')
        .map(|b| B64.iter().position(|&x| x == b).map(|p| p as u8))
        .collect::<Option<_>>()?;
    if vals.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for c in vals.chunks(4) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, &v)| n | (v as u32) << (18 - 6 * i));
        out.extend_from_slice(&n.to_be_bytes()[1..c.len()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{ChannelDef, ChannelRole, PatchedFixture, Wheel, WheelSlot};

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mothdmx-share-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nmade-up picture";

    /// A location with a Creator fixture using a My_Gobos picture, a library fixture, keys and settings of its own.
    fn location(custom_dir: &Path, gobo_dir: &Path) -> Show {
        std::fs::create_dir_all(gobo_dir).unwrap();
        std::fs::write(gobo_dir.join("Swoosh 1.png"), PNG).unwrap();
        let slot = |image: &str| WheelSlot { image: image.into(), ..Default::default() };
        let head = FixtureDef {
            manufacturer: "Acme".into(),
            model: "Spot 9".into(),
            channels: vec![ChannelDef { name: "Pan".into(), role: ChannelRole::Pan, ..Default::default() }],
            gobo_wheels: vec![Wheel { channel: 0, slots: vec![slot("My_Gobos\\Swoosh 1.png"), slot("Generic\\star.gif")] }],
            ..Default::default()
        };
        let path = custom::save(custom_dir, &head).unwrap();
        let mut show = Show::default();
        show.library.push(FixtureDef { source: Some(path.display().to_string()), ..head });
        show.library.push(FixtureDef { manufacturer: "Other".into(), model: "Par".into(), source: Some("/home/someone/lib/par.fxt".into()), ..Default::default() });
        for (id, def) in [(1, 0), (2, 0), (3, 1)] {
            show.patch.push(PatchedFixture {
                id,
                label: format!("Light {id}"),
                def,
                universe: 0,
                address: id as u16 * 10,
                options: Default::default(),
                groups: Vec::new(),
                pos: None,
                mount: Default::default(),
                keep_out: Vec::new(),
            });
        }
        show.next_fixture_id = 4;
        show.settings.web_pin = "4321".into();
        show.settings.remote_port = 4000;
        show.ai = Some(crate::ai::AiSettings::default());
        show.autodj.listen = crate::sound::Listen::Microphone("Studio mic".into());
        show.autodj.recognise = true;
        show.autodj.wild = 222;
        show.autodj.taste.votes = 7;
        show.autodj.memory.songs.insert("Artist - Song".into(), Default::default());
        show.sequences.push(Default::default());
        show
    }

    #[test]
    fn nothing_private_goes_out() {
        let (cd, gd) = (temp("priv-c"), temp("priv-g"));
        let show = location(&cd, &gd);
        let setup = make(&show, "Home", "", Include::default(), &cd, &gd);
        let text = String::from_utf8(to_bytes(&setup).unwrap()).unwrap();
        for private in ["4321", "Studio mic", "/home/someone", cd.to_str().unwrap(), "\"ai\""] {
            assert!(!text.contains(private), "{private} went into the file");
        }
        assert_eq!(setup.show.settings.remote_port, Settings::default().remote_port);
        assert!(!setup.show.autodj.recognise);
        // the rig and the looks go, song memory only when asked
        assert_eq!((setup.show.patch.len(), setup.show.sequences.len(), setup.show.autodj.wild), (3, 1, 222));
        assert!(setup.show.autodj.memory.songs.is_empty());
        assert_eq!(setup.custom, vec![0]);
        assert_eq!(setup.gobos.len(), 1);
        let _ = (std::fs::remove_dir_all(cd), std::fs::remove_dir_all(gd));
    }

    #[test]
    fn leaving_parts_out() {
        let (cd, gd) = (temp("out-c"), temp("out-g"));
        let mut show = location(&cd, &gd);
        show.autodj.roles.insert(1, crate::autodj::Role::Out);
        let inc = Include { looks: false, autodj: false, songs: true, gobos: false };
        let setup = make(&show, "Home", "", inc, &cd, &gd);
        let s = &setup.show;
        assert!(s.sequences.is_empty() && s.timelines.is_empty() && s.patterns.is_empty());
        assert_eq!(s.autodj.wild, crate::autodj::AutoDjSettings::default().wild, "the Auto DJ's style stays home");
        assert_eq!(s.autodj.roles.len(), 1, "what each light does is part of the rig");
        assert_eq!(s.autodj.memory.songs.len(), 1);
        assert!(setup.gobos.is_empty());
        let _ = (std::fs::remove_dir_all(cd), std::fs::remove_dir_all(gd));
    }

    #[test]
    fn opening_on_another_computer() {
        let (cd, gd) = (temp("open-c"), temp("open-g"));
        let show = location(&cd, &gd);
        let bytes = to_bytes(&make(&show, "Club", "PARs on the walls", Include::default(), &cd, &gd)).unwrap();
        // the friend has a different "Acme - Spot 9" and a different Swoosh picture already
        let (fcd, fgd) = (temp("friend-c"), temp("friend-g"));
        std::fs::create_dir_all(&fgd).unwrap();
        std::fs::write(fgd.join("Swoosh 1.png"), b"\x89PNG\r\n\x1a\ntheirs").unwrap();
        custom::save(&fcd, &FixtureDef { manufacturer: "Acme".into(), model: "Spot 9".into(), ..Default::default() }).unwrap();
        let setup = read(&bytes).unwrap();
        let sum = summary(&setup);
        assert_eq!((sum.lights, sum.kinds[0].1, sum.kinds[1].1, sum.custom, sum.gobos, sum.votes), (3, 2, 1, 1, 1, 7));
        assert_eq!((setup.name.as_str(), setup.note.as_str()), ("Club", "PARs on the walls"));
        let got = unpack(setup, &fcd, &fgd).unwrap();
        assert_eq!((got.fixtures.len(), got.gobos), (1, 1));
        assert_eq!(std::fs::read(fgd.join("Swoosh 1.png")).unwrap(), b"\x89PNG\r\n\x1a\ntheirs", "their picture stays");
        assert_eq!(std::fs::read(fgd.join("Swoosh 1 (shared).png")).unwrap(), PNG);
        assert_eq!(got.show.library[0].gobo_wheels[0].slots[0].image, "My_Gobos\\Swoosh 1 (shared).png");
        assert!(got.show.library[0].source.as_deref().unwrap().ends_with("Acme - Spot 9 (shared).json"));
        assert_eq!(custom::load_dir(&fcd).len(), 2, "their own fixture stays");
        // opening it twice adds nothing more
        let again = unpack(read(&bytes).unwrap(), &fcd, &fgd).unwrap();
        assert_eq!((again.fixtures.len(), again.gobos), (0, 0));
        for d in [cd, gd, fcd, fgd] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// A file made to look like a setup can't bring in settings, keys, broken lights or pictures outside My_Gobos.
    #[test]
    fn a_strangers_file_is_checked() {
        assert!(read(b"{\"settings\": {}}").is_err());
        assert!(read(b"not json").is_err());
        let mut v = serde_json::to_value(make(&Show::default(), "x", "", Include::default(), Path::new("/none"), Path::new("/none"))).unwrap();
        v["version"] = 99.into();
        assert!(read(&serde_json::to_vec(&v).unwrap()).unwrap_err().to_string().contains("newer"));
        v["version"] = 1.into();
        v["show"]["settings"]["web_enabled"] = true.into();
        v["show"]["settings"]["remote_port"] = 1.into();
        v["show"]["patch"] = serde_json::json!([{"id": 9, "label": "ghost", "def": 5, "universe": 0, "address": 1,
            "options": serde_json::to_value(crate::fixture::FixtureOptions::default()).unwrap()}]);
        v["custom"] = serde_json::json!([3]);
        v["gobos"] = serde_json::json!([{"name": "..\\..\\evil.png", "png": b64_encode(PNG)}, {"name": "fine.png", "png": b64_encode(b"not a png")}]);
        let setup = read(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(setup.show.settings.remote_port, Settings::default().remote_port);
        assert!(setup.show.patch.is_empty() && setup.custom.is_empty());
        let gd = temp("evil-g");
        let got = unpack(setup, &temp("evil-c"), &gd).unwrap();
        assert_eq!(got.gobos, 0);
        assert!(!gd.exists());
    }

    #[test]
    fn base64_round_trip() {
        for n in 0..10 {
            let bytes: Vec<u8> = (0..n as u8).map(|i| i.wrapping_mul(97)).collect();
            assert_eq!(b64_decode(&b64_encode(&bytes)).unwrap(), bytes);
        }
        assert_eq!(b64_encode(b"Man"), "TWFu");
        assert_eq!(b64_encode(b"Ma"), "TWE=");
        assert!(b64_decode("T!==").is_none());
    }

    #[test]
    fn file_names() {
        assert_eq!(file_name("Club: Friday"), "Club- Friday.mothsetup");
        assert_eq!(file_name("  "), "My setup.mothsetup");
        assert_eq!(my_gobo("My_Gobos\\a.png").as_deref(), Some("a.png"));
        assert_eq!(my_gobo("My_Gobos\\..\\a.png"), None);
        assert_eq!(my_gobo("Generic\\a.png"), None);
    }
}
