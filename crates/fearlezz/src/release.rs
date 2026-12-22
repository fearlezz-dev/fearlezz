//! Releases: the places a release goes to (`[release.<place>]`), each with the command that
//! publishes to it, how to tell it has the version, and a dry run that proves before merge
//! that publishing will work. `fearlezz run --release` publishes to every place that does
//! not have the version yet and waits until each shows it, so a half done release is
//! finished by running it again. A place goes after the ones it names (`after`), and one that
//! keeps only the newest release (`keeps`), such as a Homebrew tap, is never moved back to an
//! older one. With `--plan` every place is only asked what it has.
//!
//! The version is the one in the place's own file (Cargo.toml, package.json,
//! pubspec.yaml, or an Apple app's Info.plist or .xcconfig), the file release-please bumps on
//! its release pull request.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use fearlezz_proof::version::Version;
use serde::Deserialize;
use serde_json::Value;

use crate::config::Command;
use crate::git::Git;
use crate::host::{self, Body, Limit};
use crate::names::Named;
use crate::process::{Call, Output, Project, Secrets};
use crate::tap::{self, Reach, Tap};

/// The prefix of the check a place's dry run becomes: `release/<place>`.
pub(crate) const CHECK_PREFIX: &str = "release/";

/// How long a place may take to show a version after it was published, by default.
const DEFAULT_WAIT: u64 = 600;

/// How often a place is asked again while Fearlezz waits for it.
const POLL: Duration = Duration::from_secs(2);

/// One place a release goes to.
#[derive(Clone, Debug)]
pub(crate) struct Place {
    pub name: String,
    pub goes: Goes,
    /// Variables its publish and landed commands see, shown as they are. Its dry run sees
    /// none, so a token kept here never reaches a check's log or proof.
    pub env: Vec<String>,
    /// Secrets its publish and landed commands get, such as its token, masked in what they
    /// print. One nobody gives is left out, so the tool falls back to its own login (`cargo
    /// login`, OIDC trusted publishing). Its dry run gets none, so it never needs a token.
    pub secrets: Vec<String>,
    /// The folder of the repository the package lives in; the root without one.
    pub dir: Option<String>,
    /// The file the version comes from, relative to the root; without one, the reader's own
    /// file in `dir`.
    pub version: Option<String>,
    /// Built files the release carries (globs from the root), for a place such as GitHub
    /// Releases. They reach the publish command as its arguments (`"$@"`).
    pub files: Vec<String>,
    /// The tag the release is known by, `{version}` replaced: `v{version}` by default.
    pub tag: String,
    /// Seconds the place may take to show the version once published.
    pub wait: u64,
    /// The places that must have the release before this one is tried.
    pub after: Vec<String>,
    pub keeps: Keeps,
}

/// Which releases a place holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Keeps {
    /// Each one, beside the others, as a registry does.
    #[default]
    Every,
    /// Only the newest, which replaces the one before it, as a Homebrew tap does. An older
    /// release built again leaves it alone.
    Newest,
}

impl Named for Keeps {
    const NAMES: &'static [(&'static str, Keeps)] =
        &[("every", Keeps::Every), ("newest", Keeps::Newest)];
}

/// How a release goes to a place, and how Fearlezz tells it is there.
#[derive(Clone, Debug)]
pub(crate) enum Goes {
    /// By the place's own publish command.
    Command { publish: String, landed: Landed },
    /// As a formula Fearlezz pushes to a Homebrew tap.
    Tap(Tap),
}

/// How Fearlezz tells a place has the version.
#[derive(Clone, Debug)]
pub(crate) enum Landed {
    /// A command that exits 0 once the place has it.
    Command(String),
    /// A registry Fearlezz asks itself, at `url` when it is not the public one.
    Read { reader: Reader, url: Option<String> },
}

/// The places Fearlezz knows how to ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reader {
    Crates,
    Npm,
    Pub,
    Github,
}

impl Named for Reader {
    const NAMES: &'static [(&'static str, Reader)] = &[
        ("crates", Reader::Crates),
        ("npm", Reader::Npm),
        ("pub", Reader::Pub),
        ("github", Reader::Github),
    ];
}

