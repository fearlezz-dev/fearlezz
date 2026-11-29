//! The home page: `/` is the app, which asks `GET /api/v2/home` what to show a signed in person
//! (what waits for them, their own works, the repositories they may see) and shows anyone else
//! what Fearlezz is with a way to sign in.
//!
//! The repositories are those the host holds works of that the person may read. What GitHub
//! last said of each is kept per person (`readable`), written whenever any page asks it; the
//! home page shows what that says, and asks GitHub again about a few each time: first ones it
//! has no word on, newest activity first, so it finds new ones, then the oldest words, so it
//! notices access gone. A word older than a day is not shown until GitHub says it again.
//! Closed pull requests are left out: nothing waits on them any more.

use std::collections::HashMap;

use fearlezz_proof::events::{Home, Listed, Standing, Watched};
use fearlezz_proof::review::Role;
use futures_util::future::join_all;
use serde::Deserialize;
use worker::{Env, Headers, Request, Response};

use crate::access::{self, Asking, Person, Viewer};
use crate::repository::{self, Owned};
use crate::{Answer, Config, Refusal, pages, session};

/// How many repositories the home page considers, newest activity first.
const REPOSITORIES: u32 = 200;
/// How many of them a load of the home page asks GitHub about at most.
const ASKS: usize = 6;
/// How old a word on whether a person reads a repository may be before it is asked again.
const STALE: f64 = 3_600.0;
/// How old a word may be and still be shown.
const SHOWN: f64 = 86_400.0;

/// The home page: the app, for anyone.
pub(crate) async fn page(env: &Env, config: &Config) -> Answer {
    pages::app(env, config, &Headers::new()).await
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

/// Keeps what GitHub said of whether `login` reads the repository `repo` (lowercased).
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

/// The repositories of `candidates` (lowercased, newest activity first) that `person` reads:
/// those the kept words say, after asking GitHub about a few of them again.
async fn readable(
    env: &Env,
    config: &Config,
    person: &Person,
    candidates: Vec<String>,
) -> Result<Vec<String>, Refusal> {
    let kept: HashMap<String, (bool, f64)> = env
        .d1("DB")?
        .prepare("SELECT repo, reads, checked FROM readable WHERE login = ?1")
        .bind(&[person.login.to_lowercase().into()])?
        .all()
        .await?
        .results::<Remembered>()?
        .into_iter()
        .map(|r| (r.repo, (r.reads != 0.0, r.checked)))
        .collect();
    let now = js_sys::Date::now() / 1000.0;
    let unknown = candidates.iter().filter(|r| !kept.contains_key(*r));
    let mut stale: Vec<&String> = candidates
        .iter()
        .filter(|r| kept.get(*r).is_some_and(|&(_, at)| now - at > STALE))
        .collect();
    stale.sort_by(|a, b| {
        let at = |r: &String| kept.get(r).map_or(0.0, |&(_, at)| at);
        at(a).total_cmp(&at(b))
    });
    let asked: Vec<&String> = unknown.chain(stale).take(ASKS).collect();
    let viewer = Viewer::Person(person);
    let words = join_all(asked.iter().map(async |repo| {
        match access::sees(env, config, viewer, repo, Asking::GitHub).await {
            Ok(Some(reads)) => Some(reads),
            // GitHub shows them nothing of it.
            Err(refusal) if refusal.status == 404 => Some(false),
            // It cannot say now: what is kept stands.
            Ok(None) | Err(_) => None,
        }
    }))
    .await;
    let mut fresh: HashMap<String, bool> = HashMap::new();
    for (repo, word) in asked.iter().zip(words) {
        if let Some(reads) = word {
            remember(env, &person.login, repo, reads).await?;
            fresh.insert((*repo).clone(), reads);
        }
    }
    Ok(candidates
        .into_iter()
        .filter(|repo| match fresh.get(repo.as_str()) {
            Some(&reads) => reads,
            None => kept
                .get(repo)
                .is_some_and(|&(reads, at)| reads && now - at <= SHOWN),
        })
        .collect())
}

async fn home(env: &Env, config: &Config, person: &Person) -> Result<Home, Refusal> {
    let db = env.d1("DB")?;
    let repos = db
        .prepare(
            "SELECT repo FROM works GROUP BY repo ORDER BY MAX(COALESCE(active, 0)) DESC LIMIT ?1",
        )
        .bind(&[REPOSITORIES.into()])?
        .all()
        .await?
        .results::<RepoRow>()?;
    let repos = readable(
        env,
        config,
        person,
        repos.into_iter().map(|r| r.repo).collect(),
    )
    .await?;
    let mut home = Home {
        login: person.login.clone(),
        waits: Vec::new(),
        mine: Vec::new(),
        repositories: Vec::new(),
    };
    for repo in repos {
        let works = repository::owned(&db, &repo).await?;
        let main = access::showcase_branch(env, config, &repo)
            .await
            .ok()
            .flatten();
        let open: Vec<Owned> = works
            .into_iter()
            .filter(|h| !h.listed.work.closed)
            .collect();
        let asks = |l: &Listed| l.pictures > 0 || l.notes > 0 || l.weakened;
        // Their role is asked only of a repository where something waits.
        let role = if open.iter().any(|h| asks(&h.listed)) {
            access::role(env, config, person, &repo)
                .await
                .unwrap_or(Role::Less)
        } else {
            Role::Less
        };
        let mut watched = Watched {
            repository: open
                .first()
                .map_or_else(|| repo.clone(), |h| h.listed.work.repository.clone()),
            main: None,
            waiting: 0,
            failing: 0,
            active: open.first().map_or(0.0, |h| h.listed.active),
        };
        for Owned { listed, author } in open {
            if main.as_deref() == Some(listed.work.branch.as_str()) {
                watched.main = Some(listed);
                continue;
            }
            match listed.standing {
                Standing::Waits => watched.waiting += 1,
                Standing::Failed | Standing::Cancelled => watched.failing += 1,
                Standing::None | Standing::Running | Standing::Passed => {}
            }
            let theirs = author.is_some_and(|a| a.eq_ignore_ascii_case(&person.login));
            let for_them = ((listed.pictures > 0 || listed.notes > 0) && role >= Role::Write)
                || (listed.weakened && role == Role::Admin);
            if for_them {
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
    let newest = |a: &Listed, b: &Listed| b.active.total_cmp(&a.active);
    home.waits.sort_by(newest);
    home.mine.sort_by(newest);
    home.repositories
        .sort_by(|a, b| b.active.total_cmp(&a.active));
    Ok(home)
}
