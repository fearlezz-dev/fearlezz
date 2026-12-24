//! Matching two films' states and saying what changed between them.
#![expect(
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    reason = "states are indexed by the matched path, which only names states the films \
              have, and a picture's sides fit in a box's u32"
)]

use std::collections::BTreeMap;

use crate::diff::still_diff;
use crate::film::Window;
use crate::stays::{Side, Stay, stays};
use crate::{Box4, Comparison, Film, Moment, Pair, Reread, State, Verdict};
use fearlezz_proof::media::{Footage, Section};

/// Seconds of timing difference that still count as the same timing.
const TIMING_TOL: f64 = 0.10;
/// Seconds a moment a check said may read later than the frame it shows on: the recorder's
/// first frame comes a little after the check's clock starts, and only that well known.
const SAID_TOL: f64 = 0.10;
/// A state held at least this long is a moment worth checking for timing.
const STABLE_MIN: f64 = 0.15;
/// Changes at most this many seconds apart are one moment.
const JOIN: f64 = 0.10;

/// What leaving a state without a counterpart costs, against a mean gray level of 1 between two
/// thumbnails, both by the seconds they hold.
const SKIP: f32 = 8.0;

/// How much a state weighs when matching: by how long it holds, a second at most, so a brief one
/// is skipped cheaply and one that stays is not.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a second at most fits an f32 as well as a match needs"
)]
fn weight(s: &State) -> f32 {
    (s.dur.min(1.0) + 0.02) as f32
}

/// How far apart two states look: the mean difference of their thumbnails, in gray levels.
fn apart(a: &State, b: &State) -> f32 {
    a.thumb
        .iter()
        .zip(&b.thumb)
        .map(|(p, q)| (p - q).abs())
        .sum::<f32>()
        / a.thumb.len() as f32
}

/// A step of the match of two films' states, each from the states reached before it.
#[derive(Clone, Copy)]
enum Step {
    /// The next state of both films, or the next of one and the same one of the other.
    Both,
    Before,
    After,
    /// A state only one of the films has.
    OnlyBefore,
    OnlyAfter,
}

/// Matches states of two films in order, only where `allowed` says a pair may be: the pairs of
/// (before, after) that cost least. A state may match several of the other film, and one that
/// looks like none is left out.
fn align(a: &[State], b: &[State], allowed: &dyn Fn(usize, usize) -> bool) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![f32::INFINITY; m + 1]; n + 1];
    let mut steps = vec![vec![None; m + 1]; n + 1];
    d[0][0] = 0.0;
    for i in 0..=n {
        for j in 0..=m {
            let mut options = Vec::with_capacity(5);
            if i > 0 && j > 0 && allowed(i - 1, j - 1) {
                let (x, y) = (&a[i - 1], &b[j - 1]);
                let cost = apart(x, y) * (weight(x) + weight(y));
                options.push((d[i - 1][j - 1] + cost, Step::Both));
                options.push((d[i - 1][j] + cost, Step::Before));
                options.push((d[i][j - 1] + cost, Step::After));
            }
            if i > 0 {
                options.push((d[i - 1][j] + SKIP * weight(&a[i - 1]), Step::OnlyBefore));
            }
            if j > 0 {
                options.push((d[i][j - 1] + SKIP * weight(&b[j - 1]), Step::OnlyAfter));
            }
            for (cost, step) in options {
                if cost < d[i][j] {
                    d[i][j] = cost;
                    steps[i][j] = Some(step);
                }
            }
        }
    }
    let (mut i, mut j, mut path) = (n, m, Vec::new());
    while let Some(step) = steps[i][j] {
        if matches!(step, Step::Both | Step::Before | Step::After) {
            path.push((i - 1, j - 1));
        }
        if matches!(step, Step::Both | Step::Before | Step::OnlyBefore) {
            i -= 1;
        }
        if matches!(step, Step::Both | Step::After | Step::OnlyAfter) {
            j -= 1;
        }
    }
    path.reverse();
    path
}

/// The matched `path` with every state in it: one the match left out goes beside the state of
/// the other film reached before it.
fn whole(path: &[(usize, usize)], n: usize, m: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    // The next state of each film that no pair shows yet.
    let (mut i, mut j) = (0, 0);
    for &(x, y) in path.iter().chain(std::iter::once(&(n, m))) {
        while i < x {
            out.push((i, j.max(1) - 1));
            i += 1;
        }
        while j < y {
            out.push((i.max(1) - 1, j));
            j += 1;
        }
        if x < n && y < m {
            out.push((x, y));
            (i, j) = (x + 1, y + 1);
        }
    }
    out
}

