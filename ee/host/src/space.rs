//! A person's own space: one Durable Object per person (`SpaceRoom`), named by their GitHub
//! user id, which never changes as a login may. It keeps the signals their companion sends
//! (track protocol version 1, `fearlezz_track`) in its own SQLite (`store.rs`) and derives each
//! agent session from them when asked, at that moment, so a session goes quiet by time alone.
//!
//! A space is private: only its person reaches it. The companion writes with the person's CLI
//! token (`cli::person`), and the board reads with their browser session (`session::read`); the
//! worker finds the space by the id of the person the token or session speaks for, so nothing a
//! request says can name another person's space. The board's live connection stays open only
//! while the session it was opened with lasts.
//!
//! The person's companion holds one socket to the space too (`GET /api/track/v1/companion`,
//! opened with their CLI token and held only while it lasts), down which the space tells what
//! the person said (`fearlezz_track::Down`): an answer to an ask, a full send mark, a request
//! for a session's status. The space greets it with what holds now, so a companion that was
//! away misses nothing.
//!
//! The board is "what is happening now": each session's standing and since when, newest
//! activity first, and for a session whose repository and branch the host holds a work of, the
//! work's page when the person may read that repository. The space pushes a session to the
//! open boards as its signals arrive, and its alarm pushes one that went quiet without a word.
//!
//! The space has one alarm, set for whatever is due first: telling open boards of a session
//! that goes quiet, and once a day letting what it keeps decay (`Store::decay`).
//!
//! A work the host proves asks the person too (`asks.rs`): its room hands the space what the work
//! asks now, and the space keeps it as waits beside the sessions' own (`/asks`). Where a session
//! works is kept in D1 as well (`places`), the one thing the host reads of a space from outside
//! it: whose space a work's asks go to.

mod recent;
mod store;
mod worked;

use std::collections::BTreeMap;
use std::time::Duration;

use fearlezz_track::{
    Answer as Reply, Batch, Closed, Delivered, Detail, Down, Facts, Inbox, Kind, LinkKind, Need,
    QUIET_MS, Refused, Session, SessionKey, Signal, Standing, StatusAnswer, TURN_MS, Tree, Wait,
    Where,
};
use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use wasm_bindgen::{JsCast as _, JsValue};
use worker::worker_sys::DurableObjectState;
use worker::{
    DurableObject, Env, Headers, Method, Request, RequestInit, Response, Result, State, WebSocket,
    WebSocketIncomingMessage, WebSocketPair, durable_object,
};

use crate::access::{self, Action, Person, Via, Viewer};
use crate::{Answer, Config, Refusal, asks, cli, pages, push, session, work};
pub(crate) use recent::recent;
pub(crate) use store::{Ask, Asks, Settled};
use store::{NewEffort, NotLinked, NotTaken, Store};

/// The most signals one batch may carry; the companion sends more in several.
pub(crate) const MOST_SIGNALS: usize = 500;

/// The largest body a batch may have, in bytes: 500 signals of the longest names fit.
const MOST_BYTES: usize = 1024 * 1024;

/// The longest a session's id, or a repository, branch or folder name may be, in characters.
pub(crate) const LONGEST_NAME: usize = 256;

/// The largest number a signal's place and time may be: they are JavaScript numbers on the page
/// and in the store.
const SAFE: u64 = (1 << 53) - 1;

/// The most open waits the inbox shows, oldest first.
const MOST_WAITS: usize = 500;

/// The most sessions the board shows.
const MOST_SESSIONS: usize = 200;

/// A day, in milliseconds.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// How long a session that ended or went quiet stays on the board.
const SHOWN_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// What a board whose session ended is told.
const SIGNED_OUT: &str = "Your sign in ended; sign in again to see your board.";

/// What a companion whose token no longer holds is told.
const TOKEN_ENDED: &str = "Your sign in ended; run fearlezz setup login.";

/// What the board's live connection and its API say to someone not signed in.
const SIGN_IN: &str = "sign in to see your board";

/// The room of the person with GitHub user id `id`.
fn room(id: u64) -> String {
    id.to_string()
}

/// `POST /api/track/v1/signals`: a batch of signals (`fearlezz_track::Batch`) from the
/// person's companion, with their CLI token. Answers `Accepted`; `401` when the token does not
/// hold, `413` for more than `MOST_SIGNALS` signals or a larger body, `400` for a body that is
/// no batch or a name longer than `LONGEST_NAME`.
pub(crate) async fn signals(mut req: Request, env: &Env, config: &Config) -> Answer {
    let person = cli::person(&req, env, config).await?;
    let said = req
        .headers()
        .get("Content-Length")?
        .and_then(|n| n.parse::<usize>().ok());
    if said.is_some_and(|n| n > MOST_BYTES) {
        return Err(too_large());
    }
    let body = req.bytes().await?;
    if body.len() > MOST_BYTES {
        return Err(too_large());
    }
    let batch: Batch = serde_json::from_slice(&body)
        .map_err(|e| Refusal::new(400, format!("the body is no batch of signals: {e}")))?;
    bounded(&batch)?;
    let id = person.id(env, config).await?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_body(Some(serde_json::to_string(&batch)?.into()));
    let mut answer = fetch(env, id, "https://space/signals", &init).await?;
    if answer.status_code() != 200 {
        return Err(worker::Error::RustError(format!(
            "the space did not keep the signals: {}",
            answer.text().await?
        ))
        .into());
    }
    // Where the sessions work, so a work there asks this person; a host that missed it only
    // asks them later, so it never fails the batch.
    if let Err(error) = asks::worked(env, id, &person.login, &batch).await {
        worker::console_error!("where the sessions work was not kept: {error}");
    }
    Ok(Response::from_json(
        &answer.json::<fearlezz_track::Accepted>().await?,
    )?)
}

fn too_large() -> Refusal {
    Refusal::new(
        413,
        format!(
            "a batch carries at most {MOST_SIGNALS} signals and {} KiB; send the rest in another",
            MOST_BYTES / 1024
        ),
    )
}

/// Refuses a batch beyond what one call may carry.
fn bounded(batch: &Batch) -> Result<(), Refusal> {
    if batch.signals.len() > MOST_SIGNALS {
        return Err(too_large());
    }
    for signal in &batch.signals {
        // A clock a day ahead would pin a session on top of the board and set its alarm far out.
        let ahead = signal.at > now_ms() + DAY_MS;
        if signal.n == 0 || signal.n > SAFE || signal.at.unsigned_abs() > SAFE || ahead {
            return Err(Refusal::new(
                400,
                "a signal's n counts from 1 and its at is milliseconds since the epoch, not ahead of now",
            ));
        }
        let place = signal.place.iter().flat_map(|p| {
            [&p.repository, &p.branch, &p.folder]
                .into_iter()
                .flatten()
                .map(String::as_str)
        });
        if let Some(why) = said_too_much(&signal.kind) {
            return Err(Refusal::new(400, why));
        }
        let parent = signal.parent.iter().map(|p| p.id.as_str());
        let long = std::iter::once(signal.session.id.as_str())
            .chain(place)
            .chain(parent)
            .any(|name| name.chars().count() > LONGEST_NAME);
        if long {
            return Err(Refusal::new(
                400,
                format!(
                    "a session id or a repository, branch or folder name is at most {LONGEST_NAME} characters"
                ),
            ));
        }
    }
    Ok(())
}

/// The longest an ask's words, one of its options, a report or why full send is asked for may
/// be, in characters.
pub(crate) const LONGEST_WORDS: usize = 4096;

/// The longest the agent's last message or an answer's words may be, in characters.
pub(crate) const LONGEST_MESSAGE: usize = 16 * 1024;

/// The most options an ask may have.
pub(crate) const MOST_OPTIONS: usize = 32;

