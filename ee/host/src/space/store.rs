//! What a person's space keeps, in its Durable Object's own SQLite: every signal their
//! companion sent, once each, and per session when its newest signal was, so the board reads
//! the sessions of the last days without reading every signal ever kept; the waits their
//! sessions opened and how each closed; their efforts, the links between them and the sessions
//! attached to them; the asks of works the host proves (a look, an accept, a merge, a stuck
//! review), kept as waits beside the sessions' own; the sessions marked full send; and the open
//! requests for a session's status. All of the space's SQL lives here.
//!
//! A session's standing is derived, never kept: `Session::derive` over its signals at the
//! moment it is asked. A wait is kept, since who answered first must hold: each batch of
//! signals, each answer and each mark settles the waits it touches in the same transaction.
//!
//! What is kept decays by how long ago it closed (`fearlezz_track::Tier`): past Recent a
//! session's signals roll into one summary row and go, the summary loses its words past the
//! log, and goes past the archive (`Store::decay`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use fearlezz_track::{
    Accepted, Agent, Answer, Attachment, DAY_MS, Done, Effort, EffortRef, Finished, FullSend, Kind,
    Link, LinkKind, Question, RECENT_DAYS, Refused, Report, Requester, SessionKey, Signal, Source,
    StatusAsk, Summary, Tier, Wait, WaitKind, Where, Who,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::{JsCast as _, JsValue};
use worker::{Result, SqlStorage, SqlStorageValue, State};

use crate::push::{Browser, MOST_BROWSERS, Preferences, Subscription};

/// The migrations, in order; each runs once, in the transaction that records it. The first is
/// what the space kept before migrations were counted, made with `IF NOT EXISTS` so a space
/// that has those tables takes it as it is. A signal is kept as the JSON it came as, under the
/// key that makes a resend the same row: its session (agent and id) and its place in the
/// session. A wait, an effort and a full send mark are kept as JSON too, beside the columns
/// they are found by.
const MIGRATIONS: [&[&str]; 9] = [
    &[
        "CREATE TABLE IF NOT EXISTS signals (
           agent TEXT NOT NULL,
           session TEXT NOT NULL,
           n INTEGER NOT NULL,
           body TEXT NOT NULL,
           PRIMARY KEY (agent, session, n)
         ) WITHOUT ROWID",
        "CREATE TABLE IF NOT EXISTS sessions (
           agent TEXT NOT NULL,
           session TEXT NOT NULL,
           last INTEGER NOT NULL,
           PRIMARY KEY (agent, session)
         ) WITHOUT ROWID",
        "CREATE INDEX IF NOT EXISTS sessions_by_last ON sessions (last)",
    ],
    &[
        "CREATE TABLE waits (
           id INTEGER PRIMARY KEY,
           agent TEXT NOT NULL,
           session TEXT NOT NULL,
           n INTEGER NOT NULL,
           open INTEGER NOT NULL,
           since INTEGER NOT NULL,
           answer_key TEXT,
           body TEXT NOT NULL,
           UNIQUE (agent, session, n)
         )",
        "CREATE INDEX waits_open ON waits (open, since)",
        "CREATE TABLE efforts (
           id INTEGER PRIMARY KEY,
           title TEXT NOT NULL,
           made INTEGER NOT NULL,
           body TEXT NOT NULL
         )",
        "CREATE INDEX efforts_by_title ON efforts (title, made)",
        "CREATE TABLE links (
           from_effort INTEGER NOT NULL,
           link TEXT NOT NULL,
           to_effort INTEGER NOT NULL,
           by TEXT NOT NULL,
           at INTEGER NOT NULL,
           PRIMARY KEY (from_effort, link, to_effort)
         ) WITHOUT ROWID",
        "CREATE TABLE attachments (
           agent TEXT NOT NULL,
           session TEXT NOT NULL,
           effort INTEGER NOT NULL,
           by TEXT NOT NULL,
           at INTEGER NOT NULL,
           PRIMARY KEY (agent, session, effort)
         ) WITHOUT ROWID",
        "CREATE TABLE full_sends (
           agent TEXT NOT NULL,
           session TEXT NOT NULL,
           body TEXT NOT NULL,
           PRIMARY KEY (agent, session)
         ) WITHOUT ROWID",
    ],
    &[
        // A request for a session's status, open until the session reports.
        "CREATE TABLE status_asks (
           agent TEXT NOT NULL,
           session TEXT NOT NULL,
           at INTEGER NOT NULL,
           PRIMARY KEY (agent, session)
         ) WITHOUT ROWID",
    ],
    // A wait may come from a work instead of a session: it is found by the work, its kind and
    // the head it asks about, and a work has one open wait of each kind at most. A wait kept
    // before is a session's, said by `by`.
    &[
        "CREATE TABLE waits_new (
           id INTEGER PRIMARY KEY,
           agent TEXT,
           session TEXT,
           n INTEGER,
           work TEXT,
           kind TEXT,
           head TEXT,
           open INTEGER NOT NULL,
           since INTEGER NOT NULL,
           answer_key TEXT,
           body TEXT NOT NULL,
           UNIQUE (agent, session, n)
         )",
        "INSERT INTO waits_new (id, agent, session, n, open, since, answer_key, body)
           SELECT id, agent, session, n, open, since, answer_key,
             json_set(body, '$.by', 'session')
           FROM waits",
        "DROP TABLE waits",
        "ALTER TABLE waits_new RENAME TO waits",
        "CREATE INDEX waits_open ON waits (open, since)",
        "CREATE UNIQUE INDEX waits_open_of_work ON waits (work, kind) WHERE open = 1 AND work IS NOT NULL",
        "CREATE INDEX waits_of_work ON waits (work, kind, head)",
    ],
    // Browser push: each browser push is on in, by the hash of its endpoint, its subscription
    // kept as JSON; and the person's push settings by name (which kinds push).
    &[
        "CREATE TABLE push_browsers (
           id TEXT PRIMARY KEY,
           added INTEGER NOT NULL,
           body TEXT NOT NULL
         ) WITHOUT ROWID",
        "CREATE TABLE push_settings (
           name TEXT PRIMARY KEY,
           body TEXT NOT NULL
         ) WITHOUT ROWID",
    ],
    // The waits whose ask was pushed and not yet closed, so each is pushed once while it needs
    // the person and closed once when it no longer does.
    &["CREATE TABLE push_shown (wait INTEGER PRIMARY KEY)"],
    // When an effort was done, beside its JSON, so what finished long ago is found without
    // reading every effort; and each work whose merge closed efforts, so it closes them once.
    &[
        "ALTER TABLE efforts ADD COLUMN finished INTEGER",
        "CREATE INDEX efforts_by_finished ON efforts (finished)",
        "CREATE TABLE merged_works (
           work TEXT PRIMARY KEY,
           repository TEXT NOT NULL,
           branch TEXT NOT NULL,
           at INTEGER NOT NULL
         ) WITHOUT ROWID",
    ],
    // Recent reads the waits, merges and attached sessions of its window by when they were.
    &[
        "CREATE INDEX waits_by_since ON waits (since)",
        "CREATE INDEX merged_works_by_at ON merged_works (at)",
    ],
    // A session past Recent is kept as one summary, its tier (`log` or `archive`) beside it.
    &["CREATE TABLE summaries (
           agent TEXT NOT NULL,
           session TEXT NOT NULL,
           tier TEXT NOT NULL,
           body TEXT NOT NULL,
           PRIMARY KEY (agent, session)
         ) WITHOUT ROWID"],
];

#[wasm_bindgen]
extern "C" {
    /// The object's storage, for `transactionSync`, which workers-rs 0.9 does not bind.
    #[wasm_bindgen(js_name = Object)]
    type StorageExt;
    #[wasm_bindgen(method, catch, js_name = transactionSync)]
    fn transaction_sync(
        this: &StorageExt,
        f: &js_sys::Function,
    ) -> std::result::Result<JsValue, JsValue>;
}

/// A space's store: its SQLite, opened on its object's state.
pub(crate) struct Store {
    state: State,
    sql: SqlStorage,
}