/// Compares two films, reading each again through its [`Reread`] for the pixel diffs. Films
/// of different sizes are changed whole, and neither is read again.
///
/// # Errors
///
/// When a second read fails or gives other frames than the first.
pub fn compare<B, A>(
    before: &Film,
    before_again: B,
    after: &Film,
    after_again: A,
) -> Result<Comparison, B::Error>
where
    B: Reread,
    A: Reread<Error = B::Error>,
{
    let still = before.is_still() && after.is_still();
    let mut out = Comparison {
        verdict: Verdict::Same,
        still,
        size_before: (before.w, before.h),
        size_after: (after.w, after.h),
        total_before: round3(before.total),
        total_after: round3(after.total),
        max_shift: 0.0,
        max_shift_at: None,
        tail: None,
        longer: None,
        states_before: before.states.len(),
        states_after: after.states.len(),
        moments: Vec::new(),
        pairs: Vec::new(),
        marks_changed: false,
        timeline: Vec::new(),
        tint: None,
        parts: Vec::new(),
        spots: Vec::new(),
    };
    let clock = Clock::of(before, after);
    out.marks_changed = clock.is_none();
    let clock = clock.unwrap_or_default();
    if !still {
        out.timeline = timeline(&clock.anchors, before.total, after.total);
        out.tail = Some(round3(clock.tail(before.total, after.total)));
        out.longer = Some(round3(timed(after) - timed(before)));
    }
    if before.w != after.w || before.h != after.h {
        out.verdict = Verdict::Changed;
        out.moments.push(Moment {
            before: (0.0, before.total),
            after: (0.0, after.total),
            area: [0, 0, after.w as u32, after.h as u32],
            px: after.w * after.h,
        });
        return Ok(out);
    }
    let (ko, kn) = (&before.states, &after.states);
    // States are matched only within the same section between two anchors: a state that runs
    // across an anchor, or ends just before one by what a said moment may read late, is in both
    // sections it touches.
    let sections = |states: &[State], at: &dyn Fn(&(f64, f64)) -> f64| {
        let of = |t: f64| clock.anchors.iter().filter(|x| at(x) <= t).count();
        states
            .iter()
            .map(|k| {
                let end = (k.start + k.dur - 1e-6).max(k.start);
                (of(k.start), of(end + SAID_TOL))
            })
            .collect::<Vec<_>>()
    };
    let (so, sn) = (sections(ko, &|x| x.0), sections(kn, &|x| x.1));
    let allowed = |i: usize, j: usize| so[i].0 <= sn[j].1 && sn[j].0 <= so[i].1;
    let matched = align(ko, kn, &allowed);
    let path = whole(&matched, ko.len(), kn.len());

    let mut windows = (
        Window::new(before, before_again),
        Window::new(after, after_again),
    );
    let found = if still {
        still_stays(&mut windows)?
    } else {
        // A state within a free span of its film, or starting just before it by what a said
        // moment may read late, looks different each time; only the state the span ends on is
        // compared, and a film's last state is what it ends on, even while a span such as a
        // spinner runs on to its end.
        let free = |side: Side, i: usize| {
            let film = match side {
                Side::Before => before,
                Side::After => after,
            };
            let s = &film.states;
            i + 1 < s.len()
                && film
                    .marks
                    .free_over(s[i].start, s[i].start + s[i].dur, SAID_TOL)
        };
        stays(&mut windows, &matched, &path, &clock.anchors, &free)?
    };
    out.pairs = pairs(&path, &found, before, after);
    let max_shift = max_shift(ko, kn, &matched, &clock);
    out.max_shift = round3(max_shift.0);
    out.max_shift_at = max_shift.1.map(round3);
    out.moments = moments(found, before, after);

    out.verdict = if !out.moments.is_empty() || out.marks_changed {
        Verdict::Changed
    } else if !still
        && (clock.tail(before.total, after.total).abs() > TIMING_TOL
            || max_shift.0.abs() > TIMING_TOL)
    {
        Verdict::Timing
    } else {
        Verdict::Same
    };
    // A changed still says what its change is, for grouping, unless its marks changed, which no
    // pixel shows. Its boxes are in its own pixels, so only one compared at its own size does.
    let own_size = before.seen() == (before.w, before.h) && after.seen() == (after.w, after.h);
    if still && out.verdict == Verdict::Changed && own_size {
        let (before, after) = (windows.0.image(0)?, windows.1.image(0)?);
        let boxes: Vec<Box4> = out.pairs.iter().flat_map(|p| p.boxes.clone()).collect();
        (out.tint, out.parts) = crate::parts::parts(before, after, &boxes);
        if !out.marks_changed {
            out.spots = crate::parts::spots(before, after);
        }
    }
    Ok(out)
}