/// Why the text `kind` carries is beyond what a signal may carry, if it is.
fn said_too_much(kind: &Kind) -> Option<String> {
    let over = |text: &str, most: usize| text.chars().count() > most;
    let words = format!(
        "an ask's words, an option, a report or why full send is asked for is at most {LONGEST_WORDS} characters"
    );
    let named = format!("a title or an effort's title is at most {LONGEST_NAME} characters");
    let message =
        format!("the last message or an answer's words are at most {LONGEST_MESSAGE} characters");
    let effort = |e: &fearlezz_track::EffortRef| match e {
        fearlezz_track::EffortRef::Title(t) => over(t, LONGEST_NAME),
        fearlezz_track::EffortRef::Id(_) => false,
    };
    match kind {
        Kind::Asked {
            ask, last_message, ..
        } => {
            if last_message
                .as_deref()
                .is_some_and(|m| over(m, LONGEST_MESSAGE))
            {
                return Some(message);
            }
            let ask = ask.as_ref()?;
            if ask.options.len() > MOST_OPTIONS {
                return Some(format!("an ask has at most {MOST_OPTIONS} options"));
            }
            let long = over(&ask.words, LONGEST_WORDS)
                || ask.options.iter().any(|o| {
                    over(&o.label, LONGEST_WORDS)
                        || o.about.as_deref().is_some_and(|a| over(a, LONGEST_WORDS))
                });
            long.then_some(words)
        }
        Kind::Answered {
            answer: Reply::Words { words },
            ..
        } => over(words, LONGEST_MESSAGE).then_some(message),
        Kind::Reported { words: said } | Kind::FullSendRequested { words: Some(said) } => {
            over(said, LONGEST_WORDS).then_some(words)
        }
        Kind::Stopped {
            last_message: Some(m),
        } => over(m, LONGEST_MESSAGE).then_some(message),
        Kind::Titled { title } => over(title, LONGEST_NAME).then_some(named),
        Kind::Attached { effort: e } => effort(e).then_some(named),
        Kind::Linked { from, to, .. } => (effort(from) || effort(to)).then_some(named),
        Kind::Started
        | Kind::Prompted
        | Kind::Working
        | Kind::Answered { .. }
        | Kind::Stopped { last_message: None }
        | Kind::Ended
        | Kind::FullSendRequested { words: None } => None,
    }
}

/// The largest body a person's call to their space may have, in bytes.
const MOST_CALL_BYTES: usize = 64 * 1024;

/// `GET /api/track/v1/inbox`: what waits for the person (`fearlezz_track::Inbox`); `401`
/// without a browser session.
pub(crate) async fn inbox(req: &Request, env: &Env, config: &Config) -> Answer {
    let person = signed_in(req, env).await?;
    forward(env, config, &person, Method::Get, "/inbox", None).await
}

/// `GET /api/track/v1/efforts`: the person's efforts as a tree (`fearlezz_track::Tree`).
pub(crate) async fn efforts(req: &Request, env: &Env, config: &Config) -> Answer {
    let person = signed_in(req, env).await?;
    forward(env, config, &person, Method::Get, "/efforts", None).await
}

/// An id a path names; `404` for anything but a number.
pub(crate) fn id(text: &str) -> Result<u64, Refusal> {
    text.parse::<u64>().ok().ok_or_else(crate::not_found)
}

/// `GET /api/track/v1/efforts/<id>`: one effort in full (`fearlezz_track::Detail`) with the
/// works its sessions are on that the person may read (`works`); `404` for one the space does
/// not have.
pub(crate) async fn effort(req: &Request, env: &Env, config: &Config, id: &str) -> Answer {
    #[derive(Serialize)]
    struct Full {
        #[serde(flatten)]
        detail: Detail,
        works: Vec<worked::Worked>,
    }
    let person = signed_in(req, env).await?;
    let path = format!("/effort?id={}", self::id(id)?);
    let (status, text) = asked(env, config, &person, Method::Get, &path, None).await?;
    if status != 200 {
        return answered(status, text);
    }
    let detail: Detail = serde_json::from_str(&text)
        .map_err(|e| worker::Error::RustError(format!("the space's effort: {e}")))?;
    let works = worked::works(env, config, &person, &detail).await?;
    answered(
        200,
        serde_json::to_string(&Full { detail, works })
            .map_err(|e| worker::Error::RustError(e.to_string()))?,
    )
}

/// `POST /api/track/v1/waits/<id>/answer`, `POST /api/track/v1/status`, `POST /api/track/v1/efforts`,
/// `POST /api/track/v1/efforts/<id>/links`, `POST /api/track/v1/efforts/<id>/done`,
/// `POST /api/track/v1/attachments` and
/// `POST /api/track/v1/full-send`: what the person says in their space, as JSON from the app's
/// own page with their browser session; never with a token, so no agent says any of it.
pub(crate) async fn say(mut req: Request, env: &Env, config: &Config, path: &str) -> Answer {
    let person = access::speaker(&req, env, config, "answer for your agents").await?;
    let body = req.bytes().await?;
    if body.len() > MOST_CALL_BYTES {
        return Err(Refusal::new(
            413,
            format!("a call carries at most {} KiB", MOST_CALL_BYTES / 1024),
        ));
    }
    let body = String::from_utf8(body).map_err(|e| Refusal::new(400, format!("send JSON: {e}")))?;
    if let Some(id) = path.strip_prefix("/answer?id=") {
        return asks::answer(env, config, &person, id, body).await;
    }
    let answer = forward(env, config, &person, Method::Post, path, Some(body)).await?;
    if path == "/full-send" {
        asks::marked(env, config, &person).await;
    }
    Ok(answer)
}

/// `/__test/space/clock` and `/__test/space/alarm`: moves the signed in person's space clock,
/// runs its alarm now, or says when it is set, for the tests only (`path`, the space's own).
#[cfg(feature = "test-hooks")]
pub(crate) async fn test_hook(mut req: Request, env: &Env, config: &Config, path: &str) -> Answer {
    let person = signed_in(&req, env).await?;
    let method = req.method();
    let body = match method {
        Method::Post => Some(req.text().await?),
        _ => None,
    };
    forward(env, config, &person, method, path, body).await
}

/// Hands `person`'s call to their space and answers what it answers: its status and its JSON.
pub(crate) async fn forward(
    env: &Env,
    config: &Config,
    person: &Person,
    method: Method,
    path: &str,
    body: Option<String>,
) -> Answer {
    let (status, text) = asked(env, config, person, method, path, body).await?;
    answered(status, text)
}

/// `text` as JSON with `status`, never kept by a cache.
fn answered(status: u16, text: String) -> Answer {
    let headers = Headers::new();
    headers.set("Content-Type", "application/json")?;
    headers.set("Cache-Control", "no-store")?;
    Ok(Response::ok(text)?
        .with_status(status)
        .with_headers(headers))
}

/// Hands `person`'s call to their space: what it answers, its status and its body.
async fn asked(
    env: &Env,
    config: &Config,
    person: &Person,
    method: Method,
    path: &str,
    body: Option<String>,
) -> Result<(u16, String), Refusal> {
    let id = person.id(env, config).await?;
    let mut init = RequestInit::new();
    let headers = Headers::new();
    headers.set(LOGIN, &person.login)?;
    init.with_method(method).with_headers(headers);
    if let Some(body) = body {
        init.with_body(Some(body.into()));
    }
    let mut answer = fetch(env, id, &format!("https://space{path}"), &init).await?;
    let status = answer.status_code();
    Ok((status, answer.text().await?))
}

/// The header the worker names the person's login in, for the space to record who answered.
const LOGIN: &str = "X-Fearlezz-Login";

/// The header the worker names the hash of the companion's CLI token in, for the space to hold
/// its socket only while the token does.
const TOKEN: &str = "X-Fearlezz-Token";

/// How far back a companion that connects is told the answers given on the host: as long as
/// a permission prompt's hook may wait.
const ANSWERS_MS: i64 = DAY_MS;

/// `GET /api/track/v1/board`: the board of the person whose browser session the request holds
/// (`Board`); `401` without one.
pub(crate) async fn board(req: &Request, env: &Env, config: &Config) -> Answer {
    let person = signed_in(req, env).await?;
    let id = person.id(env, config).await?;
    let mut answer = fetch(env, id, "https://space/board", &RequestInit::new()).await?;
    let read: Read = answer.json().await?;
    let board = Board {
        now: read.now,
        sessions: shown(env, config, &person, read.sessions).await?,
    };
    let headers = Headers::new();
    headers.set("Cache-Control", "no-store")?;
    Ok(Response::from_json(&board)?.with_headers(headers))
}

/// `GET /board` and `GET /recent`: the board's page or Recent's (`path`), for a signed in
/// person; anyone else signs in first and comes back.
pub(crate) async fn page(req: &Request, env: &Env, config: &Config, path: &str) -> Answer {
    match session::read(req, env).await? {
        Some(_) => pages::app(env, config, &Headers::new()).await,
        None => session::to_sign_in(path),
    }
}

