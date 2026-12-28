//! A film that varies by itself: one that would ask for a person's look, though the base commit
//! already shows the same when it is filmed another time. The evidence is the film the base
//! branch's own CI saved of that very commit, which the action hands a leg; nothing is filmed
//! for it. It speaks only for what it shows: the whole film of the change has to look like it,
//! and the base's two films have to differ at every place and moment the change does
//! ([`Item::varies_by_itself`]). Whatever is missing, older or unclear leaves the film to a
//! person.
//!
//! One saved film cannot tell chance from a change that settles a page on one of the two looks
//! it already had: such a film goes to the agent too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail, ensure};
use fearlezz_proof::look::{Change, FILM, Films, Item, Look, Varies};
use fearlezz_proof::media::{Marks, Timing};
use fearlezz_proof::{Proof, Ran};

use crate::action::Workflow;
use crate::files::sha256_hex;
use crate::media::{self, Verdict};

/// The variable the action names the base's proof in, a folder with its `proof.json` and the
/// films of the leg's checks. Not an option, since an older Fearlezz the action may run would refuse
/// one it does not know.
const DIR: &str = "FEARLEZZ_BASE_PROOF";

/// How long a run may take in all to compare its films with the base branch's. A leg's time limit
/// counts its checks and 15 minutes beside them, which its own looks need too, and a film where
/// something never rests can take many minutes: it goes to a person instead of ending the leg.
const BUDGET: Duration = Duration::from_mins(5);

/// The proof of the base branch, with the films it saved, for a run of this repository on a
/// platform. Read as the run starts, before any check of the change runs.
pub(crate) struct Saved {
    dir: PathBuf,
    /// What it says, or why it cannot be read.
    proof: Result<Proof>,
    /// The SHA-256 of each film in it, by its path there: what lies at that path later is
    /// evidence only while it is the same file.
    films: BTreeMap<String, String>,
    repository: Option<String>,
    /// The address of this repository's runs, without the number.
    runs: Option<String>,
    platform: Option<String>,
    /// What is left of [`BUDGET`].
    left: Mutex<Duration>,
}

impl Saved {
    /// The one the action handed to this run, when it proves a pull request on `platform`.
    pub(crate) fn of(workflow: &Workflow, platform: Option<String>) -> Option<Saved> {
        workflow.pull()?;
        let dir = std::env::var_os(DIR).filter(|d| !d.is_empty())?;
        Some(Saved::in_dir(dir.into(), workflow, platform))
    }

    /// The one in `dir`, for a run on `platform`.
    pub(crate) fn in_dir(dir: PathBuf, workflow: &Workflow, platform: Option<String>) -> Saved {
        let proof = read(&dir);
        let films = proof
            .iter()
            .flat_map(|p| &p.looks)
            .flat_map(|l| &l.items)
            .filter(|i| i.kind == FILM)
            .filter_map(|i| i.after.as_ref())
            .filter_map(|rel| Some((rel.clone(), print(&within(&dir, rel).ok()?).ok()?)))
            .collect();
        let runs = workflow.run_url.as_deref();
        Saved {
            dir,
            proof,
            films,
            repository: workflow.repository.clone(),
            runs: runs.and_then(|url| Some(url.rsplit_once('/')?.0.to_string())),
            platform,
            left: Mutex::new(BUDGET),
        }
    }

    /// The id of the run whose proof holds films of `check` that a leg may compare with, judged
    /// as [`Saved::tell`] judges it, so the plan sends no leg after films it would refuse.
    /// `key` is of the check's inputs on the base commit.
    pub(crate) fn run_with_films(&self, check: &str, base: &str, key: &str) -> Option<String> {
        let (run, look) = self.films(check, base, key).ok()?;
        let films = look.items.iter().any(|i| i.kind == FILM && !i.flaky);
        films.then(|| run.to_string())
    }

