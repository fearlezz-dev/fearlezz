//! The floor of a change's proof: the config of the commit where the branch left the base
//! branch. A change may add proof but never take it away, so a full run at the final stage
//! compares the change's config with that one. Proof is about behaviour, so the floor judges
//! the checks, never which files they read.
//!
//! Each part of the base's config is taken apart field by field, so a field someone adds does not
//! compile until they decide here whether it can weaken the proof.
#![expect(
    clippy::unneeded_field_pattern,
    reason = "with `..` a new field would be forgotten without a word"
)]

use anyhow::Result;
use fearlezz_proof::floor::{Change, Name, PAST, Part, Weakening, names_diff};
use fearlezz_proof::review::Accept;

use crate::base::{Bases, plain};
use crate::config::{self, Builtin, Config, Env, Ports};
use crate::coverage::Coverage;
use crate::findings::Scope;
use crate::legs::Platform;
use crate::lints::Tool;
use crate::names::Named as _;
use crate::state::Worktree;

/// How a branch that rightly names itself as `base`, such as a maintenance branch, is believed:
/// what `Bases::vouched` asks for.
const BASE_NOTE: &str = "  note: a maintenance branch may name itself as base: in a pull request \
                         into it, in a run on that branch itself where GitHub protects it, and in local \
                         work once the branch on its remote names itself; the pull request that first \
                         names it starts as a draft";

/// Which host is asked about a change of the host: see `Bases::proof_host`.
const HOST_NOTE: &str = "  note: a change of the proof host counts once it is merged; until then \
                         only the one the base branch names is asked, if it names one";

/// Where what a change weakens gets past the job that judges it.
pub(crate) enum Gate {
    /// Nowhere but the job: an admin merges past the required check.
    Job,
    /// The proof host took the run: an admin's accept on its page runs the job again.
    Host,
    /// The proof host took the run but could not be asked, or did not get its end, so no
    /// accept can reach it: the job is the gate, as without a host.
    Unasked,
    /// An admin accepted exactly this on the proof page.
    Accepted(Accept),
}

/// What a change takes away from the proof the base branch requires.
#[derive(Default)]
pub(crate) struct Floor {
    /// What weakened, one per part of the config, with every way it did.
    pub weakened: Vec<Weakening>,
}

impl Floor {
    /// Compares the change's config with the one on its base commit. Without a config there,
    /// there is no floor.
    pub(crate) fn read(head: &Config, wt: &Worktree, bases: &Bases) -> Result<Floor> {
        let opened = bases.at(&wt.git, &wt.base)?;
        let Some(base) = &opened.config else {
            return Ok(Floor::default());
        };
        let mut weakened: Vec<Weakening> = Vec::new();
        for (part, change) in weakenings(base, head, &wt.files) {
            let how = change.to_string();
            if let Some(w) = weakened.iter_mut().find(|w| w.part == part) {
                if !w.hows.contains(&how) {
                    w.hows.push(how);
                }
            } else {
                let path = part.path();
                weakened.push(Weakening {
                    was: base.part(&path),
                    now: head.part(&path),
                    part,
                    hows: vec![how],
                });
            }
        }
        Ok(Floor { weakened })
    }

    pub(crate) fn holds(&self) -> bool {
        self.weakened.is_empty()
    }

    /// Whether it holds at `gate`: nothing weakens, or an admin accepted what does.
    pub(crate) fn holds_at(&self, gate: &Gate) -> bool {
        self.holds() || matches!(gate, Gate::Accepted(_))
    }

