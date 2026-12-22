//! `fearlezz --wait`: blocks quietly until a pull request needs the person or the agent, then
//! says which, what for and where, and the command that waits on from there. An agent runs it in
//! the background, so waiting costs it nothing, and hands it to its harness as a wait on the
//! person while something waits on them.
//!
//! It asks gently, one round every [`ROUND`]: GitHub once for every pull request (through `gh`),
//! and the proof host only for one whose checks ended and whose review GitHub shows as changed
//! since the host last answered. Without a sign in to the host GitHub alone decides, which knows
//! that a person must look but not at how much, nor a weaker proof from a failed one.
//!
//! Nothing is stored. What was said already comes back in `--told`, one [`Told`] per pull
//! request, and only something else ends the next wait. It ends itself before the harness's time
//! limit would stop it, since a stopped command reads as a failure.

use std::collections::BTreeMap;
use std::fmt;
use std::process::Command;
use std::str::FromStr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result, bail};
use fearlezz_proof::notes::{Feedback, Noted};
use fearlezz_proof::review::{Review, Role, State};
use fearlezz_proof::{plural, short};
use serde::Deserialize;

use crate::feedback::{self, Answer, Login};
use crate::files::sha256_hex;
use crate::git::Git;
use crate::names::Named;

/// How long between two rounds of asking. Every other time here is a number of rounds.
const ROUND: Duration = Duration::from_secs(30);

/// How many rounds a wait lasts: 110 minutes, under the two hours a harness gives a command.
const LIMIT: u32 = 220;

/// How many rounds must pass after a person's newest note before the agent hears of any, so it
/// gets their notes in one go instead of pushing while they still write.
const GATHER: u32 = 2;

/// The most rounds between two asks while nothing answers.
const BACKOFF: u32 = 16;

/// For how many rounds more what only GitHub's checks show must hold before it is said:
/// between two jobs everything there is green, or everything ended, for a moment.
const HOLD: u32 = 1;

/// The same for what is odd enough that GitHub most likely has not caught up: a merge with no
/// check at all, or one it blocks though every check is in.
const HOLD_ODD: u32 = 10;

/// After how many failures in a row the proof host is given up on and GitHub alone decides.
const HOST_FAILURES: u32 = 2;

/// How long `gh` may take to answer.
const GH_BUDGET: Duration = Duration::from_secs(20);

/// How long the proof host may take to answer.
const HOST_SECONDS: u32 = 10;

/// The check run the proof host writes.
const REVIEW: &str = "Fearlezz review";

/// Who a pull request waits on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    Person,
    Agent,
}

/// What a pull request needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Pictures wait for a look.
    Look,
    /// A weaker proof waits for an admin's accept.
    Accept,
    /// GitHub asks for an approving review.
    Approve,
    /// Everything is in: a person merges it.
    Merge,
    /// The review never settled: a person presses Check again on its page.
    Stuck,
    /// The agent got its open notes and pushed since: a person looks again and resolves them.
    Again,
    /// GitHub blocks the merge for a reason of its own, such as an open conversation.
    Blocked,
    /// Open notes say what should change.
    Notes,
    /// A check failed.
    Fix,
    /// It conflicts with its base.
    Conflict,
    /// A CI job ended without its proof.
    Rerun,
    /// It is behind its base, which must be up to date to merge.
    Behind,
    /// A review on GitHub asks for changes.
    Changes,
    /// Everything is in, but it is a draft.
    Draft,
}

impl Named for Kind {
    const NAMES: &'static [(&'static str, Self)] = &[
        ("look", Kind::Look),
        ("accept", Kind::Accept),
        ("approve", Kind::Approve),
        ("merge", Kind::Merge),
        ("stuck", Kind::Stuck),
        ("again", Kind::Again),
        ("blocked", Kind::Blocked),
        ("notes", Kind::Notes),
        ("fix", Kind::Fix),
        ("conflict", Kind::Conflict),
        ("rerun", Kind::Rerun),
        ("behind", Kind::Behind),
        ("changes", Kind::Changes),
        ("draft", Kind::Draft),
    ];
}

impl Kind {
    fn who(self) -> Who {
        match self {
            Kind::Look
            | Kind::Accept
            | Kind::Approve
            | Kind::Merge
            | Kind::Stuck
            | Kind::Again
            | Kind::Blocked => Who::Person,
            Kind::Notes
            | Kind::Fix
            | Kind::Conflict
            | Kind::Rerun
            | Kind::Behind
            | Kind::Changes
            | Kind::Draft => Who::Agent,
        }
    }
}

