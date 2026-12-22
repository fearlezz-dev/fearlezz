//! What a changed still's change is made of, and what tells it from another.
//!
//! Whether two show the same is said by their [`spots`] alone: a hash of the exact pixels of
//! every box in which any pixel is not equal, before and after. Nothing looser is safe: keyed by
//! its most common colours, 86 per cent of the changed spots of real stills stayed the same with
//! one letter replaced, and allowing pixels to lie one apart still missed a letter in small text.
//! Nor is a rule for recolours (each colour became one other, no edge lost) worth it: where it
//! hides nothing it saved about a fifth of the looks at 78 stills under a new theme, since each
//! had some twenty spots only it has.
//!
//! The parts say where the change is and roughly what: the slow change under its background (a
//! theme's tint) split off and keyed on its own, and the rest boxed again and each box keyed by
//! the colour change it makes.
//!
//! The method (proven on 256 changed stills of two real changes, a recolour and a rename with
//! text edits): the background is the still blurred at sigma about 24, done as three box blurs
//! of a quarter size copy, all in integers. A tint is a background change over more than 30 per
//! cent of the still. The rest is the still less its background, unclipped (clipping erases dark
//! text on a light page), diffed again with the rules of a film's frames. Each box is keyed by
//! the most common before and after colour of its pixels that changed, 16 levels a channel.
//! Without a tint the boxes are the still's own, so no change is too faint to have a part.
#![expect(
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    reason = "pixel loops index buffers whose size is fixed by the still's width and height, and \
              averages of samples stay within a sample's range"
)]

use std::collections::{BTreeMap, HashMap, HashSet};

use sha2::{Digest as _, Sha256};

use crate::diff::{PIX_THRESH, delta_boxes, unequal};
use crate::{Box4, Image};
use fearlezz_proof::media::{Key, Part, Spot};

/// The side of the square of pixels averaged into one sample of the background.
const CELL: usize = 4;
/// The box blurs over the quarter size copy, by radius: widths 11, 13 and 13, a Gaussian of
/// sigma about 6 there, 24 at full size.
const RADII: [usize; 3] = [5, 6, 6];
/// What one sample of the quarter size copy is scaled by, to keep a sixteenth of a level.
const FIXED: u64 = 16;
/// A background sample further apart than this, in levels, has changed.
const TINT_LEVELS: i16 = 6;
/// A tint covers more than this share of the still, in tenths.
const TINT_SHARE: usize = 3;

/// Everything that changed on a still `before` to `after`, both of one size: a spot for each box
/// around pixels that are not equal, also those the comparison does not count (faint ones,
/// smoothing), said by its exact pixels, wherever it is on the page.
///
/// Boxes that may be the ends of one move are one spot together, said by how they lie to each
/// other too, so who saw a thing move has not seen it go: all those in which something only came
/// or went, on plain ground, and those where what one showed before is what another shows now,
/// as when the choice in a row of equal options moves on.
pub(crate) fn spots(before: &Image, after: &Image) -> Vec<Spot> {
    let boxes = unequal(before, after);
    // Each box's spot, as the index of the first box in it.
    let mut spot_of: Vec<usize> = (0..boxes.len()).collect();
    let mut join = |a: usize, b: usize| {
        let (one, other) = (spot_of[a].min(spot_of[b]), spot_of[a].max(spot_of[b]));
        if one != other {
            for of in spot_of.iter_mut().filter(|of| **of == other) {
                *of = one;
            }
        }
    };
    let mut ends = (0..boxes.len()).filter(|i| came_or_went(before, after, boxes[*i]));
    if let Some(first) = ends.next() {
        ends.for_each(|i| join(first, i));
    }
    let shown: HashMap<String, usize> = boxes
        .iter()
        .enumerate()
        .map(|(i, b)| (said(&[after], &[*b]), i))
        .collect();
    for (i, b) in boxes.iter().enumerate() {
        if let Some(now) = shown.get(&said(&[before], &[*b])) {
            join(i, *now);
        }
    }
    let mut spots: BTreeMap<usize, Vec<Box4>> = BTreeMap::new();
    for (of, b) in spot_of.into_iter().zip(boxes) {
        spots.entry(of).or_default().push(b);
    }
    spots
        .into_values()
        .map(|boxes| Spot {
            change: said(&[before, after], &boxes),
            boxes,
        })
        .collect()
}

/// The indexes of the first sample of each pixel in the box `b` of a still `w` wide.
fn pixels(w: usize, b: Box4) -> impl Iterator<Item = usize> {
    let [x0, y0, x1, y1] = b.map(|side| side as usize);
    (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (y * w + x) * 3))
}