impl Reader {
    /// The file a package of this registry names itself and its version in.
    fn manifest(self) -> Option<&'static str> {
        match self {
            Reader::Crates => Some("Cargo.toml"),
            Reader::Npm => Some("package.json"),
            Reader::Pub => Some("pubspec.yaml"),
            Reader::Github => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlace {
    #[expect(
        dead_code,
        reason = "the dry run becomes a check in the TOML table (add_dry_checks); the field only \
                  lets serde accept the key"
    )]
    dry: Option<String>,
    publish: Option<String>,
    landed: Option<RawLanded>,
    tap: Option<String>,
    formula: Option<String>,
    #[serde(default)]
    env: Vec<String>,
    #[serde(default)]
    secrets: Vec<String>,
    dir: Option<String>,
    version: Option<String>,
    #[serde(default)]
    files: Vec<String>,
    tag: Option<String>,
    wait: Option<u64>,
    #[serde(default)]
    after: Vec<String>,
    keeps: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawLanded {
    Command(String),
    Read { read: String, url: Option<String> },
}

/// The places `[release]` names, each after the ones it goes after, else in order of name.
pub(crate) fn parse(table: Option<&toml::Value>) -> Result<Vec<Place>> {
    let Some(table) = table else {
        return Ok(Vec::new());
    };
    let raw: BTreeMap<String, RawPlace> = table.clone().try_into()?;
    let mut places = Vec::new();
    for (name, p) in raw {
        let at = || format!("release.{name}");
        if p.tap.is_none() && p.formula.is_some() {
            bail!("release.{name}: formula needs tap, the tap's repository on GitHub");
        }
        let goes = match (p.tap, p.publish, p.landed) {
            (Some(tap), None, None) => {
                Goes::Tap(Tap::new(tap, p.formula).map_err(|e| e.context(at()))?)
            }
            (Some(_), _, _) => {
                bail!("release.{name}: a tap has its own publish and landed; drop them")
            }
            (None, Some(publish), Some(landed)) => Goes::Command {
                publish,
                landed: match landed {
                    RawLanded::Command(cmd) => Landed::Command(cmd),
                    RawLanded::Read { read, url } => Landed::Read {
                        reader: Reader::named(&read)
                            .map_err(|names| {
                                anyhow::anyhow!("no landed reader \"{read}\"; readers are {names}")
                            })
                            .with_context(at)?,
                        url,
                    },
                },
            },
            (None, _, _) => {
                bail!("release.{name}: it needs publish and landed, or tap and formula")
            }
        };
        let tag = p.tag.unwrap_or_else(|| "v{version}".into());
        if !tag.contains("{version}") {
            bail!("release.{name}: tag needs {{version}}, such as tag = \"v{{version}}\"");
        }
        if let Some(secret) = p.secrets.iter().find(|n| crate::config::replaces_given(n)) {
            bail!(
                "release.{name}: the secret {secret} would replace a variable every command \
                 gets; give it another name in secretspec.toml"
            );
        }
        let keeps = match &p.keeps {
            Some(word) => Keeps::named(word)
                .map_err(|names| anyhow::anyhow!("no keeps \"{word}\"; a place keeps {names}"))
                .with_context(at)?,
            // A tap holds one version of a formula.
            None if matches!(goes, Goes::Tap(_)) => Keeps::Newest,
            None => Keeps::default(),
        };
        let mut secrets = p.secrets;
        if matches!(goes, Goes::Tap(_)) && !secrets.iter().any(|s| s == tap::DEPLOY_KEY) {
            secrets.push(tap::DEPLOY_KEY.to_string());
        }
        places.push(Place {
            name,
            goes,
            env: p.env,
            secrets,
            dir: p.dir,
            version: p.version,
            files: p.files,
            tag,
            wait: p.wait.unwrap_or(DEFAULT_WAIT),
            after: p.after,
            keeps,
        });
    }
    ordered(places)
}

/// `places` with each one after those its `after` names, keeping their order otherwise.
fn ordered(mut left: Vec<Place>) -> Result<Vec<Place>> {
    let names: BTreeSet<String> = left.iter().map(|p| p.name.clone()).collect();
    for place in &left {
        if let Some(unknown) = place.after.iter().find(|a| !names.contains(*a)) {
            bail!(
                "release.{}: after names \"{unknown}\", which is no place of [release]; places are {}",
                place.name,
                Vec::from_iter(names).join(", ")
            );
        }
    }
    let mut done: Vec<Place> = Vec::new();
    while !left.is_empty() {
        let ready = left
            .iter()
            .position(|p| p.after.iter().all(|a| done.iter().any(|d| d.name == *a)));
        let Some(ready) = ready else {
            // What only waits for the circle is left out, so the error names the circle alone.
            while let Some(end) = left
                .iter()
                .position(|p| !left.iter().any(|other| other.after.contains(&p.name)))
            {
                left.remove(end);
            }
            let circle: Vec<&str> = left.iter().map(|p| p.name.as_str()).collect();
            bail!(
                "release: {} wait for each other through after; drop one of them",
                circle.join(", ")
            );
        };
        done.push(left.remove(ready));
    }
    Ok(done)
}

/// Turns each place's dry run into the check `release/<place>` at stage `last`, so it is
/// proven before merge like any check, and the base branch's floor holds it. A project
/// tunes that check under its own name (`[check."release/crates"]`), or turns it off: `off`
/// holds the checks turned off. `default_last` is the last stage when the table orders none of
/// its own.
pub(crate) fn add_dry_checks(
    table: &mut toml::Table,
    default_last: Option<&str>,
    off: &BTreeSet<String>,
) {
    let Some(toml::Value::Table(release)) = table.get("release") else {
        return;
    };
    let Some(last) = table
        .get("stages")
        .and_then(|s| s.get("order"))
        .and_then(toml::Value::as_array)
        .and_then(|o| o.last())
        .and_then(toml::Value::as_str)
        .or(default_last)
        .map(String::from)
    else {
        return;
    };
    let mut dry = Vec::new();
    for (name, place) in release {
        let id = format!("{CHECK_PREFIX}{name}");
        if let Some(run) = place.get("dry").and_then(toml::Value::as_str)
            && !off.contains(&id)
        {
            dry.push((id, run.to_string(), place.get("dir").cloned()));
        }
    }
    if dry.is_empty() {
        return;
    }
    let checks = table
        .entry("check")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    let Some(checks) = checks.as_table_mut() else {
        return;
    };
    for (id, run, dir) in dry {
        let check = checks
            .entry(id)
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        let Some(check) = check.as_table_mut() else {
            continue;
        };
        check
            .entry("run")
            .or_insert_with(|| toml::Value::String(run));
        check
            .entry("stage")
            .or_insert_with(|| toml::Value::String(last.clone()));
        if let Some(dir) = dir {
            check.entry("dir").or_insert(dir);
        }
    }
}

impl Place {
    /// The registry Fearlezz asks about it, when it asks one.
    fn reader(&self) -> Option<Reader> {
        match self.goes {
            Goes::Command {
                landed: Landed::Read { reader, .. },
                ..
            } => Some(reader),
            Goes::Command {
                landed: Landed::Command(_),
                ..
            }
            | Goes::Tap(_) => None,
        }
    }

