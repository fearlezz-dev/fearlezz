//! What the host asks GitHub and writes there: whether the app is installed on a repository,
//! whether a repository is public or a person may read it, what a person may do on it, who
//! signed in, and, as the app, its check runs and pull request comments, whether a pull request
//! merges, and running a failed Actions job again.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use serde_json::{Value, json};
use worker::{AbortSignal, Fetch, Headers, Method, Request, RequestInit, Result};

use fearlezz_proof::review::Role;

use crate::{Config, crypto, now};

/// GitHub's answer: its status and JSON body.
struct Reply {
    status: u16,
    body: Value,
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
    let headers = Headers::new();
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
    let body = response.json().await.unwrap_or(Value::Null);
    Ok(Reply { status, body })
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
        200 => Ok(reply.body["id"].as_u64()),
        404 => Ok(None),
        status => Err(worker::Error::RustError(format!(
            "GitHub answered {status} for the installation on {repo}"
        ))),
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

/// Whether anyone may read a repository. Only the app can tell for someone without a session;
/// a repository it is not installed on counts as private.
pub async fn public(config: &Config, repo: &str) -> Result<bool> {
    Ok(as_app(config, repo)
        .await?
        .is_some_and(|body| body["private"] == false))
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
    // Removed or suspended since it was listed: nothing of it is installed any more.
    if matches!(reply.status, 403 | 404) {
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
/// there or GitHub does not answer 200.
async fn as_app(config: &Config, repo: &str) -> Result<Option<Value>> {
    let Some(token) = installation_token(config, repo).await? else {
        return Ok(None);
    };
    let url = format!("{}/repos/{repo}", config.github_api);
    let reply = call(Method::Get, &url, Some(&token), None).await?;
    Ok((reply.status == 200).then_some(reply.body))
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
    let reply = call(Method::Get, &url, Some(token), None).await?;
    if reply.status != 200 {
        return Ok(None);
    }
    let wanted = format!("refs/heads/{branch}");
    Ok(reply
        .body
        .as_array()
        .map(|refs| refs.iter().any(|r| r["ref"].as_str() == Some(&wanted))))
}

/// A token of the app's installation on a repository, to ask GitHub as the app; None when the
/// app is not installed there.
pub async fn installation_token(config: &Config, repo: &str) -> Result<Option<String>> {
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
        Some(token) => Ok(Some(token.to_owned())),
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
    /// Private and not theirs, or not there: GitHub does not tell these apart.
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
            _ => Sight::Nothing,
        },
        401 => Sight::BadToken,
        404 => Sight::Nothing,
        // A rate limit or GitHub failing says nothing of who may read it.
        status => {
            return Err(worker::Error::RustError(format!(
                "GitHub answered {status} for {repo}"
            )));
        }
    })
}

/// Trades an OAuth code for the person's token.
pub async fn exchange(config: &Config, code: &str, redirect_uri: &str) -> Result<Option<String>> {
    let url = format!("{}/login/oauth/access_token", config.github_web);
    let body = json!({
        "client_id": config.client_id,
        "client_secret": config.client_secret,
        "code": code,
        "redirect_uri": redirect_uri,
    });
    let reply = call(Method::Post, &url, None, Some(&body)).await?;
    Ok(reply.body["access_token"].as_str().map(str::to_owned))
}

/// The login a person's token belongs to.
pub async fn login(config: &Config, token: &str) -> Result<Option<String>> {
    let url = format!("{}/user", config.github_api);
    let reply = call(Method::Get, &url, Some(token), None).await?;
    Ok(reply.body["login"].as_str().map(str::to_owned))
}

/// What a person may do on a repository, as GitHub's collaborator permission says it with
/// their own token; None when the token no longer works.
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
        _ => Some(Role::Less),
    })
}

/// Why GitHub did not take a write: what it answered, when it answered, and the error.
pub(crate) struct Unwritten {
    pub(crate) status: Option<u16>,
    pub(crate) error: worker::Error,
}

