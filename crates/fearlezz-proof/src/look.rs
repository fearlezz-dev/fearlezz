//! The look at a change: every still, film and text a check takes, compared with the same
//! check run on the base commit.

use std::path::{Path, PathBuf};

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};

use crate::media::{Comparison, Verdict};

/// The kind of a film in a look.
pub const FILM: &str = "film";

/// How a picture or text differs from its before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "PictureChange"))]
#[serde(rename_all = "snake_case")]
pub enum Change {
    /// Other pictures.
    Changed,
    /// The same pictures at other times.
    Timing,
    /// No before.
    New,
    /// No after.
    Gone,
    /// One of the two could not be read.
    Unreadable,
    /// The same.
    Same,
}

impl Change {
    /// The change as people read it.
    pub fn label(self) -> &'static str {
        match self {
            Change::Changed => "changed",
            Change::Timing => "timing",
            Change::New => "new",
            Change::Gone => "gone",
            Change::Unreadable => "unreadable",
            Change::Same => "same",
        }
    }
}

/// One still, film or text of a look.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "Picture"))]
pub struct Item {
    /// Its path below the check's media folder.
    pub name: String,
    /// `still`, `film` or `text`.
    pub kind: String,
    /// How it differs from its before.
    pub change: Change,
    /// The comparison in one line.
    pub summary: String,
    /// The copy of the before inside the look folder, relative to it.
    pub before: Option<String>,
    /// The copy of the after inside the look folder, relative to it.
    pub after: Option<String>,
    /// What comparing them found.
    pub comparison: Option<Comparison>,
    /// Of a changed film: what one more film of the base commit shows. Whether that makes this
    /// one a film that varies by itself is for [`Item::varies_by_itself`] to say.
    /// None too when it cannot be read or is of another commit than the look's base.
    #[serde(
        default,
        deserialize_with = "readable",
        skip_serializing_if = "Option::is_none"
    )]
    pub varies: Option<Varies>,
    /// Named by the check's `flaky`: compared and shown, but never waits for a person's look.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flaky: bool,
    /// Whether nothing is on a new or changed picture: one colour from edge to edge, a film from
    /// start to end, while its before, if any, had something on it. The CLI measures it, and it
    /// only warns ([`crate::Proof::unshown`]). None when that is not known: for a text, any other
    /// picture, one that could not be read, on a push to the default branch, and in a bundle from
    /// a CLI that did not write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank: Option<bool>,
    /// A changed text's lines against its before, as the CLI compared them: kept lines folded
    /// to a count past a few on each side of a change. None for a still or film, and in a
    /// bundle from a CLI that did not write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<Vec<DiffLine>>,
    /// The animated WebP copy of a film's after inside the look folder, relative to it: the one
    /// form of a film a page that allows only images (a README on GitHub) plays. The CLI makes it
    /// only on a CI run that a push to the default branch started, the only runs the host serves
    /// pictures of at a stable address; None
    /// otherwise, and for a still or text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webp: Option<String>,
    /// What the check said happened in its after film (marks and spans), timing it from them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marks: Option<crate::media::Marks>,
    /// What the check said happened in its before film, on the base commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_marks: Option<crate::media::Marks>,
    /// Its name in parts, when its check's `names` pattern fits it. None when the check has
    /// no pattern or the name does not fit, and in a bundle from a CLI that did not write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<Parts>,
}

/// What one more film of the base commit shows, the one the base branch's own run saved: that it
/// looks like the change's film, and where it differs from the base's film of this run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Varies {
    /// The GitHub Actions run of this repository that saved that film.
    pub run: u64,
    /// The commit that film is of, which has to be the one the look compares with.
    pub commit: String,
    /// The three films it is found in, by what is in their files.
    pub films: Films,
    /// That film, as the before, against the whole film of the change.
    pub shows: Comparison,
    /// The base's film of this run, as the before, against that film.
    pub differs: Comparison,
}

/// The films [`Varies`] was found in, each by the SHA-256 of its file in lowercase hex, as the
/// proof host names a file: two films of one size and length are still told apart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Films {
    /// The base commit's, as the base branch's own run saved it.
    pub saved: String,
    /// The base commit's of this run, the picture's before.
    pub before: String,
    /// The change's, the picture's after.
    pub after: String,
}

