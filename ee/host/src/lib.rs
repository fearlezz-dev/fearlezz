//! The proof host: takes the runs CI streams (OIDC authenticated, files stored by content in
//! R2, records in D1) and shows each piece of work live to the people GitHub lets read its
//! repository, who review it there: a verdict per picture with notes of what should change, an
//! admin's accept of a weakening. The CLI reads what waits with a token of its own, and with it
//! streams the developer's local runs, shown unproven and never reviewed.
//! The host is the authority for review and writes it to GitHub as the app. `ee/README.md` is
//! the protocol.
//!
//! It answers on two origins. The app origin holds sign in, the API, the pages (the app in
//! `ee/app`, served from static assets: a work's page, a repository's list of works, and a
//! work's page through a share link, which only views) and their live connections, each held by
//! a Durable Object of the work or the repository; the files origin serves the runs' files,
//! which CI wrote, so nothing of them ever runs where the session cookie lives, and at stable
//! addresses the newest proven pictures of a repository's default branch, for its README, docs or
//! website.

mod access;
mod admin;
mod api;
mod asks;
mod cache;
mod cli;
mod crypto;
mod files;
mod github;
mod health;
mod home;
mod jobs;
mod notes;
mod oidc;
mod outbox;
mod pages;
mod push;
mod reconcile;
mod repository;
mod review;
mod room;
mod say;
mod session;
mod settings;
mod share;
mod showcase;
#[expect(
    missing_docs,
    reason = "the durable_object macro writes the space's public methods without docs"
)]
mod space;
#[cfg(feature = "test-hooks")]
mod test_hooks;
mod webhook;
mod work;

pub use room::WorkRoom;
pub use space::SpaceRoom;
use worker::{Env, Request, Response, Result, event};

/// The host's schedule (`wrangler.toml`): stores the repositories the app is installed on with
/// their default branches, and a watchdog that wakes the rooms of works whose due time passed
/// while their alarm never ran (`reconcile::watchdog`). Everything else the host asks GitHub,
/// each work's room asks on its own alarm.
#[event(scheduled)]
async fn scheduled(_event: worker::ScheduledEvent, env: Env, _ctx: worker::ScheduleContext) {
    let stored = async {
        let config = Config::from(&env)?;
        repository::refresh(&env, &config).await
    };
    if let Err(error) = stored.await {
        worker::console_error!("the installed repositories were not stored: {error}");
    }
    if let Err(error) = reconcile::watchdog(&env).await {
        worker::console_error!("the rooms of overdue works were not woken: {error}");
    }
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: worker::Context) -> Result<Response> {
    let config = Config::from(&env)?;
    let path = req.path();
    // API callers and the live connection read JSON; people read text.
    let json = path.starts_with("/api/") || path.starts_with("/live/");
    let on_files = req.url()?.origin().ascii_serialization() == config.files_origin;
    let answer = if on_files {
        files::serve(&req, &env, &config, &path).await
    } else {
        route(req, &env, &config, &path).await
    };
    match answer {
        Ok(response) => Ok(response),
        Err(refusal) => refusal.response(json && !on_files),
    }
}