impl Unwritten {
    /// Whether the same write may go through later: GitHub did not answer, failed itself or
    /// limited the rate. A request it refused (`400`, `404`, `410`, `422`: the repository or
    /// record is gone, or the write is wrong) fails the same way every time.
    pub(crate) fn passing(&self) -> bool {
        !matches!(self.status, Some(400 | 404 | 410 | 422))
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
    let reply = call(method, &url, Some(token), Some(body))
        .await
        .map_err(|error| Unwritten {
            status: None,
            error,
        })?;
    match (reply.status, reply.body["id"].as_u64()) {
        (200 | 201, Some(id)) => Ok(id),
        (status, _) => Err(Unwritten {
            status: Some(status),
            error: worker::Error::RustError(format!(
                "GitHub answered {status} to {path}: {}",
                reply
                    .body
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            )),
        }),
    }
}

/// An Actions job: its id, its name, the runner that took it and how it ended.
pub struct ActionsJob {
    pub id: u64,
    pub name: String,
    pub runner: Option<String>,
    pub conclusion: Option<String>,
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
    let reply = call(Method::Get, &url, Some(token), None).await?;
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
                runner: job["runner_name"].as_str().map(str::to_owned),
                conclusion: job["conclusion"].as_str().map(str::to_owned),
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
    let reply = call(Method::Get, &url, Some(token), None).await?;
    match reply.status {
        200 => Ok(stands(
            reply.body["status"].as_str().unwrap_or_default(),
            reply.body["conclusion"].as_str(),
        )
        .to_owned()),
        404 => Ok("completed".to_owned()),
        status => Err(worker::Error::RustError(format!(
            "GitHub answered {status} for attempt {attempt} of workflow run {run}: {}",
            reply.body["message"].as_str().unwrap_or_default()
        ))),
    }
}

/// What GitHub says of a pull request: whether it is open, and of merging it into its base.
pub(crate) struct Pull {
    /// Whether it is open: false once it merged or closed.
    pub open: bool,
    /// The head it says it of.
    pub head: String,
    /// Whether it merges: false when it conflicts, None while GitHub still computes it.
    pub mergeable: Option<bool>,
    /// The base branch it merges into.
    pub base: String,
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
    let reply = call(Method::Get, &url, Some(token), None).await?;
    match reply.status {
        200 => Ok(Some(Pull {
            open: reply.body["state"].as_str() == Some("open"),
            head: reply.body["head"]["sha"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            mergeable: reply.body["mergeable"].as_bool(),
            base: reply.body["base"]["ref"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        })),
        404 => Ok(None),
        status => Err(worker::Error::RustError(format!(
            "GitHub answered {status} for pull request {number}: {}",
            reply.body["message"].as_str().unwrap_or_default()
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
/// when GitHub refuses, as it does while the app's device flow is off.
pub async fn device_code(config: &Config) -> Result<Option<Value>> {
    let url = format!("{}/login/device/code", config.github_web);
    let body = json!({"client_id": config.client_id});
    let reply = call(Method::Post, &url, None, Some(&body)).await?;
    Ok((reply.status == 200 && reply.body["device_code"].is_string()).then_some(reply.body))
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
    if let Some(token) = UserToken::of(&reply.body) {
        return Ok(Device::Token(token));
    }
    let interval = reply.body["interval"].as_u64().unwrap_or(5);
    Ok(match reply.body["error"].as_str() {
        Some("authorization_pending") => Device::Pending { interval },
        Some("slow_down") => Device::Pending { interval },
        Some(error) => Device::Refused(error.to_owned()),
        None => Device::Refused(format!("GitHub answered {}", reply.status)),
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
/// GitHub refuses it (the refresh token expired, or the person revoked the app).
pub async fn refresh(config: &Config, refresh_token: &str) -> Result<Option<UserToken>> {
    let url = format!("{}/login/oauth/access_token", config.github_web);
    let body = json!({
        "client_id": config.client_id,
        "client_secret": config.client_secret,
        "grant_type": "refresh_token",
        "refresh_token": refresh_token,
    });
    let reply = call(Method::Post, &url, None, Some(&body)).await?;
    Ok(UserToken::of(&reply.body))
}
