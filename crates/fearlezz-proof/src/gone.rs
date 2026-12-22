//! The tests that passed on the base commit and no longer run: lost, or skipped now. A test
//! that got a new name is neither, so a lost test is matched with a new one of nearly the same
//! name, one to one, and the pair is kept for whoever wants to check it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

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

/// The tests one run of a check named.
#[derive(Clone, Copy, Debug)]
pub struct Named<'a> {
    /// How many ran.
    pub count: Option<u64>,
    /// Those that ran.
    pub cases: &'a [Case],
    /// Those it skipped.
    pub skipped: &'a [String],
}

/// The least share of two names that must be the same for one to count as the other. In this
/// repository's own history every pair at 0.76 or more was a rename, and hardly any at 0.69 or
/// less.
const ALIKE: f64 = 0.75;

impl Named<'_> {
    /// Whether it names every test that ran. Another program's output can cut into the line
    /// that names one, and a test nobody named is not gone.
    fn all(&self) -> bool {
        !self.cases.is_empty() && u64::try_from(self.cases.len()).ok() == self.count
    }
}

impl Gone {
    /// What became of the tests that passed in `before` and do not run in `now`, two runs of
    /// one check on one platform. None when each still runs, and when either does not name every
    /// test it ran, since then nothing says which did.
    #[must_use]
    pub fn of(before: Named<'_>, now: Named<'_>) -> Option<Gone> {
        if !before.all() || !now.all() {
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
        // A test the base commit skipped is not new, nor newly skipped, also when a number in
        // its name changed, such as its line.
        let mut before_skips = Vec::new();
        for name in before.skipped {
            if !skipped.take(name) && !here.take(name) {
                before_skips.push(name.as_str());
            }
        }
        let (new, skips) = (here.left(), skipped.left());
        let (was_skipped, is) = (shapes(&before_skips), shapes(&new));
        let (was, skips) = (shapes(&lost), shapes(&skips));
        let mut old = Found::default();
        old.same(was_skipped.iter(), skips.iter());
        let mut pairs = Found::default();
        pairs.same(was.iter(), is.iter());
        let mut now_skipped = Found {
            used: old.used,
            ..Found::default()
        };
        // A test that still runs is not the skipped one beside it.
        now_skipped.same(
            was.iter()
                .enumerate()
                .map(|(i, s)| (pairs.of.contains_key(&i), s)),
            skips.iter().map(|s| (false, s)),
        );
        pairs.alike(&lost, &new, (&was, &is), &now_skipped);
        for (i, name) in lost.into_iter().enumerate() {
            if now_skipped.of.contains_key(&i) {
                gone.skipped.push(name.into());
            } else if let Some(to) = pairs.of.get(&i).and_then(|j| new.get(*j)) {
                gone.renamed.push(Renamed {
                    from: name.into(),
                    to: (*to).into(),
                });
            } else {
                gone.lost.push(name.into());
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
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    class: String,
    own: String,
    /// Each two letters in a row of its own part, sorted, each once.
    pieces: Vec<(char, char)>,
}

/// How long a UUID is, such as `3f2504e0-4f89-11d3-9a0c-0305e82c3301`.
const UUID: usize = 36;

fn is_uuid(text: &[char]) -> bool {
    text.len() == UUID
        && text.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// `word` with each number in it as `#`, and a hash as one.
fn plain(word: &str) -> String {
    let digits = word.contains(|c: char| c.is_ascii_digit());
    if digits && word.len() >= 6 && word.chars().all(|c| c.is_ascii_hexdigit()) {
        return "#".into();
    }
    let mut out = String::new();
    for c in word.chars() {
        if !c.is_ascii_digit() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('#') {
            out.push('#');
        }
    }
    out
}

impl Shape {
    fn of(name: &str) -> Shape {
        let chars: Vec<char> = name.chars().collect();
        let mut all = String::new();
        let mut word = String::new();
        let mut at = 0;
        while let Some(c) = chars.get(at) {
            if word.is_empty() && chars.get(at..at + UUID).is_some_and(is_uuid) {
                all.push('#');
                at += UUID;
                continue;
            }
            if c.is_alphanumeric() {
                word.push(*c);
            } else {
                all.push_str(&plain(&std::mem::take(&mut word)));
                all.push(*c);
            }
            at += 1;
        }
        all.push_str(&plain(&word));
        let (class, own) = all.rsplit_once("::").unwrap_or(("", &all));
        let mut pieces: Vec<(char, char)> = own.chars().zip(own.chars().skip(1)).collect();
        pieces.sort_unstable();
        pieces.dedup();
        Shape {
            class: class.into(),
            own: own.into(),
            pieces,
        }
    }

    /// How much two own parts are the same, from 0 to 1.
    fn alike(&self, other: &Shape) -> f64 {
        let (mut a, mut b) = (
            self.pieces.iter().peekable(),
            other.pieces.iter().peekable(),
        );
        let mut both = 0_u32;
        while let (Some(x), Some(y)) = (a.peek(), b.peek()) {
            let order = x.cmp(y);
            both += u32::from(order.is_eq());
            if order.is_le() {
                a.next();
            }
            if order.is_ge() {
                b.next();
            }
        }
        let all = u32::try_from(self.pieces.len() + other.pieces.len()).unwrap_or(u32::MAX);
        2.0 * f64::from(both) / f64::from(all.max(1))
    }
}

/// The most pairs of names compared letter by letter, since comparing more would hold up the
/// run. Where thousands of tests went and thousands of other names came, they are told as lost.
const COMPARED: usize = 4_000_000;

fn shapes(names: &[&str]) -> Vec<Shape> {
    names.iter().map(|n| Shape::of(n)).collect()
}

/// Which name of one list counts as which of another, each used once.
#[derive(Default)]
struct Found {
    /// By the place of the first, that of the second.
    of: BTreeMap<usize, usize>,
    used: BTreeSet<usize>,
}

impl Found {
    fn pair(&mut self, i: usize, j: usize) {
        if !self.of.contains_key(&i) && self.used.insert(j) {
            self.of.insert(i, j);
        }
    }

    /// Pairs what is left of the lost tests with the new ones: first the same own name (a test
    /// that moved), then the same but for its numbers, then the most alike, one of its own
    /// class before another. None that is `skipped` now.
    fn alike(
        &mut self,
        lost: &[&str],
        new: &[&str],
        (was, is): (&[Shape], &[Shape]),
        skipped: &Found,
    ) {
        fn own<'a>(name: &&'a str) -> &'a str {
            name.rsplit_once("::").map_or(name, |(_, own)| own)
        }
        let gone = |i: usize| !skipped.of.contains_key(&i);
        let still = |(i, key)| gone(i).then_some(key);
        self.same(
            lost.iter().map(own).enumerate().map(still),
            new.iter().map(|n| Some(own(n))),
        );
        self.same(
            was.iter()
                .map(|s| &s.own)
                .enumerate()
                .map(|(i, k)| gone(i).then_some(k)),
            is.iter().map(|s| Some(&s.own)),
        );
        let lost: Vec<(usize, &Shape)> = was
            .iter()
            .enumerate()
            .filter(|(i, _)| gone(*i) && !self.of.contains_key(i))
            .collect();
        let new: Vec<(usize, &Shape)> = is
            .iter()
            .enumerate()
            .filter(|(j, _)| !self.used.contains(j))
            .collect();
        if lost.len().saturating_mul(new.len()) > COMPARED {
            return;
        }
        let mut all: Vec<(bool, f64, usize, usize)> = Vec::new();
        for (i, a) in &lost {
            for (j, b) in &new {
                let same = a.alike(b);
                if same >= ALIKE {
                    all.push((a.class == b.class, same, *i, *j));
                }
            }
        }
        all.sort_by(|a, b| {
            let better = b.0.cmp(&a.0).then(b.1.total_cmp(&a.1));
            better.then((a.2, a.3).cmp(&(b.2, b.3)))
        });
        for (_, _, i, j) in all {
            self.pair(i, j);
        }
    }

    /// Pairs what is left of both lists with the same key, in order.
    fn same<K: Ord>(&mut self, lost: impl Iterator<Item = K>, new: impl Iterator<Item = K>) {
        let mut left: BTreeMap<K, VecDeque<usize>> = BTreeMap::new();
        for (j, key) in new.enumerate().filter(|(j, _)| !self.used.contains(j)) {
            left.entry(key).or_default().push_back(j);
        }
        for (i, key) in lost.enumerate() {
            if !self.of.contains_key(&i)
                && let Some(j) = left.get_mut(&key).and_then(VecDeque::pop_front)
            {
                self.pair(i, j);
            }
        }
    }
}