async fn route(req: Request, env: &Env, config: &Config, path: &str) -> Answer {
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let method = req.method().to_string();
    match (method.as_str(), segments.as_slice()) {
        ("GET", ["api", "v2", "installed"]) => api::installed(&req, env, config).await,
        ("POST", ["api", "v2", "runs"]) => api::open(req, env, config).await,
        ("POST", ["api", "v2", "runs", run, "checks"]) => api::step(req, env, config, run).await,
        ("POST", ["api", "v2", "runs", run, "weakenings"]) => {
            api::weakenings(req, env, config, run).await
        }
        ("POST", ["api", "v2", "runs", run, "done"]) => api::done(req, env, config, run).await,
        ("PUT", ["api", "v2", "blobs", sha256]) => api::blob(req, env, config, sha256).await,
        ("GET", ["api", "v2", "runs", run, "approved"]) => {
            api::approved(&req, env, config, run).await
        }
        ("GET", ["api", "v2", "runs", run, "blobs", sha256]) => {
            api::approved_blob(&req, env, config, run, sha256).await
        }
        ("GET", ["api", "v2", "runs", run, "grant"]) => pages::grant(&req, env, config, run).await,
        ("POST", ["api", "v2", "runs", run, "verdicts"]) => {
            say::verdict(req, env, config, run).await
        }
        ("DELETE", ["api", "v2", "runs", run, "verdicts"]) => {
            say::withdraw(req, env, config, run).await
        }
        ("POST", ["api", "v2", "runs", run, "accept"]) => say::accept(req, env, config, run).await,
        ("POST", ["api", "v2", "runs", run, "notes"]) => notes::make(req, env, config, run).await,
        ("PATCH", ["api", "v2", "notes", note]) => notes::edit(req, env, config, note).await,
        ("POST", ["api", "v2", "notes", note, "resolve"]) => {
            notes::resolve(req, env, config, note).await
        }
        ("GET", ["api", "v2", "cli"]) => cli::versions(env, config).await,
        ("GET", ["api", "v2", "home"]) => home::data(&req, env, config).await,
        ("GET", ["api", "v2", "landing"]) => health::landing(env, config).await,
        ("GET", ["api", "v2", "health", owner, repo]) => {
            health::health(&req, env, config, owner, repo).await
        }
        ("POST", ["api", "v2", "login", "device"]) => cli::device(config).await,
        ("POST", ["api", "v2", "login", "token"]) => cli::token(req, env, config).await,
        ("DELETE", ["api", "v2", "login"]) => cli::logout(&req, env, config).await,
        ("GET", ["api", "v2", "work", owner, repo, branch @ ..]) => {
            cli::feedback(&req, env, config, owner, repo, branch).await
        }
        ("GET", ["api", "v2", "runs", run, "files", path @ ..]) if !path.is_empty() => {
            cli::file(&req, env, config, run, path).await
        }
        ("GET", ["api", "v2", "viewer", owner, repo]) => {
            say::viewer(&req, env, config, owner, repo).await
        }
        ("POST", ["api", "v2", "shares"]) => share::make(req, env, config).await,
        ("GET", ["api", "v2", "shares"]) => share::list(&req, env, config).await,
        ("POST", ["api", "v2", "shares", id, "revoke"]) => {
            share::revoke(req, env, config, id).await
        }
        ("GET", ["api", "v2", "admin", owner, repo]) => {
            admin::data(&req, env, config, owner, repo).await
        }
        ("POST", ["api", "v2", "check"]) => admin::check(req, env, config).await,
        ("POST", ["api", "v2", "owed", "send"]) => admin::send(req, env, config).await,
        ("GET", ["api", "v2", "settings"]) => settings::data(&req, env, config).await,
        ("POST", ["api", "v2", "settings", "sign-out"]) => {
            settings::sign_out(req, env, config).await
        }
        #[cfg(feature = "test-hooks")]
        ("POST", ["__test", "sql"]) => test_hooks::sql(req, env).await,
        #[cfg(feature = "test-hooks")]
        ("POST", ["__test", "rows"]) => test_hooks::rows(req, env).await,
        #[cfg(feature = "test-hooks")]
        ("GET", ["__test", "plans"]) => test_hooks::plans(env).await,
        #[cfg(feature = "test-hooks")]
        ("POST", ["__test", "query"]) => test_hooks::query(req, env).await,
        #[cfg(feature = "test-hooks")]
        ("POST", ["__test", "push", "encrypt"]) => test_hooks::push_encrypt(req).await,
        #[cfg(feature = "test-hooks")]
        ("POST", ["__test", "push", "vapid"]) => test_hooks::push_vapid(req, config).await,
        #[cfg(feature = "test-hooks")]
        ("POST", ["__test", "space", "clock"]) => {
            space::test_hook(req, env, config, "/__test/clock").await
        }
        #[cfg(feature = "test-hooks")]
        ("GET" | "POST", ["__test", "space", "alarm"]) => {
            space::test_hook(req, env, config, "/__test/alarm").await
        }
        ("POST", ["api", "track", "v1", "signals"]) => space::signals(req, env, config).await,
        ("GET", ["api", "track", "v1", "board"]) => space::board(&req, env, config).await,
        ("GET", ["api", "track", "v1", "inbox"]) => space::inbox(&req, env, config).await,
        ("POST", ["api", "track", "v1", "waits", id, "answer"]) => {
            let path = format!("/answer?id={}", space::id(id)?);
            space::say(req, env, config, &path).await
        }
        ("GET", ["api", "track", "v1", "efforts"]) => space::efforts(&req, env, config).await,
        ("GET", ["api", "track", "v1", "recent"]) => space::recent(&req, env, config).await,
        ("POST", ["api", "track", "v1", "efforts"]) => {
            space::say(req, env, config, "/efforts").await
        }
        ("GET", ["api", "track", "v1", "efforts", id]) => {
            space::effort(&req, env, config, id).await
        }
        ("POST", ["api", "track", "v1", "efforts", id, "links"]) => {
            let path = format!("/link?from={}", space::id(id)?);
            space::say(req, env, config, &path).await
        }
        ("POST", ["api", "track", "v1", "efforts", id, "done"]) => {
            let path = format!("/done?id={}", space::id(id)?);
            space::say(req, env, config, &path).await
        }
        ("POST", ["api", "track", "v1", "attachments"]) => {
            space::say(req, env, config, "/attach").await
        }
        ("GET", ["api", "track", "v1", "companion"]) => space::companion(&req, env, config).await,
        ("POST", ["api", "track", "v1", "status"]) => space::say(req, env, config, "/status").await,
        ("POST", ["api", "track", "v1", "full-send"]) => {
            space::say(req, env, config, "/full-send").await
        }
        ("GET", ["api", "track", "v1", "push", "key"]) => push::key(config).await,
        ("GET", ["api", "track", "v1", "push"]) => push::list(&req, env, config).await,
        ("POST", ["api", "track", "v1", "push", "browsers"]) => {
            push::subscribe(req, env, config).await
        }
        ("POST", ["api", "track", "v1", "push", "browsers", id, "off"]) => {
            push::off(req, env, config, id).await
        }
        ("POST", ["api", "track", "v1", "push", "preferences"]) => {
            space::say(req, env, config, "/push/preferences").await
        }
        ("POST", ["api", "track", "v1", "push", "test"]) => {
            space::say(req, env, config, "/push/test").await
        }
        // The service worker's scope is the folder it is served from, so it is served at the
        // root; a phone needs the manifest to open the page from its home screen.
        ("GET", ["sw.js"]) => pages::asset(env, "sw.js", "text/javascript; charset=utf-8").await,
        ("GET", ["manifest.webmanifest"]) => {
            pages::asset(env, "manifest.webmanifest", "application/manifest+json").await
        }
        ("POST", ["api", "github", "webhook"]) => webhook::receive(req, env, config).await,
        ("GET", [""]) => home::page(&req, env, config).await,
        ("GET", ["login"]) => session::login(&req, config).await,
        ("GET", ["callback"]) => session::callback(&req, env, config).await,
        ("GET", ["logout"]) => session::logout(&req, env).await,
        ("GET", ["board"]) => space::page(&req, env, config, "/board").await,
        ("GET", ["recent"]) => space::page(&req, env, config, "/recent").await,
        // The home page's list of works and repositories, now that `/` is what needs the person.
        ("GET", ["repositories"]) => home::page(&req, env, config).await,
        ("GET", ["-", "efforts", id]) => space::effort_page(&req, env, config, id).await,
        ("GET", ["settings"]) => settings::page(&req, env, config).await,
        ("GET", ["live", "board"]) => space::live(&req, env, config).await,
        // A GitHub owner never starts with a dash, so `/-/` names no repository.
        ("GET", ["-", "share", token]) => share::page(env, config, token).await,
        ("GET", ["live", "-", "share", token]) => share::live(&req, env, config, token).await,
        ("GET", ["live", owner, repo]) => repository::live(&req, env, config, owner, repo).await,
        ("GET", ["live", owner, repo, rest @ ..]) => match pages::place(rest) {
            Some(place) => pages::live(&req, env, config, owner, repo, &place).await,
            None => Err(not_found()),
        },
        ("GET", [owner, repo]) => repository::page(&req, env, config, owner, repo).await,
        ("GET", [owner, repo, rest @ ..]) => match pages::place(rest) {
            Some(place) => pages::page(&req, env, config, owner, repo, &place).await,
            None => Err(not_found()),
        },
        _ => Err(not_found()),
    }
}

