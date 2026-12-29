//! Proving a commit in several CI jobs. `[platform.<name>]` names a machine CI proves checks
//! on (its runner, its OS, values for its setup steps), and a check's `on` the platforms it
//! must pass on. Each platform, and each `job` a check names on it, is one leg: one job of a
//! matrix. `fearlezz run --ci --plan` prints the legs, each leg runs its own checks with
//! `--leg`, and `--gate` combines their bundles into one proof, the one required check.
//!
//! A pull request reuses a check's pass from the base branch's CI proof when it read the same
//! inputs on the same platform, so a change runs only the checks it can affect. A push proves
//! everything fresh, except on a platform that says `reuse-on-push` ([`Own`]). A pull request
//! that was only edited keeps what an earlier run proved of the very same commit ([`Earlier`]),
//! so a new description runs nothing.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::config::{Check, Config};
use crate::proof::{self, Proof, Ran};

/// The OSes a platform can name.
const OSES: [&str; 3] = ["linux", "macos", "windows"];

/// The leg of a project without platforms whose checks name no job.
const ONE_LEG: &str = "proof";

/// The runner of a leg without a platform.
const DEFAULT_RUNNER: &str = "ubuntu-latest";

/// Minutes a leg gets to set itself up (checkout, toolchain, devenv) beside its checks'
/// budgets.
const SETUP_MINUTES: u64 = 15;

/// GitHub's own limit on a job, for a leg with a check that has no budget.
const GITHUB_MINUTES: u64 = 360;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct RawPlatform {
    runs_on: String,
    os: Option<String>,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    matrix: toml::Table,
    #[serde(default)]
    reuse_on_push: bool,
}

/// A machine CI proves checks on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Platform {
    pub name: String,
    /// The GitHub runner label its leg runs on.
    pub runs_on: String,
    /// The OS it needs, when it needs one; a platform without one runs anywhere, so a
    /// developer's machine stands in for it.
    pub os: Option<String>,
    /// Where a check without `on` runs.
    pub default: bool,
    /// Values its leg's setup steps read, as `matrix.<key>`.
    pub matrix: toml::Table,
    /// Whether a push to the default branch keeps a pass of its own that ran here within
    /// [`FRESH_FOR`], for a machine that is scarce or dear.
    pub reuse_on_push: bool,
}

impl Platform {
    /// The machine it asks for, so a pass of another one is told apart.
    pub(crate) fn machine(&self) -> String {
        let os = self.os.as_deref().unwrap_or("any");
        let matrix = Value::Object(
            self.matrix
                .iter()
                .map(|(key, value)| (key.clone(), toml_to_json(value)))
                .collect(),
        );
        format!("{} ({os}) {matrix}", self.runs_on)
    }

    /// The platforms `raw` declares, by name. With several, one is the default.
    pub(crate) fn parse(raw: BTreeMap<String, RawPlatform>) -> Result<Vec<Platform>> {
        let mut platforms = Vec::new();
        for (name, p) in raw {
            if let Some(os) = &p.os
                && !OSES.contains(&os.as_str())
            {
                bail!(
                    "platform {name}: no os \"{os}\"; an os is one of {}",
                    OSES.join(", ")
                );
            }
            if !plain(&name) {
                bail!("platform {name}: a platform's name has no / or space");
            }
            platforms.push(Platform {
                name,
                runs_on: p.runs_on,
                os: p.os,
                default: p.default,
                matrix: p.matrix,
                reuse_on_push: p.reuse_on_push,
            });
        }
        let defaults = platforms.iter().filter(|p| p.default).count();
        match (platforms.len(), defaults) {
            (0, _) | (_, 1) => {}
            (1, 0) => {
                if let Some(only) = platforms.first_mut() {
                    only.default = true;
                }
            }
            (_, 0) => bail!(
                "platforms {}: mark the one a check without `on` runs on with default = true",
                names(&platforms)
            ),
            _ => bail!(
                "platforms {}: only one platform is the default",
                names(&platforms)
            ),
        }
        Ok(platforms)
    }

