//! Custom fixture library ("My_Custom_Fixtures"): fixtures made with the Fixture
//! Creator, stored as JSON next to MothDMX's settings and listed before the
//! fixture library.

use crate::fixture::FixtureDef;
use anyhow::Result;
use std::path::{Path, PathBuf};

pub const FOLDER: &str = "My_Custom_Fixtures";

/// File name for a definition: "Manufacturer - Model.json" with unsafe characters removed.
pub fn file_name(def: &FixtureDef) -> String {
    let raw = if def.manufacturer.trim().is_empty() { def.model.clone() } else { format!("{} - {}", def.manufacturer.trim(), def.model.trim()) };
    let clean: String = raw.chars().map(|c| if c.is_alphanumeric() || " -_().+".contains(c) { c } else { '_' }).collect();
    format!("{}.json", clean.trim())
}

pub fn save(dir: &Path, def: &FixtureDef) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(file_name(def));
    let mut d = def.clone();
    d.source = Some(path.display().to_string());
    std::fs::write(&path, serde_json::to_vec_pretty(&d)?)?;
    Ok(path)
}

/// Change a custom fixture's file without overwriting the rest of it with an older copy (a location keeps its own copy
/// of a fixture, which may be older than the file): read the file `def` came from, `change` it, write it back. When
/// there is no such file yet, `def` itself is changed and saved.
pub fn update(dir: &Path, def: &FixtureDef, change: impl FnOnce(&mut FixtureDef)) -> Result<PathBuf> {
    let path = def.source.as_ref().map(PathBuf::from).filter(|p| p.starts_with(dir) && p.exists());
    let Some(path) = path else {
        let mut d = def.clone();
        change(&mut d);
        return save(dir, &d);
    };
    let mut d: FixtureDef = serde_json::from_slice(&std::fs::read(&path)?)?;
    change(&mut d);
    d.source = Some(path.display().to_string());
    std::fs::write(&path, serde_json::to_vec_pretty(&d)?)?;
    Ok(path)
}

/// All custom fixtures in `dir`, sorted by name. Unreadable files are skipped.
pub fn load_dir(dir: &Path) -> Vec<FixtureDef> {
    let mut v: Vec<FixtureDef> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false))
                .filter_map(|p| {
                    let mut d: FixtureDef = serde_json::from_slice(&std::fs::read(&p).ok()?).ok()?;
                    d.source = Some(p.display().to_string());
                    // made before mode channels were saved
                    if d.mode_channel.is_none() && !d.mode_checked {
                        d.mode_channel = crate::fixture::ModeChannel::detect(&d.channels);
                    }
                    Some(d)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|d| d.display_name().to_lowercase());
    v
}

pub fn is_custom(def: &FixtureDef, dir: &Path) -> bool {
    def.source.as_ref().map(|s| Path::new(s).starts_with(dir)).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{ChannelDef, ChannelRole};

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("mothdmx-custom-{}", std::process::id()));
        let def = FixtureDef {
            manufacturer: "Acme".into(),
            model: "Par 7ch".into(),
            category: "LED PAR".into(),
            channels: vec![ChannelDef { name: "Dimmer".into(), role: ChannelRole::Intensity, ..Default::default() }],
            ..Default::default()
        };
        let p = save(&dir, &def).unwrap();
        assert!(p.ends_with("Acme - Par 7ch.json"));
        let all = load_dir(&dir);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].channels[0].role, ChannelRole::Intensity);
        assert!(is_custom(&all[0], &dir));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Changing one thing of a fixture from an older location copy keeps what the file has that the copy doesn't, and
    /// "no mode channel" set by hand isn't detected again on loading.
    #[test]
    fn updating_keeps_the_newer_file() {
        let dir = std::env::temp_dir().join(format!("mothdmx-custom-upd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ch = |n: &str, r| ChannelDef { name: n.into(), role: r, ..Default::default() };
        let mut d = FixtureDef { manufacturer: "Acme".into(), model: "Spot".into(), channels: vec![ch("Pan", ChannelRole::Pan)], ..Default::default() };
        let p = save(&dir, &d).unwrap();
        let old_copy = FixtureDef { source: Some(p.display().to_string()), ..d.clone() };
        d.channels.push(ch("Tilt", ChannelRole::Tilt));
        d.mode_checked = true;
        save(&dir, &d).unwrap();
        update(&dir, &old_copy, |f| f.pan_range = Some(360)).unwrap();
        let back = &load_dir(&dir)[0];
        assert_eq!((back.channels.len(), back.pan_range, back.mode_channel), (2, Some(360), None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
