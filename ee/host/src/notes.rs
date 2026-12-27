//! Notes on a work's page: a person with write access marks what should change on a picture of
//! a run, CI's or a local one (a region of its before, its after or both, a moment of a film,
//! their words), and resolves a note once it is settled. Both are what a person says, so they pass the same
//! checks as a verdict (`access::speaker`): a browser session from the app origin as JSON, never a
//! token. Every change goes to the work's open pages and moves its review, whose check run
//! summary lists the open notes.

use fearlezz_proof::events::WorkChange;
use fearlezz_proof::look::Look;
use fearlezz_proof::notes::{Ask, Edit, Note, NoteState, Resolve, Side, WORDS_MAX};
use fearlezz_proof::said::Named;
use serde_json::json;
use worker::{Env, Request, Response};

use crate::access::{self, Action, Viewer};
use crate::work::{Derive, Event, NOTE_COLUMNS, NoteRow, Statement, Write, read};
use crate::{Answer, Config, Refusal, crypto, early, not_found, now, room, say};

/// `POST /api/v2/runs/<run>/notes`: a person with write access notes what should change on a
/// picture of a run. A local run takes notes too, though never a verdict: that is how feedback
/// reaches the agent before a pull request exists. The looks right on the picture is taken back:
/// a picture with a note is not right now. `201 {"note"}`.
pub async fn make(mut req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let person = access::speaker(&req, env, config, "make a note").await?;
    let ask: Ask = req.json().await.map_err(|_| {
        Refusal::new(
            400,
            "send {\"check\", \"picture\", \"side\": \"before\" | \"after\" | \"both\", \"region\": {\"x\", \"y\", \"w\", \"h\"}, \"time\"?, \"words\", \"link\"?, \"also\"?}",
        )
    })?;
    let words = said(&ask.words)?;
    say::fits(ask.after.as_deref())?;
    if !ask.region.fits() {
        return Err(Refusal::new(
            400,
            "the region is in fractions of the picture: x, y, w and h from 0 to 1, w and h above 0, inside the picture",
        ));
    }
    let db = env.d1("DB")?;
    let viewer = Viewer::Person(&person);
    let run = say::run(env, config, &db, viewer, id).await?;
    access::can(env, config, viewer, Action::Note, &run.repository).await?;
    let look: Option<String> = db
        .prepare("SELECT look FROM checks WHERE run = ?1 AND id = ?2")
        .bind(&[id.into(), ask.check.as_str().into()])?
        .first(Some("look"))
        .await?;
    let look = look.map(|l| read::<Look>(&l)).transpose()?;
    let item = look
        .as_ref()
        .and_then(|l| l.items.iter().find(|i| i.name == ask.picture))
        .ok_or_else(|| {
            Refusal::new(
                409,
                format!("this run has no picture {} of `{}`", ask.picture, ask.check),
            )
        })?;
    let has = |item: &fearlezz_proof::look::Item| match ask.side {
        Side::Before => item.before.is_some(),
        Side::After => item.after.is_some(),
        Side::Both => item.before.is_some() && item.after.is_some(),
    };
    let no_side = |name: &str| {
        Refusal::new(
            400,
            format!("{name} has no {} side to mark", ask.side.label()),
        )
    };
    if !has(item) {
        return Err(no_side(&ask.picture));
    }
    // A note on a change is on the other pictures of the check that show it, which the run has,
    // each with the side the note marks.
    let mut also: Vec<String> = Vec::new();
    for name in &ask.also {
        let other = look
            .as_ref()
            .and_then(|l| l.items.iter().find(|i| &i.name == name))
            .ok_or_else(|| {
                Refusal::new(
                    409,
                    format!("this run has no picture {name} of `{}`", ask.check),
                )
            })?;
        if !has(other) {
            return Err(no_side(name));
        }
        if name != &ask.picture && !also.contains(name) {
            also.push(name.clone());
        }
    }
    match ask.time {
        Some(_) if item.kind != "film" => {
            return Err(Refusal::new(400, "only a film has a moment to mark"));
        }
        Some(t) if !t.is_finite() || t < 0.0 => {
            return Err(Refusal::new(
                400,
                "a moment is in seconds from the film's start",
            ));
        }
        _ => {}
    }
    // A note made from another joins its group: the first note's id is the group's link.
    let link = match &ask.link {
        None => None,
        Some(from) => {
            #[derive(serde::Deserialize)]
            struct Linked {
                id: String,
                link: Option<String>,
            }
            let linked: Option<Linked> = db
                .prepare("SELECT id, link FROM notes WHERE id = ?1 AND work = ?2")
                .bind(&[from.as_str().into(), run.work.as_str().into()])?
                .first(None)
                .await?;
            let linked =
                linked.ok_or_else(|| Refusal::new(409, "this work has no such note to link to"))?;
            Some(linked.link.unwrap_or(linked.id))
        }
    };
    let note = Note {
        id: crypto::random_id()?,
        check: ask.check,
        picture: ask.picture,
        run: id.to_owned(),
        head: run.head.clone(),
        side: ask.side,
        region: ask.region,
        time: ask.time,
        words: words.to_owned(),
        by: person.login,
        at: now() as f64,
        state: NoteState::Open,
        resolved_by: None,
        link,
        also,
    };
    let side = match note.side {
        Side::Before => "before",
        Side::After => "after",
        Side::Both => "both",
    };
    let insert = Statement::new(
        "INSERT INTO notes (id, work, check_id, picture, run, head, side, x, y, w, h, time, words, login, at, state, link, also) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 'open', ?16, ?17)",
        [
            note.id.as_str().into(),
            run.work.as_str().into(),
            note.check.as_str().into(),
            note.picture.as_str().into(),
            note.run.as_str().into(),
            note.head.as_str().into(),
            side.into(),
            note.region.x.into(),
            note.region.y.into(),
            note.region.w.into(),
            note.region.h.into(),
            note.time.into(),
            note.words.as_str().into(),
            note.by.as_str().into(),
            note.at.into(),
            note.link.clone().into(),
            also_column(&note.also).into(),
        ],
    );
    // A note says its pictures are not right now: the looks right on each is taken back with it,
    // an early one too.
    let take_back = note.pictures().map(|picture| {
        Statement::new(
            "DELETE FROM verdicts WHERE work = ?1 AND check_id = ?2 AND picture = ?3",
            [
                run.work.as_str().into(),
                note.check.as_str().into(),
                picture.into(),
            ],
        )
    });
    let early = note
        .pictures()
        .map(|picture| early::take_back(&run.work, &note.check, picture));
    let mut statements: Vec<Statement> = std::iter::once(insert)
        .chain(take_back)
        .chain(early)
        .collect();
    if let Some(after) = &ask.after {
        let named: Vec<Named> = note
            .pictures()
            .map(|picture| Named {
                check: note.check.clone(),
                picture: picture.to_owned(),
            })
            .collect();
        statements.extend(say::overtake(&run.work, &note.by, after, &named)?);
    }
    changed(env, &run.work, statements, &note).await?;
    Ok(Response::from_json(&json!({ "note": note }))?.with_status(201))
}

