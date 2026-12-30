//! Rooms: one Durable Object per piece of work and one per repository, each holding the
//! WebSockets of the pages open on it. A page that connects gets the snapshot from D1, the one
//! record (a work's, or a repository's listing). A work's room also runs every write to its
//! work (`work::Write`), one at a time, so its pages get the events in the order of their
//! sequence numbers and the review is derived from the state the writes before it left. A
//! repository's room sends each work as it now stands. The sockets hibernate with the object,
//! so an idle room costs nothing while its pages stay connected.
//!
//! Nothing a write runs waits for GitHub. A work's room also runs its alarm for the work: when
//! the work is due it observes it, asking GitHub again where it stands (`reconcile.rs`), and it
//! sends what the work owes GitHub (`outbox.rs`). A write that can move the review has the alarm
//! run right after; the alarm never runs twice at once, so the pull request gets one check run
//! and one comment and always the newest review. A GitHub that hangs or fails only delays it:
//! what it failed stays owed, and the alarm is set again for the soonest of what is owed, when
//! the work is due, and the five minutes the pages' access is asked at.
//!
//! A page stays open only while its viewer may still see it, the rule every page follows
//! (`access::sees`, GitHub's word cached 5 minutes): before each event the room asks the cache
//! alone, and on an alarm, at least every 5 minutes and right after an event the
//! cache could not answer for, it asks GitHub for each page a person opened, and closes with
//! `1008` the pages whose session ended or whose access GitHub took away. A share link's pages
//! stay until the link is revoked.
//!
//! A work's room is named by the work's id, a repository's by `repo:<owner/name>`; ids are hex,
//! so the two never meet. The class keeps its first name, `WorkRoom`.

use std::time::Duration;

use fearlezz_proof::events::Live;
use serde::{Deserialize, Serialize};
use wasm_bindgen::{JsCast as _, JsValue};
use worker::worker_sys::DurableObjectState;
use worker::{
    DurableObject, Env, Method, Request, RequestInit, Response, Result, State, WebSocket,
    WebSocketIncomingMessage, WebSocketPair, durable_object,
};

use crate::access::{self, Asking, GITHUB_SECONDS, Viewer};
use crate::reconcile::Ended;
use crate::work::Derive;
use crate::{Config, notify, outbox, reconcile, repository, session, share, work};

/// Who a page's live connection is held for, which says how long it stays open: the viewer as
/// the socket keeps it, with no token, so a session that ends ends its pages.
#[derive(Serialize, Deserialize)]
pub(crate) enum Held {
    /// Someone the repository's rule let in, with their session when signed in: open while
    /// the rule still lets them in.
    Person {
        session: Option<String>,
        repo: String,
    },
    /// Someone holding a share link: open until the link is revoked, which closes the sockets
    /// carrying its `tag`.
    Link { tag: String },
}

impl Held {
    /// How a page of the repository `repo` (lowercased) the policy let `viewer` see is held.
    pub(crate) fn of(viewer: Viewer<'_>, repo: &str) -> Held {
        match viewer {
            Viewer::Share(link) => Held::Link {
                tag: share::tag(&link.id),
            },
            Viewer::Person(person) => Held::Person {
                session: person.session().map(str::to_owned),
                repo: repo.to_owned(),
            },
            Viewer::Anonymous => Held::Person {
                session: None,
                repo: repo.to_owned(),
            },
        }
    }
}

/// The kind of event that came after pages first listened: a page says in its live address that it
/// knows it (`?knows=said`), and its socket then carries this tag.
pub(crate) const SAID: &str = "knows:said";

/// How a page's live address says it knows [`SAID`].
const KNOWS_SAID: (&str, &str) = ("knows", "said");

/// How the socket of a page that does not know an event is closed: any code but `1008`, on which a
/// page opens again and gets a fresh snapshot, which holds what the event said.
const OPEN_AGAIN: u16 = 4000;

/// Why a page whose viewer may no longer see it is closed.
const ACCESS_ENDED: &str = "Your access to this page ended; sign in again to see it.";

/// The work a work's room is of, kept in its storage, so its alarm knows what to observe.
const WORK: &str = "work";

