//! The look at a change: every still, film and text a check takes, compared with the same
//! check run on the base commit (where the branch left the base branch), on this machine.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail, ensure};

use crate::base::{Base, Checkout};
use crate::config::Check;
use crate::env::EnvCtx;
use crate::media::{self, Verdict};
use crate::prove::{Reuse, Site, prove};
use crate::store::{Outcome, RunResult, Store};

pub(crate) use fearlezz_proof::look::{Change, DiffLine, FILM, Item, Look, Parts};

use crate::findings::Finding;

/// The look saved in the folder `dir`, if any. Its pictures are relative to that folder,
/// wherever it was when the look was written.
pub(crate) fn saved(dir: &Path) -> Option<Look> {
    if !dir.symlink_metadata().ok()?.is_dir()
        || !dir.join("look.json").symlink_metadata().ok()?.is_file()
        || !dir.join("media").symlink_metadata().ok()?.is_dir()
    {
        return None;
    }
    let text = fs::read_to_string(dir.join("look.json")).ok()?;
    let look: Look = serde_json::from_str(&text).ok()?;
    if look.items.is_empty() {
        return None;
    }
    // A manifest alone is no comparison. Status must ask for another run when a link
    // it would print has gone away, even if the missing side was marked the same.
    for item in &look.items {
        if (item.change != Change::New && item.before.is_none())
            || (item.change != Change::Gone && item.after.is_none())
        {
            return None;
        }
        for file in [&item.before, &item.after, &item.webp]
            .into_iter()
            .flatten()
        {
            if Path::new(file).parent()? != Path::new("media")
                || !dir.join(file).symlink_metadata().ok()?.is_file()
            {
                return None;
            }
        }
    }
    Some(Look {
        dir: dir.to_path_buf(),
        ..look
    })
}

/// What a person reviews of `look`: each picture or text that is not the same as on the base,
/// with the summary of its comparison, the stills one look at it answers for, and the before
/// and after files to open, one per line, and for a text the start of its diff.
pub(crate) fn lines(look: &Look) -> Vec<String> {
    let mut lines = Vec::new();
    // A flaky still gets no verdict, so it answers for none.
    let comparisons: Vec<_> = look
        .items
        .iter()
        .map(|i| i.comparison.as_ref().filter(|_| !i.flaky))
        .collect();
    let groups = fearlezz_proof::media::same_change(&comparisons);
    for (at, item) in look.items.iter().enumerate() {
        if item.change == Change::Same {
            continue;
        }
        let flaky = if item.flaky { " (flaky)" } else { "" };
        let name = |&o: &usize| look.items.get(o).map(|i| i.name.as_str());
        let same = groups
            .iter()
            .find(|g| g.contains(&at))
            .and_then(|g| g.split_first())
            .map(|(first, others)| {
                if *first == at {
                    let others: Vec<&str> = others.iter().filter_map(name).collect();
                    format!("; also shows all that changed on {}", names(&others))
                } else {
                    let first = name(first).unwrap_or_default();
                    format!("; all that changed on it shows on {first}")
                }
            })
            .unwrap_or_default();
        let varies = varying(item)
            .map(|(what, _)| format!("; {what}"))
            .unwrap_or_default();
        lines.push(format!(
            "  {}{flaky}: {}{same}{varies}",
            item.name, item.summary
        ));
        lines.extend(varying(item).map(|(_, fix)| format!("    fix: {fix}")));
        for (side, rel) in [("before", &item.before), ("after", &item.after)] {
            if let Some(rel) = rel {
                lines.push(format!("    {side}: {}", look.dir.join(rel).display()));
            }
        }
        if item.kind == TEXT {
            let diff = text_diff(look, item);
            let (shown, left) = crate::text::head(&diff, DIFF_LINES);
            lines.extend(shown.iter().map(|l| format!("    {l}")));
            if left > 0 {
                lines.push(format!(
                    "    ({left} more lines; diff the before and after files)"
                ));
            }
        }
    }
    lines
}

/// How many places where the base varies a line names before it counts the rest.
const PLACES: usize = 5;