/// The evidence as this version writes it, else none: one of another shape explains nothing, and
/// never keeps the proof from being read.
fn readable<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Varies>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Read {
        Varies(Box<Varies>),
        Other(IgnoredAny),
    }
    Ok(match Read::deserialize(from)? {
        Read::Varies(varies) => Some(*varies),
        Read::Other(_) => None,
    })
}

impl Varies {
    /// Whether this explains all that `c`, the film's own comparison, found: the base's two films
    /// differ wherever it changed, and the saved one looks like the change's from start to end.
    /// The three comparisons have to be of the same three films, and a film never differs from
    /// itself.
    fn explains(&self, c: &Comparison) -> bool {
        let (shows, differs, films) = (&self.shows, &self.differs, &self.films);
        [c, shows, differs].into_iter().all(Comparison::is_sure)
            && [&films.saved, &films.before, &films.after]
                .iter()
                .all(|print| !print.is_empty())
            && films.before != films.saved
            && films.before != films.after
            && before(differs) == before(c)
            && after(differs) == before(shows)
            && after(shows) == after(c)
            && shows.verdict != Verdict::Changed
            && shows.moments.is_empty()
            && shows.pairs.iter().all(|p| p.px == 0)
            && c.verdict == Verdict::Changed
            && differs.verdict == Verdict::Changed
            && !c.moments.is_empty()
            && c.moments
                .iter()
                .all(|m| differs.moments.iter().any(|v| v.covers(m)))
    }
}

/// What a comparison says its before film is: its size, length and number of states.
fn before(c: &Comparison) -> ((usize, usize), f64, usize) {
    (c.size_before, c.total_before, c.states_before)
}

/// The same of its after film.
fn after(c: &Comparison) -> ((usize, usize), f64, usize) {
    (c.size_after, c.total_after, c.states_after)
}

/// A picture's name in parts, as its check's `names` pattern splits it, so a review lists
/// pictures by screen, then state, then variant. A part the pattern does not name is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "PictureParts"))]
pub struct Parts {
    /// The screen or page, such as `checkout`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub screen: String,
    /// The state the screen is in, such as `empty`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
    /// The theme, such as `dark`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub theme: String,
    /// The viewport or device, such as `mobile`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub viewport: String,
}

/// One line of a text's diff.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiffLine {
    /// A line both have.
    Same {
        /// The line, without its line break.
        text: String,
    },
    /// A line only the before has.
    Was {
        /// The line, without its line break.
        text: String,
    },
    /// A line only the after has.
    Now {
        /// The line, without its line break.
        text: String,
    },
    /// Kept lines left out, by how many.
    Fold {
        /// How many.
        count: u32,
    },
}

impl Item {
    /// Whether a person looks at it: anything but the same, and never a flaky one. A film
    /// that only changed its timing waits only past the timing budget
    /// ([`crate::media::TIMING_BUDGET`]), and one that varies by itself is the agent's.
    pub fn to_look_at(&self) -> bool {
        let on_time = self.change == Change::Timing
            && self
                .comparison
                .as_ref()
                .is_some_and(Comparison::within_budget);
        self.change != Change::Same && !on_time && !self.flaky && !self.varies_by_itself()
    }

    /// Whether a changed film shows nothing the base commit did not show by itself: one more
    /// film of the base looks like it, and the base's own two films differ at every place and
    /// moment it changed. Judged from what the proof shows, and whatever is missing, unclear or
    /// at odds with itself leaves the film to a person. Never one called flaky, which is said
    /// instead. What one more film of the base cannot tell is a change that settles a page on a
    /// look it already had now and then: that is taken for varying too.
    pub fn varies_by_itself(&self) -> bool {
        let (Some(varies), Some(c)) = (&self.varies, &self.comparison) else {
            return false;
        };
        !self.flaky && self.kind == FILM && self.change == Change::Changed && varies.explains(c)
    }
}

/// `name` without its extension, and the extension: a short last part after a dot (four
/// characters at most), as the proof page reads a picture's name. A name without one is whole.
pub fn extension(name: &str) -> (&str, &str) {
    match name.rsplit_once('.') {
        Some((bare, ext)) if !bare.is_empty() && ext.len() <= 4 && !ext.contains('/') => {
            (bare, ext)
        }
        _ => (name, ""),
    }
}

