//! GitHub sign in and the session it leaves: a row in D1 holding the person's login and GitHub
//! token, and a cookie holding only the row's random id, so the token never leaves the host and
//! logging out ends the session for good.

use serde::{Deserialize, Serialize};
use worker::{Env, Headers, Request, Response, Url};

use crate::access::{Person, Via};
use crate::{Answer, Config, Refusal, crypto, github, now, pages};

const SESSION: &str = "session";
/// The sign in in flight: its state and where to go after.
const SIGNIN: &str = "signin";
/// GitHub App user tokens last eight hours; the session lasts as long.
const SESSION_SECONDS: i64 = 8 * 3600;
const SIGNIN_SECONDS: i64 = 600;

#[derive(Serialize, Deserialize)]
struct Signin {
    state: String,
    next: String,
    exp: i64,
}

/// The signed in person, if the request carries the id of a session that has not expired.
pub(crate) async fn read(req: &Request, env: &Env) -> worker::Result<Option<Person>> {
    match cookie(req, SESSION)? {
        Some(id) => find(env, &id).await,
        None => Ok(None),
    }
}

/// The person of session `id`, unless it ended: logged out of or expired.
pub(crate) async fn find(env: &Env, id: &str) -> worker::Result<Option<Person>> {
    #[derive(Deserialize)]
    struct Row {
        login: String,
        token: String,
        user_id: Option<f64>,
    }
    let row: Option<Row> = env
        .d1("DB")?
        .prepare("SELECT login, token, user_id FROM sessions WHERE id = ?1 AND expires > ?2")
        .bind(&[id.into(), (now() as f64).into()])?
        .first(None)
        .await?;
    Ok(row.map(|row| Person {
        login: row.login,
        token: row.token,
        via: Via::Session(id.to_owned()),
        id: row.user_id.map(|id| id as u64),
    }))
}

pub async fn login(req: &Request, config: &Config) -> Answer {
    let url = req.url()?;
    let next = url
        .query_pairs()
        .find(|(name, _)| name == "next")
        .map(|(_, value)| value.into_owned())
        .filter(|next| is_local(next))
        .unwrap_or_else(|| "/".to_owned());
    let state = crypto::random_id()?;
    let mut authorize = Url::parse(&format!("{}/login/oauth/authorize", config.github_web))
        .map_err(worker::Error::from)?;
    authorize
        .query_pairs_mut()
        .append_pair("client_id", &config.client_id)
        .append_pair("redirect_uri", &callback_url(config))
        .append_pair("state", &state);
    let signin = Signin {
        state,
        next,
        exp: now() + SIGNIN_SECONDS,
    };
    let sealed = crypto::seal(&config.signing_key, SIGNIN, &signin).await?;
    let cookie = set_cookie(SIGNIN, &sealed, SIGNIN_SECONDS);
    Ok(redirect(authorize.as_str(), &[cookie])?)
}

/// `/callback`: where GitHub sends a person back to. A sign in that did not finish answers a page
/// that says why and starts it again, with the status its refusal has.
pub async fn callback(req: &Request, env: &Env, config: &Config) -> Answer {
    match finish(req, env, config).await {
        Err(refusal) => unfinished(req, env, config, refusal).await,
        finished => finished,
    }
}

/// The page of a sign in `refusal` stopped: the host's own words and the path the sign in began
/// at, both from the host alone, so nothing an address says shows on it.
async fn unfinished(req: &Request, env: &Env, config: &Config, refusal: Refusal) -> Answer {
    let next = match cookie(req, SIGNIN)? {
        Some(sealed) => crypto::unseal::<Signin>(&config.signing_key, SIGNIN, &sealed)
            .await?
            .map(|signin| signin.next),
        None => None,
    };
    let data = serde_json::json!({
        "kind": "sign-in-failed",
        "why": refusal.message,
        "next": next.as_deref().unwrap_or("/"),
    });
    match pages::app_with(env, config, &data).await {
        Ok(page) => Ok(page.with_status(refusal.status)),
        // Without the page's assets the person still reads why.
        Err(_) => Err(refusal),
    }
}

