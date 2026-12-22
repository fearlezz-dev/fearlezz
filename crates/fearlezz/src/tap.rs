//! A Homebrew tap as a place of a release: the formula the project keeps, filled in for the
//! release, whether the tap on GitHub holds exactly it, and the push that puts it there.

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use regex::Regex;
use serde_json::Value;
use tempfile::TempDir;

/// The secret that holds the private half of the tap's deploy key.
pub(crate) const DEPLOY_KEY: &str = "HOMEBREW_TAP_DEPLOY_KEY";

/// How long one git command may take to reach GitHub.
const BUDGET: Duration = Duration::from_secs(60);

/// A tap and the formula a project keeps for it.
#[derive(Clone, Debug)]
pub(crate) struct Tap {
    /// The tap's repository on GitHub, `owner/name`.
    repository: String,
    /// The formula's file in the project, relative to its root.
    formula: String,
}

/// What a formula is filled in with.
pub(crate) struct Fill<'a> {
    pub root: &'a Path,
    pub version: &'a str,
    pub tag: &'a str,
    /// The release's files, relative to the root.
    pub files: &'a [String],
}

/// How the tap is reached: GitHub's API, which says its host keys, and the tap's deploy key,
/// without which git uses its own login.
pub(crate) struct Reach<'a> {
    pub api: &'a str,
    pub key: Option<&'a str>,
}

/// A copy of the tap, in a folder of its own with what git needs to push it, all gone once
/// dropped.
struct Copy {
    dir: TempDir,
    ssh: Option<String>,
}

impl Tap {
    pub(crate) fn new(repository: String, formula: Option<String>) -> Result<Tap> {
        let part = |p: &str| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        if !repository
            .split_once('/')
            .is_some_and(|(owner, name)| part(owner) && part(name))
        {
            bail!("tap = \"{repository}\" is no GitHub repository, such as acme/homebrew-tap");
        }
        let formula =
            formula.context("a tap needs formula, the formula's file in this repository")?;
        Ok(Tap {
            repository,
            formula,
        })
    }

    /// Where the formula is in the tap.
    fn path(&self) -> String {
        let name = Path::new(&self.formula)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        format!("Formula/{name}")
    }

    /// The formula of the release `fill` tells of.
    pub(crate) fn filled(&self, fill: &Fill<'_>) -> Result<String> {
        let formula = &self.formula;
        let text = fs::read_to_string(fill.root.join(formula))
            .with_context(|| format!("reading the formula {formula}"))?;
        let mut out = String::new();
        let mut from = 0;
        for found in Regex::new(r"\{\{([^{}]*)\}\}")?.captures_iter(&text) {
            let (Some(whole), Some(word)) = (found.get(0), found.get(1)) else {
                continue;
            };
            out.push_str(text.get(from..whole.start()).unwrap_or_default());
            from = whole.end();
            match word.as_str().trim() {
                "version" => out.push_str(fill.version),
                "tag" => out.push_str(fill.tag),
                word => {
                    let Some(name) = word.strip_prefix("sha256 ") else {
                        bail!(
                            "{formula} has {}; Fearlezz fills in {{{{version}}}}, {{{{tag}}}} and \
                             {{{{sha256 <file>}}}}",
                            whole.as_str()
                        );
                    };
                    out.push_str(&self.digest(name.trim(), fill)?);
                }
            }
        }
        out.push_str(text.get(from..).unwrap_or_default());
        Ok(out)
    }