    /// Says of each film in `look` that would ask for a person's look whether it varies by
    /// itself, and in one line what that was compared with and how long it took. `key` is of
    /// the check's inputs on the base commit.
    pub(crate) fn tell(&self, look: &mut Look, key: &str) {
        let check = look.check.clone();
        let dir = look.dir.clone();
        let base = look.base_commit.clone();
        let mut asking: Vec<&mut Item> = look.items.iter_mut().filter(|i| may_vary(i)).collect();
        if asking.is_empty() {
            return;
        }
        let films = fearlezz_proof::plural(asking.len(), "film");
        let (run, saved) = match self.films(&check, &base, key) {
            Ok(found) => found,
            Err(why) => {
                println!(
                    "look {check}: no film of the base branch to compare {films} with: {why:#}"
                );
                return;
            }
        };
        let started = Instant::now();
        let mut left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        let until = started + *left;
        let mut compared = 0;
        for some in asking.chunks_mut(crate::look::at_once()) {
            let told: Vec<_> = std::thread::scope(|s| {
                let told: Vec<_> = some
                    .iter()
                    .map(|item| s.spawn(|| self.varies(item, &dir, (saved, run), &base, until)))
                    .collect();
                told.into_iter()
                    .map(std::thread::ScopedJoinHandle::join)
                    .collect()
            });
            for (item, told) in some.iter_mut().zip(told) {
                let told = told.unwrap_or_else(|panic| {
                    Err(anyhow::anyhow!(
                        "comparing it crashed: {}",
                        crate::panic_text(&*panic)
                    ))
                });
                match told {
                    Ok(evidence) => {
                        item.varies = evidence;
                        compared += 1;
                    }
                    Err(why) => {
                        println!("look {check}: {} is left to a person: {why:#}", item.name);
                    }
                }
            }
        }
        *left = left.saturating_sub(started.elapsed());
        if compared > 0 {
            println!(
                "look {check}: {} compared with the film of the base branch in {:.1} s",
                fearlezz_proof::plural(compared, "film"),
                started.elapsed().as_secs_f64()
            );
        }
    }

    /// The run that saved the pictures of `check`, and those pictures, when they are surely of
    /// the same commit, inputs and platform, and the check passed and really ran there.
    fn films(&self, check: &str, base: &str, key: &str) -> Result<(u64, &Look)> {
        let Proof {
            repository,
            pull,
            leg,
            head,
            run_url,
            checks,
            looks,
            ..
        } = match &self.proof {
            Ok(proof) => proof,
            Err(why) => bail!("{why:#}"),
        };
        ensure!(
            pull.is_none() && leg.is_none(),
            "its proof is not one of the whole base branch"
        );
        ensure!(
            repository.is_some() && *repository == self.repository,
            "its proof is of another repository"
        );
        ensure!(head == base, "its proof is of another commit");
        let run = run_url.as_deref().context("its proof names no run")?;
        let (runs, run) = run.rsplit_once('/').unwrap_or_default();
        ensure!(
            self.runs.as_deref() == Some(runs) && run.bytes().all(|b| b.is_ascii_digit()),
            "its run is not one of this repository"
        );
        let run = run.parse().context("its run has no number")?;
        // A look names no platform, and one that recorded nothing leaves none, so the pictures
        // are surely this platform's only when the check ran on no other.
        let mut ran = checks.iter().filter(|c| c.id == check);
        let (Some(ran), None) = (ran.next(), ran.next()) else {
            bail!("the check did not run there on one platform alone");
        };
        ensure!(
            ran.platform == self.platform,
            "the check ran there on another platform"
        );
        ensure!(
            ran.key.as_deref() == Some(key),
            "the check read other inputs there"
        );
        ensure!(
            ran.outcome == Ran::Passed && !ran.unstable && ran.reused.is_none(),
            "the check did not itself run and pass there"
        );
        let mut looks = looks.iter().filter(|l| l.check == check);
        let (Some(look), None) = (looks.next(), looks.next()) else {
            bail!("the check did not leave one set of pictures there");
        };
        Ok((run, look))
    }

