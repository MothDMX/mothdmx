//! Updating MothDMX from its GitHub releases: is there a newer version than the one running (`check`), fetch its zip
//! (`download`), read it (`unzip`) and put its files in place of this copy's (`install`). The program restarts itself
//! afterwards. [`Updater`] runs that in the background for the program, shared by its window, the web remote and
//! headless MothDMX (`set_updater` / `updater`).
//!
//! A copy knows the commit it was built from (the program passes it in). The release it compares with is the one
//! tagged [`TAG`] (a build replaced on every publish), else the repository's latest release; its commit is what its
//! tag points at. The zip must hold a program built from that same commit, so a release whose files don't match its
//! tag is never installed (it would offer itself again after every restart).
//!
//! GitHub needs a token for a private repository (read access to its contents); a public one doesn't. The token is
//! kept per computer and encrypted (`secret`), never written in plain text.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Where updates come from when no other repository is set (and the build doesn't name one).
pub const DEFAULT_REPO: &str = "MothDMX/mothdmx";
/// The release replaced on every build.
pub const TAG: &str = "latest";
/// The biggest download taken (the zip is ~15 MB).
const MAX_DOWNLOAD: u64 = 300 * 1024 * 1024;
/// Commit titles listed under a new version.
const MAX_CHANGES: usize = 20;

/// Where updates come from, for this computer (kept in the start-up file, not in a location).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateSettings {
    /// "owner/name" on GitHub; empty = the one this copy was built for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub repo: String,
    /// A GitHub token that can read a private repository; empty for a public one.
    #[serde(
        default,
        skip_serializing_if = "String::is_empty",
        serialize_with = "crate::secret::serialize",
        deserialize_with = "crate::secret::deserialize"
    )]
    pub token: String,
    /// Look for a new version when MothDMX starts (and every few hours while it runs).
    #[serde(default = "yes")]
    pub check_at_start: bool,
}

fn yes() -> bool {
    true
}

impl Default for UpdateSettings {
    fn default() -> Self {
        UpdateSettings { repo: String::new(), token: String::new(), check_at_start: true }
    }
}

impl UpdateSettings {
    /// The repository to look in: the one set, else `built_for` (the build's own), else [`DEFAULT_REPO`].
    pub fn repo_or(&self, built_for: Option<&str>) -> String {
        let r = tidy_repo(&self.repo);
        if !r.is_empty() {
            return r;
        }
        built_for.map(tidy_repo).filter(|r| !r.is_empty()).unwrap_or_else(|| DEFAULT_REPO.into())
    }
}

/// "owner/name" from what the user typed: a full github.com address, a trailing ".git" or slash.
pub fn tidy_repo(s: &str) -> String {
    let s = s.trim().trim_end_matches('/');
    let s = s.split("github.com/").last().unwrap_or(s);
    let s = s.trim_end_matches(".git");
    let parts: Vec<&str> = s.split('/').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        [owner, name, ..] => format!("{owner}/{name}"),
        _ => String::new(),
    }
}

/// What to ask: the repository and the token for it.
#[derive(Debug, Clone)]
pub struct Source {
    pub repo: String,
    pub token: String,
}

/// A file attached to the release.
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub name: String,
    /// The API address that hands out its bytes.
    pub url: String,
    pub size: u64,
}

/// The release found on GitHub.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// The commit its tag points at.
    pub commit: String,
    pub title: String,
    /// "2026-10-23".
    pub published: String,
    pub notes: String,
    /// The zip for this kind of computer (None: the release has none).
    pub asset: Option<Asset>,
    /// What changed between this copy and the release: commit titles, newest first.
    pub changes: Vec<String>,
    /// How many more changed than `changes` lists.
    pub more: usize,
}

/// How this copy compares with the release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Built from the release's commit.
    UpToDate,
    /// The release is newer, or another version (this copy's commit isn't on GitHub, or it doesn't know its own).
    Available,
    /// This copy is newer than the release.
    Newer,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    pub status: Status,
    pub release: Release,
}

