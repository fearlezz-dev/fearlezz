//! A fake GitHub on a local port: the parts the proof host asks (the Actions OIDC keys, the app's
//! installation on a repository and its installation tokens, a repository as a token sees it, a
//! person's permission on it, the OAuth code exchange and the signed in user), kept in memory,
//! and what the app writes (check runs and pull request comments), recorded with the token that
//! wrote them, and the Actions jobs of workflow runs with the re-runs the app asks for and where their attempts stand. It checks the app's JWT with the app's public key, so a test proves the host signs
//! it as GitHub expects. It also sends webhooks, signed as GitHub signs them.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rsa::RsaPublicKey;
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::signature::Verifier as _;
use rsa::traits::PublicKeyParts as _;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

/// The GitHub App's client id, which also names it in its JWTs.
pub const CLIENT_ID: &str = "Iv1.fearlezz";
pub const CLIENT_SECRET: &str = "client-secret";
/// The newest release of Fearlezz, as its releases name it without the `v`.
pub(crate) const LATEST: &str = "1.2.3";
/// How many `owner/found-<n>` repositories there are, which only `finder` reads.
pub(crate) const FOUND: usize = 8;
/// The key id of the Actions OIDC signing key.
pub const KID: &str = "actions-key";

pub struct Repo {
    pub private: bool,
    /// The app's installation on it, if any.
    pub installation: Option<u64>,
    /// Logins with at least read access.
    pub readers: BTreeSet<String>,
    /// Logins with write access.
    pub writers: BTreeSet<String>,
    /// Logins with admin rights.
    pub admins: BTreeSet<String>,
}

/// A check run as the app wrote it, and every write to it in order.
#[derive(Clone, Debug)]
pub struct CheckRun {
    pub id: u64,
    pub repo: String,
    pub head_sha: String,
    /// Each body the app sent for it, the create first.
    pub writes: Vec<Value>,
    /// The token of each write.
    pub tokens: Vec<String>,
}

impl CheckRun {
    /// A field as the latest write that set it left it.
    pub fn field(&self, name: &str) -> Value {
        self.writes
            .iter()
            .rev()
            .find_map(|w| w.get(name).cloned())
            .unwrap_or(Value::Null)
    }

    /// `queued`, `in_progress`, or the conclusion once completed.
    pub fn state(&self) -> String {
        let latest = self.writes.last().unwrap();
        match latest.get("conclusion").and_then(Value::as_str) {
            Some(conclusion) => conclusion.to_owned(),
            None => latest["status"].as_str().unwrap_or_default().to_owned(),
        }
    }
}

/// A comment on a pull request, and every body it had: the app's, or a person's (`by`).
#[derive(Clone, Debug)]
pub struct Comment {
    pub id: u64,
    pub repo: String,
    pub issue: u64,
    pub bodies: Vec<String>,
    pub tokens: Vec<String>,
    pub(crate) by: Option<String>,
}

pub struct State {
    pub repos: BTreeMap<String, Repo>,
    /// OAuth codes and the login each signs in.
    pub codes: BTreeMap<String, String>,
    /// Person tokens and their login.
    pub tokens: BTreeMap<String, String>,
    /// The Actions OIDC keys GitHub publishes, by key id; a test can rotate one in.
    pub oidc_keys: Vec<(String, RsaPublicKey)>,
    /// Every request asked, as method, path and the login of the person token that asked (none
    /// for the app or no token), so a test can count what the host asks.
    pub asked: Vec<(String, String, Option<String>)>,
    /// The GETs answered `304 Not Modified`, by path without its query: they cost no rate limit.
    pub(crate) unchanged: Vec<String>,
    /// The login of each person token that asked, by the path it asked, so a test can count
    /// what the host asks for one person.
    pub asked_as: Vec<(String, String)>,
    pub check_runs: Vec<CheckRun>,
    pub comments: Vec<Comment>,
    /// The id the next check run or comment gets.
    pub next_id: u64,
    /// Device flow sign ins by device code: the code a person enters, and who entered it.
    pub devices: BTreeMap<String, (String, Option<String>)>,
    /// Refresh tokens of user tokens and their login; each renews once.
    pub refreshes: BTreeMap<String, String>,
    /// Logins a person renamed themselves to, and the login they first had, which keeps their
    /// user id (`user_id`).
    pub renamed: BTreeMap<String, String>,
    /// Logins a person gave up by renaming, which someone else may take: the new holder has
    /// an id of their own.
    pub retired: BTreeSet<String>,
    /// The Actions jobs of workflow runs, as GitHub lists them.
    pub jobs: Vec<ActionsJob>,
    /// Every job the app asked to run again: its repository, id and the token that asked.
    pub reruns: Vec<(String, u64, String)>,
    /// Every workflow run whose failed jobs the app asked to run again: its repository, id and
    /// the token that asked.
    pub failed_reruns: Vec<(String, u64, String)>,
    /// The installations suspended, which GitHub lists with `suspended_at` and gives no token.
    pub suspended: BTreeSet<u64>,
    /// The repositories whose check runs GitHub cannot write, and how it fails them.
    pub stalls: BTreeMap<String, Stall>,
    /// How many writes to each repository's check runs a stall failed.
    pub stalled: BTreeMap<String, usize>,
    /// What each stalled write asked for, in order: its method, path and body.
    pub(crate) stalled_writes: BTreeMap<String, Vec<String>>,
    /// Each hanging write the host gave up on, by repository: when it came and when the host
    /// closed its connection.
    pub(crate) given_up: BTreeMap<String, Vec<(Instant, Instant)>>,
    /// The answers GitHub starts but never finishes: by path without its query, or by the
    /// OAuth code a sign in trades. Their status and headers go out, their body never does,
    /// until the host gives up on it.
    pub(crate) held: BTreeSet<String>,
    /// How many held answers the host gave up on, by what held them.
    pub(crate) held_given_up: BTreeMap<String, usize>,
    /// The answers GitHub fails, by what `marks` names of their requests, and how.
    pub(crate) failing: BTreeMap<String, Failure>,
    /// The releases GitHub lists to the app, drafts among them, by repository.
    pub(crate) releases: BTreeMap<String, Vec<Value>>,
    /// The branches deleted, by repository; every other branch a test names is there.
    pub deleted: BTreeSet<(String, String)>,
    /// The pull requests merged or closed, by repository and number; every other one is open.
    pub closed: BTreeSet<(String, u64)>,
    /// What GitHub says of each pull request, by repository and number: its head, and of
    /// merging it into its base, `Some(false)` conflicts and `None` while it still computes it.
    /// One no test set merges, and names the head its webhook brought.
    pub mergeable: BTreeMap<(String, u64), (String, Option<bool>)>,
    /// The base branch of each pull request into another one than `main`.
    pub bases: BTreeMap<(String, u64), String>,
    /// The pull requests that are drafts, by repository and number; every other one is ready.
    pub drafts: BTreeSet<(String, u64)>,
    /// The pull requests the webhooks a test sent brought, by repository and number.
    pub pulls: BTreeMap<(String, u64), Pull>,
    /// Where each attempt of a workflow run stands, by repository, run and attempt. GitHub
    /// knows no other attempt, but those its jobs name (`runs`).
    pub attempts: BTreeMap<(String, u64, u32), Attempt>,
    /// Every pull request the app merged: its repository, number and what it asked.
    pub(crate) merges: Vec<(String, u64, Value)>,
    /// How GitHub answers a merge of a pull request instead of merging it, by repository and
    /// number: a status and its message.
    pub(crate) merge_answers: BTreeMap<(String, u64), (u16, String)>,
    /// The pull requests whose next merge GitHub makes but answers `502`.
    pub(crate) lost_merges: BTreeSet<(String, u64)>,
}

/// A pull request as GitHub holds it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pull {
    pub(crate) head: String,
    pub(crate) branch: String,
    pub(crate) title: String,
    /// Its description.
    pub(crate) body: Option<String>,
    pub(crate) url: Option<String>,
    pub(crate) user: Option<String>,
    /// The repository its head is from: a fork's for a pull request from one.
    pub(crate) from: String,
}

/// An attempt of a workflow run as GitHub holds it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Attempt {
    pub(crate) status: String,
    pub(crate) conclusion: Option<String>,
    pub(crate) head: String,
    pub(crate) branch: String,
    /// The workflow file.
    pub(crate) path: String,
    /// What started it.
    pub(crate) event: String,
    /// The repository its commit is from.
    pub(crate) from: String,
}

/// How GitHub fails to write a repository's check runs.
#[derive(Clone, Copy, Debug)]
pub enum Stall {
    /// It answers nothing until the host gives up and closes the connection, or until the stall
    /// is lifted or changed, when it drops the connection.
    Hang,
    /// It answers `500` at once, asking to be tried again in a second (`Retry-After`).
    Fail,
    /// It makes the write, then answers `500` as if it had not: the answer is lost.
    Lose,
    /// It refuses the write with `422`, as it does one that is wrong.
    Refuse,
}

/// What `fail` named, failing until dropped.
#[must_use = "GitHub answers again once this is dropped"]
pub(crate) struct Failing<'a> {
    github: &'a FakeGitHub,
    what: String,
}

impl Drop for Failing<'_> {
    fn drop(&mut self) {
        self.github.finish(&self.what);
    }
}