/// What the agent reads of a film that varies by itself: where and when, with what shows it, and
/// what to do. None for any other picture.
pub(crate) fn varying(item: &Item) -> Option<(String, &'static str)> {
    let varies = item.varies.as_ref().filter(|_| item.varies_by_itself())?;
    let moments = &varies.differs.moments;
    let mut places: Vec<String> = moments
        .iter()
        .take(PLACES)
        .map(|m| {
            let [x0, y0, x1, y1] = m.area;
            format!(
                "from {:.2} s to {:.2} s at x {x0} to {x1}, y {y0} to {y1}",
                m.before.0, m.before.1
            )
        })
        .collect();
    if moments.len() > PLACES {
        places.push(format!("in {} more", moments.len() - PLACES));
    }
    Some((
        format!(
            "varies by itself {}: the base commit showed the same in Actions run {}",
            places.join(" and "),
            varies.run
        ),
        "freeze what varies there (a clock, random values, an order that is not fixed), or give \
         a stretch that looks different each time a free span; if this change was meant to settle \
         it, say so in the pull request",
    ))
}

/// How many other pictures a line names before it counts the rest.
const NAMED: usize = 3;

/// `a.png`, `a.png and b.png`, `a.png, b.png and c.png`, or past [`NAMED`] the first ones and
/// how many more.
fn names(all: &[&str]) -> String {
    match all {
        [] => String::new(),
        [one] => (*one).to_string(),
        _ if all.len() > NAMED => format!(
            "{} and {} more",
            all.iter()
                .take(NAMED)
                .copied()
                .collect::<Vec<_>>()
                .join(", "),
            all.len() - NAMED
        ),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The kind of a text in a look.
pub(crate) const TEXT: &str = "text";

/// Makes the animated WebP copy of each film `look` took (`Item::webp`), beside its after in the
/// look folder. A film it cannot copy gets one line saying why and none; that never fails the
/// proof, as the copy only shows what the proof already holds. False when there is no ffmpeg to
/// make any, said once, so the run makes no more.
pub(crate) fn webp_copies(look: &mut Look) -> bool {
    for item in &mut look.items {
        let (FILM, Some(after)) = (item.kind.as_str(), &item.after) else {
            continue;
        };
        let rel = Path::new(after)
            .with_extension("anim.webp")
            .to_string_lossy()
            .into_owned();
        let said = match media::webp_copy(&look.dir.join(after), &look.dir.join(&rel)) {
            Ok(media::WebpCopy::Made) => {
                item.webp = Some(rel);
                continue;
            }
            Ok(media::WebpCopy::NoFfmpeg(missing)) => {
                println!("no WebP copies of films: {missing}");
                return false;
            }
            Err(e) => format!("{e:#}"),
        };
        println!(
            "look {}: {} gets no WebP copy: {said}",
            look.check, item.name
        );
    }
    true
}

/// How many lines of a text's diff are shown where it is named.
pub(crate) const DIFF_LINES: usize = 40;

/// The unified diff of a text `item` of `look`, from its before (nothing when new) to its
/// after (nothing when gone).
pub(crate) fn text_diff(look: &Look, item: &Item) -> String {
    let side = |rel: &Option<String>| {
        rel.as_ref()
            .and_then(|rel| fs::read(look.dir.join(rel)).ok())
            .map(|b| crate::text::readable(&b))
            .unwrap_or_default()
    };
    crate::text::unified(&item.name, &side(&item.before), &side(&item.after))
}

/// How many kept lines stay on each side of a change in a text's diff the bundle carries.
const CONTEXT: usize = 3;

/// How two texts compare, from their files: the same bytes, or changed with the lines it adds
/// and removes in a summary and its lines against the before.
fn compare_texts(before: &Path, after: &Path) -> Result<(Change, String, Option<Vec<DiffLine>>)> {
    let (b, a) = (fs::read(before)?, fs::read(after)?);
    if b == a {
        return Ok((Change::Same, "same".into(), None));
    }
    let (b, a) = (crate::text::readable(&b), crate::text::readable(&a));
    let (added, removed) = crate::text::counts(&b, &a);
    let lines = |n: usize| fearlezz_proof::plural(n, "line");
    let summary = match (added, removed) {
        (0, r) => format!("{} removed", lines(r)),
        (a, 0) => format!("{} added", lines(a)),
        (a, r) => format!("{} added, {r} removed", lines(a)),
    };
    Ok((
        Change::Changed,
        summary,
        Some(crate::text::shown(&b, &a, CONTEXT)),
    ))
}

pub(crate) enum LookOutcome {
    /// The check recorded no stills or films.
    NoMedia,
    /// The check's inputs are the same as on the base, so its pictures are too.
    SameInputs,
    /// The pictures compared with the base, or all new when there is no before.
    Done(Look),
}

/// `stills = "<glob>"` or `films = "<glob>"`: every file the check wrote under
/// `$FEARLEZZ_OUT` matching the glob is a still (or film), for tools that write pictures into a
/// folder and no `proof.jsonl`. Each is named by its path below the glob's fixed folders,
/// without the extension: `stills/desktop/home.png` matched by `stills/**/*.png` is
/// `desktop/home`. Its look adds a film's extension back (`media_proofs`).
pub(crate) struct MediaGlob {
    kind: &'static str,
    glob: crate::read::Glob,
}

impl MediaGlob {
    pub(crate) fn parse(kind: &'static str, written: &str) -> Result<MediaGlob> {
        Ok(MediaGlob {
            kind,
            glob: crate::read::Glob::parse(written, &format!("{kind}s"))?,
        })
    }

    /// The glob as written.
    pub(crate) fn glob(&self) -> &str {
        self.glob.written()
    }

    /// The proofs for the files under `out` this glob matches, sorted by path. The run's own
    /// folder is walked whole: a tool may keep pictures in a hidden folder of it.
    pub(crate) fn proofs(&self, out: &Path) -> Vec<serde_json::Value> {
        self.glob
            .matches(out, true)
            .into_iter()
            .map(|rel| {
                let id = self.glob.id(&rel);
                serde_json::json!({ "kind": self.kind, "file": rel, "id": id })
            })
            .collect()
    }
}

/// One part a `names` pattern can name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Screen,
    State,
    Theme,
    Viewport,
}

impl crate::names::Named for Part {
    const NAMES: &'static [(&'static str, Part)] = &[
        ("screen", Part::Screen),
        ("state", Part::State),
        ("theme", Part::Theme),
        ("viewport", Part::Viewport),
    ];
}

