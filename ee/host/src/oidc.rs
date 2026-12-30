//! The GitHub Actions OIDC token every API call carries: signed by one of GitHub's published
//! keys, from GitHub's issuer, for this host, not expired. Its claims say which repository and
//! ref the run is for, and a token only ever acts for its own repository.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use fearlezz_proof::events::{Source, Turn};
use serde::Deserialize;
use serde_json::Value;
use worker::{Env, Fetch, Request, Url};

use crate::{Config, Refusal, cache, crypto, github, now};

/// What a token says about the CI run that holds it.
pub struct Token {
    /// `owner/name` as GitHub spells it.
    pub repository: String,
    /// The ref the run is for: `refs/pull/<n>/merge` on a pull request, `refs/heads/<branch>`
    /// on a push.
    pub git_ref: String,
    /// A pull request's head branch; empty for any other event.
    pub head_ref: String,
    /// The event that started the workflow (`push`, `pull_request`, `pull_request_target`,
    /// `workflow_dispatch`, ...). Several events besides a push carry a branch's ref, and some
    /// of them check out a fork's code.
    pub event: String,
    /// The commit the event names: for a push, the commit pushed.
    pub sha: String,
    /// The attempt of a workflow run it was made in, when its claims name one: only opening and
    /// writing a run ask for it.
    pub(crate) attempt: Option<Attempt>,
    /// Which run of its workflow it was made in, when its claims say.
    pub(crate) turn: Option<Turn>,
}

/// Which run of its workflow the claims name: the workflow file without its ref, since one
/// workflow counts its runs over every ref.
fn turn(workflow_ref: &str, run_number: &Value) -> Option<Turn> {
    let (workflow, _) = workflow_ref.split_once("@refs/")?;
    Some(Turn {
        workflow: workflow.to_owned(),
        number: run_number.as_str()?.parse().ok()?,
    })
}

/// One attempt of a workflow run, as a token names it.
#[derive(Clone, Copy)]
pub(crate) struct Attempt {
    /// The workflow run (`GITHUB_RUN_ID`), the caller's for a reusable workflow. Running it
    /// again keeps it.
    pub run_id: u64,
    /// Its attempt (`GITHUB_RUN_ATTEMPT`), also when only some of its jobs ran again.
    pub run_attempt: u32,
}

impl Attempt {
    /// The attempt the claims name, which GitHub writes as strings.
    fn of(run_id: &Value, run_attempt: &Value) -> Option<Attempt> {
        Some(Attempt {
            run_id: run_id.as_str()?.parse().ok()?,
            run_attempt: run_attempt.as_str()?.parse().ok()?,
        })
    }

    /// Whether `source` is a job of this very attempt.
    pub(crate) fn ran(self, source: &Source) -> bool {
        matches!(source, Source::Ci { run_id, run_attempt, .. }
            if *run_id == self.run_id && *run_attempt == self.run_attempt)
    }
}

impl Token {
    /// The repository as the host keys it.
    pub fn repo(&self) -> String {
        self.repository.to_lowercase()
    }

    /// Whether the run is for this pull request from this branch.
    pub fn is_for_pull(&self, number: u64, branch: &str) -> bool {
        self.git_ref == format!("refs/pull/{number}/merge") && self.head_ref == branch
    }

    /// Whether the run is for a push of this branch.
    pub fn is_for_branch(&self, branch: &str) -> bool {
        self.git_ref == format!("refs/heads/{branch}")
    }
}

pub(crate) fn refused(why: &str) -> Refusal {
    Refusal::new(401, format!("the OIDC token is refused: {why}"))
}