/// What a request gets: a response, or a refusal with its status.
pub type Answer = std::result::Result<Response, Refusal>;

#[derive(Debug)]
pub struct Refusal {
    status: u16,
    message: String,
}

impl Refusal {
    /// Whether it says there is nothing here, which is also what someone who may not see it gets.
    pub(crate) fn is_not_found(&self) -> bool {
        self.status == 404
    }

    pub fn new(status: u16, message: impl Into<String>) -> Refusal {
        Refusal {
            status,
            message: message.into(),
        }
    }

    /// API callers read JSON; people read text.
    fn response(&self, json: bool) -> Result<Response> {
        let response = if json {
            Response::from_json(&serde_json::json!({"error": self.message}))?
        } else {
            Response::ok(self.message.clone())?
        };
        Ok(response.with_status(self.status))
    }

    /// Whether it asks to sign in first: a page answers it by sending the person to sign in.
    pub(crate) fn asks_sign_in(&self) -> bool {
        self.status == 401
    }

    /// The refusal as a write gives it: a repository its asker must sign in to see is not found,
    /// so a write confirms nothing a read would not.
    pub(crate) fn hidden(self) -> Refusal {
        if self.asks_sign_in() {
            not_found()
        } else {
            self
        }
    }
}

/// What the host answers for anything that is not there, or that the asker may not know is.
pub fn not_found() -> Refusal {
    Refusal::new(404, "not found")
}