    /// `script` as one of its commands: in its folder, with its variables and its secrets.
    fn command(&self, script: &str) -> Command {
        Command {
            steps: vec![script.to_string()],
            dir: self.dir.clone(),
            env: self.env.clone(),
            secrets: self.secrets.clone(),
            timeout: None,
        }
    }
}

/// A package as its file names it.
#[derive(Debug, PartialEq, Eq)]
struct Package {
    name: String,
    version: String,
}

/// What one place is asked to publish: the package, the tag and the files.
struct Release {
    package: Package,
    tag: String,
    files: Vec<String>,
}

impl Release {
    /// What a tap's formula is filled in with.
    fn fill<'a>(&'a self, at: &At<'a>) -> tap::Fill<'a> {
        tap::Fill {
            root: at.root,
            version: &self.package.version,
            tag: &self.tag,
            files: &self.files,
        }
    }

    /// How the release is named at this place: the tag for GitHub, the version elsewhere.
    fn shown(&self, place: &Place) -> String {
        let what = if place.reader() == Some(Reader::Github) {
            &self.tag
        } else {
            &self.package.version
        };
        format!("{} {what}", self.package.name)
    }
}

/// Where the release runs: the checkout and the `[env]` shell its commands run in.
pub(crate) struct At<'a> {
    pub root: &'a Path,
    pub git: &'a Git,
    pub shell: Option<&'a str>,
    pub github: GitHub,
}

/// The repository on GitHub, from the workflow or the origin remote, and its API.
pub(crate) struct GitHub {
    pub repository: Option<String>,
    pub api: String,
}

/// What a release run does with a place that does not have the release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Publishes to it and waits until it shows the release.
    Publish,
    /// Only says so: no publish command runs.
    Plan,
}

/// How one place came out, with the line that says it.
enum Came {
    /// It has what it should: the release, or a newer one it keeps instead.
    Has(String),
    /// It does not have the release, which a plan leaves so.
    Lacks(String),
}

/// Publishes every place that does not have its version yet, each after the other, or only
/// asks each, as `mode` says, and says what is next. A place that fails leaves the others to
/// go, but for those that go after it. Returns whether every place has its release.
pub(crate) fn run(places: &[Place], at: &At<'_>, mode: Mode) -> bool {
    if places.is_empty() {
        println!("no place to release to in fearlezz.toml");
        println!(
            "next: add one: use = [\"crates\"] (or npm, pub, github), or a [release.<place>] of your own with publish and landed, or with a Homebrew tap and formula"
        );
        return true;
    }
    let mut has = BTreeSet::new();
    let mut lacks = Vec::new();
    for place in places {
        let before = place.after.iter().find(|a| !has.contains(a.as_str()));
        if let (Mode::Publish, Some(before)) = (mode, before) {
            println!(
                "{}: not tried: {before} does not have its release yet",
                place.name
            );
            continue;
        }
        match release(place, at, mode) {
            Ok(Came::Has(line)) => {
                println!("{}: {line}", place.name);
                has.insert(place.name.as_str());
            }
            Ok(Came::Lacks(line)) => {
                let goes = before.map(|b| format!(", and goes after {b}"));
                println!("{}: {line}{}", place.name, goes.unwrap_or_default());
                lacks.push(place.name.as_str());
            }
            Err(e) => println!("{}: {e:#}", place.name),
        }
    }
    let ok = has.len() == places.len();
    if ok {
        println!("next: every place has its release");
    } else if mode == Mode::Publish {
        println!(
            "next: fix what failed, then fearlezz run --release again; places that have the release are skipped"
        );
    } else if has.len() + lacks.len() == places.len() {
        println!(
            "next: not released yet: {}; the release workflow publishes with fearlezz run --release",
            lacks.join(", ")
        );
    } else {
        println!("next: fix what could not be asked, then fearlezz run --release --plan again");
    }
    ok
}