/// `GET /-/efforts/<id>`: an effort's page, for a signed in person, which reads the effort from
/// their space itself; anyone else signs in first and comes back.
pub(crate) async fn effort_page(req: &Request, env: &Env, config: &Config, id: &str) -> Answer {
    let id = self::id(id)?;
    match session::read(req, env).await? {
        Some(_) => pages::app(env, config, &Headers::new()).await,
        None => session::to_sign_in(&format!("/-/efforts/{id}")),
    }
}

/// `GET /live/board`: the board's live connection, handed to the person's space, which sends
/// the board and then each session as it changes (`Live`).
pub(crate) async fn live(req: &Request, env: &Env, config: &Config) -> Answer {
    let person = signed_in(req, env).await?;
    // The board is the person's alone: only the app's own page may open its socket, never
    // another site the cookie would go along to.
    let origin = req.headers().get("Origin")?;
    if origin.is_some_and(|o| o != config.app_origin) {
        return Err(Refusal::new(
            403,
            "the board opens only from the app's own page",
        ));
    }
    if !pages::upgrades(req)? {
        return board(req, env, config).await;
    }
    let id = person.id(env, config).await?;
    let browser = person.session().ok_or_else(|| Refusal::new(401, SIGN_IN))?;
    let mut url = url::Url::parse("https://space/connect").map_err(worker::Error::from)?;
    url.query_pairs_mut().append_pair("session", browser);
    let mut init = RequestInit::new();
    init.with_headers(req.headers().clone());
    Ok(fetch(env, id, url.as_str(), &init).await?)
}

/// `GET /api/track/v1/companion`: the person's companion's socket, opened with their CLI token
/// and handed to their space, which greets it with what holds now (`Down::Now`) and then tells
/// it each answer, full send mark and status request as the person gives them. `401` without a
/// token that holds; `426` for a request that does not open a WebSocket.
pub(crate) async fn companion(req: &Request, env: &Env, config: &Config) -> Answer {
    let person = cli::person(req, env, config).await?;
    if !pages::upgrades(req)? {
        return Err(Refusal::new(
            426,
            "open a WebSocket to hear back from your space",
        ));
    }
    let Via::Cli(hash) = &person.via else {
        return Err(Refusal::new(401, SIGN_IN));
    };
    let id = person.id(env, config).await?;
    let headers = req.headers().clone();
    headers.set(TOKEN, hash)?;
    let mut init = RequestInit::new();
    init.with_headers(headers);
    Ok(fetch(env, id, "https://space/companion", &init).await?)
}

pub(crate) async fn signed_in(req: &Request, env: &Env) -> Result<Person, Refusal> {
    session::read(req, env)
        .await?
        .ok_or_else(|| Refusal::new(401, SIGN_IN))
}

/// Calls the space of the person with GitHub user id `id` at `path`, with `body` as JSON when
/// there is one: only the worker and a work's room call a space.
pub(crate) async fn call(
    env: &Env,
    id: u64,
    method: Method,
    path: &str,
    body: Option<String>,
) -> Result<Response> {
    let mut init = RequestInit::new();
    init.with_method(method);
    if let Some(body) = body {
        init.with_body(Some(body.into()));
    }
    fetch(env, id, &format!("https://space{path}"), &init).await
}

async fn fetch(env: &Env, id: u64, url: &str, init: &RequestInit) -> Result<Response> {
    let stub = env
        .durable_object("SPACE")?
        .get_by_name_with_location_hint(&room(id), crate::room::REGION)?;
    stub.fetch_with_request(Request::new_with_init(url, init)?)
        .await
}

/// The board: when it was read (milliseconds since the epoch) and the sessions on it, newest
/// activity first.
#[derive(Serialize)]
struct Board {
    now: i64,
    sessions: Vec<Shown>,
}

/// What the space answers the worker: the board without its links, which take the person.
#[derive(Serialize, Deserialize)]
struct Read {
    now: i64,
    sessions: Vec<Session>,
}

/// A session as the board shows it: the session, and the path of the work it is on when the
/// host holds one and its person may read it.
#[derive(Serialize)]
struct Shown {
    #[serde(flatten)]
    session: Session,
    #[serde(skip_serializing_if = "Option::is_none")]
    work: Option<String>,
}

/// What a board's live connection receives: the board first, then sessions as they change.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Live<'a> {
    Board {
        now: i64,
        sessions: &'a [Shown],
        inbox: &'a Inbox,
        /// The sessions marked full send.
        full_send: &'a [SessionKey],
        /// When the person last answered an ask in the past week, if they did.
        answered: Option<i64>,
    },
    Sessions {
        now: i64,
        sessions: &'a [Shown],
    },
    /// Waits that opened or closed.
    Waits {
        now: i64,
        waits: &'a [Wait],
    },
    /// The efforts' tree, when an effort, a link or an attached session changed.
    Efforts {
        tree: &'a Tree,
    },
    /// Every session marked full send, when the person set or ended a mark.
    FullSend {
        full_send: &'a [SessionKey],
    },
}

/// `sessions` with the work each is on, for `person`: the work of the session's repository and
/// branch, when the host holds one and the person may read the repository. Each place is asked
/// once, and each repository's access once.
async fn shown(
    env: &Env,
    config: &Config,
    person: &Person,
    sessions: Vec<Session>,
) -> Result<Vec<Shown>, Refusal> {
    #[derive(Deserialize)]
    struct Found {
        repository: String,
        branch: String,
        pull: Option<f64>,
    }
    let db = env.d1("DB")?;
    let mut works: BTreeMap<(String, String), Option<String>> = sessions
        .iter()
        .filter_map(place)
        .map(|p| (p, None))
        .collect();
    let mut reads: BTreeMap<String, bool> = BTreeMap::new();
    for ((repo, branch), path) in &mut works {
        let found: Option<Found> = db
            .prepare("SELECT repository, branch, pull FROM works WHERE repo = ?1 AND branch = ?2")
            .bind(&[repo.as_str().into(), branch.as_str().into()])?
            .first(None)
            .await?;
        let Some(found) = found else {
            continue;
        };
        if !reads.contains_key(repo) {
            let read = Action::Read { work: None };
            let may = access::can(env, config, Viewer::Person(person), read, repo)
                .await
                .is_ok();
            reads.insert(repo.clone(), may);
        }
        if reads.get(repo) == Some(&true) {
            let pull = found.pull.map(|p| p as u64);
            *path = Some(work::page_path(&found.repository, &found.branch, pull));
        }
    }
    Ok(sessions
        .into_iter()
        .map(|session| {
            let work = place(&session).and_then(|p| works.get(&p).cloned().flatten());
            Shown { session, work }
        })
        .collect())
}

/// Where a session works, as the host keys a work: its repository lowercased and its branch.
fn place(session: &Session) -> Option<(String, String)> {
    let place = &session.place;
    Some((
        place.repository.as_ref()?.to_lowercase(),
        place.branch.clone()?,
    ))
}

/// When time alone next moves `session`: when it goes quiet, if it can.
fn next_change(session: &Session) -> Option<i64> {
    match session.standing {
        Standing::Working => Some(session.last + QUIET_MS),
        Standing::NeedsYou { why: Need::Turn } => Some(session.since + TURN_MS),
        Standing::NeedsYou { .. } | Standing::Quiet | Standing::Ended => None,
    }
}

/// Whether `session` stays on the board at `now`: not when it ended or went quiet over
/// `SHOWN_MS` ago.
fn on_board(session: &Session, now: i64) -> bool {
    match session.standing {
        Standing::Ended | Standing::Quiet => session.since > now - SHOWN_MS,
        Standing::Working | Standing::NeedsYou { .. } => true,
    }
}

/// Milliseconds since the epoch, by the runtime's clock (and the test clock's lead, in a
/// worker built with the `test-hooks` feature).
fn now_ms() -> i64 {
    let now = js_sys::Date::now() as i64;
    #[cfg(feature = "test-hooks")]
    let now = now + AHEAD.get();
    now
}