    /// The platforms a check's `on` names, each checked against `platforms`. When it names
    /// none: those of the OS its screen needs (`os`), or else the default one.
    pub(crate) fn on(
        platforms: &[Platform],
        written: Vec<String>,
        os: Option<&str>,
    ) -> Result<Vec<String>> {
        if written.is_empty() {
            let of_os: Vec<String> = platforms
                .iter()
                .filter(|p| os.is_some() && p.os.as_deref() == os)
                .map(|p| p.name.clone())
                .collect();
            if !of_os.is_empty() {
                return Ok(of_os);
            }
            return Ok(platforms
                .iter()
                .filter(|p| p.default)
                .map(|p| p.name.clone())
                .collect());
        }
        if platforms.is_empty() {
            bail!("on names platforms, but no [platform.<name>] table declares one");
        }
        for name in &written {
            if !platforms.iter().any(|p| &p.name == name) {
                bail!("no platform \"{name}\"; platforms are {}", names(platforms));
            }
        }
        Ok(written)
    }

    /// Whether this machine can stand in for it: it needs no OS, or this one.
    pub(crate) fn fits_here(&self) -> bool {
        self.os
            .as_deref()
            .is_none_or(|os| os == std::env::consts::OS)
    }
}

/// Whether `name` can be part of a leg's id: no `/`, which joins a platform and a job, and no
/// whitespace.
fn plain(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.chars().any(char::is_whitespace)
}

/// A check's `job`, checked to be part of a leg's id.
pub(crate) fn job(written: Option<String>) -> Result<Option<String>> {
    match written {
        Some(job) if !plain(&job) => bail!("a job's name has no / or space"),
        job => Ok(job),
    }
}

fn names(platforms: &[Platform]) -> String {
    platforms
        .iter()
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// How long a check may run, as written (`90s`, `20m`, `1h`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Budget {
    pub time: Duration,
    pub written: String,
}

impl Budget {
    pub(crate) fn parse(written: &str) -> Result<Budget> {
        let span: jiff::SignedDuration = written.parse().with_context(|| {
            format!("\"{written}\" is no duration; write one such as \"90s\", \"20m\" or \"1h\"")
        })?;
        let time = Duration::try_from(span)
            .ok()
            .filter(|t| !t.is_zero())
            .with_context(|| format!("\"{written}\" is no time to run in"))?;
        Ok(Budget {
            time,
            written: written.to_string(),
        })
    }
}

impl fmt::Display for Budget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.written)
    }
}

/// The platforms a check is on that this machine cannot stand in for, when it can stand in for
/// none of them: the check is left to CI. None when it runs here. A machine never stands in
/// for a screen it can never have (a Linux display on a Mac); without platforms such a check
/// is left to CI with none named, and its `needs.screen` says what it needs.
pub(crate) fn left_to_ci<'a>(config: &'a Config, check: &Check) -> Option<Vec<&'a str>> {
    let screen_here = check.needs.screen.never_here().is_none();
    let on: Vec<&Platform> = config
        .platforms
        .iter()
        .filter(|p| check.on.contains(&p.name))
        .collect();
    if on.is_empty() {
        return (!screen_here).then(Vec::new);
    }
    (!on.iter().any(|p| p.fits_here() && screen_here))
        .then(|| on.iter().map(|p| p.name.as_str()).collect())
}

/// One job of the matrix: a platform, or one job a check names on it, with its checks.
pub(crate) struct Leg<'a> {
    pub id: String,
    pub platform: Option<&'a Platform>,
    pub checks: Vec<&'a Check>,
}

impl Leg<'_> {
    /// The platform its checks run on, as the proof names it.
    pub(crate) fn platform_name(&self) -> Option<String> {
        self.platform.map(|p| p.name.clone())
    }
}

/// The leg `job` on `platform` is.
fn leg_id(platform: Option<&str>, job: Option<&str>) -> String {
    match (platform, job) {
        (Some(p), Some(j)) => format!("{p}/{j}"),
        (Some(p), None) => p.to_string(),
        (None, Some(j)) => j.to_string(),
        (None, None) => ONE_LEG.to_string(),
    }
}