    /// Where the base's film of this run and the one it saved differ, when the saved one shows
    /// what the film `item` of the change shows and that explains each of its changes. The files
    /// of `item` are in `dir`; `saved` is what run `run` kept. An error once it is `until`.
    fn varies(
        &self,
        item: &Item,
        dir: &Path,
        (saved, run): (&Look, u64),
        base: &str,
        until: Instant,
    ) -> Result<Option<Varies>> {
        ensure!(Instant::now() < until, media::OVER);
        let mut named = saved.items.iter().filter(|i| i.name == item.name);
        let (Some(film), None) = (named.next(), named.next()) else {
            bail!("it is not named there once");
        };
        ensure!(film.kind == FILM && !film.flaky, "it is no film there");
        // The comparison takes a film without marks as one that says nothing; here it is unclear.
        ensure!(
            anchors(film.marks.as_ref()) == anchors(item.before_marks.as_ref())
                && anchors(film.marks.as_ref()) == anchors(item.marks.as_ref()),
            "its marks are other ones there"
        );
        let rel = film.after.as_deref().context("it was not taken there")?;
        let file = Exact {
            path: within(&self.dir, rel)?,
            print: self
                .films
                .get(rel)
                .context("it was not there when this run started")?
                .clone(),
        };
        file.ensure("the film the base branch saved")?;
        let (Some(before), Some(after)) = (&item.before, &item.after) else {
            bail!("one side of it is missing here");
        };
        let (before, after) = (Exact::now(dir.join(before))?, Exact::now(dir.join(after))?);
        let (mut saved_film, mut after_film) =
            media::decode_both_until(&file.path, &after.path, Some(until))?;
        saved_film.cut.marks = film.marks.clone().unwrap_or_default();
        after_film.cut.marks = item.marks.clone().unwrap_or_default();
        let shows = media::compare(&saved_film, &after_film)?;
        if shows.verdict == Verdict::Changed {
            return Ok(None);
        }
        let mut before_film = media::decode_until(&before.path, Some(until))?;
        before_film.cut.marks = item.before_marks.clone().unwrap_or_default();
        let differs = media::compare(&before_film, &saved_film)?;
        let told = Item {
            varies: Some(Varies {
                run,
                commit: base.to_string(),
                films: Films {
                    saved: file.print.clone(),
                    before: before.print.clone(),
                    after: after.print.clone(),
                },
                shows,
                differs,
            }),
            ..item.clone()
        };
        if !told.varies_by_itself() {
            return Ok(None);
        }
        // All three comparisons are of exactly these three files, also the one the look made.
        ensure!(
            item.comparison == Some(media::compare(&before_film, &after_film)?),
            "what changed was found in other files"
        );
        file.ensure("the film the base branch saved")?;
        before.ensure("the film of the base commit")?;
        after.ensure("the film of the change")?;
        Ok(told.varies)
    }
}

/// A file by what is in it, for as long as it is read.
struct Exact {
    path: PathBuf,
    print: String,
}

impl Exact {
    /// The file at `path` as it is now.
    fn now(path: PathBuf) -> Result<Exact> {
        let print = print(&path)?;
        Ok(Exact { path, print })
    }

    /// Fails when another file lies there now than `what`.
    fn ensure(&self, what: &str) -> Result<()> {
        ensure!(
            print(&self.path)? == self.print,
            "what lies there now is not {what}"
        );
        Ok(())
    }
}

/// The SHA-256 of the file at `path`.
fn print(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(sha256_hex(bytes))
}

/// The proof in `dir`.
fn read(dir: &Path) -> Result<Proof> {
    let path = dir.join("proof.json");
    ensure!(path.is_file(), "its proof is not there");
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_slice(&bytes).context("its proof cannot be read")
}

/// Whether a film may turn out to vary by itself: it asks for a look only for what it shows.
fn may_vary(item: &Item) -> bool {
    item.kind == FILM
        && item.change == Change::Changed
        && item.to_look_at()
        && item
            .comparison
            .as_ref()
            .is_some_and(|c| !c.marks_changed && c.size_before == c.size_after && c.within_budget())
}

/// What a check said happened in a film, by name and in order, without when. A free span is left
/// out: a film may have more or fewer of them each time.
fn anchors(marks: Option<&Marks>) -> Vec<(&str, bool)> {
    let Some(marks) = marks else {
        return Vec::new();
    };
    let spans = marks.spans.iter().filter(|s| s.timing == Timing::Same);
    let marks = marks.marks.iter().map(|m| (m.name.as_str(), false));
    marks
        .chain(spans.map(|s| (s.name.as_str(), true)))
        .collect()
}