/// Where a release stands among the ones origin has tagged.
enum Standing {
    Newest,
    /// It is not the newest, and why.
    Older(String),
    /// Origin does not have its tag, so nothing can be said, and why.
    Untagged(String),
}

/// Whether `release` is the newest by the tags on origin of the place's own pattern. Only a
/// released version of three numbers counts, so neither a prerelease nor a tag that moves
/// (`v1`) is ever the newest.
fn standing(place: &Place, release: &Release, git: &Git) -> Result<Standing> {
    let (tag, version) = (&release.tag, release.package.version.as_str());
    if version.split('+').next().is_some_and(|v| v.contains('-')) {
        return Ok(Standing::Older(format!("{tag} is a prerelease")));
    }
    let tags = git
        .origin_tags()
        .context("asking origin for its tags, to see whether this release is the newest")?;
    if !tags.contains(tag) {
        return Ok(Standing::Untagged(format!(
            "origin has no tag {tag}, so whether it is the newest release is unknown; set tag \
             in [release.{}] to how the release is tagged",
            place.name
        )));
    }
    let (before, after) = place.tag.split_once("{version}").unwrap_or_default();
    let newest = tags
        .iter()
        .filter_map(|tag| {
            let version = tag.strip_prefix(before)?.strip_suffix(after)?;
            released(version).then(|| (Version::parse(version), tag))
        })
        .max();
    Ok(match newest {
        Some((newest, newer)) if newest > Version::parse(version) => {
            Standing::Older(format!("{newer} is newer than {tag}"))
        }
        _ => Standing::Newest,
    })
}

/// Whether `version` is three numbers, with or without build metadata.
fn released(version: &str) -> bool {
    let numbers = version.split('+').next().unwrap_or_default();
    let parts: Vec<&str> = numbers.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| p.parse::<u64>().is_ok())
}

/// What the place lacks that only the project can name. A piece may leave it out, so it is
/// asked for when the release runs.
fn lacks(place: &Place) -> Result<()> {
    let reader = place.reader();
    if place.version.is_none() && reader.and_then(Reader::manifest).is_none() {
        bail!(
            "name the file its version comes from in [release.{}], such as version = \"Cargo.toml\"",
            place.name
        );
    }
    if reader == Some(Reader::Github) && place.files.is_empty() {
        bail!(
            "name the built files it carries in [release.{}], such as files = [\"dist/*\"]",
            place.name
        );
    }
    Ok(())
}

/// Releases to one place, or asks it, as `mode` says.
fn release(place: &Place, at: &At<'_>, mode: Mode) -> Result<Came> {
    lacks(place)?;
    let package = package(place, at.root)?;
    let release = Release {
        tag: place.tag.replace("{version}", &package.version),
        files: files(&place.files, at.root)?,
        package,
    };
    let shown = release.shown(place);
    if place.keeps == Keeps::Newest {
        match standing(place, &release, at.git)? {
            Standing::Newest => {}
            Standing::Older(why) => return Ok(Came::Has(format!("stays as it is: {why}"))),
            Standing::Untagged(why) if mode == Mode::Plan => {
                return Ok(Came::Lacks(format!("{shown} is not there: {why}")));
            }
            Standing::Untagged(why) => bail!(why),
        }
    }
    // Absolute, so a command that runs in the place's folder finds them too.
    let files: Vec<String> = release
        .files
        .iter()
        .map(|f| at.root.join(f).display().to_string())
        .collect();
    let reason = format!("the Fearlezz release to {}", place.name);
    let call = Call {
        args: &files,
        ..Call::default()
    }
    .var("FEARLEZZ_VERSION", &release.package.version)
    .var("FEARLEZZ_TAG", &release.tag);
    let project = Project::new(at.root, at.shell);
    let secrets = project.given(&place.command(""), &reason)?;
    let commands = Commands {
        place,
        project,
        reach: match &place.goes {
            Goes::Tap(_) => Some(Reach::new(
                &at.github.api,
                &github_token(&secrets),
                secrets.get(tap::DEPLOY_KEY),
            )?),
            Goes::Command { .. } => None,
        },
        call,
        secrets,
    };
    let why = match landed(place, &release, at, &commands)? {
        Ok(()) => return Ok(Came::Has(format!("{shown} is already there"))),
        Err(why) => why.map(|w| format!(": {w}")).unwrap_or_default(),
    };
    if mode == Mode::Plan {
        return Ok(Came::Lacks(format!("{shown} is not there{why}")));
    }
    println!("{}: publishing {shown}", place.name);
    publish(place, &release, at, &commands)?;
    let deadline = Instant::now() + Duration::from_secs(place.wait);
    loop {
        // A registry that stumbles once (a 502, a rate limit) is asked again until the end.
        let why = match landed(place, &release, at, &commands) {
            Ok(Ok(())) => return Ok(Came::Has(format!("{shown} landed"))),
            Ok(Err(why)) => why,
            Err(e) => Some(format!("{e:#}")),
        };
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            let why = why.map(|w| format!(": {w}")).unwrap_or_default();
            bail!("{shown} did not land within {} s{why}", place.wait);
        }
        std::thread::sleep(left.min(POLL));
    }
}