/// What two stills differ in, each region held by both for as long as they show.
fn still_stays<B, A>(
    (before, after): &mut (Window<'_, B>, Window<'_, A>),
) -> Result<Vec<Stay>, B::Error>
where
    B: Reread,
    A: Reread<Error = B::Error>,
{
    before.span(0, 0)?;
    after.span(0, 0)?;
    let d = still_diff(before.image(0)?, after.image(0)?);
    let (b, a) = (before.film().total, after.film().total);
    Ok(d.boxes
        .into_iter()
        .map(|area| Stay {
            side: Side::After,
            state: 0,
            before: (0.0, b),
            after: (0.0, a),
            area,
            px: d.px,
        })
        .collect())
}

/// Each pair of states the path visits, with what was found in either.
fn pairs(path: &[(usize, usize)], found: &[Stay], before: &Film, after: &Film) -> Vec<Pair> {
    path.iter()
        .map(|&(i, j)| {
            let (mut px, mut boxes) = (0, Vec::new());
            for s in found {
                let state = match s.side {
                    Side::Before => i,
                    Side::After => j,
                };
                let area = after.own_pixels(s.area);
                if s.state == state {
                    px = px.max(s.px);
                    if !boxes.contains(&area) {
                        boxes.push(area);
                    }
                }
            }
            Pair {
                before: i,
                after: j,
                before_frame: before.states[i].frame,
                after_frame: after.states[j].frame,
                before_at: round3(before.states[i].start),
                after_at: round3(after.states[j].start),
                px,
                boxes,
            }
        })
        .collect()
}

/// How the two films are timed against each other: from the moments their checks marked,
/// matched in order, each state's start measured from the anchor before it or the end of a free
/// span after that, whichever is later; a film without marks is timed from its start. Inside a
/// span whose timing is free nothing is timed.
#[derive(Default)]
struct Clock {
    /// Each matched anchor's moment in the before film and the after film, in order.
    anchors: Vec<(f64, f64)>,
    free: (fearlezz_proof::media::Marks, fearlezz_proof::media::Marks),
}

impl Clock {
    /// The clock of two films, or None when their marks differ: one names a moment the other
    /// does not, or in another order. A film without marks says nothing about what happened
    /// in it, such as one taken before its check marked anything, so both are timed from their
    /// start.
    fn of(before: &Film, after: &Film) -> Option<Clock> {
        let free = (before.marks.clone(), after.marks.clone());
        let (b, a) = (before.marks.anchors(), after.marks.anchors());
        if b.is_empty() || a.is_empty() {
            return Some(Clock {
                anchors: Vec::new(),
                free,
            });
        }
        let names = |v: &[(String, f64)]| v.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
        if names(&b) != names(&a) {
            return None;
        }
        Some(Clock {
            anchors: b.iter().zip(&a).map(|(b, a)| (b.1, a.1)).collect(),
            free,
        })
    }

    /// What moment `b` of the before film and moment `a` of the after film are each timed
    /// from: the anchor before `b` (or just after it, by what a said moment may read late), or a
    /// later end of a free span in that film.
    fn from(&self, b: f64, a: f64) -> (f64, f64) {
        let (fb, fa) = self
            .anchors
            .iter()
            .rev()
            .find(|(x, _)| *x <= b + SAID_TOL)
            .copied()
            .unwrap_or((0.0, 0.0));
        let later = |m: &fearlezz_proof::media::Marks, t: f64, f: f64| {
            m.freed_by(t).map_or(f, |e| e.max(f))
        };
        (later(&self.free.0, b, fb), later(&self.free.1, a, fa))
    }

    /// How much later a state that starts at `b` in the before film starts at `a` in the after
    /// film, each from what it is timed from; None inside a free span of either film.
    fn shift(&self, b: f64, a: f64) -> Option<f64> {
        if self.free.0.free_at(b) || self.free.1.free_at(a) {
            return None;
        }
        let (fb, fa) = self.from(b, a);
        Some((a - fa) - (b - fb))
    }

