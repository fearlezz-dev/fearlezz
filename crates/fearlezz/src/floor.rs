//! The floor of a change's proof: the config of the commit where the branch left the base
//! branch. A change may add proof but never take it away, so a full run at the final stage
//! compares the change's config with that one. Proof is about behaviour, so the floor judges
//! the checks, never which files they read, but for the code a check measures the coverage of.
//!
//! Each part of the base's config is taken apart field by field, so a field someone adds does not
//! compile until they decide here whether it can weaken the proof.
#![expect(
    clippy::unneeded_field_pattern,
    reason = "with `..` a new field would be forgotten without a word"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use fearlezz_proof::floor::{Change, Name, PAST, Part, Weakening, names_diff};
use fearlezz_proof::review::Accept;

use crate::base::{Bases, plain};
use crate::config::{self, Builtin, Config, Env, Ports, Stage};
use crate::coverage::Coverage;
use crate::findings::{Level, Scope};
use crate::legs::Platform;
use crate::lints::{Exception, Lints, Tool};
use crate::names::Named as _;
use crate::state::Worktree;

/// How a branch that rightly names itself as `base`, such as a maintenance branch, is believed:
/// what `Bases::vouched` asks for.
const BASE_NOTE: &str = "  note: a maintenance branch may name itself as base: in a pull request \
                         into it, in a run on that branch itself where GitHub protects it, and in local \
                         work once the branch on its remote names itself; the pull request that first \
                         names it starts as a draft";

/// Which host is asked about a change of the host: see `Bases::proof_host`.
const HOST_NOTE: &str = "  note: a change of the proof host counts once it is merged; until then \
                         only the one the base branch names is asked, if it names one";

/// Where what a change weakens gets past the job that judges it.
pub(crate) enum Gate {
    /// Nowhere but the job: an admin merges past the required check.
    Job,
    /// The proof host took the run: an admin's accept on its page runs the job again.
    Host,
    /// The proof host took the run but could not be asked, or did not get its end, so no
    /// accept can reach it: the job is the gate, as without a host.
    Unasked,
    /// An admin accepted exactly this on the proof page.
    Accepted(Accept),
}

/// What a change takes away from the proof the base branch requires.
#[derive(Default)]
pub(crate) struct Floor {
    /// What weakened, one per part of the config, with every way it did.
    pub weakened: Vec<Weakening>,
}

impl Floor {
    /// Compares the change's config with the one on its base commit. Without a config there,
    /// there is no floor.
    pub(crate) fn read(head: &Config, wt: &Worktree, bases: &Bases) -> Result<Floor> {
        let opened = bases.at(&wt.git, &wt.base)?;
        let Some(base) = &opened.config else {
            return Ok(Floor::default());
        };
        // Asked only where a check follows its project.
        let went = if base.fanned.is_empty() {
            Went::default()
        } else {
            Went {
                root: wt.git.root.clone(),
                moved: wt.git.moved(&wt.base)?,
                stayed: base
                    .markers
                    .iter()
                    .map(|(id, marker)| {
                        let root = &wt.git.root;
                        let stayed = config::projects(root, &wt.files, marker, &head.no_proof);
                        (id.clone(), stayed)
                    })
                    .collect(),
            }
        };
        let mut weakened: Vec<Weakening> = Vec::new();
        for (part, change) in weakenings(base, head, &wt.files, &went) {
            let how = change.to_string();
            if let Some(w) = weakened.iter_mut().find(|w| w.part == part) {
                if !w.hows.contains(&how) {
                    w.hows.push(how);
                }
            } else {
                let path = part.path();
                weakened.push(Weakening {
                    was: base.part(&path),
                    now: head.part(&path),
                    part,
                    hows: vec![how],
                });
            }
        }
        Ok(Floor { weakened })
    }

    pub(crate) fn holds(&self) -> bool {
        self.weakened.is_empty()
    }

    /// Whether it holds at `gate`: nothing weakens, or an admin accepted what does.
    pub(crate) fn holds_at(&self, gate: &Gate) -> bool {
        self.holds() || matches!(gate, Gate::Accepted(_))
    }

    /// The lines a run prints: what weakens, and how it gets past `gate` or that it did.
    pub(crate) fn lines(&self, gate: &Gate) -> Vec<String> {
        let mut lines: Vec<String> = self
            .weakened
            .iter()
            .flat_map(|w| {
                w.hows
                    .iter()
                    .map(|how| format!("weakens {}: {how}", w.part.name()))
            })
            .collect();
        if !self.weakened.is_empty() {
            lines.push(match gate {
                Gate::Accepted(accept) => {
                    format!("  accepted by {} on the proof page", accept.by)
                }
                Gate::Host => "  fix: keep the proof the base branch requires; when it must \
                               change, an admin accepts it on the proof page, which runs this \
                               job again"
                    .into(),
                Gate::Job => format!("  fix: keep the proof the base branch requires; {PAST}"),
                Gate::Unasked => format!(
                    "  fix: the proof host could not be asked, so it fails as without a host: \
                     keep the proof the base branch requires; {PAST}"
                ),
            });
        }
        for (setting, note) in [("base", BASE_NOTE), ("host", HOST_NOTE)] {
            if self
                .weakened
                .iter()
                .any(|w| matches!(&w.part, Part::Setting(name) if name == setting))
            {
                lines.push(note.into());
            }
        }
        lines
    }
}