/// The room's own state, owned, so a write the room runs holds it.
fn own(state: &State) -> State {
    let raw: &JsValue = state.as_raw().as_ref();
    State::from(raw.clone().unchecked_into::<DurableObjectState>())
}

/// Has the room's alarm run now, before the 5 minute one it may have set.
async fn alarm_now(state: &State) -> Result<()> {
    state.storage().set_alarm(Duration::ZERO).await
}

/// Has the room's alarm run within `wait`, keeping one already set sooner.
async fn alarm_within(state: &State, wait: Duration) -> Result<()> {
    let storage = state.storage();
    let at = js_sys::Date::now() + wait.as_millis() as f64;
    match storage.get_alarm().await? {
        Some(set) if (set as f64) <= at => Ok(()),
        _ => storage.set_alarm(wait).await,
    }
}

/// Has the room's alarm run by `at` (seconds since the epoch), keeping one already set sooner.
async fn alarm_by(state: &State, at: f64) -> Result<()> {
    let wait = (at - js_sys::Date::now() / 1000.0).max(0.0);
    alarm_within(state, Duration::from_secs_f64(wait)).await
}

/// Remembers that the room is of work `work`, for its alarm.
async fn of_work(state: &State, work: &str) -> Result<()> {
    let storage = state.storage();
    if storage.get::<String>(WORK).await?.as_deref() != Some(work) {
        storage.put(WORK, work).await?;
    }
    Ok(())
}

/// The pages open in a room, owned, so a write the room runs holds them.
pub struct Pages {
    state: State,
    env: Env,
}

impl Pages {
    fn of(state: &State, env: &Env) -> Pages {
        Pages {
            state: own(state),
            env: env.clone(),
        }
    }

    /// Sends `text` to every open page whose viewer may still see it, as the cache says. When
    /// it cannot say, the page gets it and the alarm asks GitHub right after. A page opened from an
    /// older version that does not know the kind `new` of the event opens again instead.
    pub(crate) async fn send(&self, text: &str, new: Option<&str>) {
        let (open, unknown) = self.admitted(Asking::Cache).await;
        for socket in open {
            if new.is_some_and(|new| !self.state.get_tags(&socket).iter().any(|tag| tag == new)) {
                if let Err(error) = socket.close(Some(OPEN_AGAIN), Some("open again")) {
                    worker::console_log!("a page did not close: {error}");
                }
                continue;
            }
            // A page that went away is cleaned up by its close; the rest still get it.
            if let Err(error) = socket.send_with_str(text) {
                worker::console_log!("a page missed an event: {error}");
            }
        }
        if unknown && let Err(error) = alarm_now(&self.state).await {
            worker::console_error!("the room did not ask again who sees its pages: {error}");
        }
    }

    /// The open pages whose viewers may still see them, after closing the rest, and whether
    /// any was kept only because `asking` could not say. A person's access is asked once per
    /// session for all their pages; when the asking itself fails (D1 or GitHub down), the page
    /// stays and is asked again next time.
    async fn admitted(&self, asking: Asking) -> (Vec<WebSocket>, bool) {
        let config = match Config::from(&self.env) {
            Ok(config) => config,
            Err(error) => {
                worker::console_error!("the room cannot read its settings: {error}");
                return (self.state.get_websockets(), false);
            }
        };
        let mut asked: Vec<(Option<String>, String, Option<bool>)> = Vec::new();
        let mut open = Vec::new();
        let mut unknown = false;
        for socket in self.state.get_websockets() {
            let Ok(Some(Held::Person { session, repo })) = socket.deserialize_attachment() else {
                open.push(socket);
                continue;
            };
            let known = asked
                .iter()
                .find(|(s, r, _)| *s == session && *r == repo)
                .map(|(_, _, sees)| *sees);
            let sees = match known {
                Some(sees) => sees,
                None => {
                    let sees = sees(&self.env, &config, session.as_deref(), &repo, asking).await;
                    asked.push((session, repo, sees));
                    sees
                }
            };
            if sees == Some(false) {
                if let Err(error) = socket.close(Some(1008), Some(ACCESS_ENDED)) {
                    worker::console_log!("a page did not close: {error}");
                }
            } else {
                unknown |= sees.is_none();
                open.push(socket);
            }
        }
        (open, unknown)
    }

