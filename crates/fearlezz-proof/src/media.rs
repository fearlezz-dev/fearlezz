//! How a still or film compares with the one on the base commit.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// A box in full resolution pixels: x0, y0, x1, y1 with x1 and y1 exclusive.
pub type Box4 = [u32; 4];

/// What comparing two pictures found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "Likeness"))]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The same pictures.
    Same,
    /// Same pictures, different timing.
    Timing,
    /// Other pictures.
    Changed,
}

/// A stretch of the films where the pictures differ.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Moment {
    /// Start and end in the before film, in seconds.
    pub before: (f64, f64),
    /// Start and end in the after film, in seconds.
    pub after: (f64, f64),
    /// Where they differ.
    #[serde(rename = "box")]
    pub area: Box4,
    /// How many pixels differ.
    pub px: usize,
}

/// How far a change may lie outside a moment that covers it, in seconds: what a said moment may
/// read late.
const SLACK_S: f64 = 0.1;

/// The same in pixels: compression moves the edge of a box a little.
const SLACK_PX: u32 = 8;

impl Moment {
    /// Whether `other`, a moment of a comparison with the same before film, lies within this one:
    /// in the same place, at the same time of that film, and in the after films no further apart
    /// than a film may be late. Never one that ends before it starts.
    pub fn covers(&self, other: &Moment) -> bool {
        let time = |(from, to): (f64, f64), (start, end): (f64, f64), slack: f64| {
            start <= end && start >= from - slack && end <= to + slack
        };
        let [x0, y0, x1, y1] = self.area;
        let [left, top, right, bottom] = other.area;
        time(self.before, other.before, SLACK_S)
            && time(self.after, other.after, TIMING_BUDGET)
            && left <= right
            && top <= bottom
            && left.saturating_add(SLACK_PX) >= x0
            && top.saturating_add(SLACK_PX) >= y0
            && right <= x1.saturating_add(SLACK_PX)
            && bottom <= y1.saturating_add(SLACK_PX)
    }
}

/// One matched pair of states.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Pair {
    /// The state's index in the before film.
    pub before: usize,
    /// The state's index in the after film.
    pub after: usize,
    /// Frame index of the state in the before film.
    pub before_frame: usize,
    /// Frame index of the state in the after film.
    pub after_frame: usize,
    /// Start time of the state in the before film, in seconds.
    pub before_at: f64,
    /// Start time of the state in the after film, in seconds.
    pub after_at: f64,
    /// How many pixels differ.
    pub px: usize,
    /// Where they differ.
    pub boxes: Vec<Box4>,
}

/// Everything comparing a still or film with its before found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Comparison {
    /// What it comes to.
    pub verdict: Verdict,
    /// A still rather than a film.
    pub still: bool,
    /// Width and height before.
    pub size_before: (usize, usize),
    /// Width and height after.
    pub size_after: (usize, usize),
    /// Length of the before film, in seconds.
    pub total_before: f64,
    /// Length of the after film, in seconds.
    pub total_after: f64,
    /// The largest shift of a held state, in seconds, and where it is in the before film.
    pub max_shift: f64,
    /// Where the largest shift is in the before film, in seconds.
    pub max_shift_at: Option<f64>,
    /// How much longer the after film runs past what its end is timed from (its last anchor
    /// or free span) than the before film, in seconds. None for a still, and from a CLI that
    /// did not write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<f64>,
    /// How much longer the after film runs than the before film outside the time their checks
    /// called free, such as a load, in seconds. None for a still, and from a CLI that did not
    /// write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longer: Option<f64>,
    /// How many stable states the before film holds.
    pub states_before: usize,
    /// How many stable states the after film holds.
    pub states_after: usize,
    /// Where the pictures differ.
    pub moments: Vec<Moment>,
    /// The states matched between the films.
    pub pairs: Vec<Pair>,
    /// The films' marks differ: one has a mark or span the other does not, or in another order.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub marks_changed: bool,
    /// The films' one timeline, aligned at their marks: a section from each anchor to the next,
    /// in order. States are only matched within one section, and a page plays the films on it,
    /// so what plays side by side is what was compared. Empty for stills.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timeline: Vec<Section>,
    /// The slow change under a changed still's background, such as a theme's tint, keyed by its
    /// most common before and after colour: split off so the change on top of it is keyed apart.
    /// None for a film, a still without one, and from a CLI that did not write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<Key>,
    /// What a changed still's change is made of once its tint is split off: each box of it with
    /// its key. They say where and roughly what, never that two stills show the same change:
    /// other words in the same colours have the same key. Empty for a film, a still of another
    /// size, and from a CLI that did not write it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    /// Everything that changed on a changed still, one spot after another: every pixel that is
    /// not equal is in one of them, also what `pairs` does not count, such as smoothing. Which
    /// stills one look answers for is read from them ([`same_change`]). Empty for a film, a
    /// still of another size or whose marks changed, and from a CLI that did not write it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spots: Vec<Spot>,
}