    /// The lines a run prints: what weakens, and how it gets past `gate` or that it did.
    pub(crate) fn lines(&self, gate: &Gate) -> Vec<String> {
        let mut lines: Vec<String> = self
            .weakened
            .iter()
            .flat_map(|w| {
                w.hows
                    .iter()
                    .map(|how| format!("weakens {}: {how}", w.part.name()))
            })
            .collect();
        if !self.weakened.is_empty() {
            lines.push(match gate {
                Gate::Accepted(accept) => {
                    format!("  accepted by {} on the proof page", accept.by)
                }
                Gate::Host => "  fix: keep the proof the base branch requires; when it must \
                               change, an admin accepts it on the proof page, which runs this \
                               job again"
                    .into(),
                Gate::Job => format!("  fix: keep the proof the base branch requires; {PAST}"),
                Gate::Unasked => format!(
                    "  fix: the proof host could not be asked, so it fails as without a host: \
                     keep the proof the base branch requires; {PAST}"
                ),
            });
        }
        for (setting, note) in [("base", BASE_NOTE), ("host", HOST_NOTE)] {
            if self
                .weakened
                .iter()
                .any(|w| matches!(&w.part, Part::Setting(name) if name == setting))
            {
                lines.push(note.into());
            }
        }
        lines
    }
}

/// Whether `check` is the copy `each` made for a project folder that, in the change, is no
/// longer a project of that check (renamed, removed, or now a member of a workspace above it):
/// the check goes with its folder. Removing `each` itself, or one folder's check while its
/// folder stays, is gone.
fn gone_with_its_folder(base: &Config, head: &Config, check: &config::Check) -> bool {
    let folder = check.command.dir.as_deref().unwrap_or(".");
    base.fanned.iter().any(|(id, folders)| {
        let named = if folder == "." {
            check.id == *id
        } else {
            check.id == format!("{id}/{folder}")
        };
        named
            && folders.iter().any(|f| f == folder)
            && head
                .fanned
                .get(id)
                .is_some_and(|now| !now.iter().any(|f| f == folder))
    })
}

/// How `head` proves less than `base`: a check gone, running another command, at a later
/// stage, reporting or reading findings otherwise, taking fewer pictures (see
/// [`config::Pictures::weakenings`]), rules covering fewer of `files`, and new `no_proof` globs
/// or dropped negations, each as the part and how, in the order found. Which files a check
/// reads is only a speed hint, so it never weakens.
fn weakenings(base: &Config, head: &Config, files: &[String]) -> Vec<(Part, Change)> {
    let Config {
        checks,
        env,
        settings: tools,
        no_proof,
        platforms,
        // The order of the stages, which each check's own stage is compared by.
        stages: _,
        // What this run proves, not what the config says.
        scheduled: _,
        // The branch itself: `head` says both below.
        base: _,
        base_written: _,
        // What this run compares with, not what the config says.
        base_held: _,
        // Both in `Config::proof_host` below.
        host: _,
        host_off: _,
        // Each place's dry run is a check of its own.
        releases: _,
        // How the config was read.
        table: _,
        origins: _,
        fanned: _,
    } = base;
    // A scheduled check has a floor too: its run proves the default branch on a schedule.
    let mut found: Vec<(Part, Change)> = checks
        .iter()
        .flat_map(|b| check_weakenings(base, head, b, files))
        .collect();
    // Checks that share a lints table would name its weakenings once each.
    let mut seen = std::collections::BTreeSet::new();
    found.retain(|w: &(Part, Change)| seen.insert(w.clone()));
    found.extend(settings(tools.weakenings(&head.settings)));
    found.extend(settings(env_weakenings(env, &head.env)));
    for b in platforms {
        let Platform {
            name,
            runs_on,
            os,
            matrix,
            // Which checks it runs, which each check's `on` says.
            default: _,
            reuse_on_push,
        } = b;
        // One that is gone is gone from each check's `on` too.
        let Some(h) = head.platforms.iter().find(|h| h.name == *name) else {
            continue;
        };
        let mut say = |how: Change| found.push((Part::Setting(format!("platform.{name}")), how));
        if h.runs_on != *runs_on || h.os != *os || h.matrix != *matrix {
            say("it runs on another machine".into());
        }
        // A push that proves a platform fresh is what catches a check whose inputs leave out a
        // file it reads.
        if h.reuse_on_push && !reuse_on_push {
            say("a push to the default branch no longer always proves it fresh".into());
        }
    }
    // `head.base` is the branch the base branch says (see `Bases::branch`), so this change is
    // compared with it whatever it writes; once merged, later ones would follow what it wrote.
    if plain(&head.base_written) != plain(&head.base) {
        found.push((
            Part::Setting("base".into()),
            Change::replaced(
                "it compares the change with another branch",
                &head.base,
                &head.base_written,
            ),
        ));
    }
    // The host shows the pictures to a person and passes on an admin's accept, so another one
    // could accept whatever a later change weakens.
    let how = match (base.proof_host(), head.proof_host()) {
        (Some(was), Some(now)) if was != now => Some(Change::replaced(
            "its proof goes to another proof host",
            was,
            now,
        )),
        (Some(was), None) => Some(format!("it turns the proof host off ({was})").into()),
        (None, Some(now)) => Some(format!("it turns a proof host on ({now})").into()),
        (Some(_), Some(_)) | (None, None) => None,
    };
    if let Some(how) = how {
        found.push((Part::Setting("host".into()), how));
    }
    for name in head.no_proof.widenings(no_proof) {
        found.push((Part::Setting("no_proof".into()), Change::Exempts(name)));
    }
    found
}