/// `names = "<pattern>"`: how a check's picture names split into screen, state, theme and
/// viewport, such as `{screen}/{state}/{theme}-{viewport}`. Each part is optional and the rest
/// is literal text. It is matched against a still's or film's whole name without its file's
/// extension; `{screen}` may span folders, every other part stays within one, and a part
/// before another in one folder takes as much as it can (`{theme}-{viewport}` splits
/// `high-contrast-mobile` into `high-contrast` and `mobile`).
pub(crate) struct Names {
    written: String,
    parts: Vec<Part>,
    matcher: regex::Regex,
    /// What a picture whose name does not fit means, by `[lints.fearlezz] names`; None when off.
    level: Option<crate::findings::Level>,
}

/// The rule of `[lints.fearlezz]` a picture whose name does not fit its check's `names` is
/// judged by.
pub(crate) const NAMES_RULE: &str = "names";

impl Names {
    pub(crate) fn parse(written: &str, lints: &crate::lints::Lints) -> Result<Names> {
        use crate::names::Named as _;
        let mut parts: Vec<Part> = Vec::new();
        let mut pattern = String::from("^");
        let mut rest = written;
        while let Some((literal, after)) = rest.split_once('{') {
            let Some((word, next)) = after.split_once('}') else {
                bail!("names \"{written}\": a {{ is never closed");
            };
            let part = Part::named(word).map_err(|known| {
                anyhow::anyhow!("names \"{written}\": no part {{{word}}}; parts are {known}")
            })?;
            if parts.contains(&part) {
                bail!("names \"{written}\": {{{word}}} is named twice");
            }
            // Two parts side by side could split a name either way.
            if let Some(last) = parts.last().filter(|_| literal.is_empty()) {
                bail!(
                    "names \"{written}\": put text between {{{}}} and {{{word}}}",
                    last.name()
                );
            }
            pattern.push_str(&regex::escape(literal));
            pattern.push_str(if part == Part::Screen {
                "(.+)"
            } else {
                "([^/]+)"
            });
            parts.push(part);
            rest = next;
        }
        if parts.is_empty() {
            bail!(
                "names \"{written}\" names no part; use {{screen}}, {{state}}, {{theme}} or \
                 {{viewport}}"
            );
        }
        pattern.push_str(&regex::escape(rest));
        pattern.push('$');
        let level = lints
            .of(crate::lints::Tool::Fearlezz)
            .and_then(|rules| rules.get(NAMES_RULE))
            .map_or(Some(crate::findings::Level::Flag), |l| l.finding());
        Ok(Names {
            written: written.to_string(),
            parts,
            matcher: regex::Regex::new(&pattern)?,
            level,
        })
    }

    /// The pattern as written.
    pub(crate) fn written(&self) -> &str {
        &self.written
    }

    /// What a picture whose name does not fit means; None when the rule is off.
    pub(crate) fn level(&self) -> Option<crate::findings::Level> {
        self.level
    }