/// What the agent was told of one pull request, as `--told` carries it:
/// `<number>.<kind>.<head>`, then a short mark of each open note it got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Told {
    number: u64,
    /// What it was told to be needed for; none once CI ran again since, when only the notes it
    /// got still count.
    kind: Option<Kind>,
    head: String,
    /// The open notes it ever got, so one that is still open after a push is the person's to
    /// look at, not the agent's to settle again.
    notes: Vec<String>,
}

/// How a [`Told`] without a kind reads.
const NOTHING: &str = "ci";

impl fmt::Display for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = self.kind.map_or(NOTHING, Named::name);
        write!(f, "{}.{kind}.{}", self.number, self.head)?;
        self.notes.iter().try_for_each(|n| write!(f, ".{n}"))
    }
}

impl FromStr for Told {
    type Err = String;

    fn from_str(text: &str) -> Result<Told, String> {
        let mut parts = text.split('.');
        let (Some(number), Some(kind), Some(head)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err("copy --told from the next: line of the wait before".to_owned());
        };
        let kind = (kind != NOTHING)
            .then(|| Kind::named(kind).map_err(|names| format!("{kind} is none of {names}")))
            .transpose()?;
        Ok(Told {
            number: number
                .parse()
                .map_err(|e| format!("{number} is no pull request number: {e}"))?,
            kind,
            head: head.to_owned(),
            notes: parts.map(str::to_owned).collect(),
        })
    }
}

impl Told {
    /// Whether saying `now` would say nothing new.
    fn covers(&self, now: &Told) -> bool {
        self.kind == now.kind && self.head == now.head && self.knows(now)
    }

    /// Whether the agent got every note of `now`.
    fn knows(&self, now: &Told) -> bool {
        now.notes.iter().all(|n| self.notes.contains(n))
    }

    /// It, knowing the notes `other` knows.
    fn with_notes_of(self, other: &Told) -> Told {
        Told {
            notes: other.notes.clone(),
            ..self
        }
    }

    fn waits_on(&self, who: Who) -> bool {
        self.kind.is_some_and(|k| k.who() == who)
    }

    /// What is left of it once CI runs again: the notes, if there were any. Notes told on this
    /// head stay the agent's, since only a push hands them back.
    fn after_ci(&self) -> Option<Told> {
        if self.kind == Some(Kind::Notes) {
            return Some(self.clone());
        }
        (!self.notes.is_empty()).then(|| Told {
            kind: None,
            ..self.clone()
        })
    }
}

/// Something a pull request needs, with the words that say it.
#[derive(Clone)]
struct Need {
    told: Told,
    /// What for, in one line.
    words: String,
    /// More of it, a line each, such as the notes' words.
    details: Vec<String>,
    /// Where the person or the agent goes for it.
    link: String,
    /// For how many rounds more it must hold before it is said.
    hold: u32,
    /// Whether the person may still be adding to it.
    growing: bool,
}

/// Where one pull request stands in one round.
#[derive(Clone)]
enum Stand {
    /// Nothing needs anyone yet: what it waits on.
    Going(&'static str),
    Need(Need),
    /// Merged or closed: nothing will need anyone.
    Over(&'static str),
    /// Nobody could say this round.
    Unknown,
}

#[derive(Deserialize)]
struct Asked {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    repository: BTreeMap<String, Pull>,
}

/// A pull request as GitHub's GraphQL API tells it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pull {
    number: u64,
    url: String,
    state: String,
    is_draft: bool,
    mergeable: String,
    merge_state_status: String,
    review_decision: Option<String>,
    head_ref_name: String,
    head_ref_oid: String,
    latest_opinionated_reviews: Nodes<GitHubReview>,
    commits: Nodes<Commits>,
}

/// A person's newest review on GitHub.
#[derive(Deserialize)]
struct GitHubReview {
    state: String,
    commit: Option<Reviewed>,
}

#[derive(Deserialize)]
struct Reviewed {
    oid: String,
}

#[derive(Deserialize)]
struct Nodes<T> {
    nodes: Vec<T>,
}

#[derive(Deserialize)]
struct Commits {
    commit: Commit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Commit {
    status_check_rollup: Option<Rollup>,
}

#[derive(Deserialize)]
struct Rollup {
    contexts: Nodes<Context>,
}

/// One check of the head: a check run, or a commit status of an older kind of CI.
#[derive(Clone, Deserialize)]
#[serde(tag = "__typename")]
enum Context {
    #[serde(rename_all = "camelCase")]
    CheckRun {
        name: String,
        status: String,
        conclusion: Option<String>,
        started_at: Option<String>,
        completed_at: Option<String>,
        check_suite: Option<Suite>,
    },
    StatusContext {
        context: String,
        state: String,
    },
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Suite {
    workflow_run: Option<WorkflowRun>,
}

#[derive(Clone, Deserialize)]
struct WorkflowRun {
    workflow: Workflow,
}

#[derive(Clone, Deserialize)]
struct Workflow {
    name: String,
}

/// How a check came out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Came {
    Running,
    Fine,
    Failed,
    /// It waits for a person, as the proof host's review does for a look.
    Asks,
}

impl Context {
    fn name(&self) -> &str {
        match self {
            Context::CheckRun { name, .. } => name,
            Context::StatusContext { context, .. } => context,
        }
    }

