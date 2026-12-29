//! `fearlezz`: helps coding agents prove their work. See the README for the model.

mod action;
mod asked;
mod base;
mod cannot_start;
mod commits;
mod config;
mod counts;
mod coverage;
mod env;
mod feedback;
mod ffmpeg;
mod files;
mod findings;
mod floor;
mod gate;
mod generated;
mod git;
mod gone;
mod grow;
mod guide;
mod hooks;
mod host;
mod init;
mod joined;
mod journal;
mod lease;
mod legs;
mod lints;
mod look;
mod media;
mod names;
mod presets;
mod process;
mod proof;
mod prove;
mod question;
mod queue;
mod read;
mod record;
mod red;
mod release;
mod report;
mod rules;
mod run;
mod settings;
mod show;
mod showcase;
mod sops;
mod state;
mod store;
mod suppressions;
mod tap;
mod text;
mod title;
mod untested;
mod varies;
mod version;
mod wait;
mod workarounds;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use clap::{Args, Parser, Subcommand};
use jiff::Timestamp;

use config::Config;
use git::Git;
use journal::{Event, Journal};
use state::{CheckState, Next, View, Worktree};
use store::{Outcome, Store};

#[derive(Parser)]
#[command(
    version,
    about = "Prove that a change is right, locally first",
    args_conflicts_with_subcommands = true,
    after_help = "Start with `fearlezz`: it says where the work stands and ends with the exact \
                  next command. Every command does."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,
    #[command(flatten)]
    see: See,
    /// What was asked, where each part stands, and the block for the pull request.
    #[arg(long, conflicts_with = "See")]
    asked: bool,
    /// What the wait before already said, as its `next:` line gives it; only something else
    /// ends this one.
    #[arg(long, value_name = "MARKS", requires = "wait", value_delimiter = ',')]
    told: Vec<wait::Told>,
}

/// What `fearlezz` on its own shows: by default this journal and what to do next.
#[derive(Args)]
#[group(multiple = false)]
struct See {
    /// Every journal in this repository, most urgent first.
    #[arg(long)]
    all: bool,
    /// Another journal, in detail.
    #[arg(long, value_name = "NAME")]
    journal: Option<String>,
    /// The checks per stage and where each stands.
    #[arg(long)]
    plan: bool,
    /// What happened since a moment: `2h`, `30m`, `1d`, or a timestamp.
    #[arg(long, value_name = "WHEN")]
    since: Option<String>,
    /// The latest result of a check in this journal, as JSON.
    #[arg(long, value_name = "CHECK")]
    check: Option<String>,
    /// A still of a running app's window, to look at while working (macOS): a pid, bundle
    /// id, app name or part of the window title. Prints the PNG's path.
    #[arg(long, value_name = "WINDOW")]
    still: Option<String>,
    /// The open notes people left on the proof host for this branch, each with its pictures
    /// saved and its region drawn. Needs `fearlezz setup login`.
    #[arg(long)]
    notes: bool,
    /// Wait quietly until one of these pull requests (by default this branch's) needs the
    /// person or you, then say which and what for. Run it in the background.
    #[arg(long, value_name = "PULL", num_args = 0..)]
    wait: Option<Vec<u64>>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Prove: run the checks the current stage and change need, or the named ones.
    #[command(group = clap::ArgGroup::new("planned").args(["ci", "release"]))]
    Run {
        checks: Vec<String>,
        /// Run even when an earlier result for the same inputs exists.
        #[arg(long)]
        fresh: bool,
        /// Move the work to this stage first, forward or back.
        #[arg(long, value_name = "NAME")]
        stage: Option<String>,
        /// Why the work moves, mostly when it goes back.
        #[arg(long, requires = "stage")]
        reason: Option<String>,
        /// Only move the stage, such as going back to fix something first.
        #[arg(long, requires = "stage")]
        no_run: bool,
        /// Prove this commit, for CI: every check not on a schedule, fresh, with no journal. It writes nothing
        /// to GitHub; on GitHub Actions it writes the job summary, and sends the proof to the
        /// proof host when the job may ask for an OIDC token.
        #[arg(long, conflicts_with = "stage")]
        ci: bool,
        /// With --ci: also write everything the run showed into this folder: `proof.json`
        /// with each check's output and every picture beside it, before and after.
        #[arg(long, value_name = "DIR", requires = "ci")]
        proof: Option<PathBuf>,
        /// Publish to every place in `[release]` that does not have its version yet, and wait
        /// until each shows it. Places that have it are skipped, so running it again finishes
        /// a half done release.
        #[arg(long, conflicts_with_all = [
            "checks", "stage", "reason", "no_run", "ci", "fresh", "proof", "leg", "gate", "reuse",
            "scheduled",
        ])]
        release: bool,
        /// With --ci: print the legs a matrix runs, one per platform and job, as JSON for
        /// GitHub's `matrix.include`; a pull request leaves out what --reuse shows still holds.
        /// With --release: only ask each place whether it has the version; nothing is published.
        #[arg(long, requires = "planned", conflicts_with_all = ["leg", "gate", "proof", "checks"])]
        plan: bool,
        /// With --ci: run one leg of the plan, by id or by its plan entry (`toJSON(matrix)`),
        /// only the named checks of it when checks are named. The gate judges what the change
        /// weakens.
        #[arg(long, value_name = "LEG", requires = "ci", conflicts_with = "gate")]
        leg: Option<String>,
        /// With --ci: combine the bundles of every leg (each a folder in DIR) into one proof,
        /// the required check: a leg that did not finish is not proven.
        #[arg(long, value_name = "DIR", requires = "ci", conflicts_with = "checks")]
        gate: Option<PathBuf>,
        /// With --plan or --gate: the bundle of the base branch's CI proof, whose passes a pull
        /// request reuses for checks that read the same inputs on the same platform. Its folder
        /// `same` may hold the proof an earlier run of the pull request made of this same commit.
        #[arg(long, value_name = "DIR", requires = "ci", conflicts_with = "leg")]
        reuse: Option<PathBuf>,
        /// With --ci: prove the checks with `schedule = true` instead, the ones too slow,
        /// costly or reliant on real infrastructure to run for each change, from a scheduled
        /// workflow, in one job.
        #[arg(long, requires = "ci", conflicts_with_all = ["plan", "leg", "gate"])]
        scheduled: bool,
        /// After --: run this tool by hand, waiting its turn in the machine's heavy queue
        /// when `FEARLEZZ_QUEUE` is set, and exit with its code. It proves nothing.
        #[arg(last = true, value_name = "COMMAND", conflicts_with_all = ["checks", "fresh", "stage", "ci", "release"])]
        command: Vec<String>,
    },
    /// Tell: record what only you know, such as a note or a question.
    Say {
        #[command(subcommand)]
        what: Say,
    },
    /// Keep the project's tools and services in order. The output of other commands says when.
    Setup {
        #[command(subcommand)]
        what: Setup,
    },
}

#[derive(Subcommand)]
enum Say {
    /// Leave a one line note for whoever catches up later.
    Note { text: String },
    /// Ask the developer something and wait for them.
    Ask {
        question: String,
        /// Show this picture (PNG, JPEG or WebP) with it, or the app that runs at this address
        /// (http://localhost:<port>/<page>) to try. Prints a link that opens it in one browser,
        /// where the developer points at what is wrong or says yes; fearlezz --notes shows what
        /// they pointed at.
        #[arg(long, value_name = "PICTURE|ADDRESS")]
        show: Option<String>,
    },
    /// Say what was asked, before you build: what the work is for, then what should change, at
    /// most five parts. Your words, which prove nothing.
    Asked {
        purpose: String,
        #[arg(value_name = "PART")]
        parts: Vec<String>,
    },
    /// Link, change or drop a part of what was asked by its number, or add one by its words.
    Part {
        #[arg(value_name = "NUMBER|WORDS")]
        part: String,
        /// What shows it: `<check>: <test or picture>`, where `*` in a picture's name stands
        /// for any text. Replaces the links it had; give it once for each.
        #[arg(long, value_name = "LINK")]
        by: Vec<String>,
        /// Its new words; the old ones stay visible.
        #[arg(long, value_name = "WORDS", conflicts_with = "drop")]
        text: Option<String>,
        /// Why it is no longer part of this work; it stays visible.
        #[arg(long, value_name = "WHY")]
        drop: Option<String>,
    },
}

