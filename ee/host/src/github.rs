//! What the host asks GitHub and writes there: whether the app is installed on a repository,
//! whether a repository is public or a person may read it, what a person may do on it, who
//! signed in, and, as the app, its check runs and pull request comments, whether a pull request
//! merges, and running a failed Actions job again.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use worker::{AbortSignal, Fetch, Headers, Method, Request, RequestInit, Result};

use fearlezz_proof::review::Role;
use fearlezz_proof::starts;

use crate::{Config, crypto, now};

/// GitHub's answer: its status, JSON body, and how many seconds it asks to wait before the
/// same call again (`Retry-After`, or the reset of a spent rate limit).
struct Reply {
    status: u16,
    body: Value,
    retry_after: Option<u64>,
    /// The ETag of the body, to ask with again (`kept`).
    etag: Option<String>,
    /// How many bytes the body was as GitHub sent it.
    size: usize,
}

impl Reply {
    /// Whether GitHub said nothing to the question: it failed itself (`5xx`) or limited the
    /// rate (`429`, or `403` asking to wait or saying it is a rate limit). Such an answer is
    /// never read as a no: the caller gets an error, which it tries again or reports as try
    /// again, and keeps nothing of it.
    fn silent(&self) -> bool {
        // GitHub's secondary rate limit may come as a `403` with no header to wait by, only
        // its message saying so.
        let limited = || {
            self.body["message"]
                .as_str()
                .is_some_and(|message| message.to_lowercase().contains("rate limit"))
        };
        self.status >= 500
            || self.status == 429
            || (self.status == 403 && (self.retry_after.is_some() || limited()))
    }

    /// The error of an answer that says nothing to `what`.
    fn unanswered(&self, what: &str) -> worker::Error {
        worker::Error::RustError(format!("GitHub answered {} for {what}", self.status))
    }

    /// GitHub's OAuth answer: its `access_token` when it gave one, its `error` when it refused,
    /// and an error when it said neither (a failure or rate limit, or a body without either).
    fn oauth(&self, what: &str) -> Result<std::result::Result<&Value, &str>> {
        if !self.silent() {
            if self.body["access_token"].is_string() {
                return Ok(Ok(&self.body));
            }
            if let Some(error) = self.body["error"].as_str() {
                return Ok(Err(error));
            }
        }
        Err(self.unanswered(what))
    }
}

/// What every call to GitHub carries: it gives up after 10 seconds, so a GitHub that hangs
/// never holds the host.
pub fn timeout() -> AbortSignal {
    AbortSignal::from(web_sys::AbortSignal::timeout_with_u32(10_000))
}

async fn call(
    method: Method,
    url: &str,
    auth: Option<&str>,
    body: Option<&Value>,
) -> Result<Reply> {
    send(method, url, auth, body, None).await
}

thread_local! {
    /// GitHub's last answer to each GET `kept` made, by token and URL, with its ETag, kept in
    /// memory only, and how many bytes the kept answers were as sent: asked again with
    /// `If-None-Match`, an unchanged one is a `304`, which costs no rate limit. Past
    /// `KEPT_BYTES` the isolate starts over, which also drops answers kept for tokens no longer
    /// used.
    static KEPT: std::cell::RefCell<(std::collections::HashMap<(String, String), (String, Value, usize)>, usize)> =
        std::cell::RefCell::default();
}

/// How many bytes of GitHub's answers, as sent, an isolate keeps for `kept`.
const KEPT_BYTES: usize = 4 * 1024 * 1024;

/// `GET url` as the app with installation token `token`, asking with the ETag of the answer
/// kept from before: an unchanged object comes back from memory, at no rate limit cost.
async fn kept(url: &str, token: &str) -> Result<Reply> {
    let key = (token.to_owned(), url.to_owned());
    let held = KEPT.with(|kept| kept.borrow().0.get(&key).cloned());
    let etag = held.as_ref().map(|(etag, _, _)| etag.as_str());
    let reply = send(Method::Get, url, Some(token), None, etag).await?;
    match (reply.status, held) {
        (304, Some((etag, body, _))) => Ok(Reply {
            status: 200,
            body,
            retry_after: None,
            etag: Some(etag),
            size: 0,
        }),
        (200, _) => {
            if let Some(etag) = &reply.etag
                && reply.size <= KEPT_BYTES / 8
            {
                KEPT.with(|kept| {
                    let (answers, bytes) = &mut *kept.borrow_mut();
                    if *bytes + reply.size > KEPT_BYTES {
                        answers.clear();
                        *bytes = 0;
                    }
                    *bytes += reply.size;
                    let kept = (etag.clone(), reply.body.clone(), reply.size);
                    if let Some((_, _, replaced)) = answers.insert(key, kept) {
                        *bytes -= replaced;
                    }
                });
            }
            Ok(reply)
        }
        _ => Ok(reply),
    }
}