/// Where the project folders of the base's checks with `each` went.
#[derive(Default)]
struct Went {
    /// The change's worktree.
    root: PathBuf,
    /// The files that only moved, each with its path in the base.
    moved: BTreeMap<String, String>,
    /// The folders that are projects in the change by the file that marked them in the base, by the
    /// check's id.
    stayed: BTreeMap<String, Vec<String>>,
}

impl Went {
    /// Whether git shows that the project marked by the file `marked` moved from the folder `was`
    /// to `folder`: that file and one more, each unchanged at its place in the project.
    fn shows(&self, was: &str, folder: &str, marked: &str) -> bool {
        // The files at their old places in the project, by the path within it.
        let mut same = self
            .moved
            .iter()
            .filter_map(|(new, old)| Some((new, within(was, old)?)))
            .filter(|(new, file)| **new == at(folder, file))
            .map(|(_, file)| file);
        same.clone().any(|file| file == marked) && same.any(|file| file != marked)
    }

    /// Whether two files of the change hold the same bytes.
    fn alike(&self, one: &str, other: &str) -> bool {
        let read = |file: &str| std::fs::read(self.root.join(file)).ok();
        read(one).is_some_and(|bytes| read(other) == Some(bytes))
    }
}

/// Whether `check` is the copy `each` made for a project folder that, in the change, is no
/// longer a project of that check (renamed, removed, or now a member of a workspace above it):
/// the check goes with its folder. Removing `each` itself, or one folder's check while its
/// folder stays, is gone.
fn gone_with_its_folder(base: &Config, head: &Config, check: &config::Check) -> bool {
    let folder = check.command.dir.as_deref().unwrap_or(".");
    base.copied_from(check)
        .and_then(|id| head.fanned.get(id))
        .is_some_and(|now| !now.iter().any(|f| f == folder))
}

/// How `head` proves less than `base`: a check gone, running another command, at a later
/// stage, reporting or reading findings otherwise, taking fewer pictures (see
/// [`config::Pictures::weakenings`]), rules covering fewer of `files`, and new `no_proof` globs
/// or dropped negations, each as the part and how, in the order found. Which files a check
/// reads is only a speed hint, so it weakens only what its coverage counts.
fn weakenings(base: &Config, head: &Config, files: &[String], went: &Went) -> Vec<(Part, Change)> {
    let Config {
        checks,
        env,
        settings: tools,
        no_proof,
        platforms,
        // The order of the stages, which each check's own stage is compared by.
        stages: _,
        // What this run proves, not what the config says.
        scheduled: _,
        // The branch itself: `head` says both below.
        base: _,
        base_written: _,
        // What this run compares with, not what the config says.
        base_held: _,
        // Both in `Config::proof_host` below.
        host: _,
        host_off: _,
        // Each place's dry run is a check of its own.
        releases: _,
        // How the config was read.
        table: _,
        origins: _,
        fanned: _,
        // In `lost_report` below.
        shared_report: _,
        // Both in `switched_off` below, the markers in `left_out` and `left_behind` too.
        shared_off: _,
        markers: _,
    } = base;
    // A scheduled check has a floor too: its run proves the default branch on a schedule.
    let mut found: Vec<(Part, Change)> = checks
        .iter()
        .flat_map(|b| check_weakenings(base, head, b, files, went))
        .collect();
    // Checks that share a lints table would name its weakenings once each.
    let mut seen = std::collections::BTreeSet::new();
    found.retain(|w: &(Part, Change)| seen.insert(w.clone()));
    found.extend(settings(tools.weakenings(&head.settings)));
    found.extend(settings(env_weakenings(env, &head.env)));
    for b in platforms {
        let Platform {
            name,
            runs_on,
            os,
            matrix,
            // Which checks it runs, which each check's `on` says.
            default: _,
            reuse_on_push,
        } = b;
        // One that is gone is gone from each check's `on` too.
        let Some(h) = head.platforms.iter().find(|h| h.name == *name) else {
            continue;
        };
        let mut say = |how: Change| found.push((Part::Setting(format!("platform.{name}")), how));
        if h.runs_on != *runs_on || h.os != *os || h.matrix != *matrix {
            say("it runs on another machine".into());
        }
        // A push that proves a platform fresh is what catches a check whose inputs leave out a
        // file it reads.
        if h.reuse_on_push && !reuse_on_push {
            say("a push to the default branch no longer always proves it fresh".into());
        }
    }
    // `head.base` is the branch the base branch says (see `Bases::branch`), so this change is
    // compared with it whatever it writes; once merged, later ones would follow what it wrote.
    if plain(&head.base_written) != plain(&head.base) {
        found.push((
            Part::Setting("base".into()),
            Change::replaced(
                "it compares the change with another branch",
                &head.base,
                &head.base_written,
            ),
        ));
    }
    // The host shows the pictures to a person and passes on an admin's accept, so another one
    // could accept whatever a later change weakens.
    let how = match (base.proof_host(), head.proof_host()) {
        (Some(was), Some(now)) if was != now => Some(Change::replaced(
            "its proof goes to another proof host",
            was,
            now,
        )),
        (Some(was), None) => Some(format!("it turns the proof host off ({was})").into()),
        (None, Some(now)) => Some(format!("it turns a proof host on ({now})").into()),
        (Some(_), Some(_)) | (None, None) => None,
    };
    if let Some(how) = how {
        found.push((Part::Setting("host".into()), how));
    }
    for name in head.no_proof.widenings(no_proof) {
        found.push((Part::Setting("no_proof".into()), Change::Exempts(name)));
    }
    found
}

