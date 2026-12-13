//! What an effort's page shows of the works its sessions are on: for each repository and branch
//! a session names, when the host holds a work there and the person may read it, its pull
//! request, its newest proof run, how many runs it had, and its pictures with the newest look a
//! person gave. The space knows only sessions; this is read beside it, from the host's database.

use std::collections::{BTreeMap, BTreeSet};

use fearlezz_proof::look::Look;
use fearlezz_track::{Detail, Row, Session};
use serde::{Deserialize, Serialize};
use worker::Env;

use crate::access::{self, Action, Person, Viewer};
use crate::{Config, Refusal, files, work};

/// How many pictures an effort's page shows small, at most, per work.
const THUMBS: usize = 4;

/// One work a session of the effort is on.
#[derive(Serialize)]
pub(crate) struct Worked {
    /// Its repository as GitHub spells it.
    repository: String,
    /// Its branch.
    branch: String,
    /// Its page on the host.
    page: String,
    /// Its pull request, when a run named one.
    pull: Option<Pull>,
    /// Its newest run.
    run: Option<Run>,
    /// How many runs it had.
    runs: u32,
    /// The pictures of its newest run, when it took any.
    pictures: Option<Pictures>,
}

/// A work's pull request.
#[derive(Serialize)]
struct Pull {
    number: u64,
    title: Option<String>,
    url: Option<String>,
    /// Whether it is still open: not once it merged or closed, or its branch went.
    open: bool,
}

/// A work's newest run.
#[derive(Serialize)]
struct Run {
    /// `passed`, `failed`, `running` or `cancelled`.
    state: &'static str,
    /// Its checks.
    checks: u32,
    /// Its checks that failed.
    failed: u32,
    /// When it opened, in milliseconds since the epoch.
    at: i64,
    /// How long it took, in milliseconds, once it is done.
    took: Option<i64>,
}

/// The pictures of a work's newest run.
#[derive(Serialize)]
struct Pictures {
    /// Its stills and films.
    count: u32,
    /// The run's folder on the files origin under a fresh grant, which `thumbs` are paths in;
    /// none when there is nothing to show small.
    files: Option<String>,
    /// A few of its stills, changed and new ones first, as paths in the run's proof bundle.
    thumbs: Vec<String>,
    /// The newest look a person gave a picture of the work.
    looked: Option<Looked>,
}

/// Who said a picture looks right, and when.
#[derive(Serialize)]
struct Looked {
    by: String,
    /// In milliseconds since the epoch.
    at: i64,
}

/// What one work is read from.
#[derive(Deserialize)]
struct Found {
    repository: String,
    branch: String,
    pull: Option<f64>,
    pull_title: Option<String>,
    pull_url: Option<String>,
    closed: f64,
    run: Option<String>,
    run_state: Option<String>,
    opened: Option<f64>,
    touched: Option<f64>,
    checks: f64,
    failed: f64,
    runs: f64,
    looked_by: Option<String>,
    looked_at: Option<f64>,
}

/// The works `detail`'s sessions (its own and its parts') are on that `person` may read, each
/// once, in the order the sessions first name them.
pub(crate) async fn works(
    env: &Env,
    config: &Config,
    person: &Person,
    detail: &Detail,
) -> Result<Vec<Worked>, Refusal> {
    let mut places = Vec::new();
    let mut seen = BTreeSet::new();
    each_session(&detail.row, &mut |session| {
        if let Some(place) = place(session)
            && seen.insert(place.clone())
        {
            places.push(place);
        }
    });
    let db = env.d1("DB")?;
    let mut reads: BTreeMap<String, bool> = BTreeMap::new();
    let mut worked = Vec::new();
    for (repo, branch) in places {
        let sql = format!(
            "SELECT w.repository, w.branch, w.pull, w.pull_title, w.pull_url, {}, \
             r.id AS run, r.state AS run_state, r.opened, r.touched, \
             (SELECT COUNT(*) FROM checks c WHERE c.run = r.id) AS checks, \
             (SELECT COUNT(*) FROM checks c WHERE c.run = r.id AND json_extract(c.entry, '$.outcome') = 'failed') AS failed, \
             (SELECT COUNT(*) FROM runs WHERE work = w.id) AS runs, \
             (SELECT login FROM verdicts v WHERE v.work = w.id ORDER BY at DESC LIMIT 1) AS looked_by, \
             (SELECT MAX(at) FROM verdicts v WHERE v.work = w.id) AS looked_at \
             FROM works w \
             LEFT JOIN runs r ON r.id = (SELECT id FROM runs WHERE work = w.id ORDER BY opened DESC, rowid DESC LIMIT 1) \
             WHERE w.repo = ?1 AND w.branch = ?2",
            work::closed_column("w")
        );
        let found: Option<Found> = db
            .prepare(&sql)
            .bind(&[repo.as_str().into(), branch.as_str().into()])?
            .first(None)
            .await?;
        let Some(found) = found else {
            continue;
        };
        if !reads.contains_key(&repo) {
            let read = Action::Read { work: None };
            let may = access::can(env, config, Viewer::Person(person), read, &repo)
                .await
                .is_ok();
            reads.insert(repo.clone(), may);
        }
        if reads.get(&repo) != Some(&true) {
            continue;
        }
        let pictures = match &found.run {
            Some(run) => pictures(env, config, &repo, run, &found).await?,
            None => None,
        };
        worked.push(worked_of(found, pictures));
    }
    Ok(worked)
}