    /// The parts of the still or film `p`, when its name fits; never a text's. A name that
    /// ends in its file's extension (a film's, or one named by its file) is matched without it,
    /// and no other dot is taken for one.
    pub(crate) fn split(&self, p: &MediaProof) -> Option<Parts> {
        if p.kind == TEXT {
            return None;
        }
        let (_, ext) = fearlezz_proof::look::extension(&p.file);
        let bare = (!ext.is_empty())
            .then(|| p.name.strip_suffix(&format!(".{ext}")))
            .flatten()
            .unwrap_or(&p.name);
        let found = self.matcher.captures(bare)?;
        let mut parts = Parts::default();
        for (part, text) in self.parts.iter().zip(found.iter().skip(1)) {
            let text = text.map_or(String::new(), |m| m.as_str().to_string());
            match part {
                Part::Screen => parts.screen = text,
                Part::State => parts.state = text,
                Part::Theme => parts.theme = text,
                Part::Viewport => parts.viewport = text,
            }
        }
        Some(parts)
    }

    /// A finding for each still and film of `proofs`, the lines a run of `check` wrote, whose
    /// name does not fit; none while the rule is off. Texts are not pictures, so never judged.
    pub(crate) fn misfits(&self, check: &str, proofs: &[serde_json::Value]) -> Vec<Finding> {
        let Some(level) = self.level else {
            return Vec::new();
        };
        media_of(proofs)
            .into_iter()
            .filter(|p| p.kind != TEXT && self.split(p).is_none())
            .map(|p| Finding {
                fix: Some(format!(
                    "rename the picture so its name fits, or change names on check {check} to \
                     fit how its pictures are named; [lints.fearlezz] {NAMES_RULE} sets how \
                     much this matters"
                )),
                why: Some(
                    "a review lists pictures by screen, state and variant, the parts of their \
                     names"
                        .into(),
                ),
                anywhere: true,
                ..Finding::new(
                    crate::config::FILE,
                    0,
                    level,
                    NAMES_RULE,
                    format!(
                        "picture {} of check {check} does not fit names = \"{}\"",
                        p.name, self.written
                    ),
                )
            })
            .collect()
    }
}

/// A still, film or text a run lists, by the name its look gives it: its id, a film's with its
/// file's extension.
pub(crate) struct MediaProof {
    pub name: String,
    pub kind: String,
    pub file: String,
}

impl MediaProof {
    /// The path hash keeps `a/b.png` and `a_b.png` apart. The proof host serves texts
    /// as plain .txt whatever the check called them.
    pub(crate) fn filename(&self) -> String {
        let mut tag = crate::files::sha256_hex(&self.file);
        tag.truncate(8);
        let name = self.file.rsplit('/').next().unwrap_or(&self.file);
        let txt = if self.kind == TEXT && !crate::files::has_extension(name, &["txt"]) {
            ".txt"
        } else {
            ""
        };
        format!("{tag}-{name}{txt}")
    }
}

/// The stills, films and texts `result` lists, in its order.
pub(crate) fn media_proofs(result: &RunResult) -> Vec<MediaProof> {
    media_of(&result.proofs)
}

/// The name two pictures of `proofs` share, if any: a look, a verdict and a note know a picture
/// only by its name, so a run that gives two one name fails.
pub(crate) fn shared_name(proofs: &[serde_json::Value]) -> Option<String> {
    let mut seen = std::collections::BTreeSet::new();
    media_of(proofs)
        .into_iter()
        .find(|p| !seen.insert(p.name.clone()))
        .map(|p| p.name)
}

/// Whether a picture or text is of this `kind`, which a line of `proof.jsonl` gives it.
fn is_media(kind: &str) -> bool {
    kind == "still" || kind == "film" || kind == TEXT
}

/// `line` of a `proof.jsonl` when it says what it lists, else why it does not: a picture or
/// text without its file would be missing without a word. Other kinds are the check's own.
pub(crate) fn listed(line: serde_json::Value) -> Result<serde_json::Value, String> {
    match line.get("kind").and_then(|k| k.as_str()) {
        None => Err("it is no object with a \"kind\"".into()),
        Some(kind)
            if is_media(kind) && !line.get("file").is_some_and(serde_json::Value::is_string) =>
        {
            Err(format!("a {kind} without its \"file\""))
        }
        Some(_) => Ok(line),
    }
}