    /// Whether a person still has a page open here, whose access the alarm asks again.
    fn has_people(&self) -> bool {
        self.state.get_websockets().iter().any(|socket| {
            matches!(
                socket.deserialize_attachment(),
                Ok(Some(Held::Person { .. }))
            )
        })
    }
}

/// Whether the person of session `session` (gone once they log out or it expires), or anyone
/// without one, may still see the repository `repo`'s pages, as `asking` can say: None when it
/// cannot, so the page stays until it is asked again.
async fn sees(
    env: &Env,
    config: &Config,
    session: Option<&str>,
    repo: &str,
    asking: Asking,
) -> Option<bool> {
    let asked = async {
        let person = match session {
            Some(id) => session::find(env, id).await?,
            None => None,
        };
        access::sees(env, config, Viewer::of(person.as_ref()), repo, asking).await
    };
    match asked.await {
        Ok(sees) => sees,
        Err(refusal) if refusal.status < 500 => Some(false),
        Err(refusal) => {
            worker::console_error!("whether a page may stay open was not known: {refusal:?}");
            Some(true)
        }
    }
}

/// A write a work's room runs only when `only`, a statement, answers a row there, run once every
/// write before it is in. A query is enough for what only the room writes. The commit a work is at is
/// not: a CI run that opens moves it outside the room (`api::open`), also between the query and the
/// write, so what depends on it is best written by `only` itself, `RETURNING` a row. It has a path of
/// its own, so a room of a version that does not know the condition refuses it rather than write
/// without it.
#[derive(Serialize, Deserialize)]
struct Conditional<W> {
    write: W,
    only: work::Statement,
}

/// The room's answer to a write whose `only` did not hold: nothing was written.
const NOT_HELD: u16 = 412;

/// Runs `write` on work `work` in its room, after every write to it sent before.
pub async fn write(env: &Env, work: &str, write: &work::Write) -> Result<()> {
    ask(env, work, "write", serde_json::to_string(write)?).await?;
    Ok(())
}

/// Runs `write` on work `work` in its room as [`write`] does, but only when `only` answers a row
/// there: what was read before the write was sent may no longer hold once the writes before it are
/// in. Whether it did; nothing of `write` is written, and no page hears of it, when it did not.
/// `only` runs by itself before `write`, so what it wrote stays when `write` then fails.
pub(crate) async fn write_if(
    env: &Env,
    work: &str,
    only: work::Statement,
    write: &work::Write,
) -> Result<bool> {
    let body = serde_json::to_string(&Conditional { write, only })?;
    ask(env, work, "write-if", body).await
}

/// Whether the room of work `work` ran the write `body` sent to `path`.
async fn ask(env: &Env, work: &str, path: &str, body: String) -> Result<bool> {
    let mut url = url::Url::parse(&format!("https://room/{path}")).map_err(worker::Error::from)?;
    url.query_pairs_mut().append_pair("work", work);
    let mut init = RequestInit::new();
    init.with_method(Method::Post).with_body(Some(body.into()));
    let mut answer = fetch(env, work, url.as_str(), &init).await?;
    if answer.status_code() == NOT_HELD {
        return Ok(false);
    }
    if !(200..300).contains(&answer.status_code()) {
        return Err(worker::Error::RustError(format!(
            "the room of work {work} did not write: {}",
            answer.text().await?
        )));
    }
    Ok(true)
}

/// Wakes the room of work `work`, whose alarm then observes it if it is due and sends what it
/// owes GitHub.
pub(crate) async fn wake(env: &Env, work: &str) -> Result<()> {
    let mut url = url::Url::parse("https://room/wake").map_err(worker::Error::from)?;
    url.query_pairs_mut().append_pair("work", work);
    let mut init = RequestInit::new();
    init.with_method(Method::Post);
    fetch(env, work, url.as_str(), &init).await?;
    Ok(())
}

/// The room of a repository (lowercased).
pub fn of_repository(repo: &str) -> String {
    format!("repo:{repo}")
}

/// Sends `text` to every page open in room `room`: a repository's, whose pages keep the newest
/// of each work by its sequence number.
pub async fn send(env: &Env, room: &str, text: &str) -> Result<()> {
    let mut init = RequestInit::new();
    init.with_method(Method::Post).with_body(Some(text.into()));
    fetch(env, room, "https://room/event", &init).await?;
    Ok(())
}

