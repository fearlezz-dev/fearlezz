//! Telling people that a work started to wait for them, in the browsers they turned
//! notifications on in (`push.rs` sends one; this decides who gets which).
//!
//! What a work asks is what the overview shows (`repository::Owned::asks`). The work's room
//! tells it on its alarm, after every write that can move its review and whenever it observes
//! the work, so the sweep repairs one that failed. A room's alarm runs one at a time, so nobody
//! is told twice.
//!
//! - **Whom.** Each ask goes to the pull request's author when they may do what it asks and
//!   have a browser to tell, else to everyone who may and has. An author who turned the kind off
//!   hands it to nobody: they can act, and see it on the overview. Who may is GitHub's word, asked
//!   as the app: browsers are matched to them by user id, the author by the login GitHub last
//!   gave for the pull request.
//! - **Once.** A person has one notification per work, however many pictures wait or pushes
//!   follow. It goes once nothing of the work waits for them any more; when the work waits
//!   again after that, that is a new one. When what waits changes on the way (a look became a
//!   merge) the one shown is replaced, without a sound.
//! - **Quiet.** A kind the person turned off never notifies.
//! - **Heard.** Someone no browser of whom took the push counts as not told. It is sent again,
//!   each time after as long as the ask has waited (`again`); when their browsers turned out to
//!   be gone, whom to tell is settled anew at once. A close that fails is not sent again: the
//!   notification then stays until they open it.

use std::collections::{BTreeMap, BTreeSet};

use fearlezz_proof::events::Listed;
use fearlezz_proof::review::{Ask, AskKind};
use futures_util::future::join_all;
use serde::Deserialize;
use worker::{D1Database, Env};

use crate::push::{self, Message, Pusher, Sent, Subscription, Urgency};
use crate::repository::{self, Owned};
use crate::work::Statement;
use crate::{Config, admin, now};

/// How soon and how late a push nobody took is sent again, in seconds.
const SOONEST: f64 = 30.0;
const LATEST: f64 = 3600.0;

/// What changed for one person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    /// The work waits for them, for this.
    Show(AskKind),
    /// Nothing of it does any more.
    Close,
}

/// Someone who may be told, with what they may do.
struct Reachable {
    id: u64,
    login: String,
    role: fearlezz_proof::review::Role,
    quiet: BTreeSet<AskKind>,
}

/// Keeps what work `work` asks now and since when, and tells the people it started or stopped
/// waiting for. Answers when to call it again for those no browser of whom took it (seconds since
/// the epoch). Only the work's room calls it, on its alarm.
pub(crate) async fn tell(env: &Env, config: &Config, work: &str) -> worker::Result<Option<f64>> {
    let db = env.d1("DB")?;
    let Some(Owned {
        listed,
        author,
        asks,
        ..
    }) = repository::one(&db, work).await?
    else {
        return Ok(None);
    };
    keep(&db, work, &asks).await?;
    let told = told(&db, work).await?;
    if asks.is_empty() && told.is_empty() {
        return Ok(None);
    }
    let Some(pusher) = Pusher::of(config).await? else {
        return Ok(None);
    };
    let people = if asks.is_empty() {
        Vec::new()
    } else {
        reachable(env, config, &db, &listed.work.repository).await?
    };
    let changes = changes(&told, &wanted(&asks, author.as_deref(), &people));
    if changes.is_empty() {
        return Ok(None);
    }
    let ids: Vec<u64> = changes.iter().map(|(id, _)| *id).collect();
    let browsers = push::browsers_of(&db, &ids).await?;
    // Kept before it is sent: a send that never ends leaves one person untold, not one told
    // again on every alarm.
    note(&db, work, &changes).await?;
    let mut sends = Vec::new();
    for (user, change) in &changes {
        let (message, urgency, ttl) = match change {
            Change::Show(kind) => {
                let Some(ask) = asks.iter().find(|a| a.kind == *kind) else {
                    continue;
                };
                let alert = !told.contains_key(user);
                (
                    saying(work, &listed, ask, alert),
                    Urgency::High,
                    push::ASK_TTL,
                )
            }
            Change::Close => (
                Message::Close { tag: tag(work) },
                Urgency::Low,
                push::CLOSE_TTL,
            ),
        };
        for browser in browsers.iter().filter(|b| b.user == *user) {
            if *change != Change::Close || !push::shows_every_push(&browser.subscription) {
                sends.push(send(&pusher, browser, message.clone(), urgency, ttl));
            }
        }
    }
    let mut took = BTreeSet::new();
    let mut failed = BTreeSet::new();
    for (browser, sent) in join_all(sends).await {
        match sent {
            Sent::Taken => {
                took.insert(browser.user);
            }
            Sent::Gone => push::forget(&db, &browser.id).await?,
            Sent::Failed(why) => {
                worker::console_log!("a push to {} failed: {why}", browser.id);
                failed.insert(browser.user);
            }
        }
    }
    unheard(&db, work, &told, &changes, &took, &failed).await
}