fn media_of(proofs: &[serde_json::Value]) -> Vec<MediaProof> {
    proofs
        .iter()
        .filter_map(|p| {
            let kind = p["kind"].as_str()?;
            if !is_media(kind) {
                return None;
            }
            let file = p["file"].as_str()?.to_string();
            let mut name = p["id"].as_str().map(String::from).unwrap_or(file.clone());
            // A film keeps its file's extension, so a still and a film of one screen (`home`
            // and `home.webm`) never share a name, nor with it their verdicts and notes.
            let (_, ext) = fearlezz_proof::look::extension(&file);
            if kind == FILM && !ext.is_empty() && fearlezz_proof::look::extension(&name).1 != ext {
                name = format!("{name}.{ext}");
            }
            Some(MediaProof {
                name,
                kind: kind.to_string(),
                file,
            })
        })
        .collect()
}

/// What a check said happened in its film `file` (as its `proof.jsonl` names it, a path below
/// `$FEARLEZZ_OUT`), from its lines, in seconds into the film; None when it said nothing:
///
/// - `{"kind": "mark", "film", "name", "at" | "wall", "hidden"?}`: a moment;
/// - `{"kind": "span", "film", "name", "start" | "wall_start", "end" | "wall_end", "timing"?}`:
///   a stretch, its timing `same` (the default) or `free`;
/// - `{"kind": "start", "film", "wall"}`: the wall clock, in milliseconds since the epoch, at
///   the film's first frame, which turns each `wall` moment into seconds into the film.
///
/// A line without a moment it can place is left out.
fn marks_of(proofs: &[serde_json::Value], file: &str) -> Option<fearlezz_proof::media::Marks> {
    use fearlezz_proof::media::{Mark, Marks, Span, Timing};
    let of = |kind: &'static str| {
        proofs
            .iter()
            .filter(move |p| p["kind"] == kind && p["film"].as_str() == Some(file))
    };
    let started = of("start").find_map(|p| p["wall"].as_f64());
    let at = |p: &serde_json::Value, secs: &str, wall: &str| {
        p[secs]
            .as_f64()
            .or_else(|| Some((p[wall].as_f64()? - started?) / 1000.0))
            .map(|t| t.max(0.0))
    };
    let name = |p: &serde_json::Value| p["name"].as_str().map(String::from);
    let marks = Marks {
        marks: of("mark")
            .filter_map(|p| {
                Some(Mark {
                    name: name(p)?,
                    at: at(p, "at", "wall")?,
                    hidden: p["hidden"].as_bool().unwrap_or(false),
                })
            })
            .collect(),
        spans: of("span")
            .filter_map(|p| {
                Some(Span {
                    name: name(p)?,
                    start: at(p, "start", "wall_start")?,
                    end: at(p, "end", "wall_end")?,
                    timing: if p["timing"] == "free" {
                        Timing::Free
                    } else {
                        Timing::Same
                    },
                })
            })
            .collect(),
    };
    (!marks.is_empty()).then_some(marks)
}

pub(crate) fn has_media(result: &RunResult) -> bool {
    !media_proofs(result).is_empty()
}

/// The run on the base, or None when its inputs are the same. Only failure to
/// obtain a before can justify showing everything as new.
pub(crate) fn before(
    store: &Store,
    check: &Check,
    result: &RunResult,
    (base, site): (&Base, &mut Checkout),
    stage: &str,
    env: &EnvCtx<'_>,
) -> Result<Option<RunResult>> {
    let inputs = site.wt.inputs(check)?;
    if inputs.key == result.key {
        return Ok(None);
    }
    let on_base = Site::base(base, site, stage);
    let (run, _) = prove(store, env, check, &inputs, on_base, &Reuse::Ran)?;
    if run.outcome == Outcome::Failed && !run.only_unread(check) {
        bail!(
            "the check fails on the base commit (log: {})",
            run.log.display()
        );
    }
    Ok(Some(run))
}