    fn came(&self) -> Came {
        match self {
            Context::CheckRun {
                status, conclusion, ..
            } => match conclusion.as_deref() {
                _ if status != "COMPLETED" => Came::Running,
                Some("SUCCESS" | "NEUTRAL" | "SKIPPED") => Came::Fine,
                Some("ACTION_REQUIRED") => Came::Asks,
                _ => Came::Failed,
            },
            Context::StatusContext { state, .. } => match state.as_str() {
                "SUCCESS" => Came::Fine,
                "PENDING" | "EXPECTED" => Came::Running,
                _ => Came::Failed,
            },
        }
    }

    /// What tells a check run apart from an earlier attempt of the same one, and when it began.
    fn attempt(&self) -> ((&str, &str), &str) {
        match self {
            Context::CheckRun {
                name,
                started_at,
                check_suite,
                ..
            } => {
                let workflow = check_suite
                    .as_ref()
                    .and_then(|s| s.workflow_run.as_ref())
                    .map_or("", |r| r.workflow.name.as_str());
                (
                    (workflow, name.as_str()),
                    // One that has not begun is the newest: `~` sorts after every date.
                    started_at.as_deref().unwrap_or("~"),
                )
            }
            Context::StatusContext { context, .. } => (("", context.as_str()), ""),
        }
    }
}

impl Pull {
    /// The head's checks, each at its newest attempt.
    fn checks(&self) -> Vec<&Context> {
        let mut newest: BTreeMap<(&str, &str), &Context> = BTreeMap::new();
        let all = self
            .commits
            .nodes
            .iter()
            .filter_map(|c| c.commit.status_check_rollup.as_ref())
            .flat_map(|r| &r.contexts.nodes);
        for check in all {
            let (key, began) = check.attempt();
            if newest.get(&key).is_none_or(|old| old.attempt().1 <= began) {
                newest.insert(key, check);
            }
        }
        newest.into_values().collect()
    }

    fn told(&self, kind: Kind) -> Told {
        Told {
            number: self.number,
            kind: Some(kind),
            head: short(&self.head_ref_oid).to_owned(),
            notes: Vec::new(),
        }
    }

    /// A need the host or GitHub states as a fact.
    fn need(&self, kind: Kind, words: impl Into<String>, link: &str) -> Need {
        Need {
            told: self.told(kind),
            words: words.into(),
            details: Vec::new(),
            link: link.to_owned(),
            hold: 0,
            growing: false,
        }
    }

    /// A need read from GitHub's checks and merge state, which must hold for `hold` rounds more.
    fn seems(&self, hold: u32, kind: Kind, words: impl Into<String>) -> Stand {
        Stand::Need(Need {
            hold,
            ..self.need(kind, words, &self.url)
        })
    }

    /// Where it stands, from what GitHub says and, when it was asked, the proof host. `told` is
    /// what the agent knows of it, and a note is fresh for `gather`.
    fn stand(&self, host: Option<&Feedback>, told: Option<&Told>, gather: Duration) -> Stand {
        match self.state.as_str() {
            "MERGED" => return Stand::Over("merged"),
            "CLOSED" => return Stand::Over("closed without a merge"),
            _ => {}
        }
        // GitHub runs no pull request workflow on a conflict, so no check will ever say it.
        if self.mergeable == "CONFLICTING" {
            let words = "it conflicts with its base: rebase or merge the base in, then push";
            return Stand::Need(self.need(Kind::Conflict, words, &self.url));
        }
        // GitHub works a conflict out again whenever the base moves: until it did, it holds.
        if self.mergeable == "UNKNOWN"
            && told.is_some_and(|t| *t == self.told(Kind::Conflict).with_notes_of(t))
        {
            return Stand::Unknown;
        }
        let approved = host
            .and_then(|f| f.review.as_ref())
            .is_some_and(|r| r.state == State::Approved && r.head == self.head_ref_oid);
        if let Some((feedback, review)) = host.and_then(|f| Some((f, f.review.as_ref()?)))
            && let Some(stand) = self.reviewed(feedback, review, told, gather)
        {
            return stand;
        }
        self.on_github(approved)
    }