#[derive(Subcommand)]
enum Setup {
    /// Write a starter fearlezz.toml from the languages this repository shows.
    Init {
        /// Also write .github/workflows/proof.yml, which proves each pull request and push:
        /// `host` sends the proof to the proof host for its page and review, `plain` only
        /// proves. A fearlezz.toml that is there is kept.
        #[arg(long, value_enum)]
        ci: Option<init::Ci>,
    },
    /// Print the guide an agent follows to set Fearlezz up in a repository: learn it, ask the
    /// developer what it cannot answer, take over what proves work today. With a topic, print
    /// what the agent skill leaves out about that one part.
    Guide {
        #[arg(value_enum)]
        topic: Option<guide::Topic>,
    },
    /// Write the shared settings into each tool's own file (lint levels and more).
    Sync,
    /// Print what a built in piece sets as shipped, what a check is once resolved, or with no
    /// names the whole merged config, each value followed by the piece or file it came from.
    Show {
        /// Built in pieces (such as rust) or check ids.
        names: Vec<String>,
        /// Print every lint level instead of a count per level.
        #[arg(long)]
        lints: bool,
    },
    /// Move pieces from a repository to their newest tag of the same major version (or only
    /// those whose spec contains PIECE), accept tags that moved, and list every setting that
    /// changes.
    Update { piece: Option<String> },
    /// Answer an agent's hook, reading its JSON on stdin. Written into each agent's settings
    /// by `fearlezz setup sync`.
    #[command(hide = true)]
    Hook {
        #[arg(value_enum)]
        agent: hooks::Agent,
        #[arg(value_enum)]
        event: hooks::Event,
    },
    /// Serve the newest question of a journal that shows something, to a browser on this machine
    /// that has its link, until it is answered. `say ask --show` starts it.
    #[command(hide = true)]
    Gate { journal: String },
    /// Take one still or film of a window through ScreenCaptureKit (macOS) for the `fearlezz`
    /// that runs this, from a copy of itself, and end. A film ends when stdin closes.
    #[command(hide = true)]
    Capture {
        #[arg(value_enum)]
        kind: CaptureKind,
        window: u32,
        path: PathBuf,
        #[arg(long, default_value_t = 0.0)]
        crop_top: f64,
    },
    /// Sign in to the proof host through GitHub, to read the notes people leave there. The
    /// token stays in your config folder and can only read.
    Login,
    /// Sign out of the proof host and forget its token.
    Logout,
    /// Stop the services this checkout runs, or with --all every checkout's.
    Down {
        #[arg(long)]
        all: bool,
    },
    /// Print the markup that embeds each still and film of the work's last run from the proof
    /// host, for a README, a docs site or a website: a light and a dark one as one <picture>.
    Showcase,
    /// Compare two stills or films: same, only timing, or changed (where and when).
    Compare {
        before: PathBuf,
        after: PathBuf,
        /// Print the full comparison as JSON.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum CaptureKind {
    Still,
    Film,
}

struct Ctx {
    git: Git,
    config: Config,
    store: Store,
    /// The base commits this command compares with, each opened once on first use.
    bases: base::Bases,
    now: Timestamp,
}

fn main() -> ExitCode {
    // Like other command line tools, stop quietly when the reader of our output goes away
    // (`fearlezz | head`) instead of panicking on the broken pipe.
    #[cfg(unix)]
    // SAFETY: called first thing in main, before any other thread exists, with a valid
    // signal number and the default disposition.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => return parse_failed(&e),
    };
    if let Some(Cmd::Run { command, .. }) = &cli.command
        && !command.is_empty()
    {
        return match queue::by_hand(command) {
            Ok(code) => ExitCode::from(code),
            Err(e) => {
                eprintln!("error: {e:#}");
                ExitCode::from(2)
            }
        };
    }
    let done = match cli.command {
        Some(cmd) => dispatch(cmd),
        None => match &cli.see.still {
            Some(window) => still(window),
            None if cli.see.notes => notes(),
            None if cli.asked => prepared().and_then(|ctx| asked::see(&ctx)).map(|()| true),
            None if cli.see.wait.is_some() => {
                wait(cli.see.wait.as_deref().unwrap_or_default(), &cli.told)
            }
            None => see(&cli.see),
        },
    };
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

/// Prints what clap made of arguments it could not parse, as clap would, with its exit code.
/// A word this binary does not know is often one a newer Fearlezz knows, while an older one
/// comes first on PATH, so a usage error names this binary's version and path.
fn parse_failed(e: &clap::Error) -> ExitCode {
    use clap::error::ErrorKind;
    drop(e.print());
    let shown = matches!(
        e.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
    if !shown {
        eprintln!(
            "\nnote: this is {}; an older Fearlezz may be first on PATH, compare with which -a \
             fearlezz",
            version::this()
        );
    }
    ExitCode::from(u8::try_from(e.exit_code()).unwrap_or(2))
}

fn ctx() -> Result<Ctx> {
    let git = Git::discover(&std::env::current_dir()?)?;
    let mut config = Config::load(&git.root, &git.common)?;
    let bases = base::Bases::default();
    let base = bases.branch(&git, &config.base_written, &action::Workflow::read());
    config.compare_with(base);
    ffmpeg::within(&git.root, config.env.shell.as_deref());
    let store = Store::open(&git.common);
    let now = match std::env::var("FEARLEZZ_NOW") {
        Ok(s) => s.parse().context("FEARLEZZ_NOW is not a timestamp")?,
        Err(_) => Timestamp::now(),
    };
    Ok(Ctx {
        git,
        config,
        store,
        bases,
        now,
    })
}

impl Ctx {
    fn env(&self) -> env::EnvCtx<'_> {
        env::EnvCtx {
            cfg: &self.config.env,
            state: env::EnvState::open(&self.git.common),
            main: env::EnvCtx::main_checkout(&self.git.common, &self.git.root),
            now: self.now,
        }
    }

    /// The journal of the work in this worktree: named by `FEARLEZZ_JOURNAL` when set (CI, or
    /// a thread that spans branches), otherwise by the branch.
    fn journal(&self) -> Result<Journal> {
        let name = match std::env::var("FEARLEZZ_JOURNAL") {
            Ok(name) if !name.is_empty() => name,
            _ => self.git.branch()?,
        };
        Journal::open(&self.git.common, &name)
    }

    /// What a developer should know of the commit this work is compared with.
    pub(crate) fn base_notes(&self) -> Vec<String> {
        self.git.base_notes(&self.config.base, self.now)
    }

    fn worktree(&self) -> Result<Worktree> {
        Worktree::read(self.git.clone(), &self.config)
    }

    /// The proof host that reviews the work here, None when it is off: the one CI sends it to
    /// ([`base::Bases::proof_host`]), so what a person says there is read there. Where the
    /// base commit does not say, the change's own; a sign in only goes to the host it was
    /// made for. CI compares with the newest base branch, so once another host is merged there,
    /// a branch from before it reads the old one here until it is updated.
    fn proof_host(&self) -> Option<String> {
        self.git
            .base_commit(&self.config.base)
            .and_then(|base| self.bases.proof_host(&self.git, &base, &self.config))
            .unwrap_or_else(|_| self.config.proof_host())
    }

    /// [`Ctx::proof_host`], or the one the config names while it is off.
    fn host_url(&self) -> String {
        self.proof_host()
            .unwrap_or_else(|| host_url(Some(&self.config)))
    }

    fn view(&self, journal: &Journal) -> Result<View> {
        self.view_in(journal, Some(&mut self.worktree()?))
    }

    /// The view of `journal` with `wt`, the worktree its branch is checked out in, if any.
    fn view_in(&self, journal: &Journal, wt: Option<&mut Worktree>) -> Result<View> {
        state::view(
            &self.config,
            &self.store,
            journal,
            wt,
            &self.bases,
            self.now,
        )
    }

    /// Views of every journal; live where its branch is checked out somewhere.
    fn all_views(&self) -> Result<Vec<(View, Journal)>> {
        let mut worktrees: HashMap<String, Git> = self.git.worktrees()?.into_iter().collect();
        let mut views = Vec::new();
        for journal in Journal::all(&self.git.common)? {
            let mut wt = match worktrees.remove(&journal.name) {
                Some(git) => Some(Worktree::read(git, &self.config)?),
                None => None,
            };
            let view = self.view_in(&journal, wt.as_mut())?;
            views.push((view, journal));
        }
        views.sort_by_key(|(v, _)| (v.group, std::cmp::Reverse(v.last_at)));
        Ok(views)
    }

    fn stage_name(&self, view: &View) -> &str {
        self.config.stages.name(view.stage)
    }
}

/// The repository read, after tidying up what other commands left.
fn prepared() -> Result<Ctx> {
    let ctx = ctx()?;
    stop_idle(&ctx);
    Ok(ctx)
}

/// Stops the services other checkouts left idle, with this checkout's `down`.
fn stop_idle(ctx: &Ctx) {
    if ctx.config.env.up.is_some() {
        // No background process keeps watch, so each command tidies up after others.
        let env = ctx.env();
        for (s, outcome) in env.state.stop_idle(env.cfg, &ctx.git.root, ctx.now) {
            let journal = &s.journal;
            match outcome {
                Ok(env::Idle::Stopped) => eprintln!("stopped the idle services of {journal}"),
                Ok(env::Idle::Forgotten) => eprintln!(
                    "the checkout of {journal}'s services is gone ({}); if they still run, stop \
                     them by hand",
                    s.root.display()
                ),
                Err(e) => eprintln!("could not stop the idle services of {journal}: {e:#}"),
            }
        }
    }
}

/// Proves this commit for CI. On GitHub Actions it names the pull request the event is for; it
/// writes nothing to GitHub. The base commit is held before anything of the change runs, and
/// what the change's own commands get ready waits for [`ready_job`].
fn ci_run(proof: Option<PathBuf>, leg: Option<legs::Asked>, scheduled: bool) -> Result<bool> {
    let workflow = action::Workflow::read();
    let mut ctx = ctx()?;
    let base = ctx.git.base_commit(&ctx.config.base)?;
    ctx.config.hold_base(base);
    if scheduled {
        ctx.config.scheduled = true;
        // A scheduled workflow that proves nothing must not stay green.
        if ctx.config.due().next().is_none() {
            bail!(
                "no check has schedule = true, so a scheduled run proves nothing; give the slow \
                 checks schedule = true, or remove the scheduled workflow"
            );
        }
    }
    let mut journal = Journal::in_memory("ci");
    let to = ctx.config.stages.name(ctx.config.stages.last()).to_string();
    journal.append(ctx.now, Event::Stage { to, reason: None })?;
    prove::run(
        &ctx,
        journal,
        &[],
        true,
        Some(report::CiOut {
            proof,
            workflow,
            leg,
        }),
    )
}

/// Gets the job of a CI run ready for its checks: stops idle services, and on GitHub Actions
/// finds ffmpeg when checks take pictures. Both run commands the change names (its `down`, its
/// `[env]` shell), so a run calls this only once the base commit, what it requires, the films its
/// branch saved and the proof host it trusts are settled: such a command could move the branches
/// or change the files those come from.
fn ready_job(ctx: &Ctx, workflow: &action::Workflow) {
    stop_idle(ctx);
    if workflow.actions
        && needs_ffmpeg(&ctx.config)
        && let Some(dir) = ffmpeg::on_runner()
    {
        let mut path = std::ffi::OsString::from(&dir);
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        #[expect(
            unsafe_code,
            reason = "the checks' own commands find the pinned ffmpeg through PATH"
        )]
        // SAFETY: no check has started, and the only threads there can be still move the bytes
        // of a program that ended (`process::read_fed`), which never read the environment.
        unsafe {
            std::env::set_var("PATH", path);
        }
    }
}