/// How `head` proves less than `base` of the base's check `b`, each as the part and how.
fn check_weakenings(
    base: &Config,
    head: &Config,
    b: &config::Check,
    files: &[String],
) -> Vec<(Part, Change)> {
    let config::Check {
        id,
        // In `command` below.
        command: _,
        stage,
        schedule,
        needs:
            config::Needs {
                screen,
                // Without what it needs its tests fail. Open (ROADMAP): unless they skip
                // themselves.
                services: _,
                envtest: _,
                preview: _,
            },
        // How it judges what it finds, in `findings` below.
        findings: _,
        tests,
        coverage: measures,
        test_files,
        pictures,
        flaky_tests,
        generates,
        // Its rules; the settings are a part of their own. Open (ROADMAP): `[commits]`.
        builtin,
        on,
        // A speed hint. Open (ROADMAP): coverage counts only the files it names.
        inputs: _,
        // Where and when it runs, never what.
        job: _,
        light: _,
        alone: _,
    } = b;
    let mut found = Vec::new();
    let mut say = |how: Change| found.push((Part::Check(id.clone()), how));
    let Some(h) = head.checks.iter().find(|h| h.id == *id) else {
        if !gone_with_its_folder(base, head, b) {
            say("it is gone".into());
        }
        return found;
    };
    command(&b.command, &h.command)
        .into_iter()
        .for_each(&mut say);
    for platform in on.iter().filter(|p| !h.on.contains(p)) {
        say(format!("it no longer runs on {platform}").into());
    }
    if h.schedule && !schedule {
        say("it runs on a schedule instead of for each change".into());
    }
    let base_stage = base.stages.name(*stage);
    if head.stages.find(base_stage).is_none_or(|s| h.stage > s) {
        say(format!("it moves to a later stage than {base_stage}").into());
    }
    for how in findings(b, h) {
        say(how);
    }
    // Leaving the simulator or a Linux display moves the check to a screen CI cannot
    // record (this machine's window) or another system's runner.
    if screen.owned() && std::mem::discriminant(screen) != std::mem::discriminant(&h.needs.screen) {
        say(Change::replaced(
            "it runs on another screen",
            screen.describe(),
            h.needs.screen.describe(),
        ));
    }
    for how in pictures.weakenings(&h.pictures) {
        say(how);
    }
    if let Some(how) = h.flaky_tests.widened(flaky_tests, "tests") {
        say(how);
    }
    let (bg, hg) = (generates.patterns(), h.generates.patterns());
    if !bg.is_empty() && !generates.widenings(&h.generates).is_empty() {
        say(if hg.is_empty() {
            format!("it no longer checks generated files ({})", bg.join(", ")).into()
        } else {
            Change::replaced(
                "it checks fewer generated files",
                bg.join(", "),
                hg.join(", "),
            )
        });
    }
    match (tests, &h.tests) {
        (Some(_), None) => say("it no longer counts its tests".into()),
        (Some(was), Some(now)) => was.weakenings(now).into_iter().for_each(&mut say),
        (None, _) => {}
    }
    // Which files are tests decides what runs on the base commit, so any change to it
    // could hide a fix whose tests do not fail there. Naming them the first time is fine,
    // unless the check measures coverage, which never counts a test file.
    let measured = measures.is_some() && h.coverage.is_some();
    if (measured || !test_files.patterns().is_empty())
        && h.test_files.patterns() != test_files.patterns()
    {
        say("it names other test files".into());
    }
    if let (Some(bf), Some(hf)) = (&b.findings, &h.findings) {
        for tool in bf.tools.iter().filter(|t| hf.tools.contains(t)) {
            found.extend(settings(bf.levels.weakenings(&hf.levels, *tool)));
        }
    }
    found.extend(coverage(b, h));
    if let (Some(Builtin::Rules(br)), Some(Builtin::Rules(hr))) = (builtin, &h.builtin) {
        found.extend(settings(br.weakenings(hr, files)));
    }
    found
}

