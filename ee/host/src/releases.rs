//! A repository's published releases, at `GET /api/v2/releases/<owner>/<repo>`, for whoever may
//! read the repository. GitHub is asked as the app, and its answer kept a few minutes: the
//! newest releases (`listed`), or that GitHub does not show them to the app (`unavailable`). A
//! GitHub that says nothing is an error to try again, never an empty list.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use worker::{Env, Headers, Request, Response, js_sys};

use crate::access::{self, Action, GITHUB_SECONDS, Viewer};
use crate::{Answer, Config, cache, github, repo_key, session};

/// How many releases the page lists; the rest are on GitHub.
const SHOWN: usize = 10;

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Releases {
    /// The newest published ones, newest first, and whether there are more.
    Listed { releases: Vec<Release>, more: bool },
    /// The app is not installed there, or GitHub does not let it see them.
    Unavailable,
}

#[derive(Serialize, Deserialize)]
struct Release {
    tag: String,
    /// Its tag when it has no name of its own.
    name: String,
    /// In seconds since the epoch.
    published: f64,
    prerelease: bool,
    /// Its page on GitHub.
    url: String,
}

impl Release {
    /// A release as GitHub lists it; None for one that is not published. GitHub lists drafts to
    /// an app that may write contents, as this one may, and who reads a repository may not know
    /// of them.
    fn published(listed: &Value) -> Option<Release> {
        if listed["draft"].as_bool() != Some(false) {
            return None;
        }
        let published = js_sys::Date::parse(listed["published_at"].as_str()?) / 1000.0;
        let tag = listed["tag_name"].as_str()?;
        let name = listed["name"].as_str().map(str::trim);
        Some(Release {
            tag: tag.to_owned(),
            name: name.filter(|n| !n.is_empty()).unwrap_or(tag).to_owned(),
            published: published.is_finite().then_some(published)?,
            prerelease: listed["prerelease"].as_bool().unwrap_or_default(),
            url: listed["html_url"].as_str()?.to_owned(),
        })
    }
}

pub(crate) async fn releases(
    req: &Request,
    env: &Env,
    config: &Config,
    owner: &str,
    name: &str,
) -> Answer {
    let repo = repo_key(owner, name);
    let person = session::read(req, env).await?;
    let read_it = Action::Read { work: None };
    access::can(env, config, Viewer::of(person.as_ref()), read_it, &repo).await?;
    let releases = of(env, config, &repo).await?;
    let headers = Headers::new();
    headers.set("Cache-Control", "no-store")?;
    Ok(Response::from_json(&releases)?.with_headers(headers))
}

/// The releases of the repository `repo` (lowercased). Only a list is kept: once the app may see
/// them, the next look says so.
async fn of(env: &Env, config: &Config, repo: &str) -> worker::Result<Releases> {
    let key = format!("releases:{repo}");
    if let Some(kept) = cache::get(env, &key).await? {
        return Ok(serde_json::from_str(&kept)?);
    }
    let Some(listed) = github::releases(config, repo).await? else {
        return Ok(Releases::Unavailable);
    };
    let mut releases: Vec<Release> = listed.iter().filter_map(Release::published).collect();
    // GitHub lists them by when their commit was made.
    releases.sort_by(|a, b| b.published.total_cmp(&a.published));
    let more = releases.len() > SHOWN;
    releases.truncate(SHOWN);
    let releases = Releases::Listed { releases, more };
    cache::put(
        env,
        &key,
        &serde_json::to_string(&releases)?,
        GITHUB_SECONDS,
    )
    .await?;
    Ok(releases)
}
