//! What stays on screen in one film and shows nowhere near that moment in the other: the one
//! thing that makes a film changed.
//!
//! Two recordings of the same page never hold the same frames: a load answers later, two parts
//! come in another order, a scroll is caught at other places. What a person sees is what each
//! part of the picture rests on. So each film is walked in short beats, and wherever its picture
//! differs from the matched one, each differing region is asked two things: does it rest, holding
//! the same content for [`REST`] seconds, and is there a stretch as long in which the other film
//! shows that content nowhere within [`NEAR`] seconds. Both films are asked, so what is gone
//! counts as much as what is new.
//!
//! A region that never rests because something moves in it is judged pixel by pixel: what of it
//! holds still for as long, and shows nowhere near in the other film. A film's last picture is
//! what it ends on, so what came last counts as staying however soon after it the recording
//! stopped, unless that was inside a movement. Where the two films' last pictures differ, it is no
//! excuse that the other film showed the same a moment before: one that is only late ends on it
//! too. The one exception is a blinking cursor, a small place that goes back and forth between the
//! same two pictures at one pace in both films until they stop: a film may stop on either, and
//! hold it for as long as a recorder may go on after it.
#![expect(
    clippy::indexing_slicing,
    reason = "states are indexed by the path and by beats cut from them, which only name states \
              the films have"
)]

use std::collections::BTreeMap;

use crate::diff::{diff, left_alone, same_in};
use crate::film::Window;
use crate::{Box4, Film, Image, Reread, State, Unfit};
use fearlezz_proof::media::TIMING_BUDGET;

/// Seconds a region must hold its content for it to be something that stays on screen; less is
/// a flash or a frame caught inside a motion.
const REST: f64 = 0.4;
/// Seconds around a moment within which the other film may show the same content: as late as a
/// film may come without a person looking at it.
const NEAR: f64 = TIMING_BUDGET;
/// A state is judged in stretches of about this many seconds, half as long again at most, which
/// bounds how many states of the other film are in memory beside a state that holds long.
const BEAT: f64 = 0.5;
/// Seconds of the other film around the middle of a stretch that are looked at: all that is near
/// it, but not all of a load that took the other film many times as long.
const REACH: f64 = 2.0;
/// Seconds a film's last picture must hold for a movement before it to be over: a film that
/// stops inside one shows each picture of it shorter. One whose recorder held its last frame this
/// long asks for a look, since nothing tells it from a movement that ended there.
const OVER: f64 = 0.15;
/// Seconds before a film's last picture in which a cursor must have blinked twice.
const BLINK: f64 = 2.5;
/// The widest and highest a blinking cursor is, in pixels, with the margin of a region around it.
const CURSOR: (u32, u32) = (32, 64);
/// Seconds the halves of a blink may differ by, which a recorder's frames make them do.
const UNEVEN: f64 = 0.15;
/// Seconds a recorder may go on with a film's last frame after it stopped, as Playwright does.
const PADDED: f64 = 1.0;
/// A pair of states held at least this long, in seconds, ties the films' times together.
const TIE: f64 = 0.3;
/// Seconds two times may be apart by rounding alone.
const EPS: f64 = 1e-6;

/// The film a region was judged in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Before,
    After,
}

/// A region one film holds and the other shows nowhere near.
#[derive(Clone, Debug)]
pub(crate) struct Stay {
    /// The film that holds it.
    pub(crate) side: Side,
    /// The state of that film it was found in.
    pub(crate) state: usize,
    /// The stretch of the before film without its counterpart, in seconds.
    pub(crate) before: (f64, f64),
    /// The same stretch in the after film.
    pub(crate) after: (f64, f64),
    /// Where, at the size the films are compared at.
    pub(crate) area: Box4,
    /// How many pixels were found: of the state's picture against its closest match, or, beside a
    /// movement, of what holds still there.
    pub(crate) px: usize,
}

