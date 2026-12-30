//! A run's proof as it is built, the run on the proof host while it takes it, and what the
//! terminal says of each check. Every run builds the proof, local ones too; proving a commit
//! for CI shows more besides the usual lines, so a reader can tell the checks ran: the commit
//! and each check with its command and time, and on GitHub Actions the job summary. Only CI
//! writes these, so the agent whose work they judge cannot change them. A local run goes to
//! the host only while the developer is signed in to it: the host shows it unproven.

use std::path::{Path, PathBuf};

use anyhow::Result;
use fearlezz_proof::events::{Open, Source};
use fearlezz_proof::unshown::Unshown;
use fearlezz_proof::why::Why;

use crate::config::Check;
use crate::floor::{Floor, Gate};
use crate::look::Look;
use crate::proof::{self, Away, Proof};
use crate::state::Worktree;
use crate::store::{Outcome, RunResult};
use crate::{Ctx, action, counts, feedback, generated, host, legs, run, text};

/// What proving a commit for CI takes besides the checks.
pub(crate) struct CiOut {
    /// A folder for the proof bundle.
    pub proof: Option<PathBuf>,
    /// What GitHub Actions says of the run: the pull request and pages the proof names.
    pub workflow: action::Workflow,
    /// The leg of a plan it runs, for a commit proven in several jobs.
    pub leg: Option<legs::Asked>,
}

/// What one check of a run came to.
#[expect(clippy::large_enum_variant, reason = "one per check of a run")]
pub(crate) enum Came {
    /// It ran, or a result for its inputs answered (`reused`), with its look at the base when
    /// it passed and takes pictures.
    Ran {
        result: RunResult,
        reused: bool,
        look: Option<Look>,
    },
    /// It did not run here.
    Away(Away),
}

pub(crate) struct Report {
    pub proof: Proof,
    /// The run on the proof host, while it takes it.
    stream: Option<host::Stream>,
    /// Whether the host failed to take a check's step: it is sent no more steps, but the
    /// close still goes, since done carries the whole proof.
    behind: bool,
    /// The host's page of the work, once the host opened the run.
    page: Option<String>,
    /// Why a job that could have had the host's page sent nothing, for the job summary.
    unsent: Option<&'static str>,
    /// A folder for the proof bundle, when asked.
    bundle: Option<PathBuf>,
    /// Proving a commit for CI, not a local run.
    ci: bool,
    /// The platform of the leg it runs, which names each of its checks.
    platform: Option<String>,
    /// The machine of the leg it runs, when a push to the default branch started it: what
    /// passes there may stand in for a run of a later push.
    on_main: Option<String>,
    /// Whether its films get animated WebP copies: a CI run that a push to the default branch
    /// started, the only runs the host serves at a stable address, so a pull request pays
    /// nothing.
    pub webp_copies: bool,
}

/// The proof of the commit CI checked out, before any check: the pull request's head merged
/// into the base branch, or HEAD.
pub(crate) fn ci_proof(ctx: &Ctx, workflow: &action::Workflow) -> Result<Proof> {
    let merge = ctx.git.head_short()?;
    // A pull request's run proves the merge GitHub made of its head into the base branch;
    // the head is the commit people know.
    let full = workflow.head().map(str::to_string);
    let short = full.as_ref().map(|sha| {
        // A shallow checkout may lack the head itself.
        ctx.git
            .short(sha)
            .unwrap_or_else(|_| sha.chars().take(7).collect())
    });
    let head = match full {
        Some(sha) => sha,
        None => ctx.git.head()?,
    };
    let commit = match short {
        Some(head) if head != merge => {
            format!("{head} (merged with {} as {merge})", ctx.config.base)
        }
        _ => merge,
    };
    Ok(Proof {
        repository: workflow.repository.clone(),
        pull: workflow.pull(),
        run_url: workflow.run_url.clone(),
        ..Proof::new(commit, head, ctx.config.base.clone())
    })
}

