//! The home page: `/` is the app, which asks `GET /api/v2/home` what to show a signed in person
//! (what waits for them, their own works, the repositories they may see) and shows anyone else
//! what Fearlezz is with a way to sign in.
//!
//! The repositories are those the host holds works of, newest activity first, each kept only
//! when GitHub says the person may read it, on its word kept like every other. Closed pull
//! requests are left out: nothing waits on them any more.

use fearlezz_proof::events::{Home, Listed, Standing, Watched};
use fearlezz_proof::review::Role;
use serde::Deserialize;
use worker::{Env, Headers, Request, Response};

use crate::access::{self, Asking, Person, Viewer};
use crate::repository::{self, Owned};
use crate::{Answer, Config, Refusal, pages, session};

/// How many repositories the home page asks GitHub about at most, newest activity first.
const REPOSITORIES: u32 = 30;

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
    let viewer = Viewer::Person(person);
    let mut home = Home {
        login: person.login.clone(),
        waits: Vec::new(),
        mine: Vec::new(),
        repositories: Vec::new(),
    };
    for RepoRow { repo } in repos {
        // GitHub shows them nothing of it, or cannot say now: it is not theirs to see here.
        if !matches!(
            access::sees(env, config, viewer, &repo, Asking::GitHub).await,
            Ok(Some(true))
        ) {
            continue;
        }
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