    /// Where it stands while the host keeps failing. GitHub shows a failed review for notes and
    /// for a weaker proof too, so while the agent was told something of this head, that holds.
    fn without_host(&self, told: Option<&Told>, gather: Duration) -> Stand {
        let head = short(&self.head_ref_oid);
        let stand = self.stand(None, told, gather);
        let failed = matches!(&stand, Stand::Need(need) if need.told.kind == Some(Kind::Fix));
        if failed && told.is_some_and(|t| t.kind.is_some() && t.head == head) {
            Stand::Unknown
        } else {
            stand
        }
    }

    /// Where the host's review says it stands; none once nothing is left to review.
    fn reviewed(
        &self,
        feedback: &Feedback,
        review: &Review,
        told: Option<&Told>,
        gather: Duration,
    ) -> Option<Stand> {
        let link = &feedback.url;
        let title = || review.title_for(Role::Write);
        if review.head != self.head_ref_oid {
            return Some(Stand::Going("waits on CI"));
        }
        if let Some(stuck) = review.stuck.as_ref().filter(|s| s.past_sweep(now())) {
            let words = format!("{}: press Check again on its page", stuck.said);
            return Some(Stand::Need(self.need(Kind::Stuck, words, link)));
        }
        Some(Stand::Need(match review.state {
            State::Ci | State::Running => return Some(Stand::Going("waits on CI")),
            State::Approved => return None,
            State::NeedsChange => self.noted(feedback, told, gather),
            State::Waits => self.need(Kind::Look, title(), link),
            State::Failed if review.weakenings_wait() => self.need(Kind::Accept, title(), link),
            State::Failed => {
                let words = format!("{}: read why, fix the cause and push", title());
                self.need(Kind::Fix, words, link)
            }
            State::Conflict => self.need(Kind::Conflict, title(), link),
            State::Cancelled => self.need(Kind::Rerun, title(), link),
        }))
    }

    /// The open notes, with their words: the agent's to settle, or once it got them all and
    /// pushed, the person's to look at again, since only a person resolves a note.
    fn noted(&self, feedback: &Feedback, told: Option<&Told>, gather: Duration) -> Need {
        let notes = &feedback.notes;
        let newest = notes.iter().map(|n| n.note.at).fold(0.0, f64::max);
        let words = format!(
            "{}: in a checkout of {}, fearlezz --notes saves the pictures with each region drawn",
            plural(notes.len(), "open note"),
            self.head_ref_name
        );
        let line = |n: &Noted| {
            let note = &n.note;
            format!(
                "{} {}{}, by {}: \"{}\"",
                note.check,
                note.picture,
                note.more(),
                note.by,
                note.words
            )
        };
        let mut need = self.need(Kind::Notes, words, &feedback.url);
        need.details = notes.iter().map(line).collect();
        need.told.notes = notes.iter().map(mark).collect();
        need.growing = now() - newest < gather.as_secs_f64();
        let pushed = told.is_some_and(|t| {
            t.knows(&need.told) && (t.kind != Some(Kind::Notes) || t.head != need.told.head)
        });
        if pushed {
            need.told.kind = Some(Kind::Again);
            need.words = format!(
                "{} from before the last push: another look, to resolve what is settled or say \
                 what is still wrong",
                plural(notes.len(), "open note")
            );
        }
        need
    }