/// Every leg of the config, by id, each check once on each of its platforms.
pub(crate) fn legs(config: &Config) -> Vec<Leg<'_>> {
    let mut legs: Vec<Leg<'_>> = Vec::new();
    for check in config.due() {
        let on: Vec<Option<&Platform>> = if check.on.is_empty() {
            vec![None]
        } else {
            config
                .platforms
                .iter()
                .filter(|p| check.on.contains(&p.name))
                .map(Some)
                .collect()
        };
        for platform in on {
            let id = leg_id(platform.map(|p| p.name.as_str()), check.job.as_deref());
            match legs.iter_mut().find(|l| l.id == id) {
                Some(leg) => leg.checks.push(check),
                None => legs.push(Leg {
                    id,
                    platform,
                    checks: vec![check],
                }),
            }
        }
    }
    legs.sort_by(|a, b| a.id.cmp(&b.id));
    legs
}

/// The leg `id`, with only the checks `ids` names when it names any.
pub(crate) fn leg<'a>(config: &'a Config, id: &str, ids: &[String]) -> Result<Leg<'a>> {
    let all = legs(config);
    let ids_of = |legs: &[Leg<'_>]| {
        legs.iter()
            .map(|l| l.id.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let known = ids_of(&all);
    let Some(mut leg) = all.into_iter().find(|l| l.id == id) else {
        bail!("no leg \"{id}\"; legs are {known}");
    };
    if !ids.is_empty() {
        for name in ids {
            if !leg.checks.iter().any(|c| &c.id == name) {
                let check = config.check(name)?;
                let theirs: Vec<String> = legs(config)
                    .into_iter()
                    .filter(|l| l.checks.iter().any(|c| c.id == check.id))
                    .map(|l| l.id)
                    .collect();
                bail!(
                    "check {name} is not in leg {id}; its legs are {}",
                    theirs.join(", ")
                );
            }
        }
        leg.checks.retain(|c| ids.contains(&c.id));
    }
    Ok(leg)
}

/// What `--leg` names: a leg's id, or its entry in the plan as JSON (`toJSON(matrix)` in a
/// workflow), which also names its checks and every leg of the plan.
pub(crate) struct Asked {
    pub id: String,
    pub checks: Vec<String>,
    pub planned: Vec<String>,
}

impl Asked {
    pub(crate) fn read(arg: &str, checks: Vec<String>) -> Result<Asked> {
        if !arg.trim_start().starts_with('{') {
            return Ok(Asked {
                id: arg.to_string(),
                checks,
                planned: Vec::new(),
            });
        }
        let entry: Value = serde_json::from_str(arg).context("reading the leg's plan entry")?;
        let text = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default();
        let words = |key: &str| -> Vec<String> {
            text(key).split_whitespace().map(str::to_string).collect()
        };
        if text("leg").is_empty() {
            bail!(
                "the leg's plan entry names no leg; pass the entry fearlezz run --ci --plan made"
            );
        }
        Ok(Asked {
            id: text("leg").to_string(),
            checks: if checks.is_empty() {
                words("checks")
            } else {
                checks
            },
            planned: words("planned"),
        })
    }
}

/// The CI proof of a push to the base branch, on the base commit or one before it, whose passes
/// a pull request may reuse.
pub(crate) struct Reuse {
    base: Proof,
}

impl Reuse {
    /// The proof in `dir` (a bundle with `proof.json`) or, of a commit before the base, in its
    /// folder `older`, when a pull request is proved; a push has [`Own`]. None also when the
    /// base branch has no proof yet or none that can be read, and for a proof of a pull
    /// request: only what the base branch itself proved counts.
    pub(crate) fn read(dir: Option<&Path>, pull: bool) -> Option<Reuse> {
        Some(Reuse {
            base: Self::proof(dir.filter(|_| pull)?)?,
        })
    }

    /// The proof [`Reuse::read`] takes from `dir`.
    fn proof(dir: &Path) -> Option<Proof> {
        let Some(path) = [dir.join("proof.json"), dir.join("older/proof.json")]
            .into_iter()
            .find(|p| p.exists())
        else {
            // Stderr: the plan's stdout is JSON alone.
            eprintln!(
                "reuse: no proof of the base branch in {}, so every check runs",
                dir.display()
            );
            return None;
        };
        let read = std::fs::read(&path)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| Ok(serde_json::from_slice::<Proof>(&bytes)?));
        let base = match read {
            Ok(base) => base,
            Err(e) => {
                eprintln!(
                    "reuse: {} cannot be read ({e:#}), so every check runs",
                    path.display()
                );
                return None;
            }
        };
        if base.pull.is_some() {
            eprintln!(
                "reuse: {} proves a pull request, not the base branch, so every check runs",
                path.display()
            );
            return None;
        }
        Some(base)
    }

    /// Whether the base's proof shows pictures or texts of the check `id`.
    pub(crate) fn shows(&self, id: &str) -> bool {
        self.base.looks.iter().any(|l| l.check == id)
    }

    /// The base's pass of `id` on `platform` that read exactly `key`, when it saw one there;
    /// never one whose inputs gave both outcomes.
    /// A pass it reused itself counts too: it read the same inputs.
    pub(crate) fn pass(&self, id: &str, platform: Option<&str>, key: &str) -> Option<proof::Check> {
        Some(stands_in(
            &self.base,
            pass_in(&self.base, id, platform, key)?,
        ))
    }
}