/// The GitHub API (`MOTHDMX_UPDATE_URL` points it at a mock for tests).
fn api() -> String {
    std::env::var("MOTHDMX_UPDATE_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| "https://api.github.com".into()).trim_end_matches('/').to_string()
}

fn agent(timeout: Duration) -> ureq::Agent {
    // redirects (a download goes on to GitHub's file store) drop the token: ureq never sends it to another host
    ureq::Agent::config_builder().timeout_global(Some(timeout)).http_status_as_error(false).build().into()
}

fn request(src: &Source, url: &str, accept: &str, timeout: Duration) -> Result<ureq::http::Response<ureq::Body>, String> {
    let mut r = agent(timeout).get(url).header("Accept", accept).header("User-Agent", "MothDMX").header("X-GitHub-Api-Version", "2022-11-28");
    let token = src.token.trim();
    if !token.is_empty() {
        r = r.header("Authorization", &format!("Bearer {token}"));
    }
    r.call().map_err(|e| {
        let e = e.to_string();
        if e.to_lowercase().contains("timeout") || e.to_lowercase().contains("timed out") {
            "GitHub took too long to answer. Try again later.".to_string()
        } else {
            format!("Could not reach GitHub. Check this computer's internet connection. ({e})")
        }
    })
}

/// What a refusal from GitHub means, in words.
fn refused(src: &Source, status: u16, body: &str) -> String {
    let said = serde_json::from_str::<Value>(body).ok().and_then(|v| v.get("message").and_then(|m| m.as_str()).map(str::to_string)).unwrap_or_default();
    match status {
        401 => "GitHub didn't accept the access token. Check it (it may have expired) or make a new one.".into(),
        403 | 429 if said.to_lowercase().contains("rate limit") => {
            "GitHub says this network asked too often. Try again in an hour, or add an access token.".into()
        }
        403 => format!("GitHub refused: {said}. The access token may not be allowed to read github.com/{}.", src.repo),
        404 if src.token.trim().is_empty() => format!(
            "Nothing found at github.com/{}. If the repository is private, add an access token that can read it.",
            src.repo
        ),
        404 => format!("Nothing found at github.com/{}, or the access token can't read it.", src.repo),
        _ => format!("GitHub answered {status}{}", if said.is_empty() { String::new() } else { format!(": {said}") }),
    }
}

fn get_json(src: &Source, path: &str) -> Result<(u16, Value), String> {
    let mut resp = request(src, &format!("{}{path}", api()), "application/vnd.github+json", Duration::from_secs(20))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().with_config().limit(4 * 1024 * 1024).read_to_string().map_err(|e| format!("Reading GitHub's answer failed: {e}"))?;
    if status != 200 {
        return Ok((status, Value::String(text)));
    }
    serde_json::from_str(&text).map(|v| (status, v)).map_err(|e| format!("GitHub sent something unexpected: {e}"))
}

fn ok_json(src: &Source, path: &str) -> Result<Value, String> {
    match get_json(src, path)? {
        (200, v) => Ok(v),
        (s, v) => Err(refused(src, s, v.as_str().unwrap_or(""))),
    }
}

/// The end of a release zip's name for this kind of computer ("…-windows-x64.zip").
pub fn platform_suffix() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("-windows-x64.zip"),
        ("linux", "x86_64") => Some("-linux-x64.zip"),
        _ => None,
    }
}

/// The program's file name inside a release zip.
pub fn program_name() -> &'static str {
    if cfg!(windows) {
        "mothdmx.exe"
    } else {
        "mothdmx"
    }
}

/// The release's zip for this computer.
pub fn pick_asset(assets: &[Asset], suffix: &str) -> Option<Asset> {
    assets.iter().find(|a| a.name.starts_with("MothDMX") && a.name.ends_with(suffix)).cloned()
}

fn release_from(v: &Value) -> Release {
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let assets: Vec<Asset> = v
        .get("assets")
        .and_then(|a| a.as_array())
        .into_iter()
        .flatten()
        .map(|a| Asset {
            name: a.get("name").and_then(|x| x.as_str()).unwrap_or("").into(),
            url: a.get("url").and_then(|x| x.as_str()).unwrap_or("").into(),
            size: a.get("size").and_then(|x| x.as_u64()).unwrap_or(0),
        })
        .collect();
    let title = if s("name").trim().is_empty() { s("tag_name") } else { s("name") };
    Release {
        commit: String::new(),
        title,
        published: s("published_at").chars().take(10).collect(),
        notes: s("body"),
        asset: platform_suffix().and_then(|suf| pick_asset(&assets, suf)),
        changes: Vec::new(),
        more: 0,
    }
}

/// The first line of each commit message in a compare answer, newest first.
pub fn change_titles(compare: &Value) -> Vec<String> {
    let mut v: Vec<String> = compare
        .get("commits")
        .and_then(|c| c.as_array())
        .into_iter()
        .flatten()
        .filter_map(|c| c.pointer("/commit/message").and_then(|m| m.as_str()))
        .map(|m| m.lines().next().unwrap_or("").trim().to_string())
        .filter(|m| !m.is_empty())
        .collect();
    v.reverse();
    v
}

/// Does `own` (a full or short commit) name `commit`?
pub fn same_commit(own: &str, commit: &str) -> bool {
    let (a, b) = (own.trim().to_lowercase(), commit.trim().to_lowercase());
    a.len() >= 7 && b.len() >= 7 && (a.starts_with(&b) || b.starts_with(&a))
}