/// Prints the legs a matrix runs, as JSON for GitHub's `matrix.include`. A pull request leaves
/// out each check whose pass the base branch's CI proof shows for the same inputs on the same
/// platform, or an earlier run of its own shows of this very commit, a push to the default
/// branch each its own proof shows on a platform with `reuse-on-push`, and every leg left with
/// nothing to run.
fn ci_plan(reuse: Option<&Path>) -> Result<bool> {
    let workflow = action::Workflow::read();
    let ctx = ctx()?;
    let mut wt = ctx.worktree()?;
    let kept = Kept::read(reuse, &workflow, &report::ci_proof(&ctx, &workflow)?);
    let planned = legs_planned(&ctx, &mut wt, &kept)?;
    let ids: Vec<String> = planned.iter().map(|l| l.id.clone()).collect();
    let entries: Vec<serde_json::Value> = planned
        .iter()
        .map(|l| legs::entry(l, &ids, films_for(&ctx, &wt, l, reuse, &workflow)))
        .collect();
    // Output for a program: the JSON alone, with no next: line.
    println!("{}", serde_json::to_string(&entries)?);
    Ok(true)
}

/// The run of the base branch whose proof, in `reuse`, holds films of exactly the base commit
/// that a check of `leg` can be compared with. None costs only that a person looks, so nothing
/// that goes wrong here fails the plan.
fn films_for(
    ctx: &Ctx,
    wt: &Worktree,
    leg: &legs::Leg<'_>,
    reuse: Option<&Path>,
    workflow: &action::Workflow,
) -> Option<String> {
    workflow.pull()?;
    let dir = reuse.filter(|d| d.join("proof.json").is_file())?;
    let saved = varies::Saved::in_dir(dir.to_path_buf(), workflow, leg.platform_name());
    let base = ctx.bases.at(&wt.git, &wt.base).ok()?;
    let mut plain = base.plain(&ctx.config).ok()?;
    leg.checks
        .iter()
        .filter(|c| ctx.config.takes_pictures(c))
        .find_map(|c| {
            let key = plain.wt.inputs(c).ok()?.key.clone();
            saved.run_with_films(&c.id, &wt.base, &key)
        })
}

/// The CI proofs a run keeps passes of. A pull request: the base branch's, and the one an
/// earlier run of its own made of this very commit. A push to the default branch: its own.
struct Kept {
    base: Option<legs::Reuse>,
    earlier: Option<legs::Earlier>,
    own: Option<legs::Own>,
}

impl Kept {
    /// Each that applies, from the folder `--reuse` names, for the commit `now` proves.
    fn read(dir: Option<&Path>, workflow: &action::Workflow, now: &proof::Proof) -> Kept {
        Kept {
            base: legs::Reuse::read(dir, workflow.pull().is_some()),
            earlier: legs::Earlier::read(dir, now, workflow.own_branch()),
            own: legs::Own::read(dir, now, workflow.pushed_default().is_some()),
        }
    }

    /// Whether `pass` of `check` still stands: an older Fearlezz passed one whose findings,
    /// picture lines, JUnit or coverage reports could not be read, or whose JUnit report hid a
    /// failure behind a printed test case, so of a check that has any only a pass that says they
    /// were read as now, and of one whose tool always leaves a findings
    /// report only a pass that says it did. The key does not tell, since a verdict on a picture
    /// holds by it.
    /// What takes pictures is told by the config, by its command and by what either proof shows;
    /// a script that lists them itself, outside the look stage, and of which no proof shows any,
    /// is not known to.
    /// Nor did it know when findings hid a joined command that never ran, or a recording that
    /// failed, so of a check that joins commands or records and ended badly only a pass that says
    /// so stands ([`proof::exit_judged`]). Nor when an old lint hid a build script of cargo's that
    /// failed, or a joined command before an `|| exit 1`, which the readers tell for a check that
    /// ended badly. Nor that a SARIF result it left out named no file, which they tell for a check
    /// of SARIF that left out any or lost a path, however it ended.
    fn stands(&self, ctx: &Ctx, check: &config::Check, pass: &proof::Check) -> bool {
        let takes_pictures = || {
            ctx.config.takes_pictures(check)
                || check
                    .command
                    .steps
                    .iter()
                    .any(|s| s.contains("proof.jsonl"))
                || self.base.as_ref().is_some_and(|b| b.shows(&check.id))
                || self.earlier.as_ref().is_some_and(|e| e.shows(&check.id))
        };
        let tests = pass.readers.unwrap_or(0)
            >= check.needs_reader(pass.exit_code, pass.findings_elsewhere, &pass.findings);
        let reported = pass.report_left == Some(true) || !check.always_reports();
        proof::exit_judged(check, pass)
            && reported
            && tests
            && (pass.proofs_read.is_some() || check.findings.is_none() && !takes_pictures())
    }

    /// The base branch's pass of `check` on `platform` that still holds for this change.
    /// The proof may be of a commit before the base, so the check must read the same on the base
    /// commit too: a change that takes files back to what they were there differs from its base,
    /// and what it changes must run and show.
    fn base_pass(
        &self,
        ctx: &Ctx,
        wt: &mut Worktree,
        check: &config::Check,
        platform: Option<&str>,
    ) -> Result<Option<proof::Check>> {
        let Some(reuse) = &self.base else {
            return Ok(None);
        };
        let key = wt.inputs(check)?.key;
        let pass = reuse.pass(&check.id, platform, &key);
        let Some(pass) = pass.filter(|p| self.stands(ctx, check, p)) else {
            return Ok(None);
        };
        let base = ctx.bases.at(&wt.git, &wt.base)?;
        let on_base = base.plain(&ctx.config)?.wt.inputs(check)?.key;
        Ok((on_base == key).then_some(pass))
    }