async fn send(
    method: Method,
    url: &str,
    auth: Option<&str>,
    body: Option<&Value>,
    if_none_match: Option<&str>,
) -> Result<Reply> {
    let headers = Headers::new();
    if let Some(etag) = if_none_match {
        headers.set("If-None-Match", etag)?;
    }
    headers.set("Accept", "application/json")?;
    headers.set("User-Agent", "fearlezz-host")?;
    headers.set("X-GitHub-Api-Version", "2022-11-28")?;
    if let Some(auth) = auth {
        headers.set("Authorization", &format!("Bearer {auth}"))?;
    }
    let mut init = RequestInit::new();
    init.with_method(method).with_headers(headers);
    if let Some(body) = body {
        init.headers.set("Content-Type", "application/json")?;
        init.with_body(Some(body.to_string().into()));
    }
    let mut response = Fetch::Request(Request::new_with_init(url, &init)?)
        .send_with_signal(&timeout())
        .await?;
    let status = response.status_code();
    let header =
        |name: &str| -> Option<i64> { response.headers().get(name).ok()??.trim().parse().ok() };
    let retry_after = match (
        header("Retry-After"),
        header("X-RateLimit-Remaining"),
        header("X-RateLimit-Reset"),
    ) {
        (Some(seconds), _, _) => Some(u64::try_from(seconds).unwrap_or(0)),
        (None, Some(0), Some(reset)) => Some(u64::try_from(reset - now()).unwrap_or(0)),
        _ => None,
    };
    // An installation token GitHub no longer takes (the app was suspended or reinstalled) is
    // not kept, so the next call asks for a new one.
    if status == 401
        && let Some(auth) = auth
    {
        TOKENS.with(|tokens| tokens.borrow_mut().retain(|_, (token, _)| token != auth));
    }
    let etag = response.headers().get("ETag").ok().flatten();
    // An answer whose body never came whole (the budget ran out after its status) says
    // nothing: it is an error the caller tries again or reports, never an empty answer it
    // would read as a no.
    let text = response.text().await.map_err(|error| {
        worker::Error::RustError(format!(
            "GitHub's answer {status} did not arrive whole: {error}"
        ))
    })?;
    let body = match serde_json::from_str(&text) {
        Ok(body) => body,
        Err(error) if (200..300).contains(&status) && !text.trim().is_empty() => {
            return Err(worker::Error::RustError(format!(
                "GitHub's answer {status} is no JSON: {error}"
            )));
        }
        // A failure's body may be a page rather than JSON; its status says what it is.
        Err(_) => Value::Null,
    };
    Ok(Reply {
        status,
        body,
        retry_after,
        etag,
        size: text.len(),
    })
}