/// Look for a newer version than the copy built from `own` (None: it doesn't know).
pub fn check(src: &Source, own: Option<&str>) -> Result<Checked, String> {
    let repo = &src.repo;
    if tidy_repo(repo).is_empty() {
        return Err("Set the GitHub repository to update from (owner/name).".into());
    }
    // the rolling build first, else the newest release
    let (rel, tag) = match get_json(src, &format!("/repos/{repo}/releases/tags/{TAG}"))? {
        (200, v) => (v, TAG.to_string()),
        (404, _) => {
            let v = match get_json(src, &format!("/repos/{repo}/releases/latest"))? {
                (200, v) => v,
                // no release at all, or no repository it can see
                (404, _) if matches!(get_json(src, &format!("/repos/{repo}")), Ok((200, _))) => {
                    return Err(format!("github.com/{repo} has no release to update from yet."));
                }
                (s, v) => return Err(refused(src, s, v.as_str().unwrap_or(""))),
            };
            let tag = v.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").to_string();
            (v, tag)
        }
        (s, v) => return Err(refused(src, s, v.as_str().unwrap_or(""))),
    };
    let mut release = release_from(&rel);
    let commit = ok_json(src, &format!("/repos/{repo}/commits/{tag}"))?;
    release.commit = commit.get("sha").and_then(|s| s.as_str()).unwrap_or("").to_string();
    if release.commit.is_empty() {
        return Err("GitHub didn't say which version the release is.".into());
    }
    let Some(own) = own.filter(|o| !o.trim().is_empty()) else {
        return Ok(Checked { status: Status::Available, release });
    };
    if same_commit(own, &release.commit) {
        return Ok(Checked { status: Status::UpToDate, release });
    }
    // what changed since this copy (its commit may not be on GitHub: a build with local changes)
    let status = match get_json(src, &format!("/repos/{repo}/compare/{own}...{}", release.commit)) {
        Ok((200, cmp)) => {
            let titles = change_titles(&cmp);
            let ahead = cmp.get("ahead_by").and_then(|a| a.as_u64()).unwrap_or(titles.len() as u64) as usize;
            release.more = ahead.saturating_sub(titles.len().min(MAX_CHANGES));
            release.changes = titles.into_iter().take(MAX_CHANGES).collect();
            match cmp.get("status").and_then(|s| s.as_str()) {
                Some("identical") => Status::UpToDate,
                Some("behind") => Status::Newer,
                _ => Status::Available,
            }
        }
        _ => Status::Available,
    };
    Ok(Checked { status, release })
}

/// Fetch the release's zip; `got` counts the bytes as they come.
pub fn download(src: &Source, asset: &Asset, got: &AtomicU64) -> Result<Vec<u8>, String> {
    if asset.size > MAX_DOWNLOAD {
        return Err(format!("The download is too big ({} MB).", asset.size / 1_000_000));
    }
    let mut resp = request(src, &asset.url, "application/octet-stream", Duration::from_secs(15 * 60))?;
    let status = resp.status().as_u16();
    if status != 200 {
        let text = resp.body_mut().with_config().limit(64 * 1024).read_to_string().unwrap_or_default();
        return Err(refused(src, status, &text));
    }
    let mut reader = resp.into_body().into_with_config().limit(MAX_DOWNLOAD).reader();
    let mut data = Vec::with_capacity(asset.size as usize);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("The download stopped: {e}"))?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        got.store(data.len() as u64, Ordering::Relaxed);
    }
    if asset.size > 0 && data.len() as u64 != asset.size {
        return Err(format!("The download stopped early ({} of {} bytes). Try again.", data.len(), asset.size));
    }
    Ok(data)
}

// ----------------------------------------------------------------- zip files

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// The files in a zip (stored or deflated; folders left out), each checked against its CRC.
pub fn unzip(data: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let bad = || "The download isn't a readable zip file.".to_string();
    // the end of central directory record: the last one in the final 64 KiB
    let from = data.len().saturating_sub(22 + 65_535);
    let end = (from..data.len().saturating_sub(21)).rev().find(|&i| u32_at(data, i) == Some(0x0605_4b50)).ok_or_else(bad)?;
    let count = u16_at(data, end + 10).ok_or_else(bad)? as usize;
    let mut at = u32_at(data, end + 16).ok_or_else(bad)? as usize;
    let mut out = Vec::new();
    for _ in 0..count {
        if u32_at(data, at) != Some(0x0201_4b50) {
            return Err(bad());
        }
        let method = u16_at(data, at + 10).ok_or_else(bad)?;
        let crc = u32_at(data, at + 16).ok_or_else(bad)?;
        let packed = u32_at(data, at + 20).ok_or_else(bad)? as usize;
        let size = u32_at(data, at + 24).ok_or_else(bad)? as usize;
        let (n, x, c) = (u16_at(data, at + 28).ok_or_else(bad)? as usize, u16_at(data, at + 30).ok_or_else(bad)? as usize, u16_at(data, at + 32).ok_or_else(bad)? as usize);
        let local = u32_at(data, at + 42).ok_or_else(bad)? as usize;
        let name = String::from_utf8_lossy(data.get(at + 46..at + 46 + n).ok_or_else(bad)?).replace('\\', "/");
        at += 46 + n + x + c;
        if name.ends_with('/') {
            continue;
        }
        if u32_at(data, local) != Some(0x0403_4b50) {
            return Err(bad());
        }
        let start = local + 30 + u16_at(data, local + 26).ok_or_else(bad)? as usize + u16_at(data, local + 28).ok_or_else(bad)? as usize;
        let raw = data.get(start..start + packed).ok_or_else(bad)?;
        let bytes = match method {
            0 => raw.to_vec(),
            8 => {
                let mut v = Vec::with_capacity(size);
                flate2::read::DeflateDecoder::new(raw).take(size as u64 + 1).read_to_end(&mut v).map_err(|_| bad())?;
                v
            }
            m => return Err(format!("The zip uses a kind of compression MothDMX can't read ({m}).")),
        };
        let mut sum = flate2::Crc::new();
        sum.update(&bytes);
        if bytes.len() != size || sum.sum() != crc {
            return Err(format!("{name} in the download is damaged. Try again."));
        }
        out.push((name, bytes));
    }
    Ok(out)
}