/// `POST /api/v2/notes/<id>/resolve`: a person with write access resolves a note, alone or with
/// `"linked": true` every open note linked with it, which then leave the pages and the agent's
/// reading. `200 {"note", "notes"}`: the note, and every note resolved. Once a picture's last note
/// is resolved it no longer needs change: it waits for a look again.
pub(crate) async fn resolve(mut req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let (person, row) = settler(&req, env, config, id, "resolve a note").await?;
    let ask: Resolve = req.json().await.unwrap_or_default();
    let work_id = row.work.clone();
    let note = row.note();
    let mut notes = if ask.linked {
        linked(env, &work_id, &note).await?
    } else {
        vec![note.clone()]
    };
    // The note asked for is resolved even when it no longer is open.
    if !notes.iter().any(|n| n.id == note.id) {
        notes.insert(0, note);
    }
    for n in &mut notes {
        n.state = NoteState::Resolved;
        n.resolved_by = Some(person.login.clone());
    }
    let write = Write {
        statements: notes
            .iter()
            .map(|n| {
                Statement::new(
                    "UPDATE notes SET state = 'resolved', resolved_by = ?2 WHERE id = ?1",
                    [n.id.as_str().into(), person.login.as_str().into()],
                )
            })
            .collect(),
        event: Some(Event::work(WorkChange::Resolved {
            notes: notes.clone(),
        })),
        wake: None,
        derive: Derive::Review,
    };
    room::write(env, &work_id, &write).await?;
    let first = notes.iter().find(|n| n.id == id).cloned();
    Ok(Response::from_json(
        &json!({ "note": first, "notes": notes }),
    )?)
}

