//! Where the companion keeps its state, where the proving CLI keeps its sign in, and which proof
//! host to talk to.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

/// The proof host when `FEARLEZZ_HOST` does not name one; the proving CLI's default too.
const DEFAULT_HOST: &str = "https://fearlezz.seamlezz.com";

/// The companion's own folder: the journal, what was sent, each session's count and the locks.
/// Below `$XDG_STATE_HOME` when set to an absolute path, else `~/Library/Application Support`
/// on macOS and `~/.local/state` elsewhere.
pub(crate) fn state() -> Option<PathBuf> {
    user_dir("XDG_STATE_HOME", ".local/state").map(|d| d.join("companion"))
}

/// The proving CLI's sign ins, by host URL, as `fearlezz setup login` keeps them: the same
/// folder as the CLI's `UserDir::Config`.
fn logins_file() -> Option<PathBuf> {
    user_dir("XDG_CONFIG_HOME", ".config").map(|d| d.join("logins.json"))
}

/// `fearlezz` below `$<xdg>` when it is an absolute path, else below the platform's folder.
fn user_dir(xdg: &str, other: &str) -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(xdg)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Some(dir.join("fearlezz"));
    }
    let home = home()?;
    let base = if cfg!(target_os = "macos") {
        "Library/Application Support"
    } else {
        other
    };
    Some(home.join(base).join("fearlezz"))
}

/// The user's home folder, when `HOME` names one.
pub(crate) fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// The proof host: `FEARLEZZ_HOST` when set, else the default, without a trailing slash.
pub(crate) fn host() -> String {
    std::env::var("FEARLEZZ_HOST")
        .ok()
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_HOST.to_owned())
        .trim()
        .trim_end_matches('/')
        .to_owned()
}

/// One sign in to one host, as the proving CLI keeps it.
#[derive(Deserialize)]
pub(crate) struct Login {
    pub login: String,
    pub token: String,
}

/// The proving CLI's sign in to `host`, if any.
pub(crate) fn login(host: &str) -> Option<Login> {
    let bytes = std::fs::read(logins_file()?).ok()?;
    let mut all: BTreeMap<String, Login> = serde_json::from_slice(&bytes).ok()?;
    all.remove(host)
        .or_else(|| all.remove(&format!("{host}/")))
        .filter(|l| !l.token.is_empty())
}

/// What tells one state of the sign ins from another (their size and when they changed),
/// never the token itself; None without sign ins.
pub(crate) fn login_stamp() -> Option<String> {
    let meta = std::fs::metadata(logins_file()?).ok()?;
    let changed = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some(format!("{} {}", meta.len(), changed.as_nanos()))
}