/// A place's commands for one release: with its version, tag and files, and the place's
/// secrets.
struct Commands<'a> {
    place: &'a Place,
    project: Project<'a>,
    call: Call<'a>,
    secrets: Secrets,
    /// How its tap is reached, when it is one.
    reach: Option<Reach>,
}

impl Commands<'_> {
    fn reach(&self) -> Result<&Reach> {
        self.reach.as_ref().context("the place is no tap")
    }

    /// Runs `script`, one of the place's commands.
    fn run(&self, script: &str, output: Output<'_>) -> Result<crate::process::Ran> {
        let command = self.place.command(script);
        self.project
            .run(&command, &self.call, &self.secrets, output)
    }
}

/// Publishes the release to the place.
fn publish(place: &Place, release: &Release, at: &At<'_>, commands: &Commands<'_>) -> Result<()> {
    match &place.goes {
        Goes::Command { publish, .. } => {
            let ran = commands
                .run(publish, Output::Terminal)
                .with_context(|| format!("starting the publish command of {}", place.name))?;
            if !ran.exit.success() {
                let code = ran
                    .exit
                    .code()
                    .map_or_else(|| "a signal".to_string(), |c| format!("exit code {c}"));
                bail!("publish ended with {code}");
            }
            Ok(())
        }
        Goes::Tap(tap) => tap.push(
            &tap.filled(&release.fill(at))?,
            &release.shown(place),
            commands.reach()?,
        ),
    }
}

/// Whether the place has the release: Ok, or Err with why not when the reader can say. A
/// landed command runs as one of `commands`, and a reader asks with their tokens.
fn landed(
    place: &Place,
    release: &Release,
    at: &At<'_>,
    commands: &Commands<'_>,
) -> Result<Result<(), Option<String>>> {
    let landed = match &place.goes {
        Goes::Command { landed, .. } => landed,
        Goes::Tap(tap) => {
            let formula = tap.filled(&release.fill(at))?;
            let has = tap.has(&formula, commands.reach()?)?;
            return Ok(has.map_err(Some));
        }
    };
    match landed {
        Landed::Command(script) => {
            let ran = commands
                .run(script, Output::Nowhere)
                .with_context(|| format!("starting the landed command of {}", place.name))?;
            Ok(if ran.exit.success() {
                Ok(())
            } else {
                Err(None)
            })
        }
        Landed::Read { reader, url } => {
            let url = url.as_deref().map(|u| u.trim_end_matches('/'));
            let p = &release.package;
            match reader {
                Reader::Crates => crates_has(url.unwrap_or("https://index.crates.io"), p),
                Reader::Npm => npm_has(url.unwrap_or("https://registry.npmjs.org"), p),
                Reader::Pub => {
                    let url = url.unwrap_or("https://pub.dev");
                    found(&format!(
                        "{url}/api/packages/{}/versions/{}",
                        p.name, p.version
                    ))
                }
                Reader::Github => github_has(url, release, at, &commands.secrets),
            }
        }
    }
}

/// GET `url`: the status and the answer.
fn get(url: &str, token: &str) -> Result<(u16, Value)> {
    host::curl_within("GET", url, token, &[], Body::None, Some(Limit::within(10)))
}

/// Whether `url` exists: 200 yes, 404 no, anything else an error.
fn found(url: &str) -> Result<Result<(), Option<String>>> {
    match get(url, "")? {
        (200, _) => Ok(Ok(())),
        (404, _) => Ok(Err(None)),
        (code, _) => bail!("GET {url} answered {code}"),
    }
}

/// Whether the package's document on the registry lists the version. The abbreviated
/// document is the one npm install reads; every registry serves it for scoped names too.
fn npm_has(registry: &str, p: &Package) -> Result<Result<(), Option<String>>> {
    let url = format!("{registry}/{}", p.name.replace('/', "%2f"));
    let answer = match host::curl_within(
        "GET",
        &url,
        "",
        &["Accept: application/vnd.npm.install-v1+json"],
        Body::None,
        Some(Limit::within(10)),
    )? {
        (200, answer) => answer,
        (404, _) => return Ok(Err(None)),
        (code, _) => bail!("GET {url} answered {code}"),
    };
    let listed = answer
        .get("versions")
        .and_then(|v| v.get(&p.version))
        .is_some();
    Ok(if listed { Ok(()) } else { Err(None) })
}