/// Whether the pixels that are not equal in the box `b` are only ground on one side: every
/// colour of them is also right around the box, or they are one colour the box shows around them
/// too, or the box fills the still.
fn came_or_went(before: &Image, after: &Image, b: Box4) -> bool {
    let (w, h) = (before.w as u32, before.h as u32);
    let [x0, y0, x1, y1] = b;
    let (left, top) = (x0.saturating_sub(1), y0.saturating_sub(1));
    let (right, bottom) = ((x1 + 1).min(w), (y1 + 1).min(h));
    // The four sides just outside it, those past the still's edge empty.
    let around = [
        [left, top, right, y0],
        [left, y1, right, bottom],
        [left, y0, x0, y1],
        [x1, y0, right, y1],
    ];
    let ground = |img: &Image| {
        let outside: HashSet<&[u8]> = around
            .iter()
            .flat_map(|side| pixels(before.w, *side))
            .map(|i| &img.px[i..i + 3])
            .collect();
        let (changed, stayed): (Vec<usize>, Vec<usize>) =
            pixels(before.w, b).partition(|&i| before.px[i..i + 3] != after.px[i..i + 3]);
        let on = |i: usize| &img.px[i..i + 3];
        let one = changed.first().map(|&i| on(i));
        outside.is_empty()
            || changed.iter().all(|&i| outside.contains(on(i)))
            || (changed.iter().all(|&i| Some(on(i)) == one)
                && stayed.iter().any(|&i| Some(on(i)) == one))
    };
    ground(before) || ground(after)
}

/// The hash of the exact pixels of `boxes` in each of `stills`, and of how far each box is from
/// the first, as hex.
fn said(stills: &[&Image], boxes: &[Box4]) -> String {
    let mut hash = Sha256::new();
    for b in boxes {
        let [x, y, ..] = boxes[0];
        for (side, from) in b.iter().zip([x, y, x, y]) {
            hash.update((i64::from(*side) - i64::from(from)).to_le_bytes());
        }
        for img in stills {
            for y in b[1] as usize..b[3] as usize {
                let row = y * img.w;
                hash.update(&img.px[(row + b[0] as usize) * 3..(row + b[2] as usize) * 3]);
            }
        }
    }
    hex::encode(hash.finalize())
}

/// The tint of a changed still `before` to `after`, both of one size, and its parts, each with
/// its key: under a tint each box of the rest of its change, without one each of `boxes`,
/// everywhere its pixels differ.
pub(crate) fn parts(before: &Image, after: &Image, boxes: &[Box4]) -> (Option<Key>, Vec<Part>) {
    let (lb, la) = (Background::of(before), Background::of(after));
    let tint = tint(&lb, &la);
    let keyed = |area: Box4| {
        Some(Part {
            key: key(before, after, tint, area)?,
            area,
        })
    };
    if tint.is_none() {
        return (None, boxes.iter().filter_map(|b| keyed(*b)).collect());
    }
    let (w, h) = (before.w, before.h);
    let delta: Vec<[i16; 3]> = (0..w * h)
        .map(|p| {
            let (s, t) = (lb.at(p % w, p / w), la.at(p % w, p / w));
            std::array::from_fn(|c| {
                let (b, a) = (
                    i16::from(before.px[p * 3 + c]),
                    i16::from(after.px[p * 3 + c]),
                );
                (a - i16::from(t[c])) - (b - i16::from(s[c]))
            })
        })
        .collect();
    let parts = delta_boxes(w, h, &delta)
        .into_iter()
        .filter_map(keyed)
        .collect();
    (tint, parts)
}

/// A still blurred at sigma about 24: one sample per [`CELL`] square of it.
struct Background {
    /// Samples across.
    cw: usize,
    /// Each sample's red, green and blue, row by row.
    px: Vec<[u8; 3]>,
    /// Each square's own average, before the blur, row by row.
    cells: Vec<[u8; 3]>,
}

