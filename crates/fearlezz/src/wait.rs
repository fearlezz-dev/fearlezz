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
            Kind::Look | Kind::Accept | Kind::Approve | Kind::Merge | Kind::Stuck => Who::Person,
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
/// `<number>.<kind>.<head>`, and for notes a short mark of each after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Told {
    number: u64,
    kind: Kind,
    head: String,
    notes: Vec<String>,
}

impl fmt::Display for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.number, self.kind.name(), self.head)?;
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
        Ok(Told {
            number: number
                .parse()
                .map_err(|_| format!("{number} is no pull request number"))?,
            kind: Kind::named(kind).map_err(|names| format!("{kind} is none of {names}"))?,
            head: head.to_owned(),
            notes: parts.map(str::to_owned).collect(),
        })
    }
}

impl Told {
    /// Whether saying `now` would say nothing new.
    fn covers(&self, now: &Told) -> bool {
        self.number == now.number
            && self.kind == now.kind
            && self.head == now.head
            && now.notes.iter().all(|n| self.notes.contains(n))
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
    /// Whether one round is enough to say it. What only GitHub's checks show is not: between
    /// two jobs everything there is green, or everything ended, for a moment.
    sure: bool,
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
    commits: Nodes<Commits>,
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
                    started_at.as_deref().unwrap_or_default(),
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
            kind,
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
            sure: true,
            growing: false,
        }
    }

    /// A need read from GitHub's checks and merge state, which must hold for two rounds.
    fn seems(&self, kind: Kind, words: impl Into<String>) -> Stand {
        Stand::Need(Need {
            sure: false,
            ..self.need(kind, words, &self.url)
        })
    }

    /// Where it stands, from what GitHub says and, when it was asked, the proof host.
    fn stand(&self, host: Option<&Feedback>, gather: Duration) -> Stand {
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
        if let Some((feedback, review)) = host.and_then(|f| Some((f, f.review.as_ref()?)))
            && let Some(stand) = self.reviewed(feedback, review, gather)
        {
            return stand;
        }
        self.on_github()
    }

    /// Where the host's review says it stands; none once nothing is left to review.
    fn reviewed(&self, feedback: &Feedback, review: &Review, gather: Duration) -> Option<Stand> {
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
            State::NeedsChange => self.noted(feedback, gather),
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

    /// The open notes, with their words.
    fn noted(&self, feedback: &Feedback, gather: Duration) -> Need {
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
                "{} {}{}, by {}: {}",
                note.check,
                note.picture,
                note.more(),
                note.by,
                note.words
            )
        };
        let mut need = self.need(Kind::Notes, words, &feedback.url);
        need.details = notes.iter().map(line).collect();
        need.told.notes = notes.iter().map(|n| mark(&n.note.id)).collect();
        need.growing = now() - newest < gather.as_secs_f64();
        need
    }

    /// Where GitHub alone says it stands: its checks, its reviews, and whether it merges.
    fn on_github(&self) -> Stand {
        let checks = self.checks();
        let named = |came: Came| -> Vec<&str> {
            checks
                .iter()
                .filter(|c| c.came() == came)
                .map(|c| c.name())
                .collect()
        };
        // The proof host's page is the check's own link; GitHub's page leads there.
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
            return self.seems(Kind::Fix, words);
        }
        if self.review_decision.as_deref() == Some("CHANGES_REQUESTED") {
            let words = "a review on GitHub asks for changes";
            return Stand::Need(self.need(Kind::Changes, words, &self.url));
        }
        if self.is_draft {
            return self.seems(
                Kind::Draft,
                "everything is in, but it is a draft: mark it ready",
            );
        }
        match self.merge_state_status.as_str() {
            "CLEAN" | "HAS_HOOKS" | "UNSTABLE" => {
                self.seems(Kind::Merge, "everything is in: it waits for the merge")
            }
            "BEHIND" => self.seems(
                Kind::Behind,
                "it is behind its base: bring the base in, then push",
            ),
            "UNKNOWN" => Stand::Unknown,
            _ if self.review_decision.as_deref() == Some("REVIEW_REQUIRED") => {
                self.seems(Kind::Approve, "it waits for an approving review on GitHub")
            }
            _ => Stand::Going("waits on GitHub: a required check has not reported"),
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
            status, conclusion, ..
        } = review
        else {
            return None;
        };
        (review.came() != Came::Running || !others_run)
            .then(|| format!("{} {status} {conclusion:?}", self.head_ref_oid))
    }
}