impl Report {
    /// The proof of the commit CI checked out, opened on the proof host when the job may.
    pub(crate) fn ci(
        ctx: &Ctx,
        wt: &Worktree,
        targets: &[&Check],
        out: CiOut,
        leg: Option<&legs::Leg<'_>>,
    ) -> Result<Report> {
        let mut proof = ci_proof(ctx, &out.workflow)?;
        let of = match leg {
            Some(leg) => format!("leg {}: ", leg.id),
            None => String::new(),
        };
        println!(
            "commit {}: {} changed files, {of}{} of {} checks to run",
            proof.commit,
            wt.changed.len(),
            targets.len(),
            ctx.config.due().count()
        );
        proof.leg = leg.map(|l| l.id.clone());
        let checks = targets.iter().map(|c| c.id.clone()).collect();
        let planned = Planned {
            legs: out.leg.map(|a| a.planned).unwrap_or_default(),
            gate: false,
        };
        let (stream, unsent) = ci_stream(ctx, wt, &out.workflow, &proof, checks, planned);
        Ok(Report {
            page: stream.as_ref().map(|s| s.url.clone()),
            unsent,
            stream,
            behind: false,
            proof,
            bundle: out.proof,
            ci: true,
            platform: leg.and_then(legs::Leg::platform_name),
            on_main: leg
                .and_then(|l| l.platform)
                .filter(|_| out.workflow.pushed_default().is_some())
                .map(legs::Platform::machine),
            webp_copies: out.workflow.pushed_default().is_some(),
        })
    }

    /// The proof of a local run. It goes to the proof host when the developer signed in to
    /// it, the branch is on GitHub and there are checks to run: opened before they run, so a
    /// person can leave notes on its pictures before there is a pull request. Otherwise
    /// nothing leaves the machine.
    pub(crate) fn local(ctx: &Ctx, targets: &[&Check]) -> Result<Report> {
        let head = ctx.git.head()?;
        let mut proof = Proof::new(ctx.git.head_short()?, head.clone(), ctx.config.base.clone());
        // One the change turns on gets nothing before it is merged, and one it turns off nothing
        // more from here.
        let sends = feedback::signed_in() && !targets.is_empty() && !ctx.config.host_off;
        let url = sends.then(|| ctx.proof_host()).flatten();
        let login = url.and_then(|url| Some((feedback::login_of(&url)?, url)));
        let stream = login.and_then(|(login, url)| {
            let (Some(repository), Ok(branch)) = (ctx.git.github_repository(), ctx.git.branch())
            else {
                return None;
            };
            proof.repository = Some(repository.clone());
            let open = Open {
                repository,
                branch,
                pull: None,
                head,
                base: ctx.config.base.clone(),
                source: Source::Local { login: login.login },
                checks: targets.iter().map(|c| c.id.clone()).collect(),
            };
            open_on(host::Host::from_login(&url, &login.token), &open)
        });
        Ok(Report {
            page: stream.as_ref().map(|s| s.url.clone()),
            unsent: None,
            stream,
            behind: false,
            proof,
            bundle: None,
            ci: false,
            platform: None,
            on_main: None,
            webp_copies: false,
        })
    }

    /// A check starts.
    pub(crate) fn starts(&mut self, check: &Check) {
        self.step(|s| s.started(&check.id));
    }

    /// What `check` came to, as the terminal says it at once and the proof holds it.
    pub(crate) fn add(&mut self, check: &Check, stage: &str, came: &Came) {
        let (mut entry, look) = match came {
            Came::Away(away) => {
                for line in away.lines(&check.id) {
                    println!("{line}");
                }
                (proof::not_run(check, stage, away), None)
            }
            Came::Ran { result, look, .. } => {
                if self.ci {
                    println!("{}", ci_line(check, result));
                }
                let failure = (result.outcome == Outcome::Failed)
                    .then(|| result.failure().item(&result.check, run::install));
                (proof::ran(check, stage, result, failure), look.as_ref())
            }
        };
        entry.platform.clone_from(&self.platform);
        if let Came::Ran {
            result,
            reused: false,
            ..
        } = came
            && result.outcome == Outcome::Passed
        {
            entry.on_main = self.on_main.clone().map(|machine| fearlezz_proof::OnMain {
                at: result.started_at.to_string(),
                machine,
            });
        }
        self.step(|s| s.finished(&entry, look));
        self.proof.checks.push(entry);
    }