impl Background {
    fn of(img: &Image) -> Background {
        let (cw, ch) = (img.w.div_ceil(CELL), img.h.div_ceil(CELL));
        let mut sums = vec![[0u64; 4]; cw * ch];
        for y in 0..img.h {
            for x in 0..img.w {
                let s = &mut sums[(y / CELL) * cw + x / CELL];
                for c in 0..3 {
                    s[c] += u64::from(img.px[(y * img.w + x) * 3 + c]);
                }
                s[3] += 1;
            }
        }
        let mut planes: [Vec<u64>; 3] = std::array::from_fn(|c| {
            sums.iter()
                .map(|s| (s[c] * FIXED + s[3] / 2) / s[3])
                .collect()
        });
        let cells = (0..cw * ch)
            .map(|i| std::array::from_fn(|c| ((planes[c][i] + FIXED / 2) / FIXED) as u8))
            .collect();
        let mut scale = FIXED;
        for r in RADII {
            for plane in &mut planes {
                *plane = along(plane, cw, ch, r, true);
                *plane = along(plane, cw, ch, r, false);
            }
            scale *= ((2 * r + 1) * (2 * r + 1)) as u64;
        }
        let px = (0..cw * ch)
            .map(|i| std::array::from_fn(|c| ((planes[c][i] + scale / 2) / scale).min(255) as u8))
            .collect();
        Background { cw, px, cells }
    }

    /// The background at pixel `(x, y)` of the still.
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        self.px[(y / CELL) * self.cw + x / CELL]
    }
}

/// The sums of each `2r + 1` samples around each sample of a `w` by `h` plane, across its rows
/// or down its columns, its edges mirrored.
fn along(src: &[u64], w: usize, h: usize, r: usize, rows: bool) -> Vec<u64> {
    let (lines, n, step, next) = if rows { (h, w, 1, w) } else { (w, h, w, 1) };
    let reflect = |i: isize| -> usize {
        let n = n as isize;
        let mut i = i;
        loop {
            if i < 0 {
                i = -i - 1;
            } else if i >= n {
                i = 2 * n - i - 1;
            } else {
                return i as usize;
            }
        }
    };
    let r = r as isize;
    let mut out = vec![0u64; src.len()];
    for line in 0..lines {
        let at = |i: isize| src[line * next + reflect(i) * step];
        let mut sum: u64 = (-r..=r).map(at).sum();
        for i in 0..n {
            out[line * next + i * step] = sum;
            let i = i as isize;
            sum = sum + at(i + r + 1) - at(i - r);
        }
    }
    out
}

/// The tint between two backgrounds: when more than [`TINT_SHARE`] tenths of their squares
/// moved more than [`TINT_LEVELS`], the most common pair of those. Squares before the blur, so
/// a strong change in one place, which the blur spreads, is no tint, and the key is the
/// background's own colour, the same at every size of a page.
fn tint(before: &Background, after: &Background) -> Option<Key> {
    let moved: Vec<([u8; 3], [u8; 3])> = before
        .cells
        .iter()
        .zip(&after.cells)
        .filter(|(b, a)| (0..3).any(|c| (i16::from(a[c]) - i16::from(b[c])).abs() > TINT_LEVELS))
        .map(|(b, a)| (*b, *a))
        .collect();
    if moved.len() * 10 > before.cells.len() * TINT_SHARE {
        most_common(moved)
    } else {
        None
    }
}

/// The key of the box `area` of a change: the most common before and after colour among its
/// pixels that differ more than a film's frames may, or else among those that differ at all,
/// leaving out those that only show the `tint`: under a strong tint every pixel of a box
/// changes, its background too, which would key every box alike. None when none are left, a
/// box the background's change alone made.
fn key(before: &Image, after: &Image, tint: Option<Key>, area: Box4) -> Option<Key> {
    let w = before.w;
    let pairs = |far: i16| {
        pixels(w, area)
            .filter_map(|i| {
                let (b, a) = (&before.px[i..i + 3], &after.px[i..i + 3]);
                let most = (0..3).map(|c| i16::from(b[c].abs_diff(a[c]))).max()?;
                let pair = ([b[0], b[1], b[2]], [a[0], a[1], a[2]]);
                (most > far && Some(quantised(pair)) != tint).then_some(pair)
            })
            .collect::<Vec<_>>()
    };
    let far = pairs(PIX_THRESH);
    most_common(if far.is_empty() { pairs(0) } else { far })
}

/// A pair of colours at 16 levels a channel.
fn quantised((b, a): ([u8; 3], [u8; 3])) -> Key {
    Key([
        b[0] >> 4,
        b[1] >> 4,
        b[2] >> 4,
        a[0] >> 4,
        a[1] >> 4,
        a[2] >> 4,
    ])
}

/// The most common of `pairs` of colours at 16 levels a channel, the lowest key of those as
/// common; None for none.
fn most_common(pairs: impl IntoIterator<Item = ([u8; 3], [u8; 3])>) -> Option<Key> {
    let mut counts: HashMap<Key, usize> = HashMap::new();
    for pair in pairs {
        *counts.entry(quantised(pair)).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|x, y| x.1.cmp(&y.1).then(y.0.cmp(&x.0)))
        .map(|(k, _)| k)
}