#[cfg(feature = "test-hooks")]
thread_local! {
    /// How far the test clock is ahead of the runtime's, read from the space's storage
    /// (`CLOCK`) as each request or alarm starts.
    static AHEAD: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

/// Where the space keeps its test clock's lead.
#[cfg(feature = "test-hooks")]
const CLOCK: &str = "test_clock";

/// A person's answer to a wait, as the space receives it.
#[derive(Deserialize)]
struct Answered {
    #[serde(flatten)]
    answer: Reply,
    version: u64,
    key: String,
}

/// The login the worker named in `LOGIN`.
fn login(req: &Request) -> Result<String> {
    req.headers()
        .get(LOGIN)?
        .ok_or_else(|| worker::Error::RustError("the worker named no login".to_owned()))
}

/// The number the query parameter `name` of `req` holds, if it holds one.
fn number(req: &Request, name: &str) -> Option<u64> {
    req.url()
        .ok()?
        .query_pairs()
        .find(|(n, _)| n == name)
        .and_then(|(_, v)| v.parse().ok())
}

/// The space's refusal: `{"error"}` with `status`.
fn refuse(status: u16, error: impl Into<String>) -> Result<Response> {
    Ok(Response::from_json(&serde_json::json!({"error": error.into()}))?.with_status(status))
}

/// What a closed wait says to an answer that came after the first.
fn closed_by(wait: &Wait) -> String {
    use fearlezz_track::Who;
    match &wait.closed {
        Some(Closed::Answered { who, place, .. }) => {
            let who = match who {
                Who::Person => "the person",
                Who::FullSend { .. } => "full send",
            };
            let place = match place {
                Where::Host => "on the host",
                Where::Tool => "in the agent's tool",
            };
            format!("the wait was answered first, by {who} {place}")
        }
        Some(Closed::Settled { .. }) => {
            "the wait closed first: the work no longer asks it".to_owned()
        }
        None if wait.taken.is_some() => {
            "the wait was answered first, and waits for GitHub to carry it out".to_owned()
        }
        Some(Closed::MovedOn { .. }) => {
            "the wait closed first: the session moved on in its tool".to_owned()
        }
        None => "the wait is open".to_owned(),
    }
}

/// Why a link, an attachment or an effort was not made, as the space answers it.
fn not_linked(not: &NotLinked) -> Result<Response> {
    match not {
        NotLinked::Missing => refuse(404, "no such effort"),
        NotLinked::ToItself => refuse(400, "an effort does not link to itself"),
        NotLinked::Loop => refuse(409, "that would make an effort part of itself"),
    }
}

/// The moment up to which the open boards were told what time alone changed.
const SETTLED: &str = "settled";

/// When what the space keeps last decayed, or when the space first armed its alarm.
const DECAYED: &str = "decayed";

/// When the space's one alarm is next due: the earliest of telling the open boards that a
/// session went quiet (`quiet`, none while no board is open or none will) and the day's decay,
/// a day after it last ran (`decayed`).
fn due(quiet: Option<i64>, decayed: i64) -> i64 {
    let decay = decayed + DAY_MS;
    quiet.map_or(decay, |quiet| quiet.min(decay))
}

/// Who a live connection is held for.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Held {
    /// A board, for the browser session it was opened with.
    Board { session: String },
    /// The companion, for the hash of the CLI token it was opened with.
    Companion { companion: String },
}

/// What the space tells companions of `waits` that closed: the answers given on the host to
/// asks a session's tool put to the person, which a hook may be waiting on. A work's ask has
/// no session and no hook waits on it.
fn delivered(waits: &[Wait]) -> Vec<Down> {
    waits
        .iter()
        .filter(|w| w.kind.settled_in_tool())
        .filter_map(|w| match &w.closed {
            Some(Closed::Answered {
                answer,
                who,
                place: Where::Host,
                ..
            }) => Some(Down::Answered(Delivered {
                session: w.session()?.clone(),
                n: w.n()?,
                answer: answer.clone(),
                who: *who,
            })),
            _ => None,
        })
        .collect()
}

/// A person's space: their signals in its SQLite, and the live connections of their boards.
#[durable_object]
#[expect(
    missing_debug_implementations,
    reason = "its state and env have no Debug; nothing prints it"
)]
pub struct SpaceRoom {
    state: State,
    env: Env,
}

impl SpaceRoom {
    fn store(&self) -> Result<Store> {
        let raw: &JsValue = self.state.as_raw().as_ref();
        Store::open(State::from(
            raw.clone().unchecked_into::<DurableObjectState>(),
        ))
    }