/// One thing that changed on a still.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Spot {
    /// What changed, as one word: a hash of the exact pixels of its boxes and of what is beside
    /// the change, before and after, and of how its boxes lie to each other. The same word is
    /// the same change, wherever it is on the page and whatever stands further off.
    pub change: String,
    /// Where it is: one box, or several that may be the ends of one move, since a thing that moved
    /// went in one place and came in another.
    pub boxes: Vec<Box4>,
}

/// One box of a still's change and its key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ChangePart"))]
pub struct Part {
    /// Where it is.
    #[serde(rename = "box")]
    pub area: Box4,
    /// What it changes.
    pub key: Key,
}

/// What one part of a change changes: the most common colour of its changed pixels before and
/// after, each channel cut to 16 levels (red, green, blue before, then after). Written as six hex
/// digits, one per channel, such as `c0000c` for red turned blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "string"))]
pub struct Key(pub [u8; 6]);

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.iter().try_for_each(|v| write!(f, "{v:x}"))
    }
}

impl std::str::FromStr for Key {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || format!("a change key is six lowercase hex digits, not {s:?}");
        let digits: Vec<u8> = s
            .chars()
            .map(|c| match c {
                '0'..='9' | 'a'..='f' => c.to_digit(16).and_then(|d| u8::try_from(d).ok()),
                _ => None,
            })
            .collect::<Option<_>>()
            .ok_or_else(bad)?;
        Ok(Key(digits.try_into().map_err(|_| bad())?))
    }
}

impl Serialize for Key {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

/// Which changed stills one look answers for, so a person judges them once: each group is the
/// still to look at and then the others, on which nothing changed that did not change the same
/// on that one ([`Comparison::shows`]), so who looked at the first saw all that changed.
///
/// The stills on which most changed come first, so the fewest are looked at. A still that does
/// not say its spots (a film, a still of another size, one that is not changed or whose marks
/// changed, or one from an older CLI) joins nothing.
/// Each group has two members or more, as indexes into `comparisons`, in the order of the still
/// to look at.
#[must_use]
pub fn same_change(comparisons: &[Option<&Comparison>]) -> Vec<Vec<usize>> {
    let mut left: Vec<(usize, Laid<'_>)> = comparisons
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Some((i, Laid::of((*c)?)?)))
        .collect();
    // Stable, so of two on which as much changed the first is looked at.
    left.sort_by_key(|(_, c)| std::cmp::Reverse(c.spots.len()));
    let mut groups = Vec::new();
    while !left.is_empty() {
        let (first, shown) = left.remove(0);
        let (mut others, rest): (Vec<_>, Vec<_>) =
            left.into_iter().partition(|(_, c)| shown.shows(c));
        left = rest;
        others.sort_by_key(|(i, _)| *i);
        if !others.is_empty() {
            groups.push(
                std::iter::once(first)
                    .chain(others.into_iter().map(|(i, _)| i))
                    .collect::<Vec<_>>(),
            );
        }
    }
    groups.sort();
    groups
}

/// The spots of a changed still by what they say, each with the corner of its first box.
struct Laid<'a> {
    spots: Vec<(&'a str, (i64, i64))>,
    at: HashMap<&'a str, HashSet<(i64, i64)>>,
}

impl<'a> Laid<'a> {
    /// None for a comparison that is no changed still or does not say its spots.
    fn of(c: &'a Comparison) -> Option<Laid<'a>> {
        if !c.still || c.verdict != Verdict::Changed || c.spots.is_empty() {
            return None;
        }
        let corner = |s: &'a Spot| {
            let [x, y, ..] = s.boxes.first()?;
            Some((s.change.as_str(), (i64::from(*x), i64::from(*y))))
        };
        let spots: Vec<_> = c.spots.iter().map(corner).collect::<Option<_>>()?;
        let mut at: HashMap<_, HashSet<_>> = HashMap::new();
        for (change, corner) in &spots {
            at.entry(*change).or_default().insert(*corner);
        }
        Some(Laid { spots, at })
    }

