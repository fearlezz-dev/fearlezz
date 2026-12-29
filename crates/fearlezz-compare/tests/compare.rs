//! Comparing films fed frame by frame: their states, what changed, where and when.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

use fearlezz_compare::{Comparison, Cut, Film, Format, Picture, Reread, Unfit, Verdict, compare};
use fearlezz_proof::media::{Mark, Marks, Span, Timing, same_change};

/// A film in memory: each frame's bytes, in one format and size, a tenth of a second each.
struct Frames {
    format: Format,
    w: usize,
    h: usize,
    each: Vec<Vec<u8>>,
}

impl Frames {
    /// A white RGB film of `n` frames with a black box at `x` from frame `from` on.
    fn boxed(w: usize, h: usize, n: usize, x: usize, from: usize) -> Frames {
        let frames = (0..n)
            .map(|i| {
                let mut px = vec![255u8; w * h * 3];
                if i >= from {
                    for y in 10..30 {
                        for xx in x..x + 20 {
                            px[(y * w + xx) * 3..][..3].fill(0);
                        }
                    }
                }
                px
            })
            .collect();
        Frames {
            format: Format::Rgb,
            w,
            h,
            each: frames,
        }
    }

    fn cut(&self) -> Film {
        let mut cut = Cut::new(self.w, self.h, self.each.len());
        for (i, f) in self.each.iter().enumerate() {
            let picture = Picture::new(self.format, self.w, self.h, f).unwrap();
            cut.push(&picture, i as f64 / 10.0, 0.1).unwrap();
        }
        cut.finish()
    }

    /// Its second read, which gives only the frames in `pick` when asked, as ffmpeg does.
    fn again(&self, pick: Option<Vec<usize>>) -> Again<'_> {
        Again {
            frames: self,
            next: 0,
            pick,
        }
    }
}

struct Again<'a> {
    frames: &'a Frames,
    next: usize,
    pick: Option<Vec<usize>>,
}

impl Reread for Again<'_> {
    type Error = Unfit;

    fn next(&mut self) -> Result<Option<(usize, Picture<'_>)>, Unfit> {
        let index = match &self.pick {
            Some(pick) => match pick.get(self.next) {
                Some(&i) => i,
                None => return Ok(None),
            },
            None => self.next,
        };
        self.next += 1;
        let Some(f) = self.frames.each.get(index) else {
            return Ok(None);
        };
        let p = Picture::new(self.frames.format, self.frames.w, self.frames.h, f)?;
        Ok(Some((index, p)))
    }
}

fn compared(before: &Frames, after: &Frames) -> Comparison {
    compare(
        &before.cut(),
        before.again(None),
        &after.cut(),
        after.again(None),
    )
    .unwrap()
}

#[test]
fn a_film_is_cut_into_its_stable_states() {
    let film = Frames::boxed(64, 48, 20, 10, 10).cut();
    assert_eq!(film.frames, 20);
    assert_eq!(film.states.len(), 2);
    assert_eq!(film.states[1].frame, 10);
    assert!((film.states[1].start - 1.0).abs() < 1e-9);
    assert!((film.states[0].dur - 1.0).abs() < 1e-9);
    assert!((film.total - 2.0).abs() < 1e-9);
}

/// A caller that keeps frames for the second read, as the page does, keeps those that start a
/// state: the frames after which the cut counts one more.
#[test]
fn the_cut_counts_its_states_as_frames_arrive() {
    let frames = Frames::boxed(64, 48, 20, 10, 10);
    let mut cut = Cut::new(64, 48, 20);
    let mut starts = Vec::new();
    for (i, f) in frames.each.iter().enumerate() {
        let had = cut.states();
        cut.push(
            &Picture::new(Format::Rgb, 64, 48, f).unwrap(),
            i as f64 / 10.0,
            0.1,
        )
        .unwrap();
        if cut.states() > had {
            starts.push(i);
        }
    }
    assert_eq!(starts, [0, 10]);
}

#[test]
fn the_same_film_twice_is_the_same() {
    let film = Frames::boxed(64, 48, 20, 10, 10);
    let c = compared(&film, &film);
    assert_eq!(c.verdict, Verdict::Same, "{c:?}");
}

#[test]
fn a_moved_box_is_a_change_at_its_moment_around_both_places() {
    let c = compared(
        &Frames::boxed(64, 48, 20, 5, 10),
        &Frames::boxed(64, 48, 20, 35, 10),
    );
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    assert_eq!(c.moments.len(), 1, "{c:?}");
    let m = &c.moments[0];
    assert!((m.after.0 - 1.0).abs() < 1e-9, "{m:?}");
    assert!(m.area[0] <= 5 && m.area[2] >= 55, "{m:?}");
}

#[test]
fn a_later_box_is_only_timing() {
    let c = compared(
        &Frames::boxed(64, 48, 20, 10, 10),
        &Frames::boxed(64, 48, 25, 10, 15),
    );
    assert_eq!(c.verdict, Verdict::Timing, "{c:?}");
    assert!((c.max_shift - 0.5).abs() < 1e-9, "{c:?}");
}

/// A second read that gives only the states' first frames gives the same comparison.
#[test]
fn a_second_read_of_only_the_first_frames_of_states_is_enough() {
    let (before, after) = (
        Frames::boxed(64, 48, 20, 5, 10),
        Frames::boxed(64, 48, 20, 35, 10),
    );
    let (b, a) = (before.cut(), after.cut());
    let starts = |f: &Film| Some(f.states.iter().map(|s| s.frame).collect());
    let picked = compare(&b, before.again(starts(&b)), &a, after.again(starts(&a))).unwrap();
    assert_eq!(
        format!("{picked:?}"),
        format!("{:?}", compared(&before, &after))
    );
}

#[test]
fn films_of_different_sizes_are_changed_whole_without_a_second_read() {
    let (before, after) = (
        Frames::boxed(64, 48, 3, 5, 1),
        Frames::boxed(48, 64, 3, 5, 1),
    );
    let empty = Frames {
        each: Vec::new(),
        ..Frames::boxed(64, 48, 0, 0, 0)
    };
    let c = compare(
        &before.cut(),
        empty.again(None),
        &after.cut(),
        empty.again(None),
    )
    .unwrap();
    assert_eq!(c.verdict, Verdict::Changed);
    assert_eq!(c.moments[0].area, [0, 0, 48, 64]);
}

#[test]
fn a_second_read_that_ends_early_says_which_frame_it_missed() {
    let film = Frames::boxed(64, 48, 20, 5, 10);
    let other = Frames::boxed(64, 48, 20, 35, 10);
    let short = Frames {
        each: film.each[..5].to_vec(),
        ..Frames::boxed(64, 48, 0, 0, 0)
    };
    let err = compare(
        &film.cut(),
        short.again(None),
        &other.cut(),
        other.again(None),
    );
    assert_eq!(err.unwrap_err(), Unfit::Ended { frame: 10 });
}

#[test]
fn a_frame_of_another_size_is_refused() {
    let mut cut = Cut::new(64, 48, 2);
    let px = vec![0u8; 32 * 48 * 3];
    let picture = Picture::new(Format::Rgb, 32, 48, &px).unwrap();
    assert_eq!(
        cut.push(&picture, 0.0, 0.1),
        Err(Unfit::Size {
            film: (64, 48),
            frame: (32, 48)
        })
    );
}

/// A film larger than 720p is compared smaller; a still keeps its size; boxes come back in the
/// film's own pixels.
#[test]
fn a_large_film_is_compared_at_720p_and_answers_in_its_own_pixels() {
    assert_eq!(Cut::new(1920, 1080, 2).finish().seen(), (1280, 720));
    assert_eq!(Cut::new(1920, 1080, 1).finish().seen(), (1920, 1080));
    let yuv = |x: usize| {
        let (w, h) = (1600, 900);
        let frames = (0..2)
            .map(|i| {
                let mut y = vec![235u8; w * h];
                if i == 1 {
                    for row in 200..400 {
                        y[row * w + x..][..300].fill(16);
                    }
                }
                [y, vec![128u8; Format::Yuv420.len(w, h) - w * h]].concat()
            })
            .collect();
        Frames {
            format: Format::Yuv420,
            w,
            h,
            each: frames,
        }
    };
    let c = compared(&yuv(400), &yuv(1000));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    let area = c.moments[0].area;
    assert!(
        area[0] <= 400 && (1300..=1600).contains(&area[2]),
        "{area:?}"
    );
    assert!(area[1] <= 200 && (400..=900).contains(&area[3]), "{area:?}");
}

/// A still: one frame of `w` by `h` RGB pixels of colour `bg`, with `f` drawing on it.
fn still(w: usize, h: usize, bg: [u8; 3], f: impl Fn(&mut [u8], usize)) -> Frames {
    let mut px = bg.repeat(w * h);
    f(&mut px, w);
    Frames {
        format: Format::Rgb,
        w,
        h,
        each: vec![px],
    }
}

/// Fills the `x0..x1` by `y0..y1` rectangle of `px`, `w` wide, with colour `c`.
fn fill(px: &mut [u8], w: usize, (x0, x1): (usize, usize), (y0, y1): (usize, usize), c: [u8; 3]) {
    for y in y0..y1 {
        for x in x0..x1 {
            px[(y * w + x) * 3..][..3].copy_from_slice(&c);
        }
    }
}

#[test]
fn a_faint_block_moved_in_a_still_is_a_change() {
    let at = |y: usize| {
        still(200, 120, [13, 14, 17], move |px, w| {
            fill(px, w, (20, 180), (y, y + 40), [30, 32, 39]);
        })
    };
    let c = compared(&at(20), &at(32));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
}

#[test]
fn an_antialiased_edge_drawn_differently_in_a_still_is_the_same() {
    // A black block on white whose right edge is one column of grey, a shade apart.
    let edge = |grey: u8| {
        still(120, 80, [255; 3], move |px, w| {
            fill(px, w, (20, 60), (20, 60), [0; 3]);
            fill(px, w, (60, 61), (20, 60), [grey; 3]);
        })
    };
    let c = compared(&edge(120), &edge(170));
    assert_eq!(c.verdict, Verdict::Same, "{c:?}");
}

/// An icon of thin strokes with round ends, a tenth as wide as it is: lines between points of a
/// square from -0.5 to 0.5.
type Icon = &'static [[(f64, f64); 2]];