/// How GitHub fails an answer without saying anything of what was asked.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Failure {
    /// It fails itself: `502`.
    Down,
    /// It limits the rate: `403` with no calls left until a reset a minute on.
    Limited,
    /// It answers `200` with an empty object, which says nothing of what was asked.
    Empty,
    /// It limits the rate as its secondary limit does: `403` with only a message saying so.
    Secondary,
    /// It refuses the host's own client credentials, as it does a host set up wrong: an OAuth
    /// `error` that says nothing of the person.
    Unconfigured,
    /// It refuses the person's token on the repository for good, as an organization that asks
    /// for its own sign in does: `403` that is no rate limit.
    Refused,
}

/// An Actions job of a workflow run.
#[derive(Clone, Debug, Default)]
pub struct ActionsJob {
    pub repo: String,
    pub run: u64,
    pub attempt: u32,
    pub id: u64,
    pub name: String,
    /// The runner that took it; none while it is queued.
    pub runner: Option<String>,
    /// queued, waiting, in_progress or completed.
    pub status: String,
    pub conclusion: Option<String>,
    pub head: String,
    pub branch: String,
    pub url: Option<String>,
}

pub struct FakeGitHub {
    pub url: String,
    state: Arc<Mutex<State>>,
}

struct Keys {
    app: RsaPublicKey,
}