/// How `head` proves less than `base` of the base's check `b`, each as the part and how.
fn check_weakenings(
    base: &Config,
    head: &Config,
    b: &config::Check,
    files: &[String],
    went: &Went,
) -> Vec<(Part, Change)> {
    let config::Check {
        id,
        // In `command` below.
        command: _,
        stage,
        schedule,
        needs: needed,
        // How it judges what it finds, in `findings` below.
        findings: _,
        tests,
        coverage: measures,
        test_files,
        pictures,
        flaky_tests,
        generates,
        // Its rules and commit types; the settings are a part of their own.
        builtin,
        on,
        // A speed hint, but for the files coverage counts, in `coverage` below.
        inputs: _,
        // Where and when it runs, never what.
        job: _,
        light: _,
        alone: _,
    } = b;
    let mut found = Vec::new();
    let mut say = |how: Change| found.push((Part::Check(id.clone()), how));
    let Some(h) = head.checks.iter().find(|h| h.id == *id) else {
        if gone_with_its_folder(base, head, b) {
            left_behind((base, b), head, files, went)
                .or_else(|| switched_off((base, b), head, files, went))
                .or_else(|| left_out((base, b), head, files, went))
                .into_iter()
                .for_each(&mut say);
            // Its code may still be there, as part of a project above. A copy that is new for it is
            // compared with nothing else, so how its lint tables judge is compared here.
            let copies = head
                .checks
                .iter()
                .filter(|c| head.copied_from(c) == base.copied_from(b))
                .filter(|c| !base.checks.iter().any(|was| was.id == c.id));
            for copy in copies {
                // A project beside it may be another one, whose check may read more tables.
                let above = copy.command.dir.as_deref().is_none_or(|dir| {
                    let folder = b.command.dir.as_deref().unwrap_or(".");
                    Path::new(folder).starts_with(dir)
                });
                found.extend(tables(base, b, copy, above));
                let how = lost_report((base, b), (head, copy), files);
                found.extend(how.map(|how| (Part::Check(id.clone()), how)));
            }
            found.extend(lost_code((base, b), head, None, files));
            return found;
        }
        say("it is gone".into());
        return found;
    };
    command(&b.command, &h.command)
        .into_iter()
        .for_each(&mut say);
    for platform in on.iter().filter(|p| !h.on.contains(p)) {
        say(format!("it no longer runs on {platform}").into());
    }
    if h.schedule && !schedule {
        say("it runs on a schedule instead of for each change".into());
    }
    let base_stage = base.stages.name(*stage);
    if later((base, *stage), (head, h.stage)) {
        say(format!("it moves to a later stage than {base_stage}").into());
    }
    for how in findings(b, h) {
        say(how);
    }
    needs(needed, &h.needs).into_iter().for_each(&mut say);
    for how in pictures.weakenings(&h.pictures) {
        say(how);
    }
    if let Some(how) = h.flaky_tests.widened(flaky_tests, "tests") {
        say(how);
    }
    let (bg, hg) = (generates.patterns(), h.generates.patterns());
    if !bg.is_empty() && !generates.widenings(&h.generates).is_empty() {
        say(if hg.is_empty() {
            format!("it no longer checks generated files ({})", bg.join(", ")).into()
        } else {
            Change::replaced(
                "it checks fewer generated files",
                bg.join(", "),
                hg.join(", "),
            )
        });
    }
    match (tests, &h.tests) {
        (Some(_), None) => say("it no longer counts its tests".into()),
        (Some(was), Some(now)) => was.weakenings(now).into_iter().for_each(&mut say),
        (None, _) => {}
    }
    // Which files are tests decides what runs on the base commit, so any change to it
    // could hide a fix whose tests do not fail there. Naming them the first time is fine,
    // unless the check measures coverage, which never counts a test file.
    let measured = measures.is_some() && h.coverage.is_some();
    if (measured || !test_files.patterns().is_empty())
        && h.test_files.patterns() != test_files.patterns()
    {
        say("it names other test files".into());
    }
    found.extend(tables(base, b, h, true));
    found.extend(coverage((base, b), (head, h), files));
    if let (Some(Builtin::Rules(br)), Some(Builtin::Rules(hr))) = (builtin, &h.builtin) {
        found.extend(settings(br.weakenings(hr, files)));
    }
    if let (Some(Builtin::Commits(bc)), Some(Builtin::Commits(hc))) = (builtin, &h.builtin) {
        let more = bc.widened(hc);
        found.extend(more.map(|how| (Part::Setting("commits.types".into()), how)));
    }
    found
}