/// A run without pictures is compared too, so pictures it removed all show as gone.
/// Once we know what to show, failing to save it must not omit it from a passing proof.
pub(crate) fn look(
    check: &Check,
    result: &RunResult,
    before: Result<Option<RunResult>>,
    common: &Path,
    base: &str,
    now: jiff::Timestamp,
) -> Result<LookOutcome> {
    let before = match before {
        Ok(Some(run)) => run,
        Ok(None) if has_media(result) => return Ok(LookOutcome::SameInputs),
        Err(e) if has_media(result) => {
            return without_before(check, result, common, NoBefore::Failed(format!("{e:#}")))
                .map(LookOutcome::Done);
        }
        Ok(None) | Err(_) => return Ok(LookOutcome::NoMedia),
    };
    if !has_media(result) && !has_media(&before) {
        return Ok(LookOutcome::NoMedia);
    }
    let dir = look_dir(common, check, &before.id, &result.id);
    let saved = saved(&dir);
    // A base run that passes without any picture usually means it could not reach what it
    // records, or the recording is new in this change.
    let note = (!has_media(&before)).then(|| {
        format!(
            "the base run passed without any pictures; when the recording is not new in this \
             change, read its log: {}",
            before.log.display()
        )
    });
    let look = if let Some(mut look) = saved {
        // One an older Fearlezz saved does not say it, nor one whose pictures could not be read.
        if tell_blank(check, &mut look.items, &dir)?
            && let Err(e) = crate::files::write_atomic(
                &dir.join("look.json"),
                serde_json::to_vec_pretty(&look)?,
            )
        {
            eprintln!("could not save comparison {}: {e:#}", dir.display());
        }
        // Reusing an old look gives out its links again. Its base result can expire
        // today, in which case the next run will point at a different comparison.
        if let Err(e) =
            fs::File::open(dir.join("look.json")).and_then(|f| f.set_modified(now.into()))
        {
            eprintln!("could not refresh comparison {}: {e}", dir.display());
        }
        look
    } else {
        build(check, Some(&before), result, base, None, note, &dir)?
    };
    Ok(LookOutcome::Done(look))
}

/// Why there is no before to compare with, as a person reads it.
pub(crate) enum NoBefore {
    /// The base commit could not give one, so nobody saw these pictures yet.
    Failed(String),
    /// A push to the default branch, whose pull request showed them.
    Pushed(String),
}

/// The look when there is no before: every picture is new and shows as such, so a missing
/// base never lets changed pictures through unseen.
pub(crate) fn without_before(
    check: &Check,
    result: &RunResult,
    common: &Path,
    why: NoBefore,
) -> Result<Look> {
    let dir = look_dir(common, check, "", &result.id);
    build(check, None, result, "", Some(why), None, &dir)
}

/// One folder per pair of runs and the pictures called flaky, with a short name people can
/// open.
fn look_dir(common: &Path, check: &Check, before: &str, after: &str) -> PathBuf {
    let flaky = check.pictures.flaky.patterns().join("\0");
    let pair = crate::files::sha256_hex(format!("{before}\0{after}\0{flaky}"));
    common.join("fearlezz").join("looks").join(format!(
        "{}-{}",
        check.id,
        pair.get(..10).unwrap_or(&pair)
    ))
}

fn build(
    check: &Check,
    before: Option<&RunResult>,
    after: &RunResult,
    base_commit: &str,
    no_before: Option<NoBefore>,
    note: Option<String>,
    dir: &Path,
) -> Result<Look> {
    let parent = dir.parent().context("missing comparison folder")?;
    fs::create_dir_all(parent)?;
    let staging = tempfile::tempdir_in(parent)?;
    let stage = staging.path();
    fs::create_dir(stage.join("media"))?;
    let befores = before.map(media_proofs).unwrap_or_default();
    let afters = media_proofs(after);
    let mut copied = std::collections::BTreeMap::new();
    let mut copy = |side: &str, run: &RunResult, p: &MediaProof| -> Result<String> {
        let rel = format!("media/{side}-{}", p.filename());
        let source = run.dir.join(&p.file);
        if let Some(previous) = copied.insert(rel.clone(), source.clone()) {
            ensure!(source == previous, "two proof files map to {rel}");
        } else {
            crate::files::snapshot(&source, &stage.join(&rel))
                .with_context(|| format!("saving {}", source.display()))?;
        }
        Ok(rel)
    };

    let mut pending: Vec<(Item, Option<(PathBuf, PathBuf)>)> = Vec::new();
    for a in &afters {
        let b = before.and_then(|run| Some((run, befores.iter().find(|b| b.name == a.name)?)));
        let mut item = Item {
            name: a.name.clone(),
            kind: a.kind.clone(),
            change: Change::New,
            summary: "new".into(),
            before: None,
            after: None,
            comparison: None,
            varies: None,
            flaky: check.pictures.is_flaky(&a.name),
            diff: None,
            webp: None,
            marks: marks_of(&after.proofs, &a.file),
            blank: None,
            before_marks: b.and_then(|(run, b)| marks_of(&run.proofs, &b.file)),
            parts: check.pictures.parts(a),
        };
        item.before = b.map(|(run, b)| copy("before", run, b)).transpose()?;
        let ac = copy("after", after, a)?;
        let pair = item
            .before
            .as_ref()
            .map(|bc| (stage.join(bc), stage.join(&ac)));
        item.after = Some(ac);
        pending.push((item, pair));
    }
    for b in befores
        .iter()
        .filter(|b| !afters.iter().any(|a| a.name == b.name))
    {
        let copied = before.map(|run| copy("before", run, b)).transpose()?;
        pending.push((
            Item {
                name: b.name.clone(),
                kind: b.kind.clone(),
                change: Change::Gone,
                summary: "gone".into(),
                before: copied,
                after: None,
                comparison: None,
                varies: None,
                flaky: check.pictures.is_flaky(&b.name),
                diff: None,
                webp: None,
                marks: None,
                blank: None,
                before_marks: before.and_then(|run| marks_of(&run.proofs, &b.file)),
                parts: check.pictures.parts(b),
            },
            None,
        ));
    }

    let mut items = compare_all(check, &pending)?;
    if !matches!(no_before, Some(NoBefore::Pushed(_))) {
        tell_blank(check, &mut items, stage)?;
    }
    items.sort_by(|a, b| a.change.cmp(&b.change).then(a.name.cmp(&b.name)));

    let look = Look {
        check: check.id.clone(),
        base_commit: base_commit.to_string(),
        base_result: before.map(|b| b.id.clone()).unwrap_or_default(),
        no_before: no_before.map(|why| match why {
            NoBefore::Failed(why) | NoBefore::Pushed(why) => why,
        }),
        note,
        items,
        dir: dir.to_path_buf(),
    };
    fs::write(stage.join("look.json"), serde_json::to_vec_pretty(&look)?)?;
    publish(stage, dir, copied.keys())?;
    Ok(look)
}