    /// How much longer the after film runs after what its end is timed from than the before
    /// film, 0 when it ends inside a free span.
    fn tail(&self, before: f64, after: f64) -> f64 {
        let end = |m: &fearlezz_proof::media::Marks, t: f64| m.free_at((t - 1e-6).max(0.0));
        if end(&self.free.0, before) || end(&self.free.1, after) {
            return 0.0;
        }
        let (fb, fa) = self.from(before, after);
        (after - fa) - (before - fb)
    }
}

/// How long a film runs outside its free spans, in seconds.
fn timed(f: &Film) -> f64 {
    f.total - f.marks.free_time(f.total)
}

/// Timing: how much later each held state of the before film shows in the after film, from
/// the anchor before it, the largest shift and the moment of the before film it is at.
fn max_shift(
    ko: &[State],
    kn: &[State],
    path: &[(usize, usize)],
    clock: &Clock,
) -> (f64, Option<f64>) {
    let mut best: BTreeMap<usize, usize> = BTreeMap::new();
    for &(i, j) in path {
        let e = best.entry(i).or_insert(j);
        if apart(&ko[i], &kn[j]) < apart(&ko[i], &kn[*e]) {
            *e = j;
        }
    }
    let mut max_shift = (0.0f64, None);
    for (i, k) in ko.iter().enumerate() {
        if k.dur >= STABLE_MIN
            && let Some(j) = best.get(&i)
        {
            let Some(shift) = clock.shift(k.start, kn[*j].start) else {
                continue;
            };
            if max_shift.1.is_none() || shift.abs() > max_shift.0.abs() {
                max_shift = (shift, Some(k.start));
            }
        }
    }
    max_shift
}

/// The moments that changed: what was found, together where it overlaps in time, with the area
/// around it all.
fn moments(mut found: Vec<Stay>, before: &Film, after: &Film) -> Vec<Moment> {
    found.sort_by(|a, b| a.after.0.total_cmp(&b.after.0));
    let mut out: Vec<Moment> = Vec::new();
    for s in found {
        let within = |t: (f64, f64), f: &Film| (t.0.clamp(0.0, f.total), t.1.clamp(0.0, f.total));
        let (b, a) = (within(s.before, before), within(s.after, after));
        let area = after.own_pixels(s.area);
        match out.last_mut() {
            Some(m) if a.0 <= m.after.1 + JOIN => {
                m.before = (m.before.0.min(b.0), m.before.1.max(b.1));
                m.after.1 = m.after.1.max(a.1);
                m.area = around(m.area, area);
                m.px = m.px.max(s.px);
            }
            _ => out.push(Moment {
                before: b,
                after: a,
                area,
                px: s.px,
            }),
        }
    }
    for m in &mut out {
        m.before = (round3(m.before.0), round3(m.before.1));
        m.after = (round3(m.after.0), round3(m.after.1));
    }
    out
}

/// The box around two boxes.
fn around(a: Box4, b: Box4) -> Box4 {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// The films' timeline from their matched `anchors` (each one's moment in the before and the
/// after film) and their lengths: a section from each anchor to the next, as long as the longer
/// film's stretch. Before the first anchor the shorter film starts later, so both reach it
/// together; elsewhere both start the section together. Without anchors, one section from both
/// films' start.
fn timeline(anchors: &[(f64, f64)], total_before: f64, total_after: f64) -> Vec<Section> {
    let bounds = |pick: fn(&(f64, f64)) -> f64, total: f64| {
        let mut b = vec![0.0];
        b.extend(anchors.iter().map(pick));
        b.push(total.max(b.last().copied().unwrap_or(0.0)));
        b
    };
    let (bb, ba) = (bounds(|x| x.0, total_before), bounds(|x| x.1, total_after));
    let mut at = 0.0;
    let mut out = Vec::new();
    for k in 0..bb.len() - 1 {
        let (lb, la) = (bb[k + 1] - bb[k], ba[k + 1] - ba[k]);
        let length = lb.max(la);
        if length < 1e-6 {
            continue;
        }
        let lead = k == 0 && !anchors.is_empty();
        let footage = |from: f64, to: f64, own: f64| Footage {
            from: round3(from),
            to: round3(to),
            delay: if lead { round3(length - own) } else { 0.0 },
        };
        out.push(Section {
            at: round3(at),
            length: round3(length),
            before: footage(bb[k], bb[k + 1], lb),
            after: footage(ba[k], ba[k + 1], la),
        });
        at += length;
    }
    out
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}