/// Seconds since the Unix epoch, as the host dates a note.
fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// A note's id, short enough for a command line.
fn mark(id: &str) -> String {
    sha256_hex(id).chars().take(8).collect()
}

/// The proof host, as this wait asks it.
struct Host<'a> {
    url: &'a str,
    login: Login,
    /// The last answer per pull request, with what GitHub showed of the review then.
    heard: BTreeMap<u64, (String, Option<Feedback>)>,
}

impl Host<'_> {
    /// What the host says of `pull`, asked only when GitHub shows that it may say something
    /// new, or while a person writes notes. An error is one of this round only, unless the sign
    /// in expired.
    fn ask(&mut self, repository: &str, pull: &Pull) -> Result<Result<Option<&Feedback>, String>> {
        let Some(shown) = pull.review_shown() else {
            return Ok(Ok(None));
        };
        let settled = |(before, answer): &(String, Option<Feedback>)| {
            let review = answer.as_ref().map(|f| f.review.as_ref());
            // A host without this work has nothing to add until GitHub shows otherwise.
            *before == shown
                && review.is_none_or(|review| {
                    review.is_some_and(|r| {
                        r.head == pull.head_ref_oid
                            && !matches!(r.state, State::NeedsChange | State::Ci | State::Running)
                    })
                })
        };
        if !self.heard.get(&pull.number).is_some_and(settled) {
            let token = &self.login.token;
            let branch = &pull.head_ref_name;
            let answer =
                match feedback::ask(self.url, token, repository, branch, Some(HOST_SECONDS)) {
                    Answer::Feedback(feedback) => Some(*feedback),
                    Answer::NoWork => None,
                    Answer::SignedOut => bail!(
                        "the sign in to the proof host expired; fix: fearlezz setup login (the \
                     developer enters its code), then start this wait again"
                    ),
                    Answer::Unsaid(why) => return Ok(Err(why)),
                };
            self.heard.insert(pull.number, (shown, answer));
        }
        Ok(Ok(self
            .heard
            .get(&pull.number)
            .and_then(|(_, answer)| answer.as_ref())))
    }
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
        headRefName headRefOid commits(last:1){nodes{commit{statusCheckRollup{contexts(first:100)\
        {nodes{__typename ... on CheckRun{name status conclusion startedAt \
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

/// One round's answer for one pull request, beside the round before.
struct Row {
    number: u64,
    url: String,
    now: Stand,
    before: Option<Stand>,
}

impl Row {
    /// Whether it ends the wait: it needs someone for something they were not told, it is over,
    /// or the person is no longer needed for what `told` says they are.
    fn ends(&self, told: Option<&Told>) -> bool {
        match &self.now {
            Stand::Unknown => false,
            Stand::Over(_) => true,
            Stand::Need(need) => {
                let held = matches!(&self.before, Some(Stand::Need(b))
                    if b.told.kind == need.told.kind && b.told.head == need.told.head);
                !told.is_some_and(|t| t.covers(&need.told)) && (need.sure || held) && !need.growing
            }
            Stand::Going(_) => {
                told.is_some_and(|t| t.kind.who() == Who::Person)
                    && matches!(self.before, Some(Stand::Going(_)))
            }
        }
    }

    /// What the next wait is told of it: what it needs once that was said, or what it was told
    /// before while nothing new is.
    fn told(&self, before: Option<&Told>) -> Option<Told> {
        match &self.now {
            Stand::Need(need) if self.ends(before) => Some(need.told.clone()),
            Stand::Going(_) if self.ends(before) => None,
            Stand::Over(_) => None,
            Stand::Need(_) | Stand::Going(_) | Stand::Unknown => before.cloned(),
        }
    }

    fn print(&self, told: Option<&Told>) {
        let number = self.number;
        match &self.now {
            Stand::Need(need) if need.growing => {
                println!(
                    "wait              #{number} a person is writing notes  {}",
                    need.link
                );
            }
            Stand::Need(need) => {
                let who = match need.told.kind.who() {
                    Who::Person => "needs the person",
                    Who::Agent => "needs you",
                };
                println!("{who:<17} #{number} {}  {}", need.words, need.link);
                for line in &need.details {
                    println!("  {line}");
                }
            }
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
fn next(rows: &[Row], told: &[Told]) -> String {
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
        let marks: Vec<String> = told.iter().map(Told::to_string).collect();
        again = format!("{again} --told {}", marks.join(","));
    }
    // From what is said, not from what holds: what was told before still waits on them.
    let waits_on = |who: Who| told.iter().any(|t| t.kind.who() == who);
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
    let mut host = host.and_then(|url| {
        Some(Host {
            url,
            login: feedback::login_of(url)?,
            heard: BTreeMap::new(),
        })
    });
    let of = |number: u64| told.iter().find(|t| t.number == number);
    let round = round()?;
    let began = Instant::now();
    let mut before: BTreeMap<u64, Stand> = BTreeMap::new();
    let mut rows: Vec<Row> = Vec::new();
    // Why nothing answers right now, and for how many rounds to leave it alone.
    let mut silent: Option<String> = None;
    let mut pause = 1;
    while began.elapsed() < round * LIMIT {
        let mut failed = None;
        match pulls(git, &repository, &numbers) {
            // The first answer shows the question is right; after it a failure is the network's.
            Err(e) if rows.is_empty() => return Err(e),
            Err(e) => failed = Some(format!("{e:#}")),
            Ok(pulls) => {
                rows.clear();
                for pull in pulls {
                    let said = match host.as_mut().filter(|_| pull.state == "OPEN") {
                        Some(host) => host.ask(&repository, &pull)?,
                        None => Ok(None),
                    };
                    let now = match said {
                        Ok(feedback) => pull.stand(feedback, round * GATHER),
                        Err(why) => {
                            failed = Some(why);
                            Stand::Unknown
                        }
                    };
                    rows.push(Row {
                        number: pull.number,
                        before: before.get(&pull.number).cloned(),
                        url: pull.url,
                        now,
                    });
                }
                rows.sort_by_key(|r| r.number);
                if rows.iter().any(|r| r.ends(of(r.number))) {
                    return said(&rows, told, host.is_some());
                }
                for row in &rows {
                    if !matches!(row.now, Stand::Unknown) {
                        before.insert(row.number, row.now.clone());
                    }
                }
            }
        }
        pause = if failed.is_some() {
            (pause * 2).min(BACKOFF)
        } else {
            1
        };
        silent = failed;
        std::thread::sleep(round * pause);
    }
    println!(
        "nothing changed in {} minutes",
        began.elapsed().as_secs() / 60
    );
    if let Some(why) = silent {
        println!("note: the last answer is missing: {why}");
    }
    said(&rows, told, host.is_some())
}

/// Says where every pull request stands and what to do next.
fn said(rows: &[Row], told: &[Told], signed_in: bool) -> Result<()> {
    let of = |number: u64| told.iter().find(|t| t.number == number);
    // What ended the wait first.
    let (new, rest): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|r| r.ends(of(r.number)));
    for row in new.iter().chain(&rest) {
        row.print(of(row.number));
    }
    if !signed_in {
        println!(
            "note: not signed in to the proof host, so this is what GitHub shows; fearlezz setup \
             login adds what waits there"
        );
    }
    let now: Vec<Told> = rows.iter().filter_map(|r| r.told(of(r.number))).collect();
    println!("next: {}", next(rows, &now));
    Ok(())
}