// ----------------------------------------------------------------- putting the files in place

/// The files of a release zip to put next to the program: those in its top folder ("MothDMX/…"), by file name.
/// Anything in a deeper folder, or a name that could reach outside the program's folder, is left out.
pub fn program_files(files: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
    files
        .into_iter()
        .filter_map(|(name, bytes)| {
            let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
            let file = match parts.as_slice() {
                [file] | [_, file] => *file,
                _ => return None,
            };
            let ok = !file.starts_with('.') && !file.contains(':') && !file.contains('\\');
            ok.then(|| (file.to_string(), bytes))
        })
        .collect()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// Is `bytes` a program for this computer, built from `commit`?
pub fn check_program(bytes: &[u8], commit: &str) -> Result<(), String> {
    let magic: &[u8] = if cfg!(windows) { b"MZ" } else if cfg!(target_os = "linux") { b"\x7fELF" } else { b"" };
    if bytes.len() < 1024 || !bytes.starts_with(magic) {
        return Err("The download doesn't hold a MothDMX program for this computer.".into());
    }
    if !contains(bytes, commit.as_bytes()) {
        return Err("The program in the download wasn't built from the version the release says. Nothing was changed; \
                    the release needs building again."
            .into());
    }
    Ok(())
}

/// What `install` did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Installed {
    /// Files replaced or added.
    pub changed: Vec<String>,
    /// Where the copy that was running now is (to go back to by hand).
    pub previous: Option<PathBuf>,
    /// The new program, to start (the running one's own path follows it to its new name on Linux).
    pub program: PathBuf,
}

/// "mothdmx.exe" → "mothdmx-previous.exe".
pub fn previous_name(exe: &Path) -> PathBuf {
    let stem = exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "mothdmx".into());
    let name = match exe.extension() {
        Some(x) => format!("{stem}-previous.{}", x.to_string_lossy()),
        None => format!("{stem}-previous"),
    };
    exe.with_file_name(name)
}