    /// The sessions on the board at `now`, newest activity first. A session silent for longer
    /// than it can stay on the board is not read at all; only one asking mid turn could still
    /// show then, and a week of silence leaves it.
    fn read(store: &Store, now: i64) -> Result<Vec<Session>> {
        let after = now - SHOWN_MS - TURN_MS;
        let mut sessions: Vec<Session> = store
            .recent(after, MOST_SESSIONS)?
            .iter()
            .filter_map(|signals| Session::derive(signals, now))
            .filter(|s| on_board(s, now))
            .collect();
        sessions.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.key.cmp(&b.key)));
        Ok(sessions)
    }

    /// Sends `sessions` to every open board whose session still lasts, each with its links,
    /// and closes the boards whose session ended.
    async fn push(&self, now: i64, sessions: Vec<Session>) -> Result<()> {
        if sessions.is_empty() {
            return Ok(());
        }
        let sockets = self.boards();
        // What each browser session's boards are told: the sessions with that person's links,
        // or nothing once the session ended.
        let mut told: BTreeMap<&str, Option<String>> = BTreeMap::new();
        let config = Config::from(&self.env)?;
        for (_, browser) in &sockets {
            if told.contains_key(browser.as_str()) {
                continue;
            }
            let text = match session::find(&self.env, browser).await? {
                Some(person) => {
                    let shown = shown(&self.env, &config, &person, sessions.clone())
                        .await
                        .map_err(|r| worker::Error::RustError(format!("{r:?}")))?;
                    let live = Live::Sessions {
                        now,
                        sessions: &shown,
                    };
                    Some(serde_json::to_string(&live)?)
                }
                None => None,
            };
            told.insert(browser, text);
        }
        for (socket, browser) in &sockets {
            let sent = match told.get(browser.as_str()).cloned().flatten() {
                Some(text) => socket.send_with_str(text),
                None => socket.close(Some(1008), Some(SIGNED_OUT)),
            };
            if let Err(error) = sent {
                worker::console_log!("a board missed a change: {error}");
            }
        }
        Ok(())
    }

    /// Tells every open board whose session still lasts `text`, and closes those whose session
    /// ended.
    async fn broadcast(&self, text: &str) -> Result<()> {
        for (socket, browser) in self.boards() {
            let sent = match session::find(&self.env, &browser).await? {
                Some(_) => socket.send_with_str(text),
                None => socket.close(Some(1008), Some(SIGNED_OUT)),
            };
            if let Err(error) = sent {
                worker::console_log!("a board missed a change: {error}");
            }
        }
        Ok(())
    }

    /// Tells the open boards the waits that changed, and the efforts' tree when `efforts`
    /// changed (an effort, a link, an attachment, or an attached session or its wait). A board that missed it reads it again when it opens.
    /// Every change of waits passes here, so it pushes the person's browsers too, board or none,
    /// once the boards were told. Where a companion waits on the change, it is told first.
    async fn tell_waits(&self, store: &Store, now: i64, waits: &[Wait], efforts: bool) {
        self.tell_boards(store, now, waits, efforts).await;
        self.notify(store, now, waits).await;
    }

    /// Tells the open boards the waits that changed, and the efforts' tree when it changed.
    async fn tell_boards(&self, store: &Store, now: i64, waits: &[Wait], efforts: bool) {
        if !self.watched() {
            return;
        }
        let told = async {
            if !waits.is_empty() {
                let text = serde_json::to_string(&Live::Waits { now, waits })?;
                self.broadcast(&text).await?;
            }
            if efforts {
                let tree = Self::tree(store, now)?;
                if !tree.efforts.is_empty() {
                    let text = serde_json::to_string(&Live::Efforts { tree: &tree })?;
                    self.broadcast(&text).await?;
                }
            }
            Ok::<(), worker::Error>(())
        };
        if let Err(error) = told.await {
            worker::console_error!("the boards were not told of waits or efforts: {error}");
        }
    }

    /// Pushes what of `waits` changed for the person's browsers: an ask that needs them now and
    /// was not pushed (new, or open again after GitHub refused the answer taken) is shown, if its
    /// kind pushes; one pushed that no longer needs them (answered anywhere, taken, moved on) is
    /// closed. What full send answered as it arrived was never shown, so nothing is sent for it.
    /// Every browser is pushed at once, each push given up after 10 seconds; one that fails never
    /// keeps the others from theirs, and a push never fails what changed the waits.
    async fn notify(&self, store: &Store, now: i64, waits: &[Wait]) {
        if waits.is_empty() {
            return;
        }
        let pushed = async {
            let browsers = store.browsers()?;
            if browsers.is_empty() {
                return Ok(());
            }
            let preferences = store.preferences()?;
            let mut changes = Vec::new();
            for wait in waits {
                let needs = wait.is_open() && wait.taken.is_none();
                let shown = store.shown(wait.id)?;
                if needs && !shown && !preferences.off.contains(&wait.kind) {
                    let repository = Self::repository_of(store, wait, now)?;
                    let message = push::asking(wait, repository.as_deref());
                    changes.push((wait.id, true, message));
                } else if !needs && shown {
                    let close = push::Message::Close {
                        tag: push::tag(wait.id),
                    };
                    changes.push((wait.id, false, close));
                }
            }
            if changes.is_empty() {
                return Ok(());
            }
            let config = Config::from(&self.env)?;
            let Some(pusher) = push::Pusher::of(&config).await? else {
                return Ok(());
            };
            for (id, shown, _) in &changes {
                store.show(*id, *shown)?;
            }
            let at = crate::now();
            let mut sends = Vec::new();
            for (_, shown, message) in &changes {
                let (urgency, ttl) = if *shown {
                    (push::Urgency::High, push::ASK_TTL)
                } else {
                    (push::Urgency::Low, push::CLOSE_TTL)
                };
                for (browser, to) in &browsers {
                    if *shown || !push::shows_every_push(to) {
                        let sent = pusher.send(to, message, urgency, ttl, at);
                        sends.push(async move { (browser, sent.await) });
                    }
                }
            }
            for (browser, sent) in join_all(sends).await {
                match sent {
                    push::Sent::Taken => {}
                    push::Sent::Gone => {
                        store.drop_browser(&browser.id)?;
                    }
                    push::Sent::Failed(why) => {
                        worker::console_log!("a push to {} failed: {why}", browser.id);
                    }
                }
            }
            Ok::<(), worker::Error>(())
        };
        if let Err(error) = pushed.await {
            worker::console_error!("the person's browsers were not pushed to: {error}");
        }
    }

    /// The repository the session that asks `wait` works in, when a session asks and says.
    fn repository_of(store: &Store, wait: &Wait, now: i64) -> Result<Option<String>> {
        let Some(key) = wait.session() else {
            return Ok(None);
        };
        Ok(store
            .sessions(std::slice::from_ref(key))?
            .iter()
            .filter_map(|signals| Session::derive(signals, now))
            .find_map(|session| session.place.repository))
    }

    /// Tells the open boards every session marked full send, after a mark was set or ended.
    async fn tell_marks(&self, store: &Store) {
        if !self.watched() {
            return;
        }
        let told = async {
            let text = serde_json::to_string(&Live::FullSend {
                full_send: &store.marked()?,
            })?;
            self.broadcast(&text).await
        };
        if let Err(error) = told.await {
            worker::console_error!("the boards were not told of a full send mark: {error}");
        }
    }

    /// Whether any of `waits` is of a session attached to an effort, so the tree changed.
    fn touches_efforts(store: &Store, waits: &[Wait]) -> Result<bool> {
        if waits.is_empty() {
            return Ok(false);
        }
        Ok(store
            .attachments()?
            .iter()
            .any(|a| waits.iter().any(|w| w.session() == Some(&a.session))))
    }

    /// The efforts' tree at `now`.
    fn tree(store: &Store, now: i64) -> Result<Tree> {
        let efforts = store.efforts()?;
        let attachments = store.attachments()?;
        let (sessions, waits) = Self::attached(store, &attachments, now)?;
        Ok(Facts {
            efforts: &efforts,
            attachments: &attachments,
            sessions: &sessions,
            waits: &waits,
        }
        .tree(now))
    }

    /// The attached sessions that said anything in the board's window (`SHOWN_MS` and
    /// `TURN_MS`) where they stand at `now`, and their open waits: an effort shows its recent
    /// sessions, so reading it never grows with every session it ever had.
    fn attached(
        store: &Store,
        attachments: &[fearlezz_track::Attachment],
        now: i64,
    ) -> Result<(Vec<Session>, Vec<Wait>)> {
        let mut keys: Vec<SessionKey> = attachments.iter().map(|a| a.session.clone()).collect();
        keys.sort();
        keys.dedup();
        let sessions: Vec<Session> = store
            .sessions_since(&keys, now - SHOWN_MS - TURN_MS)?
            .iter()
            .filter_map(|signals| Session::derive(signals, now))
            .collect();
        let recent: Vec<SessionKey> = sessions.iter().map(|s| s.key.clone()).collect();
        let waits = store
            .waits_of(&recent)?
            .into_iter()
            .filter(Wait::is_open)
            .collect();
        Ok((sessions, waits))
    }

    /// Effort `id` in full at `now`, if the space has it.
    fn detail(store: &Store, id: u64, now: i64) -> Result<Option<Detail>> {
        let efforts = store.efforts()?;
        let Some(effort) = efforts.iter().find(|e| e.id == id) else {
            return Ok(None);
        };
        let attachments = store.attachments()?;
        let (sessions, open) = Self::attached(store, &attachments, now)?;
        let facts = Facts {
            efforts: &efforts,
            attachments: &attachments,
            sessions: &sessions,
            waits: &open,
        };
        let row = facts.row(effort, &mut std::collections::BTreeSet::new());
        let keys: Vec<SessionKey> = row.sessions.iter().map(|m| m.session.key.clone()).collect();
        // What a session said stays in its effort's log after its signals roll into a summary.
        let ours: Vec<SessionKey> = attachments
            .iter()
            .filter(|a| a.effort == id)
            .map(|a| a.session.clone())
            .collect();
        let mut reports = Store::reports(&store.sessions(&keys)?);
        reports.extend(store.summarised(&ours)?);
        reports.sort_by_key(|r| r.at);
        let waits = store.waits_of(&keys)?;
        Ok(Some(Detail::of(
            now,
            row,
            store.links()?,
            &attachments,
            &reports,
            &waits,
        )))
    }

    /// `/answer?id=<id>`: the person's answer to wait `id` (`Answered`, with their login in `LOGIN`).
    /// Answers the wait as it now is; `409` with the wait when it closed before (naming the
    /// answer that won) or changed since the version the answer names, `400` for an answer
    /// that does not fit it, `404` for no such wait.
    async fn answer(&self, store: &Store, mut req: Request) -> Result<Response> {
        let login = login(&req)?;
        let Some(id) = number(&req, "id") else {
            return refuse(400, "name the wait by its id");
        };
        let Ok(said) = req.json::<Answered>().await else {
            return refuse(
                400,
                "send {\"answer\", \"version\", \"key\"} with the answer's fields",
            );
        };
        if said.key.is_empty() || said.key.chars().count() > LONGEST_NAME {
            return refuse(
                400,
                format!("an answer's key is 1 to {LONGEST_NAME} characters"),
            );
        }
        if let Reply::Words { words } = &said.answer
            && words.chars().count() > LONGEST_MESSAGE
        {
            return refuse(
                400,
                format!("an answer's words are at most {LONGEST_MESSAGE} characters"),
            );
        }
        let now = now_ms();
        match store.answer(id, said.answer, said.version, said.key, login, now)? {
            Ok(changed) => {
                let efforts = Self::touches_efforts(store, &changed)?;
                let mut downs = delivered(&changed);
                if let Some(session) = changed.iter().find_map(|w| {
                    (w.kind == fearlezz_track::WaitKind::FullSend
                        && matches!(
                            &w.closed,
                            Some(Closed::Answered {
                                answer: Reply::Yes,
                                ..
                            })
                        ))
                    .then(|| w.session())
                    .flatten()
                }) {
                    downs.push(Down::FullSend {
                        session: session.clone(),
                        on: true,
                    });
                    self.tell_marks(store).await;
                }
                self.tell_companions(&downs).await;
                self.tell_waits(store, now, &changed, efforts).await;
                match changed.first() {
                    Some(wait) => Response::from_json(wait),
                    None => refuse(404, "no such wait"),
                }
            }
            Err(NotTaken::Missing) => refuse(404, "no such wait"),
            Err(NotTaken::Refused(why, wait)) => {
                let (status, error) = match why {
                    Refused::Closed | Refused::Taken => (409, closed_by(&wait)),
                    Refused::Stale => (
                        409,
                        format!(
                            "the wait changed since version {}; it is at version {}",
                            said.version, wait.version
                        ),
                    ),
                    Refused::Unfit => (
                        400,
                        "the answer does not fit the wait: a question takes an option or words, anything else yes or no".to_owned(),
                    ),
                };
                Ok(
                    Response::from_json(&serde_json::json!({"error": error, "wait": wait}))?
                        .with_status(status),
                )
            }
        }
    }

    /// Where the sessions marked full send work, by repository (lowercased) and branch; a
    /// session that ended answers nothing any more.
    fn marked(store: &Store, now: i64) -> Result<Vec<(String, String)>> {
        let keys = store.full_sends()?;
        Ok(store
            .sessions(&keys)?
            .iter()
            .filter_map(|signals| Session::derive(signals, now))
            .filter(|session| session.standing != Standing::Ended)
            .filter_map(|session| place(&session))
            .collect())
    }

    /// `/asks`: settles what a work asks of the person now (`Asks`), answering what changed
    /// and what full send took (`Settled`), which the work's room carries out. Full send answers
    /// a work's asks when a session marked so works on its repository and branch.
    async fn asks(&self, store: &Store, mut req: Request) -> Result<Response> {
        let asks: Asks = req.json().await?;
        let now = now_ms();
        let at = (
            asks.work.repository.to_lowercase(),
            asks.work.branch.clone(),
        );
        let full_send = Self::marked(store, now)?.contains(&at);
        let merged = asks.merged.then(|| asks.work.clone());
        let settled = store.asks(asks, full_send, now)?;
        let closed = match merged {
            Some(work) => store.merged(work, Self::working_at(store, &at, now)?, now)?,
            None => Vec::new(),
        };
        self.tell_waits(store, now, &settled.changed, !closed.is_empty())
            .await;
        Response::from_json(&settled)
    }

    /// The attached sessions that work at `place` (a repository lowercased and a branch): the
    /// ones whose efforts that place's merge closes.
    fn working_at(store: &Store, place: &(String, String), now: i64) -> Result<Vec<SessionKey>> {
        let mut keys: Vec<SessionKey> = store
            .attachments()?
            .into_iter()
            .map(|a| a.session)
            .collect();
        keys.sort();
        keys.dedup();
        Ok(store
            .sessions(&keys)?
            .iter()
            .filter_map(|signals| Session::derive(signals, now))
            .filter(|session| self::place(session).as_ref() == Some(place))
            .map(|session| session.key)
            .collect())
    }

    /// `/done?id=<id>`: the person says effort `id` is done or not (`{"done"}`). Answers the
    /// effort as it now is; `404` for one the space does not have.
    async fn done(&self, store: &Store, mut req: Request) -> Result<Response> {
        #[derive(Deserialize)]
        struct Saying {
            done: bool,
        }
        let Some(id) = number(&req, "id") else {
            return refuse(400, "name the effort by its id");
        };
        let Ok(said) = req.json::<Saying>().await else {
            return refuse(400, "send {\"done\": true} or {\"done\": false}");
        };
        let now = now_ms();
        match store.finish(id, said.done, now)? {
            Some(effort) => {
                self.tell_waits(store, now, &[], true).await;
                Response::from_json(&effort)
            }
            None => refuse(404, "no such effort"),
        }
    }

    /// `/refuse?id=<id>`: GitHub would not carry out the answer taken for wait `id`, for
    /// `{"why"}` in plain words, so it waits for the person again.
    async fn refuse_wait(&self, store: &Store, mut req: Request) -> Result<Response> {
        #[derive(Deserialize)]
        struct Why {
            why: String,
        }
        let Some(id) = number(&req, "id") else {
            return refuse(400, "name the wait by its id");
        };
        let why: Why = req.json().await?;
        let Some(wait) = store.refuse(id, why.why)? else {
            return refuse(404, "no such wait");
        };
        let now = now_ms();
        let changed = std::slice::from_ref(&wait);
        let efforts = Self::touches_efforts(store, changed)?;
        self.tell_waits(store, now, changed, efforts).await;
        Response::from_json(&wait)
    }

    /// `/efforts` (POST): makes an effort the person names (`NewEffort`).
    async fn make_effort(&self, store: &Store, mut req: Request) -> Result<Response> {
        let Ok(new) = req.json::<NewEffort>().await else {
            return refuse(
                400,
                "send {\"title\"} and, if you like, \"parent\" and \"done\"",
            );
        };
        let count = new.title.trim().chars().count();
        if count == 0 || count > LONGEST_NAME {
            return refuse(
                400,
                format!("an effort's title is 1 to {LONGEST_NAME} characters"),
            );
        }
        let now = now_ms();
        match store.make_effort(new, now)? {
            Ok(effort) => {
                self.tell_waits(store, now, &[], true).await;
                Response::from_json(&effort)
            }
            Err(not) => not_linked(&not),
        }
    }

    /// `/link?from=<id>`: links effort `from` to another as the person says (`{"link", "to"}`).
    async fn link(&self, store: &Store, mut req: Request) -> Result<Response> {
        #[derive(Deserialize)]
        struct Linking {
            link: LinkKind,
            to: u64,
        }
        let Some(from) = number(&req, "from") else {
            return refuse(400, "name the effort the link is from by its id");
        };
        let Ok(said) = req.json::<Linking>().await else {
            return refuse(400, "send {\"link\", \"to\"}, the link one of the eight");
        };
        let now = now_ms();
        match store.link(from, said.link, said.to, now)? {
            Ok(link) => {
                self.tell_waits(store, now, &[], true).await;
                Response::from_json(&link)
            }
            Err(not) => not_linked(&not),
        }
    }

    /// `/attach`: attaches a session to an effort as the person says (`{"session", "effort"}`).
    async fn attach(&self, store: &Store, mut req: Request) -> Result<Response> {
        #[derive(Deserialize)]
        struct Attaching {
            session: SessionKey,
            effort: u64,
        }
        let Ok(said) = req.json::<Attaching>().await else {
            return refuse(400, "send {\"session\": {\"agent\", \"id\"}, \"effort\"}");
        };
        let now = now_ms();
        match store.attach(said.session, said.effort, now)? {
            Ok(attachment) => {
                self.tell_waits(store, now, &[], true).await;
                Response::from_json(&attachment)
            }
            Err(not) => not_linked(&not),
        }
    }

    /// `/full-send`: the person marks a session full send or refuses it
    /// (`{"session", "approve"}`). Answers `{"full_send"}`, the mark as it now is or null.
    async fn full_send(&self, store: &Store, mut req: Request) -> Result<Response> {
        #[derive(Deserialize)]
        struct Marking {
            session: SessionKey,
            approve: bool,
        }
        let login = login(&req)?;
        let Ok(said) = req.json::<Marking>().await else {
            return refuse(400, "send {\"session\": {\"agent\", \"id\"}, \"approve\"}");
        };
        let now = now_ms();
        let (mark, changed) = store.full_send(said.session.clone(), said.approve, login, now)?;
        let efforts = Self::touches_efforts(store, &changed)?;
        self.tell_marks(store).await;
        let mut downs = vec![Down::FullSend {
            session: said.session,
            on: mark.is_some(),
        }];
        downs.extend(delivered(&changed));
        self.tell_companions(&downs).await;
        self.tell_waits(store, now, &changed, efforts).await;
        Response::from_json(&serde_json::json!({"full_send": mark, "closed": changed}))
    }

    /// `/push`: the browsers push is on in and which kinds push (`push::Push`).
    fn push_list(store: &Store) -> Result<Response> {
        Response::from_json(&push::Push {
            browsers: store.browsers()?.into_iter().map(|(b, _)| b).collect(),
            preferences: store.preferences()?,
        })
    }

    /// `/push/browsers`: keeps the subscription the worker checked (`push::Subscription`).
    async fn push_subscribe(store: &Store, mut req: Request) -> Result<Response> {
        let subscription: push::Subscription = req.json().await?;
        let id = push::id_of(&subscription.endpoint).await?;
        match store.add_browser(id, subscription, now_ms())? {
            Some(browser) => Response::from_json(&browser),
            None => refuse(
                409,
                format!(
                    "push is on in {} browsers already; turn one off first",
                    push::MOST_BROWSERS
                ),
            ),
        }
    }

    /// `/push/off?id=<id>`: forgets a browser.
    fn push_off(store: &Store, req: &Request) -> Result<Response> {
        let url = req.url()?;
        let Some(id) = url.query_pairs().find(|(n, _)| n == "id").map(|(_, v)| v) else {
            return refuse(400, "name the browser by its id");
        };
        if store.drop_browser(&id)? {
            Response::from_json(&serde_json::json!({ "off": id }))
        } else {
            refuse(404, "no such browser")
        }
    }

    /// `/push/preferences`: which kinds of ask push, `{"off": [kind]}`.
    async fn push_preferences(store: &Store, mut req: Request) -> Result<Response> {
        let Ok(preferences) = req.json::<push::Preferences>().await else {
            return refuse(
                400,
                "send {\"off\": [kind]}, each kind one of question, permission, merge, accept, look, by_hand, full_send",
            );
        };
        let mut preferences = preferences;
        preferences.off.sort();
        preferences.off.dedup();
        store.set_preferences(&preferences)?;
        Response::from_json(&preferences)
    }

    /// `/push/test`: pushes a test to every browser, forgetting those whose push service says
    /// they are gone. Answers how many took it, were gone, and failed.
    async fn push_test(&self, store: &Store) -> Result<Response> {
        let config = Config::from(&self.env)?;
        let Some(pusher) = push::Pusher::of(&config).await? else {
            return refuse(409, "this host does not push: its VAPID key is not set");
        };
        let message = push::Message::Show {
            title: "Push works".to_owned(),
            body: "This is how Fearlezz tells you something needs you.".to_owned(),
            tag: "test".to_owned(),
            url: "/settings".to_owned(),
            later: false,
        };
        let (mut sent, mut gone, mut failed) = (0, 0, 0);
        let now = crate::now();
        for (browser, subscription) in store.browsers()? {
            match pusher
                .send(&subscription, &message, push::Urgency::Normal, 60, now)
                .await
            {
                push::Sent::Taken => sent += 1,
                push::Sent::Gone => {
                    store.drop_browser(&browser.id)?;
                    gone += 1;
                }
                push::Sent::Failed(why) => {
                    worker::console_log!("a test push to {} failed: {why}", browser.id);
                    failed += 1;
                }
            }
        }
        Response::from_json(&serde_json::json!({"sent": sent, "gone": gone, "failed": failed}))
    }

    /// The open boards, each with the browser session it is held for.
    fn boards(&self) -> Vec<(WebSocket, String)> {
        self.state
            .get_websockets()
            .into_iter()
            .filter_map(
                |socket| match socket.deserialize_attachment::<Held>().ok()?? {
                    Held::Board { session } => Some((socket, session)),
                    Held::Companion { .. } => None,
                },
            )
            .collect()
    }

    /// Whether a board is open on the space.
    fn watched(&self) -> bool {
        !self.boards().is_empty()
    }

    /// Tells the person's open companions `downs`, and closes those whose token ended. A
    /// companion that missed it is told again when it connects.
    async fn tell_companions(&self, downs: &[Down]) {
        if downs.is_empty() {
            return;
        }
        for socket in self.state.get_websockets() {
            let Some(Held::Companion { companion }) =
                socket.deserialize_attachment::<Held>().ok().flatten()
            else {
                continue;
            };
            let told = async {
                if !cli::holds(&self.env, &companion).await? {
                    return socket.close(Some(1008), Some(TOKEN_ENDED));
                }
                for down in downs {
                    socket.send_with_str(serde_json::to_string(down)?)?;
                }
                Ok::<(), worker::Error>(())
            };
            if let Err(error) = told.await {
                worker::console_log!("a companion missed what the person said: {error}");
            }
        }
    }

    /// What holds now, which a companion is greeted with.
    fn now(store: &Store, now: i64) -> Result<Down> {
        Ok(Down::Now {
            full_send: store.marked()?,
            answers: delivered(&store.closed_since(now - ANSWERS_MS)?)
                .into_iter()
                .filter_map(|d| match d {
                    Down::Answered(answer) => Some(answer),
                    Down::Now { .. }
                    | Down::FullSend { .. }
                    | Down::StatusAsked(_)
                    | Down::Other => None,
                })
                .collect(),
            status: store.status_asks()?,
        })
    }

    /// `/status`: the person asks session `{"session"}` for its status. Answers its last word
    /// when it is not at work, the report it gave since it last moved on, or `delivered` once
    /// the request is kept, told to its companion now or when it next connects
    /// (`fearlezz_track::StatusAnswer`); `404` for a session the space
    /// does not have.
    async fn status(&self, store: &Store, mut req: Request) -> Result<Response> {
        #[derive(Deserialize)]
        struct Asking {
            session: SessionKey,
        }
        let Ok(said) = req.json::<Asking>().await else {
            return refuse(400, "send {\"session\": {\"agent\", \"id\"}}");
        };
        let now = now_ms();
        let Some(signals) = store.sessions(std::slice::from_ref(&said.session))?.pop() else {
            return refuse(404, "no such session");
        };
        let answer = StatusAnswer::of(&signals, now);
        if answer == StatusAnswer::Delivered {
            let ask = store.ask_status(&said.session, now)?;
            self.tell_companions(&[Down::StatusAsked(ask)]).await;
        }
        Response::from_json(&answer)
    }

    /// Lets what the space keeps decay at `now` and notes when it did.
    async fn decay(store: &Store, now: i64) -> Result<()> {
        let decayed = store.decay(now)?;
        if decayed.rolled + decayed.archived + decayed.dropped > 0 {
            worker::console_log!("the space decayed: {decayed:?}");
        }
        store.put(DECAYED, now).await
    }

    /// Sets the one alarm for what is due first (`due`): the day's decay, and while a board is
    /// open, when time alone next moves a session on it; none is needed for that when nobody
    /// looks, since a board reads the time it opens at. A session that went quiet after `told`
    /// (when the boards were last told; by default the time the last alarm kept) has it run at
    /// once: it may have gone quiet while its signal was being pushed, after the push read it at
    /// work. The sessions are read after anything awaited, since setting the alarm replaces the
    /// one set before, and a read from before another request's signal would put that signal's
    /// change off; an older `told` only runs it sooner.
    async fn arm(&self, store: &Store, told: Option<i64>) -> Result<()> {
        let watched = self.watched();
        let told = match told {
            Some(told) => told,
            None if watched => store.get(SETTLED).await?.unwrap_or(0),
            None => 0,
        };
        let decayed = match store.get(DECAYED).await? {
            Some(decayed) => decayed,
            None => {
                let now = now_ms();
                store.put(DECAYED, now).await?;
                now
            }
        };
        let now = now_ms();
        let quiet = if watched {
            Self::read(store, now)?
                .iter()
                .filter_map(|s| match next_change(s) {
                    Some(at) if at > now => Some(at),
                    _ if s.standing == Standing::Quiet && s.since > told => Some(now),
                    _ => None,
                })
                .min()
        } else {
            None
        };
        let next = due(quiet, decayed);
        let wait = u64::try_from(next - now).unwrap_or(0);
        self.state
            .storage()
            .set_alarm(Duration::from_millis(wait))
            .await
    }
}

