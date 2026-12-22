//! The tests that passed on the base commit and no longer run: lost, or skipped now. A test
//! that got a new name is neither, so a lost test is matched with a new one of nearly the same
//! name, one to one, and the pair is kept for whoever wants to check it.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::Case;

/// What became of the tests of one check that passed on the base commit and do not run now.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Gone {
    /// Those that are nowhere in the run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<String>,
    /// Those the runner skipped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<String>,
    /// Those that count as renamed, which nobody is warned of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub renamed: Vec<Renamed>,
}

/// A test that is gone and the new one it counts as.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Renamed {
    /// Its name on the base commit.
    pub from: String,
    /// Its name now.
    pub to: String,
}

/// The tests one run of a check named: each case that ran, and the names of the skipped ones.
#[derive(Clone, Copy, Debug)]
pub struct Named<'a> {
    /// Those that ran.
    pub cases: &'a [Case],
    /// Those it skipped.
    pub skipped: &'a [String],
}

/// The least share of two names that must be the same for one to count as the other. In this
/// repository's own history every pair at 0.76 or more was a rename, and hardly any at 0.69 or
/// less.
const ALIKE: f64 = 0.75;

impl Gone {
    /// What became of the tests that passed in `before` and do not run in `now`, two runs of
    /// one check on one platform. None when each still runs, and when either names no test,
    /// since then nothing says which ran.
    #[must_use]
    pub fn of(before: Named<'_>, now: Named<'_>) -> Option<Gone> {
        if now.cases.is_empty() {
            return None;
        }
        let mut here = Names::of(now.cases.iter().map(|c| c.name.as_str()));
        let mut skipped = Names::of(now.skipped.iter().map(String::as_str));
        let mut gone = Gone::default();
        let mut lost = Vec::new();
        for case in before.cases {
            if here.take(&case.name) {
                continue;
            }
            if skipped.take(&case.name) {
                gone.skipped.push(case.name.clone());
            } else {
                lost.push(case.name.as_str());
            }
        }
        // A test the base commit skipped is not new.
        for name in before.skipped {
            here.take(name);
        }
        let new = here.left();
        let pairs = pairs(&lost, &new);
        for (i, name) in lost.into_iter().enumerate() {
            match pairs.get(&i).and_then(|j| new.get(*j)) {
                Some(to) => gone.renamed.push(Renamed {
                    from: name.into(),
                    to: (*to).into(),
                }),
                None => gone.lost.push(name.into()),
            }
        }
        (gone != Gone::default()).then_some(gone)
    }

    /// Each pair that counts as renamed in a line of the check called `check`, the first few.
    #[must_use]
    pub fn renames(&self, check: &str) -> Vec<String> {
        const SHOWN: usize = 10;
        let mut lines: Vec<String> = self
            .renamed
            .iter()
            .take(SHOWN)
            .map(|r| format!("{check}: `{}` counts as renamed to `{}`", r.from, r.to))
            .collect();
        if let Some(more) = self.renamed.len().checked_sub(SHOWN).filter(|n| *n > 0) {
            lines.push(format!(
                "{check}: {more} more count as renamed; proof.json names each"
            ));
        }
        lines
    }
}

/// Names with how often each is there: two tests may share one.
struct Names<'a>(BTreeMap<&'a str, usize>);

impl<'a> Names<'a> {
    fn of(names: impl Iterator<Item = &'a str>) -> Names<'a> {
        let mut all = BTreeMap::new();
        for name in names {
            *all.entry(name).or_insert(0) += 1;
        }
        Names(all)
    }

    /// Takes one test called `name` out, if one is left.
    fn take(&mut self, name: &str) -> bool {
        match self.0.get_mut(name) {
            Some(n) if *n > 0 => {
                *n -= 1;
                true
            }
            _ => false,
        }
    }

    fn left(self) -> Vec<&'a str> {
        self.0
            .into_iter()
            .flat_map(|(name, n)| std::iter::repeat_n(name, n))
            .collect()
    }
}

/// A name as it is compared: its class, and the test's own part, with every number (a line, a
/// time, a hash) as `#`, since those change from run to run.
struct Shape {
    class: String,
    own: String,
    pieces: BTreeSet<(char, char)>,
}

impl Shape {
    fn of(name: &str) -> Shape {
        let mut plain = String::new();
        let mut word = String::new();
        let end = |word: &mut String, plain: &mut String| {
            let digits = word.chars().any(|c| c.is_ascii_digit());
            let hex = word.len() >= 6 && word.chars().all(|c| c.is_ascii_hexdigit());
            if digits && hex {
                plain.push('#');
            } else {
                let mut number = false;
                for c in word.chars() {
                    if !c.is_ascii_digit() {
                        plain.extend(c.to_lowercase());
                    } else if !number {
                        plain.push('#');
                    }
                    number = c.is_ascii_digit();
                }
            }
            word.clear();
        };
        for c in name.chars() {
            if c.is_alphanumeric() {
                word.push(c);
            } else {
                end(&mut word, &mut plain);
                plain.push(c);
            }
        }
        end(&mut word, &mut plain);
        let (class, own) = plain.rsplit_once("::").unwrap_or(("", &plain));
        Shape {
            class: class.into(),
            own: own.into(),
            pieces: own.chars().zip(own.chars().skip(1)).collect(),
        }
    }

    /// How much two names are the same, from 0 to 1, and more for the same own part (a test
    /// that moved) or the same class.
    fn alike(&self, other: &Shape) -> Option<f64> {
        let same = if self.own == other.own {
            2.0
        } else {
            let both = self.pieces.intersection(&other.pieces).count();
            let all = self.pieces.len() + other.pieces.len();
            #[expect(clippy::cast_precision_loss, reason = "a share of a name's letters")]
            let share = 2.0 * both as f64 / all.max(1) as f64;
            share
        };
        let class = if self.class == other.class { 0.5 } else { 0.0 };
        (same >= ALIKE).then_some(same + class)
    }
}

/// Which of `new` each of `lost` counts as, the most alike first, each used once.
fn pairs(lost: &[&str], new: &[&str]) -> BTreeMap<usize, usize> {
    let shapes = |names: &[&str]| -> Vec<Shape> { names.iter().map(|n| Shape::of(n)).collect() };
    let (lost, new) = (shapes(lost), shapes(new));
    let mut all: Vec<(f64, usize, usize)> = Vec::new();
    for (i, a) in lost.iter().enumerate() {
        for (j, b) in new.iter().enumerate() {
            all.extend(a.alike(b).map(|same| (same, i, j)));
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut found = BTreeMap::new();
    let mut used = BTreeSet::new();
    for (_, i, j) in all {
        if !found.contains_key(&i) && used.insert(j) {
            found.insert(i, j);
        }
    }
    found
}
