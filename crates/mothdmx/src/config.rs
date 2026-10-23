//! Start-up file: which location to open (`%APPDATA%\MothDMX\mothdmx.json` on Windows,
//! `~/.config/mothdmx/mothdmx.json` elsewhere).
//!
//! Every setting (interface, ports, web, autosave, AI) is saved in the location itself (`Show.settings`,
//! `Show.ai`). Older versions kept them here; [`AppConfig::legacy`] moves them into the location once.

use mothdmx_core::show::Settings;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    /// Location (show file) opened at start-up.
    #[serde(default)]
    pub last_location: Option<PathBuf>,
    /// Old versions: global settings, now saved in the location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    /// Old versions: "Autosave location on exit", now in the location's settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autosave_on_exit: Option<bool>,
    /// Old versions: AI settings with a plain-text key, now encrypted in the location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<mothdmx_core::ai::AiSettings>,
    /// How the app looks (the button left of Minimise: light, dark, automatic, show mode). A choice for this
    /// computer, not the location: None = never picked (light).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<crate::ui::theme::Mode>,
    /// The first version only had light / dark (`theme` replaces it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark: Option<bool>,
    /// The screen MothDMX opens on (Setup → Screen), also for this computer: None = the main screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<ScreenChoice>,
    /// Touch mode (big buttons, `ui::touch`), also for this computer: None = by itself on a touchscreen,
    /// Some(true) = always, Some(false) = never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touch: Option<bool>,
    /// Where new versions come from (Update), also for this computer: None = the build's own repository, looking
    /// when MothDMX starts. The access token in it is encrypted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<mothdmx_core::update::UpdateSettings>,
}

/// A screen picked in Setup, told apart by its device path, name and Windows output (`ui::screens::find`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScreenChoice {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub device: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
}

/// Folder for the settings file and the Locations folder.
pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("MOTHDMX_HOME") {
        return PathBuf::from(d);
    }
    named_dir("MothDMX", "mothdmx")
}

/// The app's folder under its name (`%APPDATA%\<win>`, else `$XDG_CONFIG_HOME/<unix>` or `~/.config/<unix>`).
fn named_dir(win: &str, unix: &str) -> PathBuf {
    #[cfg(windows)]
    if let Ok(a) = std::env::var("APPDATA") {
        return PathBuf::from(a).join(win);
    }
    let _ = win;
    if let Ok(x) = std::env::var("XDG_CONFIG_HOME") {
        if !x.is_empty() {
            return PathBuf::from(x).join(unix);
        }
    }
    if let Ok(h) = std::env::var("HOME") {
        return PathBuf::from(h).join(".config").join(unix);
    }
    PathBuf::from(".")
}

pub fn locations_dir() -> PathBuf {
    data_dir().join("Locations")
}

pub fn file() -> PathBuf {
    data_dir().join("mothdmx.json")
}

impl AppConfig {
    /// Settings an older version stored here, to move into the location.
    pub fn has_legacy(&self) -> bool {
        self.settings.is_some() || self.autosave_on_exit.is_some() || self.ai.is_some()
    }

    /// Forget the old global settings once the location holds them (removes the plain-text key).
    pub fn clear_legacy() -> Result<(), String> {
        Self::update(|c| {
            c.settings = None;
            c.autosave_on_exit = None;
            c.ai = None;
        })
    }

    /// The look picked last (light when never picked).
    pub fn theme_mode(&self) -> crate::ui::theme::Mode {
        use crate::ui::theme::Mode;
        self.theme.unwrap_or(if self.dark == Some(true) { Mode::Dark } else { Mode::Light })
    }

    pub fn load() -> Self {
        std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        std::fs::create_dir_all(data_dir())?;
        // write-then-rename so a crash never leaves a half-written file
        let tmp = file().with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, file())?;
        Ok(())
    }

    /// Update one field and save, reporting (not panicking on) errors.
    pub fn update(f: impl FnOnce(&mut AppConfig)) -> Result<(), String> {
        let mut c = Self::load();
        f(&mut c);
        c.save().map_err(|e| format!("could not save settings to {}: {e}", file().display()))
    }
}

/// Which settings came from command-line flags for this run only.
#[derive(Debug, Clone, Copy, Default)]
pub struct CliOverrides {
    pub interface: bool,
    pub remote_port: bool,
    pub remote_enabled: bool,
    pub web_port: bool,
    pub web_pin: bool,
    pub web_enabled: bool,
}

/// The settings to write to disk: current values, except fields that only came
/// from command-line flags, which keep their stored (base) value.
pub fn persistable(current: &Settings, base: &Settings, o: &CliOverrides) -> Settings {
    let mut s = current.clone();
    if o.interface {
        s.interface = base.interface.clone();
    }
    if o.remote_port {
        s.remote_port = base.remote_port;
    }
    if o.remote_enabled {
        s.remote_enabled = base.remote_enabled;
    }
    if o.web_port {
        s.web_port = base.web_port;
    }
    if o.web_pin {
        s.web_pin = base.web_pin.clone();
    }
    if o.web_enabled {
        s.web_enabled = base.web_enabled;
    }
    s
}