/// The facts of one work, read as `found`, with its newest run's `pictures`.
fn worked_of(found: Found, pictures: Option<Pictures>) -> Worked {
    let pull = found.pull.map(|number| Pull {
        number: number as u64,
        title: found.pull_title.clone(),
        url: found.pull_url.clone(),
        open: found.closed == 0.0,
    });
    let run = found.run_state.as_deref().map(|state| {
        let done = state == "done";
        Run {
            state: match state {
                "done" if found.failed > 0.0 => "failed",
                "done" => "passed",
                "cancelled" => "cancelled",
                _ => "running",
            },
            checks: found.checks as u32,
            failed: found.failed as u32,
            at: (found.opened.unwrap_or_default() * 1000.0) as i64,
            took: done.then(|| {
                ((found.touched.unwrap_or_default() - found.opened.unwrap_or_default()) * 1000.0)
                    as i64
            }),
        }
    });
    Worked {
        page: work::page_path(
            &found.repository,
            &found.branch,
            found.pull.map(|p| p as u64),
        ),
        repository: found.repository,
        branch: found.branch,
        pull,
        run,
        runs: found.runs as u32,
        pictures,
    }
}

/// The pictures of `run` of `repo`: how many, a few to show small under a fresh grant, and the
/// newest look a person gave the work's pictures. None when the run took no stills or films.
async fn pictures(
    env: &Env,
    config: &Config,
    repo: &str,
    run: &str,
    found: &Found,
) -> Result<Option<Pictures>, Refusal> {
    #[derive(Deserialize)]
    struct Looks {
        look: String,
    }
    let looks: Vec<Looks> = env
        .d1("DB")?
        .prepare("SELECT look FROM checks WHERE run = ?1 AND look IS NOT NULL ORDER BY position")
        .bind(&[run.into()])?
        .all()
        .await?
        .results()?;
    let items: Vec<_> = looks
        .iter()
        .filter_map(|l| work::read::<Look>(&l.look).ok())
        .flat_map(|l| l.items)
        .filter(|i| i.kind == "still" || i.kind == "film")
        .collect();
    if items.is_empty() {
        return Ok(None);
    }
    let mut stills: Vec<_> = items
        .iter()
        .filter(|i| i.kind == "still" && i.after.is_some())
        .collect();
    // Changed and new ones first, as those are what a person looks at.
    stills.sort_by_key(|i| i.change);
    let thumbs: Vec<String> = stills
        .iter()
        .take(THUMBS)
        .filter_map(|i| i.after.clone())
        .collect();
    let files = if thumbs.is_empty() {
        None
    } else {
        Some(files::grant(config, repo, run).await?.files)
    };
    Ok(Some(Pictures {
        count: items.len() as u32,
        files,
        thumbs,
        looked: found.looked_by.clone().map(|by| Looked {
            by,
            at: (found.looked_at.unwrap_or_default() * 1000.0) as i64,
        }),
    }))
}

/// Calls `f` on every session of `row` and its parts.
fn each_session(row: &Row, f: &mut impl FnMut(&Session)) {
    for member in &row.sessions {
        f(&member.session);
    }
    for part in &row.parts {
        each_session(part, f);
    }
}

/// Where a session works, as the host keys a work.
fn place(session: &Session) -> Option<(String, String)> {
    super::place(session)
}
