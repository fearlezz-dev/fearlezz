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