/// The folder of crates.io's sparse index a crate's file is in.
fn index_prefix(name: &str) -> String {
    // Crate names are ASCII; chars keep a stray other name from panicking.
    let part =
        |from: usize, to: usize| -> String { name.chars().skip(from).take(to - from).collect() };
    match name.chars().count() {
        1 => "1".to_string(),
        2 => "2".to_string(),
        3 => format!("3/{}", part(0, 1)),
        _ => format!("{}/{}", part(0, 2), part(2, 4)),
    }
}

/// Whether crates.io's sparse index lists the version, the index cargo itself reads.
fn crates_has(index: &str, p: &Package) -> Result<Result<(), Option<String>>> {
    let name = p.name.to_lowercase();
    let url = format!("{index}/{}/{name}", index_prefix(&name));
    let text = match get(&url, "")? {
        (200, Value::String(text)) => text,
        // One line of JSON comes back parsed.
        (200, value) => value.to_string(),
        (404, _) => return Ok(Err(None)),
        (code, _) => bail!("GET {url} answered {code}"),
    };
    let listed = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .any(|v| v.get("vers").and_then(Value::as_str) == Some(p.version.as_str()));
    Ok(if listed { Ok(()) } else { Err(None) })
}

/// The token GitHub is asked with: the place's own first, which SecretSpec may have given, then
/// Fearlezz's.
fn github_token(secrets: &Secrets) -> String {
    ["GITHUB_TOKEN", "GH_TOKEN"]
        .iter()
        .find_map(|n| {
            secrets
                .get(n)
                .map(str::to_string)
                .or_else(|| std::env::var(n).ok().filter(|v| !v.is_empty()))
        })
        .unwrap_or_default()
}

/// Whether the GitHub release of the tag is public and carries every file with the same bytes, by the
/// SHA-256 digest GitHub keeps of each asset (by size where it keeps none).
fn github_has(
    url: Option<&str>,
    release: &Release,
    at: &At<'_>,
    secrets: &Secrets,
) -> Result<Result<(), Option<String>>> {
    let root = at.root;
    let api = url.unwrap_or(&at.github.api);
    let repository = at.github.repository.as_deref().context(
        "no GitHub repository: set GITHUB_REPOSITORY, or give the checkout a github.com origin remote",
    )?;
    let token = github_token(secrets);
    let url = format!(
        "{}/repos/{repository}/releases/tags/{}",
        api.trim_end_matches('/'),
        release.tag
    );
    let answer = match get(&url, &token)? {
        (200, answer) => answer,
        (404, _) => return Ok(Err(Some(format!("no release of {}", release.tag)))),
        (code, _) => bail!("GET {url} answered {code}"),
    };
    // GitHub answers a tag only for a published release; a draft is never taken for one.
    if answer.get("draft").and_then(Value::as_bool) == Some(true) {
        return Ok(Err(Some(format!(
            "the release of {} is still a draft",
            release.tag
        ))));
    }
    let assets = answer
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for file in &release.files {
        let path = root.join(file);
        let name = Path::new(file)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let Some(asset) = assets
            .iter()
            .find(|a| a.get("name").and_then(Value::as_str) == Some(name.as_str()))
        else {
            return Ok(Err(Some(format!("{name} is not there"))));
        };
        let same = match asset.get("digest").and_then(Value::as_str) {
            Some(digest) => {
                let bytes =
                    std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
                digest.strip_prefix("sha256:") == Some(crate::files::sha256_hex(&bytes).as_str())
            }
            None => {
                asset.get("size").and_then(Value::as_u64) == Some(std::fs::metadata(&path)?.len())
            }
        };
        if !same {
            return Ok(Err(Some(format!("{name} there has other bytes"))));
        }
    }
    Ok(Ok(()))
}

/// The file the place's version comes from, relative to the root.
fn manifest_path(place: &Place) -> PathBuf {
    if let Some(file) = &place.version {
        return PathBuf::from(file);
    }
    let file = place
        .reader()
        .and_then(Reader::manifest)
        .unwrap_or_default();
    match &place.dir {
        Some(dir) => Path::new(dir).join(file),
        None => PathBuf::from(file),
    }
}

/// The package the place's file names.
fn package(place: &Place, root: &Path) -> Result<Package> {
    let rel = manifest_path(place);
    let path = root.join(&rel);
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("reading {} for the version", rel.display()))?;
    let file = rel
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let extension = rel.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let found = match (file.as_str(), extension) {
        ("Cargo.toml", _) => cargo_package(&text, &path, root),
        ("package.json", _) => json_package(&text),
        ("pubspec.yaml", _) => pubspec_package(&text),
        (_, "plist") => plist_package(&text, &rel),
        (_, "xcconfig") => xcconfig_package(&text, &rel),
        (_, "pbxproj") => bail!(
            "{}: Xcode keeps a version there per build configuration and rewrites the file, so \
             release-please cannot bump it; move MARKETING_VERSION into an .xcconfig the \
             project's build configurations are based on, and name that file with version",
            rel.display()
        ),
        _ => bail!(
            "{}: Fearlezz reads a version from Cargo.toml, package.json, pubspec.yaml, an Apple \
             app's Info.plist or an .xcconfig",
            rel.display()
        ),
    };
    found.with_context(|| format!("reading {}", rel.display()))
}