const ARROW: Icon = &[
    [(0.0, 0.35), (0.0, -0.35)],
    [(-0.35, 0.0), (0.0, -0.35)],
    [(0.35, 0.0), (0.0, -0.35)],
];
const CHEVRON: Icon = &[[(-0.15, -0.35), (0.2, 0.0)], [(0.2, 0.0), (-0.15, 0.35)]];
const PLUS: Icon = &[[(0.0, -0.35), (0.0, 0.35)], [(-0.35, 0.0), (0.35, 0.0)]];

/// A still of `icon`, `size` pixels wide around `(x, y)`, in colour `ink` on plain `ground`. Each
/// pixel is as much ink as the icon covers of it, as a browser draws it.
fn stroked(icon: Icon, size: f64, (x, y): (f64, f64), [ink, ground]: [[u8; 3]; 2]) -> Frames {
    const PARTS: usize = 8;
    let apart = |px: f64, py: f64, [(ax, ay), (bx, by)]: [(f64, f64); 2]| {
        let (dx, dy) = (bx - ax, by - ay);
        let t = ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy);
        let t = t.clamp(0.0, 1.0);
        (px - ax - t * dx).hypot(py - ay - t * dy)
    };
    let covers = |px: f64, py: f64| {
        let (px, py) = ((px - x) / size, (py - y) / size);
        icon.iter().any(|line| apart(px, py, *line) <= 0.05)
    };
    still(80, 80, ground, |px, w| {
        for (i, p) in px.chunks_mut(3).enumerate() {
            let sub = |k: usize| (k as f64 + 0.5) / PARTS as f64;
            let covered = (0..PARTS * PARTS)
                .filter(|k| {
                    covers(
                        (i % w) as f64 + sub(k % PARTS),
                        (i / w) as f64 + sub(k / PARTS),
                    )
                })
                .count();
            for (c, (ink, ground)) in p.iter_mut().zip(ink.iter().zip(ground)) {
                let (ink, ground) = (usize::from(*ink), usize::from(ground));
                let mixed = ink * covered + ground * (PARTS * PARTS - covered);
                *c = u8::try_from(mixed / (PARTS * PARTS)).unwrap();
            }
        }
    })
}

const LIGHT_ON_GREEN: [[u8; 3]; 2] = [[240, 240, 235], [30, 90, 60]];
const DARK_ON_WHITE: [[u8; 3]; 2] = [[20, 20, 20], [255, 255, 255]];
const GREY_ON_WHITE: [[u8; 3]; 2] = [[150, 150, 150], [255, 255, 255]];

/// Two small pluses beside each other, and the same a quarter of a pixel further apart each when
/// drawn 20 pixels wide.
const PAIR: Icon = &[
    [(-0.45, 0.0), (-0.15, 0.0)],
    [(-0.3, -0.15), (-0.3, 0.15)],
    [(0.15, 0.0), (0.45, 0.0)],
    [(0.3, -0.15), (0.3, 0.15)],
];
const PAIR_APART: Icon = &[
    [(-0.4625, 0.0), (-0.1625, 0.0)],
    [(-0.3125, -0.15), (-0.3125, 0.15)],
    [(0.1625, 0.0), (0.4625, 0.0)],
    [(0.3125, -0.15), (0.3125, 0.15)],
];

/// Every edge of a thin icon drawn a little smaller moves by about a pixel, so all of it looks
/// like antialiasing; that it is smaller does not.
#[test]
fn an_icon_of_thin_strokes_drawn_smaller_in_a_still_is_a_change() {
    for (name, icon) in [("arrow", ARROW), ("chevron", CHEVRON), ("plus", PLUS)] {
        for colours in [LIGHT_ON_GREEN, DARK_ON_WHITE, GREY_ON_WHITE] {
            for (from, to) in [(24.0, 21.0), (21.0, 24.0), (38.0, 34.0)] {
                let at = |size| stroked(icon, size, (40.0, 40.0), colours);
                let c = compared(&at(from), &at(to));
                assert_eq!(
                    c.verdict,
                    Verdict::Changed,
                    "{name} {from} to {to} in {colours:?}: {c:?}"
                );
                let area = c.moments[0].area;
                assert!(
                    area[0] <= 34 && area[1] <= 34 && area[2] >= 46 && area[3] >= 46,
                    "the box is around the whole {name}: {area:?}"
                );
            }
        }
    }
}

/// An arrow that shrinks towards its tip leaves the tip as it was, past the box around what
/// changed.
#[test]
fn an_icon_with_a_part_that_stays_is_judged_whole() {
    let at = |size: f64| stroked(ARROW, size, (40.0, 30.0 + 0.4 * size), DARK_ON_WHITE);
    let c = compared(&at(38.0), &at(34.0));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
}

/// Two small things near each other, such as letters, that each move a fraction of a pixel spread
/// their ink most of all that is no change.
#[test]
fn two_small_things_a_fraction_of_a_pixel_further_apart_in_a_still_are_the_same() {
    for colours in [LIGHT_ON_GREEN, DARK_ON_WHITE, GREY_ON_WHITE] {
        let at = |icon| stroked(icon, 20.0, (40.0, 40.0), colours);
        let c = compared(&at(PAIR), &at(PAIR_APART));
        assert_eq!(c.verdict, Verdict::Same, "{colours:?}: {c:?}");
    }
}