/// A JWT the app signs to speak as itself: short lived, backdated a minute for clock drift, as
/// GitHub asks.
async fn app_jwt(config: &Config) -> Result<String> {
    let header = json!({"alg": "RS256", "typ": "JWT"});
    let now = now();
    let claims = json!({"iat": now - 60, "exp": now + 540, "iss": config.client_id});
    let signed = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header.to_string()),
        URL_SAFE_NO_PAD.encode(claims.to_string())
    );
    let key = crypto::rsa_private_key(&config.app_key).await?;
    let signature = crypto::rs256_sign(&key, signed.as_bytes()).await?;
    Ok(format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

/// Whether `segment` may be an owner or a repository name as GitHub spells them: letters,
/// digits, `.`, `_` and `-`, never `.` or `..`. Anything else is never put in a URL to GitHub,
/// where it could name another path of its API.
pub(crate) fn named(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Whether `repo` is `owner/name`, each part `named`.
fn repository(repo: &str) -> bool {
    repo.split_once('/')
        .is_some_and(|(owner, name)| named(owner) && named(name))
}

/// The app's installation on a repository, if it is installed there; None for a name GitHub
/// could not have.
pub async fn installation(config: &Config, repo: &str) -> Result<Option<u64>> {
    if !repository(repo) {
        return Ok(None);
    }
    let jwt = app_jwt(config).await?;
    let url = format!("{}/repos/{repo}/installation", config.github_api);
    let reply = call(Method::Get, &url, Some(&jwt), None).await?;
    match reply.status {
        200 if reply.body["id"].is_u64() => Ok(reply.body["id"].as_u64()),
        404 => Ok(None),
        _ => Err(reply.unanswered(&format!("the installation on {repo}"))),
    }
}

/// The tag of the newest release of the public repository `repo`, asked as the app where it is
/// installed there (GitHub limits calls without a token by address, which Workers share);
/// None when it has none.
pub(crate) async fn latest_release(config: &Config, repo: &str) -> Result<Option<String>> {
    let token = installation_token(config, repo).await?;
    let url = format!("{}/repos/{repo}/releases/latest", config.github_api);
    let reply = call(Method::Get, &url, token.as_deref(), None).await?;
    match reply.status {
        200 => Ok(reply
            .body
            .get("tag_name")
            .and_then(Value::as_str)
            .map(str::to_owned)),
        404 => Ok(None),
        status => Err(worker::Error::RustError(format!(
            "GitHub answered {status} for the newest release of {repo}"
        ))),
    }
}

/// One page, from 1, of the releases of `repo` as GitHub lists them to the app, drafts among
/// them.
pub(crate) struct ReleasePage {
    pub(crate) listed: Vec<Value>,
    /// Whether there may be another page after it.
    pub(crate) full: bool,
}

/// Page `page` of the releases of `repo`; None when the app is not installed there or GitHub
/// does not show it them. Any other answer is an error.
pub(crate) async fn releases(
    config: &Config,
    repo: &str,
    page: usize,
) -> Result<Option<ReleasePage>> {
    let Some(token) = installation_token(config, repo).await? else {
        return Ok(None);
    };
    let url = format!(
        "{}/repos/{repo}/releases?per_page={PAGE}&page={page}",
        config.github_api
    );
    let reply = call(Method::Get, &url, Some(&token), None).await?;
    match (reply.status, reply.body.as_array()) {
        (200, Some(listed)) => Ok(Some(ReleasePage {
            listed: listed.clone(),
            full: listed.len() == PAGE,
        })),
        (403 | 404 | 451, _) if !reply.silent() => Ok(None),
        _ => Err(reply.unanswered(&format!("the releases of {repo}"))),
    }
}

/// Whether anyone may read a repository. Only the app can tell for someone without a session;
/// a repository it is not installed on, or that is gone, counts as private. An answer that
/// does not say is an error.
pub async fn public(config: &Config, repo: &str) -> Result<bool> {
    let Some(body) = as_app(config, repo).await? else {
        return Ok(false);
    };
    body["private"]
        .as_bool()
        .map(|private| !private)
        .ok_or_else(|| {
            worker::Error::RustError(format!("GitHub did not say whether {repo} is private"))
        })
}

/// A repository the app is installed on, as GitHub lists it to the app.
pub(crate) struct Installed {
    /// `owner/name` in lower case, as the host keys it.
    pub repo: String,
    pub installation: u64,
    /// Empty when GitHub names none.
    pub default_branch: String,
}

/// How many items GitHub lists on one page, at most.
const PAGE: usize = 100;

/// Every repository the app is installed on: each installation that is not suspended, then each
/// one's repositories, page by page. An installation removed while it is listed has none. One
/// installation GitHub otherwise fails to list fails the whole, so a caller never takes a
/// partial list for what is installed.
pub(crate) async fn installed(config: &Config) -> Result<Vec<Installed>> {
    let jwt = app_jwt(config).await?;
    let mut installations = Vec::new();
    for page in 1.. {
        let url = format!(
            "{}/app/installations?per_page={PAGE}&page={page}",
            config.github_api
        );
        let listed = listing(&url, &jwt, None).await?;
        let full = listed.len() == PAGE;
        // A suspended installation gets no token, and shows nothing of its repositories.
        installations.extend(
            listed
                .iter()
                .filter(|i| i.get("suspended_at").is_none_or(Value::is_null))
                .filter_map(|i| i["id"].as_u64()),
        );
        if !full {
            break;
        }
    }
    // Every installation at once: a schedule never waits for them one after another.
    let listed = futures_util::future::join_all(
        installations
            .into_iter()
            .map(async |installation| repositories(config, &jwt, installation).await),
    )
    .await;
    let mut repos = Vec::new();
    for listed in listed {
        repos.extend(listed?);
    }
    Ok(repos)
}

/// Every repository of the app's installation `installation`, asked with a token of it, page
/// by page.
async fn repositories(config: &Config, jwt: &str, installation: u64) -> Result<Vec<Installed>> {
    let url = format!(
        "{}/app/installations/{installation}/access_tokens",
        config.github_api
    );
    let reply = call(Method::Post, &url, Some(jwt), Some(&json!({}))).await?;
    // Removed or suspended since it was listed: nothing of it is installed any more. A `403`
    // that asks to wait is a rate limit, which fails the listing so nothing stored is dropped.
    if reply.status == 404 || (reply.status == 403 && !reply.silent()) {
        return Ok(Vec::new());
    }
    let Some(token) = reply.body["token"].as_str() else {
        return Err(worker::Error::RustError(format!(
            "GitHub answered {} for a token of installation {installation}",
            reply.status
        )));
    };
    let mut repos = Vec::new();
    for page in 1.. {
        let url = format!(
            "{}/installation/repositories?per_page={PAGE}&page={page}",
            config.github_api
        );
        let listed = listing(&url, token, Some("repositories")).await?;
        let full = listed.len() == PAGE;
        repos.extend(listed.iter().filter_map(|r| {
            Some(Installed {
                repo: r["full_name"].as_str()?.to_lowercase(),
                installation,
                default_branch: r["default_branch"].as_str().unwrap_or_default().to_owned(),
            })
        }));
        if !full {
            break;
        }
    }
    Ok(repos)
}

/// One page of a GitHub listing: the body, or its field `field` when GitHub wraps the list.
async fn listing(url: &str, auth: &str, field: Option<&str>) -> Result<Vec<Value>> {
    let reply = call(Method::Get, url, Some(auth), None).await?;
    let list = match field {
        Some(field) => reply.body.get(field),
        None => Some(&reply.body),
    };
    match (reply.status, list.and_then(Value::as_array)) {
        (200, Some(list)) => Ok(list.clone()),
        (status, _) => Err(worker::Error::RustError(format!(
            "GitHub answered {status} for {url}"
        ))),
    }
}

/// GitHub's answer on a repository, as the app sees it; None when the app is not installed
/// there, may not see it (`403`, as with a token of an installation suspended since), the
/// repository is gone (`404`) or blocked (`451`). Any other answer is an error.
async fn as_app(config: &Config, repo: &str) -> Result<Option<Value>> {
    let Some(token) = installation_token(config, repo).await? else {
        return Ok(None);
    };
    let url = format!("{}/repos/{repo}", config.github_api);
    let reply = call(Method::Get, &url, Some(&token), None).await?;
    match reply.status {
        200 => Ok(Some(reply.body)),
        403 | 404 | 451 if !reply.silent() => Ok(None),
        _ => Err(reply.unanswered(repo)),
    }
}

/// What a branch name's path segments must escape in a URL to GitHub: everything but letters,
/// digits and `-`, `_`, `.`.
const BRANCH: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.');

/// Whether the branch `branch` of `repo` is there, asked as the app with its installation
/// `token` (Contents read). None when GitHub does not say (the permission not yet approved, a
/// failure) or `branch` could not be a branch, which git never names `.`, `..` or empty.
pub(crate) async fn branch_exists(
    config: &Config,
    repo: &str,
    branch: &str,
    token: &str,
) -> Result<Option<bool>> {
    let segments: Vec<&str> = branch.split('/').collect();
    if !repository(repo) || segments.iter().any(|s| matches!(*s, "" | "." | "..")) {
        return Ok(None);
    }
    let path: Vec<String> = segments
        .iter()
        .map(|s| utf8_percent_encode(s, BRANCH).to_string())
        .collect();
    // Every ref whose name starts with the one asked, so one of the same name is looked for.
    let url = format!(
        "{}/repos/{repo}/git/matching-refs/heads/{}",
        config.github_api,
        path.join("/")
    );
    let reply = kept(&url, token).await?;
    if reply.status != 200 {
        return Ok(None);
    }
    let wanted = format!("refs/heads/{branch}");
    Ok(reply
        .body
        .as_array()
        .map(|refs| refs.iter().any(|r| r["ref"].as_str() == Some(&wanted))))
}

/// How long the isolate keeps a repository's installation token: GitHub's last an hour.
const TOKEN_SECONDS: i64 = 50 * 60;

thread_local! {
    /// The installation token of each repository and when the isolate stops using it, kept in
    /// memory only: every room observing its work asks for one, and each costs GitHub two calls
    /// and two signatures.
    static TOKENS: std::cell::RefCell<std::collections::HashMap<String, (String, i64)>> =
        std::cell::RefCell::default();
}

/// A token of the app's installation on a repository, to ask GitHub as the app; None when the
/// app is not installed there or its installation is suspended (GitHub refuses the token with
/// `403`). A token is kept for most of its hour.
pub async fn installation_token(config: &Config, repo: &str) -> Result<Option<String>> {
    let now = now();
    let kept = TOKENS.with(|tokens| {
        let mut tokens = tokens.borrow_mut();
        tokens.retain(|_, (_, until)| *until > now);
        tokens.get(repo).map(|(token, _)| token.clone())
    });
    if let Some(token) = kept {
        return Ok(Some(token));
    }
    let Some(installation) = installation(config, repo).await? else {
        return Ok(None);
    };
    let jwt = app_jwt(config).await?;
    let url = format!(
        "{}/app/installations/{installation}/access_tokens",
        config.github_api
    );
    let reply = call(Method::Post, &url, Some(&jwt), Some(&json!({}))).await?;
    match reply.body["token"].as_str() {
        Some(token) => {
            TOKENS.with(|tokens| {
                tokens
                    .borrow_mut()
                    .insert(repo.to_owned(), (token.to_owned(), now + TOKEN_SECONDS));
            });
            Ok(Some(token.to_owned()))
        }
        // A suspended installation; a `403` that asks to wait is a rate limit, an error.
        None if reply.status == 403 && !reply.silent() => Ok(None),
        None => Err(worker::Error::RustError(format!(
            "GitHub answered {} for an installation token",
            reply.status
        ))),
    }
}

/// What a person's token sees of a repository.
pub enum Sight {
    /// Public, or one they may read.
    Reads,
    /// Private and not theirs, or not there: GitHub does not tell these apart. Also one GitHub
    /// refuses their token on for good, as when its organization asks for its own sign in.
    Nothing,
    /// The token no longer works.
    BadToken,
}

pub async fn sight(config: &Config, repo: &str, token: &str) -> Result<Sight> {
    #[derive(Deserialize)]
    struct Repo {
        private: bool,
        #[serde(default)]
        permissions: Permissions,
    }
    #[derive(Default, Deserialize)]
    struct Permissions {
        #[serde(default)]
        pull: bool,
    }
    let url = format!("{}/repos/{repo}", config.github_api);
    let reply = call(Method::Get, &url, Some(token), None).await?;
    Ok(match reply.status {
        200 => match serde_json::from_value::<Repo>(reply.body) {
            Ok(repo) if !repo.private || repo.permissions.pull => Sight::Reads,
            Ok(_) => Sight::Nothing,
            // An answer that does not say whether it is private says nothing of who reads it.
            Err(error) => {
                return Err(worker::Error::RustError(format!(
                    "GitHub's answer for {repo} does not say who reads it: {error}"
                )));
            }
        },
        401 => Sight::BadToken,
        404 => Sight::Nothing,
        403 | 451 if !reply.silent() => Sight::Nothing,
        // A rate limit or GitHub failing says nothing of who may read it.
        status => {
            return Err(worker::Error::RustError(format!(
                "GitHub answered {status} for {repo}"
            )));
        }
    })
}

/// Trades an OAuth code for the person's token; None when GitHub refuses the code.
pub async fn exchange(config: &Config, code: &str, redirect_uri: &str) -> Result<Option<String>> {
    let url = format!("{}/login/oauth/access_token", config.github_web);
    let body = json!({
        "client_id": config.client_id,
        "client_secret": config.client_secret,
        "code": code,
        "redirect_uri": redirect_uri,
    });
    let reply = call(Method::Post, &url, None, Some(&body)).await?;
    Ok(reply
        .oauth("a sign in code")?
        .ok()
        .and_then(|body| body["access_token"].as_str())
        .map(str::to_owned))
}

/// The person a token belongs to; None when GitHub no longer takes the token (`401`). Any
/// other answer that does not name them is an error.
pub(crate) async fn user(config: &Config, token: &str) -> Result<Option<User>> {
    let url = format!("{}/user", config.github_api);
    let reply = call(Method::Get, &url, Some(token), None).await?;
    if reply.status == 401 {
        return Ok(None);
    }
    let login = reply.body["login"].as_str().map(str::to_owned);
    let id = reply.body["id"].as_u64();
    match login.zip(id) {
        Some((login, id)) if reply.status == 200 => Ok(Some(User { login, id })),
        _ => Err(reply.unanswered("who signed in")),
    }
}

/// A GitHub user: their login, which they may change, and their id, which never changes.
pub(crate) struct User {
    pub(crate) login: String,
    pub(crate) id: u64,
}

/// What a person may do on a repository, as GitHub's collaborator permission says it with
/// their own token; None when the token no longer works. GitHub refusing to tell them (`403`,
/// `404`) is less than write; an answer that says nothing is an error.
pub async fn permission(
    config: &Config,
    repo: &str,
    login: &str,
    token: &str,
) -> Result<Option<Role>> {
    let url = format!(
        "{}/repos/{repo}/collaborators/{login}/permission",
        config.github_api
    );
    let reply = call(Method::Get, &url, Some(token), None).await?;
    Ok(match (reply.status, reply.body["permission"].as_str()) {
        (401, _) => None,
        (200, Some(permission)) => Some(Role::of(permission)),
        (403 | 404, _) if !reply.silent() => Some(Role::Less),
        _ => return Err(reply.unanswered(&format!("the role of {login} on {repo}"))),
    })
}

/// Someone with access to a repository: their user id, which never changes hands as a login may,
/// and what they may do.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Collaborator {
    pub(crate) id: u64,
    pub(crate) login: String,
    pub(crate) role: Role,
}

/// Whether the person of GitHub user id `id`, known as `login`, may write `repo`, as GitHub says
/// now to the app with installation token `token` (Metadata read). False when the login names
/// someone else by now or nobody; an error when GitHub does not say.
pub(crate) async fn writes(
    token: &str,
    config: &Config,
    repo: &str,
    login: &str,
    id: u64,
) -> Result<bool> {
    let url = format!(
        "{}/repos/{repo}/collaborators/{login}/permission",
        config.github_api
    );
    let reply = call(Method::Get, &url, Some(token), None).await?;
    match (reply.status, reply.body["permission"].as_str()) {
        (200, Some(permission)) => {
            let same = reply.body.pointer("/user/id").and_then(Value::as_u64) == Some(id);
            Ok(same && Role::of(permission) >= Role::Write)
        }
        (404, _) => Ok(false),
        _ => Err(reply.unanswered(&format!("whether {login} may write {repo}"))),
    }
}

/// Who may do what on `repo`, as GitHub lists its collaborators to the app with installation
/// `token` (Metadata read), the first hundred.
pub(crate) async fn collaborators(
    token: &str,
    config: &Config,
    repo: &str,
) -> Result<Vec<Collaborator>> {
    let url = format!(
        "{}/repos/{repo}/collaborators?per_page=100",
        config.github_api
    );
    let listed = listing(&url, token, None).await?;
    Ok(listed
        .iter()
        .filter_map(|person| {
            let login = person.get("login")?.as_str()?.to_owned();
            let can = |what: &str| {
                person.pointer(&format!("/permissions/{what}")) == Some(&Value::Bool(true))
            };
            let role = if can("admin") {
                Role::Admin
            } else if can("push") || can("maintain") {
                Role::Write
            } else {
                Role::Less
            };
            let id = person.get("id")?.as_u64()?;
            Some(Collaborator { id, login, role })
        })
        .collect())
}

/// Why GitHub did not take a write, or answer what the write needs to know: what it answered,
/// when it answered, how long it asked to wait, and the error.
pub(crate) struct Unwritten {
    pub(crate) status: Option<u16>,
    pub(crate) retry_after: Option<u64>,
    pub(crate) error: worker::Error,
}

impl Unwritten {
    /// Whether the same write may go through later: GitHub did not answer, failed itself or
    /// limited the rate (`429`, or `403` with a wait). Any other refusal (`400`, `403`, `404`,
    /// `410`, `422`: the app may not, the record is gone, or the write is wrong) fails the same
    /// way every time.
    pub(crate) fn passing(&self) -> bool {
        match self.status {
            None | Some(401 | 429) => true,
            Some(403) => self.retry_after.is_some(),
            Some(status) => !(400..500).contains(&status),
        }
    }

    /// GitHub's own message, when it answered with one: what `of` put after the path.
    pub(crate) fn said(&self) -> Option<&str> {
        self.status?;
        let worker::Error::RustError(text) = &self.error else {
            return None;
        };
        let (_, said) = text.split_once(": ")?;
        (!said.is_empty()).then_some(said)
    }

    fn of(reply: &Reply, path: &str) -> Unwritten {
        Unwritten {
            status: Some(reply.status),
            // A secondary rate limit that names no wait is waited a minute, as GitHub asks.
            retry_after: reply
                .retry_after
                .or_else(|| (reply.status == 403 && reply.silent()).then_some(60)),
            error: worker::Error::RustError(format!(
                "GitHub answered {} to {path}: {}",
                reply.status,
                reply
                    .body
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            )),
        }
    }
}

impl From<worker::Error> for Unwritten {
    fn from(error: worker::Error) -> Unwritten {
        Unwritten {
            status: None,
            retry_after: None,
            error,
        }
    }
}

/// Writes as the app with an installation token: creates (POST to `path`) or updates (PATCH)
/// one of its records on `repo`, answering the record's id.
pub(crate) async fn write(
    token: &str,
    config: &Config,
    method: Method,
    path: &str,
    body: &Value,
) -> std::result::Result<u64, Unwritten> {
    let url = format!("{}{path}", config.github_api);
    let reply = call(method, &url, Some(token), Some(body)).await?;
    match (reply.status, reply.body["id"].as_u64()) {
        (200 | 201, Some(id)) => Ok(id),
        _ => Err(Unwritten::of(&reply, path)),
    }
}

/// Merges pull request `pull` of `repo` as the app, as `body` asks (`merge_method`, the `sha`
/// it must still be at, `commit_title`): done once GitHub answers that it merged, or, when it
/// answers that it cannot, says that it already is at that head: the answer to an earlier try
/// was lost.
pub(crate) async fn merge(
    token: &str,
    config: &Config,
    repo: &str,
    pull: u64,
    body: &Value,
) -> std::result::Result<(), Unwritten> {
    let path = format!("/repos/{repo}/pulls/{pull}/merge");
    let url = format!("{}{path}", config.github_api);
    let reply = call(Method::Put, &url, Some(token), Some(body)).await?;
    match (reply.status, reply.body["merged"].as_bool()) {
        (200, Some(true)) => Ok(()),
        (405, _) => {
            let held = read(token, config, &format!("/repos/{repo}/pulls/{pull}")).await?;
            if held["merged"] == true && held["head"]["sha"] == body["sha"] {
                Ok(())
            } else {
                Err(Unwritten::of(&reply, &path))
            }
        }
        _ => Err(Unwritten::of(&reply, &path)),
    }
}

/// Reads as the app with an installation token: GitHub's answer to `GET path` when it is `200`.
async fn read(token: &str, config: &Config, path: &str) -> std::result::Result<Value, Unwritten> {
    let url = format!("{}{path}", config.github_api);
    let reply = call(Method::Get, &url, Some(token), None).await?;
    match reply.status {
        200 => Ok(reply.body),
        _ => Err(Unwritten::of(&reply, path)),
    }
}

/// The app's check run named `name` of commit `head` on `repo` whose `external_id` is
/// `external`, if GitHub holds one: a create whose answer was lost made it.
pub(crate) async fn find_check_run(
    token: &str,
    config: &Config,
    repo: &str,
    head: &str,
    name: &str,
    external: &str,
) -> std::result::Result<Option<u64>, Unwritten> {
    let name: String = utf8_percent_encode(name, BRANCH).to_string();
    let path = format!(
        "/repos/{repo}/commits/{head}/check-runs?check_name={name}&filter=all&per_page=100"
    );
    let body = read(token, config, &path).await?;
    Ok(body
        .get("check_runs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|run| run.get("external_id").and_then(Value::as_str) == Some(external))
        .and_then(|run| run.get("id")?.as_u64()))
}

/// The comment an app wrote on pull request `pull` of `repo` whose body holds `marker`, if GitHub
/// holds one: a create whose answer was lost made it. A person's comment is never taken, even one
/// that quotes the marker. Only the first hundred comments are read, where the app's comment is,
/// as the first run of the pull request made it.
pub(crate) async fn find_comment(
    token: &str,
    config: &Config,
    repo: &str,
    pull: u64,
    marker: &str,
) -> std::result::Result<Option<u64>, Unwritten> {
    let path = format!("/repos/{repo}/issues/{pull}/comments?per_page=100");
    let body = read(token, config, &path).await?;
    Ok(body
        .as_array()
        .into_iter()
        .flatten()
        .find(|comment| {
            comment.pointer("/user/type").and_then(Value::as_str) == Some("Bot")
                && comment
                    .get("body")
                    .and_then(Value::as_str)
                    .is_some_and(|body| body.contains(marker))
        })
        .and_then(|comment| comment.get("id")?.as_u64()))
}

/// The newest attempt of a workflow run, as GitHub lists the runs of a branch.
pub(crate) struct WorkflowRun {
    pub id: u64,
    pub run_attempt: u32,
    /// Where it stands, as the host keeps it (`stands`).
    pub status: String,
    pub head: String,
    /// The workflow file (`.github/workflows/proof.yml`).
    pub path: String,
    /// The repository its commit is from: a fork's for a pull request from one.
    pub from: Option<String>,
}

/// The newest workflow runs of branch `branch` of `repo`, newest first, each at its newest
/// attempt, asked as the app (Actions read).
pub(crate) async fn workflow_runs(
    token: &str,
    config: &Config,
    repo: &str,
    branch: &str,
) -> Result<Vec<WorkflowRun>> {
    let branch: String = utf8_percent_encode(branch, BRANCH).to_string();
    let url = format!(
        "{}/repos/{repo}/actions/runs?branch={branch}&per_page=30",
        config.github_api
    );
    let reply = kept(&url, token).await?;
    if reply.status != 200 {
        return Err(Unwritten::of(&reply, &url).error);
    }
    let body = reply.body;
    Ok(body
        .get("workflow_runs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|run| {
            let attempt = run.get("run_attempt").and_then(Value::as_u64).unwrap_or(1);
            let status = text(run, "/status")?;
            let conclusion = text(run, "/conclusion");
            Some(WorkflowRun {
                id: run.get("id")?.as_u64()?,
                run_attempt: u32::try_from(attempt).ok()?,
                status: stands(status, conclusion).to_owned(),
                head: text(run, "/head_sha")?.to_owned(),
                path: text(run, "/path").unwrap_or_default().to_owned(),
                from: text(run, "/head_repository/full_name").map(str::to_owned),
            })
        })
        .collect())
}

/// Which workflow runs of a repository's pull requests to list.
pub(crate) enum Runs<'a> {
    /// Those that ended as `action_required`, as GitHub says of one it holds until someone starts
    /// it.
    Held,
    /// Every one at this commit.
    At(&'a str),
}

/// The newest hundred workflow runs of `repo` a pull request started, a fork's too, asked as the
/// app (Actions read). An answer that leaves out what tells them apart is an error, never a
/// shorter list.
pub(crate) async fn pull_runs(
    token: &str,
    config: &Config,
    repo: &str,
    which: Runs<'_>,
) -> Result<Vec<starts::Run>> {
    let which = match which {
        Runs::Held => "status=action_required".to_owned(),
        Runs::At(head) => format!("head_sha={head}"),
    };
    let url = format!(
        "{}/repos/{repo}/actions/runs?event=pull_request&{which}&per_page={PAGE}",
        config.github_api
    );
    let run = |run: &Value| {
        let owned = |at: &str| text(run, at).map(str::to_owned);
        Some(starts::Run {
            id: run.get("id")?.as_u64()?,
            workflow: run.get("workflow_id")?.as_u64()?,
            event: owned("/event")?,
            status: owned("/status")?,
            conclusion: owned("/conclusion"),
            head: owned("/head_sha")?,
            branch: owned("/head_branch"),
            from: owned("/head_repository/full_name"),
            since: seconds(text(run, "/created_at")?)?,
        })
    };
    listing(&url, token, Some("workflow_runs"))
        .await?
        .iter()
        .map(run)
        .collect::<Option<_>>()
        .ok_or_else(|| unclear(&url))
}

/// The hundred most recently updated open pull requests of `repo`, asked as the app (Pull requests
/// read).
pub(crate) async fn open_pulls(
    token: &str,
    config: &Config,
    repo: &str,
) -> Result<Vec<starts::Open>> {
    let url = format!(
        "{}/repos/{repo}/pulls?state=open&sort=updated&direction=desc&per_page={PAGE}",
        config.github_api
    );
    let pull = |pull: &Value| {
        let owned = |at: &str| text(pull, at).map(str::to_owned);
        Some(starts::Open {
            number: pull.get("number")?.as_u64()?,
            title: owned("/title")?,
            url: owned("/html_url")?,
            head: owned("/head/sha")?,
            branch: owned("/head/ref")?,
            from: owned("/head/repo/full_name"),
        })
    };
    listing(&url, token, None)
        .await?
        .iter()
        .map(pull)
        .collect::<Option<_>>()
        .ok_or_else(|| unclear(&url))
}

/// Whether the newest attempt of workflow run `run` on `repo` has any job.
pub(crate) async fn has_jobs(token: &str, config: &Config, repo: &str, run: u64) -> Result<bool> {
    let url = format!(
        "{}/repos/{repo}/actions/runs/{run}/jobs?per_page=1",
        config.github_api
    );
    Ok(!listing(&url, token, Some("jobs")).await?.is_empty())
}

/// GitHub answered `url` without something it always says.
fn unclear(url: &str) -> worker::Error {
    worker::Error::RustError(format!("GitHub's answer for {url} says too little"))
}

/// A time as GitHub writes it (`2026-12-27T10:00:00Z`), in seconds since the epoch.
fn seconds(at: &str) -> Option<f64> {
    let at = js_sys::Date::parse(at) / 1000.0;
    at.is_finite().then_some(at)
}

/// An Actions job: its id, its name, the runner that took it, where it stands and how it
/// ended, the commit and branch it runs on and its page.
pub struct ActionsJob {
    pub id: u64,
    pub name: String,
    pub runner: Option<String>,
    /// queued, waiting, in_progress or completed.
    pub status: String,
    pub conclusion: Option<String>,
    pub head: String,
    pub branch: Option<String>,
    pub url: Option<String>,
}

/// The jobs of attempt `attempt` of workflow run `run` on `repo`.
pub async fn jobs(
    token: &str,
    config: &Config,
    repo: &str,
    run: u64,
    attempt: u32,
) -> Result<Vec<ActionsJob>> {
    let url = format!(
        "{}/repos/{repo}/actions/runs/{run}/attempts/{attempt}/jobs?per_page=100",
        config.github_api
    );
    let reply = kept(&url, token).await?;
    if reply.status != 200 {
        return Err(worker::Error::RustError(format!(
            "GitHub answered {} for the jobs of workflow run {run}: {}",
            reply.status,
            reply.body["message"].as_str().unwrap_or_default()
        )));
    }
    Ok(reply.body["jobs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|job| {
            Some(ActionsJob {
                id: job["id"].as_u64()?,
                name: job["name"].as_str()?.to_owned(),
                runner: job["runner_name"]
                    .as_str()
                    .filter(|r| !r.is_empty())
                    .map(str::to_owned),
                status: job["status"].as_str().unwrap_or_default().to_owned(),
                conclusion: job["conclusion"].as_str().map(str::to_owned),
                head: job["head_sha"].as_str().unwrap_or_default().to_owned(),
                branch: job["head_branch"].as_str().map(str::to_owned),
                url: job["html_url"].as_str().map(str::to_owned),
            })
        })
        .collect())
}