/// How long a pass on the default branch stands in for later pushes to it, from when it really
/// ran. Not a setting: every platform proves the default branch anew each day it moves.
const FRESH_FOR: jiff::SignedDuration = jiff::SignedDuration::from_hours(24);

/// The newest proof a push to the default branch kept, for a later push to it, whose passes on
/// a platform that says `reuse-on-push` stand in for a run there.
pub(crate) struct Own {
    proof: Proof,
    /// When the plan looked for the proof. The gate reads the same moment, so it never refuses
    /// a pass that was young enough when the plan left its check out.
    looked: jiff::Timestamp,
}

impl Own {
    /// The proof in `dir`, when a push to the default branch of `now`'s repository is proved.
    /// None whenever anything about it is missing or unclear, so every check runs.
    pub(crate) fn read(dir: Option<&Path>, now: &Proof, pushed_default: bool) -> Option<Own> {
        let dir = dir.filter(|_| pushed_default)?;
        let proof = Reuse::proof(dir)?;
        let refused = |why: &str| {
            // Stderr: the plan's stdout is JSON alone.
            eprintln!("reuse: {why}, so every check runs");
            None
        };
        if proof.leg.is_some() || proof.repository.is_none() || proof.repository != now.repository {
            return refused("the kept proof is not one of this whole repository");
        }
        let looked = std::fs::read_to_string(dir.join("looked")).unwrap_or_default();
        let Ok(looked) = looked.trim().parse() else {
            return refused("it is not known when the kept proof was looked for");
        };
        Some(Own { proof, looked })
    }

    /// Its pass of `check` on `platform` that read exactly `key`, when that platform keeps
    /// passes and the check really ran there on a push within [`FRESH_FOR`]. Never one that
    /// shows pictures or texts: the default branch's page shows those of its newest run.
    pub(crate) fn pass(
        &self,
        check: &Check,
        platform: Option<&Platform>,
        key: &str,
    ) -> Option<proof::Check> {
        let platform = platform.filter(|p| p.reuse_on_push)?;
        let shows = self.proof.looks.iter().any(|l| l.check == check.id);
        if shows || check.pictures.named() {
            return None;
        }
        let found = pass_in(&self.proof, &check.id, Some(&platform.name), key)?;
        let ran = found.on_main.as_ref()?;
        let age = self
            .looked
            .duration_since(ran.at.parse::<jiff::Timestamp>().ok()?);
        (ran.machine == platform.machine() && !age.is_negative() && age < FRESH_FOR)
            .then(|| stands_in(&self.proof, found))
    }
}

/// The pass `found` of `proof` as a later proof holds it, naming the run that saw it.
fn stands_in(proof: &Proof, found: &proof::Check) -> proof::Check {
    let from = found
        .reused
        .clone()
        .or_else(|| proof.run_url.clone())
        .unwrap_or_else(|| format!("the CI of {}", proof.commit));
    proof::Check {
        reused: Some(from),
        output: None,
        log: None,
        red: None,
        ..found.clone()
    }
}

/// The pass of `id` on `platform` that read exactly `key` in `proof`; never one whose inputs gave
/// both outcomes.
fn pass_in<'p>(
    proof: &'p Proof,
    id: &str,
    platform: Option<&str>,
    key: &str,
) -> Option<&'p proof::Check> {
    proof.checks.iter().find(|c| {
        c.id == id
            && c.platform.as_deref() == platform
            && c.key.as_deref() == Some(key)
            && c.outcome == Ran::Passed
            && !c.unstable
    })
}

