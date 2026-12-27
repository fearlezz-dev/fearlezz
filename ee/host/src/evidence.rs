//! Whether the evidence that a film varies by itself is of the very files the host knows. A proof
//! says which three films it compared, by SHA-256: this run's before and after, and the film the
//! default branch's own run saved of the base commit. Evidence is kept as the run wrote it and
//! checked each time it is read, against the files each run named and whose bytes the host holds.
//! Evidence of any other file, or of a run the host does not know, is left out, so a person is
//! asked. This says which files were compared, not that comparing them was done right.

use fearlezz_proof::Proof;
use fearlezz_proof::events;
use fearlezz_proof::look::{Look, Varies};
use serde::Deserialize;
use serde_json::json;
use worker::D1Database;

use crate::work::{self, Files, RunRow};

/// The films `?2` asks for (each a check, a name, a workflow run and a commit) that a done run of
/// a push of the default branch of the repository of work `?1` saved, by a check that passed: a
/// row for each, with its SHA-256. A run's files are its done's before its check's, as
/// `work::files_of` ranks them.
const SAVED: &str = "WITH told AS (SELECT json_extract(value, '$.check') AS check_id, \
     json_extract(value, '$.name') AS name, json_extract(value, '$.run') AS run, \
     json_extract(value, '$.commit') AS head FROM json_each(?2)) \
     SELECT DISTINCT t.check_id, t.name, CAST(t.run AS TEXT) AS run, t.head, b.sha256 FROM told t \
     CROSS JOIN works w ON w.id = ?1 \
     CROSS JOIN repositories d ON d.repo = w.repo AND d.default_branch != '' \
     CROSS JOIN works m ON m.repo = w.repo AND m.branch = d.default_branch \
     CROSS JOIN runs r ON r.work = m.id AND r.head = t.head AND r.sha = r.head \
     AND r.event = 'push' AND r.git_ref = 'refs/heads/' || m.branch AND r.state = 'done' \
     AND json_extract(r.source, '$.kind') = 'ci' AND json_extract(r.source, '$.run_id') = t.run \
     CROSS JOIN checks c ON c.run = r.id AND c.id = t.check_id \
     AND json_extract(c.entry, '$.outcome') = 'passed' \
     CROSS JOIN json_each(c.look, '$.items') i ON json_extract(i.value, '$.name') = t.name \
     AND json_extract(i.value, '$.kind') = 'film' \
     CROSS JOIN blobs b ON b.repo = w.repo AND b.held AND b.sha256 = COALESCE(\
     (SELECT json_extract(f.value, '$.sha256') FROM json_each(r.files) f \
     WHERE f.key = json_extract(i.value, '$.after')), \
     (SELECT json_extract(f.value, '$.sha256') FROM json_each(c.files) f \
     WHERE f.key = json_extract(i.value, '$.after')))";

/// The films the default branch saved that some evidence names.
pub(crate) struct Saved(Vec<Film>);

#[derive(Deserialize)]
struct Film {
    check_id: String,
    name: String,
    run: String,
    head: String,
    sha256: String,
}

impl Saved {
    /// Those the evidence in `looks`, of work `work`, names. Asks nothing when there is none.
    pub(crate) async fn of<'a>(
        db: &D1Database,
        work: &str,
        looks: impl IntoIterator<Item = &'a Look>,
    ) -> worker::Result<Saved> {
        let told: Vec<_> = looks
            .into_iter()
            .flat_map(|look| look.items.iter().map(move |item| (look, item)))
            .filter_map(|(look, item)| {
                let varies = item.varies.as_ref()?;
                Some(json!({
                    "check": look.check, "name": item.name,
                    "run": varies.run, "commit": varies.commit,
                }))
            })
            .collect();
        if told.is_empty() {
            return Ok(Saved(Vec::new()));
        }
        let films = db
            .prepare(SAVED)
            .bind(&[work.into(), serde_json::to_string(&told)?.into()])?
            .all()
            .await?
            .results()?;
        Ok(Saved(films))
    }

    /// Leaves out the evidence in `look` that is not of these films and of `files`, its run's.
    pub(crate) fn check(&self, look: &mut Look, files: &Files) {
        let check = look.check.clone();
        look.keep_evidence(
            |path| files.get(path).cloned(),
            |name, varies| self.has(&check, name, varies),
        );
    }

    fn has(&self, check: &str, name: &str, varies: &Varies) -> bool {
        self.0.iter().any(|film| {
            film.check_id == check
                && film.name == name
                && film.run == varies.run.to_string()
                && film.head == varies.commit
                && film.sha256 == varies.films.saved
        })
    }
}

/// `proof` as it will read back once `run` is done with `files`: what it says is said to pages
/// before it is stored.
pub(crate) async fn checked(
    db: &D1Database,
    run: &RunRow,
    mut proof: Proof,
    files: &events::Files,
) -> worker::Result<Proof> {
    let saved = Saved::of(db, &run.work, &proof.looks).await?;
    let items = proof.looks.iter().flat_map(|look| &look.items);
    let mut held = if items.clone().any(|item| item.varies.is_some()) {
        work::held(db, &run.id, items).await?
    } else {
        Files::new()
    };
    held.extend(
        files
            .iter()
            .map(|(path, f)| (path.clone(), f.sha256.clone())),
    );
    for look in &mut proof.looks {
        saved.check(look, &held);
    }
    // A gate that says no picture shows its claim: whether one does is for its legs' looks to
    // say, which are read back checked.
    if proof.claim.is_some() && proof.seen == Some(false) {
        let runs = work::of_head(db, &run.work, &run.head).await?.runs;
        let older = runs.iter().map(|(run, _)| run);
        proof.hear_legs(&run.head, older.skip_while(|r| r.id != run.id).skip(1));
    }
    Ok(proof)
}