/// Publishes the comparison in `stage`, with its media `files`, at `dir` in one rename. A repair
/// keeps the old paths, replacing whole files only, with the manifest last. It never truncates an
/// existing inode.
fn publish<'f>(stage: &Path, dir: &Path, files: impl Iterator<Item = &'f String>) -> Result<()> {
    if let Err(error) = fs::rename(stage, dir) {
        if !dir.symlink_metadata()?.is_dir() {
            return Err(error.into());
        }
        let media = dir.join("media");
        fs::create_dir_all(&media)?;
        ensure!(
            media.symlink_metadata()?.is_dir(),
            "expected a media folder"
        );
        for rel in files {
            fs::rename(stage.join(rel), dir.join(rel))?;
        }
        fs::rename(stage.join("look.json"), dir.join("look.json"))?;
    }
    Ok(())
}

/// Compares every item that has a before, a few at a time.
fn compare_all(check: &Check, pending: &[(Item, Option<(PathBuf, PathBuf)>)]) -> Result<Vec<Item>> {
    // Decoding and comparing is heavy work, so it waits its turn on this machine, unless the
    // check says it is light.
    let _slot = if !check.light && pending.iter().any(|(_, pair)| pair.is_some()) {
        crate::queue::slot(&format!("look {}", check.id))?
    } else {
        None
    };
    // Compare a few items at a time; each decodes two films in memory.
    let width = at_once();
    let mut items = Vec::new();
    for chunk in pending.chunks(width) {
        let done: Result<Vec<Item>> = std::thread::scope(|s| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|(item, pair)| s.spawn(move || compare_one(item, pair.as_ref())))
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join().map_err(|panic| {
                        anyhow::anyhow!(
                            "comparing a still or film crashed: {}",
                            crate::panic_text(&*panic)
                        )
                    })
                })
                .collect()
        });
        items.extend(done?);
    }
    Ok(items)
}

/// How many films are compared at once.
pub(crate) fn at_once() -> usize {
    std::thread::available_parallelism()
        .map_or(2, std::num::NonZero::get)
        .clamp(1, 4)
}

/// One item compared with its before: a text by its lines, a still or film by its states. An
/// item without a pair stays as it is.
fn compare_one(item: &Item, pair: Option<&(PathBuf, PathBuf)>) -> Item {
    let mut item = item.clone();
    if let (Some((b, a)), true) = (pair, item.kind == TEXT) {
        match compare_texts(b, a) {
            Ok((change, summary, diff)) => {
                item.change = change;
                item.summary = summary;
                item.diff = diff;
            }
            Err(e) => {
                item.change = Change::Unreadable;
                item.summary = format!("{e:#}");
            }
        }
    } else if let Some((b, a)) = pair {
        let compared = media::decode_both(b, a).and_then(|(mut fb, mut fa)| {
            fb.cut.marks = item.before_marks.clone().unwrap_or_default();
            fa.cut.marks = item.marks.clone().unwrap_or_default();
            media::compare(&fb, &fa)
        });
        match compared {
            Ok(c) => {
                item.change = match c.verdict {
                    Verdict::Same => Change::Same,
                    Verdict::Timing => Change::Timing,
                    Verdict::Changed => Change::Changed,
                };
                item.summary = media::summary(&c);
                item.comparison = Some(c);
            }
            Err(e) => {
                item.change = Change::Unreadable;
                item.summary = format!("{e:#}");
            }
        }
    }
    item
}