impl DurableObject for SpaceRoom {
    fn new(state: State, env: Env) -> Self {
        SpaceRoom { state, env }
    }

    /// `/signals` keeps a batch and pushes the sessions it changed; `/board` answers the board
    /// without links (`Read`); `/connect?session=<id>` takes a board's live connection, held
    /// for that browser session; `/companion` takes the companion's socket, held for the token
    /// hash in `TOKEN`. Only the worker reaches these.
    async fn fetch(&self, mut req: Request) -> Result<Response> {
        let store = self.store()?;
        #[cfg(feature = "test-hooks")]
        AHEAD.set(store.get(CLOCK).await?.unwrap_or(0));
        match req.path().as_str() {
            "/signals" => {
                let batch: Batch = req.json().await?;
                let now = now_ms();
                let kept = store.keep(batch.signals, now)?;
                let changed: Vec<Session> = store
                    .sessions(&kept.sessions)?
                    .iter()
                    .filter_map(|signals: &Vec<Signal>| Session::derive(signals, now))
                    .collect();
                let attached = store
                    .attachments()?
                    .iter()
                    .any(|a| kept.sessions.contains(&a.session));
                if let Err(error) = self.push(now, changed).await {
                    worker::console_error!("the boards were not told of new signals: {error}");
                }
                // Full send answers an ask as its signal arrives; a hook may be waiting on it.
                self.tell_companions(&delivered(&kept.waits)).await;
                self.tell_waits(&store, now, &kept.waits, kept.efforts || attached)
                    .await;
                self.arm(&store, None).await?;
                Response::from_json(&kept.accepted)
            }
            "/inbox" => {
                let now = now_ms();
                Response::from_json(&Inbox::of(store.open_waits(MOST_WAITS)?, now))
            }
            "/answer" => self.answer(&store, req).await,
            "/efforts" if req.method() == Method::Post => self.make_effort(&store, req).await,
            "/efforts" => Response::from_json(&Self::tree(&store, now_ms())?),
            "/effort" => {
                let Some(id) = number(&req, "id") else {
                    return refuse(400, "name the effort by its id");
                };
                let now = now_ms();
                match Self::detail(&store, id, now)? {
                    Some(detail) => Response::from_json(&detail),
                    None => refuse(404, "no such effort"),
                }
            }
            "/asks" => self.asks(&store, req).await,
            "/wait" => match number(&req, "id").map(|id| store.wait(id)).transpose()? {
                Some(Some(wait)) => Response::from_json(&wait),
                Some(None) | None => refuse(404, "no such wait"),
            },
            "/refuse" => self.refuse_wait(&store, req).await,
            "/marked" => Response::from_json(&Self::marked(&store, now_ms())?),
            "/link" => self.link(&store, req).await,
            "/done" => self.done(&store, req).await,
            "/attach" => self.attach(&store, req).await,
            "/full-send" => self.full_send(&store, req).await,
            "/status" => self.status(&store, req).await,
            "/push" => Self::push_list(&store),
            "/push/browsers" => Self::push_subscribe(&store, req).await,
            "/push/off" => Self::push_off(&store, &req),
            "/push/preferences" => Self::push_preferences(&store, req).await,
            "/push/test" => self.push_test(&store).await,
            "/companion" => {
                let Some(hash) = req.headers().get(TOKEN)? else {
                    return Response::error("the worker named no token", 400);
                };
                let pair = WebSocketPair::new()?;
                self.state.accept_web_socket(&pair.server);
                pair.server
                    .serialize_attachment(Held::Companion { companion: hash })?;
                pair.server
                    .send_with_str(serde_json::to_string(&Self::now(&store, now_ms())?)?)?;
                Response::from_websocket(pair.client)
            }
            "/recent" => {
                let now = now_ms();
                let days = number(&req, "days").unwrap_or(u64::from(recent::WINDOWS[0]));
                let after = now - i64::try_from(days).unwrap_or(0) * DAY_MS;
                let facts = store.recent_facts(after)?;
                Response::from_json(&recent::Kept {
                    now,
                    efforts: facts.efforts,
                    attachments: facts.attachments,
                    sessions: facts
                        .signals
                        .iter()
                        .filter_map(|signals| Session::derive(signals, now))
                        .collect(),
                    waits: facts.waits,
                    merged: facts.merged,
                })
            }
            "/board" => {
                let now = now_ms();
                Response::from_json(&Read {
                    now,
                    sessions: Self::read(&store, now)?,
                })
            }
            "/connect" => {
                let url = req.url()?;
                let Some(browser) = url
                    .query_pairs()
                    .find(|(n, _)| n == "session")
                    .map(|(_, v)| v.into_owned())
                else {
                    return Response::error("connect names no session", 400);
                };
                let Some(person) = session::find(&self.env, &browser).await? else {
                    return Response::error(SIGN_IN, 401);
                };
                // The links are read first: the room serves other requests while it awaits, and
                // a board must be told its snapshot before any change. So the sessions are read
                // again after, and the links read once more if a signal changed them meanwhile;
                // from that read on nothing awaits until the board is accepted and told.
                let now = now_ms();
                let config = Config::from(&self.env)?;
                let mut sessions = Self::read(&store, now)?;
                let shown = loop {
                    let shown = shown(&self.env, &config, &person, sessions.clone())
                        .await
                        .map_err(|r| worker::Error::RustError(format!("{r:?}")))?;
                    let again = Self::read(&store, now)?;
                    if again == sessions {
                        break shown;
                    }
                    sessions = again;
                };
                let pair = WebSocketPair::new()?;
                self.state.accept_web_socket(&pair.server);
                pair.server
                    .serialize_attachment(Held::Board { session: browser })?;
                pair.server
                    .send_with_str(serde_json::to_string(&Live::Board {
                        now,
                        sessions: &shown,
                        inbox: &Inbox::of(store.open_waits(MOST_WAITS)?, now),
                        full_send: &store.marked()?,
                        answered: store.answered_since(now - 7 * DAY_MS)?,
                    })?)?;
                // A mark already kept stays: moving it would lose a quiet session the alarm has
                // yet to tell the boards already open.
                if store.get(SETTLED).await?.is_none() {
                    store.put(SETTLED, now).await?;
                }
                self.arm(&store, None).await?;
                Response::from_websocket(pair.client)
            }
            #[cfg(feature = "test-hooks")]
            "/__test/clock" => {
                #[derive(Deserialize)]
                struct Clock {
                    ahead: i64,
                }
                let clock: Clock = req.json().await?;
                store.put(CLOCK, clock.ahead).await?;
                Ok(Response::empty()?.with_status(204))
            }
            #[cfg(feature = "test-hooks")]
            "/__test/alarm" if req.method() == Method::Post => {
                Self::decay(&store, now_ms()).await?;
                self.alarm().await?;
                Response::from_json(&store.kept()?)
            }
            #[cfg(feature = "test-hooks")]
            "/__test/alarm" => {
                let at = self.state.storage().get_alarm().await?;
                let real = js_sys::Date::now() as i64;
                Response::from_json(&serde_json::json!({ "in": at.map(|at| at - real) }))
            }
            _ => Response::error("not found", 404),
        }
    }