impl FakeGitHub {
    pub fn start(oidc: RsaPublicKey, app: RsaPublicKey) -> FakeGitHub {
        let set = |logins: &[&str]| logins.iter().map(|l| (*l).to_owned()).collect();
        let repo = |private: bool, installation: Option<u64>, readers: &[&str]| Repo {
            private,
            installation,
            readers: set(readers),
            writers: set(&[]),
            admins: set(&[]),
        };
        // Who reviews: a writer gives verdicts, an admin accepts weakenings too.
        let reviewed = |private: bool, installation: u64| Repo {
            private,
            installation: Some(installation),
            readers: set(&["reader", "writer", "admin"]),
            writers: set(&["writer", "admin"]),
            admins: set(&["admin"]),
        };
        // The home page's repository tests: eight private repositories only `finder` reads,
        // which no other test touches, so a test can count what the host asks about them.
        let found = (0..FOUND).map(|i| {
            (
                format!("owner/found-{i}"),
                repo(true, Some(31), &["finder"]),
            )
        });
        let state = State {
            repos: found
                .chain([
                    ("owner/repo".to_owned(), repo(false, Some(1), &["reader"])),
                    ("owner/secret".to_owned(), repo(true, Some(2), &["reader"])),
                    ("owner/bare".to_owned(), repo(false, None, &[])),
                    ("other/repo".to_owned(), repo(false, Some(3), &[])),
                    // Only the caching tests view these, so they can count what the host asks.
                    ("owner/cached".to_owned(), repo(true, Some(4), &["reader"])),
                    ("owner/open".to_owned(), repo(false, Some(5), &[])),
                    // The review tests: verdicts, accepts, the check run and the comment.
                    ("owner/review".to_owned(), reviewed(false, 6)),
                    // Early yeses: who gives them, one person for each way to lose what it needs.
                    (
                        "owner/early".to_owned(),
                        Repo {
                            writers: set(&[
                                "writer",
                                "early-counted",
                                "early-fresh",
                                "early-leaver",
                                "early-mover",
                                "early-silent",
                            ]),
                            ..reviewed(false, 23)
                        },
                    ),
                    // Private, so a share link is the only way in without a sign in.
                    ("owner/shared".to_owned(), reviewed(true, 8)),
                    // The repository page, private so it needs a reader.
                    ("owner/listing".to_owned(), reviewed(true, 9)),
                    // Pull requests from forks, whose workflows someone has to start.
                    ("owner/starts".to_owned(), reviewed(true, 44)),
                    ("owner/unstarted".to_owned(), reviewed(true, 44)),
                    ("owner/unheard".to_owned(), reviewed(true, 44)),
                    ("owner/untold".to_owned(), reviewed(true, 44)),
                    ("owner/siblings".to_owned(), reviewed(true, 44)),
                    ("owner/backlog".to_owned(), reviewed(true, 44)),
                    ("owner/turns".to_owned(), reviewed(true, 44)),
                    ("owner/overlap".to_owned(), reviewed(true, 44)),
                    ("owner/many".to_owned(), reviewed(true, 44)),
                    // A repository's proof health: only its own test writes runs to it.
                    ("owner/health".to_owned(), reviewed(true, 19)),
                    // A private repository whose live pages end with their access: each person
                    // loses it in their own way.
                    (
                        "owner/watched".to_owned(),
                        repo(true, Some(10), &["watcher", "leaver"]),
                    ),
                    // Who may do what, one viewer kind at a time; each `lapsed-*` loses their token.
                    (
                        "owner/policy".to_owned(),
                        Repo {
                            private: true,
                            installation: Some(12),
                            readers: set(&[
                                "reader",
                                "writer",
                                "admin",
                                "lapsed-read",
                                "lapsed-say",
                                "lapsed-notes",
                            ]),
                            writers: set(&["writer", "admin"]),
                            admins: set(&["admin"]),
                        },
                    ),
                    // The app is installed but no proof ever reaches the host: it does not prove
                    // with Fearlezz.
                    ("owner/plain".to_owned(), reviewed(false, 15)),
                    // Its first proof arrives after its pull request closed and opened again.
                    ("owner/fresh".to_owned(), reviewed(false, 16)),
                    // Its check runs fail or hang when a test says so.
                    ("owner/stalled".to_owned(), reviewed(false, 11)),
                    // The outbox tests: GitHub loses the answers of one's writes, refuses the
                    // other's.
                    ("owner/lost".to_owned(), reviewed(false, 17)),
                    ("owner/refused".to_owned(), reviewed(false, 18)),
                    // A repository whose installation is suspended, then given back.
                    ("owner/suspended".to_owned(), reviewed(false, 20)),
                    // Showcase pictures: public with an admin who accepts weakenings, private with the
                    // app so they are served all the same, and private without it so they are not.
                    ("owner/showcase".to_owned(), reviewed(false, 13)),
                    // Whose default branch only the test of an accepted weakening pushes to.
                    ("owner/accepted-showcase".to_owned(), reviewed(false, 59)),
                    ("owner/unseen".to_owned(), repo(true, Some(14), &[])),
                    // Whose releases the tests of them read, which no other test touches.
                    ("owner/releases".to_owned(), reviewed(true, 50)),
                    ("owner/many-releases".to_owned(), reviewed(false, 51)),
                    ("owner/private-releases".to_owned(), reviewed(true, 52)),
                    ("owner/no-releases".to_owned(), reviewed(false, 53)),
                    ("owner/drafted-releases".to_owned(), reviewed(false, 54)),
                    ("owner/kept-releases".to_owned(), reviewed(false, 55)),
                    ("owner/only-drafts".to_owned(), reviewed(false, 56)),
                    ("owner/full-releases".to_owned(), reviewed(false, 57)),
                    // With more works than its page lists, which no other test touches.
                    ("owner/busy".to_owned(), reviewed(false, 58)),
                    ("owner/hidden".to_owned(), repo(true, None, &[])),
                    // The home page's GitHub calls: only `quick` reads it, and no other test
                    // touches it, so a test can count every call about it.
                    ("owner/quick".to_owned(), repo(true, Some(32), &["quick"])),
                    // The app is removed from it while the tests run.
                    ("owner/leaving".to_owned(), repo(false, Some(33), &[])),
                    // Its installation is suspended while the tests run.
                    ("owner/paused".to_owned(), repo(false, Some(34), &[])),
                    // The app is removed from it while the tests run, and its webhook says so.
                    ("owner/removed".to_owned(), repo(false, Some(35), &[])),
                    // Its installation stays while others are removed and suspended.
                    ("owner/staying".to_owned(), repo(false, Some(36), &[])),
                    // GitHub starts its answers about it and never finishes them while a test
                    // holds them: only `reader` reads it.
                    (
                        "owner/unfinished".to_owned(),
                        repo(true, Some(39), &["reader"]),
                    ),
                    // Public with the app, which GitHub fails to tell about while a test says so;
                    // `faltering` writes it.
                    (
                        "owner/unsure".to_owned(),
                        Repo {
                            private: false,
                            installation: Some(40),
                            readers: set(&["faltering"]),
                            writers: set(&["faltering"]),
                            admins: set(&[]),
                        },
                    ),
                    // GitHub fails to say what `wavering`, who writes it, may do while a test says
                    // so.
                    (
                        "owner/wavering".to_owned(),
                        Repo {
                            private: true,
                            installation: Some(41),
                            readers: set(&["wavering"]),
                            writers: set(&["wavering"]),
                            admins: set(&[]),
                        },
                    ),
                    // GitHub fails to say whether `doubter`, who alone reads it, may.
                    (
                        "owner/doubted".to_owned(),
                        repo(true, Some(43), &["doubter"]),
                    ),
                    // The notification tests: people of its own, so no other test's work tells them.
                    (
                        "owner/pushes".to_owned(),
                        Repo {
                            private: false,
                            installation: Some(42),
                            readers: set(&[
                                "push-reader",
                                "push-author",
                                "push-silent",
                                "push-again",
                                "push-left",
                                "push-mate",
                                "push-admin",
                            ]),
                            writers: set(&[
                                "push-author",
                                "push-silent",
                                "push-again",
                                "push-left",
                                "push-mate",
                                "push-admin",
                            ]),
                            admins: set(&["push-admin"]),
                        },
                    ),
                    // The settings tests: `sharer` writes it, makes a share, and loses it.
                    (
                        "owner/settled".to_owned(),
                        Repo {
                            private: true,
                            installation: Some(21),
                            readers: set(&["sharer", "mover"]),
                            writers: set(&["sharer", "mover"]),
                            admins: set(&[]),
                        },
                    ),
                    // The local run tests: each CLI test signs in as a login of its own.
                    (
                        "owner/local".to_owned(),
                        Repo {
                            private: false,
                            installation: Some(7),
                            readers: set(&["reader", "writer", "dev", "refresher", "faltering"]),
                            writers: set(&["writer", "dev", "refresher", "faltering"]),
                            admins: set(&[]),
                        },
                    ),
                ])
                .collect(),
            codes: BTreeMap::from([
                ("reader-code".to_owned(), "reader".to_owned()),
                // Its trade is held unfinished by the test of answers GitHub never finishes.
                ("unfinished-code".to_owned(), "reader".to_owned()),
                // Signs in while GitHub fails to answer, by the test of GitHub failing.
                ("unsteady-code".to_owned(), "unsteady".to_owned()),
                ("wavering-code".to_owned(), "wavering".to_owned()),
                ("stranger-code".to_owned(), "stranger".to_owned()),
                ("writer-code".to_owned(), "writer".to_owned()),
                ("admin-code".to_owned(), "admin".to_owned()),
                ("watcher-code".to_owned(), "watcher".to_owned()),
                ("leaver-code".to_owned(), "leaver".to_owned()),
                ("lapsed-read-code".to_owned(), "lapsed-read".to_owned()),
                ("lapsed-say-code".to_owned(), "lapsed-say".to_owned()),
                ("lapsed-notes-code".to_owned(), "lapsed-notes".to_owned()),
                ("finder-code".to_owned(), "finder".to_owned()),
                ("quick-code".to_owned(), "quick".to_owned()),
                // Signs in alone: its test counts what the host asks GitHub with its token.
                ("elder-code".to_owned(), "elder".to_owned()),
                // The settings tests: each signs in as a login of its own.
                ("settler-code".to_owned(), "settler".to_owned()),
                ("bystander-code".to_owned(), "bystander".to_owned()),
                ("sharer-code".to_owned(), "sharer".to_owned()),
                ("mover-code".to_owned(), "mover".to_owned()),
                ("keeper-code".to_owned(), "keeper".to_owned()),
                ("nosy-code".to_owned(), "nosy".to_owned()),
            ]),
            tokens: BTreeMap::new(),
            oidc_keys: vec![(KID.to_owned(), oidc)],
            asked: Vec::new(),
            unchanged: Vec::new(),
            asked_as: Vec::new(),
            check_runs: Vec::new(),
            comments: Vec::new(),
            next_id: 1000,
            devices: BTreeMap::new(),
            refreshes: BTreeMap::new(),
            renamed: BTreeMap::new(),
            retired: BTreeSet::new(),
            jobs: Vec::new(),
            deleted: BTreeSet::new(),
            closed: BTreeSet::new(),
            reruns: Vec::new(),
            failed_reruns: Vec::new(),
            stalls: BTreeMap::new(),
            stalled: BTreeMap::new(),
            stalled_writes: BTreeMap::new(),
            given_up: BTreeMap::new(),
            held: BTreeSet::new(),
            held_given_up: BTreeMap::new(),
            failing: BTreeMap::new(),
            releases: BTreeMap::new(),
            suspended: BTreeSet::new(),
            mergeable: BTreeMap::new(),
            bases: BTreeMap::new(),
            drafts: BTreeSet::new(),
            pulls: BTreeMap::new(),
            attempts: BTreeMap::new(),
            merges: Vec::new(),
            merge_answers: BTreeMap::new(),
            lost_merges: BTreeSet::new(),
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(state));
        let keys = Arc::new(Keys { app });
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = Arc::clone(&shared);
                let keys = Arc::clone(&keys);
                std::thread::spawn(move || serve(stream, &state, &keys));
            }
        });
        FakeGitHub { url, state }
    }

    /// How many times the host asked for `path` with the token of `login`.
    pub(crate) fn asked_as(&self, login: &str, path: &str) -> usize {
        let state = self.state.lock().unwrap();
        state
            .asked_as
            .iter()
            .filter(|(l, p)| l == login && p == path)
            .count()
    }

    /// How many times the host asked for this method and path.
    pub fn asked(&self, method: &str, path: &str) -> usize {
        let state = self.state.lock().unwrap();
        state
            .asked
            .iter()
            .filter(|(m, p, _)| m == method && p == path)
            .count()
    }

    /// How many times the host asked for this method and path as the app, with no token, or
    /// with the token of `viewer`; never with another person's, which other tests' pages (a
    /// home page finding the repositories its person reads) send on their own.
    pub(crate) fn asked_for(&self, method: &str, path: &str, viewer: Option<&str>) -> usize {
        let state = self.state.lock().unwrap();
        state
            .asked
            .iter()
            .filter(|(m, p, by)| m == method && p == path && ours(by.as_deref(), viewer))
            .count()
    }

    /// How many GETs of `path` GitHub answered `304 Not Modified`, as an `If-None-Match` asked.
    pub(crate) fn unchanged(&self, path: &str) -> usize {
        let state = self.state.lock().unwrap();
        state.unchanged.iter().filter(|p| *p == path).count()
    }

    /// Gives the app's suspended installation on `repo` back.
    pub(crate) fn unsuspend(&self, repo: &str) {
        let mut state = self.state.lock().unwrap();
        if let Some(id) = state.repos[repo].installation {
            state.suspended.remove(&id);
        }
    }

    /// The check runs the app wrote on a repository for a commit, oldest first.
    pub fn check_runs(&self, repo: &str, head_sha: &str) -> Vec<CheckRun> {
        let state = self.state.lock().unwrap();
        state
            .check_runs
            .iter()
            .filter(|c| c.repo == repo && c.head_sha == head_sha)
            .cloned()
            .collect()
    }

    /// The comments the app wrote on a pull request, oldest first.
    pub fn comments(&self, repo: &str, issue: u64) -> Vec<Comment> {
        self.all_comments(repo, issue)
            .into_iter()
            .filter(|c| c.by.is_none())
            .collect()
    }

    /// Every comment on a pull request, the app's and people's, oldest first.
    pub(crate) fn all_comments(&self, repo: &str, issue: u64) -> Vec<Comment> {
        let state = self.state.lock().unwrap();
        state
            .comments
            .iter()
            .filter(|c| c.repo == repo && c.issue == issue)
            .cloned()
            .collect()
    }

    /// `login` comments `body` on pull request `issue` of `repo`.
    pub(crate) fn commented(&self, repo: &str, issue: u64, login: &str, body: &str) {
        let mut state = self.state.lock().unwrap();
        state.next_id += 1;
        let id = state.next_id;
        state.comments.push(Comment {
            id,
            repo: repo.to_owned(),
            issue,
            bodies: vec![body.to_owned()],
            tokens: Vec::new(),
            by: Some(login.to_owned()),
        });
    }

    /// A person enters `user_code` on GitHub's device page and approves the app, signed in as
    /// `login`.
    pub fn approve(&self, user_code: &str, login: &str) {
        let mut state = self.state.lock().unwrap();
        let device = state
            .devices
            .values_mut()
            .find(|(code, _)| code == user_code)
            .unwrap_or_else(|| panic!("no device flow shows {user_code}"));
        device.1 = Some(login.to_owned());
    }

    /// The person signed in as `old` renames their GitHub account to `new`: their tokens and
    /// sign in code now name `new`, and their user id stays.
    pub(crate) fn rename(&self, old: &str, new: &str) {
        let mut state = self.state.lock().unwrap();
        let first = state
            .renamed
            .get(old)
            .cloned()
            .unwrap_or_else(|| old.to_owned());
        state.renamed.insert(new.to_owned(), first);
        state.retired.insert(old.to_owned());
        let state = &mut *state;
        for login in state.tokens.values_mut().chain(state.codes.values_mut()) {
            if login == old {
                new.clone_into(login);
            }
        }
    }

    /// Every user token `login` got through the device flow or a refresh expires, as GitHub's
    /// do after eight hours; their refresh tokens still renew them.
    pub fn expire(&self, login: &str) {
        let mut state = self.state.lock().unwrap();
        let prefix = format!("person-{login}-");
        state.tokens.retain(|token, _| !token.starts_with(&prefix));
    }

    /// Job `id` named `name` of the first attempt of workflow run `run`, which `runner` took,
    /// ended with `conclusion`.
    pub fn job_ended(
        &self,
        repo: &str,
        run: u64,
        id: u64,
        name: &str,
        runner: &str,
        conclusion: &str,
    ) {
        let mut state = self.state.lock().unwrap();
        let job = ActionsJob {
            repo: repo.to_owned(),
            run,
            attempt: 1,
            id,
            name: name.to_owned(),
            runner: Some(runner.to_owned()),
            status: "completed".to_owned(),
            conclusion: Some(conclusion.to_owned()),
            ..ActionsJob::default()
        };
        keep_job(&mut state, job);
    }

    /// GitHub's state moves as the webhook of `event` with `payload` says it did, as GitHub
    /// changes it before it sends the webhook: a pull request's head and whether it is open, an
    /// attempt of a workflow run, a job.
    pub(crate) fn saw(&self, event: &str, payload: &Value) {
        let mut state = self.state.lock().unwrap();
        let repo = payload["repository"]["full_name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        match event {
            "pull_request" => {
                let pull = &payload["pull_request"];
                let number = pull["number"].as_u64().unwrap_or_default();
                let key = (repo, number);
                match payload["action"].as_str() {
                    Some("closed") => {
                        state.closed.insert(key.clone());
                    }
                    Some("opened" | "reopened") => {
                        state.closed.remove(&key);
                    }
                    _ => {}
                }
                // A new head is computed afresh.
                let head = text(&pull["head"]["sha"]);
                if state.mergeable.get(&key).is_some_and(|(h, _)| *h != head) {
                    state.mergeable.remove(&key);
                }
                state.pulls.insert(
                    key,
                    Pull {
                        head: text(&pull["head"]["sha"]),
                        branch: text(&pull["head"]["ref"]),
                        title: text(&pull["title"]),
                        body: pull["body"].as_str().map(str::to_owned),
                        url: pull["html_url"].as_str().map(str::to_owned),
                        user: pull["user"]["login"].as_str().map(str::to_owned),
                        from: text(&pull["head"]["repo"]["full_name"]),
                    },
                );
            }
            "workflow_run" => {
                let run = &payload["workflow_run"];
                let key = (
                    repo,
                    run["id"].as_u64().unwrap_or_default(),
                    u32::try_from(run["run_attempt"].as_u64().unwrap_or(1)).unwrap_or(1),
                );
                state.attempts.insert(
                    key,
                    Attempt {
                        status: text(&run["status"]),
                        conclusion: run["conclusion"].as_str().map(str::to_owned),
                        head: text(&run["head_sha"]),
                        branch: text(&run["head_branch"]),
                        path: text(&run["path"]),
                        event: text(&run["event"]),
                        from: text(&run["head_repository"]["full_name"]),
                    },
                );
            }
            "workflow_job" => {
                let job = &payload["workflow_job"];
                let job = ActionsJob {
                    repo,
                    run: job["run_id"].as_u64().unwrap_or_default(),
                    attempt: u32::try_from(job["run_attempt"].as_u64().unwrap_or(1)).unwrap_or(1),
                    id: job["id"].as_u64().unwrap_or_default(),
                    name: text(&job["name"]),
                    runner: job["runner_name"].as_str().map(str::to_owned),
                    status: text(&job["status"]),
                    conclusion: job["conclusion"].as_str().map(str::to_owned),
                    head: text(&job["head_sha"]),
                    branch: text(&job["head_branch"]),
                    url: job["html_url"].as_str().map(str::to_owned),
                };
                keep_job(&mut state, job);
            }
            _ => {}
        }
    }

    /// Pull request `number` of `repo`, of branch `branch`, is at `head`, as CI proves it.
    pub(crate) fn proving(&self, repo: &str, number: u64, branch: &str, head: &str) {
        let mut state = self.state.lock().unwrap();
        let key = (repo.to_owned(), number);
        if state.mergeable.get(&key).is_some_and(|(h, _)| h != head) {
            state.mergeable.remove(&key);
        }
        let pull = state.pulls.entry(key).or_insert_with(|| Pull {
            title: format!("Pull request {number}"),
            from: repo.to_owned(),
            ..Pull::default()
        });
        head.clone_into(&mut pull.head);
        branch.clone_into(&mut pull.branch);
    }

    /// What the app asked to merge pull request `number` of `repo`, each merge GitHub made.
    pub(crate) fn merges(&self, repo: &str, number: u64) -> Vec<Value> {
        let state = self.state.lock().unwrap();
        state
            .merges
            .iter()
            .filter(|(r, n, _)| r == repo && *n == number)
            .map(|(_, _, asked)| asked.clone())
            .collect()
    }

    /// GitHub answers a merge of pull request `number` of `repo` with `status` and `message`
    /// instead of merging it, until `merges_again`.
    pub(crate) fn refuse_merge(&self, repo: &str, number: u64, status: u16, message: &str) {
        let mut state = self.state.lock().unwrap();
        state
            .merge_answers
            .insert((repo.to_owned(), number), (status, message.to_owned()));
    }

    /// GitHub makes the next merge of pull request `number` of `repo`, but its answer is lost.
    pub(crate) fn lose_merge(&self, repo: &str, number: u64) {
        let mut state = self.state.lock().unwrap();
        state.lost_merges.insert((repo.to_owned(), number));
    }

    /// GitHub merges pull request `number` of `repo` again when asked.
    pub(crate) fn merges_again(&self, repo: &str, number: u64) {
        let mut state = self.state.lock().unwrap();
        state.merge_answers.remove(&(repo.to_owned(), number));
    }

    /// Job `id` of `repo` stands at `status` (ending with `conclusion` once completed), while no
    /// webhook said so.
    pub(crate) fn job_moved(&self, repo: &str, id: u64, status: &str, conclusion: Option<&str>) {
        let mut state = self.state.lock().unwrap();
        let job = state
            .jobs
            .iter_mut()
            .find(|j| j.repo == repo && j.id == id)
            .unwrap_or_else(|| panic!("GitHub knows no job {id} of {repo}"));
        status.clone_into(&mut job.status);
        job.conclusion = conclusion.map(str::to_owned);
    }

    /// GitHub no longer takes the person token `token`, as when its person revokes it.
    pub(crate) fn forget(&self, token: &str) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.tokens.remove(token);
    }

    /// The branch `branch` of `repo` is deleted.
    pub(crate) fn delete_branch(&self, repo: &str, branch: &str) {
        let mut state = self.state.lock().unwrap();
        state.deleted.insert((repo.to_owned(), branch.to_owned()));
    }

    /// The branch `branch` of `repo` is pushed again after it was deleted.
    pub(crate) fn push_branch(&self, repo: &str, branch: &str) {
        let mut state = self.state.lock().unwrap();
        state.deleted.remove(&(repo.to_owned(), branch.to_owned()));
    }

    /// Pull request `number` of `repo` merged or closed, while no webhook said so.
    pub(crate) fn close_pull(&self, repo: &str, number: u64) {
        let mut state = self.state.lock().unwrap();
        state.closed.insert((repo.to_owned(), number));
    }

    /// The app is removed from `repo`.
    pub(crate) fn uninstall(&self, repo: &str) {
        let mut state = self.state.lock().unwrap();
        state.repos.get_mut(repo).unwrap().installation = None;
    }

    /// The app's installation on `repo` is suspended: GitHub lists it as suspended and refuses
    /// its tokens until `unsuspend`.
    pub(crate) fn suspend(&self, repo: &str) {
        let mut state = self.state.lock().unwrap();
        let id = state.repos[repo].installation.unwrap();
        state.suspended.insert(id);
    }

    /// The requests the host made about `repo`, in order, each as its method and path: as the
    /// app, with no token, or with the token of `viewer` (as `asked_for` counts them).
    pub(crate) fn asked_about(&self, repo: &str, viewer: Option<&str>) -> Vec<String> {
        let state = self.state.lock().unwrap();
        let prefix = format!("/repos/{repo}");
        state
            .asked
            .iter()
            .filter(|(_, p, by)| {
                (*p == prefix || p.starts_with(&format!("{prefix}/")))
                    && ours(by.as_deref(), viewer)
            })
            .map(|(m, p, _)| format!("{m} {p}"))
            .collect()
    }

    /// `login` may no longer read `repo`, nor write it.
    pub fn stop_reading(&self, repo: &str, login: &str) {
        let mut state = self.state.lock().unwrap();
        let repo = state.repos.get_mut(repo).unwrap();
        repo.readers.remove(login);
        repo.writers.remove(login);
        repo.admins.remove(login);
    }

    /// Someone new signs in under `login`, a login another person gave up by renaming: the
    /// code `code` signs them in.
    pub(crate) fn take_login(&self, code: &str, login: &str) {
        let mut state = self.state.lock().unwrap();
        state.codes.insert(code.to_owned(), login.to_owned());
    }

    /// The jobs of workflow run `run` of `repo` the app asked to run again, in order, each with
    /// the token that asked.
    pub fn reruns(&self, repo: &str, run: u64) -> Vec<(u64, String)> {
        let state = self.state.lock().unwrap();
        state
            .reruns
            .iter()
            .filter(|(r, id, _)| {
                r == repo && state.jobs.iter().any(|j| j.id == *id && j.run == run)
            })
            .map(|(_, id, token)| (*id, token.clone()))
            .collect()
    }

    /// The workflow runs of `repo` whose failed jobs the app asked to run again, in order, each
    /// with the token that asked.
    pub(crate) fn failed_reruns(&self, repo: &str) -> Vec<(u64, String)> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state
            .failed_reruns
            .iter()
            .filter(|(r, _, _)| r == repo)
            .map(|(_, run, token)| (*run, token.clone()))
            .collect()
    }

    /// GitHub fails every write to `repo`'s check runs as `stall` says, or writes them again.
    pub fn stall(&self, repo: &str, stall: Option<Stall>) {
        let mut state = self.state.lock().unwrap();
        match stall {
            Some(stall) => state.stalls.insert(repo.to_owned(), stall),
            None => state.stalls.remove(repo),
        };
    }

    /// The writes to `repo`'s check runs a stall failed so far: method, path and body.
    pub(crate) fn stalled_writes(&self, repo: &str) -> Vec<String> {
        let state = self.state.lock().unwrap();
        state.stalled_writes.get(repo).cloned().unwrap_or_default()
    }

    /// The hanging writes to `repo`'s check runs the host gave up on so far: when each came and
    /// when the host closed its connection.
    pub(crate) fn given_up(&self, repo: &str) -> Vec<(Instant, Instant)> {
        let state = self.state.lock().unwrap();
        state.given_up.get(repo).cloned().unwrap_or_default()
    }

    /// What GitHub lists as the releases of `repo` from now on.
    pub(crate) fn set_releases(&self, repo: &str, releases: Vec<Value>) {
        let mut state = self.state.lock().unwrap();
        state.releases.insert(repo.to_owned(), releases);
    }

    /// GitHub starts each answer `what` names (see `marks`) and never sends its body, until `finish`.
    pub(crate) fn hold(&self, what: &str) {
        let mut state = self.state.lock().unwrap();
        state.held.insert(what.to_owned());
    }

    /// GitHub answers what `hold` or `fail` named in full again.
    pub(crate) fn finish(&self, what: &str) {
        let mut state = self.state.lock().unwrap();
        state.held.remove(what);
        state.failing.remove(what);
    }

    /// GitHub fails each answer `what` names (see `marks`) as `how` says, until the answer
    /// is dropped: a test that panics first never leaves it failing for the others.
    pub(crate) fn fail(&self, what: &str, how: Failure) -> Failing<'_> {
        let mut state = self.state.lock().unwrap();
        state.failing.insert(what.to_owned(), how);
        Failing {
            github: self,
            what: what.to_owned(),
        }
    }

    /// How many answers `hold` held for `what` the host gave up on so far.
    pub(crate) fn held_given_up(&self, what: &str) -> usize {
        let state = self.state.lock().unwrap();
        state.held_given_up.get(what).copied().unwrap_or_default()
    }

    /// How many writes to `repo`'s check runs a stall failed so far.
    pub(crate) fn stalled(&self, repo: &str) -> usize {
        let state = self.state.lock().unwrap();
        state.stalled.get(repo).copied().unwrap_or_default()
    }

    /// Pull request `number` of `repo` is at `head`, and GitHub says of merging it into its
    /// base what `mergeable` says: `Some(false)` conflicts, `None` while it computes it.
    pub(crate) fn mergeable(&self, repo: &str, number: u64, head: &str, mergeable: Option<bool>) {
        let mut state = self.state.lock().unwrap();
        state
            .mergeable
            .insert((repo.to_owned(), number), (head.to_owned(), mergeable));
    }

    /// Pull request `number` of `repo` is a draft, or ready for review, while no webhook said so.
    pub(crate) fn draft(&self, repo: &str, number: u64, draft: bool) {
        let mut state = self.state.lock().unwrap();
        let key = (repo.to_owned(), number);
        if draft {
            state.drafts.insert(key);
        } else {
            state.drafts.remove(&key);
        }
    }

    /// Pull request `number` of `repo` goes into `base` instead of `main`.
    pub(crate) fn goes_into(&self, repo: &str, number: u64, base: &str) {
        let mut state = self.state.lock().unwrap();
        state
            .bases
            .insert((repo.to_owned(), number), base.to_owned());
    }

    /// Says attempt `attempt` of workflow run `run` on `repo` stands at `status`, with its
    /// `conclusion` once completed, while no webhook said so.
    pub(crate) fn attempt(
        &self,
        (repo, run, attempt): (&str, u64, u32),
        status: &str,
        conclusion: Option<&str>,
    ) {
        let mut state = self.state.lock().unwrap();
        let kept = state
            .attempts
            .entry((repo.to_owned(), run, attempt))
            .or_default();
        status.clone_into(&mut kept.status);
        kept.conclusion = conclusion.map(str::to_owned);
    }

    /// Publishes another Actions OIDC key, as GitHub does when it rotates them.
    pub fn publish(&self, kid: &str, key: RsaPublicKey) {
        let mut state = self.state.lock().unwrap();
        state.oidc_keys.push((kid.to_owned(), key));
    }
}