    /// Sends one check's step to the host, unless an earlier one failed: a host that fails a
    /// step is said once and sent no more steps, so it never holds the checks up.
    fn step(&mut self, step: impl FnOnce(&host::Stream) -> Result<()>) {
        if let (Some(s), false) = (self.stream.as_ref(), self.behind)
            && let Err(e) = step(s)
        {
            println!("proof page not sent: {e:#}");
            self.behind = true;
        }
    }

    /// Judges what the change weakens, writes the bundle when asked, closes the run on the
    /// proof host with it, writes the job summary GitHub Actions names, when it names one, and
    /// says how the floor stands. Before it judges, a CI run the host took asks it whether an
    /// admin accepted exactly what the change weakens at this head; a host that does not
    /// answer means not accepted. A local run never asks. True when the floor holds; a leg's
    /// proof names what the change weakens, so the host shows it, and the gate judges.
    pub(crate) fn close(mut self, floor: &Floor) -> Result<bool> {
        self.proof.weakened.clone_from(&floor.weakened);
        let hosted = self.ci && self.stream.is_some();
        if hosted && !floor.holds() {
            sent(&mut self.stream, |s| ask_accept(s, &mut self.proof, floor));
        }
        let temp = match (&self.bundle, &self.stream) {
            (None, Some(_)) => Some(tempfile::tempdir()?),
            _ => None,
        };
        let bundle = self
            .bundle
            .clone()
            .or_else(|| temp.as_ref().map(|t| t.path().to_path_buf()));
        if let Some(dir) = &bundle {
            proof::write(&self.proof, dir)?;
            sent(&mut self.stream, |s| s.done(dir));
        }
        let gate = match self.proof.accepted.clone() {
            Some(accept) => Gate::Accepted(accept),
            None if hosted && self.stream.is_some() => Gate::Host,
            None if hosted => Gate::Unasked,
            None => Gate::Job,
        };
        if self.ci {
            summary(&self.proof, self.page.as_deref(), self.unsent, &gate, None)?;
        }
        if self.proof.leg.is_some() {
            if !floor.holds() {
                println!("the gate judges what the change weakens");
            }
            return Ok(true);
        }
        for line in floor.lines(&gate) {
            println!("{line}");
        }
        Ok(floor.holds_at(&gate))
    }
}

/// The line CI prints for a check that ran, so a reader can tell it did.
fn ci_line(check: &Check, result: &RunResult) -> String {
    let word = match result.outcome {
        Outcome::Passed => "passed",
        Outcome::Failed => "failed",
    };
    #[expect(clippy::cast_precision_loss, reason = "a duration shown in seconds")]
    let secs = result.duration_ms as f64 / 1000.0;
    let run = match check.run().trim().split_once('\n') {
        Some((first, _)) => format!("{first} ..."),
        None => check.run().trim().to_string(),
    };
    let tests = match result.tests {
        Some(1) => "  1 test".to_string(),
        Some(n) => format!("  {n} tests"),
        None => String::new(),
    };
    let coverage = result
        .coverage
        .filter(|m| !m.partial)
        .map(|m| format!("  {}", m.summary()))
        .unwrap_or_default();
    format!("{word} {}  {secs:.1} s{tests}{coverage}  {run}", check.id)
}

/// What a CI job's run says of the plan of its attempt.
pub(crate) struct Planned {
    /// Every leg of the plan.
    pub legs: Vec<String>,
    /// Whether the job is the plan's gate.
    pub gate: bool,
}