/// Where an attempt of a workflow run stands as the host keeps it, from GitHub's `status` and
/// `conclusion` of it: GitHub's status, except that an attempt waiting for a person to approve
/// it, which GitHub says is `completed` as `action_required`, is `action_required`. It has not
/// ended: approving it runs the next attempt, and until then the head waits for CI.
pub(crate) fn stands<'a>(status: &'a str, conclusion: Option<&str>) -> &'a str {
    match (status, conclusion) {
        ("completed", Some("action_required")) => "action_required",
        _ => status,
    }
}

/// Where attempt `attempt` of workflow run `run` on `repo` stands (`stands`), asked as the app
/// (Actions read); `completed` when GitHub knows no such attempt, since nothing more will come
/// of it.
pub(crate) async fn attempt(
    token: &str,
    config: &Config,
    repo: &str,
    run: u64,
    attempt: u32,
) -> Result<String> {
    let url = format!(
        "{}/repos/{repo}/actions/runs/{run}/attempts/{attempt}",
        config.github_api
    );
    let reply = kept(&url, token).await?;
    match reply.status {
        200 => Ok(stands(
            text(&reply.body, "/status").unwrap_or_default(),
            text(&reply.body, "/conclusion"),
        )
        .to_owned()),
        404 => Ok("completed".to_owned()),
        status => Err(worker::Error::RustError(format!(
            "GitHub answered {status} for attempt {attempt} of workflow run {run}: {}",
            text(&reply.body, "/message").unwrap_or_default()
        ))),
    }
}