/// The name a film's animated WebP copy is served at on the host: the film's name with `.webp`
/// in place of its extension, or added when it has none (`home.webm` and `home` are
/// `home.webp`). The CLI's showcase markup and the host's lookup both use this one rule.
pub fn webp_name(film: &str) -> String {
    format!("{}.webp", extension(film).0)
}

/// One check's pictures compared with its run on the base commit.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "Written")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Look {
    /// The check that took the pictures.
    pub check: String,
    /// The base commit it was compared with.
    pub base_commit: String,
    /// How the check did on the base commit.
    pub base_result: String,
    /// Why there is no before (no base branch, the check fails on the base, the look
    /// failed). Then every picture counts as new, for a person to look at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_before: Option<String>,
    /// Something about the comparison a person should know, such as a base run that passed
    /// without taking any pictures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Every picture.
    pub items: Vec<Item>,
    /// The folder it is saved in on this machine, which its pictures are relative to; empty
    /// in a proof bundle, whose pictures are relative to the bundle.
    #[serde(default, skip_serializing_if = "no_path")]
    #[cfg_attr(feature = "ts", ts(skip))]
    pub dir: PathBuf,
}

/// A look as it was written.
#[derive(Deserialize)]
struct Written {
    check: String,
    base_commit: String,
    base_result: String,
    #[serde(default)]
    no_before: Option<String>,
    #[serde(default)]
    note: Option<String>,
    items: Vec<Item>,
    #[serde(default)]
    dir: PathBuf,
}

/// Evidence of any commit but the one the look compares with says nothing here.
impl From<Written> for Look {
    fn from(written: Written) -> Look {
        let Written {
            check,
            base_commit,
            base_result,
            no_before,
            note,
            mut items,
            dir,
        } = written;
        for item in &mut items {
            item.varies = item.varies.take().filter(|v| v.commit == base_commit);
        }
        Look {
            check,
            base_commit,
            base_result,
            no_before,
            note,
            items,
            dir,
        }
    }
}

fn no_path(path: &Path) -> bool {
    path.as_os_str().is_empty()
}

impl Look {
    /// For example `1 changed, 2 same, 1 new, 1 varying, 1 flaky`. Films that vary by themselves
    /// and flaky pictures count apart.
    pub fn counts(&self) -> String {
        let mut changes: Vec<Change> = self
            .items
            .iter()
            .filter(|i| !i.flaky && !i.varies_by_itself())
            .map(|i| i.change)
            .collect();
        changes.sort();
        let mut parts: Vec<String> = Vec::new();
        for c in changes.iter().copied() {
            let n = changes.iter().filter(|x| **x == c).count();
            let part = format!("{n} {}", c.label());
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
        let varying = self.items.iter().filter(|i| i.varies_by_itself()).count();
        if varying > 0 {
            parts.push(format!("{varying} varying"));
        }
        let flaky = self.items.iter().filter(|i| i.flaky).count();
        if flaky > 0 {
            parts.push(format!("{flaky} flaky"));
        }
        parts.join(", ")
    }

    /// Drops the evidence that a film varies by itself unless it is of the very files a reader
    /// knows: `file` gives the SHA-256 of the file at a path of this proof, and `saved` whether
    /// the base branch's run it names saved exactly that film of the picture's name. For a reader
    /// that did not make the proof, before it asks which pictures wait for a person.
    pub fn keep_evidence(
        &mut self,
        file: impl Fn(&str) -> Option<String>,
        saved: impl Fn(&str, &Varies) -> bool,
    ) {
        let is = |path: Option<&str>, print: &str| path.and_then(&file).as_deref() == Some(print);
        for item in &mut self.items {
            item.varies = item.varies.take().filter(|v| {
                is(item.before.as_deref(), &v.films.before)
                    && is(item.after.as_deref(), &v.films.after)
                    && saved(&item.name, v)
            });
        }
    }

    /// How many of its pictures a person looks at (see [`Item::to_look_at`]).
    pub fn to_look_at(&self) -> usize {
        self.items.iter().filter(|i| i.to_look_at()).count()
    }
}