/// Whether a request asked with the token of `by` (none for the app or no token) is one a test
/// whose viewer is `viewer` caused: never one with another person's token.
fn ours(by: Option<&str>, viewer: Option<&str>) -> bool {
    by.is_none() || by == viewer
}

/// Holds a write to `repo`'s check runs unanswered until the host closes its connection, which
/// it does once it gives up on it (kept in `given_up`), or until the stall on `repo` is lifted or
/// changed.
fn hang(mut stream: TcpStream, state: &Mutex<State>, repo: &str) {
    let came = Instant::now();
    // Short reads, only to notice the stall lifted: the host sends nothing more on the
    // connection, so a read ends only when it closes it.
    stream
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let mut byte = [0; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                let hangs = matches!(state.lock().unwrap().stalls.get(repo), Some(Stall::Hang));
                if !hangs {
                    return;
                }
            }
            Err(_) => break,
        }
    }
    let mut state = state.lock().unwrap();
    let given_up = state.given_up.entry(repo.to_owned()).or_default();
    given_up.push((came, Instant::now()));
}

/// What a test may name a request by, to hold or fail it alone: its path without its query,
/// or with it for that one page, the OAuth code, refresh token or device code it trades, and `@<login>` for the person whose
/// token asks or whose refresh token or approved device code it trades.
fn marks(state: &State, path: &str, body: &Value, token: &str) -> Vec<String> {
    let bare = path.split_once('?').map_or(path, |(p, _)| p);
    let field = |name: &str| body.get(name).and_then(Value::as_str);
    let login = state
        .tokens
        .get(token)
        .or_else(|| state.refreshes.get(field("refresh_token")?))
        .or_else(|| state.devices.get(field("device_code")?)?.1.as_ref());
    [
        Some(bare),
        path.contains('?').then_some(path),
        field("code"),
        field("refresh_token"),
        field("device_code"),
    ]
    .into_iter()
    .flatten()
    .map(str::to_owned)
    .chain(login.map(|login| format!("@{login}")))
    .collect()
}