/// What an earlier CI run of the same pull request proved of the same commit, with its pictures
/// and logs: an edited pull request proves its commit again, since its title decides whether it
/// is a fix, but what its checks showed still holds.
pub(crate) struct Earlier(LegProof);

impl Earlier {
    /// The gate's bundle in the folder `same` of `dir`, when it is of the pull request and the
    /// commit `now` proves: the same head, merged with the same base. Never for a pull request
    /// from a fork (`own` is whether its branch is in this repository): only people who can
    /// write to the repository are trusted with their own results.
    pub(crate) fn read(dir: Option<&Path>, now: &Proof, own: bool) -> Option<Earlier> {
        let dir = dir.filter(|_| own)?.join("same");
        let path = dir.join("proof.json");
        if !path.is_file() {
            return None;
        }
        let proof = match read_proof(&path) {
            Ok(proof) => proof,
            Err(e) => {
                // Stderr: the plan's stdout is JSON alone.
                eprintln!("reuse: {e:#}, so nothing it proved is kept");
                return None;
            }
        };
        let number = |p: &Proof| p.pull.as_ref().map(|pull| pull.number);
        // The commit names its merge with the base too.
        let same = proof.commit == now.commit
            && proof.head == now.head
            && proof.repository == now.repository
            && number(&proof).is_some()
            && number(&proof) == number(now);
        if !same {
            eprintln!(
                "reuse: {} proves {}, not this commit of this pull request, so it is not used",
                path.display(),
                proof.commit
            );
            return None;
        }
        Some(Earlier(LegProof { dir, proof }))
    }

    /// Its pass of `id` on `platform` that read exactly `key`, as the gate's bundle holds it.
    /// Never one that could not run on the base commit: a title edited to a fix needs to know,
    /// so it tries again.
    pub(crate) fn pass(&self, id: &str, platform: Option<&str>, key: &str) -> Option<proof::Check> {
        pass_in(&self.0.proof, id, platform, key)
            .filter(|c| {
                c.red
                    .as_ref()
                    .is_none_or(|r| r.verdict != proof::Verdict::DidNotRun)
            })
            .map(|c| from_leg(&self.0, c))
    }

    /// Whether the check `id` left pictures or texts for a person to look at.
    pub(crate) fn shows(&self, id: &str) -> bool {
        self.0.proof.looks.iter().any(|l| l.check == id)
    }

    /// The looks of the checks `ids`.
    pub(crate) fn looks(&self, ids: &[String]) -> Vec<crate::look::Look> {
        let mut looks = looks_of(&self.0);
        looks.retain(|l| ids.contains(&l.check));
        looks
    }

    /// Where the preview of the commit lives, when it had one.
    pub(crate) fn preview(&self) -> Option<String> {
        self.0.proof.preview.clone()
    }

    /// The page of the run that proved it.
    pub(crate) fn run_url(&self) -> Option<&str> {
        self.0.proof.run_url.as_deref()
    }
}

/// The proof in the file `path`.
fn read_proof(path: &Path) -> Result<Proof> {
    std::fs::read(path)
        .map_err(anyhow::Error::from)
        .and_then(|bytes| Ok(serde_json::from_slice(&bytes)?))
        .with_context(|| format!("reading {}", path.display()))
}

