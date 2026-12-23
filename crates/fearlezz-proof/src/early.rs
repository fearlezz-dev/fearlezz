//! An early yes: a person's looks right on a still of a local run, before CI took it. A local
//! run is the agent's word, so the yes proves nothing by itself: it is kept apart from the
//! verdicts, and counts for a CI run only when that run's own pictures are exactly what the
//! person saw ([`Seen`]) and GitHub says once more that the person may write the repository. The
//! host settles both as the CI run ends and names the run on the yes ([`Early::counted`]).
//! Whatever is not certain does not count, and the picture waits for a look as it would without.

use serde::{Deserialize, Serialize};

use crate::look::{Change, Item, Parts};
use crate::media::Comparison;
use crate::review::Verdict;

/// The kind of picture ([`Item::kind`]) an early yes may be on.
pub const STILL: &str = "still";

/// Exactly what a person saw when they said a still looks right: both files by content, what
/// comparing them found, which is where the page pointed them, and what the page said of it. Two are the same only when nothing
/// of it differs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    /// How it differs from its before: changed, new or gone.
    pub change: Change,
    /// The SHA-256 of its before; none for a new one.
    pub before: Option<String>,
    /// The SHA-256 of its after; none for one that is gone.
    pub after: Option<String>,
    /// What comparing them found; none for a new one and one that is gone.
    pub comparison: Option<Comparison>,
    /// The comparison in one line, as the page says it.
    pub summary: String,
    /// Its name in parts, by which the page titles it.
    pub parts: Option<Parts>,
}

impl Seen {
    /// What `item` shows, its files hashed by `sha`. None for anything an early yes is never
    /// about: a film or text, one nobody is asked to look at, a changed one that does not say what
    /// comparing it found, and one whose files are not all known or do not fit how it changed.
    pub fn of(item: &Item, sha: impl Fn(&str) -> Option<String>) -> Option<Seen> {
        if item.kind != STILL || !item.to_look_at() {
            return None;
        }
        let (before, after) = match (item.change, &item.before, &item.after) {
            (Change::Changed, Some(before), Some(after)) => (Some(sha(before)?), Some(sha(after)?)),
            (Change::New, None, Some(after)) => (None, Some(sha(after)?)),
            (Change::Gone, Some(before), None) => (Some(sha(before)?), None),
            _ => return None,
        };
        if item.change == Change::Changed && item.comparison.is_none() {
            return None;
        }
        Some(Seen {
            change: item.change,
            before,
            after,
            comparison: item.comparison.clone(),
            summary: item.summary.clone(),
            parts: item.parts.clone(),
        })
    }

    /// Whether who looked at this one saw all that changed on `other` too
    /// ([`Comparison::shows`]), so a yes on it may answer for the other.
    pub fn shows(&self, other: &Seen) -> bool {
        self.comparison
            .as_ref()
            .zip(other.comparison.as_ref())
            .is_some_and(|(seen, other)| seen.shows(other))
    }

    /// Its content key, as [`crate::review::key`] names the picture.
    pub fn key(&self) -> String {
        match (&self.after, &self.before) {
            (Some(after), _) => after.clone(),
            (None, before) => format!("gone:{}", before.as_deref().unwrap_or_default()),
        }
    }
}

/// A person's early yes on one still of a work.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "EarlyYes"))]
pub struct Early {
    /// The check that took the picture.
    pub check: String,
    /// The picture's name in its look.
    pub picture: String,
    /// What the picture showed, as [`crate::review::key`] names it.
    pub key: String,
    /// The picture of the same check they looked at in this one's place, when one look answered
    /// for both: it counts only with their yes on that one, and is taken back with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looked: Option<String>,
    /// Their GitHub login.
    pub by: String,
    /// When, in seconds since the epoch.
    pub at: f64,
    /// The local run they gave it on.
    pub run: String,
    /// The commit that run was of.
    pub head: String,
    /// The CI runs it counts for: each took exactly the same pictures itself, and as it ended
    /// GitHub said the person may still write the repository.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counted: Vec<String>,
}

impl Early {
    /// The verdict it is once it counts: the person's, on the local run they gave it on.
    pub fn verdict(&self) -> Verdict {
        Verdict {
            check: self.check.clone(),
            picture: self.picture.clone(),
            key: self.key.clone(),
            by: self.by.clone(),
            at: self.at,
            run: self.run.clone(),
            head: self.head.clone(),
        }
    }

    /// Whether it counts for picture `name` of check `check`, now `key`, in run `run`.
    pub fn counts(&self, run: &str, (check, name, key): (&str, &str, &str)) -> bool {
        self.check == check
            && self.picture == name
            && self.key == key
            && self.counted.iter().any(|r| r == run)
    }
}