/// Sends an answer's status and headers, then holds its body back until the host closes the
/// connection (counted in `held_given_up`) or the hold on `what` is lifted, when it sends the
/// body after all.
fn unfinished(mut stream: TcpStream, state: &Mutex<State>, what: &str, head: &str, body: &str) {
    if write!(stream, "{head}")
        .and_then(|()| stream.flush())
        .is_err()
    {
        return;
    }
    // Short reads, only to notice the hold lifted: the host sends nothing more on the
    // connection, so a read ends only when it closes it.
    stream
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let mut byte = [0; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if !state.lock().unwrap().held.contains(what) {
                    write!(stream, "{body}")
                        .unwrap_or_else(|e| eprintln!("the fake GitHub could not answer: {e}"));
                    return;
                }
            }
            Err(_) => break,
        }
    }
    let mut state = state.lock().unwrap();
    *state.held_given_up.entry(what.to_owned()).or_default() += 1;
}

fn serve(stream: TcpStream, state: &Mutex<State>, keys: &Keys) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let mut length = 0;
    let mut auth = String::new();
    let mut if_none_match = String::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).unwrap();
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':').unwrap();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap(),
            "authorization" => value.trim().clone_into(&mut auth),
            "if-none-match" => value.trim().clone_into(&mut if_none_match),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let (stall, stalled_repo) = match path
        .trim_matches('/')
        .split('/')
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["repos", owner, name, "check-runs", ..] if method != "GET" => {
            let repo = format!("{owner}/{name}");
            let mut state = state.lock().unwrap();
            let stall = state.stalls.get(&repo).copied();
            if stall.is_some() {
                *state.stalled.entry(repo.clone()).or_default() += 1;
                let write = format!("{method} {path} {body}");
                state
                    .stalled_writes
                    .entry(repo.clone())
                    .or_default()
                    .push(write);
            }
            (stall, repo)
        }
        _ => (None, String::new()),
    };
    let refuse = |stream: TcpStream, status: u16, answer: &str| {
        let mut stream = stream;
        write!(
            stream,
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nRetry-After: 1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        )
        .unwrap_or_else(|e| eprintln!("the fake GitHub could not answer: {e}"));
    };
    match stall {
        Some(Stall::Hang) => {
            hang(stream, state, &stalled_repo);
            return;
        }
        Some(Stall::Fail) => {
            refuse(stream, 500, r#"{"message":"Server Error"}"#);
            return;
        }
        Some(Stall::Refuse) => {
            refuse(
                stream,
                422,
                r#"{"message":"Invalid request: the check run is wrong"}"#,
            );
            return;
        }
        Some(Stall::Lose) | None => {}
    }
    let token = auth
        .strip_prefix("Bearer ")
        .or_else(|| auth.strip_prefix("token "))
        .unwrap_or_default();
    // What a test names this request by, before answering it changes what GitHub holds.
    let (held, failing) = {
        let state = state.lock().unwrap();
        let marks = marks(&state, &path, &body, token);
        let held = marks.iter().find(|m| state.held.contains(*m)).cloned();
        let failing = marks.iter().find_map(|m| state.failing.get(m).copied());
        (held, failing)
    };
    match failing {
        Some(Failure::Down) => {
            refuse(stream, 502, r#"{"message":"Server Error"}"#);
            return;
        }
        Some(Failure::Limited) => {
            let reset = crate::now() + 60;
            let answer = r#"{"message":"API rate limit exceeded"}"#;
            let mut stream = stream;
            write!(
                stream,
                "HTTP/1.1 403 X\r\nContent-Type: application/json\r\nX-RateLimit-Remaining: 0\r\nX-RateLimit-Reset: {reset}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            )
            .unwrap_or_else(|e| eprintln!("the fake GitHub could not answer: {e}"));
            return;
        }
        Some(
            how @ (Failure::Empty | Failure::Secondary | Failure::Unconfigured | Failure::Refused),
        ) => {
            let (status, answer) = match how {
                Failure::Secondary => (
                    403,
                    r#"{"message":"You have exceeded a secondary rate limit. Please wait a few minutes before you try again."}"#,
                ),
                Failure::Unconfigured => (200, r#"{"error":"incorrect_client_credentials"}"#),
                Failure::Refused => (
                    403,
                    r#"{"message":"Resource protected by organization SAML enforcement."}"#,
                ),
                Failure::Empty | Failure::Down | Failure::Limited => (200, "{}"),
            };
            let mut stream = stream;
            write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            )
            .unwrap_or_else(|e| eprintln!("the fake GitHub could not answer: {e}"));
            return;
        }
        None => {}
    }
    let (status, answer) = answer(
        &mut state.lock().unwrap(),
        keys,
        &method,
        &path,
        token,
        &body,
    );
    if matches!(stall, Some(Stall::Lose)) {
        refuse(stream, 500, r#"{"message":"Server Error"}"#);
        return;
    }
    let answer = answer.to_string();
    // A GET answers with its body's ETag, and `304` with no body when the asker holds it.
    let etag = (method == "GET" && status == 200)
        .then(|| format!("\"{:x}\"", Sha256::digest(answer.as_bytes())));
    let mut stream = stream;
    if let Some(etag) = etag.as_ref().filter(|e| **e == if_none_match) {
        let bare = path.split_once('?').map_or(path.as_str(), |(p, _)| p);
        state.lock().unwrap().unchanged.push(bare.to_owned());
        write!(
            stream,
            "HTTP/1.1 304 X\r\nETag: {etag}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .unwrap_or_else(|e| eprintln!("the fake GitHub could not answer: {e}"));
        return;
    }
    let etag = etag.map(|e| format!("ETag: {e}\r\n")).unwrap_or_default();
    let head = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{etag}Content-Length: {}\r\nConnection: close\r\n\r\n",
        answer.len()
    );
    if let Some(what) = held {
        unfinished(stream, state, &what, &head, &answer);
        return;
    }
    write!(stream, "{head}{answer}")
        .unwrap_or_else(|e| eprintln!("the fake GitHub could not answer: {e}"));
}

fn answer(
    state: &mut State,
    keys: &Keys,
    method: &str,
    path: &str,
    token: &str,
    body: &Value,
) -> (u16, Value) {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let param = |name: &str| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
            .map(|value| value.replace("%2F", "/"))
    };
    let by = state.tokens.get(token).cloned();
    if let Some(login) = &by {
        state.asked_as.push((login.clone(), path.to_owned()));
    }
    state.asked.push((method.to_owned(), path.to_owned(), by));
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    match (method, segments.as_slice()) {
        ("GET", [".well-known", "jwks"]) => {
            let keys: Vec<Value> = state
                .oidc_keys
                .iter()
                .map(|(kid, key)| jwk(kid, key))
                .collect();
            (200, json!({ "keys": keys }))
        }
        ("GET", ["repos", owner, name, "installation"]) => {
            if !app_jwt_valid(token, &keys.app) {
                return (
                    401,
                    json!({"message": "A JSON web token could not be decoded"}),
                );
            }
            match state
                .repos
                .get(&format!("{owner}/{name}"))
                .and_then(|r| r.installation)
            {
                Some(id) => (200, json!({"id": id})),
                None => (404, json!({"message": "Not Found"})),
            }
        }
        // Every installation of the app; the tests' installations fit on one page.
        ("GET", ["app", "installations"]) => {
            if !app_jwt_valid(token, &keys.app) {
                return (
                    401,
                    json!({"message": "A JSON web token could not be decoded"}),
                );
            }
            let ids: BTreeSet<u64> = state
                .repos
                .values()
                .filter_map(|r| r.installation)
                .collect();
            let listed: Vec<Value> = ids
                .into_iter()
                .map(|id| {
                    let suspended = state.suspended.contains(&id);
                    json!({"id": id, "suspended_at": suspended.then_some("2026-12-01T00:00:00Z")})
                })
                .collect();
            (200, json!(listed))
        }
        // The repositories of the installation whose token asks.
        ("GET", ["installation", "repositories"]) => {
            let Some(id) = token
                .strip_prefix("installation-")
                .and_then(|id| id.parse::<u64>().ok())
            else {
                return (401, json!({"message": "Bad credentials"}));
            };
            let listed: Vec<Value> = state
                .repos
                .iter()
                .filter(|(_, r)| r.installation == Some(id))
                .map(|(name, r)| {
                    json!({"full_name": name, "private": r.private, "default_branch": "main"})
                })
                .collect();
            (
                200,
                json!({"total_count": listed.len(), "repositories": listed}),
            )
        }
        ("POST", ["app", "installations", id, "access_tokens"]) => {
            if !app_jwt_valid(token, &keys.app) {
                return (
                    401,
                    json!({"message": "A JSON web token could not be decoded"}),
                );
            }
            if id
                .parse()
                .is_ok_and(|id: u64| state.suspended.contains(&id))
            {
                return (
                    403,
                    json!({"message": "This installation has been suspended"}),
                );
            }
            (201, json!({"token": format!("installation-{id}")}))
        }
        ("GET", ["repos", "fearlezz-dev", "fearlezz", "releases", "latest"]) => {
            (200, json!({ "tag_name": format!("v{LATEST}") }))
        }
        ("GET", ["repos", owner, name, "releases"]) => {
            let repo = format!("{owner}/{name}");
            match state.releases.get(&repo) {
                Some(releases) if writes_as_app(state, &repo, token) => {
                    let number = |name: &str| param(name).and_then(|n| n.parse::<usize>().ok());
                    let size = number("per_page").unwrap_or(30).min(100);
                    let before = (number("page").unwrap_or(1) - 1) * size;
                    let page: Vec<&Value> = releases.iter().skip(before).take(size).collect();
                    (200, json!(page))
                }
                _ => (404, json!({"message": "Not Found"})),
            }
        }
        ("GET", ["repos", owner, name]) => {
            let full = format!("{owner}/{name}");
            let Some(repo) = state.repos.get(&full) else {
                return (404, json!({"message": "Not Found"}));
            };
            let installation = token
                .strip_prefix("installation-")
                .and_then(|id| id.parse::<u64>().ok());
            let person = state.tokens.get(token);
            // A token GitHub does not know, as a revoked or expired one, is bad credentials.
            if installation.is_none() && person.is_none() && !token.is_empty() {
                return (401, json!({"message": "Bad credentials"}));
            }
            let reads = match (installation, person) {
                (Some(id), _) => repo.installation == Some(id),
                (None, Some(login)) => repo.readers.contains(login),
                (None, None) => false,
            };
            if repo.private && !reads {
                return (404, json!({"message": "Not Found"}));
            }
            (
                200,
                json!({
                    "full_name": full,
                    "private": repo.private,
                    "default_branch": "main",
                    "permissions": {"admin": false, "push": false, "pull": reads},
                }),
            )
        }
        ("GET", ["repos", owner, name, "pulls", number]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (404, json!({"message": "Not Found"}));
            }
            let number: u64 = number.parse().unwrap_or_default();
            let open = if state.closed.contains(&(repo.clone(), number)) {
                "closed"
            } else {
                "open"
            };
            let pull = state
                .pulls
                .get(&(repo.clone(), number))
                .cloned()
                .unwrap_or_default();
            let merged = state
                .merges
                .iter()
                .any(|(r, n, _)| *r == repo && *n == number);
            let base = state
                .bases
                .get(&(repo.clone(), number))
                .map_or("main", String::as_str);
            let draft = state.drafts.contains(&(repo.clone(), number));
            let (head, mergeable) = state
                .mergeable
                .get(&(repo, number))
                .cloned()
                .unwrap_or((pull.head.clone(), Some(true)));
            let mergeable_state = match mergeable {
                Some(true) if draft => "draft",
                Some(true) => "clean",
                Some(false) => "dirty",
                None => "unknown",
            };
            (
                200,
                json!({
                    "number": number,
                    "state": open,
                    "merged": merged,
                    "draft": draft,
                    "mergeable": mergeable,
                    "mergeable_state": mergeable_state,
                    "title": pull.title,
                    "body": pull.body,
                    "html_url": pull.url,
                    "user": pull.user.map(|login| json!({"login": login})),
                    "head": {"sha": head, "ref": pull.branch, "repo": {"full_name": pull.from}},
                    "base": {"ref": base},
                }),
            )
        }
        // The app lists who may do what (Metadata read).
        ("GET", ["repos", owner, name, "collaborators"]) => {
            let full = format!("{owner}/{name}");
            let Some(repo) = state.repos.get(&full) else {
                return (404, json!({"message": "Not Found"}));
            };
            let mut people: Vec<&String> = repo
                .readers
                .iter()
                .chain(&repo.writers)
                .chain(&repo.admins)
                .collect();
            people.sort();
            people.dedup();
            let listed: Vec<Value> = people
                .into_iter()
                .map(|login| {
                    let (admin, push) = (repo.admins.contains(login), repo.writers.contains(login));
                    json!({"id": user_id(state, login), "login": login, "permissions": {"admin": admin, "maintain": false, "push": push || admin, "pull": true}})
                })
                .collect();
            (200, Value::Array(listed))
        }
        ("GET", ["repos", owner, name, "collaborators", login, "permission"]) => {
            let full = format!("{owner}/{name}");
            if !state.tokens.contains_key(token) && !writes_as_app(state, &full, token) {
                return (401, json!({"message": "Bad credentials"}));
            }
            let Some(repo) = state.repos.get(&full) else {
                return (404, json!({"message": "Not Found"}));
            };
            let permission = if repo.admins.contains(*login) {
                "admin"
            } else if repo.writers.contains(*login) {
                "write"
            } else if repo.readers.contains(*login) {
                "read"
            } else {
                "none"
            };
            let user = json!({"login": login, "id": user_id(state, login)});
            (200, json!({"permission": permission, "user": user}))
        }
        // Every ref whose name starts with the one asked; only the app may ask (Contents read).
        (
            "GET",
            [
                "repos",
                owner,
                name,
                "git",
                "matching-refs",
                "heads",
                branch @ ..,
            ],
        ) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (
                    403,
                    json!({"message": "Resource not accessible by integration"}),
                );
            }
            let branch = branch.join("/");
            // A longer branch of the same start is always there too, as GitHub matches refs by
            // their start: only the one of the same name tells.
            let longer = json!({"ref": format!("refs/heads/{branch}-2")});
            if state.deleted.contains(&(repo, branch.clone())) {
                return (200, json!([longer]));
            }
            (
                200,
                json!([{"ref": format!("refs/heads/{branch}")}, longer]),
            )
        }
        ("POST", ["repos", owner, name, "check-runs"]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (
                    403,
                    json!({"message": "Resource not accessible by integration"}),
                );
            }
            state.next_id += 1;
            let id = state.next_id;
            state.check_runs.push(CheckRun {
                id,
                repo,
                head_sha: body["head_sha"].as_str().unwrap_or_default().to_owned(),
                writes: vec![body.clone()],
                tokens: vec![token.to_owned()],
            });
            (201, json!({"id": id}))
        }
        ("PATCH", ["repos", owner, name, "check-runs", id]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (
                    403,
                    json!({"message": "Resource not accessible by integration"}),
                );
            }
            let id: u64 = id.parse().unwrap_or_default();
            match state
                .check_runs
                .iter_mut()
                .find(|c| c.id == id && c.repo == repo)
            {
                Some(run) => {
                    run.writes.push(body.clone());
                    run.tokens.push(token.to_owned());
                    (200, json!({"id": id}))
                }
                None => (404, json!({"message": "Not Found"})),
            }
        }
        (
            "GET",
            [
                "repos",
                owner,
                name,
                "actions",
                "runs",
                run,
                "attempts",
                attempt,
                "jobs",
            ],
        ) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (
                    403,
                    json!({"message": "Resource not accessible by integration"}),
                );
            }
            let run: u64 = run.parse().unwrap_or_default();
            let attempt: u32 = attempt.parse().unwrap_or_default();
            let jobs: Vec<Value> = state
                .jobs
                .iter()
                .filter(|j| j.repo == repo && j.run == run && j.attempt == attempt)
                .map(|j| json!({"id": j.id, "run_id": j.run, "run_attempt": j.attempt, "name": j.name, "runner_name": j.runner, "status": j.status, "conclusion": j.conclusion, "head_sha": j.head, "head_branch": j.branch, "html_url": j.url}))
                .collect();
            (200, json!({"total_count": jobs.len(), "jobs": jobs}))
        }
        // The jobs of a workflow run.
        ("GET", ["repos", owner, name, "actions", "runs", run, "jobs"]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (404, json!({"message": "Not Found"}));
            }
            let run: u64 = run.parse().unwrap_or_default();
            let jobs: Vec<Value> = state
                .jobs
                .iter()
                .filter(|j| j.repo == repo && j.run == run)
                .map(|j| json!({"id": j.id, "run_id": j.run}))
                .collect();
            (200, json!({"total_count": jobs.len(), "jobs": jobs}))
        }
        // The open pull requests.
        ("GET", ["repos", owner, name, "pulls"]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (404, json!({"message": "Not Found"}));
            }
            let open: Vec<Value> = state
                .pulls
                .iter()
                .filter(|(key, _)| key.0 == repo && !state.closed.contains(*key))
                .map(|((_, number), pull)| {
                    json!({
                        "number": number, "title": pull.title, "html_url": pull.url,
                        "head": {"sha": pull.head, "ref": pull.branch, "repo": {"full_name": pull.from}},
                    })
                })
                .collect();
            (200, json!(open))
        }
        // The newest attempt of each workflow run of a branch, newest run first.
        ("GET", ["repos", owner, name, "actions", "runs"]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (404, json!({"message": "Not Found"}));
            }
            let (branch, event, head) = (param("branch"), param("event"), param("head_sha"));
            // GitHub finds a run by its status or its conclusion.
            let status = param("status");
            let mut runs: BTreeMap<u64, (u32, Attempt)> = BTreeMap::new();
            for ((r, run, attempt), kept) in &runs_of(state) {
                if *r == repo && branch.as_deref().is_none_or(|b| b == kept.branch) {
                    let newest = runs.get(run).is_none_or(|(a, _)| a < attempt);
                    if newest {
                        runs.insert(*run, (*attempt, kept.clone()));
                    }
                }
            }
            let runs: Vec<Value> = runs
                .into_iter()
                .rev()
                .filter(|(_, (_, kept))| {
                    let is = |wanted: &Option<String>, of: &str| wanted.as_deref().is_none_or(|w| w == of);
                    is(&event, &kept.event)
                        && is(&head, &kept.head)
                        && (is(&status, &kept.status) || kept.conclusion == status)
                })
                .map(|(id, (attempt, kept))| json!({
                    "id": id, "workflow_id": kept.path.len(), "event": kept.event,
                    "created_at": "2026-12-01T00:00:00Z", "run_attempt": attempt, "status": kept.status,
                    "conclusion": kept.conclusion, "head_sha": kept.head, "head_branch": kept.branch,
                    "path": kept.path, "head_repository": {"full_name": kept.from},
                }))
                .collect();
            (
                200,
                json!({"total_count": runs.len(), "workflow_runs": runs}),
            )
        }
        // The check runs of a commit, with the external id the app gave each.
        ("GET", ["repos", owner, name, "commits", sha, "check-runs"]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (404, json!({"message": "Not Found"}));
            }
            let runs: Vec<Value> = state
                .check_runs
                .iter()
                .filter(|c| c.repo == repo && c.head_sha == *sha)
                .map(|c| json!({"id": c.id, "name": c.field("name"), "external_id": c.field("external_id"), "status": c.field("status")}))
                .collect();
            (200, json!({"total_count": runs.len(), "check_runs": runs}))
        }
        // The comments of a pull request, oldest first.
        ("GET", ["repos", owner, name, "issues", issue, "comments"]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (404, json!({"message": "Not Found"}));
            }
            let issue: u64 = issue.parse().unwrap_or_default();
            let comments: Vec<Value> = state
                .comments
                .iter()
                .filter(|c| c.repo == repo && c.issue == issue)
                .map(|c| {
                    let user = match &c.by {
                        Some(login) => json!({"login": login, "type": "User"}),
                        None => json!({"login": "fearlezz[bot]", "type": "Bot"}),
                    };
                    json!({"id": c.id, "body": c.bodies.last(), "user": user})
                })
                .collect();
            (200, json!(comments))
        }
        (
            "GET",
            [
                "repos",
                owner,
                name,
                "actions",
                "runs",
                run,
                "attempts",
                attempt,
            ],
        ) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (404, json!({"message": "Not Found"}));
            }
            let key = (
                repo,
                run.parse().unwrap_or_default(),
                attempt.parse().unwrap_or_default(),
            );
            match runs_of(state).get(&key) {
                Some(kept) => (
                    200,
                    json!({"id": key.1, "run_attempt": key.2, "status": kept.status, "conclusion": kept.conclusion}),
                ),
                None => (404, json!({"message": "Not Found"})),
            }
        }
        // A squash merge of the head the app names, as the app (Contents and Pull requests write).
        ("PUT", ["repos", owner, name, "pulls", number, "merge"]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (
                    403,
                    json!({"message": "Resource not accessible by integration"}),
                );
            }
            let number: u64 = number.parse().unwrap_or_default();
            let key = (repo.clone(), number);
            if let Some((status, message)) = state.merge_answers.get(&key) {
                return (*status, json!({ "message": message }));
            }
            if state.closed.contains(&key) {
                return (405, json!({"message": "Pull Request is not mergeable"}));
            }
            if state.drafts.contains(&key) {
                return (405, json!({"message": "Pull Request is still a draft"}));
            }
            let pull = state.pulls.get(&key).cloned().unwrap_or_default();
            let head = state
                .mergeable
                .get(&key)
                .map_or(pull.head.clone(), |(head, _)| head.clone());
            if body["sha"].as_str() != Some(head.as_str()) {
                return (
                    409,
                    json!({"message": "Head branch was modified. Review and try the merge again."}),
                );
            }
            let lost = state.lost_merges.remove(&key);
            state.closed.insert(key);
            state.merges.push((repo, number, body.clone()));
            if lost {
                return (502, json!({"message": "Server Error"}));
            }
            (
                200,
                json!({"sha": "f00d", "merged": true, "message": "Pull Request successfully merged"}),
            )
        }
        ("POST", ["repos", owner, name, "actions", "jobs", id, "rerun"]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (
                    403,
                    json!({"message": "Resource not accessible by integration"}),
                );
            }
            let id: u64 = id.parse().unwrap_or_default();
            if !state.jobs.iter().any(|j| j.repo == repo && j.id == id) {
                return (404, json!({"message": "Not Found"}));
            }
            state.reruns.push((repo, id, token.to_owned()));
            (201, json!({}))
        }
        (
            "POST",
            [
                "repos",
                owner,
                name,
                "actions",
                "runs",
                run,
                "rerun-failed-jobs",
            ],
        ) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (
                    403,
                    json!({"message": "Resource not accessible by integration"}),
                );
            }
            let run: u64 = run.parse().unwrap_or_default();
            state.failed_reruns.push((repo, run, token.to_owned()));
            (201, json!({}))
        }
        ("POST", ["repos", owner, name, "issues", issue, "comments"]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (
                    403,
                    json!({"message": "Resource not accessible by integration"}),
                );
            }
            state.next_id += 1;
            let id = state.next_id;
            state.comments.push(Comment {
                id,
                repo,
                issue: issue.parse().unwrap_or_default(),
                bodies: vec![body["body"].as_str().unwrap_or_default().to_owned()],
                tokens: vec![token.to_owned()],
                by: None,
            });
            (
                201,
                json!({"id": id, "html_url": format!("https://github.test/c/{id}")}),
            )
        }
        ("PATCH", ["repos", owner, name, "issues", "comments", id]) => {
            let repo = format!("{owner}/{name}");
            if !writes_as_app(state, &repo, token) {
                return (
                    403,
                    json!({"message": "Resource not accessible by integration"}),
                );
            }
            let id: u64 = id.parse().unwrap_or_default();
            match state
                .comments
                .iter_mut()
                .find(|c| c.id == id && c.repo == repo)
            {
                // An app edits only its own comments.
                Some(comment) if comment.by.is_some() => (
                    403,
                    json!({"message": "Resource not accessible by integration"}),
                ),
                Some(comment) => {
                    comment
                        .bodies
                        .push(body["body"].as_str().unwrap_or_default().to_owned());
                    comment.tokens.push(token.to_owned());
                    (200, json!({"id": id}))
                }
                None => (404, json!({"message": "Not Found"})),
            }
        }
        ("POST", ["login", "device", "code"]) => {
            if body["client_id"] != CLIENT_ID {
                return (404, json!({"error": "Not Found"}));
            }
            state.next_id += 1;
            let device = format!("device-{}", state.next_id);
            let user = format!("FZ{:02}-{:04}", state.next_id % 100, state.next_id);
            state.devices.insert(device.clone(), (user.clone(), None));
            (
                200,
                json!({
                    "device_code": device, "user_code": user,
                    "verification_uri": "https://github.com/login/device",
                    "expires_in": 900, "interval": 5,
                }),
            )
        }
        ("POST", ["login", "oauth", "access_token"])
            if body["grant_type"] == "urn:ietf:params:oauth:grant-type:device_code" =>
        {
            if body["client_id"] != CLIENT_ID {
                return (200, json!({"error": "incorrect_client_credentials"}));
            }
            let code = body["device_code"].as_str().unwrap_or_default();
            match state.devices.get(code).cloned() {
                None => (200, json!({"error": "expired_token"})),
                Some((_, None)) => (200, json!({"error": "authorization_pending"})),
                Some((_, Some(login))) => {
                    state.devices.remove(code);
                    (200, user_token(state, &login))
                }
            }
        }
        ("POST", ["login", "oauth", "access_token"]) if body["grant_type"] == "refresh_token" => {
            let field = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default();
            if field("client_id") != CLIENT_ID || field("client_secret") != CLIENT_SECRET {
                return (200, json!({"error": "incorrect_client_credentials"}));
            }
            let refresh = field("refresh_token").to_owned();
            match state.refreshes.remove(&refresh) {
                Some(login) => (200, user_token(state, &login)),
                None => (200, json!({"error": "bad_refresh_token"})),
            }
        }
        ("POST", ["login", "oauth", "access_token"]) => {
            let field = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default();
            if field("client_id") != CLIENT_ID || field("client_secret") != CLIENT_SECRET {
                return (200, json!({"error": "incorrect_client_credentials"}));
            }
            let Some(login) = state.codes.get(field("code")).cloned() else {
                return (200, json!({"error": "bad_verification_code"}));
            };
            let token = format!("person-{login}");
            state.tokens.insert(token.clone(), login);
            (200, json!({"access_token": token, "token_type": "bearer"}))
        }
        ("GET", ["user"]) => match state.tokens.get(token) {
            Some(login) => (200, json!({"login": login, "id": user_id(state, login)})),
            None => (401, json!({"message": "Bad credentials"})),
        },
        _ => (404, json!({"message": "Not Found"})),
    }
}

