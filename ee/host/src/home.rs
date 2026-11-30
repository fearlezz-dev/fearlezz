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
//! on them any more. Only a work with a pull request waits for a person: a look or an accept
//! holds a merge, and a branch without one (a spike) has none to hold.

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
/// How many repositories a person reads the home page shows at most, newest activity first.
const SHOWN: usize = 24;
/// How many repositories a load asks GitHub about to find new ones: those with no word, then
/// those the person did not read.
const FINDS: usize = 6;
/// How old a word that a person did not read a repository may be before it is asked again.
const STALE: f64 = 3_600.0;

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

/// The repositories of `candidates` (lowercased, newest activity first) that `person` reads,
/// at most `SHOWN`: those whose word is fresh, after asking GitHub again about the ones they
/// read whose word is older and about a few to find new ones.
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
    let fresh = |at: f64| now - at <= access::GITHUB_SECONDS as f64;
    let word = |r: &String| kept.get(r).copied();
    // The ones they read whose word is older, newest activity first, as many as can be shown.
    let again = candidates
        .iter()
        .filter(|r| word(r).is_some_and(|(reads, at)| reads && !fresh(at)))
        .take(SHOWN);
    let unknown = candidates.iter().filter(|r| word(r).is_none());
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
    // `access::word` keeps what GitHub says of each in `readable`.
    let said = join_all(asked.iter().map(async |repo| {
        access::sees(env, config, viewer, repo, Asking::GitHub)
            .await
            .ok()
            .flatten()
    }))
    .await;
    let said: HashMap<String, Option<bool>> =
        asked.iter().map(|r| (*r).clone()).zip(said).collect();
    Ok(candidates
        .into_iter()
        .filter(|repo| match said.get(repo) {
            Some(reads) => *reads == Some(true),
            None => word(repo).is_some_and(|(reads, at)| reads && fresh(at)),
        })
        .take(SHOWN)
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
                Standing::Failed | Standing::Cancelled | Standing::Conflict => watched.failing += 1,
                Standing::None | Standing::Running | Standing::Passed => {}
            }
            let theirs = author.is_some_and(|a| a.eq_ignore_ascii_case(&person.login));
            let for_them = listed.work.pull.is_some()
                && (((listed.pictures > 0 || listed.notes > 0) && role >= Role::Write)
                    || (listed.weakened && role == Role::Admin));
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
