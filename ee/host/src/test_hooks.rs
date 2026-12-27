//! Routes for the tests only, compiled in by the `test-hooks` feature, which a deployed worker
//! never has.

use worker::{Env, Request, Response};

use crate::Answer;

/// Runs the body, one SQL statement, on the worker's own D1: how a test makes time pass for a
/// record (a session, a token, a run) without a second writer on the database file, which the
/// worker would find busy.
pub async fn sql(mut req: Request, env: &Env) -> Answer {
    let statement = req.text().await?;
    env.d1("DB")?.prepare(&statement).run().await?;
    Ok(Response::empty()?.with_status(204))
}

/// The rows of the body, one SQL query, on the worker's own D1, as a JSON list of objects: how
/// a test reads a record no page shows (what the host owes GitHub, a job as it holds it).
pub(crate) async fn query(mut req: Request, env: &Env) -> Answer {
    let statement = req.text().await?;
    let rows = env
        .d1("DB")?
        .prepare(&statement)
        .all()
        .await?
        .results::<serde_json::Value>()?;
    Ok(Response::from_json(&rows)?)
}

/// The rows the database keeps for one run, the body, over every table with a `run` column:
/// how a test sees that a run's records grow with its checks, not with its files, which D1
/// bills a write each, every index too.
pub(crate) async fn rows(mut req: Request, env: &Env) -> Answer {
    #[derive(serde::Deserialize)]
    struct Table {
        name: String,
    }
    #[derive(serde::Deserialize)]
    struct Count {
        rows: u64,
    }
    let run = req.text().await?;
    let db = env.d1("DB")?;
    let tables = db
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' \
             AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_cf_%'",
        )
        .all()
        .await?
        .results::<Table>()?;
    let mut rows = 0;
    for table in tables {
        // A table without a `run` column refuses the query, and holds nothing of the run.
        let count = db
            .prepare(format!(
                "SELECT COUNT(*) AS rows FROM \"{}\" WHERE run = ?1",
                table.name
            ))
            .bind(&[run.as_str().into()])?
            .first::<Count>(None)
            .await;
        if let Ok(Some(count)) = count {
            rows += count.rows;
        }
    }
    Ok(Response::from_json(&serde_json::json!({ "rows": rows }))?)
}

/// The query plan SQLite makes for every query a listing or the home page reads: how a test sees
/// that each is served by an index and bounded, not a scan of a whole table.
pub(crate) async fn plans(env: &Env) -> Answer {
    #[derive(serde::Deserialize)]
    struct Step {
        detail: String,
    }
    let db = env.d1("DB")?;
    let mut plans = Vec::new();
    for query in crate::repository::queries()
        .into_iter()
        .chain(crate::home::queries())
        .chain(crate::starts::queries())
    {
        // D1 takes a query only with each of its parameters bound: `?1` to `?n`.
        let params = (1..=9)
            .take_while(|n| query.contains(&format!("?{n}")))
            .map(|_| wasm_bindgen::JsValue::from("x"))
            .collect::<Vec<_>>();
        let steps = db
            .prepare(format!("EXPLAIN QUERY PLAN {query}"))
            .bind(&params)?
            .all()
            .await?
            .results::<Step>()?;
        let steps: Vec<String> = steps.into_iter().map(|s| s.detail).collect();
        plans.push(serde_json::json!({ "query": query, "plan": steps }));
    }
    Ok(Response::from_json(&plans)?)
}

/// A push payload encrypted as the host encrypts one (`crypto::aes128gcm`), the body base64url
/// JSON: the subscription's `subscriber` and `auth`, the `plaintext`, and, for RFC 8291's
/// example, a fixed `sender_private`, `sender_public` and `salt`. The body as base64url.
pub(crate) async fn push_encrypt(mut req: Request) -> Answer {
    #[derive(serde::Deserialize)]
    struct Given {
        plaintext: String,
        subscriber: String,
        auth: String,
        sender_private: Option<String>,
        sender_public: Option<String>,
        salt: Option<String>,
    }
    use crate::crypto::{base64url, base64url_decode};
    let given: Given = req.json().await?;
    let subscriber = base64url_decode(&given.subscriber)?;
    let auth = base64url_decode(&given.auth)?;
    let plaintext = base64url_decode(&given.plaintext)?;
    let body = match (given.sender_private, given.sender_public, given.salt) {
        (Some(private), Some(public), Some(salt)) => {
            let public = base64url_decode(&public)?;
            let sender =
                crate::crypto::ecdh_private_key(&base64url_decode(&private)?, &public).await?;
            let salt: [u8; 16] = base64url_decode(&salt)?
                .try_into()
                .map_err(|salt: Vec<u8>| {
                    worker::Error::RustError(format!("a salt is 16 bytes, not {}", salt.len()))
                })?;
            crate::crypto::aes128gcm(&subscriber, &auth, &sender, &public, &salt, &plaintext)
                .await?
        }
        _ => crate::crypto::push_encrypt(&subscriber, &auth, &plaintext).await?,
    };
    Ok(Response::ok(base64url(&body))?)
}

/// The VAPID header the host sends with a push to the body's `endpoint`.
pub(crate) async fn push_vapid(mut req: Request, config: &crate::Config) -> Answer {
    #[derive(serde::Deserialize)]
    struct Given {
        endpoint: String,
    }
    let given: Given = req.json().await?;
    let endpoint = url::Url::parse(&given.endpoint)
        .map_err(|e| worker::Error::RustError(format!("bad endpoint: {e}")))?;
    let pem = config
        .vapid_key
        .as_deref()
        .ok_or_else(|| worker::Error::RustError("no VAPID_KEY".into()))?;
    let vapid = crate::crypto::vapid(pem).await?;
    let header =
        crate::crypto::vapid_authorization(&vapid, &endpoint, &config.app_origin, crate::now())
            .await?;
    Ok(Response::ok(header)?)
}