/// Whether `token` is the app's installation token on `repo`: only the app writes check runs
/// and its own comments.
/// The GitHub user id of `login`: a number from the login it first had, so a rename keeps it.
fn user_id(state: &State, login: &str) -> u64 {
    // Someone who took a login another person gave up is someone else.
    let taken = format!("{login}#taken");
    let first = match state.renamed.get(login) {
        Some(first) => first.as_str(),
        None if state.retired.contains(login) => taken.as_str(),
        None => login,
    };
    // FNV-1a, kept below 2^40 so it reads exactly as a JavaScript number.
    let hash = first.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    hash >> 24
}

/// A new expiring user token for `login` with its refresh token, as GitHub answers it.
fn user_token(state: &mut State, login: &str) -> Value {
    state.next_id += 1;
    let token = format!("person-{login}-{}", state.next_id);
    let refresh = format!("refresh-{}", state.next_id);
    state.tokens.insert(token.clone(), login.to_owned());
    state.refreshes.insert(refresh.clone(), login.to_owned());
    json!({
        "access_token": token, "token_type": "bearer", "expires_in": 28800,
        "refresh_token": refresh, "refresh_token_expires_in": 15_897_600,
    })
}

/// Every attempt GitHub knows: those a test or a `workflow_run` webhook said.
fn runs_of(state: &State) -> BTreeMap<(String, u64, u32), Attempt> {
    state.attempts.clone()
}