/// The text at JSON pointer `at` of a GitHub answer, if it is one.
fn text<'a>(body: &'a Value, at: &str) -> Option<&'a str> {
    body.pointer(at).and_then(Value::as_str)
}

/// What GitHub says of a pull request: whether it is open, its head, title and author, and of
/// merging it into its base.
pub(crate) struct Pull {
    /// Whether it is open: false once it merged or closed.
    pub open: bool,
    /// The head it says it of.
    pub head: String,
    pub title: String,
    /// Its description, empty when it has none; None when GitHub's answer does not say.
    pub description: Option<String>,
    pub url: Option<String>,
    pub author: Option<String>,
    /// Whether it merges: false when it conflicts, None while GitHub still computes it.
    pub mergeable: Option<bool>,
    /// Whether it is a draft, which GitHub does not merge.
    pub draft: bool,
    /// The base branch it merges into.
    pub base: String,
    /// The repository its head is from: a fork's for a pull request from one, None for a fork
    /// that is gone.
    pub from: Option<String>,
}

/// What GitHub says of pull request `number` of `repo`, asked as the app (Pull requests read);
/// None when GitHub knows no such pull request.
pub(crate) async fn pull(
    token: &str,
    config: &Config,
    repo: &str,
    number: u64,
) -> Result<Option<Pull>> {
    let url = format!("{}/repos/{repo}/pulls/{number}", config.github_api);
    let reply = kept(&url, token).await?;
    match reply.status {
        200 => {
            let body = &reply.body;
            let owned = |at: &str| text(body, at).map(str::to_owned);
            Ok(Some(Pull {
                open: text(body, "/state") == Some("open"),
                head: owned("/head/sha").unwrap_or_default(),
                title: owned("/title").unwrap_or_default(),
                description: body
                    .get("body")
                    .map(|b| b.as_str().unwrap_or_default().to_owned()),
                url: owned("/html_url"),
                author: owned("/user/login"),
                mergeable: body.get("mergeable").and_then(Value::as_bool),
                draft: body.get("draft").and_then(Value::as_bool) == Some(true),
                base: owned("/base/ref").unwrap_or_default(),
                from: owned("/head/repo/full_name"),
            }))
        }
        404 => Ok(None),
        status => Err(worker::Error::RustError(format!(
            "GitHub answered {status} for pull request {number}: {}",
            text(&reply.body, "/message").unwrap_or_default()
        ))),
    }
}