/// Hands a page's live connection to room `room`, which answers it with what `of` names
/// (`work=<id>` or `repo=<owner/name>`) and holds it as `held`.
pub(crate) async fn connect(
    env: &Env,
    req: &Request,
    room: &str,
    of: (&str, &str),
    held: &Held,
) -> Result<Response> {
    let mut url = url::Url::parse("https://room/connect").map_err(worker::Error::from)?;
    url.query_pairs_mut()
        .append_pair(of.0, of.1)
        .append_pair("viewer", &serde_json::to_string(held)?);
    let (name, value) = KNOWS_SAID;
    if req
        .url()?
        .query_pairs()
        .any(|(n, v)| n == name && v == value)
    {
        url.query_pairs_mut().append_pair(name, value);
    }
    let mut init = RequestInit::new();
    init.with_headers(req.headers().clone());
    fetch(env, room, url.as_str(), &init).await
}

/// Ends every page of room `room` whose socket carries `tag`, saying `why`.
pub async fn close(env: &Env, room: &str, tag: &str, why: &str) -> Result<()> {
    let mut url = url::Url::parse("https://room/close").map_err(worker::Error::from)?;
    url.query_pairs_mut()
        .append_pair("tag", tag)
        .append_pair("why", why);
    let mut init = RequestInit::new();
    init.with_method(Method::Post);
    fetch(env, room, url.as_str(), &init).await?;
    Ok(())
}

/// Where a room is made: beside the D1 database, as `placement` in wrangler.toml puts the
/// Worker, since a write queries it many times one after another. A room stays where it was
/// first made.
const REGION: &str = "weur";

async fn fetch(env: &Env, room: &str, url: &str, init: &RequestInit) -> Result<Response> {
    let stub = env
        .durable_object("WORK")?
        .get_by_name_with_location_hint(room, REGION)?;
    stub.fetch_with_request(Request::new_with_init(url, init)?)
        .await
}

#[durable_object]
pub struct WorkRoom {
    state: State,
    env: Env,
}

impl WorkRoom {
    /// Makes sure the alarm that asks again about people's access is set.
    async fn watch(&self) -> Result<()> {
        alarm_within(&self.state, Duration::from_secs(GITHUB_SECONDS as u64)).await
    }

    /// The alarm's work for work `work`: observes it when it is due, sends what it owes GitHub,
    /// and only then stores when it is due next, from what it still owes once sent; a stored due
    /// time thus says this round asked GitHub all it had to. Answers when the alarm is next needed
    /// for it (seconds since the epoch). A failure to observe is logged and the work is due again
    /// on its cadence; one to send stays owed.
    async fn tend(&self, work: &str) -> Result<Option<f64>> {
        let db = self.env.d1("DB")?;
        let (due, hinted) = reconcile::due(&db, work).await?;
        let observing = due.is_some_and(|due| due <= crate::now() as f64);
        let ended = if observing {
            self.observe(work).await.unwrap_or_else(|error| {
                worker::console_error!("work {work} was not observed: {error}");
                Ended::Failed
            })
        } else {
            Ended::Failed
        };
        // Stored even when sending failed, so a failed send never makes the work observed again.
        let owed = outbox::send(&self.env, work).await;
        // The review says where the merge stands, which GitHub's answer moved, and what it now asks
        // GitHub to show is owed only since: the alarm runs again at once to send it.
        let mut told = None;
        if owed.as_ref().is_ok_and(|sent| sent.merge_ended) {
            match self.derive(work).await {
                Ok(()) => told = Some(crate::now() as f64),
                Err(error) => {
                    worker::console_error!("work {work} does not say its merge ended: {error}");
                }
            }
        }
        let due = if observing {
            reconcile::schedule(&db, work, hinted, ended).await?
        } else {
            due
        };
        let owed = owed?.next;
        // Whom the work waits for now, once GitHub's word is in it.
        let untold = match self.notify(work).await {
            Ok(again) => again,
            Err(error) => {
                worker::console_error!("people were not told what waits in work {work}: {error}");
                None
            }
        };
        Ok([due, owed, told, untold]
            .into_iter()
            .flatten()
            .reduce(f64::min))
    }