/// The plan's entry of `leg` for GitHub's `matrix.include`: its id, platform, runner, checks
/// (space separated), time limit, every leg of the plan, the run whose proof holds films of the
/// base commit to compare its own with (`films`), and its platform's matrix values.
pub(crate) fn entry(leg: &Leg<'_>, planned: &[String], films: Option<String>) -> Value {
    let mut entry = Map::new();
    entry.insert("leg".into(), leg.id.clone().into());
    if let Some(p) = leg.platform {
        entry.insert("platform".into(), p.name.clone().into());
    }
    let runs_on = leg.platform.map_or(DEFAULT_RUNNER, |p| p.runs_on.as_str());
    entry.insert("runs-on".into(), runs_on.into());
    let ids: Vec<&str> = leg.checks.iter().map(|c| c.id.as_str()).collect();
    entry.insert("checks".into(), ids.join(" ").into());
    let minutes = leg
        .checks
        .iter()
        .map(|c| {
            c.command
                .timeout
                .as_ref()
                .map(|b| b.time.as_secs().div_ceil(60))
        })
        .sum::<Option<u64>>()
        .map_or(GITHUB_MINUTES, |m| m + SETUP_MINUTES);
    entry.insert("timeout-minutes".into(), minutes.into());
    entry.insert("planned".into(), planned.join(" ").into());
    if let Some(run) = films {
        entry.insert("base-films".into(), run.into());
    }
    if let Some(p) = leg.platform {
        for (key, value) in &p.matrix {
            if !entry.contains_key(key) {
                entry.insert(key.clone(), toml_to_json(value));
            }
        }
    }
    Value::Object(entry)
}

fn toml_to_json(value: &toml::Value) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// The proof of one leg as its bundle holds it, and where that bundle is.
pub(crate) struct LegProof {
    pub dir: PathBuf,
    pub proof: Proof,
}

/// Every leg bundle in `dir`: each folder in it holding a `proof.json`, as downloading the
/// legs' artifacts lays them out.
pub(crate) fn read_legs(dir: &Path) -> Result<Vec<LegProof>> {
    let mut found = Vec::new();
    let entries =
        std::fs::read_dir(dir).with_context(|| format!("reading the legs in {}", dir.display()))?;
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join("proof.json").is_file())
        .collect();
    dirs.sort();
    for dir in dirs {
        let path = dir.join("proof.json");
        let proof = read_proof(&path)?;
        found.push(LegProof { dir, proof });
    }
    Ok(found)
}

/// Why a check the gate expected from a leg that never brought it is not proven.
pub(crate) fn missing(check: &Check, platform: Option<&str>, leg: &str) -> proof::Item {
    let on = platform.map(|p| format!(" on {p}")).unwrap_or_default();
    proof::Item {
        what: format!("check `{}`{on} did not run", check.id),
        why: format!("its leg {leg} did not finish"),
        fix: format!("run the job of leg {leg} again; its page on GitHub shows why it stopped"),
    }
}

/// Why a check CI without a leg cannot prove is not proven: this machine cannot stand in for
/// `platform`.
pub(crate) fn left_out(check: &Check, platform: &str) -> proof::Item {
    proof::Item {
        what: format!("check `{}` on {platform} did not run", check.id),
        why: format!(
            "this machine cannot stand in for {platform}, and the run is not split into legs"
        ),
        fix: "prove the commit in legs: the action's plan, leg and gate, or its reusable workflow"
            .into(),
    }
}

/// A check of a leg's bundle as the gate's bundle holds it: its output and pictures named from
/// the leg's folder, so writing the gate's bundle copies them.
pub(crate) fn from_leg(leg: &LegProof, check: &proof::Check) -> proof::Check {
    let mut entry = check.clone();
    entry.log = check.output.as_ref().map(|rel| leg.dir.join(rel));
    entry.output = None;
    entry
}

/// The looks of a leg's bundle, their pictures found in the leg's folder.
pub(crate) fn looks_of(leg: &LegProof) -> Vec<crate::look::Look> {
    leg.proof
        .looks
        .iter()
        .cloned()
        .map(|mut look| {
            look.dir.clone_from(&leg.dir);
            look
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_budget_reads_friendly_durations() {
        assert_eq!(Budget::parse("90s").unwrap().time, Duration::from_secs(90));
        assert_eq!(Budget::parse("20m").unwrap().time, Duration::from_mins(20));
        assert_eq!(Budget::parse("1h").unwrap().time, Duration::from_secs(3600));
        Budget::parse("soon").unwrap_err();
        Budget::parse("0s").unwrap_err();
    }

    #[test]
    fn a_leg_is_its_platform_and_job() {
        assert_eq!(leg_id(Some("mac"), Some("ui")), "mac/ui");
        assert_eq!(leg_id(Some("mac"), None), "mac");
        assert_eq!(leg_id(None, Some("ui")), "ui");
        assert_eq!(leg_id(None, None), "proof");
    }
}