/// Opens the run of a CI job on the proof host, when the job may: its `checks`, and the plan
/// of its attempt (`planned`). With the run, or why a job that could have had the host's page
/// sent nothing, for the job summary. A host that fails never fails the proof: CI proves the
/// commit anyway.
pub(crate) fn ci_stream(
    ctx: &Ctx,
    wt: &Worktree,
    workflow: &action::Workflow,
    proof: &Proof,
    checks: Vec<String>,
    planned: Planned,
) -> (Option<host::Stream>, Option<&'static str>) {
    let open = match (&workflow.repository, workflow.branch(), &workflow.ci_job) {
        (None, ..) | (_, None, _) => Err("the run names no repository and branch \
                                          (GITHUB_REPOSITORY, GITHUB_REF)"),
        (.., None) => Err("the run names no job of a workflow run (GITHUB_RUN_ID, \
                           GITHUB_RUN_ATTEMPT, RUNNER_NAME)"),
        (Some(repository), Some(branch), Some(ci_job)) => Ok(Open {
            repository: repository.clone(),
            branch: branch.to_string(),
            pull: proof.pull.clone(),
            head: proof.head.clone(),
            base: proof.base.clone(),
            source: Source::Ci {
                job: workflow.job.clone().unwrap_or_default(),
                run_url: workflow.run_url.clone(),
                run_id: ci_job.run_id,
                run_attempt: ci_job.run_attempt,
                runner_name: ci_job.runner_name.clone(),
                leg: proof.leg.clone(),
                planned: planned.legs,
                workflow: workflow.file.clone(),
                gate: planned.gate,
                turn: None,
            },
            checks,
        }),
    };
    let url = match ctx.bases.proof_host(&wt.git, &wt.base, &ctx.config) {
        Ok(url) => url,
        Err(e) => {
            println!("proof page not sent: the base branch does not say its proof host: {e:#}");
            return (None, None);
        }
    };
    let host = url.as_deref().and_then(host::Host::from_actions);
    // A job on GitHub Actions that may not request an OIDC token could have had the page,
    // unless the repository sends nothing to the host, or will not once this change is merged,
    // or the job is a fork's, which never gets a token.
    let wanted = url.is_some() && !ctx.config.host_off;
    let unsent = (host.is_none() && workflow.actions && wanted && !workflow.fork())
        .then_some(host::NO_ID_TOKEN);
    if let Some(why) = unsent {
        println!("proof page not sent: {why}");
    }
    let stream = host.and_then(|host| match open {
        Ok(open) => open_on(host, &open),
        Err(why) => {
            println!("proof page not sent: {why}");
            None
        }
    });
    (stream, unsent)
}