/// Takes back that those of `changes` were told whom no browser `took` a push for, so each is as
/// `told` before. Answers when to tell them again: at once when their browsers are gone, later
/// when a push `failed`.
async fn unheard(
    db: &D1Database,
    work: &str,
    told: &BTreeMap<u64, AskKind>,
    changes: &[(u64, Change)],
    took: &BTreeSet<u64>,
    failed: &BTreeSet<u64>,
) -> worker::Result<Option<f64>> {
    let unheard: Vec<(u64, AskKind)> = changes
        .iter()
        .filter_map(|(user, change)| match change {
            Change::Show(kind) if !took.contains(user) => Some((*user, *kind)),
            Change::Show(_) | Change::Close => None,
        })
        .collect();
    if unheard.is_empty() {
        return Ok(None);
    }
    // What each was told before is so again.
    let before: Vec<(u64, Change)> = unheard
        .iter()
        .map(|(user, _)| {
            let was = told.get(user).map_or(Change::Close, |k| Change::Show(*k));
            (*user, was)
        })
        .collect();
    note(db, work, &before).await?;
    let since = since(db, work).await?;
    let now = now() as f64;
    Ok(unheard
        .iter()
        .map(|(user, kind)| {
            if failed.contains(user) {
                again(since.get(kind).copied().unwrap_or(now), now)
            } else {
                now
            }
        })
        .reduce(f64::min))
}

/// When a push that failed is sent again, for an ask that waits since `since`: after as long as
/// it has waited, so each wait is about twice the one before, within `SOONEST` and `LATEST`.
fn again(since: f64, now: f64) -> f64 {
    now + (now - since).clamp(SOONEST, LATEST)
}

async fn send<'a>(
    pusher: &Pusher,
    browser: &'a push::Kept,
    message: Message,
    urgency: Urgency,
    ttl: u32,
) -> (&'a push::Kept, Sent) {
    let to: &Subscription = &browser.subscription;
    let sent = pusher.send(to, &message, urgency, ttl, now()).await;
    (browser, sent)
}

/// What each of `people` is asked first: the first of `asks`, in the order pages show them,
/// that they may do and left on, and that is not its author's to do instead, whether or not the
/// author left it on.
fn wanted(asks: &[Ask], author: Option<&str>, people: &[Reachable]) -> BTreeMap<u64, AskKind> {
    let mut wanted: BTreeMap<u64, AskKind> = BTreeMap::new();
    for ask in asks {
        let may: Vec<&Reachable> = people
            .iter()
            .filter(|p| p.role >= ask.kind.needs())
            .collect();
        let theirs = may
            .iter()
            .copied()
            .find(|p| author.is_some_and(|a| a.eq_ignore_ascii_case(&p.login)));
        let whom = theirs.map_or(may, |author| vec![author]);
        for person in whom.iter().filter(|p| !p.quiet.contains(&ask.kind)) {
            wanted
                .entry(person.id)
                .and_modify(|kind| *kind = (*kind).min(ask.kind))
                .or_insert(ask.kind);
        }
    }
    wanted
}

/// What to tell whom, from what each was `told` and what the work wants of each now.
fn changes(told: &BTreeMap<u64, AskKind>, wanted: &BTreeMap<u64, AskKind>) -> Vec<(u64, Change)> {
    let shown = wanted
        .iter()
        .filter(|(id, kind)| told.get(id) != Some(kind))
        .map(|(id, kind)| (*id, Change::Show(*kind)));
    let gone = told
        .keys()
        .filter(|id| !wanted.contains_key(id))
        .map(|id| (*id, Change::Close));
    shown.chain(gone).collect()
}

/// Keeps what the work asks now: an ask that still waits keeps since when, and one that does
/// not goes.
async fn keep(db: &D1Database, work: &str, asks: &[Ask]) -> worker::Result<()> {
    let kinds = serde_json::to_string(&asks.iter().map(|a| a.kind).collect::<Vec<_>>())?;
    let statements = [
        Statement::new(
            "DELETE FROM asks WHERE work = ?1 AND kind NOT IN (SELECT value FROM json_each(?2))",
            [work.into(), kinds.as_str().into()],
        ),
        Statement::new(
            "INSERT INTO asks (work, kind, since) SELECT ?1, value, ?3 FROM json_each(?2) WHERE true \
             ON CONFLICT (work, kind) DO NOTHING",
            [work.into(), kinds.as_str().into(), (now() as f64).into()],
        ),
    ];
    batch(db, &statements).await
}

/// Since when the work asks each kind, in seconds since the epoch.
async fn since(db: &D1Database, work: &str) -> worker::Result<BTreeMap<AskKind, f64>> {
    #[derive(Deserialize)]
    struct Since {
        kind: AskKind,
        since: f64,
    }
    Ok(db
        .prepare("SELECT kind, since FROM asks WHERE work = ?1")
        .bind(&[work.into()])?
        .all()
        .await?
        .results::<Since>()?
        .into_iter()
        .map(|s| (s.kind, s.since))
        .collect())
}