/// Put a release's files (`program_files`) in place of the running program `exe` and the files next to it. The
/// running program is renamed to `previous_name` (a program can't be overwritten while it runs, but it can be
/// renamed); every new file is written first, so a full disk or a folder MothDMX can't write to changes nothing.
pub fn install(files: &[(String, Vec<u8>)], exe: &Path, commit: &str) -> Result<Installed, String> {
    let dir = exe.parent().ok_or("MothDMX can't tell which folder it is in.")?;
    let program = files.iter().find(|(n, _)| n.eq_ignore_ascii_case(program_name())).ok_or("The download has no MothDMX program in it.")?;
    check_program(&program.1, commit)?;
    // where each file goes: the program over the running one (whatever it is called), the rest by name
    let plan: Vec<(PathBuf, &[u8], bool)> = files
        .iter()
        .map(|(n, b)| if n.eq_ignore_ascii_case(program_name()) { (exe.to_path_buf(), b.as_slice(), true) } else { (dir.join(n), b.as_slice(), false) })
        .filter(|(to, b, is_exe)| *is_exe || std::fs::read(to).map_or(true, |old| old != *b))
        .collect();
    let new_of = |p: &Path| {
        let mut s = p.as_os_str().to_owned();
        s.push(".update-new");
        PathBuf::from(s)
    };
    let cant_write = |e: std::io::Error| {
        format!(
            "MothDMX can't write to its folder ({}): {e}. Move the MothDMX folder somewhere you can write to (Documents, \
             say) and start it from there.",
            dir.display()
        )
    };
    let clean = |plan: &[(PathBuf, &[u8], bool)]| {
        for (to, _, _) in plan {
            let _ = std::fs::remove_file(new_of(to));
        }
    };
    for (to, bytes, _) in &plan {
        if let Err(e) = std::fs::write(new_of(to), bytes) {
            clean(&plan);
            return Err(cant_write(e));
        }
    }
    let mut done = Installed { program: exe.to_path_buf(), ..Default::default() };
    // the program first: the running one becomes the previous copy
    if let Some((to, _, _)) = plan.iter().find(|p| p.2) {
        let prev = previous_name(to);
        let _ = std::fs::remove_file(&prev);
        if let Err(e) = std::fs::rename(to, &prev) {
            clean(&plan);
            return Err(format!("The running program couldn't be set aside ({e}). Nothing was changed."));
        }
        if let Err(e) = std::fs::rename(new_of(to), to) {
            let _ = std::fs::rename(&prev, to);
            clean(&plan);
            return Err(format!("The new program couldn't be put in place ({e}). Nothing was changed."));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(to, std::fs::Permissions::from_mode(0o755));
        }
        done.previous = Some(prev);
        done.changed.push(to.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    }
    for (to, _, _) in plan.iter().filter(|p| !p.2) {
        let name = to.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        // a file in use (a DLL the program loaded) can't be replaced, but it can be renamed out of the way
        let moved = std::fs::rename(new_of(to), to).or_else(|_| {
            let mut old = to.as_os_str().to_owned();
            old.push(".previous");
            let _ = std::fs::remove_file(&old);
            std::fs::rename(to, &old).and_then(|_| std::fs::rename(new_of(to), to))
        });
        match moved {
            Ok(()) => done.changed.push(name),
            Err(e) => {
                let _ = std::fs::remove_file(new_of(to));
                return Err(format!("The new program is in place, but {name} couldn't be updated ({e}). Restart MothDMX and update again."));
            }
        }
    }
    Ok(done)
}

// ----------------------------------------------------------------- the program's updater

/// The first look after start (the location and the output start first).
const FIRST_LOOK: Duration = Duration::from_secs(8);
/// Then every so often while MothDMX runs.
const LOOK_EVERY: Duration = Duration::from_secs(6 * 3600);

/// What the updater is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Checking,
    Fetching,
    /// The new version is in place: the program closes and starts it.
    Ready,
}

/// What happens to unsaved changes when the program closes for the new version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    /// As when closing it any other way (the window asks).
    Ask,
    Save,
    Discard,
}

/// The updater's state at one moment.
#[derive(Debug, Clone)]
pub struct View {
    pub phase: Phase,
    pub found: Option<Checked>,
    pub problem: Option<String>,
    /// The problem came from something the user asked for (not a look the program made by itself).
    pub loud: bool,
    /// Bytes fetched so far and the download's size.
    pub got: u64,
    pub total: u64,
    pub ready: Option<Installed>,
    pub settings: UpdateSettings,
    /// The repository it looks in.
    pub repo: String,
}

impl View {
    /// A new version is waiting.
    pub fn available(&self) -> bool {
        self.found.as_ref().is_some_and(|c| c.status == Status::Available)
    }
}

struct Inner {
    settings: UpdateSettings,
    settings_changed: bool,
    phase: Phase,
    found: Option<Checked>,
    problem: Option<String>,
    quiet: bool,
    looked: Option<Instant>,
    started: Instant,
    total: u64,
    ready: Option<Installed>,
    then_update: bool,
    leave: Leave,
}

/// Looks for, fetches and installs new versions in the background; the program shows `view`, keeps changed settings
/// (`take_changed_settings`) and restarts once the phase is Ready.
pub struct Updater {
    /// The commit this copy was built from, and the repository the build updates from.
    own: Option<String>,
    built_for: Option<String>,
    inner: Mutex<Inner>,
    got: AtomicU64,
    /// Called when something changed (the window repaints).
    wake: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
}

static UPDATER: OnceLock<Arc<Updater>> = OnceLock::new();

/// The program's updater (once, at start).
pub fn set_updater(u: Arc<Updater>) {
    let _ = UPDATER.set(u);
}

pub fn updater() -> Option<&'static Arc<Updater>> {
    UPDATER.get()
}

fn short(commit: &str) -> &str {
    &commit[..commit.len().min(7)]
}

impl Updater {
    pub fn new(settings: UpdateSettings, own: Option<&str>, built_for: Option<&str>) -> Arc<Updater> {
        Arc::new(Updater {
            own: own.map(str::to_string),
            built_for: built_for.map(str::to_string),
            inner: Mutex::new(Inner {
                settings,
                settings_changed: false,
                phase: Phase::Idle,
                found: None,
                problem: None,
                quiet: false,
                looked: None,
                started: Instant::now(),
                total: 0,
                ready: None,
                then_update: false,
                leave: Leave::Ask,
            }),
            got: AtomicU64::new(0),
            wake: Mutex::new(None),
        })
    }