/// Closes the gate's run on the proof host with its proof. The pictures stay on the legs'
/// runs, which took them.
pub(crate) fn gate_done(stream: &mut Option<host::Stream>, proof: &Proof) -> Result<()> {
    if stream.is_none() {
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let mut hosted = proof.clone();
    hosted.leave_looks();
    proof::write(&hosted, dir.path())?;
    sent(stream, |s| s.done(dir.path()));
    Ok(())
}

/// Opens the run on the proof host, printing its page or why there is none.
fn open_on(host: host::Host, open: &Open) -> Option<host::Stream> {
    let local = matches!(open.source, Source::Local { .. });
    match host.open(open) {
        Ok(host::Opening::Opened(stream)) if local => {
            println!(
                "proof page: {} shows this run, unproven; fearlezz setup logout stops sending \
                 local runs",
                stream.url
            );
            Some(stream)
        }
        Ok(host::Opening::Opened(stream)) => {
            println!("proof page: {}", stream.url);
            Some(stream)
        }
        Ok(host::Opening::NotInstalled(install)) if local => {
            println!(
                "proof page: the Fearlezz app is not installed on this repository, so this run \
                 was not sent; install it to see local runs on the host: {install}"
            );
            None
        }
        Ok(host::Opening::NotInstalled(install)) => {
            println!(
                "proof page: the Fearlezz app is not installed on this repository, so nothing \
                 was sent; install it to get the page: {install}"
            );
            None
        }
        Ok(host::Opening::TooOld) if local => {
            println!("proof page not sent: {}", too_old());
            println!("fix: update Fearlezz {}", crate::version::UPDATE);
            None
        }
        Ok(host::Opening::TooOld) => {
            println!("proof page not sent: {}", too_old());
            println!(
                "fix: raise the Fearlezz the workflow installs: the fearlezz action's tag or its \
                 version input, or the pin fearlezz = \"<version>\" in fearlezz.toml, which it \
                 installs when newer"
            );
            None
        }
        Err(e) => {
            println!("proof page not sent: {e:#}");
            None
        }
    }
}

/// Why a host that answered `426` got no run.
fn too_old() -> String {
    format!(
        "the proof host takes no runs from Fearlezz {}",
        crate::version::OURS
    )
}

/// Sends one call that closes the run to the host, also after a check's step failed: done
/// carries the whole proof, and a run whose job ends without it is closed as cancelled. A
/// host that fails is said once and sent nothing more, and never fails the proof.
pub(crate) fn sent(
    stream: &mut Option<host::Stream>,
    step: impl FnOnce(&host::Stream) -> Result<()>,
) {
    if let Some(s) = stream.as_ref()
        && let Err(e) = step(s)
    {
        println!("proof page not sent: {e:#}");
        *stream = None;
    }
}

/// Asks the proof host, through `stream`, whether an admin accepted exactly what the change
/// weakens at the proof's head, and keeps the accept in the proof when one did.
pub(crate) fn ask_accept(stream: &host::Stream, proof: &mut Proof, floor: &Floor) -> Result<()> {
    proof.accepted = stream
        .accepted(&floor.weakened)?
        .filter(|a| a.covers(&proof.head, &floor.weakened));
    Ok(())
}

/// What the proof does not show though it can still pass, each with what would show it.
pub(crate) fn print_unshown(proof: &Proof) {
    let unshown = proof.unshown();
    if unshown.is_empty() {
        return;
    }
    println!("{}:", Unshown::HEAD);
    for item in unshown.iter().map(Unshown::item) {
        println!("  {}: {}", item.what, item.why);
        println!("    to show it: {}", item.fix);
    }
}

/// Appends the job summary to the file GitHub Actions names, when it names one. `kept` is the
/// line that says which checks an earlier run of the same commit proved.
pub(crate) fn summary(
    proof: &Proof,
    page: Option<&str>,
    unsent: Option<&str>,
    gate: &Gate,
    kept: Option<&str>,
) -> Result<()> {
    use std::io::Write as _;
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let mut summary = action::summary(proof, page, unsent, gate)?;
        if let Some(kept) = kept {
            for part in ["\n", kept, "\n"] {
                summary.push_str(part);
            }
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(Path::new(&path))?
            .write_all(summary.as_bytes())?;
    }
    Ok(())
}

/// Why a failed run failed, with the end of its log, its failed tests and its findings.
/// `steps` are its check's commands, for the hint to split a step that joins several.
pub(crate) fn print_failure(f: &RunResult, steps: &[String]) {
    let why = f.failure();
    println!("fail {}{}", f.check, why.line());
    if let Why::NoTests(said) = &why {
        for line in said {
            println!("  {line}");
        }
    } else if let Why::Generated(_) = &why {
        let path = f.dir.join(generated::DIFF);
        if let Ok(diff) = std::fs::read_to_string(&path) {
            let (shown, left) = text::head(&diff, 40);
            for line in shown {
                println!("  {line}");
            }
            if left > 0 {
                println!("  ({left} more lines)");
            }
            println!("  diff: {}", path.display());
        }
    }
    if let Some(fix) = why.fix_here(&f.check, run::install) {
        println!("  fix: {fix}");
    }
    if let Some(split) = split_steps(steps) {
        println!(
            "  fix: list the commands of check {} as steps, run = {split}: each step is its own \
             command, the first that fails ends the check, and a reader of stdout reads only the \
             last one's",
            f.check
        );
    }
    // The diff and the findings say what blocks; otherwise the end of the log does.
    if !matches!(why, Why::Gate(_) | Why::Generated(_)) {
        // A failed test's own output says more than the runner's last lines.
        if !f.cases.iter().any(|c| c.failed && c.output.is_some()) {
            for line in run::tail(&f.log, 12) {
                println!("  {line}");
            }
        }
        println!("  log: {}", f.log.display());
    }
    if !matches!(why, Why::Generated(_)) {
        print_cases(f);
    }
    print_findings(f);
}

/// The steps of a check whose steps join commands with `&&`, as a TOML list with each
/// command a step of its own; None when no step does, or when splitting would change what
/// runs: a step with quotes or `||`, or a command that changes the shell for the next one
/// (`cd`, `export`, `source`, `.`, `pushd` or a variable set on its own), since each step is
/// a shell of its own.
fn split_steps(steps: &[String]) -> Option<String> {
    if !steps.iter().any(|step| step.contains("&&")) {
        return None;
    }
    if steps
        .iter()
        .any(|step| step.contains(['"', '\'']) || step.contains("||"))
    {
        return None;
    }
    let commands: Vec<&str> = steps
        .iter()
        .flat_map(|step| step.split("&&"))
        .map(str::trim)
        .collect();
    if commands.iter().any(|command| changes_shell(command)) {
        return None;
    }
    let split: Vec<String> = commands
        .iter()
        .map(|command| toml::Value::String((*command).to_owned()).to_string())
        .collect();
    Some(format!("[{}]", split.join(", ")))
}

/// Whether a command changes the shell it runs in for the commands after it.
fn changes_shell(command: &str) -> bool {
    let first = command.split_whitespace().next().unwrap_or_default();
    let assigns = first.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    });
    matches!(
        first,
        "cd" | "export" | "source" | "." | "pushd" | "popd" | "set" | "unset"
    ) || (assigns && command.split_whitespace().count() == 1)
}