impl Stay {
    /// What `beat` found in `area` from `from` to `to` of its film.
    fn of(beat: &Beat, course: &Course, (from, to): (f64, f64), area: Box4, px: usize) -> Stay {
        let there = (course.there(from), course.there(to));
        let (before, after) = match beat.side {
            Side::Before => ((from, to), there),
            Side::After => (there, (from, to)),
        };
        Stay {
            side: beat.side,
            state: beat.state,
            before,
            after,
            area,
            px,
        }
    }
}

/// How one film's time runs in the other's: straight between the moments that marks and held
/// pairs of states that start together tie, and at the same pace after the last. Where a pair ends
/// ties nothing: a film that adds something leaves the state before it early.
struct Course(Vec<(f64, f64)>);

impl Course {
    /// The course of film `own` in film `other`, from the pairs of states in `path` and the moments
    /// `anchors` say are the same.
    fn of(own: &Film, other: &Film, path: &[(usize, usize)], anchors: &[(f64, f64)]) -> Course {
        let mut all = anchors.to_vec();
        // The other film's state the pair before showed: one that goes on started earlier.
        let mut shown = None;
        for run in path.chunk_by(|a, b| a.0 == b.0) {
            let (Some(first), Some(last)) = (run.first(), run.last()) else {
                continue;
            };
            let goes_on = shown.replace(last.1) == Some(first.1);
            let s = &own.states[first.0];
            let (x, y) = (&other.states[first.1], &other.states[last.1]);
            if !goes_on && s.dur >= TIE && end(y) - x.start >= TIE {
                all.push((s.start, x.start));
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut ties = vec![(0.0, 0.0)];
        for tie in all {
            // One moment of a film may be a whole stretch of the other, such as a load only that has.
            if ties
                .last()
                .is_none_or(|l| tie.0 >= l.0 && tie.1 >= l.1 && tie != *l)
            {
                ties.push(tie);
            }
        }
        Course(ties)
    }

    /// Moment `t` of this film in the other film.
    fn there(&self, t: f64) -> f64 {
        let k = self.0.partition_point(|x| x.0 <= t);
        along(self.0[k.max(1) - 1], self.0.get(k.max(1)).copied(), t)
    }

    /// The earliest moment of this film that is moment `t` of the other.
    fn first_back(&self, t: f64) -> f64 {
        let k = self.0.partition_point(|x| x.1 < t);
        self.back(k, t)
    }

    /// The latest moment of this film that is moment `t` of the other.
    fn last_back(&self, t: f64) -> f64 {
        let k = self.0.partition_point(|x| x.1 <= t);
        self.back(k, t)
    }

    fn back(&self, k: usize, t: f64) -> f64 {
        let flip = |x: (f64, f64)| (x.1, x.0);
        along(
            flip(self.0[k.max(1) - 1]),
            self.0.get(k.max(1)).copied().map(flip),
            t,
        )
    }
}

/// Where `t` lies on the line from `a` to `b`, or at the same pace past `a` without `b`.
fn along(a: (f64, f64), b: Option<(f64, f64)>, t: f64) -> f64 {
    match b {
        Some(b) if t > a.0 && b.0 > a.0 => a.1 + (t - a.0) * (b.1 - a.1) / (b.0 - a.0),
        _ => a.1 + (t - a.0),
    }
}

fn end(s: &State) -> f64 {
    s.start + s.dur
}

/// The states that show at some moment between `from` and `to`, first and last; the nearest one
/// when none does.
fn showing(states: &[State], from: f64, to: f64) -> (usize, usize) {
    let last = states.len().saturating_sub(1);
    let lo = states.partition_point(|s| end(s) <= from).min(last);
    let hi = states.partition_point(|s| s.start < to).max(1) - 1;
    (lo, hi.max(lo))
}

/// A stretch of one state of one film, judged at once, with the states it needs.
struct Beat {
    side: Side,
    state: usize,
    from: f64,
    to: f64,
    /// Where its middle lies on the after film's time, which orders the beats of both films: what
    /// it needs of either lies around that.
    at: f64,
    /// States of its own film that show within its reach.
    own: (usize, usize),
    /// States of the other film that show within its reach.
    other: (usize, usize),
    /// The other film's states the path matches it with there.
    matched: Vec<usize>,
}

impl Beat {
    /// The states it needs of the before film and of the after film.
    fn needs(&self) -> [(usize, usize); 2] {
        match self.side {
            Side::Before => [self.own, self.other],
            Side::After => [self.other, self.own],
        }
    }
}

/// The beats of film `own` that are judged: every state but those `free` leaves out.
fn beats(
    side: Side,
    own: &Film,
    other: &Film,
    path: &[(usize, usize)],
    course: &Course,
    free: &dyn Fn(usize) -> bool,
) -> Vec<Beat> {
    let mut out = Vec::new();
    let last = |film: &Film| film.states.last().map_or(0.0, |s| s.start);
    for run in path.chunk_by(|a, b| a.0 == b.0) {
        let Some(&(i, _)) = run.first() else {
            continue;
        };
        if free(i) {
            continue;
        }
        let s = &own.states[i];
        let mut from = s.start;
        loop {
            // A remainder shorter than half a beat goes with the last one.
            let to = if end(s) - from < BEAT * 1.5 {
                end(s)
            } else {
                from + BEAT
            };
            let reach = (from - REST, to + REST);
            let middle = course.there(from).midpoint(course.there(to));
            let around = showing(
                &other.states,
                (course.there(reach.0) - NEAR).max(middle - REACH),
                (course.there(reach.1) + NEAR).min(middle + REACH),
            );
            let mut matched: Vec<usize> = run
                .iter()
                .map(|p| p.1)
                .filter(|j| (around.0..=around.1).contains(j))
                .collect();
            // Without one, the nearest in reach stands in for it.
            if matched.is_empty() {
                matched.extend(run.first().map(|p| p.1.clamp(around.0, around.1)));
            }
            let mut own_reach = showing(&own.states, reach.0, reach.1);
            let mut other_reach = around;
            // With the other film's last picture in reach, what came before it says whether it blinks.
            if around.1 + 1 == other.states.len() {
                let back = |film: &Film, from: f64| {
                    showing(&film.states, from.min(last(film)) - BLINK, f64::MAX).0
                };
                own_reach.0 = own_reach.0.min(back(own, from));
                other_reach.0 = other_reach.0.min(back(other, last(other)));
            }
            out.push(Beat {
                side,
                state: i,
                from,
                to,
                at: match side {
                    Side::Before => middle,
                    Side::After => from.midpoint(to),
                },
                own: own_reach,
                other: other_reach,
                matched,
            });
            if to >= end(s) {
                break;
            }
            from = to;
        }
    }
    out
}

/// A state's closest match among some states of the other film: its pixels that differ, and
/// their boxes.
type Closest = BTreeMap<(usize, usize), (usize, Vec<Box4>)>;

/// The regions of `beat` that rest without the other film showing them near that moment.
fn unmatched<O: Reread, T: Reread>(
    beat: &Beat,
    own: &Window<'_, O>,
    other: &Window<'_, T>,
    course: &Course,
    known: &mut Closest,
) -> Result<Vec<Stay>, Unfit> {
    let i = beat.state;
    let picture = own.image(i)?;
    let mut closest: Option<&(usize, Vec<Box4>)> = None;
    for &j in &beat.matched {
        if let std::collections::btree_map::Entry::Vacant(e) = known.entry((i, j)) {
            let d = diff(picture, other.image(j)?, true);
            e.insert((d.px, d.boxes));
        }
    }
    for j in &beat.matched {
        if let Some(d) = known.get(&(i, *j))
            && closest.is_none_or(|c| d.0 < c.0)
        {
            closest = Some(d);
        }
    }
    let Some((px, boxes)) = closest else {
        return Ok(Vec::new());
    };
    let (mine, theirs) = (&own.film().states, &other.film().states);
    let mut out = Vec::new();
    for &area in boxes {
        // How long it rests here, as far as this beat reaches.
        let (mut lo, mut hi) = (i, i);
        while lo > beat.own.0 && same_in(picture, own.image(lo - 1)?, area) {
            lo -= 1;
        }
        while hi < beat.own.1 && same_in(picture, own.image(hi + 1)?, area) {
            hi += 1;
        }
        let from = mine[lo].start.max(beat.from - REST);
        let mut to = end(&mine[hi]).min(beat.to + REST);
        if to - from + EPS < REST && hi + 1 == mine.len() && ends_on(beat, own, lo, area)? {
            to = from + REST;
        }
        if to - from + EPS < REST {
            out.extend(beside_a_movement(beat, own, other, course, area)?);
            continue;
        }
        // The stretches of it near which the other film shows the same.
        let mut shown = Vec::new();
        let (first, last) = beat.other;
        for (x, state) in theirs.iter().enumerate().take(last + 1).skip(first) {
            if same_in(picture, other.image(x)?, area) {
                shown.push((
                    course.last_back(state.start - NEAR),
                    course.first_back(end(state) + NEAR),
                ));
            }
        }
        let ended = if hi + 1 == mine.len() {
            other_end(beat, own, other, course, area)?
        } else {
            None
        };
        let found = if let Some(since) = ended {
            // They part once the other film shows this nowhere near any more, at the latest where
            // what it ends on starts.
            let from = shown.last().map_or(from, |s| from.max(s.1.min(since)));
            Some((from, to.max(from + REST)))
        } else {
            longest_gap(from, to, &shown)
        };
        let Some((from, to)) = found else {
            continue;
        };
        if to - from + EPS < REST {
            continue;
        }
        let at_the_end = ended.is_some()
            || theirs
                .last()
                .is_some_and(|l| course.there(from) + EPS >= l.start);
        if at_the_end && blinks(beat, own, other, area)? {
            continue;
        }
        out.push(Stay::of(beat, course, (from, to), area, *px));
    }
    Ok(out)
}

/// Since when the other film shows in `area` what it ends on, where that is another picture than
/// the one `beat` ends its own film on: from then on the films are not in another order or late.
/// None where they end on the same, or `beat` is over before that.
fn other_end<O: Reread, T: Reread>(
    beat: &Beat,
    own: &Window<'_, O>,
    other: &Window<'_, T>,
    course: &Course,
    area: Box4,
) -> Result<Option<f64>, Unfit> {
    let theirs = &other.film().states;
    let (reach, last) = beat.other;
    if last + 1 != theirs.len() || same_in(own.image(beat.state)?, other.image(last)?, area) {
        return Ok(None);
    }
    let mut first = last;
    while first > reach && same_in(other.image(last)?, other.image(first - 1)?, area) {
        first -= 1;
    }
    let (since, total) = (course.first_back(theirs[first].start), own.film().total);
    Ok((since < beat.to || beat.to + EPS >= total).then_some(since.min(total)))
}

/// Whether a cursor blinks in `area` in both films, up to where the other one ends: it is as small
/// as one, shows only what `beat` shows there and what the other film ends on, and goes from one to
/// the other at the same even pace until the film stops. A control pressed twice and then stuck is
/// not that, nor a light that blinked and then stays on.
fn blinks<O: Reread, T: Reread>(
    beat: &Beat,
    own: &Window<'_, O>,
    other: &Window<'_, T>,
    area: Box4,
) -> Result<bool, Unfit> {
    if area[2] - area[0] > CURSOR.0 || area[3] - area[1] > CURSOR.1 {
        return Ok(false);
    }
    let halves = (own.image(beat.state)?, other.image(beat.other.1)?);
    let mine = pace(halves, own, beat.own, area)?;
    let theirs = pace(halves, other, beat.other, area)?;
    Ok(matches!((mine, theirs), (Some(m), Some(t)) if (m - t).abs() <= UNEVEN))
}

/// The seconds between two turns of `area` from one of `halves` to the other in `states` of a film,
/// when it turns evenly at least four times, shows nothing else there meanwhile, and holds the last
/// half no longer than a recorder makes it.
fn pace<R: Reread>(
    halves: (&Image, &Image),
    film: &Window<'_, R>,
    states: (usize, usize),
    area: Box4,
) -> Result<Option<f64>, Unfit> {
    let mut turns = Vec::new();
    let mut shown = None;
    for k in states.0..=states.1 {
        let picture = film.image(k)?;
        let first = same_in(halves.0, picture, area);
        if !first && !same_in(halves.1, picture, area) {
            // What it blinked between before it showed something else says nothing.
            turns.clear();
            shown = None;
            continue;
        }
        if shown.is_some_and(|s| s != first) {
            turns.push(film.film().states[k].start);
        }
        shown = Some(first);
    }
    let gaps: Vec<f64> = turns.windows(2).map(|t| t[1] - t[0]).collect();
    let (least, most) = gaps
        .iter()
        .fold((f64::MAX, 0.0_f64), |(l, m), g| (l.min(*g), m.max(*g)));
    let pace = least.midpoint(most);
    let held = turns
        .last()
        .map_or(0.0, |t| end(&film.film().states[states.1]) - t);
    Ok(
        (gaps.len() >= 3 && most - least <= UNEVEN && held <= pace + PADDED + UNEVEN)
            .then_some(pace),
    )
}

/// Whether what `area` shows from state `lo` to the end of the film is what it ends on, and no
/// frame of a movement the film stopped in: it holds for [`OVER`], or `area` was still before `lo`
/// changed it, for [`REST`] or since the film began.
fn ends_on<O: Reread>(
    beat: &Beat,
    own: &Window<'_, O>,
    lo: usize,
    area: Box4,
) -> Result<bool, Unfit> {
    let mine = &own.film().states;
    if own.film().total - mine[lo].start + EPS >= OVER {
        return Ok(true);
    }
    let Some(last) = lo.checked_sub(1).filter(|&k| k >= beat.own.0) else {
        return Ok(lo == 0);
    };
    let mut first = last;
    while first > beat.own.0 && same_in(own.image(last)?, own.image(first - 1)?, area) {
        first -= 1;
    }
    Ok(first == 0 || mine[lo].start - mine[first].start + EPS >= REST)
}

/// What of `area` holds still for [`REST`] from the start of `beat` while the rest of it moves,
/// and shows nowhere near in the other film. A stretch that rests is found from the state it
/// starts in, so looking ahead is enough. In a film's last picture it is what held still up to the
/// film's end, against only what the other film shows as long before its own: what both end on.
fn beside_a_movement<O: Reread, T: Reread>(
    beat: &Beat,
    own: &Window<'_, O>,
    other: &Window<'_, T>,
    course: &Course,
    area: Box4,
) -> Result<Option<Stay>, Unfit> {
    let (mine, theirs) = (&own.film().states, &other.film().states);
    let (total, others) = (own.film().total, other.film().total);
    let ends = beat.from + REST > total + EPS;
    if ends && (beat.state + 1 < mine.len() || beat.other.1 + 1 < theirs.len() || total < REST) {
        return Ok(None);
    }
    let from = if ends { total - REST } else { beat.from };
    let to = from + REST;
    let there = (course.there(from), course.there(to));
    let near = if ends {
        (others - REST, others)
    } else {
        // Past the other film's end, what it showed last stands in for what it would go on with.
        (there.0.min(others) - NEAR, there.1 + NEAR)
    };
    let held = (beat.own.0..=beat.own.1)
        .filter(|&k| k != beat.state && end(&mine[k]) > from + EPS && mine[k].start + EPS < to)
        .map(|k| own.image(k))
        .collect::<Result<Vec<_>, _>>()?;
    let mut near: Vec<usize> = (beat.other.0..=beat.other.1)
        .filter(|&x| theirs[x].start + EPS < near.1 && end(&theirs[x]) > near.0 + EPS)
        .collect();
    // The nearest first: it most often shows it, and then nothing is left to ask.
    near.sort_by(|&x, &y| {
        let far = |k: usize| (theirs[k].start - there.0).abs();
        far(x).total_cmp(&far(y))
    });
    let shown = near
        .into_iter()
        .map(|x| other.image(x))
        .collect::<Result<Vec<_>, _>>()?;
    let left = left_alone(
        own.image(beat.state)?,
        held.into_iter(),
        shown.into_iter(),
        area,
    );
    let Some((px, area)) = left else {
        return Ok(None);
    };
    if ends && blinks(beat, own, other, area)? {
        return Ok(None);
    }
    Ok(Some(Stay::of(beat, course, (from, to), area, px)))
}

/// The longest stretch between `from` and `to` that none of `shown`, in order, covers.
fn longest_gap(from: f64, to: f64, shown: &[(f64, f64)]) -> Option<(f64, f64)> {
    let mut gaps = Vec::new();
    let mut at = from;
    for &(start, stop) in shown {
        if start > at {
            gaps.push((at, start.min(to)));
        }
        at = at.max(stop);
    }
    gaps.push((at, to));
    gaps.into_iter()
        .filter(|g| g.1 > g.0)
        .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
}

/// Pairs of the before and the after film as pairs of the after and the before film.
fn turned<T: Copy>(pairs: &[(T, T)]) -> Vec<(T, T)> {
    pairs.iter().map(|&(x, y)| (y, x)).collect()
}

/// Everything that stays in one of the films and shows nowhere near in the other. `matched` are
/// the pairs of states that are each other's, `path` visits every state of both films, `anchors`
/// are the moments of both that their marks say are the same, and `free` says which states of a
/// film are not compared.
pub(crate) fn stays<B, A>(
    (before, after): &mut (Window<'_, B>, Window<'_, A>),
    matched: &[(usize, usize)],
    path: &[(usize, usize)],
    anchors: &[(f64, f64)],
    free: &dyn Fn(Side, usize) -> bool,
) -> Result<Vec<Stay>, B::Error>
where
    B: Reread,
    A: Reread<Error = B::Error>,
{
    let (b, a) = (before.film(), after.film());
    let back = turned(path);
    let to_after = Course::of(b, a, matched, anchors);
    let to_before = Course::of(a, b, &turned(matched), &turned(anchors));
    let mut all = beats(Side::Before, b, a, path, &to_after, &|i| {
        free(Side::Before, i)
    });
    all.extend(beats(Side::After, a, b, &back, &to_before, &|j| {
        free(Side::After, j)
    }));
    all.sort_by(|x, y| x.at.total_cmp(&y.at));
    // The first state of each film any later beat needs: what comes before it is let go.
    let mut keep = Vec::with_capacity(all.len());
    let mut first = [usize::MAX; 2];
    for beat in all.iter().rev() {
        let needs = beat.needs();
        first = [first[0].min(needs[0].0), first[1].min(needs[1].0)];
        keep.push(first);
    }
    keep.reverse();
    let (mut known_b, mut known_a) = (Closest::new(), Closest::new());
    let mut out = Vec::new();
    for (beat, keep) in all.iter().zip(keep) {
        let [nb, na] = beat.needs();
        before.span(keep[0], nb.1)?;
        after.span(keep[1], na.1)?;
        known_b.retain(|&(i, _), _| i >= keep[0]);
        known_a.retain(|&(j, _), _| j >= keep[1]);
        out.extend(match beat.side {
            Side::Before => unmatched(beat, before, after, &to_after, &mut known_b)?,
            Side::After => unmatched(beat, after, before, &to_before, &mut known_a)?,
        });
    }
    Ok(out)
}