    /// Whether every spot of `other` is here, all moved by the same distance.
    fn shows(&self, other: &Laid<'_>) -> bool {
        if other.spots.len() > self.spots.len()
            || other.at.keys().any(|change| !self.at.contains_key(change))
        {
            return false;
        }
        let Some((change, (x, y))) = other.spots.first() else {
            return false;
        };
        self.at.get(change).is_some_and(|places| {
            places.iter().any(|(to_x, to_y)| {
                let (dx, dy) = (to_x - x, to_y - y);
                other.spots.iter().all(|(change, (x, y))| {
                    self.at
                        .get(change)
                        .is_some_and(|at| at.contains(&(x + dx, y + dy)))
                })
            })
        })
    }
}

/// How late a film with the same pictures may come, in seconds, before a person looks at it:
/// within it, timing is noise from run to run (an animation or a load starting a little
/// later); past it, the film is slower in a way a person may care about.
pub const TIMING_BUDGET: f64 = 1.0;

impl Comparison {
    /// Whether all that changed on `other` changed the same on this still and lies the same to
    /// each other there, so who looked at this one has seen it. Never when either does not say
    /// its spots.
    #[must_use]
    pub fn shows(&self, other: &Comparison) -> bool {
        Laid::of(self)
            .zip(Laid::of(other))
            .is_some_and(|(seen, other)| seen.shows(&other))
    }

    /// Whether its timing differs by no more than [`TIMING_BUDGET`]: in each held state, in
    /// how long it runs past its last anchor, and in how long it runs outside free spans, since
    /// each section between marks may come a little late and add up. Unknown, so never within
    /// it, while its tail is not known.
    pub fn within_budget(&self) -> bool {
        let within = |s: f64| s.abs() <= TIMING_BUDGET;
        let longer = self.longer.unwrap_or(self.total_after - self.total_before);
        self.tail
            .is_some_and(|t| within(t) && within(self.max_shift) && within(longer))
    }

    /// Whether it compares two films that can surely be laid beside each other: of one size,
    /// with the same marks, and neither later than a film may be.
    pub(crate) fn is_sure(&self) -> bool {
        !self.still
            && !self.marks_changed
            && self.size_before == self.size_after
            && self.within_budget()
    }
}

/// One section of two films' timeline, between two anchors their checks marked (or a film's
/// start or end): where it starts on the timeline, how long it lasts, and what each film shows
/// in it. Its length is the longer film's stretch; the shorter one has no footage for the rest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Section {
    /// Where it starts on the timeline, in seconds.
    pub at: f64,
    /// How long it lasts, in seconds.
    pub length: f64,
    /// What the before film shows in it.
    pub before: Footage,
    /// What the after film shows in it.
    pub after: Footage,
}