/// The items of one list the terminal shows at most: failed tests, findings.
pub(crate) const SHOWN: usize = 10;

/// Each test a run names as failed or flaky, the failed ones first and cut short, and what to
/// do about a flaky one its check does not list.
pub(crate) fn print_cases(r: &RunResult) {
    // What a failed test printed, for the first few: enough to see why on CI.
    const SAID: usize = 3;
    let failed: Vec<&counts::Case> = r.cases.iter().filter(|c| c.failed).collect();
    for (i, case) in failed.iter().take(SHOWN).enumerate() {
        println!("  {}", case.line().unwrap_or_default());
        for line in case
            .output
            .iter()
            .filter(|_| i < SAID)
            .flat_map(|o| o.lines())
        {
            println!("    {line}");
        }
    }
    if failed.len() > SHOWN {
        println!("  and {} more failed", failed.len() - SHOWN);
    }
    for case in r.cases.iter().filter(|c| c.flaky && !c.failed) {
        println!("  {}", case.line().unwrap_or_default());
    }
    if let Some(case) = failed.iter().find(|c| c.flaky) {
        println!(
            "  fix: make it pass every time; only with the developer's OK, flaky_tests = [\"{}\"] on \
             check {} lets it pass on a rerun, which weakens the proof",
            case.name, r.check
        );
    }
}

/// The findings a run counted, worst first, with how many were left out.
pub(crate) fn print_findings(r: &RunResult) {
    for f in r.findings.iter().take(SHOWN) {
        println!("  {f}");
    }
    if r.findings.len() > SHOWN {
        println!(
            "  and {} more: fearlezz --check {}",
            r.findings.len() - SHOWN,
            r.check
        );
    }
    if r.findings_elsewhere > 0 {
        println!(
            "  ({} more on lines this change did not touch)",
            r.findings_elsewhere
        );
    }
}