/// What a batch of signals changed.
#[derive(Default)]
pub(crate) struct Kept {
    /// How many signals were new.
    pub accepted: Accepted,
    /// The sessions that got a new signal.
    pub sessions: Vec<SessionKey>,
    /// The waits that opened or closed.
    pub waits: Vec<Wait>,
    /// Whether an effort, link or attachment was made.
    pub efforts: bool,
}

/// Why an answer was not taken, with the wait as it stands.
pub(crate) enum NotTaken {
    /// No wait has that id.
    Missing,
    /// The wait refused it.
    Refused(Refused, Box<Wait>),
}

/// Why a link was not made.
pub(crate) enum NotLinked {
    /// An effort it names is not in the space.
    Missing,
    /// An effort linked to itself.
    ToItself,
    /// A part of link that would make an effort part of itself.
    Loop,
}

/// What Recent reads of a window of the space (`Store::recent_facts`).
pub(crate) struct RecentFacts {
    pub efforts: Vec<Effort>,
    pub attachments: Vec<Attachment>,
    /// The signals of each attached session heard in the window.
    pub signals: Vec<Vec<Signal>>,
    pub waits: Vec<Wait>,
    /// Each merge: its repository, branch and when.
    pub merged: Vec<(String, String, i64)>,
}

/// What decay changed (`Store::decay`): the sessions rolled into a summary, the summaries
/// archived and those dropped.
#[derive(Default, Debug)]
pub(crate) struct Decayed {
    pub rolled: usize,
    pub archived: usize,
    pub dropped: usize,
}

/// What a person may set of a new effort.
#[derive(Deserialize)]
pub(crate) struct NewEffort {
    pub title: String,
    #[serde(default)]
    pub parent: Option<u64>,
    #[serde(default)]
    pub done: Done,
}

/// What a work asks of the person now, as the host derives it from where its review stands:
/// the work as it stands and each ask. A kind it does not name it no longer asks.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Asks {
    pub work: fearlezz_track::WorkAsk,
    pub each: Vec<Ask>,
    /// GitHub merged its pull request, so a merge taken was carried out.
    #[serde(default)]
    pub merged: bool,
}

/// One ask of a work: its kind, in plain words, and why GitHub refused to carry out the answer
/// it was given, when it did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ask {
    pub kind: WaitKind,
    pub words: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// What a work's asks changed in the space: the waits that opened, changed or closed, and
/// those full send took, which the host carries out.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Settled {
    pub changed: Vec<Wait>,
    pub taken: Vec<Wait>,
}

