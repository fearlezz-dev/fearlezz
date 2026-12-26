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
/// film's in the same section: the box shown before the press never answers for the box shown
/// after it, however alike they look, once it ended longer before the press than a said moment
/// may be off by.
#[test]
fn a_state_is_matched_only_within_its_marked_section() {
    let c = marked(
        (
            &Frames::runs(64, 48, &[(3, None), (5, Some(10)), (12, None)]),
            marks(&[("pressed", 1.0)]),
        ),
        (
            &Frames::runs(64, 48, &[(15, None), (5, Some(10))]),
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

#[test]
fn a_flash_during_a_scroll_is_a_change_at_its_moment() {
    let (before, after) = scrolls();
    let c = compared(&scrolled(&before, None), &scrolled(&after, Some(6)));
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
    assert!(
        c.moments.iter().any(|m| (m.after.0 - 0.6).abs() < 1e-9),
        "{c:?}"
    );
}

#[test]
fn a_part_of_a_scroll_gone_blank_for_a_frame_is_a_change() {
    let (before, after) = scrolls();
    let mut film = scrolled(&after, None);
    let w = film.w;
    fill(&mut film.each[6], w, (20, 140), (40, 64), [255; 3]);
    let c = compared(&scrolled(&before, None), &film);
    assert_eq!(c.verdict, Verdict::Changed, "{c:?}");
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