/// Finishes the sign in GitHub sent a person back from: a session, and on to where it began.
async fn finish(req: &Request, env: &Env, config: &Config) -> Answer {
    let url = req.url()?;
    let query = |name: &str| {
        url.query_pairs()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.into_owned())
    };
    let signin: Option<Signin> = match cookie(req, SIGNIN)? {
        Some(sealed) => crypto::unseal(&config.signing_key, SIGNIN, &sealed).await?,
        None => None,
    };
    let signin = signin
        .filter(|s| s.exp > now() && query("state").as_deref() == Some(s.state.as_str()))
        .ok_or_else(|| Refusal::new(400, "this sign in can no longer be finished"))?;
    if query("error").as_deref() == Some("access_denied") {
        return Err(Refusal::new(400, "you stopped the sign in on GitHub"));
    }
    let code = query("code").ok_or_else(|| Refusal::new(400, "GitHub sent no code"))?;
    let token = github::exchange(config, &code, &callback_url(config))
        .await
        .map_err(|error| {
            worker::console_error!("{error}");
            Refusal::new(502, "GitHub could not finish the sign in")
        })?
        .ok_or_else(|| Refusal::new(400, "GitHub refused the sign in"))?;
    // GitHub took the code, which works once, so a GitHub that could not say who it was
    // leaves nothing to try again with but a new sign in.
    let user = github::user(config, &token)
        .await
        .map_err(|error| {
            worker::console_error!("{error}");
            Refusal::new(502, "GitHub could not say who signed in")
        })?
        .ok_or_else(|| Refusal::new(400, "GitHub did not say who signed in"))?;

    let id = crypto::random_id()?;
    let db = env.d1("DB")?;
    // Sessions nobody logged out of would pile up; each sign in sweeps the expired ones.
    db.prepare("DELETE FROM sessions WHERE expires <= ?1")
        .bind(&[(now() as f64).into()])?
        .run()
        .await?;
    db.prepare(
        "INSERT INTO sessions (id, login, token, expires, user_id) VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .bind(&[
        id.as_str().into(),
        user.login.into(),
        token.into(),
        ((now() + SESSION_SECONDS) as f64).into(),
        (user.id as f64).into(),
    ])?
    .run()
    .await?;
    let cookies = [
        set_cookie(SESSION, &id, SESSION_SECONDS),
        set_cookie(SIGNIN, "", 0),
    ];
    Ok(redirect(&signin.next, &cookies)?)
}

pub async fn logout(req: &Request, env: &Env) -> Answer {
    if let Some(id) = cookie(req, SESSION)? {
        env.d1("DB")?
            .prepare("DELETE FROM sessions WHERE id = ?1")
            .bind(&[id.into()])?
            .run()
            .await?;
    }
    Ok(redirect("/", &[set_cookie(SESSION, "", 0)])?)
}

/// Sends someone to sign in, and back to where they were.
pub fn to_sign_in(path: &str) -> Answer {
    let next: String = url::form_urlencoded::byte_serialize(path.as_bytes()).collect();
    Ok(redirect(&format!("/login?next={next}"), &[])?)
}

/// A 302 built by hand: `Response::redirect` has immutable headers, so it cannot carry cookies.
pub fn redirect(location: &str, cookies: &[String]) -> worker::Result<Response> {
    let headers = Headers::new();
    headers.set("Location", location)?;
    for cookie in cookies {
        headers.append("Set-Cookie", cookie)?;
    }
    Ok(Response::empty()?.with_status(302).with_headers(headers))
}

fn callback_url(config: &Config) -> String {
    format!("{}/callback", config.app_origin)
}

/// Only a path on this host, so sign in cannot send anyone elsewhere: printable ASCII with no
/// space, since browsers drop tabs and line breaks from a URL (`/<tab>/evil.example` would
/// become `//evil.example`, another site), and no backslash, which they read as a slash. A
/// path the host sends here comes percent encoded, so it passes whole.
fn is_local(next: &str) -> bool {
    next.starts_with('/')
        && !next.starts_with("//")
        && next.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
}

fn set_cookie(name: &str, value: &str, max_age: i64) -> String {
    format!("{name}={value}; Max-Age={max_age}; Path=/; HttpOnly; Secure; SameSite=Lax")
}

/// A cookie's value, as the request sent it.
fn cookie(req: &Request, name: &str) -> worker::Result<Option<String>> {
    let header = req.headers().get("Cookie")?.unwrap_or_default();
    Ok(header
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(n, _)| *n == name)
        .map(|(_, v)| v.to_owned()))
}