/// How the head's check runs its command `h` otherwise than the base's, `b`.
fn command(b: &config::Command, h: &config::Command) -> Vec<Change> {
    let config::Command {
        steps,
        dir,
        env,
        secrets,
        // Running out of time fails the check.
        timeout: _,
    } = b;
    let mut found = Vec::new();
    if h.steps != *steps {
        found.push("it runs another command".into());
    }
    if h.dir != *dir {
        let at = |dir: &Option<String>| dir.clone().unwrap_or_else(|| "the root".into());
        found.push(Change::replaced(
            "it runs in another folder",
            at(dir),
            at(&h.dir),
        ));
    }
    // What a check sees can change what it proves (a variable that skips the slow tests,
    // a key without which they skip themselves), so either list changing weakens it.
    for (how, was, now) in [
        ("it sees other environment variables", env, &h.env),
        ("it gets other secrets", secrets, &h.secrets),
    ] {
        found.extend(Change::names(how, names_diff(was, now)));
    }
    found
}

/// How the head's check reports findings less than the base's: not at all, read another way,
/// without a lints table's levels, only on changed lines, or at a lower level (or none) where
/// the check gives every finding one, as a secret scan's `level = "gate"` does. For the first
/// time counts too when a failing exit, which failed the check, may then pass.
fn findings(b: &config::Check, h: &config::Check) -> Vec<Change> {
    let mut found = Vec::new();
    match (&b.findings, &h.findings) {
        (Some(_), None) => found.push("it no longer reports findings".into()),
        (Some(bf), Some(hf)) => {
            let config::FindingsSpec {
                read,
                on,
                tools,
                level,
                exits,
                silent,
                // Compared per table, with the checks that share it.
                levels: _,
                // What a finding says.
                fix: _,
                // From the settings of clippy, compared as those.
                in_tests: _,
            } = bf;
            if *read != hf.read {
                found.push(Change::replaced(
                    "its findings are read another way",
                    read.name(),
                    hf.read.name(),
                ));
            }
            // Another reader brings its own of these, and is named already.
            if *read == hf.read {
                let more = hf.exits.difference(exits);
                found.extend(Change::names(
                    "its tool may end with more exit codes when it reports problems",
                    more.map(|code| Name::Added(code.to_string())).collect(),
                ));
                if !silent && hf.silent {
                    found.push("its tool may leave no findings report".into());
                }
            }
            for tool in tools.iter().filter(|t| !hf.tools.contains(t)) {
                found.push(
                    format!(
                        "its findings no longer get the levels of [lints.{}]",
                        tool.name()
                    )
                    .into(),
                );
            }
            if *on == Scope::Everywhere && hf.on == Scope::Changed {
                found.push("its findings count only on changed lines".into());
            }
            match (*level, hf.level) {
                (Some(was), Some(now)) if now < was => found.push(Change::Lowered {
                    how: "its findings level goes".into(),
                    from: was.name().into(),
                    to: now.name().into(),
                }),
                (Some(was), None) => found.push(
                    format!(
                        "its findings no longer all get one level (was {})",
                        was.name()
                    )
                    .into(),
                ),
                _ => {}
            }
        }
        (None, Some(hf)) if !hf.blocks() => {
            found.extend(Change::names(
                "its command may end with a failing exit when it reports problems",
                hf.exits
                    .iter()
                    .map(|code| Name::Added(code.to_string()))
                    .collect(),
            ));
        }
        (None, _) => {}
    }
    found
}