    /// The SHA-256 of the release's file called `name`.
    fn digest(&self, name: &str, fill: &Fill<'_>) -> Result<String> {
        let called = |file: &String| {
            Path::new(file)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let Some(file) = fill.files.iter().find(|f| called(f) == name) else {
            bail!(
                "{} names {name}, which is none of its files: {}",
                self.formula,
                fill.files.iter().map(called).collect::<Vec<_>>().join(", ")
            );
        };
        let bytes = fs::read(fill.root.join(file)).with_context(|| format!("reading {file}"))?;
        Ok(crate::files::sha256_hex(&bytes))
    }

    /// Whether the tap holds exactly `formula`, else why not.
    pub(crate) fn has(&self, formula: &str, reach: &Reach<'_>) -> Result<Result<(), String>> {
        self.holds(&self.copy(reach)?, formula)
    }

    fn holds(&self, copy: &Copy, formula: &str) -> Result<Result<(), String>> {
        let (tap, path) = (&self.repository, self.path());
        let there = crate::files::read_if_exists(&copy.tap().join(&path))
            .with_context(|| format!("reading {path} of {tap}"))?;
        Ok(match there {
            Some(text) if text == formula => Ok(()),
            Some(_) => Err(format!("{tap} has another {path}")),
            None => Err(format!("{tap} has no {path}")),
        })
    }

    /// Commits `formula` to the tap as `message` and pushes it, never over a push that came
    /// between.
    pub(crate) fn push(&self, formula: &str, message: &str, reach: &Reach<'_>) -> Result<()> {
        let copy = self.copy(reach)?;
        if self.holds(&copy, formula)?.is_ok() {
            return Ok(());
        }
        let path = self.path();
        crate::files::write_atomic(&copy.tap().join(&path), formula)?;
        copy.git(&["add", "--", &path])?;
        copy.git(&[
            "-c",
            "user.name=github-actions[bot]",
            "-c",
            "user.email=41898282+github-actions[bot]@users.noreply.github.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            message,
        ])?;
        copy.git(&["push", "--quiet", "origin", "HEAD"])
            .with_context(|| format!("pushing to {}", self.repository))
    }

    fn copy(&self, reach: &Reach<'_>) -> Result<Copy> {
        let dir = tempfile::tempdir()?;
        fs::create_dir(dir.path().join("tap"))?;
        let (url, ssh) = match reach.key {
            Some(key) => (
                format!("git@github.com:{}.git", self.repository),
                Some(ssh(dir.path(), key, reach.api)?),
            ),
            None => (format!("https://github.com/{}.git", self.repository), None),
        };
        let copy = Copy { dir, ssh };
        copy.git(&["clone", "--quiet", "--depth", "1", &url, "."])
            .with_context(|| format!("reading the tap {}", self.repository))?;
        Ok(copy)
    }
}

impl Copy {
    fn tap(&self) -> std::path::PathBuf {
        self.dir.path().join("tap")
    }

    /// Runs git in the copy, which never asks for a login.
    fn git(&self, args: &[&str]) -> Result<()> {
        let mut cmd = Command::new("git");
        cmd.args(args)
            .current_dir(self.tap())
            .env("GIT_TERMINAL_PROMPT", "0");
        if let Some(ssh) = &self.ssh {
            cmd.env("GIT_SSH_COMMAND", ssh);
        }
        crate::process::read(&mut cmd, Some(BUDGET))?;
        Ok(())
    }
}

/// The ssh command that reaches GitHub with `key` alone and trusts only the host keys GitHub's
/// API says it has, both kept in `dir`.
fn ssh(dir: &Path, key: &str, api: &str) -> Result<String> {
    let url = format!("{}/meta", api.trim_end_matches('/'));
    let (code, meta) = crate::host::curl_within(
        "GET",
        &url,
        "",
        &[],
        crate::host::Body::None,
        Some(crate::host::Limit::within(10)),
    )?;
    let hosts: String = meta
        .get("ssh_keys")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|k| format!("github.com {k}\n"))
        .collect();
    if code != 200 || hosts.is_empty() {
        bail!("GET {url} answered {code} without GitHub's ssh host keys");
    }
    let (key_file, hosts_file) = (dir.join("key"), dir.join("known_hosts"));
    fs::write(&hosts_file, hosts)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&key_file)?;
    // ssh reads a key only when its last line ends.
    writeln!(file, "{}", key.trim_end())?;
    let quoted = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', r"'\''"));
    Ok(format!(
        "ssh -i {} -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile={}",
        quoted(&key_file),
        quoted(&hosts_file)
    ))
}
