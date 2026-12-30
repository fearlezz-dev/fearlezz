//! The home page: `/` is the app, which asks `GET /api/v2/home` what to show a signed in person
//! (what waits for them, their own works, the repositories they may see) and shows anyone else
//! what Fearlezz is with a way to sign in.
//!
//! The repositories are those the host holds works of that the person may read. What GitHub
//! last said of each is kept per person (`readable`), written whenever any page asks it. A
//! repository they read is shown only on a word as fresh as every other page takes
//! (`GITHUB_SECONDS`), so access gone leaves the home page as fast as it leaves the others: each
//! load asks again about the ones they read whose word is older. Finding new ones is spread out:
//! each load asks about a few repositories they have no word on, newest activity first, then
//! the oldest of those they did not read.
//! Closed works (a pull request closed or merged, a branch deleted) are left out: nothing waits
//! on them any more. What each asks of the person, by their role, is `Home::asks`
//! (`repository::Row::asks`): the overview. Where GitHub does not say what a person may read or
//! do, what waits is not known, and `Home::unsure` counts it, so it never looks like nothing.
//! `Home::starts` is beside the asks: pull requests whose workflows wait for someone who may write
//! to start them on GitHub, as the schedule last read them (`starts.rs`), and
//! `Home::starts_unread` names where such may wait that it could not read since.
//! `Home::finding` says that repositories are still to be asked about for the person, never how
//! many: those are everyone's, also ones they may not read.
//!
//! A load asks GitHub only who may read and what role a person has, all at once and only where
//! the word kept is older than `GITHUB_SECONDS`; each repository's default branch is what the
//! schedule stored (`repository::mains`), so the page never waits for GitHub one repository
//! after another.

use std::collections::HashMap;

use fearlezz_proof::events::{Home, Listed, Standing, Waiting, Watched};
use fearlezz_proof::review::Role;
use futures_util::future::join_all;
use serde::Deserialize;
use serde_json::json;
use worker::{Env, Headers, Request, Response};

use crate::access::{self, Asking, Person, Viewer};
use crate::repository::{self, Owned, Works};
use crate::{Answer, Config, Refusal, pages, session, starts};

/// How many repositories the home page considers, newest activity first.
const REPOSITORIES: u32 = 200;
/// How many of the most recently active works the repositories are found among.
const RECENT: u32 = 2_000;
/// The repositories of the `RECENT` works most recently active (`works_by_active` serves it), at
/// most `REPOSITORIES`, newest activity first. A repository whose newest work is older than all
/// of those is quiet, and not on the home page.
const REPOSITORIES_QUERY: &str = "SELECT repo FROM \
     (SELECT repo, active FROM works ORDER BY active DESC LIMIT ?1) \
     GROUP BY repo ORDER BY MAX(COALESCE(active, 0)) DESC LIMIT ?2";
/// What a person's word is on each of the candidates: the primary key (login, repo) serves it,
/// and the candidates bound it.
const READABLE_QUERY: &str = "SELECT repo, reads, checked FROM readable \
     WHERE login = ?1 AND repo IN (SELECT value FROM json_each(?2))";

/// Every query the home page reads besides the listings', for the plans the tests check
/// (`test_hooks::plans`).
#[cfg(feature = "test-hooks")]
pub(crate) fn queries() -> Vec<String> {
    vec![REPOSITORIES_QUERY.to_owned(), READABLE_QUERY.to_owned()]
}
/// How many repositories a person reads the home page shows at most, newest activity first.
const SHOWN: usize = 24;
/// How many repositories a load asks GitHub about to find new ones: those with no word, then
/// those the person did not read.
const FINDS: usize = 6;
/// How old a word that a person did not read a repository may be before it is asked again.
const STALE: f64 = 3_600.0;

/// The home page: the app, for anyone, with what it shows inline: the person's home, or that
/// nobody is signed in. When the home cannot be read, the page asks for it itself (`data`).
/// While a word on what the person reads is older than `GITHUB_SECONDS`, the page waits for
/// those access questions, as `data` would.
pub(crate) async fn page(req: &Request, env: &Env, config: &Config) -> Answer {
    let shown = match session::read(req, env).await {
        Ok(Some(person)) => home(env, config, &person)
            .await
            .ok()
            .map(|home| json!({"kind": "home", "home": home})),
        Ok(None) => Some(json!({"kind": "signed-out"})),
        Err(_) => None,
    };
    match shown {
        Some(shown) => pages::app_with(env, config, &shown).await,
        None => pages::app(env, config, &Headers::new()).await,
    }
}

