//! Where a session works, from git in its folder: the GitHub repository of `origin`, the
//! branch and the folder's own name. Never the path, and never more of a remote than its
//! `owner/name` on github.com.

use std::path::Path;
use std::process::{Command, Stdio};

use fearlezz_track::Place;

/// The place of a session working in `cwd`, or None when nothing can be told. Parts git
/// cannot tell (no git, no repository, no `origin` on GitHub, a detached head) are left out,
/// and so is the name of the home folder, which is often the person's user name.
pub(crate) fn of(cwd: &Path) -> Option<Place> {
    // Two programs at most: a hook runs on every tool call.
    let found = git(cwd, &["rev-parse", "--show-toplevel", "--git-path", "HEAD"]);
    let mut lines = found.as_deref().unwrap_or_default().lines();
    let root = lines.next().map(Path::new);
    let folder = Some(root.unwrap_or(cwd))
        .filter(|dir| crate::dirs::home().as_deref() != Some(*dir))
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned());
    // A branch with no commits yet is still a branch; a detached head is none.
    let branch = lines
        .next()
        .and_then(|head| std::fs::read_to_string(cwd.join(head)).ok())
        .and_then(|head| {
            head.trim()
                .strip_prefix("ref: refs/heads/")
                .map(str::to_owned)
        });
    let repository = root
        .and_then(|_| git(cwd, &["config", "--get", "remote.origin.url"]))
        .and_then(|url| github(url.trim()));
    let place = Place {
        repository,
        branch,
        folder,
    };
    (place != Place::default()).then_some(place)
}

/// What `git <args>` printed in `cwd`, if it ran and succeeded. The agent's own `GIT_*`
/// variables are left out, so they never point git elsewhere.
fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(cwd).args(args);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(name);
        }
    }
    let out = cmd
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The `owner/name` of a remote on github.com, in any of its URL forms; None for any other
/// host. A user or token in the URL is never kept.
pub(crate) fn github(url: &str) -> Option<String> {
    let rest = if let Some((scheme, rest)) = url.split_once("://") {
        if !matches!(scheme, "https" | "http" | "ssh" | "git" | "git+ssh") {
            return None;
        }
        let (authority, path) = rest.split_once('/')?;
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        let host = host.split_once(':').map_or(host, |(h, _)| h);
        if !host.eq_ignore_ascii_case("github.com") {
            return None;
        }
        path
    } else {
        // scp form: [user@]github.com:owner/name
        let (authority, path) = url.split_once(':')?;
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        if !host.eq_ignore_ascii_case("github.com") {
            return None;
        }
        path
    };
    let rest = rest.trim_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, name) = rest.split_once('/')?;
    let fine = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    (fine(owner) && fine(name)).then(|| format!("{owner}/{name}"))
}
