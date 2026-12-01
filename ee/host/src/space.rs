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
//! The board is "what is happening now": each session's standing and since when, newest
//! activity first, and for a session whose repository and branch the host holds a work of, the
//! work's page when the person may read that repository. The space pushes a session to the
//! open boards as its signals arrive, and its alarm pushes one that went quiet without a word.

mod store;

use std::collections::BTreeMap;
use std::time::Duration;

use fearlezz_track::{Batch, Need, QUIET_MS, Session, Signal, Standing, TURN_MS};
use serde::{Deserialize, Serialize};
use wasm_bindgen::{JsCast as _, JsValue};
use worker::worker_sys::DurableObjectState;
use worker::{
    DurableObject, Env, Headers, Method, Request, RequestInit, Response, Result, State, WebSocket,
    WebSocketIncomingMessage, WebSocketPair, durable_object,
};

use crate::access::{self, Action, Person, Viewer};
use crate::{Answer, Config, Refusal, cli, pages, session, work};
use store::Store;

/// The most signals one batch may carry; the companion sends more in several.
pub(crate) const MOST_SIGNALS: usize = 500;

/// The largest body a batch may have, in bytes: 500 signals of the longest names fit.
const MOST_BYTES: usize = 1024 * 1024;

/// The longest a session's id, or a repository, branch or folder name may be, in characters.
pub(crate) const LONGEST_NAME: usize = 256;

/// The largest number a signal's place and time may be: they are JavaScript numbers on the page
/// and in the store.
const SAFE: u64 = (1 << 53) - 1;

/// The most sessions the board shows.
const MOST_SESSIONS: usize = 200;

/// A day, in milliseconds.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// How long a session that ended or went quiet stays on the board.
const SHOWN_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// What a board whose session ended is told.
const SIGNED_OUT: &str = "Your sign in ended; sign in again to see your board.";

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

/// `GET /board`: the board page, for a signed in person; anyone else signs in first.
pub(crate) async fn page(req: &Request, env: &Env, config: &Config) -> Answer {
    match session::read(req, env).await? {
        Some(_) => pages::app(env, config, &Headers::new()).await,
        None => session::to_sign_in("/board"),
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

async fn signed_in(req: &Request, env: &Env) -> Result<Person, Refusal> {
    session::read(req, env)
        .await?
        .ok_or_else(|| Refusal::new(401, SIGN_IN))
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
    Board { now: i64, sessions: &'a [Shown] },
    Sessions { now: i64, sessions: &'a [Shown] },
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

/// Milliseconds since the epoch, by the runtime's clock.
fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

/// The moment up to which the open boards were told what time alone changed.
const SETTLED: &str = "settled";

/// Who a board's live connection is held for: the browser session it was opened with.
#[derive(Serialize, Deserialize)]
struct Held {
    session: String,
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
        let sockets: Vec<(WebSocket, String)> = self
            .state
            .get_websockets()
            .into_iter()
            .filter_map(|socket| {
                let held = socket.deserialize_attachment::<Held>().ok()??;
                Some((socket, held.session))
            })
            .collect();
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

    /// Whether a board is open on the space.
    fn watched(&self) -> bool {
        !self.state.get_websockets().is_empty()
    }

    /// Has the alarm run when time alone next moves a session on the board, while a board is
    /// open; none is needed when nobody looks, since a board reads the time it opens at.
    async fn arm(&self, sessions: &[Session], now: i64) -> Result<()> {
        if !self.watched() {
            return Ok(());
        }
        let Some(next) = sessions
            .iter()
            .filter_map(next_change)
            .filter(|&at| at > now)
            .min()
        else {
            return Ok(());
        };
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
    /// for that browser session. Only the worker reaches these.
    async fn fetch(&self, mut req: Request) -> Result<Response> {
        let store = self.store()?;
        match req.path().as_str() {
            "/signals" => {
                let batch: Batch = req.json().await?;
                let (accepted, changed) = store.keep(&batch.signals)?;
                let now = now_ms();
                let changed: Vec<Session> = store
                    .sessions(&changed)?
                    .iter()
                    .filter_map(|signals: &Vec<Signal>| Session::derive(signals, now))
                    .collect();
                if let Err(error) = self.push(now, changed).await {
                    worker::console_error!("the boards were not told of new signals: {error}");
                }
                // The board is read again only for a board that is open.
                if self.watched() {
                    self.arm(&Self::read(&store, now)?, now).await?;
                }
                Response::from_json(&accepted)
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
                let pair = WebSocketPair::new()?;
                self.state.accept_web_socket(&pair.server);
                pair.server
                    .serialize_attachment(Held { session: browser })?;
                let now = now_ms();
                let sessions = Self::read(&store, now)?;
                let config = Config::from(&self.env)?;
                let shown = shown(&self.env, &config, &person, sessions.clone())
                    .await
                    .map_err(|r| worker::Error::RustError(format!("{r:?}")))?;
                pair.server
                    .send_with_str(serde_json::to_string(&Live::Board {
                        now,
                        sessions: &shown,
                    })?)?;
                // A mark already kept stays: moving it would lose a quiet session the alarm has
                // yet to tell the boards already open.
                if store.get(SETTLED).await?.is_none() {
                    store.put(SETTLED, now).await?;
                }
                self.arm(&sessions, now).await?;
                Response::from_websocket(pair.client)
            }
            _ => Response::error("not found", 404),
        }
    }

    /// Pushes the sessions that went quiet since the boards were last told, then has the alarm
    /// run again for the next. It is set again before anything that can fail is pushed, so a
    /// failed push never leaves an open board without its alarm.
    async fn alarm(&self) -> Result<Response> {
        let store = self.store()?;
        let now = now_ms();
        let sessions = Self::read(&store, now)?;
        self.arm(&sessions, now).await?;
        let settled = store.get(SETTLED).await?.unwrap_or(0);
        let quiet: Vec<Session> = sessions
            .into_iter()
            .filter(|s| s.standing == Standing::Quiet && s.since > settled && s.since <= now)
            .collect();
        self.push(now, quiet).await?;
        store.put(SETTLED, now).await?;
        Response::empty()
    }

    /// Boards only listen; what they send is ignored.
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