    /// The pass of `check` on `platform` an earlier push to the default branch kept.
    fn push_pass(
        &self,
        ctx: &Ctx,
        wt: &mut Worktree,
        check: &config::Check,
        platform: Option<&legs::Platform>,
    ) -> Result<Option<proof::Check>> {
        let Some(own) = &self.own else {
            return Ok(None);
        };
        let key = wt.inputs(check)?.key;
        let pass = own.pass(check, platform, &key);
        Ok(pass.filter(|p| self.stands(ctx, check, p)))
    }

    /// The pass of `check` on `platform` an earlier run of this same commit proved.
    fn earlier_pass(
        &self,
        ctx: &Ctx,
        wt: &mut Worktree,
        check: &config::Check,
        platform: Option<&str>,
    ) -> Result<Option<proof::Check>> {
        let Some(earlier) = &self.earlier else {
            return Ok(None);
        };
        let key = wt.inputs(check)?.key;
        let pass = earlier.pass(&check.id, platform, &key);
        Ok(pass.filter(|p| self.stands(ctx, check, p)))
    }
}

/// The legs of the plan: each leg with the checks whose pass no proof in `kept` shows, and none
/// left with nothing to run. A check with pictures in the earlier proof runs again when its leg does, since the proof host keeps a leg's pictures on the
/// leg's newest run and would lose them, and when it runs again on another platform, since a
/// look names no platform to keep it by.
fn legs_planned<'c>(ctx: &'c Ctx, wt: &mut Worktree, kept: &Kept) -> Result<Vec<legs::Leg<'c>>> {
    let mut planned = Vec::new();
    // The leg and check of each pass only the earlier proof shows, whose pictures may be lost.
    let mut showing: Vec<(usize, &config::Check)> = Vec::new();
    for mut leg in legs::legs(&ctx.config) {
        let platform = leg.platform_name();
        let mut keep = Vec::new();
        for check in leg.checks {
            if kept
                .base_pass(ctx, wt, check, platform.as_deref())?
                .is_some()
                || kept.push_pass(ctx, wt, check, leg.platform)?.is_some()
            {
                continue;
            }
            if kept
                .earlier_pass(ctx, wt, check, platform.as_deref())?
                .is_some()
            {
                if kept.earlier.as_ref().is_some_and(|e| e.shows(&check.id)) {
                    showing.push((planned.len(), check));
                }
                continue;
            }
            keep.push(check);
        }
        leg.checks = keep;
        planned.push(leg);
    }
    // One that runs again starts its leg, which may hold others.
    while let Some(at) = showing.iter().position(|(leg, check)| {
        planned.iter().enumerate().any(|(i, l)| {
            i == *leg && !l.checks.is_empty() || l.checks.iter().any(|c| c.id == check.id)
        })
    }) {
        let (leg, check) = showing.swap_remove(at);
        if let Some(leg) = planned.get_mut(leg) {
            leg.checks.push(check);
        }
    }
    planned.retain(|l| !l.checks.is_empty());
    Ok(planned)
}

/// Combines the bundles of every leg in `dir` into one proof of the commit: each check on each
/// of its platforms from its leg, or, when the plan left it out, reused from the base branch's
/// CI proof or kept from the commit's earlier one, and otherwise not proven. Judges red before
/// green over every leg and what the change weakens, writes the bundle when asked and the job
/// summary GitHub Actions names. It always reports to the proof host, with a run of
/// its own that runs no check and names the plan of its attempt, also when the plan left no
/// leg to run: a head the host hears nothing of is one whose proof never reached it.
fn ci_gate(dir: &Path, bundle: Option<&Path>, reuse: Option<&Path>) -> Result<bool> {
    let workflow = action::Workflow::read();
    let ctx = ctx()?;
    let mut wt = ctx.worktree()?;
    let found = legs::read_legs(dir)?;
    let mut proof = report::ci_proof(&ctx, &workflow)?;
    let kept = Kept::read(reuse, &workflow, &proof);
    println!(
        "commit {}: the gate over {} legs in {}",
        proof.commit,
        found.len(),
        dir.display()
    );
    let to_run = legs_planned(&ctx, &mut wt, &kept)?;
    let planned = report::Planned {
        legs: to_run.iter().map(|l| l.id.clone()).collect(),
        gate: true,
    };
    let (mut stream, unsent) = report::ci_stream(&ctx, &wt, &workflow, &proof, Vec::new(), planned);
    let page = stream.as_ref().map(|s| s.url.clone());
    // The checks whose result the commit's earlier proof gives.
    let mut from_earlier: Vec<String> = Vec::new();
    let mut kept_names: Vec<String> = Vec::new();
    // What of the gate's proof stands for a check of this push without a run of its own.
    let mut own_lines: Vec<String> = Vec::new();
    for leg in legs::legs(&ctx.config) {
        let platform = leg.platform_name();
        for check in &leg.checks {
            let from_leg = found.iter().find_map(|l| {
                l.proof
                    .checks
                    .iter()
                    .find(|c| c.id == check.id && c.platform == platform)
                    .map(|c| legs::from_leg(l, c))
            });
            let mut entry = if let Some(entry) = from_leg {
                entry
            } else {
                let mut pass = None;
                // One its leg was to run and did not is missing, whatever a proof shows.
                let left_out = !to_run
                    .iter()
                    .any(|l| l.id == leg.id && l.checks.iter().any(|c| c.id == check.id));
                if left_out {
                    pass = kept.base_pass(&ctx, &mut wt, check, platform.as_deref())?;
                }
                if left_out && pass.is_none() {
                    pass = kept.push_pass(&ctx, &mut wt, check, leg.platform)?;
                    if let Some(pass) = &pass {
                        own_lines.push(kept_on_main(pass));
                    }
                }
                if left_out && pass.is_none() {
                    pass = kept.earlier_pass(&ctx, &mut wt, check, platform.as_deref())?;
                    if let Some(pass) = &pass {
                        from_earlier.push(check.id.clone());
                        kept_names.push(pass.name());
                    }
                }
                pass.unwrap_or_else(|| {
                    let away =
                        proof::Away::Unproven(legs::missing(check, platform.as_deref(), &leg.id));
                    let stage = ctx.config.stages.name(check.stage);
                    proof::Check {
                        platform: platform.clone(),
                        ..proof::not_run(check, stage, &away)
                    }
                })
            };
            println!("{} {}", entry.word(), entry.name());
            if let Some(base) = &kept.base {
                gone::in_gate(&ctx, &wt, base, check, &mut entry)?;
            }
            proof.checks.push(entry);
        }
    }
    // Each leg recorded what red before green showed of its own checks; whether a fix is
    // shown is judged here once, over every leg.
    if proof.checks.iter().any(|c| c.red.is_some()) {
        let decided = red::is_fix_change(&wt.git, &wt.base)?;
        println!("{}", decided.line());
        proof.judge_red(decided.is());
        proof.claim = decided.claim;
    } else {
        untested::note(&ctx.config, &wt, &mut proof)?;
    }
    suppressions::note(&ctx.config, &wt, &mut proof)?;
    for leg in &found {
        proof.looks.extend(legs::looks_of(leg));
    }
    // Each leg that needs the preview deploys the same tree; the first one found names it.
    proof.preview = found.iter().find_map(|l| l.proof.preview.clone());
    for line in &own_lines {
        println!("{line}");
    }
    let mut kept_line = (!own_lines.is_empty()).then(|| own_lines.join("\n\n"));
    if let Some(earlier) = kept.earlier.as_ref().filter(|_| !from_earlier.is_empty()) {
        proof.looks.extend(earlier.looks(&from_earlier));
        proof.preview = proof.preview.or_else(|| earlier.preview());
        let run = earlier.run_url().map(|url| format!(": {url}"));
        let said = format!(
            "{} kept from an earlier run of this same commit ({}){}",
            fearlezz_proof::plural(kept_names.len() as u64, "check"),
            kept_names.join(", "),
            run.unwrap_or_default()
        );
        println!("{said}");
        kept_line = Some(said);
    }
    let floor = floor::Floor::read(&ctx.config, &wt, &ctx.bases)?;
    proof.weakened.clone_from(&floor.weakened);
    let gate = if floor.holds() {
        floor::Gate::Job
    } else {
        gate_accept(&mut stream, &mut proof, &floor)
    };
    if let Some(dir) = bundle {
        proof::write(&proof, dir)?;
    }
    report::gate_done(&mut stream, &proof)?;
    report::summary(&proof, page.as_deref(), unsent, &gate, kept_line.as_deref())?;
    let blockers = proof.blockers();
    // What weakens is said below, with how it gets past.
    let weakened: Vec<String> = proof
        .weakened
        .iter()
        .map(fearlezz_proof::floor::Weakening::what)
        .collect();
    for item in blockers.iter().filter(|i| !weakened.contains(&i.what)) {
        println!("blocked: {}: {}", item.what, item.why);
        println!("  fix: {}", item.fix);
    }
    for line in floor.lines(&gate) {
        println!("{line}");
    }
    report::print_unshown(&proof);
    println!("next: {}", Next::CommitProven);
    Ok(blockers.is_empty())
}