/// How the change turns off the base's check `b`, whose folder is no longer a project, where its
/// project went, so that it is lost and did not only go with its folder. Only when that is sure: a
/// project it surely went to has it off, or the table every copy shares now turns it off, with a
/// new project that has it off, while neither a new one nor the one that took its files in has it
/// on. It surely went to one that took its files in, to a new one inside its folder (unless that is
/// the root, which holds every folder), or to one git shows it moved to: the file that marks it and
/// one more, each unchanged at its place in the project. Any other new project may be another one,
/// which may be off, and so may a new one inside its folder, but that is named, since code split off
/// there looks the same. Where git shows it moved to one that has the check on, nothing is lost,
/// whatever else is off.
fn switched_off(
    (base, b): (&Config, &config::Check),
    head: &Config,
    files: &[String],
    went: &Went,
) -> Option<Change> {
    let id = base.copied_from(b)?;
    let (had, now) = (base.fanned.get(id)?, head.fanned.get(id)?);
    let (marked, marks) = (base.markers.get(id)?, head.markers.get(id)?);
    let was = b.command.dir.as_deref().unwrap_or(".");
    let is_on = |folder: &str| runs_in(head, id, folder);
    let is_new = |folder: &str| !had.iter().any(|f| f == folder);
    let projects = || marked_by(now, marks, files);
    let off = || projects().filter(|folder| !is_on(folder));

    let moved_to = |folder: &str| went.shows(was, folder, marked);
    // At the root every folder lies in the old one, which says nothing.
    let inside = |folder: &str| was != "." && is_new(folder) && Path::new(folder).starts_with(was);
    // What a project inside the old folder holds was taken in by none above.
    let held = |file: &str| {
        projects()
            .filter(|p| *p != "." && *p != was && Path::new(p).starts_with(was))
            .any(|p| Path::new(file).starts_with(p))
    };
    let keeps_files = files
        .iter()
        .any(|f| Path::new(f).starts_with(was) && !held(f));
    let took_in = nearest_above(projects(), was).filter(|_| keeps_files);
    if projects().any(|folder| is_on(folder) && moved_to(folder)) {
        return None;
    }
    let place = off().find(|folder| took_in == Some(*folder) || inside(folder) || moved_to(folder));
    if head.shared_off.contains(id) && !base.shared_off.contains(id) {
        // One that has the check on may be where it went.
        let kept = projects().any(|f| is_on(f) && (is_new(f) || took_in == Some(f)));
        let lost = place.is_some() || off().any(is_new) && !kept;
        return lost.then(|| "it is gone: the check every project shares is turned off".into());
    }
    place.map(|folder| {
        format!(
            "it is gone: its project is {} now, where it is turned off",
            place_of(folder)
        )
        .into()
    })
}

/// How the base's check `b`, whose folder is no longer a project, is lost because git shows its
/// project moved to where `no_proof` leaves out the file that marks it, so that it is no project
/// there. Only where the base's `no_proof` left it out too: a glob that newly does is named itself.
/// Nothing is lost while the check of a project above reads that file there, and nothing is sure
/// when a new project that has the check on has the same marking file, since that may be where it
/// went.
fn left_out(
    (base, b): (&Config, &config::Check),
    head: &Config,
    files: &[String],
    went: &Went,
) -> Option<Change> {
    let id = base.copied_from(b)?;
    let (had, now) = (base.fanned.get(id)?, head.fanned.get(id)?);
    let (marked, marks) = (base.markers.get(id)?, head.markers.get(id)?);
    let was = b.command.dir.as_deref().unwrap_or(".");
    // Git gives each file it says moved one new place.
    let (place, _) = went
        .moved
        .iter()
        .find(|(_, old)| **old == at(was, marked))?;
    let folder = match place.strip_suffix(marked.as_str())? {
        "" => ".",
        folder => folder.strip_suffix('/')?,
    };
    if !head.no_proof.is_match(place)
        || !base.no_proof.is_match(place)
        || now.iter().any(|project| project == folder)
        || !went.shows(was, folder, marked)
    {
        return None;
    }
    let read_there = marked_by(now, marks, files)
        .filter(|project| within(project, folder).is_some())
        .filter_map(|project| copy_in(head, id, project))
        .any(|above| above.reads(place));
    let elsewhere = marked_by(now, marks, files)
        .filter(|project| runs_in(head, id, project) && !had.iter().any(|f| f == project))
        .any(|project| went.alike(&at(project, marked), place));
    let place = place_of(folder);
    (!read_there && !elsewhere).then(|| {
        format!("it is gone: its project is {place} now, which no_proof leaves out").into()
    })
}

/// How the base's check `b`, whose folder no longer has a copy of it, is lost because `each` names
/// another file now: its project is still there, by the file that marked it. The nearest project
/// above that has the new file takes it in when it has the check on and was none of its projects
/// before; one that was, beside `b`, never ran this project. The root the check falls back to
/// without any project is none, unless it has the new file and `no_proof` leaves it out.
fn left_behind(
    (base, b): (&Config, &config::Check),
    head: &Config,
    files: &[String],
    went: &Went,
) -> Option<Change> {
    let id = base.copied_from(b)?;
    let (had, now) = (base.fanned.get(id)?, head.fanned.get(id)?);
    let (marked, marks) = (base.markers.get(id)?, head.markers.get(id)?);
    let was = b.command.dir.as_deref().unwrap_or(".");
    if marked == marks || !went.stayed.get(id)?.iter().any(|folder| folder == was) {
        return None;
    }
    let above = nearest_above(marked_by(now, marks, files), was);
    if above.is_some_and(|f| runs_in(head, id, f) && !had.iter().any(|had| had == f)) {
        return None;
    }
    let place = place_of(was);
    Some(
        format!(
            "it is gone: its project is still {place}, but each names {marks} now, not {marked}"
        )
        .into(),
    )
}