fn cargo_package(text: &str, path: &Path, root: &Path) -> Result<Package> {
    let table: toml::Table = toml::from_str(text)?;
    let package = table
        .get("package")
        .and_then(toml::Value::as_table)
        .context("it has no [package]; name the crate's own Cargo.toml with dir or version in its [release] place")?;
    let name = package
        .get("name")
        .and_then(toml::Value::as_str)
        .context("its package has no name")?
        .to_string();
    let version = match package.get("version") {
        Some(toml::Value::String(v)) => v.clone(),
        Some(toml::Value::Table(t))
            if t.get("workspace").and_then(toml::Value::as_bool) == Some(true) =>
        {
            workspace_version(path, root)?
        }
        _ => bail!("its package has no version"),
    };
    Ok(Package { name, version })
}

/// The version of the workspace above `path` (`[workspace.package] version`).
fn workspace_version(path: &Path, root: &Path) -> Result<String> {
    let mut dir = path.parent();
    while let Some(d) = dir {
        let manifest = d.join("Cargo.toml");
        // The package's own file comes first: a root Cargo.toml can hold both.
        if let Ok(text) = std::fs::read_to_string(&manifest) {
            let table: toml::Table = toml::from_str(&text)?;
            if let Some(ws) = table.get("workspace") {
                return ws
                    .get("package")
                    .and_then(|p| p.get("version"))
                    .and_then(toml::Value::as_str)
                    .map(String::from)
                    .with_context(|| {
                        format!("{} has no [workspace.package] version", manifest.display())
                    });
            }
        }
        if d == root {
            break;
        }
        dir = d.parent();
    }
    bail!("it takes its version from a workspace, but no workspace is above it")
}

fn json_package(text: &str) -> Result<Package> {
    let v: Value = serde_json::from_str(text)?;
    let field = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .map(String::from)
            .with_context(|| format!("it has no {k}"))
    };
    Ok(Package {
        name: field("name")?,
        version: field("version")?,
    })
}

/// The top level `name:` and `version:` of a pubspec.
fn pubspec_package(text: &str) -> Result<Package> {
    let field = |k: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(k)?.strip_prefix(':'))
            .map(|v| {
                let v = v.split(" #").next().unwrap_or(v).trim();
                v.trim_matches(|c| c == '"' || c == '\'').to_string()
            })
            .filter(|v| !v.is_empty())
            .with_context(|| format!("it has no {k}"))
    };
    Ok(Package {
        name: field("name")?,
        version: field("version")?,
    })
}

/// An Apple app's marketing version, as written in the file release-please bumps: a plain
/// version, never a build setting it refers to or a placeholder a build script replaces.
/// `setting` says what to do when it refers to a build setting.
fn marketing_version(version: &str, key: &str, setting: &str) -> Result<String> {
    if version.contains("$(") || version.contains("${") {
        bail!("its {key} is {version}, a build setting; {setting}");
    }
    if version.is_empty() {
        bail!(
            "its {key} is empty; keep the real version in the file, such as 1.0.0, which \
             release-please bumps"
        );
    }
    if !version.starts_with(|c: char| c.is_ascii_digit()) {
        bail!(
            "its {key} {version} is not a version; keep the real version in the file, such as \
             1.0.0, which release-please bumps"
        );
    }
    Ok(version.to_string())
}

/// Whether a name is written out, not a build setting Xcode fills in (`$(PRODUCT_NAME)`).
fn literal(name: &&String) -> bool {
    !name.is_empty() && !name.contains("$(") && !name.contains("${")
}