/// The line that says a check of a push to the default branch did not run again: when it ran,
/// and where.
fn kept_on_main(pass: &proof::Check) -> String {
    let at = pass.on_main.as_ref().map_or("", |ran| ran.at.as_str());
    let run = pass.reused.as_deref().unwrap_or_default();
    format!(
        "{} did not run again: it passed on the same inputs at {at} ({run})",
        pass.name()
    )
}

/// Where what a split proof weakens gets past: an admin's accept of exactly it at the head, as
/// the host answers it through the gate's own run. Without that run the gate fails as without
/// a host.
fn gate_accept(
    stream: &mut Option<host::Stream>,
    proof: &mut proof::Proof,
    floor: &floor::Floor,
) -> floor::Gate {
    let Some(run) = stream.as_ref() else {
        return floor::Gate::Job;
    };
    match report::ask_accept(run, proof, floor) {
        Ok(()) => proof
            .accepted
            .clone()
            .map_or(floor::Gate::Host, floor::Gate::Accepted),
        Err(e) => {
            println!("proof host not asked: {e:#}");
            *stream = None;
            floor::Gate::Unasked
        }
    }
}

/// Publishes the release to every place that does not have it yet, or only asks each, inside
/// the checkout's environment.
fn release_run(mode: release::Mode) -> Result<bool> {
    let workflow = action::Workflow::read();
    let ctx = prepared()?;
    let env = ctx.env();
    if !ctx.config.releases.is_empty()
        && let Some(line) = env.state.prepare(env.cfg, &env.main, &ctx.git.root)?
    {
        println!("{line}");
    }
    Ok(release::run(
        &ctx.config.releases,
        &release::At {
            root: &ctx.git.root,
            git: &ctx.git,
            shell: ctx.config.env.shell.as_deref(),
            github: release::GitHub {
                repository: workflow
                    .repository
                    .clone()
                    .or_else(|| ctx.git.github_repository()),
                api: workflow
                    .api_url
                    .clone()
                    .unwrap_or_else(|| "https://api.github.com".into()),
            },
        },
        mode,
    ))
}

/// Whether a check takes pictures, which needs ffmpeg.
fn needs_ffmpeg(config: &Config) -> bool {
    config.due().any(|c| config.needs_ffmpeg(c))
}

fn dispatch(cmd: Cmd) -> Result<bool> {
    match cmd {
        Cmd::Run {
            checks,
            fresh,
            stage,
            reason,
            no_run,
            ci,
            proof,
            release,
            plan,
            leg,
            gate,
            reuse,
            scheduled,
            ..
        } => {
            if release {
                return release_run(if plan {
                    release::Mode::Plan
                } else {
                    release::Mode::Publish
                });
            }
            if plan {
                return ci_plan(reuse.as_deref());
            }
            if let Some(dir) = gate {
                return ci_gate(&dir, proof.as_deref(), reuse.as_deref());
            }
            if ci {
                let leg = match leg {
                    Some(arg) => Some(legs::Asked::read(&arg, checks)?),
                    None if checks.is_empty() => None,
                    None => bail!(
                        "--ci proves every check; to run some of them, name the leg they are in                          with --leg"
                    ),
                };
                return ci_run(proof, leg, scheduled);
            }
            let ctx = prepared()?;
            if let Some(name) = stage {
                move_stage(&ctx, name, reason)?;
                if no_run {
                    println!("next: {}", ctx.view(&ctx.journal()?)?.next);
                    return Ok(true);
                }
            } else if checks.is_empty()
                && let Some(first) = ctx.view(&ctx.journal()?)?.starts_at
            {
                move_stage(&ctx, ctx.config.stages.name(first).to_string(), None)?;
            }
            prove::run(&ctx, ctx.journal()?, &checks, fresh, None)
        }
        Cmd::Say { what } => say(&prepared()?, what),
        Cmd::Setup { what } => setup(what),
    }
}

/// Moves the journal to the stage called `name`.
fn move_stage(ctx: &Ctx, name: String, reason: Option<String>) -> Result<()> {
    let stages = &ctx.config.stages;
    let to = stages
        .find(&name)
        .with_context(|| format!("unknown stage \"{name}\"; stages are {stages}"))?;
    let mut j = ctx.journal()?;
    let from = ctx.view(&j)?.stage;
    j.append(ctx.now, Event::Stage { to: name, reason })?;
    println!("stage {} -> {}", stages.name(from), stages.name(to));
    Ok(())
}

/// What Fearlezz tells an agent at `event`, from the repository the hook input names.
fn hook_answer(event: hooks::Event, input: &hooks::Input) -> Result<hooks::Answer> {
    if let Some(dir) = &input.dir {
        std::env::set_current_dir(dir)?;
    }
    let ctx = ctx()?;
    let journal = ctx.journal()?;
    let wt = ctx.worktree()?;
    let view = ctx.view(&journal)?;
    let work = hooks::Work {
        name: journal.name.clone(),
        needs_proof: wt.changed.iter().any(|p| ctx.config.needs_proof(p)),
        now: view.now.clone(),
        asked: view.questions.waits(ctx.now),
        next: view.next,
        behind: matches!(event, hooks::Event::SessionStart)
            .then(|| version::behind(&ctx.config))
            .flatten()
            .map(|b| b.to_string()),
        workarounds: matches!(event, hooks::Event::SessionStart)
            .then(|| workarounds::done(&ctx.git.root))
            .flatten(),
        // Asked of the host only where it can hold the agent: a stop it has not held yet.
        open_notes: if matches!(event, hooks::Event::Stop) && !input.again && feedback::signed_in()
        {
            feedback::open_notes(&ctx.git, &ctx.host_url())
        } else {
            0
        },
    };
    Ok(hooks::judge(&ctx.config, &work, event, input))
}

fn say(ctx: &Ctx, what: Say) -> Result<bool> {
    match what {
        Say::Ask {
            question,
            show: Some(show),
        } => question::ask(&mut ctx.journal()?, ctx.now, &question, &show)?,
        Say::Ask {
            question,
            show: None,
        } => {
            let mut j = ctx.journal()?;
            j.append(
                ctx.now,
                Event::Wait {
                    question: question.clone(),
                    shown: None,
                },
            )?;
            println!("asked the developer: {question}");
            println!("next: {}", ctx.view(&j)?.next);
        }
        Say::Note { text } => {
            let mut j = ctx.journal()?;
            j.append(ctx.now, Event::Note { text })?;
            println!("noted in {}", j.name);
            println!("next: {}", ctx.view(&j)?.next);
        }
        Say::Asked { purpose, parts } => asked::say(ctx, &purpose, &parts)?,
        Say::Part {
            part,
            by,
            text,
            drop,
        } => asked::say_part(
            ctx,
            &asked::Told {
                part,
                by,
                text,
                drop,
            },
        )?,
    }
    Ok(true)
}