    /// Tells people that work `work` started or stopped waiting for them (`notify::tell`), and
    /// when to again those no browser of whom took it.
    async fn notify(&self, work: &str) -> Result<Option<f64>> {
        notify::tell(&self.env, &Config::from(&self.env)?, work).await
    }

    /// Asks GitHub where work `work` stands and runs what it found as writes.
    async fn observe(&self, work: &str) -> Result<Ended> {
        let config = Config::from(&self.env)?;
        let observed = reconcile::observe(&self.env, &config, work).await;
        // Evidence that could not be read is the host's own to read again: GitHub not answering
        // says nothing of it.
        if !observed.as_ref().is_ok_and(reconcile::Observed::derives)
            && reconcile::unread(&self.env.d1("DB")?, work).await?
        {
            self.derive(work).await?;
        }
        let observed = observed?;
        self.run(work, observed.writes).await?;
        Ok(if observed.computing {
            Ended::Computing
        } else {
            Ended::Settled
        })
    }

    /// Derives the review of work `work` again, with nothing else to write.
    async fn derive(&self, work: &str) -> Result<()> {
        let again = work::Write {
            statements: Vec::new(),
            event: None,
            derive: Derive::Review,
            wake: None,
        };
        self.run(work, vec![again]).await
    }

    /// Runs `writes` on work `work`, one at a time while no other write to the work runs.
    async fn run(&self, work: &str, writes: Vec<work::Write>) -> Result<()> {
        let (pages, env) = (Pages::of(&self.state, &self.env), self.env.clone());
        let work = work.to_owned();
        let done = self
            .state
            .block_concurrency_while(async move {
                let applied = async {
                    for write in writes {
                        work::apply(&env, &pages, &work, write).await?;
                    }
                    Ok::<_, worker::Error>(())
                };
                Ok(applied.await.map_err(|e| e.to_string()))
            })
            .await?;
        done.map_err(worker::Error::RustError)
    }

    /// What a page gets first: the work's snapshot or the repository's listing, as JSON; none
    /// when there is no such work or repository.
    async fn snapshot(&self, of: &str, name: &str) -> Result<Option<String>> {
        let db = self.env.d1("DB")?;
        Ok(match of {
            "work" => match work::snapshot(&db, name).await? {
                Some(snapshot) => Some(serde_json::to_string(&Live::Snapshot(snapshot))?),
                None => None,
            },
            "repo" => {
                match repository::listing(&self.env, &Config::from(&self.env)?, name).await? {
                    Some(listing) => Some(serde_json::to_string(&listing)?),
                    None => None,
                }
            }
            _ => None,
        })
    }
}

impl DurableObject for WorkRoom {
    fn new(state: State, env: Env) -> Self {
        WorkRoom { state, env }
    }