    /// Lets what the space keeps decay once a day was due, pushes the sessions that went quiet
    /// since the boards were last told, then has the alarm run again for the next. It is set
    /// again before anything that can fail is pushed, so a failed push never leaves an open
    /// board without its alarm.
    async fn alarm(&self) -> Result<Response> {
        let store = self.store()?;
        #[cfg(feature = "test-hooks")]
        AHEAD.set(store.get(CLOCK).await?.unwrap_or(0));
        let now = now_ms();
        if let Some(decayed) = store.get(DECAYED).await?
            && decayed + DAY_MS <= now
        {
            Self::decay(&store, now).await?;
        }
        let sessions = Self::read(&store, now)?;
        self.arm(&store, Some(now)).await?;
        let settled = store.get(SETTLED).await?.unwrap_or(0);
        let quiet: Vec<Session> = sessions
            .into_iter()
            .filter(|s| s.standing == Standing::Quiet && s.since > settled && s.since <= now)
            .collect();
        self.push(now, quiet).await?;
        store.put(SETTLED, now).await?;
        Response::empty()
    }

    /// Boards and companions only listen; what they send is ignored.
    #[expect(
        clippy::unused_async_trait_impl,
        reason = "the trait's signature is async"
    )]
    async fn websocket_message(
        &self,
        _socket: WebSocket,
        _message: WebSocketIncomingMessage,
    ) -> Result<()> {
        Ok(())
    }

    #[expect(
        clippy::unused_async_trait_impl,
        reason = "the trait's signature is async"
    )]
    async fn websocket_close(
        &self,
        socket: WebSocket,
        code: usize,
        reason: String,
        _was_clean: bool,
    ) -> Result<()> {
        // 1005 and 1006 say no code was sent; they may not be sent back.
        let code = u16::try_from(code)
            .ok()
            .filter(|c| !matches!(c, 1005 | 1006))
            .unwrap_or(1000);
        socket.close(Some(code), Some(reason))
    }
}