    /// Where GitHub alone says it stands: its checks, its reviews, and whether it merges. Once
    /// the host said `approved`, its check run may still show what was before.
    fn on_github(&self, approved: bool) -> Stand {
        let mut checks = self.checks();
        if approved {
            checks.retain(|c| c.name() != REVIEW);
        }
        let named = |came: Came| -> Vec<&str> {
            checks
                .iter()
                .filter(|c| c.came() == came)
                .map(|c| c.name())
                .collect()
        };
        if named(Came::Asks).contains(&REVIEW) {
            let words = "its pictures wait for a look, on the page its Fearlezz review links";
            return Stand::Need(self.need(Kind::Look, words, &self.url));
        }
        if !named(Came::Running).is_empty() {
            return Stand::Going("waits on CI");
        }
        let mut failed = named(Came::Failed);
        failed.extend(named(Came::Asks));
        if !failed.is_empty() {
            let words = format!(
                "{} failed: read why, fix the cause and push",
                failed.join(", ")
            );
            return self.seems(HOLD, Kind::Fix, words);
        }
        if self.review_decision.as_deref() == Some("CHANGES_REQUESTED") {
            // GitHub keeps asking after a push, until the reviewer looks again.
            let of_this_head = self.latest_opinionated_reviews.nodes.iter().any(|r| {
                r.state == "CHANGES_REQUESTED"
                    && r.commit
                        .as_ref()
                        .is_some_and(|c| c.oid == self.head_ref_oid)
            });
            let (kind, words) = if of_this_head {
                (Kind::Changes, "a review on GitHub asks for changes")
            } else {
                (
                    Kind::Approve,
                    "who asked for changes on GitHub must review the push since",
                )
            };
            return Stand::Need(self.need(kind, words, &self.url));
        }
        if self.is_draft {
            let words = "everything is in, but it is a draft: mark it ready";
            return self.seems(HOLD, Kind::Draft, words);
        }
        match self.merge_state_status.as_str() {
            "CLEAN" | "HAS_HOOKS" | "UNSTABLE" => {
                // Right after a push no check may be there yet.
                let hold = if checks.is_empty() { HOLD_ODD } else { HOLD };
                self.seems(
                    hold,
                    Kind::Merge,
                    "everything is in: it waits for the merge",
                )
            }
            "BEHIND" => self.seems(
                HOLD,
                Kind::Behind,
                "it is behind its base: bring the base in, then push",
            ),
            "UNKNOWN" => Stand::Unknown,
            _ if self.review_decision.as_deref() == Some("REVIEW_REQUIRED") => self.seems(
                HOLD,
                Kind::Approve,
                "it waits for an approving review on GitHub",
            ),
            // Most often a required check that has not reported yet.
            _ => self.seems(
                HOLD_ODD,
                Kind::Blocked,
                "GitHub blocks the merge though every check is in: its page says why",
            ),
        }
    }

    /// What GitHub shows of its review: while this stays the same, so does the host's answer,
    /// since the host writes its check run on every change. None while the host has nothing to
    /// add, because CI still proves the head.
    fn review_shown(&self) -> Option<String> {
        let checks = self.checks();
        let review = checks.iter().find(|c| c.name() == REVIEW)?;
        let others_run = checks
            .iter()
            .any(|c| c.name() != REVIEW && c.came() == Came::Running);
        let Context::CheckRun {
            status,
            conclusion,
            completed_at,
            ..
        } = review
        else {
            return None;
        };
        (review.came() != Came::Running || !others_run).then(|| {
            format!(
                "{} {status} {conclusion:?} {completed_at:?}",
                self.head_ref_oid
            )
        })
    }
}

/// Seconds since the Unix epoch, as the host dates a note.
fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// A note with its words, so one written again is new, short enough for a command line.
fn mark(noted: &Noted) -> String {
    let note = &noted.note;
    sha256_hex(format!("{}\n{}", note.id, note.words))
        .chars()
        .take(8)
        .collect()
}

/// `text` on one line and without control characters: a person's or a repository's words must
/// not pass for a line of Fearlezz's own, which an agent follows.
fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

/// The proof host, as this wait asks it.
struct Host<'a> {
    url: &'a str,
    login: Login,
    /// The last answer per pull request, with what GitHub showed of the review then.
    heard: BTreeMap<u64, (String, Option<Box<Feedback>>)>,
    /// The pull requests it failed to answer about.
    failing: BTreeMap<u64, Failing>,
}

/// The proof host's failures to answer about one pull request.
struct Failing {
    /// How many in a row.
    times: u32,
    /// Why the last one.
    why: String,
    /// For how many rounds it is left alone.
    rest: u32,
}

/// What the host says of one pull request in one round.
enum Said {
    /// What waits there, or that it has nothing to add.
    Feedback(Option<Box<Feedback>>),
    /// It did not answer, and may next time.
    Nothing,
    /// It keeps failing, so GitHub alone decides.
    Down,
}

impl Host<'_> {
    /// What the host says of `pull`, asked only when GitHub shows that it may say something
    /// new, or while a person writes notes. Only an expired sign in is an error.
    fn ask(&mut self, repository: &str, pull: &Pull) -> Result<Said> {
        let Some(shown) = pull.review_shown() else {
            return Ok(Said::Feedback(None));
        };
        if let Some((before, answer)) = self.heard.get(&pull.number)
            && *before == shown
            && settled(answer.as_deref(), pull)
        {
            return Ok(Said::Feedback(answer.clone()));
        }
        if let Some(failing) = self.failing.get_mut(&pull.number)
            && failing.rest > 0
        {
            failing.rest -= 1;
            return Ok(failing.said());
        }
        let token = &self.login.token;
        let branch = &pull.head_ref_name;
        let answer = match feedback::ask(self.url, token, repository, branch, Some(HOST_SECONDS)) {
            Answer::Feedback(feedback) => Some(feedback),
            Answer::NoWork => None,
            Answer::SignedOut => bail!(
                "the sign in to the proof host expired; fix: fearlezz setup login (the developer \
                 enters its code), then start this wait again"
            ),
            Answer::Unsaid(why) => {
                let times = self.failing.get(&pull.number).map_or(0, |f| f.times) + 1;
                let rest = (1 << times.min(4)).min(BACKOFF) - 1;
                let failing = Failing { times, why, rest };
                let said = failing.said();
                self.failing.insert(pull.number, failing);
                return Ok(said);
            }
        };
        self.failing.remove(&pull.number);
        self.heard.insert(pull.number, (shown, answer.clone()));
        Ok(Said::Feedback(answer))
    }
}