/// The run a request's token speaks for, or a refusal with `401`.
pub async fn check(req: &Request, env: &Env, config: &Config) -> Result<Token, Refusal> {
    let header = req.headers().get("Authorization")?.unwrap_or_default();
    let token = header
        .strip_prefix("Bearer ")
        .ok_or_else(|| refused("send it as Authorization: Bearer <token>"))?;
    let mut parts = token.split('.');
    let (Some(head), Some(body), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(refused("not a JWT"));
    };
    let decode = |part: &str| {
        URL_SAFE_NO_PAD
            .decode(part)
            .map_err(|_| refused("not a JWT"))
    };
    let header: Header =
        serde_json::from_slice(&decode(head)?).map_err(|_| refused("not a JWT"))?;
    if header.alg != "RS256" {
        return Err(refused("not signed with RS256"));
    }
    let key = key(env, config, &header.kid).await?;
    let signed = format!("{head}.{body}");
    if !crypto::rs256_verify(&key, &decode(signature)?, signed.as_bytes()).await? {
        return Err(refused("bad signature"));
    }
    let claims: Claims =
        serde_json::from_slice(&decode(body)?).map_err(|_| refused("missing claims"))?;
    if claims.iss != config.oidc_issuer {
        return Err(refused("wrong issuer"));
    }
    let audience = match &claims.aud {
        Value::String(aud) => aud == &config.audience,
        Value::Array(auds) => auds.iter().any(|aud| aud == config.audience.as_str()),
        _ => false,
    };
    if !audience {
        return Err(refused("wrong audience"));
    }
    // A minute of leeway for clocks that drift.
    let now = now();
    if claims.exp <= now - 60 || claims.nbf.is_some_and(|nbf| nbf > now + 60) {
        return Err(refused("expired or not yet valid"));
    }
    Ok(Token {
        repository: claims.repository,
        git_ref: claims.git_ref,
        head_ref: claims.head_ref,
        event: claims.event_name,
        sha: claims.sha,
        attempt: Attempt::of(&claims.run_id, &claims.run_attempt),
        turn: turn(&claims.workflow_ref, &claims.run_number),
    })
}

#[derive(Deserialize)]
struct Header {
    alg: String,
    #[serde(default)]
    kid: String,
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: Value,
    exp: i64,
    nbf: Option<i64>,
    repository: String,
    #[serde(rename = "ref")]
    git_ref: String,
    #[serde(default)]
    head_ref: String,
    #[serde(default)]
    event_name: String,
    #[serde(default)]
    sha: String,
    #[serde(default)]
    run_id: Value,
    #[serde(default)]
    run_attempt: Value,
    #[serde(default)]
    run_number: Value,
    #[serde(default)]
    workflow_ref: String,
}

/// GitHub keeps its keys for months and publishes a new one before signing with it.
const JWKS_SECONDS: i64 = 3600;
const JWKS: &str = "jwks";

#[derive(Deserialize)]
struct Jwks {
    keys: Vec<Jwk>,
}

#[derive(Deserialize)]
struct Jwk {
    #[serde(default)]
    kid: String,
    kty: String,
    n: Option<String>,
    e: Option<String>,
}

/// GitHub's published key with this id: from the cached key set, or, when the cache lacks it
/// because GitHub rotated its keys, from one fresh fetch.
async fn key(env: &Env, config: &Config, kid: &str) -> Result<web_sys::CryptoKey, Refusal> {
    let cached = cache::get(env, JWKS).await?;
    let mut jwk = cached.as_deref().and_then(|jwks| find(jwks, kid));
    if jwk.is_none() {
        let url = Url::parse(&config.oidc_jwks).map_err(worker::Error::from)?;
        let mut response = Fetch::Url(url).send_with_signal(&github::timeout()).await?;
        let jwks = response.text().await?;
        if response.status_code() == 200 && serde_json::from_str::<Jwks>(&jwks).is_ok() {
            cache::put(env, JWKS, &jwks, JWKS_SECONDS).await?;
        }
        jwk = find(&jwks, kid);
    }
    let (n, e) = jwk.ok_or_else(|| refused("signed by a key GitHub does not publish"))?;
    Ok(crypto::rsa_public_key(&n, &e).await?)
}

/// The `n` and `e` of the RSA key with this id in a key set.
fn find(jwks: &str, kid: &str) -> Option<(String, String)> {
    let jwks: Jwks = serde_json::from_str(jwks).ok()?;
    let jwk = jwks
        .keys
        .into_iter()
        .find(|jwk| jwk.kid == kid && jwk.kty == "RSA")?;
    Some((jwk.n?, jwk.e?))
}