/// What the home page shows the person whose session the request holds; `401` without one.
pub(crate) async fn data(req: &Request, env: &Env, config: &Config) -> Answer {
    let person = session::read(req, env)
        .await?
        .ok_or_else(|| Refusal::new(401, "sign in to see what waits for you"))?;
    let home = home(env, config, &person).await?;
    let headers = Headers::new();
    headers.set("Cache-Control", "no-store")?;
    Ok(Response::from_json(&home)?.with_headers(headers))
}

#[derive(Deserialize)]
struct RepoRow {
    repo: String,
}

#[derive(Deserialize)]
struct Remembered {
    repo: String,
    reads: f64,
    checked: f64,
}

/// Keeps what GitHub said of whether `login` reads the repository `repo` (lowercased), from
/// their own token's answer (`access::word`).
pub(crate) async fn remember(
    env: &Env,
    login: &str,
    repo: &str,
    reads: bool,
) -> worker::Result<()> {
    env.d1("DB")?
        .prepare(
            "INSERT INTO readable (login, repo, reads, checked) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (login, repo) DO UPDATE SET reads = excluded.reads, checked = excluded.checked",
        )
        .bind(&[
            login.to_lowercase().into(),
            repo.to_lowercase().into(),
            i32::from(reads).into(),
            (js_sys::Date::now() / 1000.0).into(),
        ])?
        .run()
        .await?;
    Ok(())
}

/// What is known of the repositories a person reads.
struct Readable {
    repos: Vec<String>,
    /// How many of those they read when GitHub last said it does not say about now.
    unsure: usize,
    /// Whether some may still be found: a later load asks about them, for the first time or
    /// since GitHub did not answer.
    finding: bool,
}

/// The repositories of `candidates` (lowercased, newest activity first) that `person` reads,
/// at most `SHOWN`: those whose word is fresh, after asking GitHub again about the ones they
/// read whose word is older and about a few to find new ones.
async fn readable(
    env: &Env,
    config: &Config,
    person: &Person,
    candidates: Vec<String>,
) -> Result<Readable, Refusal> {
    let kept: HashMap<String, (bool, f64)> = env
        .d1("DB")?
        .prepare(READABLE_QUERY)
        .bind(&[
            person.login.to_lowercase().into(),
            serde_json::to_string(&candidates)?.into(),
        ])?
        .all()
        .await?
        .results::<Remembered>()?
        .into_iter()
        .map(|r| (r.repo, (r.reads != 0.0, r.checked)))
        .collect();
    let now = js_sys::Date::now() / 1000.0;
    let fresh = |at: f64| now - at <= access::GITHUB_SECONDS as f64;
    let word = |r: &String| kept.get(r).copied();
    // The ones they read whose word is older, newest activity first, as many as can be shown.
    let again = candidates
        .iter()
        .filter(|r| word(r).is_some_and(|(reads, at)| reads && !fresh(at)))
        .take(SHOWN);
    let unknown = candidates.iter().filter(|r| word(r).is_none());
    let left = unknown.clone().count() > FINDS;
    let mut unread: Vec<&String> = candidates
        .iter()
        .filter(|r| word(r).is_some_and(|(reads, at)| !reads && now - at > STALE))
        .collect();
    unread.sort_by(|a, b| {
        let at = |r: &String| word(r).map_or(0.0, |(_, at)| at);
        at(a).total_cmp(&at(b))
    });
    let asked: Vec<&String> = again.chain(unknown.chain(unread).take(FINDS)).collect();
    let viewer = Viewer::Person(person);
    // `access::word` keeps what GitHub says of each in `readable`. None when it did not say: it
    // failed, or refused the person's token, which leaves only what anyone may read.
    let said = join_all(asked.iter().map(async |repo| {
        match access::sees(env, config, viewer, repo, Asking::GitHub).await {
            Ok(Some(true)) => Some(true),
            Err(refusal) if refusal.is_not_found() => Some(false),
            Ok(_) | Err(_) => None,
        }
    }))
    .await;
    let said: HashMap<String, Option<bool>> =
        asked.iter().map(|r| (*r).clone()).zip(said).collect();
    let unsure = said
        .iter()
        .filter(|(repo, said)| said.is_none() && word(repo).is_some_and(|(reads, _)| reads))
        .count();
    let repos = candidates
        .iter()
        .filter(|repo| match said.get(*repo) {
            Some(reads) => *reads == Some(true),
            None => word(repo).is_some_and(|(reads, at)| reads && fresh(at)),
        })
        .take(SHOWN)
        .cloned()
        .collect();
    let unanswered = said
        .iter()
        .any(|(repo, said)| said.is_none() && word(repo).is_none());
    Ok(Readable {
        repos,
        unsure,
        finding: left || unanswered,
    })
}