/// An Apple app's Info.plist: its marketing version (`CFBundleShortVersionString`) and its
/// name (`CFBundleName`, else `CFBundleExecutable`, else the folder the file is in, as an
/// Xcode target's Info.plist sits in the target's folder), read from the top level dictionary.
fn plist_package(text: &str, rel: &Path) -> Result<Package> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(text);
    let mut fields = BTreeMap::new();
    // How deep in dictionaries and arrays the reader is: the app's own keys are at depth 1.
    let mut depth = 0usize;
    // The last key at depth 1 and the text of the element being read there.
    let mut key: Option<String> = None;
    let mut value = String::new();
    loop {
        match reader.read_event()? {
            Event::Start(e) => match e.name().as_ref() {
                "dict" | "array" => {
                    depth += 1;
                    if depth == 2 {
                        key = None;
                    }
                }
                _ => value.clear(),
            },
            Event::Text(t) => value.push_str(&t.xml_content(quick_xml::XmlVersion::Implicit1_0)),
            Event::CData(c) => value.push_str(&c.xml_content(quick_xml::XmlVersion::Implicit1_0)),
            Event::GeneralRef(r) => match r.resolve_char_ref()? {
                Some(c) => value.push(c),
                None => value.push(match r.as_ref() {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    _ => '\'',
                }),
            },
            Event::End(e) if depth == 1 => match e.name().as_ref() {
                "dict" | "array" => depth -= 1,
                "key" => key = Some(value.trim().to_string()),
                "string" => {
                    if let Some(k) = key.take() {
                        fields.entry(k).or_insert_with(|| value.trim().to_string());
                    }
                }
                _ => key = None,
            },
            Event::End(e) => {
                if matches!(e.name().as_ref(), "dict" | "array") {
                    depth = depth.saturating_sub(1);
                }
            }
            // `<string/>` is a string as empty as `<string></string>`.
            Event::Empty(e) if depth == 1 => {
                if let (Some(k), "string") = (key.take(), e.name().as_ref()) {
                    fields.entry(k).or_insert_with(String::new);
                }
            }
            Event::Eof => break,
            Event::Empty(_)
            | Event::Comment(_)
            | Event::Decl(_)
            | Event::PI(_)
            | Event::DocType(_) => {}
        }
    }
    let short = "CFBundleShortVersionString";
    let version = fields
        .get(short)
        .with_context(|| format!("it has no {short}"))?;
    let folder = rel
        .parent()
        .and_then(Path::file_name)
        .map(|f| f.to_string_lossy().into_owned());
    let name = fields
        .get("CFBundleName")
        .filter(literal)
        .or_else(|| fields.get("CFBundleExecutable").filter(literal))
        .cloned()
        .or(folder)
        .context("it has no CFBundleName")?;
    Ok(Package {
        name,
        version: marketing_version(
            version,
            short,
            "name the .xcconfig that sets it with version in its [release] place",
        )?,
    })
}

/// An .xcconfig: its marketing version (`MARKETING_VERSION`, the last one set for every
/// configuration, as Xcode reads it) and its name (`PRODUCT_NAME`, else the file's own).
fn xcconfig_package(text: &str, rel: &Path) -> Result<Package> {
    let mut settings = BTreeMap::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or_default();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        // A setting for some configurations only (`KEY[config=Debug]`) is not the release's.
        let key = key.trim();
        if key.contains('[') || key.starts_with('#') {
            continue;
        }
        settings.insert(key.to_string(), value.trim().to_string());
    }
    let version = settings
        .get("MARKETING_VERSION")
        .filter(|v| !v.is_empty())
        .context(
            "it sets no MARKETING_VERSION; name the .xcconfig that sets it, not one that \
             includes it",
        )?;
    let name = settings
        .get("PRODUCT_NAME")
        .filter(literal)
        .cloned()
        .or_else(|| rel.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_default();
    Ok(Package {
        name,
        version: marketing_version(
            version,
            "MARKETING_VERSION",
            "set the version itself here, such as 1.0.0, which release-please bumps",
        )?,
    })
}

/// The files the globs name under the root, sorted; each glob must name at least one.
fn files(globs: &[String], root: &Path) -> Result<Vec<String>> {
    let mut all = Vec::new();
    for glob in globs {
        let matcher = globset::GlobBuilder::new(glob)
            .literal_separator(true)
            .build()
            .with_context(|| format!("files: {glob}"))?
            .compile_matcher();
        // Only the folder before the first pattern character is walked.
        let base: PathBuf = Path::new(glob)
            .components()
            .take_while(|c| {
                !c.as_os_str()
                    .to_string_lossy()
                    .contains(['*', '?', '[', '{'])
            })
            .collect();
        let found: Vec<String> = crate::files::walk(root, &root.join(&base))
            .into_iter()
            .filter(|rel| matcher.is_match(rel))
            .collect();
        if found.is_empty() {
            bail!("files: {glob} matches no file; build them before the release");
        }
        all.extend(found);
    }
    all.sort();
    all.dedup();
    // A release names its files by their names alone, so two of one name would overwrite.
    let mut names = BTreeSet::new();
    for file in &all {
        let name = Path::new(file).file_name().unwrap_or_default();
        if !names.insert(name.to_os_string()) {
            bail!(
                "files: two files are called {}; a release names its files by name alone",
                name.to_string_lossy()
            );
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sparse_index_folder_follows_the_length_of_the_name() {
        assert_eq!(index_prefix("a"), "1");
        assert_eq!(index_prefix("ab"), "2");
        assert_eq!(index_prefix("abc"), "3/a");
        assert_eq!(index_prefix("serde"), "se/rd");
    }

    #[test]
    fn a_pubspec_version_keeps_its_build_and_drops_quotes_and_comments() {
        let p =
            pubspec_package("name: 'w'\nversion: 1.0.0+2 # bumped\ndependencies:\n  name: other\n")
                .unwrap();
        assert_eq!(
            p,
            Package {
                name: "w".into(),
                version: "1.0.0+2".into()
            }
        );
    }
}