    /// `/connect?work=<id>` or `/connect?repo=<owner/name>` takes a page's socket and sends it
    /// the snapshot; `/event` sends an event to every page (a repository's); `/write?work=<id>`
    /// runs a write to the work, `/write-if?work=<id>` only while a condition holds; `/wake?work=<id>` runs the alarm now; `/close?tag=` ends the
    /// pages with that tag. Only the worker reaches these, never a page directly.
    async fn fetch(&self, mut req: Request) -> Result<Response> {
        let url = req.url()?;
        let param = |name: &str| {
            url.query_pairs()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.into_owned())
        };
        match req.path().as_str() {
            "/connect" => {
                let Some((of, name)) = ["work", "repo"]
                    .into_iter()
                    .find_map(|of| param(of).map(|name| (of, name)))
                else {
                    return Response::error("connect names no work or repository", 400);
                };
                let Some(held) =
                    param("viewer").and_then(|v| serde_json::from_str::<Held>(&v).ok())
                else {
                    return Response::error("connect names no viewer", 400);
                };
                let pair = WebSocketPair::new()?;
                // Accepted before the snapshot is read: an event that lands meanwhile reaches
                // this socket too, and the page drops what its snapshot already holds by
                // sequence number, so nothing between the two is missed.
                let link = match &held {
                    Held::Link { tag } => Some(tag.as_str()),
                    Held::Person { .. } => None,
                };
                let (knows, kind) = KNOWS_SAID;
                let knows = param(knows).is_some_and(|v| v == kind).then_some(SAID);
                let tags: Vec<&str> = link.into_iter().chain(knows).collect();
                self.state.accept_websocket_with_tags(&pair.server, &tags);
                pair.server.serialize_attachment(&held)?;
                if matches!(held, Held::Person { .. }) {
                    self.watch().await?;
                }
                match self.snapshot(of, &name).await? {
                    Some(text) => pair.server.send_with_str(text)?,
                    None => pair.server.close(Some(1008), Some("no such work"))?,
                }
                Response::from_websocket(pair.client)
            }
            "/event" => {
                Pages::of(&self.state, &self.env)
                    .send(&req.text().await?, None)
                    .await;
                Response::empty()
            }
            path @ ("/write" | "/write-if") => {
                let Some(work) = param("work") else {
                    return Response::error("write names no work", 400);
                };
                let (mut write, only) = if path == "/write-if" {
                    let asked: Conditional<work::Write> = req.json().await?;
                    (asked.write, Some(asked.only))
                } else {
                    (req.json().await?, None)
                };
                of_work(&self.state, &work).await?;
                if let Some(at) = write.wake {
                    write.statements.push(reconcile::wake_by(&work, at));
                }
                let (pages, env) = (Pages::of(&self.state, &self.env), self.env.clone());
                let state = own(&self.state);
                // No other event reaches the room until the write is done: writes to the work
                // run one at a time, and nothing in them waits for GitHub. A failure is the
                // answer's, never the gate's, which would reset the object and drop its pages.
                let done = self
                    .state
                    .block_concurrency_while(async move {
                        let (derive, wake) = (write.derive, write.wake);
                        let applied = async {
                            if let Some(only) = only
                                && !only.answers(&env.d1("DB")?).await?
                            {
                                return Ok(false);
                            }
                            work::apply(&env, &pages, &work, write).await?;
                            // What the review now asks of GitHub is sent right after.
                            if derive != Derive::No {
                                alarm_now(&state).await?;
                            }
                            if let Some(at) = wake {
                                alarm_by(&state, at).await?;
                            }
                            Ok::<_, worker::Error>(true)
                        };
                        Ok(applied.await.map_err(|e| e.to_string()))
                    })
                    .await?;
                match done {
                    Ok(true) => Response::empty(),
                    Ok(false) => Response::error("what it needs no longer holds", NOT_HELD),
                    Err(error) => Response::error(error, 500),
                }
            }
            "/wake" => {
                let Some(work) = param("work") else {
                    return Response::error("wake names no work", 400);
                };
                of_work(&self.state, &work).await?;
                alarm_now(&self.state).await?;
                Response::empty()
            }
            "/close" => {
                let (Some(tag), why) = (param("tag"), param("why").unwrap_or_default()) else {
                    return Response::error("close names no tag", 400);
                };
                for socket in self.state.get_websockets_with_tag(&tag) {
                    if let Err(error) = socket.close(Some(1008), Some(why.as_str())) {
                        worker::console_log!("a page did not close: {error}");
                    }
                }
                Response::empty()
            }
            _ => Response::error("not found", 404),
        }
    }

    /// For a work's room, observes the work when it is due and sends what it owes GitHub;
    /// then asks GitHub again whether each person with a page open may still see it, and keeps
    /// asking while one has. The alarm is always set again for what comes next, so a failure
    /// never leaves the work unwatched (and the schedule wakes a room whose alarm was lost).
    async fn alarm(&self) -> Result<Response> {
        if let Some(work) = self.state.storage().get::<String>(WORK).await? {
            let next = match self.tend(&work).await {
                Ok(next) => next,
                Err(error) => {
                    worker::console_error!("the alarm of work {work} failed: {error}");
                    Some(crate::now() as f64 + 30.0)
                }
            };
            if let Some(at) = next {
                alarm_by(&self.state, at).await?;
            }
        }
        let pages = Pages::of(&self.state, &self.env);
        pages.admitted(Asking::GitHub).await;
        if pages.has_people() {
            self.watch().await?;
        }
        Response::empty()
    }

    /// Pages only listen; what they send is ignored.
    async fn websocket_message(
        &self,
        _socket: WebSocket,
        _message: WebSocketIncomingMessage,
    ) -> Result<()> {
        Ok(())
    }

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