/// The control of the two resized ones: the same icon drawn up to half a pixel apart changes its
/// edges as strongly, and is no change.
#[test]
fn an_icon_of_thin_strokes_drawn_half_a_pixel_apart_in_a_still_is_the_same() {
    for (name, icon) in [("arrow", ARROW), ("chevron", CHEVRON), ("plus", PLUS)] {
        for colours in [LIGHT_ON_GREEN, DARK_ON_WHITE, GREY_ON_WHITE] {
            for size in [21.0, 38.0] {
                let at = |x, y| stroked(icon, size, (40.3 + x, 40.2 + y), colours);
                for (x, y) in [(0.25, 0.0), (0.0, 0.5), (0.3, 0.4), (0.5, 0.5)] {
                    let c = compared(&at(0.0, 0.0), &at(x, y));
                    assert_eq!(
                        c.verdict,
                        Verdict::Same,
                        "{name} of {size} moved {x}, {y} in {colours:?}: {c:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_change_of_fewer_than_30_pixels_in_a_still_is_the_same() {
    let dot = |side: usize| {
        still(100, 100, [255; 3], move |px, w| {
            fill(px, w, (40, 40 + side), (40, 40 + side), [200, 0, 0]);
        })
    };
    let blank = still(100, 100, [255; 3], |_, _| {});
    assert_eq!(
        compared(&blank, &dot(5)).verdict,
        Verdict::Same,
        "25 pixels"
    );
    let c = compared(&blank, &dot(6));
    assert_eq!(c.verdict, Verdict::Changed, "36 pixels: {c:?}");
}

/// A changed still's parts: each box of its change with its key, the most common before and
/// after colour of the pixels it changed, 16 levels a channel.
fn keys(c: &Comparison) -> Vec<String> {
    c.parts.iter().map(|p| p.key.to_string()).collect()
}

/// Two buttons on a light page: one at `x` in `colour`, and one more at the bottom in `other`.
fn page(x: usize, colour: [u8; 3], other: [u8; 3]) -> Frames {
    still(240, 160, [250, 250, 250], move |px, w| {
        fill(px, w, (x, x + 40), (20, 40), colour);
        fill(px, w, (20, 60), (120, 140), other);
    })
}

#[test]
fn a_changed_still_keys_each_box_by_its_most_common_colour_change() {
    let c = compared(
        &page(20, [200, 0, 0], [0, 0, 0]),
        &page(20, [0, 0, 200], [0, 0, 0]),
    );
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    assert_eq!(c.tint, None, "{c:?}");
    assert_eq!(keys(&c), ["c0000c"], "{c:?}");
    let area = c.parts[0].area;
    assert!(
        area[0] <= 20 && area[2] >= 60 && area[1] <= 20 && area[3] >= 40,
        "{area:?}"
    );
}

#[test]
fn the_same_change_elsewhere_has_the_same_key_and_another_change_another() {
    let red = page(20, [200, 0, 0], [0, 0, 0]);
    let here = compared(&red, &page(20, [0, 0, 200], [0, 0, 0]));
    let there = compared(
        &page(140, [200, 0, 0], [0, 0, 0]),
        &page(140, [0, 0, 200], [0, 0, 0]),
    );
    assert_eq!(keys(&here), keys(&there));
    // A strong change in one place is no tint, however far a blur spreads it.
    assert_eq!(there.tint, None, "{there:?}");
    let green = compared(&red, &page(20, [0, 200, 0], [0, 0, 0]));
    assert_ne!(keys(&here), keys(&green));
    let both = compared(&red, &page(20, [0, 0, 200], [0, 160, 0]));
    assert_eq!(keys(&both), ["c0000c", "0000a0"], "{both:?}");
}

/// Whether one look at one of the stills of `all`, each before and after, answers for all.
fn one_change(all: &[(&Frames, &Frames)]) -> bool {
    let all: Vec<Comparison> = all.iter().map(|(b, a)| compared(b, a)).collect();
    assert!(all.iter().all(|c| c.verdict == Verdict::Changed), "{all:?}");
    let groups = same_change(&all.iter().map(Some).collect::<Vec<_>>());
    groups.len() == 1 && groups[0].len() == all.len()
}

/// A page of colour `paper` with letters in `ink`, each at its place across and with its arm at
/// its height.
fn letters(paper: [u8; 3], ink: [u8; 3], each: &[(usize, usize)]) -> Frames {
    still(240, 160, paper, |px, w| {
        for &(x, arm) in each {
            fill(px, w, (x, x + 3), (40, 60), ink);
            fill(px, w, (x, x + 12), (40 + arm, 43 + arm), ink);
        }
    })
}

/// Paper and ink for [`letters`]: strong, and faint enough that a film would not show it.
const PAPER: [u8; 3] = [250, 250, 250];
const INK: [u8; 3] = [20, 20, 30];
const FAINT: [u8; 3] = [236, 236, 238];

/// A letter that became another one is not the same change as one that became a third, though
/// both are ink on paper before and after, however faint; the same letters elsewhere are.
#[test]
fn another_letter_in_the_same_colours_is_another_change() {
    for ink in [INK, FAINT] {
        let at = |x: usize, arm: usize| letters(PAPER, ink, &[(x, arm)]);
        let from = at(40, 0);
        assert!(one_change(&[
            (&from, &at(40, 8)),
            (&at(150, 0), &at(150, 8))
        ]));
        assert!(!one_change(&[(&from, &at(40, 8)), (&from, &at(40, 14))]));
        // Nor is one a single pixel off, which in small text may be another letter.
        assert!(!one_change(&[(&from, &at(40, 8)), (&from, &at(40, 9))]));
    }
}

/// Whether who looked at the still `seen` has seen all that changed on `other`.
fn shows(seen: (&Frames, &Frames), other: (&Frames, &Frames)) -> bool {
    compared(seen.0, seen.1).shows(&compared(other.0, other.1))
}

/// A look at a still answers for one on which less changed, never for one on which the same
/// changed once more, or something faint beside it.
#[test]
fn a_look_answers_for_a_still_with_less_and_never_for_one_with_more() {
    let before = letters(PAPER, INK, &[(40, 0), (150, 0)]);
    let one = letters(PAPER, INK, &[(40, 8), (150, 0)]);
    let both = letters(PAPER, INK, &[(40, 8), (150, 8)]);
    let other = letters(PAPER, INK, &[(40, 0), (150, 8)]);
    assert!(one_change(&[(&before, &one), (&before, &other)]));
    assert!(shows((&before, &both), (&before, &one)));
    assert!(!shows((&before, &one), (&before, &both)));
    let mut faint = letters(PAPER, INK, &[(40, 8), (150, 0)]);
    fill(&mut faint.each[0], 240, (100, 130), (110, 130), FAINT);
    assert!(shows((&before, &faint), (&before, &one)));
    assert!(!shows((&before, &one), (&before, &faint)));
}

/// The words in a box say which box it is, however far from its edge they are, and also when the
/// edge is dashed, so that each dash is a change of its own.
#[test]
fn a_box_with_other_words_is_another_change() {
    let of = |high: usize, dash: usize, edge: [u8; 3], words: usize, ink: [u8; 3]| {
        let mut all = vec![((160, 160 + words), (44 + high / 2, 56 + high / 2), ink)];
        for x in (100..300).step_by(12) {
            all.extend([50, 48 + high].map(|y| ((x, x + dash), (y, y + 2), edge)));
        }
        for y in (50..50 + high).step_by(12) {
            let down = (y, (y + dash).min(50 + high));
            all.extend([100, 302].map(|x| ((x, x + 2), down, edge)));
        }
        blocks(&all)
    };
    let (grey, blue) = ([150, 150, 150], [0, 90, 230]);
    for (high, dash) in [(48, 6), (48, 12), (96, 12), (108, 12), (216, 6), (216, 12)] {
        let turned = |words: usize| {
            let still = |edge| of(high, dash, edge, words, INK);
            compared(&still(grey), &still(blue))
        };
        let (one, other) = (turned(40), turned(70));
        assert!(one.shows(&turned(40)), "{high} high, dashes of {dash}");
        assert!(!one.shows(&other), "{high} high, dashes of {dash}");
        assert!(!other.shows(&one), "{high} high, dashes of {dash}");
    }
    // Its words turned faint as well, or it turned back, which who saw the first has not seen.
    let still = |edge, ink| of(216, 12, edge, 40, ink);
    let (before, after) = (still(grey, INK), still(blue, INK));
    assert!(!shows(
        (&before, &after),
        (&before, &still(blue, [20, 20, 31]))
    ));
    assert!(!shows((&before, &after), (&after, &before)));
}

/// The very same pixels may change in other words: what lies close to a change says what it is,
/// so a still on which that differs keeps its own look.
#[test]
fn the_same_pixels_changed_in_another_word_are_another_change() {
    // An accent that comes above a letter, which has an opening to the right or none.
    let accented = |open: bool, accent: bool| {
        still(160, 100, PAPER, move |px, w| {
            fill(px, w, (40, 52), (40, 52), INK);
            fill(px, w, (43, if open { 52 } else { 49 }), (43, 49), PAPER);
            if accent {
                fill(px, w, (43, 49), (31, 37), INK);
            }
        })
    };
    // A number of small digits that gets a nought more, its first digit narrow or wide.
    let number = |first: usize, noughts: usize| {
        still(160, 100, PAPER, move |px, w| {
            fill(px, w, (40, 40 + first), (40, 50), INK);
            for i in 1..=noughts {
                fill(px, w, (40 + i * 8, 46 + i * 8), (40, 50), INK);
            }
        })
    };
    for (seen, other) in [
        (
            [accented(true, false), accented(true, true)],
            [accented(false, false), accented(false, true)],
        ),
        ([number(2, 1), number(2, 2)], [number(6, 1), number(6, 2)]),
    ] {
        let ([a, b], [c, d]) = (&seen, &other);
        assert!(shows((a, b), (a, b)), "the same word is the same change");
        assert!(!shows((a, b), (c, d)), "another word is another change");
        assert!(!shows((c, d), (a, b)), "another word is another change");
    }
}

/// Large text is told apart as small text is: what stands beside a change counts further off the
/// higher the change is, so another number or word in the same line keeps a still apart.
#[test]
fn the_same_letter_changed_in_other_large_words_is_another_change() {
    // Digits on one line, each a block `scale` times 6 wide and 10 high, the first narrow or wide.
    let number = |scale: usize, first: usize, digits: usize| {
        still(700, 160, PAPER, move |px, w| {
            for i in 0..digits {
                let (x, wide) = (150 + i * 8 * scale, if i == 0 { first } else { 6 });
                fill(px, w, (x, x + wide * scale), (40, 40 + 10 * scale), INK);
            }
        })
    };
    // One digit more after two, three and four, from small text to a headline.
    for scale in [1, 2, 4, 8] {
        for digits in [2, 3, 4] {
            let of = |first: usize| {
                let (before, after) = (
                    number(scale, first, digits),
                    number(scale, first, digits + 1),
                );
                compared(&before, &after)
            };
            let (narrow, wide) = (of(2), of(6));
            assert!(narrow.shows(&of(2)), "{scale} {digits}");
            assert!(!narrow.shows(&wide), "{scale} {digits}");
            assert!(!wide.shows(&narrow), "{scale} {digits}");
        }
    }
}

/// A mark that is low itself, such as an accent, belongs to a letter higher than it, which says
/// what it is at every size of text.
#[test]
fn an_accent_on_another_large_letter_is_another_change() {
    let letter = |scale: usize, open: bool, accent: bool| {
        still(160 * scale, 100 * scale, PAPER, move |px, w| {
            let mut block = |x: (usize, usize), y: (usize, usize), colour| {
                let scaled = |(from, to)| (from * scale, to * scale);
                fill(px, w, scaled(x), scaled(y), colour);
            };
            block((40, 52), (40, 52), INK);
            block((43, if open { 52 } else { 49 }), (43, 49), PAPER);
            if accent {
                block((43, 49), (31, 37), INK);
            }
        })
    };
    for scale in [1, 2, 4] {
        let of = |open| compared(&letter(scale, open, false), &letter(scale, open, true));
        assert!(of(true).shows(&of(true)), "{scale}");
        assert!(!of(true).shows(&of(false)), "{scale}");
        assert!(!of(false).shows(&of(true)), "{scale}");
    }
}

/// A block of one colour: its span across, its span down and the colour.
type Block = ((usize, usize), (usize, usize), [u8; 3]);

/// A still 400 by 300 with `blocks` on it.
fn blocks(blocks: &[Block]) -> Frames {
    still(400, 300, PAPER, |px, w| {
        for &(x, y, colour) in blocks {
            fill(px, w, x, y, colour);
        }
    })
}

/// A mark says the letter it is on also when that letter begins with a bar wider than the mark,
/// as a T does, and when the mark is below its letter, as a cedilla is.
#[test]
fn a_mark_above_a_bar_or_below_a_letter_is_told_apart_by_its_letter() {
    let of = |mark: (usize, usize), letter: &[Block]| {
        let marked = [letter, &[((96, 104), mark, INK)]].concat();
        compared(&blocks(letter), &blocks(&marked))
    };
    // A bar with a stem in its middle, or at its left.
    let bar = ((84, 116), (115, 122), INK);
    let stems = [((96, 104), (122, 160), INK), ((84, 92), (122, 160), INK)];
    let [middle, left] = stems.map(|stem| of((100, 108), &[bar, stem]));
    assert!(!middle.shows(&left) && !left.shows(&middle), "above a bar");
    // The same letters upside down, with the mark below.
    let bar = ((84, 116), (86, 93), INK);
    let stems = [((96, 104), (48, 86), INK), ((84, 92), (48, 86), INK)];
    let [middle, left] = stems.map(|stem| of((100, 108), &[bar, stem]));
    assert!(!middle.shows(&left) && !left.shows(&middle), "below a bar");
}

/// Another line of text, apart from the changed word by plain ground, is no part of it.
#[test]
fn another_line_of_text_does_not_keep_a_still_apart() {
    let of = |arm: usize, wide: usize| {
        blocks(&[
            ((100, 104), (100, 120), INK),
            ((100, 116), (100 + arm, 104 + arm), INK),
            ((100, 100 + wide), (130, 150), INK),
        ])
    };
    let (short, long) = ((of(0, 12), of(12, 12)), (of(0, 90), of(12, 90)));
    assert!(shows((&short.0, &short.1), (&long.0, &long.1)));
}

/// Two panels of which one shows now what the other showed, seen to come and go on ground of
/// their own colours, are not the same two on ground that says neither.
#[test]
fn ends_that_came_and_went_are_not_ends_that_only_changed() {
    let (white, yellow, blue, grey) = ([255; 3], [250, 220, 0], [0, 90, 230], [150; 3]);
    let of = |ground: [[u8; 3]; 2], panels: [[u8; 3]; 2]| {
        blocks(&[
            ((0, 200), (0, 300), ground[0]),
            ((200, 400), (0, 300), ground[1]),
            ((20, 144), (50, 174), grey),
            ((22, 24), (52, 54), INK),
            ((240, 364), (50, 174), grey),
            ((32, 132), (62, 162), panels[0]),
            ((252, 352), (62, 162), panels[1]),
        ])
    };
    let [own, other] = [[white, yellow], [INK, INK]]
        .map(|ground| compared(&of(ground, [blue, yellow]), &of(ground, [white, blue])));
    assert!(own.shows(&own) && other.shows(&other));
    assert!(!own.shows(&other) && !other.shows(&own));
}

/// Plain ground beside a change says no more than the edge of the still, so the same edit near an
/// edge and far from one is one change; anything on that ground keeps it apart.
#[test]
fn ground_beside_a_change_is_as_good_as_the_edge() {
    let button = |x: usize, colour: [u8; 3], beside: bool| {
        still(400, 100, PAPER, move |px, w| {
            fill(px, w, (x, x + 40), (40, 60), colour);
            if beside {
                fill(px, w, (x + 70, x + 80), (45, 55), INK);
            }
        })
    };
    let (red, blue) = ([230, 0, 0], [0, 0, 230]);
    let at = |x: usize, beside: bool| compared(&button(x, red, beside), &button(x, blue, beside));
    for x in [20, 180, 340] {
        assert!(at(180, false).shows(&at(x, false)), "{x}");
    }
    assert!(!at(180, false).shows(&at(180, true)));
    assert!(!at(180, true).shows(&at(180, false)));
}

/// A mark that moved from one field to another is one change though the fields hold other words
/// and the other one had a mark of its own before: who saw it move has not seen it go.
#[test]
fn a_mark_that_moved_between_fields_that_differ_is_one_change() {
    let (grey, blue, red) = ([200, 200, 200], [0, 90, 230], [230, 0, 0]);
    let fields = |edges: [[u8; 3]; 2], words: [usize; 2]| {
        still(300, 260, [255, 255, 255], move |px, w| {
            for (i, (edge, word)) in edges.into_iter().zip(words).enumerate() {
                let y = 20 + i * 120;
                fill(px, w, (20, 220), (y, y + 60), edge);
                fill(px, w, (22, 218), (y + 2, y + 58), [255, 255, 255]);
                fill(px, w, (40, 40 + word), (y + 24, y + 34), INK);
            }
        })
    };
    for words in [[30, 50], [30, 30]] {
        let from = fields([blue, red], words);
        let moved = fields([grey, blue], words);
        let gone = fields([grey, red], words);
        assert!(shows((&from, &moved), (&from, &moved)), "{words:?}");
        assert!(!shows((&from, &moved), (&from, &gone)), "{words:?}");
    }
}

/// What came in one place and went in another may be one thing that moved, also across grounds
/// of other colours, so a still on which it landed elsewhere is never answered for by one that
/// shows both ends apart.
#[test]
fn what_came_and_what_went_are_one_change() {
    let at = |x: usize| {
        still(400, 200, [255, 255, 255], move |px, w| {
            fill(px, w, (0, 400), (20, 21), [90, 90, 90]);
            fill(px, w, (200, 400), (21, 200), [230, 230, 235]);
            fill(px, w, (x, x + 30), (14, 30), [0, 0, 230]);
        })
    };
    let from = at(40);
    let c = compared(&from, &at(240));
    assert_eq!(c.spots.len(), 1, "{:?}", c.spots);
    assert_eq!(c.spots[0].boxes.len(), 2, "{:?}", c.spots);
    assert!(!shows((&from, &at(240)), (&from, &at(340))));
}

/// A line whose brightness lies between what is above and below it reads as smoothing, which a
/// still's comparison does not count; who has not seen its new colour has not seen that still.
#[test]
fn a_change_the_comparison_does_not_count_is_seen_too() {
    let page = |button: [u8; 3], line: [u8; 3]| {
        still(160, 100, [255, 255, 255], move |px, w| {
            fill(px, w, (0, 160), (0, 30), [20, 20, 20]);
            fill(px, w, (0, 160), (30, 31), line);
            fill(px, w, (10, 40), (60, 80), button);
        })
    };
    let (red, blue, grey) = ([230, 0, 0], [0, 0, 230], [128, 128, 128]);
    let before = page(red, grey);
    let (button, line) = (page(blue, grey), page(blue, red));
    assert_eq!(
        compared(&before, &button).pairs[0].boxes,
        compared(&before, &line).pairs[0].boxes
    );
    assert!(!shows((&before, &button), (&before, &line)));
    assert!(shows((&before, &line), (&before, &button)));
}

/// A button that landed somewhere else is another change, though what left and what came look
/// the same; the whole move elsewhere on the page is not.
#[test]
fn how_far_a_thing_moved_keeps_a_still_apart() {
    let at = |x: usize, y: usize| {
        still(400, 200, [255, 255, 255], move |px, w| {
            fill(px, w, (x, x + 30), (y, y + 12), [0, 0, 230]);
        })
    };
    let from = at(40, 40);
    assert_eq!(compared(&from, &at(140, 40)).pairs[0].boxes.len(), 2);
    assert!(!one_change(&[(&from, &at(140, 40)), (&from, &at(240, 40))]));
    assert!(one_change(&[
        (&from, &at(140, 40)),
        (&at(60, 120), &at(160, 120))
    ]));
}

/// A choice that moved on in a row of equal options leaves one end and comes in another, and
/// neither end is plain ground: who saw the second chosen has not seen the third chosen, nor
/// none chosen at all.
#[test]
fn a_choice_that_moved_elsewhere_is_never_answered_for() {
    let (white, blue, grey) = ([255, 255, 255], [0, 90, 230], [150, 150, 150]);
    let radio = |chosen: Option<usize>| {
        still(300, 260, white, move |px, w| {
            for i in 0..4 {
                let (y, on) = (20 + i * 60, chosen == Some(i));
                let ink = if on { blue } else { grey };
                fill(px, w, (20, 38), (y, y + 18), ink);
                fill(px, w, (22, 36), (y + 2, y + 16), white);
                if on {
                    fill(px, w, (25, 33), (y + 5, y + 13), ink);
                }
                fill(px, w, (60, 100 + i * 30), (y + 4, y + 14), [20, 20, 20]);
            }
        })
    };
    let dots = |chosen: Option<usize>| {
        still(400, 100, white, move |px, w| {
            for i in 0..4 {
                let ink = if chosen == Some(i) { blue } else { grey };
                fill(px, w, (40 + i * 60, 50 + i * 60), (40, 50), ink);
            }
        })
    };
    // A mark on one of four swatches so small that the page shows around each.
    let swatches = |chosen: Option<usize>| {
        still(500, 120, white, move |px, w| {
            for i in 0..4 {
                let x = 20 + i * 100;
                fill(px, w, (x, x + 28), (40, 68), blue);
                if chosen == Some(i) {
                    fill(px, w, (x + 9, x + 19), (49, 59), [255, 220, 0]);
                }
            }
        })
    };
    // Tabs, each with a label of its own, so no end looks like the other.
    let tabs = |chosen: Option<usize>| {
        still(500, 100, white, move |px, w| {
            for i in 0..4 {
                let (x, on) = (20 + i * 110, chosen == Some(i));
                let (paper, ink) = if on {
                    (blue, white)
                } else {
                    (grey, [20, 20, 20])
                };
                fill(px, w, (x, x + 70), (40, 64), paper);
                fill(px, w, (x + 8, x + 20 + i * 12), (48, 56), ink);
            }
        })
    };
    let rows: [&dyn Fn(Option<usize>) -> Frames; 4] = [&radio, &dots, &swatches, &tabs];
    for (n, row) in rows.iter().enumerate() {
        let from = row(Some(0));
        let second = row(Some(1));
        assert!(shows((&from, &second), (&from, &second)), "{n}");
        for other in [Some(2), None] {
            assert!(
                !shows((&from, &second), (&from, &row(other))),
                "{n} {other:?}"
            );
        }
    }
}

/// What one place showed may show in two others now: all three are one change, so none of them
/// is answered for alone.
#[test]
fn what_shows_in_two_places_now_is_one_change() {
    let squares = |colours: [[u8; 3]; 3]| {
        still(400, 100, [255, 255, 255], move |px, w| {
            for (i, c) in colours.into_iter().enumerate() {
                fill(px, w, (40 + i * 60, 50 + i * 60), (40, 50), c);
            }
        })
    };
    let (blue, red, grey, dark) = ([0, 90, 230], [230, 0, 0], [150, 150, 150], [20, 20, 20]);
    let c = compared(&squares([blue, grey, dark]), &squares([red, blue, blue]));
    assert_eq!(c.spots.len(), 1, "{:?}", c.spots);
    assert_eq!(c.spots[0].boxes.len(), 3, "{:?}", c.spots);
}

/// Two changes that lie otherwise to each other than on the still looked at are not what was
/// seen: something is not where it was there.
#[test]
fn what_lies_otherwise_is_never_answered_for() {
    let page = |second: usize, arm: usize| letters(PAPER, INK, &[(40, arm), (second, arm)]);
    let seen = (&page(110, 0), &page(110, 8));
    assert_eq!(compared(seen.0, seen.1).spots.len(), 2);
    assert!(!shows(seen, (&page(190, 0), &page(190, 8))));
}

/// Marks that changed are a change no pixel shows, so such a still does not say its change.
#[test]
fn a_still_whose_marks_changed_never_joins() {
    let page = still(160, 100, [255, 255, 255], |_, _| {});
    for name in ["paid", "sent"] {
        let c = marked(
            (&page, marks(&[("opened", 0.0)])),
            (&page, marks(&[(name, 0.0)])),
        );
        assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
        assert_eq!(c.spots, [], "{c:?}");
    }
}

/// Under a theme's change of ground every pixel changes, so a card that did not follow it, or
/// words that changed with it, keep a still apart.
#[test]
fn a_change_under_a_tint_keeps_a_still_apart() {
    let (white, dark) = ([255, 255, 255], [18, 18, 18]);
    let card = |paper: [u8; 3], card: [u8; 3]| {
        still(240, 160, paper, move |px, w| {
            fill(px, w, (60, 120), (60, 90), card);
        })
    };
    let before = card(white, [250, 250, 250]);
    let (followed, gone) = (card(dark, [30, 30, 30]), card(dark, dark));
    assert!(one_change(&[(&before, &followed), (&before, &followed)]));
    assert!(!one_change(&[(&before, &followed), (&before, &gone)]));
    let words = |paper, arm| letters(paper, [120, 120, 130], &[(40, arm)]);
    let from = words(white, 0);
    assert!(!one_change(&[
        (&from, &words(dark, 0)),
        (&from, &words(dark, 8))
    ]));
}

/// A change too faint for a film still has a part in a still, so a page can show where it is.
#[test]
fn a_faint_change_has_a_part() {
    let at = |arm| letters(PAPER, FAINT, &[(40, arm)]);
    let c = compared(&at(0), &at(8));
    assert_eq!(c.parts.len(), 1, "{c:?}");
}

/// A tint over the whole page, as a theme's background change gives, is split off as one key
/// of its own: the boxes the rest of the change makes are keyed apart from it.
#[test]
fn a_background_tint_is_split_off_from_the_boxes() {
    let at = |bg: [u8; 3], colour: [u8; 3]| {
        still(240, 160, bg, move |px, w| {
            fill(px, w, (20, 60), (20, 40), colour);
        })
    };
    let tinted = compared(&at([250, 250, 250], [0; 3]), &at([235, 235, 250], [0; 3]));
    assert_eq!(tinted.verdict, Verdict::Changed, "{tinted:?}");
    assert_eq!(
        tinted.tint.map(|k| k.to_string()).as_deref(),
        Some("fffeef")
    );
    assert!(tinted.parts.is_empty(), "{tinted:?}");
    let both = compared(
        &at([250, 250, 250], [200, 0, 0]),
        &at([235, 235, 250], [0, 0, 200]),
    );
    assert!(both.tint.is_some(), "{both:?}");
    assert_eq!(keys(&both), ["c0000c"], "{both:?}");
}

/// Under a strong tint every pixel of a box changes, its background too; a box is keyed by the
/// pixels whose own detail changed, so two different edits under one tint stay apart.
#[test]
fn different_edits_under_one_strong_tint_have_different_keys() {
    let at = |bg: [u8; 3], colour: [u8; 3]| {
        still(240, 160, bg, move |px, w| {
            fill(px, w, (20, 60), (20, 40), colour);
        })
    };
    let (light, grey) = ([250, 250, 250], [190, 190, 200]);
    let blue = compared(&at(light, [200, 0, 0]), &at(grey, [0, 0, 200]));
    let yellow = compared(&at(light, [0, 160, 0]), &at(grey, [220, 220, 0]));
    assert_eq!(blue.tint, yellow.tint, "{blue:?}\n{yellow:?}");
    assert!(blue.tint.is_some(), "{blue:?}");
    assert_eq!(keys(&blue), ["c0000c"], "{blue:?}");
    assert_eq!(keys(&yellow), ["0a0dd0"], "{yellow:?}");
}

#[test]
fn an_unchanged_still_and_a_film_have_no_parts() {
    let red = page(20, [200, 0, 0], [0, 0, 0]);
    let same = compared(&red, &red);
    assert!(same.parts.is_empty() && same.tint.is_none(), "{same:?}");
    let film = compared(
        &Frames::boxed(64, 48, 20, 10, 10),
        &Frames::boxed(64, 48, 20, 30, 10),
    );
    assert_eq!(film.verdict, Verdict::Changed);
    assert!(film.parts.is_empty() && film.tint.is_none(), "{film:?}");
}

/// Marks at `at` seconds, named in order.
fn marks(at: &[(&str, f64)]) -> Marks {
    Marks {
        marks: at
            .iter()
            .map(|(name, at)| Mark {
                name: (*name).into(),
                at: *at,
                hidden: false,
            })
            .collect(),
        spans: Vec::new(),
    }
}

/// Compares `before` and `after`, each film with the marks its check said.
fn marked(before: (&Frames, Marks), after: (&Frames, Marks)) -> Comparison {
    let (mut b, mut a) = (before.0.cut(), after.0.cut());
    b.marks = before.1;
    a.marks = after.1;
    compare(&b, before.0.again(None), &a, after.0.again(None)).unwrap()
}

#[test]
fn a_box_as_long_after_its_mark_is_the_same_however_late_the_mark() {
    // The page took half a second longer to answer: the box came as long after the press.
    let c = marked(
        (
            &Frames::boxed(64, 48, 20, 10, 10),
            marks(&[("pressed", 0.9)]),
        ),
        (
            &Frames::boxed(64, 48, 25, 10, 15),
            marks(&[("pressed", 1.4)]),
        ),
    );
    assert_eq!(c.verdict, Verdict::Same, "{c:?}");
}

#[test]
fn a_box_later_after_the_same_mark_is_timing() {
    let c = marked(
        (
            &Frames::boxed(64, 48, 20, 10, 10),
            marks(&[("pressed", 0.9)]),
        ),
        (
            &Frames::boxed(64, 48, 25, 10, 15),
            marks(&[("pressed", 0.9)]),
        ),
    );
    assert_eq!(c.verdict, Verdict::Timing, "{c:?}");
    assert!((c.max_shift - 0.5).abs() < 1e-9, "{c:?}");
}

#[test]
fn a_box_later_inside_a_free_span_is_the_same() {
    let loading = |end: f64| Marks {
        marks: Vec::new(),
        spans: vec![Span {
            name: "loading".into(),
            start: 0.0,
            end,
            timing: Timing::Free,
        }],
    };
    // The box ends the loading; whatever came after it comes as long after.
    let c = marked(
        (&Frames::boxed(64, 48, 20, 10, 10), loading(1.05)),
        (&Frames::boxed(64, 48, 25, 10, 15), loading(1.55)),
    );
    assert_eq!(c.verdict, Verdict::Same, "{c:?}");
}

/// A film taken before its check marked anything is compared from its start, as it always was,
/// so marking a check's films is not itself a change.
#[test]
fn a_film_without_marks_is_timed_from_its_start() {
    let c = marked(
        (&Frames::boxed(64, 48, 20, 10, 10), Marks::default()),
        (
            &Frames::boxed(64, 48, 20, 10, 10),
            marks(&[("pressed", 0.9)]),
        ),
    );
    assert_eq!(c.verdict, Verdict::Same, "{c:?}");
    assert!(!c.marks_changed, "{c:?}");
}

#[test]
fn a_mark_one_film_has_and_the_other_not_is_a_change() {
    let c = marked(
        (
            &Frames::boxed(64, 48, 20, 10, 10),
            marks(&[("pressed", 0.9)]),
        ),
        (
            &Frames::boxed(64, 48, 20, 10, 10),
            marks(&[("pressed", 0.9), ("saved", 1.5)]),
        ),
    );
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    assert!(c.marks_changed, "{c:?}");
}

impl Frames {
    /// A white RGB film of runs of frames, each run blank or with a black box at its `x`.
    fn runs(w: usize, h: usize, runs: &[(usize, Option<usize>)]) -> Frames {
        let mut each = Vec::new();
        for &(n, x) in runs {
            for _ in 0..n {
                let mut px = vec![255u8; w * h * 3];
                if let Some(x) = x {
                    for y in 10..30 {
                        for xx in x..x + 20 {
                            px[(y * w + xx) * 3..][..3].fill(0);
                        }
                    }
                }
                each.push(px);
            }
        }
        Frames {
            format: Format::Rgb,
            w,
            h,
            each,
        }
    }
}

/// The marks cut both films into sections, and a state is only matched with one of the other
/// film's in the same section: a box that goes before the press and one that comes with it and
/// stays are two things, however alike they look.
#[test]
fn a_state_is_matched_only_within_its_marked_section() {
    let c = marked(
        (
            &Frames::runs(64, 48, &[(3, None), (5, Some(10)), (32, None)]),
            marks(&[("pressed", 1.0)]),
        ),
        (
            &Frames::runs(64, 48, &[(15, None), (25, Some(10))]),
            marks(&[("pressed", 1.5)]),
        ),
    );
    assert!(
        !c.pairs.iter().any(|p| p.before == 1 && p.after == 1),
        "the box before the press is not matched with the box after it: {:?}",
        c.pairs
    );
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
}

/// The films play on one timeline aligned at their marks: before the first mark the shorter
/// film starts later, so both reach the mark together, and after it each plays its own stretch,
/// the shorter holding its last frame for the rest.
#[test]
fn the_timeline_aligns_the_films_at_their_marks() {
    let c = marked(
        (
            &Frames::boxed(64, 48, 20, 10, 10),
            marks(&[("pressed", 0.9)]),
        ),
        (
            &Frames::boxed(64, 48, 26, 10, 15),
            marks(&[("pressed", 1.4)]),
        ),
    );
    let t = &c.timeline;
    assert_eq!(t.len(), 2, "{t:?}");
    let (lead, rest) = (&t[0], &t[1]);
    assert_eq!((lead.at, lead.length), (0.0, 1.4), "{t:?}");
    assert_eq!(
        (lead.before.from, lead.before.to, lead.before.delay),
        (0.0, 0.9, 0.5),
        "{t:?}"
    );
    assert_eq!(
        (lead.after.from, lead.after.to, lead.after.delay),
        (0.0, 1.4, 0.0),
        "{t:?}"
    );
    assert_eq!((rest.at, rest.length), (1.4, 1.2), "{t:?}");
    assert_eq!(
        (rest.before.from, rest.before.to, rest.before.delay),
        (0.9, 2.0, 0.0),
        "{t:?}"
    );
    assert_eq!(
        (rest.after.from, rest.after.to, rest.after.delay),
        (1.4, 2.6, 0.0),
        "{t:?}"
    );
}

/// Without marks the timeline is one section from both films' start, as they always played.
#[test]
fn without_marks_the_timeline_starts_both_films_together() {
    let c = compared(
        &Frames::boxed(64, 48, 20, 10, 10),
        &Frames::boxed(64, 48, 25, 10, 10),
    );
    let t = &c.timeline;
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!((t[0].at, t[0].length), (0.0, 2.5), "{t:?}");
    assert_eq!(
        (t[0].before.from, t[0].before.to, t[0].before.delay),
        (0.0, 2.0, 0.0),
        "{t:?}"
    );
    assert_eq!(
        (t[0].after.from, t[0].after.to, t[0].after.delay),
        (0.0, 2.5, 0.0),
        "{t:?}"
    );
}

/// A white film of 20 frames that fades through the greys `fade` from frame 5, then shows a
/// black box at `x` from frame 10.
fn faded(fade: [u8; 5], x: usize) -> Frames {
    let (w, h) = (64, 48);
    let each = (0..20)
        .map(|i| {
            let grey = if (5..10).contains(&i) {
                fade[i - 5]
            } else {
                255
            };
            let mut px = vec![grey; w * h * 3];
            if i >= 10 {
                fill(&mut px, w, (x, x + 20), (10, 30), [0, 0, 0]);
            }
            px
        })
        .collect();
    Frames {
        format: Format::Rgb,
        w,
        h,
        each,
    }
}

/// Free spans named `moving` over each stretch in `over`.
fn moving(over: &[(f64, f64)]) -> Marks {
    Marks {
        marks: Vec::new(),
        spans: over
            .iter()
            .map(|&(start, end)| Span {
                name: "moving".into(),
                start,
                end,
                timing: Timing::Free,
            })
            .collect(),
    }
}

#[test]
fn a_fade_inside_a_free_span_caught_differently_is_the_same() {
    let c = marked(
        (&faded([230, 180, 120, 60, 20], 10), moving(&[(0.5, 1.0)])),
        (&faded([200, 140, 90, 40, 250], 10), moving(&[(0.5, 1.0)])),
    );
    assert_eq!(c.verdict, Verdict::Same, "{c:?}");
}

#[test]
fn the_state_a_free_span_ends_on_is_still_compared() {
    let c = marked(
        (&faded([230, 180, 120, 60, 20], 10), moving(&[(0.5, 1.0)])),
        (&faded([230, 180, 120, 60, 20], 34), moving(&[(0.5, 1.0)])),
    );
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
}

#[test]
fn films_with_more_or_fewer_free_spans_still_have_the_same_marks() {
    let c = marked(
        (&faded([230, 180, 120, 60, 20], 10), moving(&[(0.5, 1.0)])),
        (
            &faded([230, 180, 120, 60, 20], 10),
            moving(&[(0.2, 0.3), (0.5, 1.0)]),
        ),
    );
    assert!(!c.marks_changed, "{c:?}");
    assert_eq!(c.verdict, Verdict::Same, "{c:?}");
}

#[test]
fn a_film_ending_inside_a_free_span_still_compares_its_last_state() {
    // A spinner ran to the end of both films: the picture they end on still counts.
    let c = marked(
        (&faded([230, 180, 120, 60, 20], 10), moving(&[(0.5, 2.0)])),
        (&faded([230, 180, 120, 60, 20], 34), moving(&[(0.5, 2.0)])),
    );
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
}

#[test]
fn a_change_shown_just_before_its_mark_is_matched_across_it() {
    // The recorder's first frame came a little after the check's clock started, so each mark
    // reads up to a tenth of a second later than the frame it shows on.
    let c = marked(
        (
            &Frames::boxed(64, 48, 20, 10, 10),
            marks(&[("pressed", 1.08)]),
        ),
        (
            &Frames::boxed(64, 48, 25, 10, 15),
            marks(&[("pressed", 1.5)]),
        ),
    );
    assert_eq!(c.verdict, Verdict::Same, "{c:?}");
}

/// A film of a page of words scrolled up by each of `offsets` in turn, a frame each, with a
/// red box drawn over the frame at `flash`. The words are dark blocks at made up places, so
/// no two stretches of the page look alike.
fn scrolled(offsets: &[usize], flash: Option<usize>) -> Frames {
    let (w, h, tall) = (160, 120, 420);
    let mut page = vec![255u8; w * tall * 3];
    let mut seed: u32 = 7;
    let mut next = |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % n
    };
    for line in (8..tall - 8).step_by(14) {
        let mut x = 6 + next(10) as usize;
        while x + 12 < w {
            let word = 8 + next(28) as usize;
            fill(
                &mut page,
                w,
                (x, (x + word).min(w - 4)),
                (line, line + 6),
                [40, 40, 48],
            );
            x += word + 6 + next(8) as usize;
        }
    }
    let each = offsets
        .iter()
        .enumerate()
        .map(|(i, &o)| {
            let mut px = page[o * w * 3..(o + h) * w * 3].to_vec();
            if flash == Some(i) {
                fill(&mut px, w, (60, 100), (50, 70), [220, 30, 30]);
            }
            px
        })
        .collect();
    Frames {
        format: Format::Rgb,
        w,
        h,
        each,
    }
}

/// Before scrolls in steps of 60 pixels a frame; after was caught 30 pixels into each step.
fn scrolls() -> (Vec<usize>, Vec<usize>) {
    let rest = |o: usize, n: usize| std::iter::repeat_n(o, n);
    let before = rest(0, 5).chain([60, 120]).chain(rest(180, 8)).collect();
    let after = rest(0, 5)
        .chain([30, 90, 150])
        .chain(rest(180, 7))
        .collect();
    (before, after)
}

#[test]
fn a_scroll_caught_at_other_moments_is_no_change() {
    let (before, after) = scrolls();
    let c = compared(&scrolled(&before, None), &scrolled(&after, None));
    assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
    assert!(c.moments.is_empty(), "{c:?}");
}

/// What only shows for a moment asks nobody to look: a film is compared by what stays on screen.
#[test]
fn a_flash_during_a_scroll_is_no_change() {
    let (before, after) = scrolls();
    let c = compared(&scrolled(&before, None), &scrolled(&after, Some(6)));
    assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
}

#[test]
fn a_part_of_a_scroll_gone_blank_for_a_frame_is_no_change() {
    let (before, after) = scrolls();
    let mut film = scrolled(&after, None);
    let w = film.w;
    fill(&mut film.each[6], w, (20, 140), (40, 64), [255; 3]);
    let c = compared(&scrolled(&before, None), &film);
    assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
}

#[test]
fn a_scroll_that_ends_a_little_further_is_a_change() {
    let (before, mut after) = scrolls();
    for o in after.iter_mut().skip(8) {
        *o = 186;
    }
    let c = compared(&scrolled(&before, None), &scrolled(&after, None));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
}

/// Marks at `at` seconds, with the stretches `free` as free spans.
fn loading(at: &[(&str, f64)], free: &[(f64, f64)]) -> Marks {
    Marks {
        spans: free
            .iter()
            .map(|&(start, end)| Span {
                name: "loading".into(),
                start,
                end,
                timing: Timing::Free,
            })
            .collect(),
        ..marks(at)
    }
}

/// A film blank for `wait` tenths of a second, then with a box for `rest`.
fn answered(wait: usize, x: usize, rest: usize) -> Frames {
    Frames::runs(64, 48, &[(wait, None), (rest, Some(x))])
}

/// A film blank for `wait` tenths of a second, then with a box that moves after `held`.
fn stepped(wait: usize, held: usize) -> Frames {
    Frames::runs(64, 48, &[(wait, None), (held, Some(10)), (13, Some(40))])
}

/// The box moves 0.2 s later after the press, which alone waits for nobody.
#[test]
fn a_load_marked_free_may_take_seconds_longer() {
    let c = marked(
        (
            &stepped(10, 10),
            loading(&[("pressed", 1.5)], &[(0.0, 1.05)]),
        ),
        (
            &stepped(40, 12),
            loading(&[("pressed", 4.5)], &[(0.0, 4.05)]),
        ),
    );
    assert_eq!(c.verdict, Verdict::Timing, "{c:?}");
    assert!(c.within_budget(), "{c:?}");
}

/// A film that shows one load more than the other is only longer by what is no load.
#[test]
fn a_load_only_one_film_has_is_not_late() {
    let c = marked(
        (
            &stepped(10, 10),
            loading(&[("pressed", 1.5)], &[(0.0, 1.05)]),
        ),
        (
            &Frames::runs(64, 48, &[(10, None), (12, Some(10)), (33, Some(40))]),
            loading(&[("pressed", 1.5)], &[(0.0, 1.05), (2.3, 4.3)]),
        ),
    );
    assert_eq!(c.verdict, Verdict::Timing, "{c:?}");
    assert!(c.within_budget(), "{c:?}");
}

#[test]
fn a_load_nobody_marked_free_is_late() {
    for said in [true, false] {
        let press = |at: f64| {
            if said {
                marks(&[("pressed", at)])
            } else {
                Marks::default()
            }
        };
        let c = marked(
            (&stepped(10, 10), press(1.5)),
            (&stepped(40, 12), press(4.5)),
        );
        assert_eq!(c.verdict, Verdict::Timing, "{c:?}");
        assert!(!c.within_budget(), "{c:?}");
    }
}

/// Steps each a little late add up to a slower film, also when a faster load makes up for them,
/// and free spans that overlap are free once.
#[test]
fn steps_that_add_up_are_late_however_long_the_load() {
    let steps = |from: f64, each: f64| [("a", from), ("b", from + each), ("c", from + 2.0 * each)];
    for (load, free) in [(30, 3.05), (10, 1.05)] {
        let c = marked(
            (&stepped(30, 27), loading(&steps(3.5, 1.0), &[(0.0, 3.05)])),
            (
                &stepped(load, 43),
                loading(&steps(free + 0.45, 1.7), &[(0.0, free), (free - 1.0, free)]),
            ),
        );
        assert_eq!(c.verdict, Verdict::Timing, "{c:?}");
        assert!(
            c.max_shift.abs() < 0.3 && c.tail.unwrap().abs() < 0.3,
            "each step alone is within the budget: {c:?}"
        );
        assert!(!c.within_budget(), "{c:?}");
    }
}

#[test]
fn a_slower_end_after_a_free_load_is_late() {
    let c = marked(
        (&answered(10, 10, 10), loading(&[], &[(0.0, 1.05)])),
        (&answered(40, 10, 25), loading(&[], &[(0.0, 4.05)])),
    );
    assert_eq!(c.verdict, Verdict::Timing, "{c:?}");
    assert!(!c.within_budget(), "{c:?}");
}

#[test]
fn what_a_slower_free_load_ends_on_is_still_compared() {
    let c = marked(
        (&answered(10, 10, 20), loading(&[], &[(0.0, 1.05)])),
        (&answered(40, 40, 20), loading(&[], &[(0.0, 4.05)])),
    );
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
}

/// A white film of `n` frames of 160 by 120 pixels, on which `draw` fills the boxes it gives for
/// each frame: x from, x to, y from, y to, and a colour.
fn drawn(n: usize, draw: impl Fn(usize) -> Vec<([usize; 4], [u8; 3])>) -> Frames {
    let (w, h) = (160, 120);
    let each = (0..n)
        .map(|i| {
            let mut px = vec![255u8; w * h * 3];
            for ([x0, x1, y0, y1], colour) in draw(i) {
                fill(&mut px, w, (x0, x1), (y0, y1), colour);
            }
            px
        })
        .collect();
    Frames {
        format: Format::Rgb,
        w,
        h,
        each,
    }
}

const NAVY: [u8; 3] = [20, 30, 90];
const GREEN: [u8; 3] = [20, 140, 60];

/// A box that slides without rest along the bottom, `from` pixels into its way at the start.
fn slider(i: usize, from: usize) -> ([usize; 4], [u8; 3]) {
    let x = (from + i * 7) % 130;
    ([x, x + 20, 90, 110], NAVY)
}

/// Two parts of a page load on their own: which comes first differs from run to run, so for a
/// while each film shows a whole picture the other never shows, and no part of it is new.
#[test]
fn two_parts_that_load_in_another_order_are_no_change() {
    let page = |left: usize, right: usize| {
        drawn(40, move |i| {
            let mut boxes = Vec::new();
            if i >= left {
                boxes.push(([10, 50, 10, 40], NAVY));
            }
            if i >= right {
                boxes.push(([100, 150, 10, 40], GREEN));
            }
            boxes
        })
    };
    let c = compared(&page(10, 16), &page(16, 10));
    assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
}

/// Something that never stops moving is caught at other places in each run.
#[test]
fn a_movement_caught_at_other_moments_is_no_change() {
    let film = |from: usize| drawn(40, move |i| vec![slider(i, from)]);
    let c = compared(&film(0), &film(3));
    assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
}

/// While something else keeps moving no two frames are alike, and a part that stays still counts.
#[test]
fn a_part_that_changed_beside_a_movement_is_a_change_in_its_place() {
    let film = |from: usize, colour: [u8; 3]| {
        drawn(40, move |i| {
            vec![slider(i, from), ([20, 60, 10, 40], colour)]
        })
    };
    let c = compared(&film(0, NAVY), &film(3, GREEN));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    assert_eq!(c.moments.len(), 1, "{c:?}");
    let area = c.moments[0].area;
    assert!(
        area[0] <= 20 && area[2] >= 60 && area[3] < 90,
        "only the part that changed, not the movement: {area:?}"
    );
}

/// The same with the movement a few pixels away, where one box would hold both.
#[test]
fn a_part_that_changed_right_beside_a_movement_is_a_change_in_its_place() {
    let film = |from: usize, colour: [u8; 3]| {
        drawn(40, move |i| {
            vec![slider(i, from), ([20, 60, 50, 82], colour)]
        })
    };
    let c = compared(&film(0, NAVY), &film(3, GREEN));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    assert_eq!(c.moments.len(), 1, "{c:?}");
    let area = c.moments[0].area;
    assert!(
        area[0] <= 20 && area[2] >= 60 && area[1] <= 50 && area[3] < 100,
        "only the part that changed and the margin of a box, not the movement: {area:?}"
    );
}

/// The whole page in another colour, with the movement in the middle of it: no box is still.
#[test]
fn a_page_in_another_colour_around_a_movement_is_a_change() {
    let film = |from: usize, colour: [u8; 3]| {
        drawn(40, move |i| {
            vec![([0, 160, 0, 120], colour), slider(i, from)]
        })
    };
    let c = compared(&film(0, [250, 240, 200]), &film(3, [200, 240, 250]));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
}

/// A film's last picture is what it ends on, however soon after it the recording stopped.
#[test]
fn another_picture_at_the_very_end_is_a_change() {
    let film = |colour: [u8; 3]| {
        drawn(20, move |i| {
            if i >= 19 {
                vec![([20, 60, 10, 40], colour)]
            } else {
                Vec::new()
            }
        })
    };
    let c = compared(&film(NAVY), &film(GREEN));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    let after = c.moments[0].after;
    assert!((after.0 - 1.9).abs() < 1e-9 && after.1 <= 2.0, "{c:?}");
}

/// A cursor that blinks every 0.6 s and stops blinking at frame `stops`, as a recorder that holds
/// a film's last frame makes it, with what it `ends` on drawn in its place.
fn blinking(stops: usize, ends: Option<[u8; 3]>) -> Frames {
    drawn(stops + 16, move |i| {
        let place = [40, 48, 20, 44];
        match ends {
            Some(colour) if i >= stops => vec![(place, colour)],
            _ if i.min(stops) / 6 % 2 == 0 => vec![(place, NAVY)],
            _ => Vec::new(),
        }
    })
}

/// Which half of its blink a cursor stops in says nothing about the page.
#[test]
fn a_blinking_cursor_may_stop_on_either_half() {
    for (before, after) in [(30, 36), (36, 30), (30, 24)] {
        let c = compared(&blinking(before, None), &blinking(after, None));
        assert_ne!(c.verdict, Verdict::Changed, "{before} {after}: {c:?}");
    }
}

/// A place that blinked and ends on something else is a change like any other.
#[test]
fn something_else_where_a_cursor_blinked_is_a_change() {
    let c = compared(&blinking(30, None), &blinking(30, Some(GREEN)));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
}

/// A control pressed a few times and then stuck is no cursor, however even the presses: it is
/// larger than one. A small mark is none when it comes and goes unevenly.
#[test]
fn a_control_that_stops_on_its_other_picture_is_a_change() {
    let film = |place: [usize; 4], turns: &'static [usize]| {
        drawn(80, move |i| {
            let turned = turns.iter().filter(|&&t| t <= i).count();
            vec![(place, if turned % 2 == 0 { NAVY } else { GREEN })]
        })
    };
    let button = [40, 100, 20, 50];
    let mark = [40, 48, 20, 44];
    for (place, stuck, turned) in [
        (button, &[10, 15, 20][..], &[10, 15, 20, 25][..]),
        (mark, &[8, 17, 20], &[8, 17, 20, 25]),
    ] {
        for (before, after) in [(stuck, turned), (turned, stuck)] {
            let c = compared(&film(place, before), &film(place, after));
            assert_eq!(c.verdict, Verdict::Changed, "{before:?} {after:?}: {c:?}");
        }
    }
}

/// What came once and went is no blink: a message that stays in one film and leaves in the
/// other is a change.
#[test]
fn a_message_that_leaves_in_one_film_only_is_a_change() {
    let film = |until: usize| {
        drawn(46, move |i| {
            if (24..until).contains(&i) {
                vec![([20, 60, 10, 40], NAVY)]
            } else {
                Vec::new()
            }
        })
    };
    for (before, after) in [(46, 30), (30, 46)] {
        let c = compared(&film(before), &film(after));
        assert_eq!(c.verdict, Verdict::Changed, "{before} {after}: {c:?}");
    }
}

/// A mark says which moments of the films are the same, not that nothing may cross it: what
/// shows within a second on the other side of a press is only a little early.
#[test]
fn what_shows_a_little_before_its_mark_in_one_film_only_is_no_change() {
    let film = |note: std::ops::Range<usize>| {
        drawn(40, move |i| {
            if note.contains(&i) {
                vec![([20, 60, 10, 40], NAVY)]
            } else {
                Vec::new()
            }
        })
    };
    let c = marked(
        (&film(13..19), marks(&[("pressed", 2.0)])),
        (&film(21..27), marks(&[("pressed", 2.0)])),
    );
    assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
}

/// Something shown for `frames` tenths of a second in one film only.
fn shown_for(frames: usize) -> Comparison {
    compared(
        &drawn(40, |_| Vec::new()),
        &drawn(40, move |i| {
            if (15..15 + frames).contains(&i) {
                vec![([20, 60, 10, 40], NAVY)]
            } else {
                Vec::new()
            }
        }),
    )
}

#[test]
fn what_one_film_shows_for_less_than_four_tenths_of_a_second_is_no_change() {
    let c = shown_for(3);
    assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
}

#[test]
fn what_one_film_shows_for_four_tenths_of_a_second_is_a_change_at_its_moment() {
    let c = shown_for(4);
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    assert_eq!(c.moments.len(), 1, "{c:?}");
    let after = c.moments[0].after;
    assert!(
        (after.0 - 1.5).abs() < 1e-9 && (after.1 - 1.9).abs() < 1e-9,
        "{c:?}"
    );
}

/// What a film no longer shows is a change as much as what it adds, also when it goes away again
/// by itself in the film that has it.
#[test]
fn what_only_the_before_film_shows_is_a_change_at_its_moment() {
    let note = |i: usize| {
        if (10..20).contains(&i) {
            vec![([20, 60, 10, 40], NAVY)]
        } else {
            Vec::new()
        }
    };
    let c = compared(&drawn(40, note), &drawn(40, |_| Vec::new()));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    let before = c.moments[0].before;
    assert!((before.0 - 1.0).abs() < 1e-9, "{c:?}");
}

/// The same pictures, but for longer than a second one part waits on its own: a person is asked,
/// and told that it is the timing.
#[test]
fn a_part_that_comes_much_later_than_the_rest_is_timing_past_its_budget() {
    let film = |part: usize| {
        drawn(60, move |i| {
            let mut boxes = Vec::new();
            if i >= 10 {
                boxes.push(([10, 50, 10, 40], NAVY));
            }
            if i >= part {
                boxes.push(([100, 150, 10, 40], GREEN));
            }
            boxes
        })
    };
    let c = compared(&film(10), &film(35));
    assert_eq!(c.verdict, Verdict::Timing, "{c:?}");
    assert!(!c.within_budget(), "{c:?}");
}

/// A change is at the same moment in both films, also in the one that shows nothing new there.
#[test]
fn a_change_between_two_states_both_films_show_is_at_one_moment_in_both() {
    let film = |part: bool| {
        drawn(60, move |i| {
            let mut boxes = Vec::new();
            if i >= 40 {
                boxes.push(([10, 60, 10, 80], NAVY));
            }
            if part && (20..40).contains(&i) {
                boxes.push(([100, 150, 10, 40], GREEN));
            }
            boxes
        })
    };
    let c = compared(&film(false), &film(true));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    assert_eq!(c.moments.len(), 1, "{c:?}");
    let m = &c.moments[0];
    for (from, to) in [m.before, m.after] {
        assert!(
            (from - 2.0).abs() < 1e-9 && (to - 4.0).abs() < 1e-9,
            "{m:?}"
        );
    }
}

/// A film that stands still all along is not shown changing at its start when the other film
/// changes later: both run at the same pace. The part is small enough that the picture with it
/// is still matched with the one without.
#[test]
fn a_part_added_to_a_film_that_stands_still_is_at_the_same_moment_in_both() {
    let c = compared(
        &drawn(20, |_| Vec::new()),
        &drawn(20, |i| {
            if i >= 8 {
                vec![([20, 36, 10, 26], NAVY)]
            } else {
                Vec::new()
            }
        }),
    );
    assert_eq!(c.moments.len(), 1, "{c:?}");
    let m = &c.moments[0];
    for (from, to) in [m.before, m.after] {
        assert!(
            (from - 0.8).abs() < 1e-9 && (to - 2.0).abs() < 1e-9,
            "{m:?}"
        );
    }
}

/// Small text: five thin grey strokes, `off` pixels further for another word.
fn word(off: usize, ink: [u8; 3]) -> Vec<([usize; 4], [u8; 3])> {
    (0..5)
        .map(|k| ([20 + k * 6 + off, 21 + k * 6 + off, 10, 20], ink))
        .collect()
}

const GREY: [u8; 3] = [150, 150, 150];

/// The next picture's name in small letters: its strokes are thinner than what the blur leaves.
#[test]
fn a_small_word_that_stays_old_is_a_change_at_its_moment_and_place() {
    let before = drawn(36, |i| word(if i < 20 { 0 } else { 3 }, GREY));
    let after = drawn(35, |_| word(0, GREY));
    for (b, a) in [(&before, &after), (&after, &before)] {
        let c = compared(b, a);
        assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
        let [x0, y0, x1, y1] = c.moments[0].area;
        assert!(x0 <= 20 && x1 >= 45 && y0 <= 10 && y1 >= 20, "{c:?}");
        assert!(x1 <= 60 && y1 <= 30, "{c:?}");
        assert!(c.moments[0].before.0 >= 1.9, "{c:?}");
    }
}

/// A film that changes only a small word starts a state there, or nothing after it is seen.
#[test]
fn a_small_word_that_changes_starts_a_state() {
    let film = drawn(40, |i| word(if i < 20 { 0 } else { 3 }, GREY)).cut();
    assert_eq!(film.states.len(), 2);
    assert_eq!(film.states[1].frame, 20);
}

/// A recorder draws the same letters a little lighter or darker from run to run.
#[test]
fn a_small_word_drawn_a_little_lighter_is_the_same() {
    let film = |ink| drawn(40, move |_| word(0, ink));
    let c = compared(&film(GREY), &film([185, 185, 185]));
    assert_eq!(c.verdict, Verdict::Same, "{c:?}");
}

/// A page may draw an icon a fraction of a pixel further from run to run: its thin edges change,
/// though nobody sees it.
#[test]
fn an_icon_drawn_a_fraction_of_a_pixel_apart_is_the_same() {
    let film = |left, right| {
        drawn(40, move |_| {
            vec![
                ([20, 21, 10, 34], left),
                ([21, 24, 10, 34], NAVY),
                ([24, 25, 10, 34], right),
            ]
        })
    };
    let (light, dark) = ([200, 200, 200], [130, 130, 130]);
    let c = compared(&film(light, dark), &film(dark, light));
    assert_eq!(c.verdict, Verdict::Same, "{c:?}");
}

/// Late or early, a film never goes back to a picture the other film has left for good.
#[test]
fn a_film_that_ends_back_on_the_picture_before_is_a_change() {
    let page = |second: bool| vec![([20, 60, 20, 40], if second { GREEN } else { NAVY })];
    let before = drawn(36, |i| page(i >= 20));
    let after = drawn(33, |i| page((20..26).contains(&i)));
    let c = compared(&before, &after);
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    assert!(c.moments.iter().any(|m| m.after.0 >= 2.5), "{c:?}");
}

/// A page of one box, in the colour `at` gives for each frame.
fn one_box(n: usize, at: impl Fn(usize) -> Option<[u8; 3]>) -> Frames {
    drawn(n, |i| {
        at(i)
            .map(|colour| ([20, 100, 20, 80], colour))
            .into_iter()
            .collect()
    })
}

/// What a film ends on is judged however soon it stopped after it, also when it came out of a
/// fade or a loading picture: a movement that is over is not one the film stopped inside.
#[test]
fn another_picture_after_a_fade_or_a_quick_step_at_the_end_is_a_change() {
    let faded = |to: [u8; 3]| {
        one_box(26, move |i| {
            let step = i.checked_sub(20)?.min(3) + 1;
            Some(to.map(|c| u8::try_from(255 - (255 - usize::from(c)) * step / 4).unwrap()))
        })
    };
    let stepped = |to: [u8; 3]| {
        one_box(25, move |i| match i {
            0..20 => None,
            20..22 => Some([150, 150, 150]),
            _ => Some(to),
        })
    };
    for (before, after) in [
        (faded(NAVY), faded(GREEN)),
        (faded(GREEN), faded(NAVY)),
        (stepped(NAVY), stepped(GREEN)),
        (stepped(GREEN), stepped(NAVY)),
    ] {
        let c = compared(&before, &after);
        assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    }
}

/// A switch pressed once more in one film ends on the other picture, though both films showed
/// both pictures a moment before.
#[test]
fn a_switch_pressed_once_more_at_the_end_is_a_change() {
    let film = |turns: &'static [usize]| {
        one_box(26, move |i| {
            let on = turns.iter().filter(|&&t| t <= i).count() % 2 == 1;
            Some(if on { GREEN } else { NAVY })
        })
    };
    let (three, two) = (film(&[10, 15, 20]), film(&[10, 15]));
    for (before, after) in [(&three, &two), (&two, &three)] {
        let c = compared(before, after);
        assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    }
}

/// Small text beside something that never stops moving, such as the label of a spinner.
#[test]
fn a_small_word_that_changed_beside_a_movement_is_a_change() {
    let film = |off: usize, from: usize| {
        drawn(40, move |i| {
            let mut boxes = word(off, GREY);
            let x = 15 + (from + i * 7) % 40;
            boxes.push(([x, x + 10, 28, 38], NAVY));
            boxes
        })
    };
    for (before, after) in [(film(0, 0), film(3, 3)), (film(3, 3), film(0, 0))] {
        let c = compared(&before, &after);
        assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    }
    let c = compared(&film(0, 0), &film(0, 3));
    assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
}

/// A dot that blinks while something connects and then stays on, or goes out for good, says
/// something about the page: it is no cursor the film stopped at.
#[test]
fn a_dot_that_blinked_and_then_settled_is_a_change() {
    let film = |stops: usize| {
        drawn(100, move |i| {
            if i.min(stops) / 5 % 2 == 0 {
                vec![([40, 48, 20, 28], NAVY)]
            } else {
                Vec::new()
            }
        })
    };
    for (before, after) in [(film(30), film(35)), (film(35), film(30))] {
        let c = compared(&before, &after);
        assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    }
}

/// A recording without a frame shows nothing to compare, and says so.
#[test]
fn a_film_without_frames_is_refused() {
    let film = Frames::boxed(64, 48, 20, 10, 10);
    let empty = Frames::boxed(64, 48, 0, 10, 10);
    for (before, after) in [(&film, &empty), (&empty, &film)] {
        let c = compare(
            &before.cut(),
            before.again(None),
            &after.cut(),
            after.again(None),
        );
        assert!(c.is_err(), "{c:?}");
    }
}

/// What a film ends on counts beside a movement too: a label that goes off again in one film and
/// stays on in the other, right above something that never stops moving.
#[test]
fn another_ending_beside_a_movement_is_a_change() {
    let film = |from: usize, off: usize| {
        drawn(42, move |i| {
            let on = (30..off).contains(&i);
            vec![
                slider(i, from),
                ([20, 60, 50, 82], if on { GREEN } else { NAVY }),
            ]
        })
    };
    for (before, after) in [(film(0, 33), film(3, 42)), (film(3, 42), film(0, 33))] {
        let c = compared(&before, &after);
        assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
        let area = c.moments.last().unwrap().area;
        assert!(area[0] <= 20 && area[2] >= 60 && area[3] < 100, "{area:?}");
    }
    // Late, but the same in the end.
    let c = compared(&film(0, 33), &film(3, 36));
    assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
}

/// Which half of its blink a cursor stops in says as little when another part of the page changes
/// just before the films end.
#[test]
fn a_cursor_may_stop_on_either_half_while_something_else_changes() {
    let film = |first: usize| {
        drawn(52, move |i| {
            let mut boxes = Vec::new();
            if ((i + 60 - first) / 6).is_multiple_of(2) {
                boxes.push(([20, 28, 20, 44], NAVY));
            }
            if i >= 51 {
                boxes.push(([100, 150, 60, 100], GREEN));
            }
            boxes
        })
    };
    // One last turns at 4.9 s, the other at 5.0 s the other way.
    for (before, after) in [(film(1), film(8)), (film(8), film(1))] {
        let c = compared(&before, &after);
        assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
    }
}

/// Two films that end on different pictures differ from when one of them no longer shows what the
/// other holds, not only from when both show their last.
#[test]
fn another_ending_starts_when_the_films_part() {
    let before = one_box(36, |i| (i >= 30).then_some(NAVY));
    let after = one_box(36, |i| match i {
        0..30 => None,
        30..33 => Some([200, 60, 60]),
        _ => Some(GREEN),
    });
    for (b, a) in [(&before, &after), (&after, &before)] {
        let c = compared(b, a);
        assert_eq!(c.moments.len(), 1, "{c:?}");
        assert!((c.moments[0].after.0 - 3.0).abs() < 1e-9, "{c:?}");
    }
}

/// The page is there at once in one film and after a load in the other, which its check called
/// free: the films meet where the load ends, not at their first frames.
#[test]
fn a_free_load_at_the_start_of_one_film_only_is_no_change() {
    let film = |load: usize| {
        drawn(load + 30, move |i| {
            if i >= load {
                vec![([20, 60, 10, 40], NAVY)]
            } else {
                Vec::new()
            }
        })
    };
    let (slow, quick) = (film(40), film(0));
    let load = || loading(&[], &[(0.0, 4.0)]);
    for (before, after) in [
        ((&slow, load()), (&quick, Marks::default())),
        ((&quick, Marks::default()), (&slow, load())),
    ] {
        let c = marked(before, after);
        assert_ne!(c.verdict, Verdict::Changed, "{c:?}");
    }
}

/// A film that runs on for longer than the other, with the same spinner still turning, is late:
/// what lies still around the spinner is what the other ended on. Something new beside it is not.
#[test]
fn a_spinner_that_turns_for_longer_is_only_timing() {
    let film = |n: usize, label: usize| {
        drawn(n, move |i| {
            let x = 20 + (i % 3) * 14;
            let mut boxes = vec![([x, x + 12, 60, 72], NAVY)];
            if i >= label {
                boxes.push(([20, 60, 76, 82], GREEN));
            }
            boxes
        })
    };
    let (short, long) = (film(40, usize::MAX), film(60, usize::MAX));
    for (before, after) in [(&short, &long), (&long, &short)] {
        let c = compared(before, after);
        assert_eq!(c.verdict, Verdict::Timing, "{c:?}");
        assert!(!c.within_budget(), "{c:?}");
    }
    assert_eq!(compared(&short, &film(60, 52)).verdict, Verdict::Changed);
}