/// The path of `file` in the project folder `folder`.
fn at(folder: &str, file: &str) -> String {
    match folder {
        "." => file.to_owned(),
        _ => format!("{folder}/{file}"),
    }
}

/// The path within the project folder `folder` of `path`, if it lies there.
fn within<'a>(folder: &str, path: &'a str) -> Option<&'a str> {
    match folder {
        "." => Some(path),
        _ => path.strip_prefix(folder)?.strip_prefix('/'),
    }
}

/// A project folder as a sentence says where it is.
fn place_of(folder: &str) -> String {
    match folder {
        "." => "at the root".to_owned(),
        _ => format!("in {folder}"),
    }
}

/// The copy `head` has of the check `id` for `folder`, by its name, since its own table may run it
/// in another folder.
fn copy_in<'a>(head: &'a Config, id: &str, folder: &str) -> Option<&'a config::Check> {
    let copy = match folder {
        "." => id.to_owned(),
        _ => format!("{id}/{folder}"),
    };
    head.checks.iter().find(|c| c.id == copy)
}

/// Whether `head` has the copy of the check `id` for `folder`: see [`copy_in`].
fn runs_in(head: &Config, id: &str, folder: &str) -> bool {
    copy_in(head, id, folder).is_some()
}

/// The `folders` of a check with `each` that are projects by the file `marks`: without any, the
/// check falls back to the root, which is none, unless it has the file and `no_proof` leaves it out.
fn marked_by<'a>(
    folders: &'a [String],
    marks: &str,
    files: &[String],
) -> impl Iterator<Item = &'a str> {
    folders
        .iter()
        .map(String::as_str)
        .filter(move |folder| files.contains(&at(folder, marks)))
}

/// The nearest of `projects` that is `folder` or holds it.
fn nearest_above<'a>(projects: impl Iterator<Item = &'a str>, folder: &str) -> Option<&'a str> {
    projects
        .filter(|project| *project == "." || Path::new(folder).starts_with(project))
        .max_by_key(|p| Path::new(p).components().count() - usize::from(*p == "."))
}

/// How the findings report that the base's check `b`, gone with its folder, had to leave is no
/// longer asked of `copy`, a new copy of the same check. Only of one that surely follows it: the
/// table every copy shares no longer asks for the report, or the new folder took the old project
/// in or lies in it. Another one that says so itself may be a project of its own.
fn lost_report(
    (base, b): (&Config, &config::Check),
    (head, copy): (&Config, &config::Check),
    files: &[String],
) -> Option<Change> {
    if !b.always_reports() || copy.always_reports() {
        return None;
    }
    let shared = |config: &Config| {
        base.copied_from(b)
            .is_some_and(|id| config.shared_report.contains(id))
    };
    // At the root every folder lies in the old one, which says nothing.
    let follows = b.command.dir.as_deref().is_some_and(|was| {
        let now = copy.command.dir.as_deref();
        let took_in = now.is_none_or(|now| Path::new(was).starts_with(now))
            && files.iter().any(|f| Path::new(f).starts_with(was));
        took_in || now.is_some_and(|now| Path::new(now).starts_with(was))
    });
    (follows || shared(base) && !shared(head)).then(|| {
        if copy.findings.is_some() {
            "its tool may leave no findings report".into()
        } else {
            "it no longer reports findings".into()
        }
    })
}

/// How the lint tables of the head's check `h` judge its findings and its untested lines more
/// mildly than those of the base's check `b`, with the tables only `h` reads if `more` says so.
fn tables(base: &Config, b: &config::Check, h: &config::Check, more: bool) -> Vec<(Part, Change)> {
    let mut found = Vec::new();
    if let (Some(bf), Some(hf)) = (&b.findings, &h.findings) {
        for tool in bf.tools.iter().filter(|t| hf.tools.contains(t)) {
            found.extend(settings(bf.levels.weakenings(&hf.levels, *tool)));
        }
        let read = hf.tools.iter().filter(|t| more || bf.tools.contains(t));
        let read: Vec<Tool> = read.copied().collect();
        found.extend(exceptions(base, b, bf, (&hf.levels, &read)));
    }
    if let (Some(was), Some(now)) = (&b.coverage, &h.coverage) {
        let table = [Tool::Coverage];
        found.extend(settings(was.levels.weakenings(&now.levels, Tool::Coverage)));
        let now = (&now.levels, &table[..]);
        let new = was
            .levels
            .exceptions(&table, Level::Gate, now, |_, _| false);
        found.extend(new.iter().map(exception));
    }
    found
}