    pub fn set_wake(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.wake.lock().unwrap() = Some(Box::new(f));
    }

    fn woken(&self) {
        if let Some(f) = self.wake.lock().unwrap().as_ref() {
            f();
        }
    }

    /// The commit this copy was built from.
    pub fn own(&self) -> Option<&str> {
        self.own.as_deref()
    }

    pub fn source(&self) -> Source {
        let i = self.inner.lock().unwrap();
        Source { repo: i.settings.repo_or(self.built_for.as_deref()), token: i.settings.token.trim().to_string() }
    }

    pub fn view(&self) -> View {
        let repo = self.source().repo;
        let i = self.inner.lock().unwrap();
        View {
            phase: i.phase,
            found: i.found.clone(),
            problem: i.problem.clone(),
            loud: !i.quiet,
            got: self.got.load(Ordering::Relaxed),
            total: i.total,
            ready: i.ready.clone(),
            settings: i.settings.clone(),
            repo,
        }
    }

    pub fn settings(&self) -> UpdateSettings {
        self.inner.lock().unwrap().settings.clone()
    }

    pub fn set_settings(&self, s: UpdateSettings) {
        let mut i = self.inner.lock().unwrap();
        if i.settings != s {
            i.settings = s;
            i.settings_changed = true;
        }
    }

    /// Settings changed since the last call, for the program to keep.
    pub fn take_changed_settings(&self) -> Option<UpdateSettings> {
        let mut i = self.inner.lock().unwrap();
        std::mem::take(&mut i.settings_changed).then(|| i.settings.clone())
    }

    /// What to do with unsaved changes on the way out.
    pub fn leave(&self) -> Leave {
        self.inner.lock().unwrap().leave
    }

    /// Something went wrong on the way out (the location couldn't be saved): the new version waits for a restart.
    pub fn problem(&self, why: String) {
        let mut i = self.inner.lock().unwrap();
        i.problem = Some(why);
        i.quiet = false;
    }

    /// Look on GitHub (`quiet`: by itself, so a problem isn't put in front of anyone).
    pub fn check(self: &Arc<Self>, quiet: bool) {
        {
            let mut i = self.inner.lock().unwrap();
            if i.phase != Phase::Idle {
                return;
            }
            i.phase = Phase::Checking;
            i.quiet = quiet;
            i.problem = None;
        }
        let me = self.clone();
        let src = self.source();
        std::thread::spawn(move || {
            let res = check(&src, me.own.as_deref());
            let go = {
                let mut i = me.inner.lock().unwrap();
                i.phase = Phase::Idle;
                i.looked = Some(Instant::now());
                let go = std::mem::take(&mut i.then_update);
                match res {
                    Ok(c) => {
                        let go = go && c.status == Status::Available;
                        i.found = Some(c);
                        go
                    }
                    Err(e) => {
                        i.problem = Some(e);
                        false
                    }
                }
            };
            if go {
                let leave = me.leave();
                me.update_now(leave);
            }
            me.woken();
        });
        self.woken();
    }

    /// Fetch the new version and put it in place (looking first when nothing was found yet).
    pub fn update_now(self: &Arc<Self>, leave: Leave) {
        let (asset, commit) = {
            let mut i = self.inner.lock().unwrap();
            if matches!(i.phase, Phase::Fetching | Phase::Ready) {
                return;
            }
            i.leave = leave;
            let found = i.found.clone().filter(|c| c.status == Status::Available);
            let Some(found) = found else {
                if i.phase == Phase::Checking {
                    i.then_update = true;
                    return;
                }
                drop(i);
                self.inner.lock().unwrap().then_update = true;
                return self.check(false);
            };
            let Some(asset) = found.release.asset.clone() else {
                i.problem = Some(no_download());
                i.quiet = false;
                return;
            };
            i.phase = Phase::Fetching;
            i.total = asset.size;
            i.problem = None;
            i.quiet = false;
            (asset, found.release.commit)
        };
        self.got.store(0, Ordering::Relaxed);
        let me = self.clone();
        let src = self.source();
        std::thread::spawn(move || {
            let res = std::env::current_exe()
                .map_err(|e| format!("MothDMX can't tell where its program is ({e})."))
                .and_then(|exe| {
                    let zip = download(&src, &asset, &me.got)?;
                    install(&program_files(unzip(&zip)?), &exe, &commit)
                });
            {
                let mut i = me.inner.lock().unwrap();
                match res {
                    Ok(done) => {
                        i.phase = Phase::Ready;
                        i.ready = Some(done);
                    }
                    Err(e) => {
                        i.phase = Phase::Idle;
                        i.problem = Some(e);
                    }
                }
            }
            me.woken();
        });
        self.woken();
    }