/// Tells of each new or changed picture that does not say so yet whether it is blank, from its
/// files in `dir`; whether that told anything. What cannot be read stays untold, so it is never
/// taken for a no, and a later run tries again.
fn tell_blank(check: &Check, items: &mut [Item], dir: &Path) -> Result<bool> {
    let mut untold: Vec<&mut Item> = items
        .iter_mut()
        .filter(|i| {
            i.kind != TEXT && matches!(i.change, Change::New | Change::Changed) && i.blank.is_none()
        })
        .collect();
    if untold.is_empty() {
        return Ok(false);
    }
    if let Some(missing) = crate::ffmpeg::missing() {
        eprintln!("could not tell whether a picture is blank: {missing}");
        return Ok(false);
    }
    let _slot = if check.light {
        None
    } else {
        crate::queue::slot(&format!("look {}", check.id))?
    };
    let width = std::thread::available_parallelism()
        .map_or(2, std::num::NonZero::get)
        .clamp(1, 4);
    for some in untold.chunks_mut(width) {
        std::thread::scope(|s| {
            for item in some {
                s.spawn(move || match went_blank(item, dir) {
                    Ok(blank) => item.blank = Some(blank),
                    Err(e) => eprintln!("could not tell whether {} is blank: {e:#}", item.name),
                });
            }
        });
    }
    Ok(untold.iter().any(|i| i.blank.is_some()))
}

/// Whether nothing is on a picture, while its before, if any, had something on it: a screen that
/// is plain on purpose was plain before.
fn went_blank(item: &Item, dir: &Path) -> Result<bool> {
    let after = item.after.as_ref().context("it has no after")?;
    if !media::blank(&dir.join(after))? {
        return Ok(false);
    }
    match &item.before {
        Some(before) => Ok(!media::blank(&dir.join(before))?),
        None => Ok(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(written: &str) -> Result<Names> {
        Names::parse(written, &crate::lints::Lints::default())
    }

    fn proof(kind: &str, name: &str, file: &str) -> MediaProof {
        MediaProof {
            name: name.into(),
            kind: kind.into(),
            file: file.into(),
        }
    }

    #[test]
    fn a_pattern_that_cannot_split_a_name_one_way_is_an_error() {
        for (written, says) in [
            ("{screen}{state}", "put text between {screen} and {state}"),
            ("{screen}/{screen}", "{screen} is named twice"),
            ("{screen", "a { is never closed"),
            ("home", "names no part"),
        ] {
            let error = names(written).err().map(|e| e.to_string());
            assert!(
                error.as_deref().is_some_and(|e| e.contains(says)),
                "{written}: {error:?}"
            );
        }
    }

    #[test]
    fn only_the_files_extension_is_left_out_and_texts_have_no_parts() {
        let n = names("{screen}/{theme}-{viewport}").unwrap();
        let parts = |p: &MediaProof| n.split(p).map(|p| (p.screen, p.theme, p.viewport));
        let split = |s: &str, t: &str, v: &str| Some((s.into(), t.into(), v.into()));
        // A glob's still is named without its extension, so a dot in it stays.
        assert_eq!(
            parts(&proof(
                "still",
                "home/dark-ipad12.9",
                "stills/home/dark-ipad12.9.png"
            )),
            split("home", "dark", "ipad12.9")
        );
        assert_eq!(
            parts(&proof(
                "film",
                "a/b/dark-mobile.webm",
                "a/b/dark-mobile.webm"
            )),
            split("a/b", "dark", "mobile")
        );
        assert_eq!(
            parts(&proof("still", "home/high-contrast-mobile", "x.png")),
            split("home", "high-contrast", "mobile")
        );
        assert_eq!(
            parts(&proof("text", "home/dark-mobile", "home/dark-mobile.txt")),
            None
        );
        assert_eq!(parts(&proof("still", "home", "home.png")), None);
    }
}