/// The stretch of one film a section shows: from `from` to `to` in the film's own seconds,
/// starting `delay` seconds into the section. Before it starts the film holds its frame at
/// `from`, and once it ends its frame at `to`: it has no footage there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Footage {
    /// Where it starts in the film, in seconds.
    pub from: f64,
    /// Where it ends in the film, in seconds.
    pub to: f64,
    /// How long into the section it starts, in seconds.
    pub delay: f64,
}

/// What a check said happened in a film, as it recorded it: marks at moments, and spans of time
/// with how their timing counts. Two films are timed from their marks rather than from their
/// start, so a run that loads slower or waits longer on an answer is not a retime.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Marks {
    /// Moments, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    /// Spans of time, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<Span>,
}

/// A moment of a film a check named, such as `pressed y`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Mark {
    /// What happened, as the check wrote it.
    pub name: String,
    /// Seconds into the film.
    pub at: f64,
    /// Only for timing, not drawn on the film's timeline.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

/// A stretch of a film a check named, such as `loading`, and how its timing counts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Span {
    /// What happens in it, as the check wrote it.
    pub name: String,
    /// Seconds into the film it starts.
    pub start: f64,
    /// Seconds into the film it ends.
    pub end: f64,
    /// How its timing counts: the same by default.
    #[serde(default)]
    pub timing: Timing,
}

/// How a span's timing counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Timing {
    /// Its states start as long after its start as before, as everywhere a span does not cover.
    #[default]
    Same,
    /// It takes as long as it takes and looks different each time, such as loading or a fade:
    /// only the state it ends on is compared, its timing is not, and what comes after it is
    /// timed from its end. It is no anchor, so a film may have more or fewer of them.
    Free,
}

impl Marks {
    /// Whether a check said nothing about its film.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.marks.is_empty() && self.spans.is_empty()
    }

    /// The moments a film is timed from, in order: each mark, and each start and end of a span
    /// whose timing is the same. A free span is none, since how often one happens is free too.
    #[must_use]
    pub fn anchors(&self) -> Vec<(String, f64)> {
        let mut all: Vec<(String, f64)> =
            self.marks.iter().map(|m| (m.name.clone(), m.at)).collect();
        for s in self.spans.iter().filter(|s| s.timing == Timing::Same) {
            all.push((format!("{} starts", s.name), s.start));
            all.push((format!("{} ends", s.name), s.end));
        }
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        all
    }

    /// Whether moment `t` is inside a span whose timing is free.
    #[must_use]
    pub fn free_at(&self, t: f64) -> bool {
        self.spans
            .iter()
            .any(|s| s.timing == Timing::Free && s.start <= t && t < s.end)
    }

    /// Whether the stretch from `start` to `end` lies within one free span, or starts at most
    /// `early` seconds before it, so its pictures are not compared: a state that runs on past a
    /// span's end is the state it ends on.
    #[must_use]
    pub fn free_over(&self, start: f64, end: f64, early: f64) -> bool {
        self.spans
            .iter()
            .any(|s| s.timing == Timing::Free && s.start <= start + early && end <= s.end + 1e-3)
    }

    /// How many of a film's `total` seconds lie in free spans, those in several counted once.
    #[must_use]
    pub fn free_time(&self, total: f64) -> f64 {
        let mut spans: Vec<(f64, f64)> = self
            .spans
            .iter()
            .filter(|s| s.timing == Timing::Free)
            .map(|s| (s.start.max(0.0), s.end.min(total)))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut free, mut to) = (0.0, 0.0f64);
        for (start, end) in spans {
            free += (end - start.max(to)).max(0.0);
            to = to.max(end);
        }
        free
    }

    /// Where the last free span that ended by moment `t` ended, which what follows is timed from.
    #[must_use]
    pub fn freed_by(&self, t: f64) -> Option<f64> {
        self.spans
            .iter()
            .filter(|s| s.timing == Timing::Free && s.end <= t)
            .map(|s| s.end)
            .max_by(f64::total_cmp)
    }
}