    /// Call every so often: the looks the program makes by itself (soon after it starts, then every few hours).
    pub fn tick(self: &Arc<Self>) {
        let due = {
            let i = self.inner.lock().unwrap();
            i.settings.check_at_start
                && i.phase == Phase::Idle
                && match i.looked {
                    None => i.started.elapsed() > FIRST_LOOK,
                    Some(t) => t.elapsed() > LOOK_EVERY,
                }
        };
        if due {
            self.check(true);
        }
    }

    /// For the web remote: everything but the access token (it only says whether there is one).
    pub fn to_json(&self) -> Value {
        let v = self.view();
        let phase = match v.phase {
            Phase::Idle => "idle",
            Phase::Checking => "checking",
            Phase::Fetching => "fetching",
            Phase::Ready => "ready",
        };
        let found = v.found.as_ref().map(|c| {
            let r = &c.release;
            json!({
                "status": match c.status { Status::UpToDate => "up_to_date", Status::Available => "available", Status::Newer => "newer" },
                "commit": short(&r.commit), "published": r.published, "changes": r.changes, "more": r.more,
                "can_install": r.asset.is_some(),
            })
        });
        json!({
            "version": env!("CARGO_PKG_VERSION"), "built_from": self.own().map(short), "repo": v.repo,
            "token": !v.settings.token.trim().is_empty(), "check_at_start": v.settings.check_at_start,
            "phase": phase, "got": v.got, "total": v.total, "found": found, "problem": v.problem,
        })
    }
}