/// Keeps `job` as GitHub would: a job it knows changes in place, never back to a state it
/// passed. A job is known by its id, or by its attempt, runner and name, as tests name one job
/// under two ids.
fn keep_job(state: &mut State, job: ActionsJob) {
    let rank = |status: &str| match status {
        "completed" => 3,
        "in_progress" => 2,
        "waiting" => 1,
        _ => 0,
    };
    let same = |j: &ActionsJob| {
        j.repo == job.repo
            && (j.id == job.id
                || (j.run, j.attempt, &j.name) == (job.run, job.attempt, &job.name)
                    && j.runner.is_some()
                    && j.runner == job.runner)
    };
    match state.jobs.iter_mut().find(|j| same(j)) {
        Some(kept) => {
            if rank(&job.status) >= rank(&kept.status) {
                kept.status.clone_from(&job.status);
                kept.conclusion.clone_from(&job.conclusion);
            }
            kept.runner = job.runner.clone().or(kept.runner.take());
            kept.url = job.url.clone().or(kept.url.take());
            if !job.head.is_empty() {
                kept.head.clone_from(&job.head);
            }
            if !job.branch.is_empty() {
                kept.branch.clone_from(&job.branch);
            }
        }
        None => state.jobs.push(job),
    }
}

fn writes_as_app(state: &State, repo: &str, token: &str) -> bool {
    let installation = token
        .strip_prefix("installation-")
        .and_then(|id| id.parse::<u64>().ok());
    installation.is_some() && state.repos.get(repo).and_then(|r| r.installation) == installation
}