impl From<worker::Error> for Refusal {
    fn from(error: worker::Error) -> Refusal {
        worker::console_error!("{error}");
        Refusal::new(500, "the proof host failed; try again")
    }
}

impl From<serde_json::Error> for Refusal {
    fn from(error: serde_json::Error) -> Refusal {
        worker::Error::from(error).into()
    }
}

/// Every setting, from wrangler vars and secrets.
pub struct Config {
    /// Where people sign in and CI streams its runs, and where the links the host hands out
    /// point.
    pub app_origin: String,
    /// Where the runs' files are served from: another site than the app origin.
    pub files_origin: String,
    /// The host's origin, the `aud` CI asks its OIDC token for.
    pub audience: String,
    pub oidc_issuer: String,
    pub oidc_jwks: String,
    pub github_api: String,
    /// Where people sign in: GitHub's web origin.
    pub github_web: String,
    /// The GitHub App's client id: its OAuth client and the issuer of its JWTs.
    pub client_id: String,
    pub install_url: String,
    pub client_secret: String,
    /// The app's private key, PEM.
    pub app_key: String,
    /// Seals the sign in cookie and the grants of the files origin.
    pub signing_key: String,
    /// What GitHub signs the app's webhooks with.
    pub webhook_secret: String,
    /// The lowest version of the CLI whose runs the host takes.
    pub cli_minimum: String,
    /// The repository whose proof the landing page shows, `owner/name`: the host's own.
    pub showcase_repository: String,
    /// The VAPID key that signs browser pushes, PKCS#8 PEM of a P-256 key (`VAPID_KEY`);
    /// without it the host pushes nothing.
    pub vapid_key: Option<String>,
}

/// Every setting but the secrets, which never reach a log.
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("app_origin", &self.app_origin)
            .field("files_origin", &self.files_origin)
            .field("audience", &self.audience)
            .field("oidc_issuer", &self.oidc_issuer)
            .field("oidc_jwks", &self.oidc_jwks)
            .field("github_api", &self.github_api)
            .field("github_web", &self.github_web)
            .field("client_id", &self.client_id)
            .field("install_url", &self.install_url)
            .field("cli_minimum", &self.cli_minimum)
            .field("showcase_repository", &self.showcase_repository)
            .finish_non_exhaustive()
    }
}

impl Config {
    fn from(env: &Env) -> Result<Config> {
        let var = |name: &str| env.var(name).map(|v| v.to_string());
        let secret = |name: &str| env.secret(name).map(|v| v.to_string());
        // Origins compare as the URL parser prints them: without a trailing slash.
        let origin = |name: &str| var(name).map(|v| v.trim_end_matches('/').to_owned());
        Ok(Config {
            app_origin: origin("APP_ORIGIN")?,
            files_origin: origin("FILES_ORIGIN")?,
            audience: var("AUDIENCE")?,
            oidc_issuer: var("OIDC_ISSUER")?,
            oidc_jwks: var("OIDC_JWKS")?,
            github_api: var("GITHUB_API")?,
            github_web: var("GITHUB_WEB")?,
            client_id: var("GITHUB_CLIENT_ID")?,
            install_url: var("INSTALL_URL")?,
            client_secret: secret("GITHUB_CLIENT_SECRET")?,
            app_key: secret("GITHUB_APP_KEY")?,
            signing_key: secret("SIGNING_KEY")?,
            webhook_secret: secret("WEBHOOK_SECRET")?,
            cli_minimum: var("CLI_MINIMUM")?,
            showcase_repository: var("SHOWCASE_REPOSITORY")?,
            vapid_key: secret("VAPID_KEY")
                .ok()
                .filter(|key| !key.trim().is_empty()),
        })
    }
}

/// Seconds since the epoch, by the runtime's clock.
pub fn now() -> i64 {
    (js_sys::Date::now() / 1000.0) as i64
}

/// A repository as the host keys it: GitHub ignores case, so the host does too.
pub fn repo_key(owner: &str, name: &str) -> String {
    format!("{owner}/{name}").to_lowercase()
}