/// Writes the starter config and says what it found; with `ci`, the proof workflow too,
/// beside a config that is there.
fn setup_init(ci: Option<init::Ci>) -> Result<()> {
    let git = Git::discover(&std::env::current_dir()?)?;
    let had = ci.is_some() && git.root.join(config::FILE).exists();
    if ci.is_some() {
        // Refused before the starter is written, so nothing is half done.
        init::may_write_workflow(&git.root)?;
    }
    if !had {
        let found = init::init(&git.root)?;
        if found.iter().all(|p| p.file.is_none()) {
            println!("wrote fearlezz.toml: no language found, so fill in its checks");
        }
        let names: Vec<String> = found.iter().map(ToString::to_string).collect();
        println!("wrote fearlezz.toml: uses {}", names.join(", "));
    }
    // A repository whose CI only proves chose no proof host, so runs never send to it.
    if ci == Some(init::Ci::Plain) && init::host_off(&git.root)? && had {
        println!("wrote fearlezz.toml: [host] off = true, so nothing is sent to the proof host");
    }
    let config = Config::load(&git.root, &git.common)?;
    // What a new config could prove too, one line each, for the agent to offer.
    let offers = if had {
        Vec::new()
    } else {
        config.settings.opportunities(&git.root, &git.files()?)
    };
    for o in &offers {
        println!("could prove: {}", o.offer);
    }
    let add = if offers.is_empty() {
        ""
    } else {
        "ask the developer which of these to add and add them to fearlezz.toml, then "
    };
    let Some(ci) = ci else {
        if git.github_repository().is_some() && init::proving_workflow(&git.root).is_none() {
            let (which, pick) = if offers.is_empty() {
                ("", "")
            } else {
                (
                    "which of these to add and ",
                    "; add what they pick to fearlezz.toml",
                )
            };
            println!(
                "next: ask the developer {which}whether CI should send its proof to the proof \
                 host (a page per run where people review the pictures) or only prove{pick}, \
                 then run fearlezz setup init --ci host or fearlezz setup init --ci plain, then \
                 fearlezz setup sync"
            );
        } else {
            println!("next: {add}fearlezz setup sync");
        }
        return Ok(());
    };
    init::workflow(&git.root, ci, &config.base)?;
    println!(
        "wrote {}: proves each pull request to and push on {}",
        init::WORKFLOW,
        config.base
    );
    if ci == init::Ci::Host {
        let url = host_url(Some(&config));
        let repository = git
            .github_repository()
            .unwrap_or_else(|| "the repository".into());
        match feedback::login_of(&url) {
            Some(login) => {
                if let Some(line) = feedback::app_installed(&url, &login.token) {
                    println!("{line}");
                }
            }
            None if url == host_url(None) => println!(
                "the proof page needs the Fearlezz GitHub App on {repository}: {}; fearlezz \
                 setup login then says whether it is installed",
                host::INSTALL
            ),
            None => println!(
                "the proof page needs {url}'s GitHub App on {repository}; fearlezz setup login \
                 names where to install it and says whether it is"
            ),
        }
    }
    if had {
        println!(
            "next: fearlezz setup sync, then commit {} with the change",
            init::WORKFLOW
        );
    } else {
        println!("next: {add}fearlezz setup sync");
    }
    Ok(())
}

/// The proof host this repository sends its proof to, or the default one outside a repository.
pub(crate) fn host_url(config: Option<&Config>) -> String {
    config
        .and_then(|c| c.host.as_deref())
        .unwrap_or(host::DEFAULT)
        .trim_end_matches('/')
        .to_owned()
}

/// The proof host of the repository here, if any.
fn here_host_url() -> String {
    ctx().map_or_else(|_| host_url(None), |ctx| ctx.host_url())
}

/// `fearlezz --notes`: the open notes on the proof host, with their pictures.
fn notes() -> Result<bool> {
    let ctx = ctx()?;
    let url = ctx.host_url();
    // A detached HEAD has no journal, so no question either.
    let next = match ctx.journal() {
        Ok(mut journal) => question::print_notes(&mut journal, ctx.now)?,
        Err(_) => None,
    };
    // The host is asked too, but it cannot take away what this machine knows.
    if let Some(next) = next
        && feedback::open_notes(&ctx.git, &url) == 0
    {
        println!("next: {next}");
        return Ok(true);
    }
    feedback::notes(&ctx.git, &url)
}

/// `fearlezz --wait`: until a pull request needs the person or the agent.
fn wait(numbers: &[u64], told: &[wait::Told]) -> Result<bool> {
    let ctx = ctx()?;
    let host = ctx.proof_host();
    wait::wait(&ctx.git, host.as_deref(), numbers, told)?;
    Ok(true)
}

/// What to do next as a `next:` line says it. Ready work that has a pull request goes on to
/// wait for what it needs there.
fn next_said(ctx: &Ctx, next: &Next) -> String {
    if *next == Next::Ready && title::of(&ctx.git).is_ok() {
        format!(
            "{next}; once it is pushed, fearlezz --wait in the background says when the pull \
             request needs the person or you"
        )
    } else {
        next.to_string()
    }
}

fn setup(what: Setup) -> Result<bool> {
    match what {
        Setup::Init { ci } => setup_init(ci)?,
        Setup::Login => feedback::login(&here_host_url())?,
        Setup::Logout => feedback::logout(&here_host_url())?,
        Setup::Update { piece } => setup_update(piece.as_deref())?,
        Setup::Compare {
            before,
            after,
            json,
        } => setup_compare(&before, &after, json)?,
        Setup::Guide { topic: None } => {
            print!("{}", guide::SETUP);
            println!("\nnext: follow the guide from step 1, learning the project");
        }
        Setup::Guide { topic: Some(topic) } => {
            print!("{}", topic.text());
            println!("\nnext: go on with the work; fearlezz shows where it stands");
        }
        Setup::Sync => setup_sync()?,
        Setup::Show { names, lints } => setup_show(&names, lints)?,
        Setup::Showcase => {
            let ctx = ctx()?;
            let journal = ctx.journal()?;
            let host = host_url(Some(&ctx.config));
            showcase::print(&ctx.git, &ctx.config, &ctx.store, &journal, &host);
        }
        Setup::Hook { agent, event } => setup_hook(agent, event)?,
        Setup::Capture {
            kind,
            window,
            path,
            crop_top,
        } => {
            let film = matches!(kind, CaptureKind::Film);
            return Ok(record::serve_capture(film, window, &path, crop_top));
        }
        Setup::Gate { journal } => {
            gate::serve(&Git::discover(&std::env::current_dir()?)?.common, &journal)?;
        }
        Setup::Down { all } => setup_down(all)?,
    }
    Ok(true)
}

/// `fearlezz setup update`: moves pinned pieces to their newest tag and lists what changed.
fn setup_update(piece: Option<&str>) -> Result<()> {
    let git = Git::discover(&std::env::current_dir()?)?;
    let updated = presets::update(&git.root, &git.common, piece)?;
    for (spec, tag) in &updated.pieces {
        match spec.rsplit_once('@') {
            Some((_, old)) if old != tag => println!("{spec} → {tag}"),
            _ => println!("{spec}: still the newest tag"),
        }
    }
    for (spec, tag) in &updated.majors {
        println!(
            "{spec}: {tag} is out, a new major version that update does not move to; to \
                 take it, change the tag in fearlezz.toml"
        );
    }
    for id in &updated.moved {
        println!("{id}: now pins where its tag points");
    }
    match &updated.changes {
        None => println!(
            "the old pins can no longer be read, so the changes cannot be listed; compare \
                 the pieces by hand"
        ),
        Some(changes) if changes.is_empty() => println!("no changes to the settings"),
        Some(changes) => {
            for change in changes {
                println!("  {change}");
            }
        }
    }
    println!("next: review the changes, then commit fearlezz.toml and fearlezz.lock");
    Ok(())
}

/// `fearlezz setup show`: pieces as shipped, checks resolved, or the merged config.
fn setup_show(names: &[String], lints: bool) -> Result<()> {
    // A piece is shown without a fearlezz.toml, while setting one up.
    let config = std::env::current_dir()
        .map_err(anyhow::Error::from)
        .and_then(|dir| Git::discover(&dir))
        .and_then(|git| Config::load(&git.root, &git.common));
    let next = format!(
        "next: tune a piece in fearlezz.toml by writing only the fields that change under its \
         table, or off = true to drop a check{}",
        if lints {
            ""
        } else {
            "; --lints prints every lint level"
        }
    );
    if names.is_empty() {
        print!("{}", show::config(&config?, lints)?);
        println!("{next}");
        return Ok(());
    }
    let mut shown = false;
    for name in names {
        let piece = show::piece(name, lints)?;
        let check = match &config {
            Ok(c) => show::check(c, name, lints)?,
            Err(_) => None,
        };
        if piece.is_none() && check.is_none() {
            let pieces = names::find(presets::BUILTIN, name)
                .err()
                .unwrap_or_default();
            let unknown = format!("no piece or check \"{name}\"; pieces are {pieces}");
            return Err(match &config {
                Ok(c) => {
                    let ids: Vec<&str> = c.checks.iter().map(|c| c.id.as_str()).collect();
                    anyhow::anyhow!("{unknown}; checks are {}", ids.join(", "))
                }
                Err(e) => anyhow::anyhow!("{unknown}; checks are unknown: {e:#}"),
            });
        }
        for text in piece.iter().chain(check.iter()) {
            if shown {
                println!();
            }
            print!("{text}");
            shown = true;
        }
    }
    println!("{next}");
    Ok(())
}