/// Runs Actions job `id` of `repo` again, as the app (Actions write).
pub async fn rerun_job(token: &str, config: &Config, repo: &str, id: u64) -> Result<()> {
    let url = format!("{}/repos/{repo}/actions/jobs/{id}/rerun", config.github_api);
    let reply = call(Method::Post, &url, Some(token), Some(&json!({}))).await?;
    match reply.status {
        200..=299 => Ok(()),
        status => Err(worker::Error::RustError(format!(
            "GitHub answered {status} to running job {id} again: {}",
            reply.body["message"].as_str().unwrap_or_default()
        ))),
    }
}

/// Runs the failed jobs of Actions workflow run `run` of `repo` again, as the app (Actions
/// write).
pub(crate) async fn rerun_failed_jobs(
    token: &str,
    config: &Config,
    repo: &str,
    run: u64,
) -> Result<()> {
    let url = format!(
        "{}/repos/{repo}/actions/runs/{run}/rerun-failed-jobs",
        config.github_api
    );
    let reply = call(Method::Post, &url, Some(token), Some(&json!({}))).await?;
    match reply.status {
        200..=299 => Ok(()),
        status => Err(worker::Error::RustError(format!(
            "GitHub answered {status} to running the failed jobs of {run} again: {}",
            reply.body["message"].as_str().unwrap_or_default()
        ))),
    }
}

