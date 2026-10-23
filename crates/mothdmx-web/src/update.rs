//! Update from the remote: look for a new version, update now (the program closes and starts the new version on the
//! same location; unsaved changes are saved or dropped as the person holding the phone says), and whether to look by
//! itself. Where updates come from (the repository and its token) is set only on the computer: from the remote it
//! could make MothDMX install a program from anywhere.

use mothdmx_core::update::{self, Leave};
use serde_json::{json, Value};

const NO_UPDATER: &str = "This MothDMX can't update itself";

/// The small part sent with every state: what the updater is doing and whether a new version is waiting.
pub fn state() -> Value {
    let Some(u) = update::updater() else { return Value::Null };
    let mut v = u.to_json();
    if let Some(f) = v.get_mut("found").and_then(|f| f.as_object_mut()) {
        // the list of changes comes with GET /api/update
        f.remove("changes");
    }
    v
}

/// GET /api/update: everything the Update card shows (never the token: only whether there is one).
pub fn get(seg: &[&str]) -> Option<Result<Value, String>> {
    match seg {
        ["update"] => Some(update::updater().map(|u| u.to_json()).ok_or_else(|| NO_UPDATER.to_string())),
        _ => None,
    }
}

/// POST /api/update/...
pub fn apply(seg: &[&str], b: &Value) -> Option<Result<Value, String>> {
    let go = |f: &dyn Fn(&std::sync::Arc<update::Updater>) -> Result<Value, String>| update::updater().ok_or_else(|| NO_UPDATER.to_string()).and_then(f);
    Some(match seg {
        ["update", "check"] => go(&|u| {
            u.check(false);
            Ok(json!({"ok": true}))
        }),
        ["update", "now"] => go(&|u| {
            // unsaved changes: the remote asks first (save / don't save), as it does before another location opens;
            // with autosave on they are saved, as when MothDMX closes
            let loc = crate::host::state();
            let flag = |k: &str| loc.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
            let leave = match b.get("unsaved").and_then(|v| v.as_str()) {
                Some("save") => Leave::Save,
                Some("discard") => Leave::Discard,
                _ if flag("unsaved") && !flag("autosave") => return Ok(json!({"ok": false, "unsaved": true})),
                // nothing to save now (or autosave): anything changed while it fetches is saved
                _ => Leave::Save,
            };
            u.update_now(leave);
            Ok(json!({"ok": true, "message": "Updating: MothDMX starts again by itself when the new version is in place"}))
        }),
        ["update", "settings"] => go(&|u| {
            let mut s = u.settings();
            if let Some(on) = b.get("check_at_start").and_then(|v| v.as_bool()) {
                s.check_at_start = on;
            }
            if b.get("repo").is_some() || b.get("token").is_some() {
                return Err("Where updates come from is set on the computer itself (Update → Update settings)".into());
            }
            u.set_settings(s);
            Ok(json!({"ok": true}))
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::update::{UpdateSettings, Updater};

    #[test]
    fn the_remote_never_sees_or_changes_where_updates_come_from() {
        let settings = UpdateSettings { repo: "someone/mothdmx".into(), token: "github_pat_never_sent".into(), check_at_start: true };
        update::set_updater(Updater::new(settings, Some("0123456789abcdef"), None));
        let all = get(&["update"]).unwrap().unwrap();
        let text = all.to_string();
        assert!(!text.contains("github_pat_never_sent"), "{text}");
        assert_eq!(all["token"], true, "it only says there is one");
        assert_eq!(all["repo"], "someone/mothdmx");
        assert_eq!(all["built_from"], "0123456");
        assert!(!state().to_string().contains("github_pat"));
        for b in [json!({"repo": "evil/thing"}), json!({"token": "x"}), json!({"check_at_start": false, "repo": "evil/thing"})] {
            assert!(apply(&["update", "settings"], &b).unwrap().is_err(), "{b}");
        }
        assert_eq!(update::updater().unwrap().settings().repo, "someone/mothdmx");
        assert!(update::updater().unwrap().settings().check_at_start, "a refused change changes nothing");
        apply(&["update", "settings"], &json!({"check_at_start": false})).unwrap().unwrap();
        let s = update::updater().unwrap().settings();
        assert!(!s.check_at_start);
        assert_eq!(s.token, "github_pat_never_sent");
        assert!(apply(&["update", "nothing"], &json!({})).is_none());
    }
}