/// `fearlezz setup compare`: two stills or films compared, as a summary or as JSON.
fn setup_compare(before: &Path, after: &Path, json: bool) -> Result<()> {
    let clock = std::time::Instant::now();
    let (b, a) = media::decode_both(before, after)?;
    let c = media::compare(&b, &a)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&c)?);
    } else {
        println!(
            "{} ({:.1} s)",
            media::summary(&c),
            clock.elapsed().as_secs_f64()
        );
        println!("next: fearlezz run shows changes for the checks that record stills and films");
    }
    Ok(())
}

/// `fearlezz setup sync`: writes the shared tool settings into each tool's own file.
fn setup_sync() -> Result<()> {
    let ctx = prepared()?;
    let written = ctx.config.settings.sync(&ctx.git.root)?;
    if written.is_empty() {
        println!("settings already in sync");
    }
    let wrote = !written.is_empty();
    for path in written {
        println!("wrote {path}");
    }
    if let Some(idle) = ctx.config.settings.idle_biome(&ctx.git.root)? {
        println!("hint: {}; {}", idle.message, idle.fix.unwrap_or_default());
    }
    for (path, theirs) in hooks::older_on_path() {
        println!(
            "older fearlezz on PATH: {} is {theirs} while this one is {}; agents and hooks that run \
             fearlezz from PATH run the first one there",
            path.display(),
            version::OURS
        );
    }
    // Only when it wrote something, as a first setup does: asking starts the project's shell.
    let absent = if wrote {
        run::absent_tools(&ctx.config, &ctx.git)?
    } else {
        BTreeMap::new()
    };
    for (tool, checks) in &absent {
        let checks: Vec<&str> = checks.iter().map(String::as_str).collect();
        println!(
            "missing {tool}: {} cannot run without it",
            checks.join(", ")
        );
        println!("  fix: {}", run::install(tool));
    }
    if !absent.is_empty() {
        println!("next: install what is missing, then commit the written files with the change");
    } else if wrote {
        println!("next: commit the written files with the change");
    } else {
        println!("next: {}", ctx.view(&ctx.journal()?)?.next);
    }
    Ok(())
}

/// `fearlezz setup hook`: an agent's hook event answered from its input on stdin.
fn setup_hook(agent: hooks::Agent, event: hooks::Event) -> Result<()> {
    let mut text = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)?;
    let input = hooks::Input::parse(agent, &text);
    // A hook that cannot judge says nothing: it is a guardrail, and CI is the boundary.
    let answer = hook_answer(event, &input).unwrap_or_else(|e| {
        eprintln!("fearlezz hook: {e:#}");
        hooks::Answer::Nothing
    });
    if let Some(out) = hooks::render(agent, event, answer) {
        println!("{out}");
    }
    Ok(())
}

/// `fearlezz setup down`: stops the services of this worktree, or of every worktree.
fn setup_down(all: bool) -> Result<()> {
    let ctx = prepared()?;
    let env = ctx.env();
    let services = if all {
        env.state.all_services()
    } else {
        env.state.services(&ctx.git.root).into_iter().collect()
    };
    let roots: Vec<PathBuf> = services.into_iter().map(|s| s.root).collect();
    for root in &roots {
        env.state.stop_unless_in_use(env.cfg, root)?;
        println!("stopped services in {}", root.display());
    }
    if roots.is_empty() {
        println!("no services running");
    }
    println!("next: fearlezz run starts them again when a check needs them");
    Ok(())
}

/// `fearlezz --still`: a still of a running app's window, kept with this repository's
/// Fearlezz files (outside the worktree, so it is never a change), or in the temp folder.
fn still(window: &str) -> Result<bool> {
    let dir = match Git::discover(&std::env::current_dir()?) {
        Ok(git) => git.common.join("fearlezz").join("stills"),
        Err(_) => std::env::temp_dir().join("fearlezz-stills"),
    };
    let s = record::still_of(window, &dir, 0.0)?;
    println!(
        "still {}x{} of {} in {:.2} s: {}",
        s.size.0,
        s.size.1,
        s.window.describe(),
        s.took.as_secs_f64(),
        s.path.display()
    );
    println!(
        "next: look at the PNG and judge the UI; for proof, a check records it with a record \
         table and fearlezz run compares it with the base"
    );
    Ok(true)
}

/// `fearlezz` on its own: where the work stands, in the view asked for.
fn see(see: &See) -> Result<bool> {
    let ctx = prepared()?;
    if see.all {
        for (v, _) in ctx.all_views()? {
            println!(
                "{:<9} {}  {}  {}",
                v.group.label(),
                v.name,
                ctx.stage_name(&v),
                v.now
            );
        }
        println!("next: fearlezz --journal <name> shows one in detail");
    } else if let Some(name) = &see.journal {
        let found = ctx.all_views()?.into_iter().find(|(v, _)| v.name == *name);
        let (v, _) = found.with_context(|| format!("no journal \"{name}\""))?;
        print_status(&ctx, &v, (Vec::new(), 0))?;
    } else if see.plan {
        plan(&ctx)?;
    } else if let Some(when) = &see.since {
        since(&ctx, when)?;
    } else if let Some(check) = &see.check {
        let j = ctx.journal()?;
        let ran = j.entries.iter().rev().find_map(|e| {
            if let Event::Ran {
                check: c,
                key,
                result,
                ..
            } = &e.event
                && c == check
            {
                Some((key, result))
            } else {
                None
            }
        });
        let (key, id) =
            ran.with_context(|| format!("no run of {check} in journal {} yet", j.name))?;
        let result = ctx
            .store
            .get(key, id)
            .context("the result is missing from the store")?;
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        let j = ctx.journal()?;
        let host = if feedback::signed_in() {
            feedback::status(&ctx.git, &ctx.host_url())
        } else {
            Default::default()
        };
        print_status(&ctx, &ctx.view(&j)?, host)?;
    }
    Ok(true)
}

fn plan(ctx: &Ctx) -> Result<()> {
    let j = ctx.journal()?;
    let v = ctx.view(&j)?;
    let stages = &ctx.config.stages;
    println!("plan {}  stage {}", v.name, ctx.stage_name(&v));
    let mut any = false;
    for stage in stages.all() {
        let here: Vec<String> = v
            .checks
            .iter()
            .filter(|c| c.stage == stage)
            .map(|c| format!("{} {}", c.id, state_label(&c.state)))
            .collect();
        if here.is_empty() {
            continue;
        }
        any = true;
        let mark = if stage <= v.stage { '*' } else { ' ' };
        println!("{mark} {:<9} {}", stages.name(stage), here.join(", "));
    }
    if !any {
        println!("  nothing touched yet");
    }
    let scheduled: Vec<&str> = ctx
        .config
        .checks
        .iter()
        .filter(|c| c.schedule)
        .map(|c| c.id.as_str())
        .collect();
    if !scheduled.is_empty() {
        println!(
            "  scheduled {}: never needed by a change; fearlezz run --ci --scheduled proves them",
            scheduled.join(", ")
        );
    }
    println!("next: {}", v.next);
    Ok(())
}

/// Where the newest question that shows something stands: its link while it is open, and who the
/// link let in.
fn print_question(ctx: &Ctx, v: &View, q: &question::Question) -> Result<()> {
    if let Some((_, browsers)) = q.yes {
        println!("the developer said yes: {}", q.text);
        println!("{}", gate::let_in(browsers));
    } else {
        println!("open question: {}", q.text);
        match Journal::open(&ctx.git.common, &v.name).map(|j| gate::link(&j))? {
            Some(link) => {
                println!("link: {link}");
                if link.browsers > 0 {
                    println!("{}", gate::let_in(link.browsers));
                }
            }
            None => println!("  its link ended; ask again if it still matters"),
        }
    }
    Ok(())
}