/// The file a proof names `rel` in its bundle `dir`, never one outside it, by a link either.
fn within(dir: &Path, rel: &str) -> Result<PathBuf> {
    let dir = dir.canonicalize()?;
    let file = dir.join(rel);
    let file = file
        .canonicalize()
        .with_context(|| format!("{} is not there", file.display()))?;
    ensure!(
        file.starts_with(&dir) && file.is_file(),
        "{rel} is no file of its proof"
    );
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A film of another change can have the same size, length and states, so what the look
    /// found counts only for the very files it is told of.
    #[test]
    fn what_a_look_found_in_other_files_is_never_explained() {
        let films = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/compare");
        let dir = tempfile::tempdir().unwrap();
        let (b, a) = (films.join("base.webm"), films.join("now.webm"));
        for (from, to) in [(&b, "before"), (&a, "after"), (&a, "saved")] {
            std::fs::copy(from, dir.path().join(to)).unwrap();
        }
        let (before, after) = media::decode_both(&b, &a).unwrap();
        let found = media::compare(&before, &after).unwrap();
        assert_eq!(found.verdict, Verdict::Changed);
        let item: Item = serde_json::from_value(serde_json::json!({
            "name": "home.webm", "kind": "film", "change": "changed", "summary": "",
            "before": "before", "after": "after", "comparison": found,
        }))
        .unwrap();
        assert_eq!(item.change, Change::Changed);
        let look: Look = serde_json::from_value(serde_json::json!({
            "check": "screens", "base_commit": "", "base_result": "",
            "items": [{
                "name": "home.webm", "kind": "film", "change": "new", "summary": "",
                "before": null, "after": "saved", "comparison": null,
            }],
        }))
        .unwrap();
        let saved = Saved {
            dir: dir.path().to_path_buf(),
            proof: Err(anyhow::anyhow!("not asked here")),
            films: BTreeMap::from([("saved".to_string(), print(&a).unwrap())]),
            repository: None,
            runs: None,
            platform: None,
            left: Mutex::new(BUDGET),
        };
        let until = |s| Instant::now() + Duration::from_secs(s);
        let told = |item: &Item| saved.varies(item, dir.path(), (&look, 41), "b", until(600));
        assert!(told(&item).unwrap().is_some(), "of these files it is");
        let mut other = item.clone();
        other.comparison.as_mut().unwrap().moments[0].px += 1;
        let why = told(&other).unwrap_err().to_string();
        assert_eq!(why, "what changed was found in other files");
    }

    /// Every check of a run takes from the same time. Once it is over a film is a person's to look
    /// at, and nothing of it is read any more, however many there are.
    #[test]
    fn a_run_compares_its_films_only_while_it_has_time() {
        let films = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/compare");
        let dir = tempfile::tempdir().unwrap();
        let (b, a) = (films.join("base.webm"), films.join("now.webm"));
        for (from, to) in [(&b, "before"), (&a, "after"), (&a, "saved")] {
            std::fs::copy(from, dir.path().join(to)).unwrap();
        }
        let (before, after) = media::decode_both(&b, &a).unwrap();
        let found = media::compare(&before, &after).unwrap();
        let look = |item: serde_json::Value| -> Look {
            let mut look: Look = serde_json::from_value(serde_json::json!({
                "check": "screens", "base_commit": "b", "base_result": "", "items": [item],
            }))
            .unwrap();
            look.dir = dir.path().to_path_buf();
            look
        };
        let changed = look(serde_json::json!({
            "name": "home.webm", "kind": "film", "change": "changed", "summary": "",
            "before": "before", "after": "after", "comparison": found,
        }));
        let mains = look(serde_json::json!({
            "name": "home.webm", "kind": "film", "change": "new", "summary": "",
            "before": null, "after": "saved", "comparison": null,
        }));
        let proof: Proof = serde_json::from_value(serde_json::json!({
            "schema": 1, "repository": "acme/widget", "commit": "b", "head": "b", "base": "main",
            "run_url": "https://github.com/acme/widget/actions/runs/41",
            "checks": [{
                "id": "screens", "key": "k", "run": "", "stage": "look", "outcome": "passed",
                "seconds": 1.0,
            }],
            "weakened": [], "looks": [mains],
        }))
        .unwrap();
        let saved = Saved {
            dir: dir.path().to_path_buf(),
            proof: Ok(proof),
            films: BTreeMap::from([("saved".to_string(), print(&a).unwrap())]),
            repository: Some("acme/widget".to_string()),
            runs: Some("https://github.com/acme/widget/actions/runs".to_string()),
            platform: None,
            left: Mutex::new(BUDGET),
        };
        let left = || *saved.left.lock().unwrap();

        for _ in 0..2 {
            let (had, mut one) = (left(), changed.clone());
            saved.tell(&mut one, "k");
            assert!(one.items[0].varies.is_some(), "in time it is compared");
            assert!(left() < had, "what one check took the next has not");
        }

        *saved.left.lock().unwrap() = Duration::ZERO;
        let mut late = changed.clone();
        saved.tell(&mut late, "k");
        assert!(late.items[0].varies.is_none(), "a person looks at it");
        // Its files are not there, which only reading one would tell.
        std::fs::remove_file(dir.path().join("after")).unwrap();
        let look = &saved.proof.as_ref().unwrap().looks[0];
        let why = saved
            .varies(
                &changed.items[0],
                dir.path(),
                (look, 41),
                "b",
                Instant::now(),
            )
            .unwrap_err();
        assert_eq!(why.to_string(), media::OVER);
    }
}