/// Starts GitHub's device flow for the app: the codes a person enters on GitHub, as GitHub
/// answers them (`device_code`, `user_code`, `verification_uri`, `expires_in`, `interval`); None
/// when GitHub refuses, as it does while the app's device flow is off. An answer that is
/// neither is an error.
pub async fn device_code(config: &Config) -> Result<Option<Value>> {
    let url = format!("{}/login/device/code", config.github_web);
    let body = json!({"client_id": config.client_id});
    let reply = call(Method::Post, &url, None, Some(&body)).await?;
    if reply.silent() {
        return Err(reply.unanswered("a device sign in"));
    }
    if reply.status == 200 && reply.body["device_code"].is_string() {
        return Ok(Some(reply.body));
    }
    if reply.body["error"].is_string() || (400..500).contains(&reply.status) {
        return Ok(None);
    }
    Err(reply.unanswered("a device sign in"))
}

/// Where a device flow stands.
pub enum Device {
    /// The person has not entered the code yet; ask again after `interval` seconds.
    Pending { interval: u64 },
    /// They did: their token, and how to renew it.
    Token(UserToken),
    /// It ended without a token, in GitHub's words.
    Refused(String),
}

/// Asks GitHub whether the person entered the code of device flow `device_code`.
pub async fn device_token(config: &Config, device_code: &str) -> Result<Device> {
    let url = format!("{}/login/oauth/access_token", config.github_web);
    let body = json!({
        "client_id": config.client_id,
        "device_code": device_code,
        "grant_type": "urn:ietf:params:oauth:grant-type:device_code",
    });
    let reply = call(Method::Post, &url, None, Some(&body)).await?;
    let interval = reply.body["interval"].as_u64().unwrap_or(5);
    Ok(match reply.oauth("a device sign in")? {
        Ok(body) => UserToken::of(body)
            .map_or_else(|| Device::Refused("no token".to_owned()), Device::Token),
        Err("authorization_pending" | "slow_down") => Device::Pending { interval },
        Err(error) => Device::Refused(error.to_owned()),
    })
}