/// Where a work stands, then what waits on the proof host (`host`: its lines and how many notes
/// are open), then what to do next.
fn print_status(ctx: &Ctx, v: &View, host: (Vec<String>, usize)) -> Result<()> {
    println!(
        "{}  stage {}  [{}]",
        v.name,
        ctx.stage_name(v),
        v.group.label()
    );
    println!("now: {}", v.now);
    if let Some(asked) = &v.asked {
        let open = asked.parts.iter().filter(|p| p.dropped.is_none()).count();
        // `--asked` reads the journal of the work here, not another one shown by name.
        let here = ctx.journal().is_ok_and(|j| j.name == v.name);
        println!(
            "asked: {} ({}{})",
            asked.purpose,
            fearlezz_proof::plural(open as u64, "part"),
            if here {
                "; fearlezz --asked shows where each stands"
            } else {
                ""
            }
        );
    }
    if v.live
        && let Some(s) = env::EnvState::open(&ctx.git.common).services(&ctx.git.root)
    {
        let ports: Vec<String> = s.ports.iter().map(|(k, v)| format!("{k}={v}")).collect();
        // Fearlezz reads the ports when the services start, so it cannot say they still run.
        println!(
            "services: started {}{}  {}",
            ago(ctx.now, s.started_at),
            if s.ready {
                ""
            } else {
                ", start did not finish"
            },
            ports.join(" ")
        );
    }
    if let Some(reason) = &v.went_back {
        println!("went back to {}: {reason}", ctx.stage_name(v));
    }
    if !v.checks.is_empty() {
        let list: Vec<String> = v
            .checks
            .iter()
            .map(|c| format!("{} {}", c.id, state_label(&c.state)))
            .collect();
        println!("checks: {}", list.join(", "));
    }
    for c in v.checks.iter().filter(|c| !c.findings.is_empty()) {
        println!("findings {}:", c.id);
        for f in c.findings.iter().take(report::SHOWN) {
            println!("  {f}");
        }
    }
    for l in v.checks.iter().filter_map(|c| c.look.as_ref()) {
        if l.items.iter().any(|i| i.change != look::Change::Same) {
            println!("look {}: {}", l.check, l.counts());
            for line in look::lines(l) {
                println!("{line}");
            }
        }
    }
    if let Some(line) = v.pictures_to_review(&ctx.config) {
        println!("{line}");
    }
    let stale = v.checks.iter().filter_map(|c| {
        if let CheckState::Stale(why) = &c.state {
            Some((&c.id, why))
        } else {
            None
        }
    });
    for (id, why) in stale.take(2) {
        let shown: Vec<&str> = why.iter().take(3).map(String::as_str).collect();
        println!("stale: {id}, {} changed", shown.join(", "));
    }
    if let Some(q) = v.questions.newest() {
        print_question(ctx, v, q)?;
    }
    if let Some((at, text)) = &v.last_note {
        println!("note ({}): {text}", ago(ctx.now, *at));
    }
    if v.live {
        for note in ctx.base_notes() {
            println!("{note}");
        }
    }
    if let Some(behind) = version::behind(&ctx.config) {
        println!("update: {behind}");
    }
    if let Some(places) = workarounds::done(&ctx.git.root) {
        println!("workaround: {places}");
    }
    let (lines, open) = host;
    for line in lines {
        println!("{line}");
    }
    let stopped = if v.live {
        cannot_start::of(&ctx.git, ctx.now)
    } else {
        cannot_start::Stopped::default()
    };
    for line in &stopped.lines {
        println!("{line}");
    }
    let next = if stopped.here && matches!(v.next, Next::Ready) {
        // The work is proven here, but a job that did not start can keep it from merging.
        "all proof is in here, but not every CI job started: do what the fix says (above)".into()
    } else {
        next_said(ctx, &v.next)
    };
    if open > 0 {
        let notes = if open == 1 {
            "the open note".to_owned()
        } else {
            format!("the {open} open notes")
        };
        println!(
            "next: fearlezz --notes shows {notes} a person left, with their pictures; then {next}"
        );
    } else {
        println!("next: {next}");
    }
    Ok(())
}

fn since(ctx: &Ctx, when: &str) -> Result<()> {
    let from = parse_when(ctx.now, when)?;
    for journal in Journal::all(&ctx.git.common)? {
        let recent: Vec<&journal::Entry> = journal.entries.iter().filter(|e| e.at > from).collect();
        if recent.is_empty() {
            continue;
        }
        println!("{}:", journal.name);
        let (mut runs, mut red) = (0, 0);
        for e in &recent {
            match &e.event {
                Event::Note { text } => println!("  note: {text}"),
                Event::Wait { question, .. } => println!("  asked you: {question}"),
                Event::Pointed { note, .. } => {
                    println!("  you pointed: {}", question::said(&note.words));
                }
                Event::Yes { .. } => println!("  you said yes"),
                Event::Stage { to, reason } => match reason {
                    Some(r) => println!("  stage {to}: {r}"),
                    None => println!("  stage {to}"),
                },
                Event::Asked { purpose, .. } => println!("  what was asked: {purpose}"),
                Event::PartAdded { text, .. } => println!("  asked too: {text}"),
                Event::PartChanged {
                    part,
                    text,
                    dropped,
                    ..
                } => {
                    if let Some(text) = text {
                        println!("  part {part} is now: {text}");
                    }
                    if let Some(why) = dropped {
                        println!("  dropped part {part}: {why}");
                    }
                }
                Event::Read { .. } | Event::Retired => {}
                Event::Ran { outcome, .. } => {
                    runs += 1;
                    red += usize::from(*outcome == Outcome::Failed);
                }
            }
        }
        if runs > 0 {
            println!("  {runs} runs, {red} red");
        }
    }
    println!("next: fearlezz --all");
    Ok(())
}

fn parse_when(now: Timestamp, when: &str) -> Result<Timestamp> {
    if let Ok(t) = when.parse::<Timestamp>() {
        return Ok(t);
    }
    let bad = || format!("\"{when}\" is not like 2h, 30m, 1d or a timestamp");
    let split = when.char_indices().last().map_or(0, |(i, _)| i);
    let (num, unit) = when.split_at(split);
    let n: i64 = num.parse().with_context(bad)?;
    let seconds = match unit {
        "s" => n,
        "m" => n * 60,
        "h" => n * 3600,
        "d" => n * 86400,
        _ => bail!(bad()),
    };
    Ok(Timestamp::from_second(now.as_second() - seconds)?)
}

/// The message a crashed thread panicked with.
pub(crate) fn panic_text(panic: &(dyn std::any::Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
}

/// How long ago `then` was, in words.
/// Deletes results nothing reads again; see [`store::Store::prune`]. A failure only warns:
/// the run itself is done.
pub(crate) fn prune_store(ctx: &Ctx) {
    let named = || -> Result<BTreeSet<(String, String)>> {
        let since = ctx.now.as_second() - store::KEEP_DAYS * 24 * 3600;
        let mut named = BTreeSet::new();
        for journal in Journal::all(&ctx.git.common)? {
            if journal.incomplete {
                bail!("incomplete journal {}", journal.name);
            }
            if journal
                .entries
                .last()
                .is_none_or(|e| e.at.as_second() < since)
            {
                continue;
            }
            // Only the latest run of each check is read.
            let mut seen = BTreeSet::new();
            for e in journal.entries.iter().rev() {
                if let Event::Ran {
                    check, key, result, ..
                } = &e.event
                    && seen.insert(check.clone())
                {
                    named.insert((key.clone(), result.clone()));
                }
            }
        }
        Ok(named)
    };
    if let Err(e) = ctx.store.prune(named, ctx.now) {
        eprintln!("could not clean up old results: {e:#}");
    }
    if let Err(e) = ctx.git.prune_bases(store::KEEP_DAYS) {
        eprintln!("could not clean up old base checkouts: {e:#}");
    }
}

/// How long ago `then` was, as a person says it: "just now", "5 min ago", "2 d ago".
pub fn ago(now: Timestamp, then: Timestamp) -> String {
    let s = now.as_second() - then.as_second();
    match s {
        ..60 => "just now".into(),
        60..3600 => format!("{} min ago", s / 60),
        3600..86400 => format!("{} h ago", s / 3600),
        _ => format!("{} d ago", s / 86400),
    }
}

/// The word for a check's state, as status shows it.
pub fn state_label(state: &CheckState) -> &'static str {
    match state {
        CheckState::Ok => "ok",
        CheckState::Failed => "failed",
        CheckState::Unstable => "unstable",
        CheckState::Stale(_) => "stale",
        CheckState::NeedsFresh => "needs a fresh run",
        CheckState::Uncompared => "not compared with this base commit yet",
        CheckState::Never => "never run",
    }
}