/// The `X-Hub-Signature-256` GitHub sends with a webhook: HMAC-SHA256 of the body with the
/// webhook's secret.
pub fn signature(secret: &str, body: &[u8]) -> String {
    use hmac::Mac as _;
    let mut mac = hmac::Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    let bytes = mac.finalize().into_bytes();
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256={hex}")
}

/// A public key as a JWKS entry, the way GitHub publishes its Actions keys.
fn jwk(kid: &str, key: &RsaPublicKey) -> Value {
    json!({
        "kty": "RSA",
        "alg": "RS256",
        "use": "sig",
        "kid": kid,
        "n": URL_SAFE_NO_PAD.encode(key.n().to_bytes_be()),
        "e": URL_SAFE_NO_PAD.encode(key.e().to_bytes_be()),
    })
}

/// Whether a token is a JWT the app signed, naming it and not expired, as GitHub requires.
fn app_jwt_valid(token: &str, key: &RsaPublicKey) -> bool {
    let mut parts = token.split('.');
    let (Some(header), Some(claims), Some(signature)) = (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let Ok(signature) = URL_SAFE_NO_PAD.decode(signature) else {
        return false;
    };
    let Ok(signature) = Signature::try_from(signature.as_slice()) else {
        return false;
    };
    let signed = format!("{header}.{claims}");
    if VerifyingKey::<Sha256>::new(key.clone())
        .verify(signed.as_bytes(), &signature)
        .is_err()
    {
        return false;
    }
    let Ok(claims) = URL_SAFE_NO_PAD.decode(claims) else {
        return false;
    };
    let claims: Value = serde_json::from_slice(&claims).unwrap_or(Value::Null);
    let now = crate::now();
    claims["iss"] == CLIENT_ID
        && claims["exp"]
            .as_i64()
            .is_some_and(|exp| exp > now && exp <= now + 600)
        && claims["iat"].as_i64().is_some_and(|iat| iat <= now)
}