/// Whom the work's notification is shown to, and what it asks of each.
async fn told(db: &D1Database, work: &str) -> worker::Result<BTreeMap<u64, AskKind>> {
    #[derive(Deserialize)]
    struct Told {
        user_id: f64,
        kind: AskKind,
    }
    Ok(db
        .prepare("SELECT user_id, kind FROM notified WHERE work = ?1")
        .bind(&[work.into()])?
        .all()
        .await?
        .results::<Told>()?
        .into_iter()
        .map(|t| (t.user_id as u64, t.kind))
        .collect())
}

/// Notes `changes` as told.
async fn note(db: &D1Database, work: &str, changes: &[(u64, Change)]) -> worker::Result<()> {
    let statements = changes
        .iter()
        .map(|(user, change)| {
            let user = *user as f64;
            Ok(match change {
                Change::Show(kind) => Statement::new(
                    "INSERT INTO notified (work, user_id, kind) \
                     SELECT ?1, ?2, value FROM json_each(?3) WHERE true \
                     ON CONFLICT (work, user_id) DO UPDATE SET kind = excluded.kind",
                    [
                        work.into(),
                        user.into(),
                        serde_json::to_string(&[kind])?.into(),
                    ],
                ),
                Change::Close => Statement::new(
                    "DELETE FROM notified WHERE work = ?1 AND user_id = ?2",
                    [work.into(), user.into()],
                ),
            })
        })
        .collect::<worker::Result<Vec<_>>>()?;
    batch(db, &statements).await
}

async fn batch(db: &D1Database, statements: &[Statement]) -> worker::Result<()> {
    let prepared = statements
        .iter()
        .map(|s| s.prepare(db))
        .collect::<worker::Result<Vec<_>>>()?;
    for result in db.batch(prepared).await? {
        if let Some(error) = result.error() {
            return Err(worker::Error::RustError(error));
        }
    }
    Ok(())
}

/// Who with access to `repository` turned notifications on. GitHub is asked only when someone
/// did at all.
async fn reachable(
    env: &Env,
    config: &Config,
    db: &D1Database,
    repository: &str,
) -> worker::Result<Vec<Reachable>> {
    #[derive(Deserialize)]
    struct On {
        user_id: f64,
        quiet: String,
    }
    let on: BTreeMap<u64, BTreeSet<AskKind>> = db
        .prepare(
            "SELECT p.user_id, (SELECT json_group_array(kind) FROM quiet q WHERE q.user_id = p.user_id) AS quiet \
             FROM (SELECT DISTINCT user_id FROM browsers) p",
        )
        .all()
        .await?
        .results::<On>()?
        .into_iter()
        .map(|on| Ok((on.user_id as u64, serde_json::from_str(&on.quiet)?)))
        .collect::<worker::Result<_>>()?;
    if on.is_empty() {
        return Ok(Vec::new());
    }
    let people = admin::people(env, config, repository)
        .await
        .map_err(|r| worker::Error::RustError(format!("who may act: {}", r.message)))?;
    Ok(people
        .people
        .into_iter()
        .filter_map(|p| {
            let quiet = on.get(&p.id)?.clone();
            Some(Reachable {
                id: p.id,
                login: p.login,
                role: p.role,
                quiet,
            })
        })
        .collect())
}

/// The tag of the work's notification: a later one of the same work replaces it.
fn tag(work: &str) -> String {
    format!("work-{work}")
}

/// The notification of `ask`: its title what to do with which change (`Merge “Settings”?`), its
/// body where and why, and Open leading to where the person does it, a look straight into the
/// review; `alert` when nothing of the work waited for them before. A browser heads it with the host's own name, so the repository is in the body.
fn saying(work: &str, listed: &Listed, ask: &Ask, alert: bool) -> Message {
    let (title, number) = listed
        .work
        .pull
        .as_ref()
        .map_or((listed.work.branch.as_str(), 0), |p| {
            (p.title.as_str(), p.number)
        });
    let quoted = format!("“{}”", push::cut(title, push::LONGEST_TITLE - 20));
    let title = match ask.kind {
        AskKind::Merge => format!("Merge {quoted}?"),
        AskKind::Look => format!("Look at {quoted}"),
        AskKind::Accept => format!("Accept {quoted}?"),
        AskKind::Stuck => format!("{quoted} is stuck"),
        AskKind::Conflict => format!("{quoted} conflicts"),
    };
    let body = format!("{} #{number} · {}", listed.work.repository, ask.words);
    let review = if ask.kind == AskKind::Look {
        "#review"
    } else {
        ""
    };
    Message::Show {
        title: push::cut(&title, push::LONGEST_TITLE),
        body: push::cut(&body, 2 * push::LONGEST_TITLE),
        tag: tag(work),
        url: format!("{}{review}", listed.path),
        later: true,
        alert,
    }
}