/// What the head's check measures of coverage less than the base's: none at all, another
/// report format, a lower target, or a lower level for `[lints.coverage]`.
fn coverage(b: &config::Check, h: &config::Check) -> Vec<(Part, Change)> {
    let part = || Part::Check(b.id.clone());
    let Some(Coverage {
        read,
        target,
        levels,
        // From every check's `generates`. Open (ROADMAP): naming more takes them out of here.
        generated: _,
    }) = &b.coverage
    else {
        return Vec::new();
    };
    let Some(now) = &h.coverage else {
        return vec![(part(), "it no longer measures coverage".into())];
    };
    if read.name() != now.read.name() {
        let (is, was) = (now.read.name(), read.name());
        let how = format!("it reads its coverage as {is} instead of {was}");
        return vec![(part(), how.into())];
    }
    let mut found = Vec::new();
    if now.target < *target {
        let (was, is) = (format!("{target}%"), format!("{}%", now.target));
        let how = Change::replaced("its coverage target is lower", was, is);
        found.push((part(), how));
    }
    found.extend(settings(levels.weakenings(&now.levels, Tool::Coverage)));
    found
}

/// Weakenings of parts of the config other than a check, each as its path and how.
fn settings(found: Vec<(String, Change)>) -> impl Iterator<Item = (Part, Change)> {
    found
        .into_iter()
        .map(|(path, how)| (Part::Setting(path), how))
}

/// How `head` makes checks run in another environment: any command, variable, cloned folder
/// or port source changed, since Fearlezz cannot tell which way that weakens them. Each as
/// `env.<field>` and how.
fn env_weakenings(base: &Env, head: &Env) -> Vec<(String, Change)> {
    let Env {
        prepare,
        shell,
        clone,
        clone_when,
        up,
        down,
        reset,
        ports: from,
        vars,
        preview,
        secrets,
        // What the checks read, a speed hint.
        inputs: _,
        // `ports` as written.
        written_ports: _,
    } = base;
    let ports = |p: &Option<Ports>| {
        p.as_ref().map(|p| match p {
            Ports::Command(cmd) => cmd.clone(),
            Ports::Devenv => "read devenv".to_string(),
        })
    };
    let commands = [
        ("prepare", prepare.clone(), head.prepare.clone()),
        ("shell", shell.clone(), head.shell.clone()),
        ("up", up.clone(), head.up.clone()),
        ("down", down.clone(), head.down.clone()),
        ("reset", reset.clone(), head.reset.clone()),
        ("ports", ports(from), ports(&head.ports)),
        ("preview", preview.clone(), head.preview.clone()),
    ];
    let mut found = Vec::new();
    for (field, was, now) in commands {
        if let Some(how) = Change::set(was, now) {
            found.push((format!("env.{field}"), how));
        }
    }
    let lists = [
        ("clone", clone, &head.clone),
        ("clone_when", clone_when, &head.clone_when),
        ("env", vars, &head.vars),
        ("secrets", secrets, &head.secrets),
    ];
    for (field, was, now) in lists {
        if let Some(how) = Change::names("it changes", names_diff(was, now)) {
            found.push((format!("env.{field}"), how));
        }
    }
    found
}
