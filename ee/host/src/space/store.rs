//! What a person's space keeps, in its Durable Object's own SQLite: every signal their
//! companion sent, once each, and per session when its newest signal was, so the board reads
//! the sessions of the last days without reading every signal ever kept. All of the space's SQL
//! lives here, so efforts and waits can sit beside the sessions later.
//!
//! Nothing derived is kept: a session's standing is `Session::derive` over its signals at the
//! moment it is asked.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use fearlezz_track::{Accepted, Agent, SessionKey, Signal};
use serde::Deserialize;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::{JsCast as _, JsValue};
use worker::{Result, SqlStorage, SqlStorageValue, State};

/// The tables, made the first time the object runs; `IF NOT EXISTS` makes it safe on every
/// start. A signal is kept as the JSON it came as, under the key that makes a resend the same
/// row: its session (agent and id) and its place in the session.
const SCHEMA: [&str; 3] = [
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

impl Store {
    /// Opens the store of the object `state` is of, making its tables if they are not there.
    pub(crate) fn open(state: State) -> Result<Store> {
        let sql = state.storage().sql();
        for statement in SCHEMA {
            sql.exec(statement, None)?;
        }
        Ok(Store { state, sql })
    }

    /// Keeps `signals`, each once however often it was sent, in one transaction: either all of
    /// them are kept or none. Answers how many were new and the sessions that got a new one.
    pub(crate) fn keep(&self, signals: &[Signal]) -> Result<(Accepted, Vec<SessionKey>)> {
        let mut rows = Vec::with_capacity(signals.len());
        for signal in signals {
            rows.push((
                agent(signal.session.agent)?,
                signal.session.id.clone(),
                i64::try_from(signal.n).map_err(|e| worker::Error::RustError(e.to_string()))?,
                signal.at,
                serde_json::to_string(signal)?,
                signal.session.clone(),
            ));
        }
        let sql = self.sql.clone();
        let kept: Rc<RefCell<(usize, Vec<SessionKey>)>> = Rc::default();
        let out = Rc::clone(&kept);
        let write = move || -> std::result::Result<(), JsValue> {
            let error = |e: worker::Error| JsValue::from_str(&e.to_string());
            for (agent, session, n, at, body, key) in rows {
                #[derive(Deserialize)]
                struct New {
                    #[expect(dead_code, reason = "only its presence is read")]
                    n: i64,
                }
                let new = sql
                    .exec(
                        "INSERT INTO signals (agent, session, n, body) VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT DO NOTHING RETURNING n",
                        vec![
                            agent.as_str().into(),
                            session.as_str().into(),
                            SqlStorageValue::from(n),
                            body.into(),
                        ],
                    )
                    .and_then(|c| c.to_array::<New>())
                    .map_err(error)?;
                if new.is_empty() {
                    continue;
                }
                sql.exec(
                    "INSERT INTO sessions (agent, session, last) VALUES (?1, ?2, ?3)
                     ON CONFLICT (agent, session) DO UPDATE SET last = max(last, excluded.last)",
                    vec![agent.into(), session.into(), SqlStorageValue::from(at)],
                )
                .map_err(error)?;
                let mut out = out.borrow_mut();
                out.0 += 1;
                if !out.1.contains(&key) {
                    out.1.push(key);
                }
            }
            Ok(())
        };
        let storage = self.state.storage();
        let ext: &StorageExt = storage.as_raw().unchecked_ref();
        let f = Closure::once_into_js(write);
        ext.transaction_sync(f.unchecked_ref())
            .map_err(worker::Error::from)?;
        let (new, sessions) = kept.take();
        let accepted = Accepted {
            new,
            known: signals.len() - new,
        };
        Ok((accepted, sessions))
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

    /// A value the space keeps beside its tables, by name.
    pub(crate) async fn get(&self, name: &str) -> Result<Option<i64>> {
        self.state.storage().get::<i64>(name).await
    }

    /// Keeps `value` under `name`.
    pub(crate) async fn put(&self, name: &str, value: i64) -> Result<()> {
        self.state.storage().put(name, value).await
    }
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
    match serde_json::to_value(agent)? {
        serde_json::Value::String(name) => Ok(name),
        other @ (serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::Array(_)
        | serde_json::Value::Object(_)) => {
            Err(worker::Error::RustError(format!("an agent named {other}")))
        }
    }
}
