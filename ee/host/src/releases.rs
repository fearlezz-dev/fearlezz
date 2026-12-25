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

/// How many of GitHub's pages are read for them, at most.
const PAGES: usize = 10;

/// How long it is kept that GitHub does not show them: short, since installing the app or
/// giving it access should show soon.
const UNAVAILABLE_SECONDS: i64 = 60;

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

/// The releases of the repository `repo` (lowercased), as kept or as GitHub says now. What was
/// kept in a shape this host does not read counts as not kept.
async fn of(env: &Env, config: &Config, repo: &str) -> worker::Result<Releases> {
    let key = format!("releases:{repo}");
    if let Some(kept) = cache::get(env, &key).await?
        && let Ok(releases) = serde_json::from_str(&kept)
    {
        return Ok(releases);
    }
    let releases = asked(config, repo).await?;
    let seconds = match releases {
        Releases::Listed { .. } => GITHUB_SECONDS,
        Releases::Unavailable => UNAVAILABLE_SECONDS,
    };
    cache::put(env, &key, &serde_json::to_string(&releases)?, seconds).await?;
    Ok(releases)
}

/// The releases of `repo` as GitHub lists them now, read on past drafts until there are more
/// than the page shows or none are left.
async fn asked(config: &Config, repo: &str) -> worker::Result<Releases> {
    let mut releases: Vec<Release> = Vec::new();
    for page in 1.. {
        if page > PAGES {
            // What is left may hold a published one, so no list is said to be all.
            return Err(format!("{repo} lists too many drafts to find its releases").into());
        }
        let Some(read) = github::releases(config, repo, page).await? else {
            return Ok(Releases::Unavailable);
        };
        releases.extend(read.listed.iter().filter_map(Release::published));
        if releases.len() > SHOWN || !read.full {
            break;
        }
    }
    // GitHub lists them by when their commit was made, so these are the newest of the pages read:
    // one just published of a commit older than all of those is not among them.
    releases.sort_by(|a, b| b.published.total_cmp(&a.published));
    let more = releases.len() > SHOWN;
    releases.truncate(SHOWN);
    Ok(Releases::Listed { releases, more })
}