/// What the head's check no longer gets of what the base's `needs`.
fn needs(b: &config::Needs, h: &config::Needs) -> Vec<Change> {
    let config::Needs {
        screen,
        services,
        envtest,
        preview,
    } = b;
    let mut found = Vec::new();
    // Leaving the simulator or a Linux display moves the check to a screen CI cannot
    // record (this machine's window) or another system's runner.
    if screen.owned() && std::mem::discriminant(screen) != std::mem::discriminant(&h.screen) {
        found.push(Change::replaced(
            "it runs on another screen",
            screen.describe(),
            h.screen.describe(),
        ));
    }
    // Tests that find nothing to run against may skip themselves.
    for (needed, still, what) in [
        (*services, h.services, "the services of [env]"),
        (*envtest, h.envtest, "the envtest binaries"),
        (*preview, h.preview, "the preview"),
    ] {
        if needed && !still {
            found.push(format!("it no longer gets {what}").into());
        }
    }
    found
}

/// How the head's check runs its command `h` otherwise than the base's, `b`.
fn command(b: &config::Command, h: &config::Command) -> Vec<Change> {
    let config::Command {
        steps,
        dir,
        env,
        secrets,
        // Running out of time fails the check.
        timeout: _,
    } = b;
    let mut found = Vec::new();
    if h.steps != *steps {
        found.push("it runs another command".into());
    }
    if h.dir != *dir {
        let at = |dir: &Option<String>| dir.clone().unwrap_or_else(|| "the root".into());
        found.push(Change::replaced(
            "it runs in another folder",
            at(dir),
            at(&h.dir),
        ));
    }
    // What a check sees can change what it proves (a variable that skips the slow tests,
    // a key without which they skip themselves), so either list changing weakens it.
    for (how, was, now) in [
        ("it sees other environment variables", env, &h.env),
        ("it gets other secrets", secrets, &h.secrets),
    ] {
        found.extend(Change::names(how, names_diff(was, now)));
    }
    found
}

/// How the head's check reports findings less than the base's: not at all, read another way,
/// without a lints table's levels, only on changed lines, or at a lower level (or none) where
/// the check gives every finding one, as a secret scan's `level = "gate"` does. For the first
/// time counts too when a failing exit, which failed the check, may then pass.
fn findings(b: &config::Check, h: &config::Check) -> Vec<Change> {
    let mut found = Vec::new();
    match (&b.findings, &h.findings) {
        (Some(_), None) => found.push("it no longer reports findings".into()),
        (Some(bf), Some(hf)) => {
            let config::FindingsSpec {
                read,
                on,
                tools,
                level,
                exits,
                silent,
                // Compared per table, with the checks that share it.
                levels: _,
                // What a finding says.
                fix: _,
                // From the settings of clippy, compared as those.
                in_tests: _,
            } = bf;
            if *read != hf.read {
                found.push(Change::replaced(
                    "its findings are read another way",
                    read.name(),
                    hf.read.name(),
                ));
            }
            // Another reader brings its own of these, and is named already.
            if *read == hf.read {
                let more = hf.exits.difference(exits);
                found.extend(Change::names(
                    "its tool may end with more exit codes when it reports problems",
                    more.map(|code| Name::Added(code.to_string())).collect(),
                ));
                if !silent && hf.silent {
                    found.push("its tool may leave no findings report".into());
                }
            }
            for tool in tools.iter().filter(|t| !hf.tools.contains(t)) {
                found.push(
                    format!(
                        "its findings no longer get the levels of [lints.{}]",
                        tool.name()
                    )
                    .into(),
                );
            }
            if *on == Scope::Everywhere && hf.on == Scope::Changed {
                found.push("its findings count only on changed lines".into());
            }
            match (*level, hf.level) {
                (Some(was), Some(now)) if now < was => found.push(Change::Lowered {
                    how: "its findings level goes".into(),
                    from: was.name().into(),
                    to: now.name().into(),
                }),
                (Some(was), None) => found.push(
                    format!(
                        "its findings no longer all get one level (was {})",
                        was.name()
                    )
                    .into(),
                ),
                // Every tool can say what blocks.
                (None, Some(now)) if now < Level::Gate => found.push(
                    format!(
                        "its findings newly all get one level below gate ({})",
                        now.name()
                    )
                    .into(),
                ),
                _ => {}
            }
        }
        (None, Some(hf)) if !hf.blocks() => {
            found.extend(Change::names(
                "its command may end with a failing exit when it reports problems",
                hf.exits
                    .iter()
                    .map(|code| Name::Added(code.to_string()))
                    .collect(),
            ));
        }
        (None, _) => {}
    }
    found
}

