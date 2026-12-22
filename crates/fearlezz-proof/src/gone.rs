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
        let mut families: BTreeMap<Shape, Family<'_>> = BTreeMap::new();
        for case in before.cases {
            let name = case.name.as_str();
            families.entry(Shape::of(name)).or_default().ran.push(name);
        }
        for name in before.skipped {
            families
                .entry(Shape::of(name))
                .or_default()
                .skipped
                .push(name);
        }
        for case in now.cases {
            let name = case.name.as_str();
            families.entry(Shape::of(name)).or_default().runs.push(name);
        }
        for name in now.skipped {
            families
                .entry(Shape::of(name))
                .or_default()
                .skips
                .push(name);
        }
        let mut gone = Gone::default();
        let (mut lost, mut new, mut skips) = (Vec::new(), Vec::new(), Vec::new());
        for (shape, family) in &families {
            let left = family.settle(&mut gone);
            lost.extend(left.lost.into_iter().map(|name| (name, shape)));
            new.extend(left.new.into_iter().map(|name| (name, shape)));
            skips.extend(left.skips.into_iter().map(|name| (name, shape)));
        }
        // A test that still runs goes before one that is skipped.
        let running = new.len();
        new.append(&mut skips);
        let pairs = Found::of(&lost, &new);
        for (i, (name, _)) in lost.into_iter().enumerate() {
            let to = pairs.of.get(&i).and_then(|j| Some((*j, new.get(*j)?.0)));
            match to {
                Some((j, to)) if j < running => gone.renamed.push(Renamed {
                    from: name.into(),
                    to: to.into(),
                }),
                Some(_) => gone.skipped.push(name.into()),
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
}

/// The tests of both runs whose names are the same but for their numbers. A number may be a
/// line or a place in a table, which an edit elsewhere shifts onto another test's, so how many
/// there are says whether one is gone, and the exact names only say which to name.
#[derive(Default)]
struct Family<'a> {
    ran: Vec<&'a str>,
    skipped: Vec<&'a str>,
    runs: Vec<&'a str>,
    skips: Vec<&'a str>,
}

/// What one family leaves for the others: its tests that are gone, and those that are new.
struct Left<'a> {
    lost: Vec<&'a str>,
    new: Vec<&'a str>,
    skips: Vec<&'a str>,
}

/// The names of `these` that are not in `those`, one taken for each.
fn beyond<'a>(these: &[&'a str], those: &[&'a str]) -> Vec<&'a str> {
    let mut those = Names::of(those.iter().copied());
    let these = these.iter().copied();
    these.filter(|name| !those.take(name)).collect()
}

impl<'a> Family<'a> {
    /// Notes in `gone` what this family alone explains.
    fn settle(&self, gone: &mut Gone) -> Left<'a> {
        let was = beyond(&self.ran, &self.runs);
        let mut new = beyond(&self.runs, &self.ran);
        let mut skips = beyond(&self.skips, &self.skipped);
        let more = self.skips.len().saturating_sub(self.skipped.len());

        // Those skipped under their own name are named first.
        let mut open = Names::of(skips.iter().copied());
        let (mut gone_first, mut others) = (Vec::new(), Vec::new());
        for name in was {
            if gone_first.len() < more && open.take(name) {
                gone_first.push(name);
            } else {
                others.push(name);
            }
        }
        skips = beyond(&skips, &gone_first);
        let fewer = self.ran.len().saturating_sub(self.runs.len());
        let skipped = more.min(fewer.max(gone_first.len()));
        gone_first.append(&mut others);
        let mut lost = gone_first.split_off(skipped);
        gone.skipped
            .extend(gone_first.into_iter().map(String::from));
        skips.truncate(more - skipped);

        let same = lost.len().min(new.len());
        for (from, to) in lost.drain(..same).zip(new.drain(..same)) {
            gone.renamed.push(Renamed {
                from: from.into(),
                to: to.into(),
            });
        }
        // A test the base commit skipped is not new.
        let woken = self.skipped.len().saturating_sub(self.skips.len());
        new.drain(..woken.min(new.len()));
        Left { lost, new, skips }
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
    let hex = |text: &str| text.chars().all(|c| c.is_ascii_hexdigit());
    let digits = word.contains(|c: char| c.is_ascii_digit());
    if digits && word.len() >= 6 && hex(word.strip_prefix("0x").unwrap_or(word)) {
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

/// A name's class and the test's own part, which starts after the last `::` that is not in the
/// brackets of its parameters, such as the address in `connects[::1]`.
fn split(name: &str) -> (&str, &str) {
    let mut depth = 0_usize;
    let mut parts = ("", name);
    for (i, c) in name.char_indices() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => {
                let (class, rest) = name.split_at(i);
                if let Some(own) = rest.strip_prefix("::") {
                    parts = (class, own);
                }
            }
            _ => {}
        }
    }
    parts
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
        let (class, own) = split(&all);
        let mut pieces: Vec<(char, char)> = own.chars().zip(own.chars().skip(1)).collect();
        pieces.sort_unstable();
        pieces.dedup();
        Shape {
            class: class.into(),
            own: own.into(),
            pieces,
        }
    }

    /// Whether its own part says more than the values a test ran with, such as `[1] 5, 6`.
    fn says(&self) -> bool {
        self.own.contains(char::is_alphabetic)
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

    /// Pairs the lost tests with the new ones of other families: first the same own name (a test
    /// that moved), then the same but for its numbers, then the most alike, one of its own
    /// class before another.
    fn of(lost: &[(&str, &Shape)], new: &[(&str, &Shape)]) -> Found {
        let mut found = Found::default();
        found.same(lost, new, |(name, _)| Some(split(name).1));
        found.same(lost, new, |(_, shape)| shape.says().then_some(&*shape.own));
        let lost: Vec<(usize, &Shape)> = lost
            .iter()
            .enumerate()
            .filter(|(i, (_, shape))| shape.says() && !found.of.contains_key(i))
            .map(|(i, (_, shape))| (i, *shape))
            .collect();
        let new: Vec<(usize, &Shape)> = new
            .iter()
            .enumerate()
            .filter(|(j, (_, shape))| shape.says() && !found.used.contains(j))
            .map(|(j, (_, shape))| (j, *shape))
            .collect();
        if lost.len().saturating_mul(new.len()) > COMPARED {
            return found;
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
            found.pair(i, j);
        }
        found
    }

    /// Pairs what is left of both lists with the same key, in order.
    fn same<'a>(
        &mut self,
        lost: &[(&'a str, &'a Shape)],
        new: &[(&'a str, &'a Shape)],
        key: impl Fn(&(&'a str, &'a Shape)) -> Option<&'a str>,
    ) {
        let mut left: BTreeMap<&str, VecDeque<usize>> = BTreeMap::new();
        for (j, test) in new.iter().enumerate() {
            if let Some(key) = key(test).filter(|_| !self.used.contains(&j)) {
                left.entry(key).or_default().push_back(j);
            }
        }
        for (i, test) in lost.iter().enumerate() {
            if !self.of.contains_key(&i)
                && let Some(j) = key(test)
                    .and_then(|key| left.get_mut(key))
                    .and_then(VecDeque::pop_front)
            {
                self.pair(i, j);
            }
        }
    }
}