impl Failing {
    fn said(&self) -> Said {
        if self.times < HOST_FAILURES {
            Said::Nothing
        } else {
            Said::Down
        }
    }
}

/// Whether the host's `answer` about `pull` holds until GitHub shows the review changed. Notes
/// may gain others, and a review that is not of this head or has not settled moves by itself.
fn settled(answer: Option<&Feedback>, pull: &Pull) -> bool {
    let Some(answer) = answer else {
        // A host without this work has nothing to add until GitHub shows otherwise.
        return true;
    };
    answer.review.as_ref().is_some_and(|review| {
        review.head == pull.head_ref_oid
            && matches!(
                review.state,
                State::Waits | State::Approved | State::Failed | State::Conflict
            )
    })
}

/// Runs `gh` with `args` in the repository; what it printed.
fn gh(git: &Git, args: &[&str]) -> Result<Vec<u8>, crate::process::Failed> {
    let mut cmd = Command::new("gh");
    cmd.args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .current_dir(&git.root);
    crate::process::read(&mut cmd, Some(GH_BUDGET))
}

/// The pull request of the branch checked out here.
fn own(git: &Git) -> Result<u64> {
    #[derive(Deserialize)]
    struct Number {
        number: u64,
    }
    let out = gh(git, &["pr", "view", "--json", "number"]).context(
        "no pull request to wait on: open one for this branch, or name some: fearlezz --wait \
         <number>",
    )?;
    let own: Number = serde_json::from_slice(&out).context("gh's answer did not read")?;
    Ok(own.number)
}

/// Every pull request of `numbers`, in one question to GitHub.
fn pulls(git: &Git, repository: &str, numbers: &[u64]) -> Result<Vec<Pull>> {
    const FIELDS: &str = "{number url state isDraft mergeable mergeStateStatus reviewDecision \
        headRefName headRefOid latestOpinionatedReviews(first:50){nodes{state commit{oid}}} commits(last:1){nodes{commit{statusCheckRollup{contexts(first:100)\
        {nodes{__typename ... on CheckRun{name status conclusion startedAt completedAt \
        checkSuite{workflowRun{workflow{name}}}} ... on StatusContext{context state}}}}}}}}";
    let (owner, name) = repository
        .split_once('/')
        .context("the repository has no owner")?;
    let each: Vec<String> = numbers
        .iter()
        .map(|n| format!("p{n}:pullRequest(number:{n}){FIELDS}"))
        .collect();
    let query = format!(
        "query=query($owner:String!,$name:String!){{repository(owner:$owner,name:$name){{{}}}}}",
        each.join(" ")
    );
    let (owner, name) = (format!("owner={owner}"), format!("name={name}"));
    let args = ["api", "graphql", "-f", &owner, "-f", &name, "-f", &query];
    let out = gh(git, &args).context("asking GitHub")?;
    let asked: Asked = serde_json::from_slice(&out).context("GitHub's answer did not read")?;
    Ok(asked.data.repository.into_values().collect())
}

/// One round's answer for one pull request.
struct Row {
    number: u64,
    url: String,
    now: Stand,
    /// For how many rounds before this one it stood the same.
    held: u32,
}

impl Row {
    /// Whether it ends the wait: it needs someone for something they were not told, it is over,
    /// or the person is no longer needed for what `told` says they are.
    fn ends(&self, told: Option<&Told>) -> bool {
        match &self.now {
            Stand::Unknown => false,
            Stand::Over(_) => true,
            Stand::Need(need) => {
                !told.is_some_and(|t| t.covers(&need.told))
                    && self.held >= need.hold
                    && !need.growing
            }
            Stand::Going(_) => told.is_some_and(|t| t.waits_on(Who::Person)) && self.held >= HOLD,
        }
    }