/// The entries the lint tables `h`, read in the order named, have beyond those of the base's check
/// `check` that give findings a lower level than they could have: each rule as a part of its own,
/// but a table new to the check as one weakening of it.
fn exceptions(
    base: &Config,
    check: &config::Check,
    b: &config::FindingsSpec,
    h: (&Lints, &[Tool]),
) -> Vec<(Part, Change)> {
    let unset = b.level.unwrap_or(Level::Gate);
    let turned_on = |tool, rule: &str| base.settings.turn_on(tool, rule);
    let (new, more): (Vec<Exception>, Vec<Exception>) = b
        .levels
        .exceptions(&b.tools, unset, h, turned_on)
        .into_iter()
        .partition(|e| e.table_is_new);
    let mut found: Vec<(Part, Change)> = more.iter().map(exception).collect();
    for table in new.chunk_by(|a, b| a.tool == b.tool) {
        let Some(tool) = table.first().map(|e| e.tool.name()) else {
            continue;
        };
        let mut levels: BTreeMap<_, Vec<&str>> = BTreeMap::new();
        for e in table {
            levels.entry(e.now).or_default().push(&e.rule);
        }
        // The lowest first, each with its number, so none is left unsaid.
        let levels: Vec<String> = levels
            .iter()
            .map(|(level, rules)| {
                let named = rules.iter().take(5).copied().collect::<Vec<_>>().join(", ");
                let more = match rules.len().saturating_sub(5) {
                    0 => String::new(),
                    n => format!(" and {n} more"),
                };
                format!("{}: {named}{more}", level.name())
            })
            .collect();
        let how = format!(
            "its findings newly get levels from [lints.{tool}] that may be below their own ({})",
            levels.join("; ")
        );
        found.push((Part::Check(check.id.clone()), how.into()));
    }
    found
}

/// A lint table's entry that lowers its rule, as a part of its own.
fn exception(e: &Exception) -> (Part, Change) {
    let path = format!("lints.{}.{}", e.tool.name(), e.rule);
    (Part::Setting(path), e.how())
}

/// `src/a.rs and 2 more files`, or nothing when there is none.
pub(crate) fn some_files<'f>(mut files: impl Iterator<Item = &'f String>) -> Option<String> {
    let first = files.next()?;
    Some(match files.count() {
        0 => first.clone(),
        1 => format!("{first} and 1 more file"),
        n => format!("{first} and {n} more files"),
    })
}

/// What the head's check measures of coverage less than the base's: none at all, another
/// report, a lower target, or fewer of `files`: its inputs leave them out, or a check newly says
/// it generates them. Which files are tests and which need no proof is compared for itself.
fn coverage(
    (base, b): (&Config, &config::Check),
    (head, h): (&Config, &config::Check),
    files: &[String],
) -> Vec<(Part, Change)> {
    let part = || Part::Check(b.id.clone());
    let Some(Coverage {
        read,
        target,
        // In `tables` above.
        levels: _,
        // From every check's `generates`, by `leaves_out` below.
        generated: _,
    }) = &b.coverage
    else {
        return Vec::new();
    };
    let Some(now) = &h.coverage else {
        return vec![(part(), "it no longer measures coverage".into())];
    };
    let mut found = Vec::new();
    if read.name() != now.read.name() {
        let (is, was) = (now.read.name(), read.name());
        let how = format!("it reads its coverage as {is} instead of {was}");
        found.push((part(), how.into()));
    } else if read.report() != now.read.report() {
        let how = Change::replaced(
            "its coverage report is another one",
            read.report(),
            now.read.report(),
        );
        found.push((part(), how));
    }
    if now.target < *target {
        let (was, is) = (format!("{target}%"), format!("{}%", now.target));
        let how = Change::replaced("its coverage target is lower", was, is);
        found.push((part(), how));
    }
    found.extend(lost_code((base, b), head, Some(h), files));
    found
}

/// Whether `check` reads the whole tree but what needs no proof, as one without inputs of its own.
fn reads_all(check: &config::Check) -> bool {
    check.inputs.patterns().first().is_some_and(|p| p == "**")
}

/// Whether the coverage of `check` counts `file` when its report names it.
fn counts(check: &config::Check, file: &str) -> bool {
    check.reads(file)
        && check
            .coverage
            .as_ref()
            .is_some_and(|by| !by.leaves_out(file))
}

/// Whether `config`'s check `check` measures `file`, as far as its config tells: one that reads
/// the whole tree says nothing of what it measures, which is its folder's code, but for the
/// projects its other copies measure.
fn measures(config: &Config, check: &config::Check, file: &str) -> bool {
    let below = |dir: &str| Path::new(file).starts_with(dir);
    let its_own = || {
        check.command.dir.as_deref().is_none_or(below)
            && !config.nested_copies(check).into_iter().any(below)
    };
    counts(check, file) && (!reads_all(check) || its_own())
}

/// Whether the stage `now` of `head` comes after the stage `was` of `base`, or `head` has none of
/// its name.
fn later((base, was): (&Config, Stage), (head, now): (&Config, Stage)) -> bool {
    let was = head.stages.find(base.stages.name(was));
    was.is_none_or(|was| now > was)
}

/// Whether `copy` measures no less than `like`, a check whose code it takes over: the same way,
/// with the same to run against, as often and by the same bar. A copy that is new is compared
/// with nothing else, but for its lint tables when the check of its code went with its folder.
fn proves_as_much(
    (config, like): (&Config, &config::Check),
    (head, copy): (&Config, &config::Check),
) -> bool {
    let (Some(was), Some(now)) = (&like.coverage, &copy.coverage) else {
        return false;
    };
    let there = config::Command {
        dir: copy.command.dir.clone(),
        ..like.command.clone()
    };
    command(&there, &copy.command).is_empty()
        && needs(&like.needs, &copy.needs).is_empty()
        && now.read.name() == was.read.name()
        && now.read.report() == was.read.report()
        && now.target >= was.target
        && (like.schedule || !copy.schedule)
        && !later((config, like.stage), (head, copy.stage))
        && like.on.iter().all(|platform| copy.on.contains(platform))
}