/// A person's GitHub App user token as GitHub hands it out: the token, how many seconds it
/// lasts and the refresh token that renews it, when the app makes user tokens expire.
pub struct UserToken {
    pub token: String,
    pub seconds: Option<i64>,
    pub refresh: Option<String>,
}

impl UserToken {
    fn of(body: &Value) -> Option<UserToken> {
        Some(UserToken {
            token: body["access_token"].as_str()?.to_owned(),
            seconds: body["expires_in"].as_i64(),
            refresh: body["refresh_token"].as_str().map(str::to_owned),
        })
    }
}

/// Renews a person's user token with its refresh token, as GitHub lets an app; None when
/// GitHub refuses it (`bad_refresh_token`: it expired, or the person revoked the app). Any
/// other answer is an error, so neither a GitHub that fails nor one refusing the host's own
/// credentials ever ends a sign in.
pub async fn refresh(config: &Config, refresh_token: &str) -> Result<Option<UserToken>> {
    let url = format!("{}/login/oauth/access_token", config.github_web);
    let body = json!({
        "client_id": config.client_id,
        "client_secret": config.client_secret,
        "grant_type": "refresh_token",
        "refresh_token": refresh_token,
    });
    let reply = call(Method::Post, &url, None, Some(&body)).await?;
    match reply.oauth("renewing a sign in")? {
        Ok(body) => Ok(UserToken::of(body)),
        Err("bad_refresh_token") => Ok(None),
        Err(error) => Err(worker::Error::RustError(format!(
            "GitHub did not renew a sign in: {error}"
        ))),
    }
}