/// `PATCH /api/v2/notes/<id>`: a person with write access changes an open note's words, on
/// that note alone, or with `"linked": true` on every open note linked with it (made from it,
/// or from the same first note). `200 {"notes"}`, as they are now.
pub(crate) async fn edit(mut req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let (_person, row) = settler(&req, env, config, id, "edit a note").await?;
    let ask: Edit = req
        .json()
        .await
        .map_err(|_not_json| Refusal::new(400, "send {\"words\", \"linked\"?}"))?;
    let words = said(&ask.words)?.to_owned();
    let work_id = row.work.clone();
    let note = row.note();
    if note.state != NoteState::Open {
        return Err(Refusal::new(409, "this note is resolved"));
    }
    let mut notes = if ask.linked {
        linked(env, &work_id, &note).await?
    } else {
        vec![note]
    };
    for n in &mut notes {
        n.words.clone_from(&words);
    }
    let write = Write {
        statements: notes
            .iter()
            .map(|n| {
                Statement::new(
                    "UPDATE notes SET words = ?2 WHERE id = ?1",
                    [n.id.as_str().into(), words.as_str().into()],
                )
            })
            .collect(),
        event: Some(Event::work(WorkChange::Edited {
            notes: notes.clone(),
        })),
        wake: None,
        derive: Derive::Review,
    };
    room::write(env, &work_id, &write).await?;
    Ok(Response::from_json(&json!({ "notes": notes }))?)
}

/// The open notes of work `work` linked with `note`: its group, made from the same first note.
async fn linked(env: &Env, work: &str, note: &Note) -> Result<Vec<Note>, Refusal> {
    let group = note.link.clone().unwrap_or_else(|| note.id.clone());
    let db = env.d1("DB")?;
    let rows: Vec<NoteRow> = db
        .prepare(format!(
            "SELECT {NOTE_COLUMNS} FROM notes WHERE work = ?1 AND state = 'open' AND (id = ?2 OR link = ?2) ORDER BY at, rowid"
        ))
        .bind(&[work.into(), group.as_str().into()])?
        .all()
        .await?
        .results()?;
    Ok(rows.into_iter().map(NoteRow::note).collect())
}

/// The words a person gave a note, trimmed: refused when empty or too long.
fn said(words: &str) -> Result<&str, Refusal> {
    let words = words.trim();
    if words.is_empty() || words.chars().count() > WORDS_MAX {
        return Err(Refusal::new(
            400,
            format!("say what should change, in at most {WORDS_MAX} characters"),
        ));
    }
    Ok(words)
}

/// Note `id` and who asks to change it (`doing` it), once they may: they read its work, and
/// have write access to its repository.
async fn settler(
    req: &Request,
    env: &Env,
    config: &Config,
    id: &str,
    doing: &str,
) -> Result<(access::Person, NoteRow), Refusal> {
    let person = access::speaker(req, env, config, doing).await?;
    let db = env.d1("DB")?;
    let row: Option<NoteRow> = db
        .prepare(format!("SELECT {NOTE_COLUMNS} FROM notes WHERE id = ?1"))
        .bind(&[id.into()])?
        .first(None)
        .await?;
    let row = row.ok_or_else(not_found)?;
    #[derive(serde::Deserialize)]
    struct WorkRow {
        repo: String,
        repository: String,
    }
    let work: WorkRow = db
        .prepare("SELECT repo, repository FROM works WHERE id = ?1")
        .bind(&[row.work.as_str().into()])?
        .first(None)
        .await?
        .ok_or_else(not_found)?;
    let viewer = Viewer::Person(&person);
    let read = Action::Read {
        work: Some(&row.work),
    };
    access::can(env, config, viewer, read, &work.repo)
        .await
        .map_err(Refusal::hidden)?;
    access::can(env, config, viewer, Action::Resolve, &work.repository).await?;
    Ok((person, row))
}

/// Writes a note's change with the work's next event, which goes to the open pages, and derives
/// the review again.
async fn changed(
    env: &Env,
    work: &str,
    statements: Vec<Statement>,
    note: &Note,
) -> Result<(), Refusal> {
    let write = Write {
        statements,
        event: Some(Event::work(WorkChange::Note { note: note.clone() })),
        wake: None,
        derive: Derive::Review,
    };
    room::write(env, work, &write).await?;
    Ok(())
}

/// The `also` column of a note on the pictures `also`: a JSON array, or none for a note on one
/// picture.
pub(crate) fn also_column(also: &[String]) -> Option<String> {
    (!also.is_empty()).then(|| serde_json::Value::from(also).to_string())
}