async fn home(env: &Env, config: &Config, person: &Person) -> Result<Home, Refusal> {
    let db = env.d1("DB")?;
    let repos = db
        .prepare(REPOSITORIES_QUERY)
        .bind(&[RECENT.into(), REPOSITORIES.into()])?
        .all()
        .await?
        .results::<RepoRow>()?;
    let Readable {
        repos,
        unsure,
        finding,
    } = readable(
        env,
        config,
        person,
        repos.into_iter().map(|r| r.repo).collect(),
    )
    .await?;
    let mut home = Home {
        login: person.login.clone(),
        asks: Vec::new(),
        starts: Vec::new(),
        starts_unread: Vec::new(),
        unsure: unsure as u32,
        finding,
        waits: Vec::new(),
        mine: Vec::new(),
        repositories: Vec::new(),
    };
    let mains = repository::mains(&db, &repos).await?;
    let starts::Known {
        starts: mut held,
        unread,
    } = starts::of(&db, &repos).await?;
    // Every repository at once: its open works, and the person's role where something waits.
    let read = join_all(repos.iter().map(async |repo| {
        let open = repository::owned(&db, repo, Works::Open).await?;
        // None when GitHub did not say, so what waits here is not known.
        let waits = open.iter().any(|h| !h.asks.is_empty())
            || held.contains_key(repo)
            || unread.contains(repo);
        let role = if waits {
            access::role(env, config, person, repo).await.ok()
        } else {
            Some(Role::Less)
        };
        Ok::<_, Refusal>((repo, open, role))
    }))
    .await;
    for read in read {
        let (repo, open, role) = read?;
        home.unsure += u32::from(role.is_none());
        let role = role.unwrap_or(Role::Less);
        if role >= Role::Write {
            home.starts.extend(held.remove(repo).unwrap_or_default());
        }
        let main = mains.get(repo.as_str());
        let mut watched = Watched {
            repository: open
                .first()
                .map_or_else(|| repo.clone(), |h| h.listed.work.repository.clone()),
            main: None,
            waiting: 0,
            failing: 0,
            active: open.first().map_or(0.0, |h| h.listed.active),
        };
        if role >= Role::Write && unread.contains(repo) {
            home.starts_unread.push(watched.repository.clone());
        }
        for Owned {
            listed,
            author,
            asks,
            asked,
        } in open
        {
            if main.map(String::as_str) == Some(listed.work.branch.as_str()) {
                watched.main = Some(listed);
                continue;
            }
            match listed.standing {
                Standing::Waits => watched.waiting += 1,
                Standing::Failed | Standing::Cancelled | Standing::Conflict => watched.failing += 1,
                // It passed or runs, and cannot merge until a push all the same.
                _ if listed.conflict.is_some() => watched.failing += 1,
                Standing::None | Standing::Running | Standing::Passed => {}
            }
            let before = home.asks.len();
            home.asks.extend(
                asks.into_iter()
                    .filter(|ask| role >= ask.kind.needs())
                    .map(|ask| Waiting {
                        since: asked.get(&ask.kind).copied().unwrap_or(listed.active),
                        kind: ask.kind,
                        work: listed.work.clone(),
                        path: listed.path.clone(),
                        words: ask.words,
                    }),
            );
            let theirs = author.is_some_and(|a| a.eq_ignore_ascii_case(&person.login));
            if home.asks.len() > before {
                home.waits.push(listed.clone());
            }
            if theirs {
                home.mine.push(listed);
            }
        }
        if watched.active > 0.0 || watched.main.is_some() {
            home.repositories.push(watched);
        }
    }
    home.asks.sort_by(|a, b| a.since.total_cmp(&b.since));
    home.starts.sort_by(|a, b| a.since.total_cmp(&b.since));
    let newest = |a: &Listed, b: &Listed| b.active.total_cmp(&a.active);
    home.waits.sort_by(newest);
    home.mine.sort_by(newest);
    home.repositories
        .sort_by(|a, b| b.active.total_cmp(&a.active));
    Ok(home)
}