    /// What the agent knows of it after this round, from what it knew `before`.
    fn told(&self, before: Option<&Told>) -> Option<Told> {
        match &self.now {
            Stand::Over(_) => None,
            Stand::Need(need) if self.ends(before) => {
                let mut told = need.told.clone();
                if told.notes.is_empty() {
                    told.notes = before.map(|b| b.notes.clone()).unwrap_or_default();
                }
                Some(told)
            }
            // CI runs again, so what comes of it is news, also when it is the same again. What
            // the person was needed for first ends the wait.
            Stand::Going(_)
                if self.held >= HOLD || !before.is_some_and(|b| b.waits_on(Who::Person)) =>
            {
                before.and_then(Told::after_ci)
            }
            Stand::Need(_) | Stand::Going(_) | Stand::Unknown => before.cloned(),
        }
    }

    /// Who it is said to wait on, from what the agent knew before; none while nothing needs
    /// anyone or it is not sure yet.
    fn who(&self, told: Option<&Told>) -> Option<Who> {
        let said = match &self.now {
            Stand::Need(need) => {
                let known = told.is_some_and(|t| t.covers(&need.told));
                (known || self.ends(told)).then_some(&need.told)
            }
            // Nobody could say this round, so what was told still holds.
            Stand::Unknown => told,
            Stand::Going(_) | Stand::Over(_) => None,
        };
        said.and_then(|t| t.kind).map(Kind::who)
    }

    fn print(&self, told: Option<&Told>) {
        let number = self.number;
        match &self.now {
            Stand::Need(need) if need.growing => {
                println!(
                    "settling          #{number} a person writes notes  {}",
                    need.link
                );
            }
            Stand::Need(need) if self.who(told).is_some() => {
                let who = match need.told.kind.map(Kind::who) {
                    Some(Who::Person) => "needs the person",
                    Some(Who::Agent) | None => "needs you",
                };
                println!(
                    "{who:<17} #{number} {}  {}",
                    one_line(&need.words),
                    need.link
                );
                for line in &need.details {
                    println!("  {}", one_line(line));
                }
            }
            Stand::Need(_) => println!("settling          #{number}  {}", self.url),
            Stand::Going(on) if self.ends(told) => {
                println!(
                    "{on:<17} #{number} it no longer needs the person for now  {}",
                    self.url
                );
            }
            Stand::Going(on) => println!("{on:<17} #{number}  {}", self.url),
            Stand::Over(how) => println!("{how:<17} #{number}  {}", self.url),
            Stand::Unknown => println!("not known         #{number}  {}", self.url),
        }
    }
}

/// The last line: what to do now, then the wait to start again.
///
/// It asks of the agent only what the rows say, from what it knew `before`; `told` is what it
/// knows after them.
fn next(rows: &[Row], before: &BTreeMap<u64, Told>, told: &BTreeMap<u64, Told>) -> String {
    let open: Vec<String> = rows
        .iter()
        .filter(|r| !matches!(r.now, Stand::Over(_)))
        .map(|r| r.number.to_string())
        .collect();
    if open.is_empty() {
        return "nothing is left to wait for".to_owned();
    }
    let mut again = format!("fearlezz --wait {}", open.join(" "));
    if !told.is_empty() {
        let marks: Vec<String> = told.values().map(Told::to_string).collect();
        again = format!("{again} --told {}", marks.join(","));
    }
    let waits_on = |who: Who| {
        rows.iter()
            .any(|r| r.who(before.get(&r.number)) == Some(who))
    };
    match (waits_on(Who::Person), waits_on(Who::Agent)) {
        (true, true) => format!(
            "tell the developer what waits for them, with the links, and do what needs you; keep \
             this running in the background, as a wait on the developer: {again}"
        ),
        (true, false) => format!(
            "tell the developer what waits for them, with the links, then wait on in the \
             background, as a wait on the developer: {again}"
        ),
        (false, true) => {
            format!("do what needs you (above), then wait on in the background: {again}")
        }
        (false, false) => format!("wait on in the background: {again}"),
    }
}

/// How long a round is: [`ROUND`], or what a test asks for.
fn round() -> Result<Duration> {
    match std::env::var("FEARLEZZ_WAIT_ROUND_MS") {
        Ok(ms) => Ok(Duration::from_millis(
            ms.parse()
                .context("FEARLEZZ_WAIT_ROUND_MS is not a number of milliseconds")?,
        )),
        Err(_) => Ok(ROUND),
    }
}