fn no_download() -> String {
    "The new version has no download for this computer (there is one for Windows, 64-bit).".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A zip with each file deflated (or stored when `store`).
    fn zip(files: &[(&str, &[u8])], store: bool) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, data) in files {
            let packed = if store {
                data.to_vec()
            } else {
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            };
            let mut crc = flate2::Crc::new();
            crc.update(data);
            let method: u16 = if store { 0 } else { 8 };
            let offset = out.len() as u32;
            out.extend(0x0403_4b50u32.to_le_bytes());
            out.extend([20, 0, 0, 0]);
            out.extend(method.to_le_bytes());
            out.extend([0, 0, 0, 0]);
            out.extend(crc.sum().to_le_bytes());
            out.extend((packed.len() as u32).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend(0u16.to_le_bytes());
            out.extend(name.as_bytes());
            out.extend(&packed);
            dir.extend(0x0201_4b50u32.to_le_bytes());
            dir.extend([20, 0, 20, 0, 0, 0]);
            dir.extend(method.to_le_bytes());
            dir.extend([0, 0, 0, 0]);
            dir.extend(crc.sum().to_le_bytes());
            dir.extend((packed.len() as u32).to_le_bytes());
            dir.extend((data.len() as u32).to_le_bytes());
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend([0u8; 12]);
            dir.extend(offset.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&dir);
        out.extend(0x0605_4b50u32.to_le_bytes());
        out.extend([0, 0, 0, 0]);
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out
    }

    fn fake_program(commit: &str, fill: u8) -> Vec<u8> {
        let magic: &[u8] = if cfg!(windows) { b"MZ" } else { b"\x7fELF" };
        let mut v = magic.to_vec();
        v.extend(vec![fill; 4000]);
        v.extend(commit.as_bytes());
        v.extend(vec![fill; 100]);
        v
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mothdmx-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reads_zips_stored_and_deflated() {
        for store in [false, true] {
            let z = zip(&[("MothDMX/", b""), ("MothDMX/a.txt", b"hello hello hello"), ("MothDMX/b.bin", &[7u8; 5000])], store);
            let files = unzip(&z).unwrap();
            assert_eq!(files.len(), 2, "folders are left out");
            assert_eq!(files[0], ("MothDMX/a.txt".to_string(), b"hello hello hello".to_vec()));
            assert_eq!(files[1].1, vec![7u8; 5000]);
        }
        let mut z = zip(&[("MothDMX/a.txt", b"hello hello hello")], true);
        let i = z.windows(5).position(|w| w == b"hello").unwrap();
        z[i] = b'j';
        assert!(unzip(&z).unwrap_err().contains("damaged"), "a changed byte fails the CRC");
        assert!(unzip(b"not a zip at all").is_err());
        assert!(unzip(&z[..z.len() / 2]).is_err());
    }

    #[test]
    fn only_files_of_the_top_folder_go_in() {
        let files = vec![
            ("MothDMX/mothdmx.exe".to_string(), vec![1]),
            ("MothDMX/Read me.txt".to_string(), vec![2]),
            ("LICENSE".to_string(), vec![3]),
            ("MothDMX/sub/x.dll".to_string(), vec![4]),
            ("MothDMX/../evil.exe".to_string(), vec![5]),
            ("MothDMX/.hidden".to_string(), vec![6]),
        ];
        let names: Vec<String> = program_files(files).into_iter().map(|f| f.0).collect();
        assert_eq!(names, ["mothdmx.exe", "Read me.txt", "LICENSE"]);
    }

    #[test]
    fn repositories_and_commits() {
        assert_eq!(tidy_repo("https://github.com/Some-One/thing.git/"), "Some-One/thing");
        assert_eq!(tidy_repo(" Some-One/thing "), "Some-One/thing");
        assert_eq!(tidy_repo("thing"), "");
        let s = UpdateSettings::default();
        assert_eq!(s.repo_or(None), DEFAULT_REPO);
        assert_eq!(s.repo_or(Some("a/b")), "a/b");
        assert_eq!(UpdateSettings { repo: "c/d".into(), ..s }.repo_or(Some("a/b")), "c/d");
        assert!(same_commit("08074a7", "08074a75540a18e6bf96dd0e1c505fbfa1246bc9"));
        assert!(!same_commit("08074a8", "08074a75540a18e6bf96dd0e1c505fbfa1246bc9"));
        assert!(!same_commit("", "08074a75540a18e6bf96dd0e1c505fbfa1246bc9"));
        let assets = [
            Asset { name: "My_Custom_Fixtures.zip".into(), url: "u1".into(), size: 1 },
            Asset { name: "MothDMX-0.1.0-windows-x64.zip".into(), url: "u2".into(), size: 2 },
        ];
        assert_eq!(pick_asset(&assets, "-windows-x64.zip").unwrap().url, "u2");
        assert!(pick_asset(&assets, "-linux-x64.zip").is_none());
        let cmp = serde_json::json!({"commits": [{"commit": {"message": "First\n\nmore"}}, {"commit": {"message": "Second"}}]});
        assert_eq!(change_titles(&cmp), ["Second", "First"]);
    }

    #[test]
    fn the_token_is_never_saved_in_plain_text() {
        crate::secret::set_key_dir(std::env::temp_dir().join(format!("mothdmx-update-key-{}", std::process::id())));
        let s = UpdateSettings { token: "github_pat_secret".into(), ..Default::default() };
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("github_pat_secret"));
        let back: UpdateSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.token, "github_pat_secret");
        let empty: UpdateSettings = serde_json::from_str("{}").unwrap();
        assert!(empty.check_at_start, "checking is on unless switched off");
    }

    #[test]
    fn installs_next_to_the_program_and_keeps_the_previous_one() {
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let dir = temp("install");
        let exe = dir.join(program_name());
        std::fs::write(&exe, fake_program("oldoldoldold", 1)).unwrap();
        std::fs::write(dir.join("LICENSE"), b"same").unwrap();
        std::fs::write(dir.join("Read me.txt"), b"old words").unwrap();
        let files = vec![
            (program_name().to_string(), fake_program(commit, 2)),
            ("LICENSE".to_string(), b"same".to_vec()),
            ("Read me.txt".to_string(), b"new words".to_vec()),
        ];
        let done = install(&files, &exe, commit).unwrap();
        assert_eq!(done.changed, [program_name(), "Read me.txt"], "files that didn't change are left alone");
        assert_eq!(std::fs::read(&exe).unwrap(), files[0].1);
        assert_eq!(std::fs::read(previous_name(&exe)).unwrap(), fake_program("oldoldoldold", 1));
        assert_eq!(std::fs::read(dir.join("Read me.txt")).unwrap(), b"new words");
        let left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(left.iter().all(|n| !n.ends_with(".update-new")), "{left:?}");
        // a second update replaces the previous copy
        let newer = "fedcba9876543210fedcba9876543210fedcba98";
        install(&[(program_name().to_string(), fake_program(newer, 3))], &exe, newer).unwrap();
        assert_eq!(std::fs::read(previous_name(&exe)).unwrap(), files[0].1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_from_another_version_is_refused() {
        let dir = temp("refuse");
        let exe = dir.join(program_name());
        std::fs::write(&exe, b"running").unwrap();
        let files = vec![(program_name().to_string(), fake_program("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 2))];
        let e = install(&files, &exe, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb").unwrap_err();
        assert!(e.contains("wasn't built from"), "{e}");
        assert_eq!(std::fs::read(&exe).unwrap(), b"running", "nothing changed");
        assert!(install(&[("Read me.txt".into(), b"x".to_vec())], &exe, "b").is_err(), "no program, no update");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn a_folder_it_cant_write_to_changes_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let dir = temp("readonly");
        let exe = dir.join(program_name());
        std::fs::write(&exe, b"running").unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let res = install(&[(program_name().to_string(), fake_program(commit, 2))], &exe, commit);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        // (root can write anyway)
        if let Err(e) = res {
            assert!(e.contains("can't write to its folder"), "{e}");
            assert_eq!(std::fs::read(&exe).unwrap(), b"running");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