/// Which of `files` the base's check `b` measures and `head` no longer does: neither the same
/// check `h`, if it is still there, nor another copy its `each` makes that proves as
/// much, or measured it before by a target no lower than that of `b`.
fn lost_code(
    (base, b): (&Config, &config::Check),
    head: &Config,
    h: Option<&config::Check>,
    files: &[String],
) -> Vec<(Part, Change)> {
    let Some(Coverage { read, .. }) = &b.coverage else {
        return Vec::new();
    };
    // One that first gets `each` has its copies only now.
    let copied = base
        .copied_from(b)
        .or_else(|| h.and_then(|h| head.copied_from(h)));
    // What `h` proves less than `b` is named for itself.
    let like = h.map_or((base, b), |h| (head, h));
    let copies: Vec<&config::Check> = head
        .checks
        .iter()
        .filter(|c| copied.is_some() && head.copied_from(c) == copied)
        .filter(|c| h.is_none_or(|h| h.id != c.id))
        .collect();
    // A check may measure code beside its folder, but not in a project that only now has a copy of
    // its own to run it.
    let nested = base.nested_copies(b);
    let itself = |h: &config::Check, file: &str| {
        let split_off = |dir: &&str| !nested.contains(dir) && Path::new(file).starts_with(dir);
        counts(h, file) && !(reads_all(h) && head.nested_copies(h).iter().any(split_off))
    };
    // A copy that measured the file before is compared with itself, and only its target with
    // that of the check that measured it too.
    let target = |c: &config::Check| c.coverage.as_ref().map(|by| by.target);
    let before = |c: &config::Check, file: &str| {
        let was = base.checks.iter().find(|was| was.id == c.id);
        was.is_some_and(|was| measures(base, was, file) && !was.is_test(file))
            && target(c) >= target(b)
    };
    let still = |file: &str| {
        h.is_some_and(|h| itself(h, file))
            || copies
                .iter()
                .filter(|c| measures(head, c, file) && !c.is_test(file))
                .any(|c| before(c, file) || proves_as_much(like, (head, c)))
    };
    // Named for itself, as a new glob of `no_proof`.
    let exempted = |file: &str| {
        h.is_none_or(reads_all) && head.no_proof.is_match(file) && !base.no_proof.is_match(file)
    };
    // By the check that generates them, those no check does first.
    let mut lost: BTreeMap<Option<&str>, Vec<&String>> = BTreeMap::new();
    for file in files
        .iter()
        .filter(|f| read.may_name(f) && !b.is_test(f) && !exempted(f))
        .filter(|f| measures(base, b, f) && !still(f))
    {
        let by = head.checks.iter().find(|c| c.generated(file));
        lost.entry(by.map(|c| c.id.as_str()))
            .or_default()
            .push(file);
    }
    lost.into_iter()
        .filter_map(|(by, files)| {
            let files = some_files(files.into_iter())?;
            let by = by.map_or(String::new(), |id| {
                format!(", which {id} says it generates")
            });
            let how = format!("its coverage no longer counts {files}{by}");
            Some((Part::Check(b.id.clone()), how.into()))
        })
        .collect()
}

/// Weakenings of parts of the config other than a check, each as its path and how.
fn settings(found: Vec<(String, Change)>) -> impl Iterator<Item = (Part, Change)> {
    found
        .into_iter()
        .map(|(path, how)| (Part::Setting(path), how))
}

/// How `head` makes checks run in another environment: any command, variable, cloned folder
/// or port source changed, since Fearlezz cannot tell which way that weakens them. Each as
/// `env.<field>` and how.
fn env_weakenings(base: &Env, head: &Env) -> Vec<(String, Change)> {
    let Env {
        prepare,
        shell,
        clone,
        clone_when,
        up,
        down,
        reset,
        ports: from,
        vars,
        preview,
        secrets,
        // What the checks read, a speed hint.
        inputs: _,
        // `ports` as written.
        written_ports: _,
    } = base;
    let ports = |p: &Option<Ports>| {
        p.as_ref().map(|p| match p {
            Ports::Command(cmd) => cmd.clone(),
            Ports::Devenv => "read devenv".to_string(),
        })
    };
    let commands = [
        ("prepare", prepare.clone(), head.prepare.clone()),
        ("shell", shell.clone(), head.shell.clone()),
        ("up", up.clone(), head.up.clone()),
        ("down", down.clone(), head.down.clone()),
        ("reset", reset.clone(), head.reset.clone()),
        ("ports", ports(from), ports(&head.ports)),
        ("preview", preview.clone(), head.preview.clone()),
    ];
    let mut found = Vec::new();
    for (field, was, now) in commands {
        if let Some(how) = Change::set(was, now) {
            found.push((format!("env.{field}"), how));
        }
    }
    let lists = [
        ("clone", clone, &head.clone),
        ("clone_when", clone_when, &head.clone_when),
        ("env", vars, &head.vars),
        ("secrets", secrets, &head.secrets),
    ];
    for (field, was, now) in lists {
        if let Some(how) = Change::names("it changes", names_diff(was, now)) {
            found.push((format!("env.{field}"), how));
        }
    }
    found
}