/// `fearlezz --wait [numbers] [--told <marks>]`: waits on the pull requests `numbers`, or the
/// checked out branch's, reading the proof host at `host` when the CLI is signed in there.
pub(crate) fn wait(git: &Git, host: Option<&str>, numbers: &[u64], told: &[Told]) -> Result<()> {
    let repository = git
        .github_repository()
        .context("fearlezz --wait reads pull requests on GitHub, and origin is not there")?;
    let mut numbers = numbers.to_vec();
    if numbers.is_empty() {
        numbers.push(own(git)?);
    }
    numbers.sort_unstable();
    numbers.dedup();
    let login = host.and_then(|url| Some((url, feedback::login_of(url)?)));
    let signed_out = host.is_some() && login.is_none();
    let mut host = login.map(|(url, login)| Host {
        url,
        login,
        heard: BTreeMap::new(),
        failing: BTreeMap::new(),
    });
    let mut told: BTreeMap<u64, Told> = told.iter().map(|t| (t.number, t.clone())).collect();
    let round = round()?;
    let limit = round * LIMIT;
    let began = Instant::now();
    let mut stood = Stood::new();
    let mut rows: Vec<Row> = Vec::new();
    // Why GitHub gives no answer right now, and for how many rounds to leave it alone.
    let mut silent: Option<String>;
    let mut pause = 1;
    let changed = loop {
        match pulls(git, &repository, &numbers) {
            // The first answer shows the question is right; after it a failure is the network's.
            Err(e) if rows.is_empty() => return Err(e),
            Err(e) => {
                silent = Some(format!("{e:#}"));
                pause = (pause * 2).min(BACKOFF);
            }
            Ok(pulls) => {
                silent = None;
                pause = 1;
                rows.clear();
                for pull in pulls {
                    let said = match host.as_mut().filter(|_| pull.state == "OPEN") {
                        Some(host) => host.ask(&repository, &pull)?,
                        None => Said::Feedback(None),
                    };
                    let number = pull.number;
                    let now = match said {
                        Said::Feedback(feedback) => {
                            pull.stand(feedback.as_deref(), told.get(&number), round * GATHER)
                        }
                        Said::Nothing => Stand::Unknown,
                        Said::Down => pull.without_host(told.get(&number), round * GATHER),
                    };
                    let held = held(&mut stood, number, &now);
                    rows.push(Row {
                        number,
                        url: pull.url,
                        now,
                        held,
                    });
                }
                rows.sort_by_key(|r| r.number);
                if rows.iter().any(|r| r.ends(told.get(&r.number))) {
                    break true;
                }
                told = known(&rows, &told);
            }
        }
        let left = limit.saturating_sub(began.elapsed());
        if left.is_zero() {
            break false;
        }
        std::thread::sleep((round * pause).min(left));
    };
    if !changed {
        let minutes = began.elapsed().as_secs() / 60;
        println!("nothing changed in {minutes} minutes");
    }
    say(&rows, &told);
    if let Some(why) = silent {
        println!("note: GitHub's last answer is missing: {}", one_line(&why));
    }
    if let Some(failing) = host.as_ref().and_then(|h| h.failing.values().next()) {
        let why = one_line(&failing.why);
        println!("note: the proof host gave no answer ({why}), so this may miss what waits there");
    }
    if signed_out {
        println!(
            "note: not signed in to the proof host, so this is what GitHub shows; fearlezz setup \
             login adds what waits there"
        );
    }
    println!("next: {}", next(&rows, &told, &known(&rows, &told)));
    Ok(())
}

/// What each pull request needed in the round before, on which head, and for how many rounds
/// before that one already; none is nothing.
type Stood = BTreeMap<u64, (Option<(Kind, String)>, u32)>;

/// For how many rounds before this one pull request `number` stood as `now`, kept in `stood`.
/// A round that could not say changes nothing.
fn held(stood: &mut Stood, number: u64, now: &Stand) -> u32 {
    let as_now = match now {
        Stand::Need(need) => need.told.kind.map(|kind| (kind, need.told.head.clone())),
        Stand::Going(_) | Stand::Over(_) => None,
        Stand::Unknown => return 0,
    };
    let rounds = match stood.get(&number) {
        Some((before, rounds)) if *before == as_now => rounds + 1,
        _ => 0,
    };
    stood.insert(number, (as_now, rounds));
    rounds
}

/// What the agent knows of each after this round.
fn known(rows: &[Row], told: &BTreeMap<u64, Told>) -> BTreeMap<u64, Told> {
    rows.iter()
        .filter_map(|r| Some((r.number, r.told(told.get(&r.number))?)))
        .collect()
}

/// Says where every pull request stands, what ended the wait first.
fn say(rows: &[Row], told: &BTreeMap<u64, Told>) {
    let of = |row: &Row| told.get(&row.number);
    let (new, rest): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|r| r.ends(of(r)));
    for row in new.iter().chain(&rest) {
        row.print(of(row));
    }
}