impl Store {
    /// Opens the store of the object `state` is of, running the migrations it has not run.
    pub(crate) fn open(state: State) -> Result<Store> {
        let sql = state.storage().sql();
        let store = Store { state, sql };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        #[derive(Deserialize)]
        struct Ran {
            n: Option<i64>,
        }
        self.sql.exec(
            "CREATE TABLE IF NOT EXISTS migrations (n INTEGER PRIMARY KEY)",
            None,
        )?;
        let ran = self
            .sql
            .exec("SELECT max(n) AS n FROM migrations", None)?
            .one::<Ran>()?
            .n
            .unwrap_or(0);
        for (i, statements) in MIGRATIONS.iter().enumerate() {
            let n = i64::try_from(i).unwrap_or(i64::MAX) + 1;
            if n <= ran {
                continue;
            }
            self.transaction(move |sql| {
                for statement in *statements {
                    sql.exec(statement, None)?;
                }
                sql.exec(
                    "INSERT INTO migrations (n) VALUES (?1)",
                    vec![SqlStorageValue::from(n)],
                )?;
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Runs `f` in one transaction: what it writes is kept only when it returns `Ok`.
    fn transaction<T: 'static>(
        &self,
        f: impl FnOnce(&SqlStorage) -> Result<T> + 'static,
    ) -> Result<T> {
        let sql = self.sql.clone();
        let out: Rc<RefCell<Option<T>>> = Rc::default();
        let put = Rc::clone(&out);
        let write = move || -> std::result::Result<(), JsValue> {
            let value = f(&sql).map_err(|e| JsValue::from_str(&e.to_string()))?;
            *put.borrow_mut() = Some(value);
            Ok(())
        };
        let storage = self.state.storage();
        let ext: &StorageExt = storage.as_raw().unchecked_ref();
        let f = Closure::once_into_js(write);
        ext.transaction_sync(f.unchecked_ref())
            .map_err(worker::Error::from)?;
        out.take()
            .ok_or_else(|| worker::Error::RustError("the transaction gave nothing".to_owned()))
    }

    /// Keeps `signals`, each once however often it was sent, and what the new ones say, in one
    /// transaction: either all of them are kept or none. An ask opens a wait (answered at once
    /// by full send when its session is marked so); an answer the tool saw, or the session
    /// moving on, closes one; what an agent tells attaches its session and links efforts.
    pub(crate) fn keep(&self, signals: Vec<Signal>, now: i64) -> Result<Kept> {
        self.transaction(move |sql| {
            let tx = Tx(sql);
            let mut kept = Kept::default();
            let mut new: Vec<&Signal> = Vec::new();
            for signal in &signals {
                if tx.insert_signal(signal)? {
                    new.push(signal);
                    if !kept.sessions.contains(&signal.session) {
                        kept.sessions.push(signal.session.clone());
                    }
                }
            }
            kept.accepted = Accepted {
                new: new.len(),
                known: signals.len() - new.len(),
            };
            for signal in &new {
                kept.efforts |= tx.told(signal)?;
                // A request is for the turn it was asked in: a report answers it, and a turn
                // that ends without one leaves nothing to ask in a later turn.
                if matches!(
                    signal.kind,
                    Kind::Reported { .. } | Kind::Stopped { .. } | Kind::Ended
                ) {
                    tx.close_status(&signal.session)?;
                }
                if let Some((kind, ask, last)) = signal.kind.opens()
                    && let Some(wait) = tx.open_wait(signal, kind, ask, last)?
                {
                    remember(&mut kept.waits, wait);
                }
            }
            for key in &kept.sessions {
                for wait in tx.settle(key, now)? {
                    remember(&mut kept.waits, wait);
                }
            }
            Ok(kept)
        })
    }

    /// The signals of the `limit` sessions whose newest signal is the newest, among those with
    /// one after `after` (milliseconds since the epoch), each session's together.
    pub(crate) fn recent(&self, after: i64, limit: usize) -> Result<Vec<Vec<Signal>>> {
        let cursor = self.sql.exec(
            "SELECT agent, session, body FROM signals WHERE (agent, session) IN
               (SELECT agent, session FROM sessions WHERE last > ?1 ORDER BY last DESC LIMIT ?2)",
            vec![
                SqlStorageValue::from(after),
                SqlStorageValue::from(i64::try_from(limit).unwrap_or(i64::MAX)),
            ],
        )?;
        grouped(cursor.to_array::<Row>()?)
    }

    /// What Recent reads of the window after `after` (milliseconds since the epoch), each
    /// through an index: the efforts open or done in it, the signals of the attached sessions
    /// heard in it, the waits that opened in it and the merges it saw.
    pub(crate) fn recent_facts(&self, after: i64) -> Result<RecentFacts> {
        #[derive(Deserialize)]
        struct Found {
            id: i64,
            body: String,
        }
        #[derive(Deserialize)]
        struct Merge {
            repository: String,
            branch: String,
            at: i64,
        }
        let tx = Tx(&self.sql);
        let parents: BTreeMap<u64, u64> = tx
            .links()?
            .into_iter()
            .filter(|l| l.link == LinkKind::PartOf)
            .map(|l| (l.from, l.to))
            .collect();
        let efforts = self
            .sql
            .exec(
                "SELECT id, body FROM efforts WHERE finished IS NULL OR finished > ?1 ORDER BY id",
                vec![SqlStorageValue::from(after)],
            )?
            .to_array::<Found>()?
            .into_iter()
            .map(|row| {
                let mut effort: Effort = serde_json::from_str(&row.body)?;
                effort.id = id_of(row.id);
                effort.parent = parents.get(&effort.id).copied();
                Ok(effort)
            })
            .collect::<Result<Vec<Effort>>>()?;
        let signals = grouped(
            self.sql
                .exec(
                    "SELECT agent, session, body FROM signals WHERE (agent, session) IN
                       (SELECT x.agent, x.session FROM sessions x WHERE x.last > ?1
                          AND EXISTS (SELECT 1 FROM attachments a
                                        WHERE a.agent = x.agent AND a.session = x.session))",
                    vec![SqlStorageValue::from(after)],
                )?
                .to_array::<Row>()?,
        )?;
        let waits = waits(
            &self.sql,
            "SELECT id, body FROM waits WHERE since > ?1 ORDER BY since, id",
            vec![SqlStorageValue::from(after)],
        )?;
        let merged = self
            .sql
            .exec(
                "SELECT repository, branch, at FROM merged_works WHERE at > ?1",
                vec![SqlStorageValue::from(after)],
            )?
            .to_array::<Merge>()?
            .into_iter()
            .map(|m| (m.repository, m.branch, m.at))
            .collect();
        Ok(RecentFacts {
            efforts,
            attachments: tx.attachments()?,
            signals,
            waits,
            merged,
        })
    }

    /// The signals of the sessions `keys`, each session's together.
    pub(crate) fn sessions(&self, keys: &[SessionKey]) -> Result<Vec<Vec<Signal>>> {
        let mut rows = Vec::new();
        for key in keys {
            let cursor = self.sql.exec(
                "SELECT agent, session, body FROM signals WHERE agent = ?1 AND session = ?2",
                vec![agent(key.agent)?.into(), key.id.as_str().into()],
            )?;
            rows.extend(cursor.to_array::<Row>()?);
        }
        grouped(rows)
    }

    /// The `limit` oldest open waits.
    pub(crate) fn open_waits(&self, limit: usize) -> Result<Vec<Wait>> {
        waits(
            &self.sql,
            "SELECT id, body FROM waits WHERE open = 1 ORDER BY since, id LIMIT ?1",
            vec![SqlStorageValue::from(
                i64::try_from(limit).unwrap_or(i64::MAX),
            )],
        )
    }

    /// The signals of those of the sessions `keys` with a signal after `after` (milliseconds
    /// since the epoch), each session's together: an effort reads only its recent sessions.
    pub(crate) fn sessions_since(
        &self,
        keys: &[SessionKey],
        after: i64,
    ) -> Result<Vec<Vec<Signal>>> {
        let mut rows = Vec::new();
        for key in keys {
            let cursor = self.sql.exec(
                "SELECT agent, session, body FROM signals WHERE agent = ?1 AND session = ?2
                   AND EXISTS (SELECT 1 FROM sessions WHERE agent = ?1 AND session = ?2 AND last > ?3)",
                vec![
                    agent(key.agent)?.into(),
                    key.id.as_str().into(),
                    SqlStorageValue::from(after),
                ],
            )?;
            rows.extend(cursor.to_array::<Row>()?);
        }
        grouped(rows)
    }

    /// Every wait of the sessions `keys`, open or closed.
    pub(crate) fn waits_of(&self, keys: &[SessionKey]) -> Result<Vec<Wait>> {
        let mut all = Vec::new();
        for key in keys {
            all.extend(waits(
                &self.sql,
                "SELECT id, body FROM waits WHERE agent = ?1 AND session = ?2 ORDER BY since, id",
                vec![agent(key.agent)?.into(), key.id.as_str().into()],
            )?);
        }
        Ok(all)
    }

    /// Wait `id`, if the space has it.
    pub(crate) fn wait(&self, id: u64) -> Result<Option<Wait>> {
        Ok(Tx(&self.sql).wait(id)?.map(|(wait, _)| wait))
    }

    /// What GitHub said, in plain words, when it would not carry out the answer taken for wait
    /// `id`: the wait waits for the person again. The wait as it now is, if the space has it.
    pub(crate) fn refuse(&self, id: u64, why: String) -> Result<Option<Wait>> {
        self.transaction(move |sql| {
            let tx = Tx(sql);
            let Some((mut wait, _)) = tx.wait(id)? else {
                return Ok(None);
            };
            if wait.refuse(&why) {
                tx.save_wait(&wait, None)?;
            }
            Ok(Some(wait))
        })
    }

    /// Settles what work `asks.work` asks of the person now, in one transaction, so running it
    /// twice changes nothing: an open wait it no longer asks, or asks of another head, closes
    /// (as answered when an answer taken was carried out); one GitHub refused says why; an ask
    /// with no open wait opens one, unless the person already answered that ask of that head.
    /// When `full_send` (a session marked so works on the work's branch), full send answers each
    /// open wait it may by itself. Answers what changed and what full send took.
    pub(crate) fn asks(&self, asks: Asks, full_send: bool, now: i64) -> Result<Settled> {
        self.transaction(move |sql| {
            let tx = Tx(sql);
            let mut settled = Settled::default();
            let head = asks.work.head.clone();
            let mut open = Vec::new();
            for mut wait in tx.work_waits(&asks.work.work)? {
                let asked = asks.each.iter().find(|a| a.kind == wait.kind);
                let same_head = wait.work().is_some_and(|w| w.head == head);
                let changed = match asked {
                    Some(ask) if same_head => {
                        ask.refused.as_deref().is_some_and(|why| wait.refuse(why))
                    }
                    // A merge was carried out once GitHub merged; an accept or a look once the
                    // work stopped asking it of the same head.
                    Some(_) | None => {
                        let carried = if wait.kind == WaitKind::Merge {
                            asks.merged
                        } else {
                            same_head
                        };
                        wait.settle(carried, now)
                    }
                };
                if changed {
                    tx.save_wait(&wait, None)?;
                    remember(&mut settled.changed, wait.clone());
                }
                if wait.is_open() {
                    open.push(wait);
                }
            }
            for ask in &asks.each {
                if open.iter().any(|w| w.kind == ask.kind)
                    || tx.answered(&asks.work.work, ask.kind, &head)?
                {
                    continue;
                }
                let question = Question {
                    words: ask.words.clone(),
                    ..Question::default()
                };
                let mut wait = Wait::of_work(0, asks.work.clone(), ask.kind, question, now);
                wait.refused.clone_from(&ask.refused);
                wait.id = tx.insert_work_wait(&wait)?;
                remember(&mut settled.changed, wait.clone());
                open.push(wait);
            }
            if full_send {
                for mut wait in open {
                    let Some((answer, rule)) = wait.by_full_send() else {
                        continue;
                    };
                    let version = wait.version;
                    if wait
                        .answer(answer, Who::FullSend { rule }, Where::Host, version, now)
                        .is_ok()
                    {
                        tx.save_wait(&wait, None)?;
                        remember(&mut settled.changed, wait.clone());
                        if wait.taken.is_some() {
                            settled.taken.push(wait);
                        }
                    }
                }
            }
            Ok(settled)
        })
    }

    /// The sessions marked full send.
    pub(crate) fn full_sends(&self) -> Result<Vec<SessionKey>> {
        #[derive(Deserialize)]
        struct Found {
            agent: String,
            session: String,
        }
        self.sql
            .exec("SELECT agent, session FROM full_sends", None)?
            .to_array::<Found>()?
            .into_iter()
            .map(|f| {
                Ok(SessionKey {
                    agent: named(&f.agent)?,
                    id: f.session,
                })
            })
            .collect()
    }

    /// Takes the person's `answer` to wait `id` at `version`, given on the host. The first
    /// answer wins; the same `key` again answers as the first time did. A yes to a request for
    /// full send marks the session, and full send then answers its open waits.
    pub(crate) fn answer(
        &self,
        id: u64,
        answer: Answer,
        version: u64,
        key: String,
        login: String,
        now: i64,
    ) -> Result<std::result::Result<Vec<Wait>, NotTaken>> {
        self.transaction(move |sql| {
            let tx = Tx(sql);
            let Some((mut wait, kept_key)) = tx.wait(id)? else {
                return Ok(Err(NotTaken::Missing));
            };
            if !wait.is_open() && kept_key.as_deref() == Some(key.as_str()) {
                return Ok(Ok(vec![wait]));
            }
            if let Err(refused) =
                wait.answer(answer.clone(), Who::Person, Where::Host, version, now)
            {
                return Ok(Err(NotTaken::Refused(refused, Box::new(wait))));
            }
            tx.save_wait(&wait, Some(&key))?;
            let mut changed = vec![wait.clone()];
            if wait.kind == WaitKind::FullSend
                && answer == Answer::Yes
                && let Some(session) = wait.session().cloned()
            {
                tx.mark(&session, Some(Requester::Agent), &login, now)?;
                changed.extend(tx.settle(&session, now)?);
            }
            Ok(Ok(changed))
        })
    }

    /// Marks `session` full send for the person `login` (`approve`), answering its request for
    /// it yes and its other open waits by full send's rules; or refuses it, answering its
    /// request no and ending a mark it held. Answers the mark as it now is and the waits that
    /// closed.
    pub(crate) fn full_send(
        &self,
        session: SessionKey,
        approve: bool,
        login: String,
        now: i64,
    ) -> Result<(Option<FullSend>, Vec<Wait>)> {
        self.transaction(move |sql| {
            let tx = Tx(sql);
            let mut changed = Vec::new();
            let mut requested = None;
            for mut wait in tx.session_waits(&session, true)? {
                if wait.kind != WaitKind::FullSend {
                    continue;
                }
                let answer = if approve { Answer::Yes } else { Answer::No };
                let version = wait.version;
                if wait
                    .answer(answer, Who::Person, Where::Host, version, now)
                    .is_ok()
                {
                    tx.save_wait(&wait, None)?;
                    requested = Some(Requester::Agent);
                    changed.push(wait);
                }
            }
            if !approve {
                sql.exec(
                    "DELETE FROM full_sends WHERE agent = ?1 AND session = ?2",
                    vec![agent(session.agent)?.into(), session.id.as_str().into()],
                )?;
                return Ok((None, changed));
            }
            let mark = match tx.full_send_of(&session)? {
                Some(held) => held,
                None => tx.mark(&session, requested, &login, now)?,
            };
            changed.extend(tx.settle(&session, now)?);
            Ok((Some(mark), changed))
        })
    }

    /// Opens a request for the status of `session`, made `at`, unless one is open; the
    /// request as it stands.
    pub(crate) fn ask_status(&self, session: &SessionKey, at: i64) -> Result<StatusAsk> {
        self.sql.exec(
            "INSERT INTO status_asks (agent, session, at) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
            vec![
                agent(session.agent)?.into(),
                session.id.as_str().into(),
                SqlStorageValue::from(at),
            ],
        )?;
        Ok(self
            .status_asks()?
            .into_iter()
            .find(|a| a.session == *session)
            .unwrap_or(StatusAsk {
                session: session.clone(),
                at,
            }))
    }

    /// The open requests for a session's status.
    pub(crate) fn status_asks(&self) -> Result<Vec<StatusAsk>> {
        #[derive(Deserialize)]
        struct Found {
            agent: String,
            session: String,
            at: i64,
        }
        self.sql
            .exec(
                "SELECT agent, session, at FROM status_asks ORDER BY at",
                None,
            )?
            .to_array::<Found>()?
            .into_iter()
            .map(|row| {
                Ok(StatusAsk {
                    session: SessionKey {
                        agent: named(&row.agent)?,
                        id: row.session,
                    },
                    at: row.at,
                })
            })
            .collect()
    }

    /// The sessions marked full send.
    pub(crate) fn marked(&self) -> Result<Vec<SessionKey>> {
        self.sql
            .exec("SELECT body FROM full_sends", None)?
            .to_array::<Body>()?
            .into_iter()
            .map(|b| Ok(serde_json::from_str::<FullSend>(&b.body)?.session))
            .collect()
    }

    /// The waits that opened after `after` (milliseconds since the epoch) and are closed (the
    /// `(open, since)` index finds them).
    pub(crate) fn closed_since(&self, after: i64) -> Result<Vec<Wait>> {
        waits(
            &self.sql,
            "SELECT id, body FROM waits WHERE open = 0 AND since > ?1 ORDER BY since, id",
            vec![SqlStorageValue::from(after)],
        )
    }

    /// When the newest answer was given to a wait that opened after `after` (milliseconds since
    /// the epoch), if any was; the `(open, since)` index finds them.
    pub(crate) fn answered_since(&self, after: i64) -> Result<Option<i64>> {
        #[derive(Deserialize)]
        struct Found {
            at: Option<i64>,
        }
        Ok(self
            .sql
            .exec(
                "SELECT MAX(json_extract(body, '$.closed.at')) AS at FROM waits \
                 WHERE open = 0 AND since > ?1 AND json_extract(body, '$.closed.how') = 'answered'",
                Some(vec![SqlStorageValue::from(after)]),
            )?
            .to_array::<Found>()?
            .into_iter()
            .next()
            .and_then(|f| f.at))
    }

    /// Every effort, each `parent` set from its part of link.
    pub(crate) fn efforts(&self) -> Result<Vec<Effort>> {
        Tx(&self.sql).efforts()
    }

    /// Every link.
    pub(crate) fn links(&self) -> Result<Vec<Link>> {
        Tx(&self.sql).links()
    }

    /// Every attachment.
    pub(crate) fn attachments(&self) -> Result<Vec<Attachment>> {
        Tx(&self.sql).attachments()
    }

    /// Makes an effort the person named.
    pub(crate) fn make_effort(
        &self,
        new: NewEffort,
        now: i64,
    ) -> Result<std::result::Result<Effort, NotLinked>> {
        self.transaction(move |sql| {
            let tx = Tx(sql);
            if let Some(parent) = new.parent
                && !tx.has_effort(parent)?
            {
                return Ok(Err(NotLinked::Missing));
            }
            let mut effort = tx.insert_effort(new.title.trim(), new.done, Source::Person, now)?;
            if let Some(parent) = new.parent {
                // A new effort is in no loop and links to another: the link is made.
                if let Err(not) =
                    tx.link(effort.id, LinkKind::PartOf, parent, Source::Person, now)?
                {
                    return Ok(Err(not));
                }
                effort.parent = Some(parent);
            }
            Ok(Ok(effort))
        })
    }

    /// Links effort `from` to `to`, as the person says.
    pub(crate) fn link(
        &self,
        from: u64,
        kind: LinkKind,
        to: u64,
        now: i64,
    ) -> Result<std::result::Result<Link, NotLinked>> {
        self.transaction(move |sql| Tx(sql).link(from, kind, to, Source::Person, now))
    }

    /// Attaches `session` to effort `effort`, as the person says.
    pub(crate) fn attach(
        &self,
        session: SessionKey,
        effort: u64,
        now: i64,
    ) -> Result<std::result::Result<Attachment, NotLinked>> {
        self.transaction(move |sql| {
            let tx = Tx(sql);
            if !tx.has_effort(effort)? {
                return Ok(Err(NotLinked::Missing));
            }
            Ok(Ok(tx.attach(&session, effort, Source::Person, now)?))
        })
    }

    /// Says effort `id` is done (`done`) or not, as the person says: done keeps when it was
    /// first done. The effort as it now is, if the space has it.
    pub(crate) fn finish(&self, id: u64, done: bool, now: i64) -> Result<Option<Effort>> {
        self.transaction(move |sql| {
            let tx = Tx(sql);
            let Some(mut effort) = tx.efforts()?.into_iter().find(|e| e.id == id) else {
                return Ok(None);
            };
            let finished = if done {
                effort.finished.or(Some(Finished {
                    at: now,
                    by: Source::Person,
                }))
            } else {
                None
            };
            if finished != effort.finished {
                effort.finished = finished;
                tx.save_effort(&effort)?;
            }
            Ok(Some(effort))
        })
    }

    /// Work `work`'s pull request merged: keeps when, and closes the open efforts that land
    /// with it among those `sessions` are attached to, the first time the space hears of it, so
    /// an effort the person opens again stays open. The efforts it closed.
    pub(crate) fn merged(
        &self,
        work: fearlezz_track::WorkAsk,
        sessions: Vec<SessionKey>,
        now: i64,
    ) -> Result<Vec<Effort>> {
        self.transaction(move |sql| {
            #[derive(Deserialize)]
            struct New {
                #[expect(dead_code, reason = "only its presence is read")]
                at: i64,
            }
            let tx = Tx(sql);
            let new = sql
                .exec(
                    "INSERT INTO merged_works (work, repository, branch, at) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT DO NOTHING RETURNING at",
                    vec![
                        work.work.as_str().into(),
                        work.repository.as_str().into(),
                        work.branch.as_str().into(),
                        SqlStorageValue::from(now),
                    ],
                )?
                .to_array::<New>()?;
            if new.is_empty() {
                return Ok(Vec::new());
            }
            let attached: Vec<u64> = tx
                .attachments()?
                .into_iter()
                .filter(|a| sessions.contains(&a.session))
                .map(|a| a.effort)
                .collect();
            let mut closed = Vec::new();
            for mut effort in tx.efforts()? {
                if attached.contains(&effort.id) && effort.closes_on_merge() {
                    effort.finished = Some(Finished {
                        at: now,
                        by: Source::Seen,
                    });
                    tx.save_effort(&effort)?;
                    closed.push(effort);
                }
            }
            Ok(closed)
        })
    }

    /// Lets what the space knows decay at `now` (`fearlezz_track::Tier`), in one transaction:
    /// the signals of each session past Recent roll into its summary and go, a summary past the
    /// log loses its words, and one past the archive goes, leaving the effort, its links and
    /// its attachments. A session with an open wait stays whole, since the wait still asks.
    pub(crate) fn decay(&self, now: i64) -> Result<Decayed> {
        self.transaction(move |sql| {
            #[derive(Deserialize)]
            struct Old {
                agent: String,
                session: String,
                last: i64,
            }
            #[derive(Deserialize)]
            struct Kept {
                agent: String,
                session: String,
                tier: String,
                body: String,
            }
            let tx = Tx(sql);
            let finished: BTreeMap<u64, Option<i64>> = tx
                .efforts()?
                .into_iter()
                .map(|e| (e.id, e.finished.map(|f| f.at)))
                .collect();
            let attachments = tx.attachments()?;
            let closed = |agent: &str, session: &str, last: i64| -> Option<i64> {
                let efforts: Vec<Option<i64>> = attachments
                    .iter()
                    .filter(|a| a.session.id == session && name(&a.session.agent).is_ok_and(|n| n == agent))
                    .map(|a| finished.get(&a.effort).copied().flatten())
                    .collect();
                fearlezz_track::closed(last, &efforts)
            };
            let mut decayed = Decayed::default();
            let old = sql
                .exec(
                    "SELECT agent, session, last FROM sessions WHERE last <= ?1 AND NOT EXISTS
                       (SELECT 1 FROM waits WHERE waits.agent = sessions.agent
                          AND waits.session = sessions.session AND waits.open = 1)",
                    vec![SqlStorageValue::from(now - i64::from(RECENT_DAYS) * DAY_MS)],
                )?
                .to_array::<Old>()?;
            for old in old {
                let tier = Tier::of(now, closed(&old.agent, &old.session, old.last));
                if tier < Tier::Log {
                    continue;
                }
                let key = vec![old.agent.as_str().into(), old.session.as_str().into()];
                let signals = sql
                    .exec(
                        "SELECT agent, session, body FROM signals WHERE agent = ?1 AND session = ?2",
                        key.clone(),
                    )?
                    .to_array::<Row>()?;
                let summary = grouped(signals)?.first().and_then(|s| Summary::of(s));
                if let Some(summary) = summary.filter(|_| tier < Tier::Core) {
                    let summary = if tier == Tier::Archive { summary.archived() } else { summary };
                    sql.exec(
                        "INSERT INTO summaries (agent, session, tier, body) VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT (agent, session) DO UPDATE SET tier = excluded.tier, body = excluded.body",
                        vec![
                            old.agent.as_str().into(),
                            old.session.as_str().into(),
                            name(&tier)?.into(),
                            serde_json::to_string(&summary)?.into(),
                        ],
                    )?;
                }
                sql.exec("DELETE FROM signals WHERE agent = ?1 AND session = ?2", key.clone())?;
                sql.exec("DELETE FROM sessions WHERE agent = ?1 AND session = ?2", key)?;
                decayed.rolled += 1;
            }
            let kept = sql
                .exec("SELECT agent, session, tier, body FROM summaries", None)?
                .to_array::<Kept>()?;
            for kept in kept {
                let summary: Summary = serde_json::from_str(&kept.body)?;
                let tier = Tier::of(now, closed(&kept.agent, &kept.session, summary.last));
                let key = vec![kept.agent.as_str().into(), kept.session.as_str().into()];
                if tier == Tier::Core {
                    sql.exec("DELETE FROM summaries WHERE agent = ?1 AND session = ?2", key)?;
                    decayed.dropped += 1;
                } else if tier == Tier::Archive && named::<Tier>(&kept.tier)? == Tier::Log {
                    let mut bindings = vec![
                        name(&tier)?.into(),
                        serde_json::to_string(&summary.archived())?.into(),
                    ];
                    bindings.extend(key);
                    sql.exec(
                        "UPDATE summaries SET tier = ?1, body = ?2 WHERE agent = ?3 AND session = ?4",
                        bindings,
                    )?;
                    decayed.archived += 1;
                }
            }
            Ok(decayed)
        })
    }

    /// The reports the summaries of the sessions `keys` keep, oldest first.
    pub(crate) fn summarised(&self, keys: &[SessionKey]) -> Result<Vec<Report>> {
        let mut reports = Vec::new();
        for key in keys {
            let rows = self
                .sql
                .exec(
                    "SELECT body FROM summaries WHERE agent = ?1 AND session = ?2",
                    vec![agent(key.agent)?.into(), key.id.as_str().into()],
                )?
                .to_array::<Body>()?;
            for row in rows {
                let summary: Summary = serde_json::from_str(&row.body)?;
                reports.extend(summary.reports);
            }
        }
        reports.sort_by_key(|r| r.at);
        Ok(reports)
    }

    /// How many signals the space keeps, and summaries per tier: how a test sees decay.
    #[cfg(feature = "test-hooks")]
    pub(crate) fn kept(&self) -> Result<serde_json::Value> {
        #[derive(Deserialize)]
        struct Count {
            n: i64,
        }
        let count =
            |query: &str| -> Result<i64> { Ok(self.sql.exec(query, None)?.one::<Count>()?.n) };
        Ok(serde_json::json!({
            "signals": count("SELECT count(*) AS n FROM signals")?,
            "log": count("SELECT count(*) AS n FROM summaries WHERE tier = 'log'")?,
            "archive": count("SELECT count(*) AS n FROM summaries WHERE tier = 'archive'")?,
        }))
    }

    /// The reports among `signals`, oldest first.
    pub(crate) fn reports(signals: &[Vec<Signal>]) -> Vec<Report> {
        let mut reports: Vec<Report> = signals
            .iter()
            .flatten()
            .filter_map(|s| match &s.kind {
                Kind::Reported { words } => Some(Report {
                    session: s.session.clone(),
                    at: s.at,
                    words: words.clone(),
                }),
                Kind::Started
                | Kind::Prompted
                | Kind::Working
                | Kind::Asked { .. }
                | Kind::Answered { .. }
                | Kind::Stopped { .. }
                | Kind::Ended
                | Kind::Titled { .. }
                | Kind::Attached { .. }
                | Kind::Linked { .. }
                | Kind::FullSendRequested { .. } => None,
            })
            .collect();
        reports.sort_by_key(|r| r.at);
        reports
    }

    /// The browsers push is on in, oldest first, each as the settings page lists it and as the
    /// space pushes to it.
    pub(crate) fn browsers(&self) -> Result<Vec<(Browser, Subscription)>> {
        #[derive(Deserialize)]
        struct Found {
            id: String,
            added: i64,
            body: String,
        }
        self.sql
            .exec(
                "SELECT id, added, body FROM push_browsers ORDER BY added, id",
                None,
            )?
            .to_array::<Found>()?
            .into_iter()
            .map(|f| {
                let subscription: Subscription = serde_json::from_str(&f.body)?;
                let browser = Browser {
                    id: f.id,
                    name: subscription.name.clone(),
                    platform: subscription.platform.clone(),
                    added: f.added,
                };
                Ok((browser, subscription))
            })
            .collect()
    }

    /// Keeps `subscription` as browser `id`, in place of what it held under that id (a browser
    /// that turns push on again keeps when it first did). `None` when the space already pushes
    /// to `MOST_BROWSERS` others.
    pub(crate) fn add_browser(
        &self,
        id: String,
        subscription: Subscription,
        now: i64,
    ) -> Result<Option<Browser>> {
        self.transaction(move |sql| {
            #[derive(Deserialize)]
            struct Count {
                n: i64,
                here: i64,
            }
            let count = sql
                .exec(
                    "SELECT COUNT(*) AS n, COALESCE(SUM(id = ?1), 0) AS here FROM push_browsers",
                    vec![id.as_str().into()],
                )?
                .one::<Count>()?;
            if count.here == 0 && count.n >= i64::try_from(MOST_BROWSERS).unwrap_or(i64::MAX) {
                return Ok(None);
            }
            sql.exec(
                "INSERT INTO push_browsers (id, added, body) VALUES (?1, ?2, ?3)
                   ON CONFLICT (id) DO UPDATE SET body = excluded.body",
                vec![
                    id.as_str().into(),
                    SqlStorageValue::from(now),
                    serde_json::to_string(&subscription)?.into(),
                ],
            )?;
            #[derive(Deserialize)]
            struct Added {
                added: i64,
            }
            let added = sql
                .exec(
                    "SELECT added FROM push_browsers WHERE id = ?1",
                    vec![id.as_str().into()],
                )?
                .one::<Added>()?
                .added;
            Ok(Some(Browser {
                id,
                name: subscription.name,
                platform: subscription.platform,
                added,
            }))
        })
    }

    /// Forgets browser `id`; whether the space had it.
    pub(crate) fn drop_browser(&self, id: &str) -> Result<bool> {
        let cursor = self
            .sql
            .exec("DELETE FROM push_browsers WHERE id = ?1", vec![id.into()])?;
        Ok(cursor.rows_written() > 0)
    }

    /// Which kinds of ask push.
    pub(crate) fn preferences(&self) -> Result<Preferences> {
        let found = self
            .sql
            .exec(
                "SELECT body FROM push_settings WHERE name = 'preferences'",
                None,
            )?
            .to_array::<Body>()?;
        match found.first() {
            Some(row) => Ok(serde_json::from_str(&row.body)?),
            None => Ok(Preferences::default()),
        }
    }

    /// Keeps which kinds of ask push.
    pub(crate) fn set_preferences(&self, preferences: &Preferences) -> Result<()> {
        self.sql.exec(
            "INSERT INTO push_settings (name, body) VALUES ('preferences', ?1)
               ON CONFLICT (name) DO UPDATE SET body = excluded.body",
            vec![serde_json::to_string(preferences)?.into()],
        )?;
        Ok(())
    }

    /// Whether wait `id`'s ask was pushed and not yet closed.
    pub(crate) fn shown(&self, id: u64) -> Result<bool> {
        let found = self
            .sql
            .exec(
                "SELECT wait FROM push_shown WHERE wait = ?1",
                vec![SqlStorageValue::from(sql_id(id))],
            )?
            .to_array::<serde_json::Value>()?;
        Ok(!found.is_empty())
    }

    /// Notes wait `id`'s ask as pushed, or as closed when `shown` is false.
    pub(crate) fn show(&self, id: u64, shown: bool) -> Result<()> {
        let statement = if shown {
            "INSERT INTO push_shown (wait) VALUES (?1) ON CONFLICT (wait) DO NOTHING"
        } else {
            "DELETE FROM push_shown WHERE wait = ?1"
        };
        self.sql
            .exec(statement, vec![SqlStorageValue::from(sql_id(id))])?;
        Ok(())
    }

    /// A value the space keeps beside its tables, by name.
    pub(crate) async fn get(&self, name: &str) -> Result<Option<i64>> {
        self.state.storage().get::<i64>(name).await
    }

    /// Keeps `value` under `name`.
    pub(crate) async fn put(&self, name: &str, value: i64) -> Result<()> {
        self.state.storage().put(name, value).await
    }
}

/// The space's SQL inside a transaction.
struct Tx<'a>(&'a SqlStorage);

impl Tx<'_> {
    /// Keeps `signal` unless it is kept; whether it was new.
    fn insert_signal(&self, signal: &Signal) -> Result<bool> {
        #[derive(Deserialize)]
        struct New {
            #[expect(dead_code, reason = "only its presence is read")]
            n: i64,
        }
        let agent = agent(signal.session.agent)?;
        let n = i64::try_from(signal.n).map_err(|e| worker::Error::RustError(e.to_string()))?;
        let new = self
            .0
            .exec(
                "INSERT INTO signals (agent, session, n, body) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT DO NOTHING RETURNING n",
                vec![
                    agent.as_str().into(),
                    signal.session.id.as_str().into(),
                    SqlStorageValue::from(n),
                    serde_json::to_string(signal)?.into(),
                ],
            )?
            .to_array::<New>()?;
        if new.is_empty() {
            return Ok(false);
        }
        self.0.exec(
            "INSERT INTO sessions (agent, session, last) VALUES (?1, ?2, ?3)
             ON CONFLICT (agent, session) DO UPDATE SET last = max(last, excluded.last)",
            vec![
                agent.into(),
                signal.session.id.as_str().into(),
                SqlStorageValue::from(signal.at),
            ],
        )?;
        Ok(true)
    }

    /// Keeps what `signal` tells of efforts: a session attached, a link. Whether it made any.
    /// What names an effort that is not in the space, or would make an effort part of itself,
    /// is left out; the signal is kept either way.
    fn told(&self, signal: &Signal) -> Result<bool> {
        match &signal.kind {
            Kind::Attached { effort } => {
                let Some(effort) = self.resolve(effort, signal.at)? else {
                    return Ok(false);
                };
                self.attach(&signal.session, effort, Source::Told, signal.at)?;
                Ok(true)
            }
            Kind::Linked { from, link, to } => {
                let (Some(from), Some(to)) =
                    (self.resolve(from, signal.at)?, self.resolve(to, signal.at)?)
                else {
                    return Ok(false);
                };
                Ok(self.link(from, *link, to, Source::Told, signal.at)?.is_ok())
            }
            Kind::Started
            | Kind::Prompted
            | Kind::Working
            | Kind::Asked { .. }
            | Kind::Answered { .. }
            | Kind::Stopped { .. }
            | Kind::Ended
            | Kind::Reported { .. }
            | Kind::Titled { .. }
            | Kind::FullSendRequested { .. } => Ok(false),
        }
    }

    /// The effort `named`: by id when the space has it, by title the newest of that title, or
    /// one made for it as told.
    fn resolve(&self, named: &EffortRef, at: i64) -> Result<Option<u64>> {
        match named {
            EffortRef::Id(id) => Ok(self.has_effort(*id)?.then_some(*id)),
            EffortRef::Title(title) => {
                #[derive(Deserialize)]
                struct Found {
                    id: i64,
                }
                let found = self
                    .0
                    .exec(
                        "SELECT id FROM efforts WHERE title = ?1 ORDER BY made DESC, id DESC LIMIT 1",
                        vec![title.as_str().into()],
                    )?
                    .to_array::<Found>()?;
                if let Some(found) = found.first() {
                    return Ok(Some(id_of(found.id)));
                }
                Ok(Some(
                    self.insert_effort(title, Done::named_by(Source::Told), Source::Told, at)?
                        .id,
                ))
            }
        }
    }

    fn has_effort(&self, id: u64) -> Result<bool> {
        #[derive(Deserialize)]
        struct Found {
            #[expect(dead_code, reason = "only its presence is read")]
            id: i64,
        }
        Ok(!self
            .0
            .exec(
                "SELECT id FROM efforts WHERE id = ?1",
                vec![SqlStorageValue::from(sql_id(id))],
            )?
            .to_array::<Found>()?
            .is_empty())
    }

    fn insert_effort(&self, title: &str, done: Done, by: Source, at: i64) -> Result<Effort> {
        #[derive(Deserialize)]
        struct Made {
            id: i64,
        }
        let mut effort = Effort {
            id: 0,
            title: title.to_owned(),
            parent: None,
            done,
            made: at,
            by,
            finished: None,
        };
        let made = self
            .0
            .exec(
                "INSERT INTO efforts (title, made, body) VALUES (?1, ?2, ?3) RETURNING id",
                vec![
                    title.into(),
                    SqlStorageValue::from(at),
                    serde_json::to_string(&effort)?.into(),
                ],
            )?
            .one::<Made>()?;
        effort.id = id_of(made.id);
        Ok(effort)
    }

    /// Keeps `effort` as it now is: its JSON and when it was done.
    fn save_effort(&self, effort: &Effort) -> Result<()> {
        let mut kept = effort.clone();
        kept.parent = None;
        self.0.exec(
            "UPDATE efforts SET body = ?2, finished = ?3 WHERE id = ?1",
            vec![
                SqlStorageValue::from(sql_id(effort.id)),
                serde_json::to_string(&kept)?.into(),
                effort
                    .finished
                    .map_or(SqlStorageValue::Null, |f| SqlStorageValue::from(f.at)),
            ],
        )?;
        Ok(())
    }

    fn attachments(&self) -> Result<Vec<Attachment>> {
        #[derive(Deserialize)]
        struct Found {
            agent: String,
            session: String,
            effort: i64,
            by: String,
            at: i64,
        }
        let rows = self
            .0
            .exec(
                "SELECT agent, session, effort, by, at FROM attachments",
                None,
            )?
            .to_array::<Found>()?;
        rows.into_iter()
            .map(|r| {
                Ok(Attachment {
                    session: SessionKey {
                        agent: named(&r.agent)?,
                        id: r.session,
                    },
                    effort: id_of(r.effort),
                    by: named(&r.by)?,
                    at: r.at,
                })
            })
            .collect()
    }

    fn efforts(&self) -> Result<Vec<Effort>> {
        #[derive(Deserialize)]
        struct Found {
            id: i64,
            body: String,
        }
        let parents: BTreeMap<u64, u64> = self
            .links()?
            .into_iter()
            .filter(|l| l.link == LinkKind::PartOf)
            .map(|l| (l.from, l.to))
            .collect();
        self.0
            .exec("SELECT id, body FROM efforts ORDER BY id", None)?
            .to_array::<Found>()?
            .into_iter()
            .map(|row| {
                let mut effort: Effort = serde_json::from_str(&row.body)?;
                effort.id = id_of(row.id);
                effort.parent = parents.get(&effort.id).copied();
                Ok(effort)
            })
            .collect()
    }

    fn links(&self) -> Result<Vec<Link>> {
        #[derive(Deserialize)]
        struct Found {
            from_effort: i64,
            link: String,
            to_effort: i64,
            by: String,
            at: i64,
        }
        self.0
            .exec(
                "SELECT from_effort, link, to_effort, by, at FROM links ORDER BY at",
                None,
            )?
            .to_array::<Found>()?
            .into_iter()
            .map(|r| {
                Ok(Link {
                    from: id_of(r.from_effort),
                    link: named(&r.link)?,
                    to: id_of(r.to_effort),
                    by: named(&r.by)?,
                    at: r.at,
                })
            })
            .collect()
    }

    /// Links `from` to `to`. An effort is part of one effort at most: a new part of link
    /// replaces the one it had, except that what is told never replaces what the person set.
    fn link(
        &self,
        from: u64,
        kind: LinkKind,
        to: u64,
        by: Source,
        at: i64,
    ) -> Result<std::result::Result<Link, NotLinked>> {
        if from == to {
            return Ok(Err(NotLinked::ToItself));
        }
        if !self.has_effort(from)? || !self.has_effort(to)? {
            return Ok(Err(NotLinked::Missing));
        }
        let link = Link {
            from,
            link: kind,
            to,
            by,
            at,
        };
        if kind == LinkKind::PartOf {
            let parents: BTreeMap<u64, Link> = self
                .links()?
                .into_iter()
                .filter(|l| l.link == LinkKind::PartOf)
                .map(|l| (l.from, l))
                .collect();
            if let Some(held) = parents.get(&from)
                && held.by == Source::Person
                && by != Source::Person
            {
                return Ok(Ok(held.clone()));
            }
            // `to` and every effort it is part of: `from` among them would loop.
            let mut up = Some(to);
            while let Some(at) = up {
                if at == from {
                    return Ok(Err(NotLinked::Loop));
                }
                up = parents.get(&at).map(|l| l.to);
            }
            self.0.exec(
                "DELETE FROM links WHERE from_effort = ?1 AND link = ?2",
                vec![
                    SqlStorageValue::from(sql_id(from)),
                    name(&LinkKind::PartOf)?.into(),
                ],
            )?;
        }
        self.0.exec(
            "INSERT INTO links (from_effort, link, to_effort, by, at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT DO UPDATE SET by = excluded.by, at = excluded.at
             WHERE links.by != 'person' OR excluded.by = 'person'",
            vec![
                SqlStorageValue::from(sql_id(from)),
                name(&kind)?.into(),
                SqlStorageValue::from(sql_id(to)),
                name(&by)?.into(),
                SqlStorageValue::from(at),
            ],
        )?;
        Ok(Ok(link))
    }

    /// Attaches `session` to `effort`; what the person set is never replaced by what is told.
    fn attach(&self, session: &SessionKey, effort: u64, by: Source, at: i64) -> Result<Attachment> {
        self.0.exec(
            "INSERT INTO attachments (agent, session, effort, by, at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT DO UPDATE SET by = excluded.by, at = excluded.at
             WHERE attachments.by != 'person' AND excluded.by = 'person'",
            vec![
                agent(session.agent)?.into(),
                session.id.as_str().into(),
                SqlStorageValue::from(sql_id(effort)),
                name(&by)?.into(),
                SqlStorageValue::from(at),
            ],
        )?;
        Ok(Attachment {
            session: session.clone(),
            effort,
            by,
            at,
        })
    }

    /// Opens the wait `signal` asks for, unless it is open already; the wait when it opened.
    fn open_wait(
        &self,
        signal: &Signal,
        kind: WaitKind,
        ask: Question,
        last: Option<String>,
    ) -> Result<Option<Wait>> {
        #[derive(Deserialize)]
        struct Made {
            id: i64,
        }
        let mut wait = Wait::open(
            0,
            signal.session.clone(),
            signal.n,
            kind,
            ask,
            last,
            signal.at,
        );
        let made = self
            .0
            .exec(
                "INSERT INTO waits (agent, session, n, open, since, body) VALUES (?1, ?2, ?3, 1, ?4, ?5)
                 ON CONFLICT DO NOTHING RETURNING id",
                vec![
                    agent(signal.session.agent)?.into(),
                    signal.session.id.as_str().into(),
                    SqlStorageValue::from(sql_id(signal.n)),
                    SqlStorageValue::from(signal.at),
                    serde_json::to_string(&wait)?.into(),
                ],
            )?
            .to_array::<Made>()?;
        let Some(made) = made.first() else {
            return Ok(None);
        };
        wait.id = id_of(made.id);
        Ok(Some(wait))
    }

    /// Closes what the session `key`'s open waits are closed by now: an answer its tool saw,
    /// else full send by its rules when the session is marked so, else the session moving on
    /// past the ask. The waits that closed.
    fn settle(&self, key: &SessionKey, now: i64) -> Result<Vec<Wait>> {
        let open = self.session_waits(key, true)?;
        let Some(first) = open.iter().filter_map(Wait::n).min() else {
            return Ok(Vec::new());
        };
        let marked = self.full_send_of(key)?.is_some();
        let later: Vec<Signal> = self
            .0
            .exec(
                "SELECT body FROM signals WHERE agent = ?1 AND session = ?2 AND n > ?3 ORDER BY n",
                vec![
                    agent(key.agent)?.into(),
                    key.id.as_str().into(),
                    SqlStorageValue::from(sql_id(first)),
                ],
            )?
            .to_array::<Body>()?
            .into_iter()
            .map(|b| serde_json::from_str(&b.body))
            .collect::<std::result::Result<_, _>>()?;
        let mut closed = Vec::new();
        for mut wait in open {
            let in_tool = later.iter().find_map(|s| match &s.kind {
                Kind::Answered { ask, answer } if Some(*ask) == wait.n() => {
                    Some((answer.clone(), s.at))
                }
                Kind::Answered { .. }
                | Kind::Started
                | Kind::Prompted
                | Kind::Working
                | Kind::Asked { .. }
                | Kind::Stopped { .. }
                | Kind::Ended
                | Kind::Reported { .. }
                | Kind::Titled { .. }
                | Kind::Attached { .. }
                | Kind::Linked { .. }
                | Kind::FullSendRequested { .. } => None,
            });
            // What the person chose in the tool wins over what full send would choose.
            let mut changed = in_tool.is_some_and(|(answer, at)| wait.answered_in_tool(answer, at));
            if !changed
                && marked
                && let Some((answer, rule)) = wait.by_full_send()
            {
                let version = wait.version;
                changed = wait
                    .answer(answer, Who::FullSend { rule }, Where::Host, version, now)
                    .is_ok();
            }
            if !changed
                && let Some(on) = later
                    .iter()
                    .find(|s| Some(s.n) > wait.n() && wait.clone().moved_on(&s.kind, s.at))
            {
                changed = wait.moved_on(&on.kind, on.at);
            }
            if changed {
                self.save_wait(&wait, None)?;
                closed.push(wait);
            }
        }
        Ok(closed)
    }

    /// The waits of the session `key`, only the open ones when `open`.
    fn session_waits(&self, key: &SessionKey, open: bool) -> Result<Vec<Wait>> {
        let query = if open {
            "SELECT id, body FROM waits WHERE agent = ?1 AND session = ?2 AND open = 1 ORDER BY n"
        } else {
            "SELECT id, body FROM waits WHERE agent = ?1 AND session = ?2 ORDER BY n"
        };
        waits(
            self.0,
            query,
            vec![agent(key.agent)?.into(), key.id.as_str().into()],
        )
    }

    /// Wait `id` and the key its answer came with.
    fn wait(&self, id: u64) -> Result<Option<(Wait, Option<String>)>> {
        #[derive(Deserialize)]
        struct Found {
            body: String,
            answer_key: Option<String>,
        }
        let found = self
            .0
            .exec(
                "SELECT body, answer_key FROM waits WHERE id = ?1",
                vec![SqlStorageValue::from(sql_id(id))],
            )?
            .to_array::<Found>()?;
        let Some(found) = found.into_iter().next() else {
            return Ok(None);
        };
        let mut wait: Wait = serde_json::from_str(&found.body)?;
        wait.id = id;
        Ok(Some((wait, found.answer_key)))
    }

    /// Keeps `wait` as it now is, with the key its answer came with when it has one.
    fn save_wait(&self, wait: &Wait, key: Option<&str>) -> Result<()> {
        self.0.exec(
            "UPDATE waits SET open = ?2, body = ?3, answer_key = coalesce(?4, answer_key) WHERE id = ?1",
            vec![
                SqlStorageValue::from(sql_id(wait.id)),
                SqlStorageValue::from(i64::from(wait.is_open())),
                serde_json::to_string(wait)?.into(),
                key.map_or(SqlStorageValue::Null, SqlStorageValue::from),
            ],
        )?;
        Ok(())
    }

    /// Ends the request for the status of `session`: it reported.
    fn close_status(&self, session: &SessionKey) -> Result<()> {
        self.0.exec(
            "DELETE FROM status_asks WHERE agent = ?1 AND session = ?2",
            vec![agent(session.agent)?.into(), session.id.as_str().into()],
        )?;
        Ok(())
    }

    /// The open waits of work `work`.
    fn work_waits(&self, work: &str) -> Result<Vec<Wait>> {
        waits(
            self.0,
            "SELECT id, body FROM waits WHERE work = ?1 AND open = 1 ORDER BY id",
            vec![work.into()],
        )
    }

    /// Whether the person or full send answered the ask `kind` of work `work` at `head`.
    fn answered(&self, work: &str, kind: WaitKind, head: &str) -> Result<bool> {
        let found = waits(
            self.0,
            "SELECT id, body FROM waits WHERE work = ?1 AND kind = ?2 AND head = ?3 AND open = 0",
            vec![work.into(), name(&kind)?.into(), head.into()],
        )?;
        Ok(found.iter().any(Wait::was_answered))
    }

    /// Keeps `wait`, a work's, new; its id.
    fn insert_work_wait(&self, wait: &Wait) -> Result<u64> {
        #[derive(Deserialize)]
        struct Made {
            id: i64,
        }
        let work = wait
            .work()
            .ok_or_else(|| worker::Error::RustError("a work's wait names no work".to_owned()))?;
        let made = self
            .0
            .exec(
                "INSERT INTO waits (work, kind, head, open, since, body) VALUES (?1, ?2, ?3, 1, ?4, ?5) RETURNING id",
                vec![
                    work.work.as_str().into(),
                    name(&wait.kind)?.into(),
                    work.head.as_str().into(),
                    SqlStorageValue::from(wait.since),
                    serde_json::to_string(wait)?.into(),
                ],
            )?
            .one::<Made>()?;
        Ok(id_of(made.id))
    }

    fn full_send_of(&self, key: &SessionKey) -> Result<Option<FullSend>> {
        let found = self
            .0
            .exec(
                "SELECT body FROM full_sends WHERE agent = ?1 AND session = ?2",
                vec![agent(key.agent)?.into(), key.id.as_str().into()],
            )?
            .to_array::<Body>()?;
        found
            .first()
            .map(|b| serde_json::from_str(&b.body).map_err(worker::Error::from))
            .transpose()
    }

    fn mark(
        &self,
        key: &SessionKey,
        requested_by: Option<Requester>,
        login: &str,
        now: i64,
    ) -> Result<FullSend> {
        let mark = FullSend {
            session: key.clone(),
            requested_by,
            approved_by: login.to_owned(),
            since: now,
        };
        self.0.exec(
            "INSERT INTO full_sends (agent, session, body) VALUES (?1, ?2, ?3)
             ON CONFLICT DO NOTHING",
            vec![
                agent(key.agent)?.into(),
                key.id.as_str().into(),
                serde_json::to_string(&mark)?.into(),
            ],
        )?;
        Ok(mark)
    }
}

/// Remembers `wait` as it now is among `waits`.
fn remember(waits: &mut Vec<Wait>, wait: Wait) {
    match waits.iter_mut().find(|w| w.id == wait.id) {
        Some(kept) => *kept = wait,
        None => waits.push(wait),
    }
}

#[derive(Deserialize)]
struct Body {
    body: String,
}

/// The waits `query` finds, each with its id.
fn waits(sql: &SqlStorage, query: &str, bindings: Vec<SqlStorageValue>) -> Result<Vec<Wait>> {
    #[derive(Deserialize)]
    struct Found {
        id: i64,
        body: String,
    }
    sql.exec(query, Some(bindings))?
        .to_array::<Found>()?
        .into_iter()
        .map(|row| {
            let mut wait: Wait = serde_json::from_str(&row.body)?;
            wait.id = id_of(row.id);
            Ok(wait)
        })
        .collect()
}

#[derive(Deserialize)]
struct Row {
    agent: String,
    session: String,
    body: String,
}

/// Rows as the signals of each session.
fn grouped(rows: Vec<Row>) -> Result<Vec<Vec<Signal>>> {
    let mut sessions: BTreeMap<(String, String), Vec<Signal>> = BTreeMap::new();
    for row in rows {
        let signal: Signal = serde_json::from_str(&row.body)?;
        sessions
            .entry((row.agent, row.session))
            .or_default()
            .push(signal);
    }
    Ok(sessions.into_values().collect())
}

/// An agent as the store keys it: its name in the protocol.
fn agent(agent: Agent) -> Result<String> {
    name(&agent)
}

/// A unit enum's name in the protocol.
fn name<T: serde::Serialize>(value: &T) -> Result<String> {
    match serde_json::to_value(value)? {
        serde_json::Value::String(name) => Ok(name),
        other @ (serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::Array(_)
        | serde_json::Value::Object(_)) => {
            Err(worker::Error::RustError(format!("no name: {other}")))
        }
    }
}

/// A unit enum from its name in the protocol.
fn named<T: DeserializeOwned>(name: &str) -> Result<T> {
    Ok(serde_json::from_value(serde_json::Value::String(
        name.to_owned(),
    ))?)
}

/// A row id as the protocol's id; SQLite's are positive.
fn id_of(id: i64) -> u64 {
    u64::try_from(id).unwrap_or(0)
}

/// An id or a place in a session as SQLite keeps it; the protocol bounds both to a JavaScript
/// number.
fn sql_id(id: u64) -> i64 {
    i64::try_from(id).unwrap_or(i64::MAX)
}
