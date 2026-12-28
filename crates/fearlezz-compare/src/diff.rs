//! What differs between two images: thumbnails for matching states, the blurred per channel
//! difference, the masks it makes and the boxes around them.
#![expect(
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    reason = "pixel loops index frame buffers whose size is fixed by the frame's width and \
              height, and convert between pixel coordinates and sample values in range"
)]

use crate::{Box4, Image};

/// Per pixel difference in any color channel (0 to 255) that counts as different.
pub(crate) const PIX_THRESH: i16 = 28;
/// Changed areas smaller than this many pixels are noise.
pub(crate) const MIN_BLOB: usize = 40;
/// Per pixel difference in any color channel that counts without the blur, which thin strokes
/// such as small letters do not survive; what a recorder draws otherwise stays below it.
const STROKE_THRESH: i16 = 56;
/// The fewest such pixels close together that count: an icon or a border a page draws a fraction
/// of a pixel apart leaves up to 48, a short word in small letters over 100.
const STROKE_MIN: usize = 60;
/// Strokes closer than this many pixels are judged together, as the letters of a word.
const STROKE_GROW: u32 = 3;
const THUMB_W: usize = 48;
/// Changed areas closer than this many pixels share one box.
const BOX_GROW: u32 = 12;
/// The Gaussian blur that removes codec noise before differencing: sigma 1, radius 4,
/// normalized. Written out, since `exp` differs by a last bit between platform maths
/// libraries and the blur must be the same everywhere.
const BLUR: [f32; 9] = [
    0.000_133_830_62,
    0.004_431_861_5,
    0.053_991_124,
    0.241_971_43,
    0.398_943_45,
    0.241_971_43,
    0.053_991_124,
    0.004_431_861_5,
    0.000_133_830_62,
];

/// Luma as Pillow computes it, so results match the prototype.
fn luma(rgb: &[u8]) -> Vec<u8> {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            ((u32::from(p[0]) * 19595 + u32::from(p[1]) * 38470 + u32::from(p[2]) * 7471 + 0x8000)
                >> 16) as u8
        })
        .collect()
}

// ----- resampling -----------------------------------------------------------------------

/// Triangle filter weights for resizing `from` samples to `to`, as Pillow's bilinear.
fn weights(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = from as f64 / to as f64;
    let support = scale.max(1.0);
    (0..to)
        .map(|x| {
            let center = (x as f64 + 0.5) * scale;
            let lo = ((center - support + 0.5).floor().max(0.0)) as usize;
            let hi = ((center + support + 0.5).floor() as usize).min(from);
            let mut ws: Vec<f32> = (lo..hi)
                .map(|i| {
                    let d = ((i as f64 - center + 0.5) / support).abs();
                    (1.0 - d).max(0.0) as f32
                })
                .collect();
            let sum: f32 = ws.iter().sum();
            if sum > 0.0 {
                for v in &mut ws {
                    *v /= sum;
                }
            }
            (lo, ws)
        })
        .collect()
}

fn resize(px: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> Vec<u8> {
    let ch = 1;
    let wx = weights(w, nw);
    let wy = weights(h, nh);
    let mut tmp = vec![0f32; nw * h * ch];
    for y in 0..h {
        for (x, (lo, ws)) in wx.iter().enumerate() {
            for c in 0..ch {
                let mut acc = 0.0;
                for (k, wt) in ws.iter().enumerate() {
                    acc += f32::from(px[(y * w + lo + k) * ch + c]) * wt;
                }
                tmp[(y * nw + x) * ch + c] = acc;
            }
        }
    }
    let mut out = vec![0u8; nw * nh * ch];
    for (y, (lo, ws)) in wy.iter().enumerate() {
        for x in 0..nw {
            for c in 0..ch {
                let mut acc = 0.0;
                for (k, wt) in ws.iter().enumerate() {
                    acc += tmp[((lo + k) * nw + x) * ch + c] * wt;
                }
                out[(y * nw + x) * ch + c] = acc.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// A small gray copy, for matching states across films.
pub(crate) fn thumb(g: &Image) -> Vec<f32> {
    let th = ((THUMB_W * g.h) as f64 / g.w as f64).round().max(1.0) as usize;
    resize(&luma(&g.px), g.w, g.h, THUMB_W, th)
        .into_iter()
        .map(f32::from)
        .collect()
}

pub(crate) struct Mask {
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) on: Vec<bool>,
}

impl Mask {
    pub(crate) fn count(&self) -> usize {
        self.on.iter().filter(|v| **v).count()
    }

    fn get(&self, x: isize, y: isize) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < self.w
            && (y as usize) < self.h
            && self.on[y as usize * self.w + x as usize]
    }

    /// Erosion then dilation with a cross; outside the mask counts as off.
    pub(crate) fn open(&self) -> Mask {
        let (w, h) = (self.w, self.h);
        let mut eroded = vec![false; w * h];
        for y in 1..h.saturating_sub(1) {
            for x in 1..w.saturating_sub(1) {
                let i = y * w + x;
                let on = &self.on;
                eroded[i] = on[i] && on[i - 1] && on[i + 1] && on[i - w] && on[i + w];
            }
        }
        let mut on = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                on[i] = eroded[i]
                    || (x > 0 && eroded[i - 1])
                    || (x + 1 < w && eroded[i + 1])
                    || (y > 0 && eroded[i - w])
                    || (y + 1 < h && eroded[i + w]);
            }
        }
        Mask { w, h, on }
    }

    /// Connected parts (4 neighbours): for each, its pixels' indices.
    pub(crate) fn parts(&self) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.on.len()];
        let mut parts = Vec::new();
        for start in 0..self.on.len() {
            if !self.on[start] || seen[start] {
                continue;
            }
            seen[start] = true;
            let mut stack = vec![start];
            let mut part = Vec::new();
            while let Some(i) = stack.pop() {
                part.push(i);
                let (x, y) = ((i % self.w) as isize, (i / self.w) as isize);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if self.get(nx, ny) {
                        let j = ny as usize * self.w + nx as usize;
                        if !seen[j] {
                            seen[j] = true;
                            stack.push(j);
                        }
                    }
                }
            }
            parts.push(part);
        }
        parts
    }

    /// Keeps only parts of at least `MIN_BLOB` pixels.
    pub(crate) fn drop_specks(&mut self) {
        for part in self.parts() {
            if part.len() < MIN_BLOB {
                for i in part {
                    self.on[i] = false;
                }
            }
        }
    }

    /// What of it is large enough to count: areas that survive an opening and are no speck, and
    /// with them the `strokes` that count however thin.
    fn counted(&self, strokes: &Mask) -> Mask {
        let mut mask = self.open();
        mask.drop_specks();
        for (o, s) in mask.on.iter_mut().zip(strokes.strokes().on) {
            *o |= s;
        }
        mask
    }

    /// Only the pixels that with those near them, however thin, make up `STROKE_MIN`.
    fn strokes(&self) -> Mask {
        let mut on = vec![false; self.on.len()];
        if self.count() >= STROKE_MIN {
            for mut part in self.grown(STROKE_GROW).parts() {
                part.retain(|&i| self.on[i]);
                if part.len() >= STROKE_MIN {
                    for i in part {
                        on[i] = true;
                    }
                }
            }
        }
        Mask {
            w: self.w,
            h: self.h,
            on,
        }
    }

    /// Bounding boxes of the areas left after growing the mask by `grow` pixels (city block).
    fn boxes(&self, grow: u32) -> Vec<Box4> {
        let parts = self.grown(grow).parts();
        parts.iter().map(|part| bounds(part, self.w)).collect()
    }

    /// [`Mask::boxes`] of a mask whose left and top are at `x` and `y`.
    fn boxes_at(&self, grow: u32, x: usize, y: usize) -> Vec<Box4> {
        let (x, y) = (x as u32, y as u32);
        self.boxes(grow)
            .into_iter()
            .map(|b| [b[0] + x, b[1] + y, b[2] + x, b[3] + y])
            .collect()
    }

    /// The mask grown by `by` pixels (city block).
    pub(crate) fn grown(&self, by: u32) -> Mask {
        let far = u32::MAX / 2;
        let mut dist: Vec<u32> = self.on.iter().map(|v| if *v { 0 } else { far }).collect();
        let (w, h) = (self.w, self.h);
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if x > 0 {
                    dist[i] = dist[i].min(dist[i - 1] + 1);
                }
                if y > 0 {
                    dist[i] = dist[i].min(dist[i - w] + 1);
                }
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                let i = y * w + x;
                if x + 1 < w {
                    dist[i] = dist[i].min(dist[i + 1] + 1);
                }
                if y + 1 < h {
                    dist[i] = dist[i].min(dist[i + w] + 1);
                }
            }
        }
        Mask {
            w,
            h,
            on: dist.iter().map(|d| *d <= by).collect(),
        }
    }
}

/// Separable Gaussian blur with mirrored edges, as scipy's default.
pub(crate) fn blur(px: &[f32], w: usize, h: usize) -> Vec<f32> {
    let (k, r) = (&BLUR, BLUR.len() / 2);
    let reflect = |i: isize, n: usize| -> usize {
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
    // One pass along a line of `n` samples spaced `step` apart, starting at `base`.
    let pass = |src: &[f32], dst: &mut [f32], base: usize, n: usize, step: usize| {
        for c in 0..n {
            let mut acc = 0.0;
            if c >= r && c + r < n {
                let first = base + (c - r) * step;
                for (j, kv) in k.iter().enumerate() {
                    acc += src[first + j * step] * kv;
                }
            } else {
                for (j, kv) in k.iter().enumerate() {
                    let at = reflect(c as isize + j as isize - r as isize, n);
                    acc += src[base + at * step] * kv;
                }
            }
            dst[base + c * step] = acc;
        }
    };
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        pass(px, &mut tmp, y * w, w, 1);
    }
    let mut out = vec![0f32; w * h];
    for x in 0..w {
        pass(&tmp, &mut out, x, h, w);
    }
    out
}

pub(crate) struct Diff {
    /// How many pixels differ; without boxes asked for, only whether any do.
    pub px: usize,
    pub boxes: Vec<Box4>,
}

/// Pixels that really differ between two images in any color channel, and with `want_boxes`
/// boxes around them. Cutting a film into states only needs to know whether frames differ.
pub(crate) fn diff(a: &Image, b: &Image, want_boxes: bool) -> Diff {
    if a.w != b.w || a.h != b.h {
        return Diff {
            px: a.w * a.h,
            boxes: vec![[0, 0, a.w as u32, a.h as u32]],
        };
    }
    let Some((mask, x0, y0)) = differing(a, b, want_boxes) else {
        return Diff {
            px: 0,
            boxes: Vec::new(),
        };
    };
    let px = mask.count();
    let boxes = if px == 0 || !want_boxes {
        Vec::new()
    } else {
        mask.boxes_at(BOX_GROW, x0, y0)
    };
    Diff { px, boxes }
}

/// Where two images of one size really differ, as a mask of the part around it and that part's
/// left and top; `None` when nothing does. Unless `all` is asked for, it may stop at the first
/// channel that shows a difference.
fn differing(a: &Image, b: &Image, all: bool) -> Option<(Mask, usize, usize)> {
    let (w, h) = (a.w, a.h);
    let far =
        |p: &[u8; 3], q: &[u8; 3]| (0..3).any(|c| i16::from(p[c].abs_diff(q[c])) > PIX_THRESH);
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for y in 0..h {
        let row = y * w * 3..(y + 1) * w * 3;
        let (ra, rb) = (&a.px[row.clone()], &b.px[row]);
        // Most rows of two frames of one state differ by codec noise only; this check runs
        // over whole rows at once, so only rows with a real difference are searched.
        let most = ra.iter().zip(rb).map(|(p, q)| p.abs_diff(*q)).max();
        if most.is_none_or(|m| i16::from(m) <= PIX_THRESH) {
            continue;
        }
        let (pa, pb) = (ra.as_chunks::<3>().0, rb.as_chunks::<3>().0);
        if let (Some(first), Some(last)) = (
            pa.iter().zip(pb).position(|(p, q)| far(p, q)),
            pa.iter().zip(pb).rposition(|(p, q)| far(p, q)),
        ) {
            x0 = x0.min(first);
            x1 = x1.max(last);
            y0 = y0.min(y);
            y1 = y;
        }
    }
    if x0 == usize::MAX {
        return None;
    }
    let (x0, y0) = (x0.saturating_sub(8), y0.saturating_sub(8));
    let (x1, y1) = ((x1 + 9).min(w), (y1 + 9).min(h));
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut raw = Mask {
        w: cw,
        h: ch,
        on: vec![false; cw * ch],
    };
    // Green first: it carries most of the brightness, so it alone finds most changes.
    for c in [1, 0, 2] {
        // The blur is linear, so blurring the difference equals differencing the blurs.
        let delta: Vec<f32> = (y0..y1)
            .flat_map(|y| {
                (x0..x1).map(move |x| {
                    let i = (y * w + x) * 3 + c;
                    f32::from(a.px[i]) - f32::from(b.px[i])
                })
            })
            .collect();
        // A blur never raises the largest difference, so a channel within the threshold
        // everywhere needs none.
        if !delta.iter().all(|d| d.abs() <= f32::from(PIX_THRESH)) {
            for (o, d) in raw.on.iter_mut().zip(blur(&delta, cw, ch)) {
                *o |= d.abs() > f32::from(PIX_THRESH);
            }
        }
        // Without boxes only whether anything differs matters, and the channels seen so far
        // can only grow the areas, so a real area in them is enough.
        if !all && raw.on.contains(&true) {
            let mut mask = raw.open();
            mask.drop_specks();
            if mask.on.contains(&true) {
                return Some((mask, x0, y0));
            }
        }
    }
    let on = (y0..y1).flat_map(|y| (x0..x1).map(move |x| y * w + x));
    let mask = raw.counted(&Mask {
        w: cw,
        h: ch,
        on: on.map(|i| stroke(a, b, i)).collect(),
    });
    mask.on.contains(&true).then_some((mask, x0, y0))
}

/// Whether pixel `i` of two images of one size is as far apart as a thin stroke must be.
fn stroke(a: &Image, b: &Image, i: usize) -> bool {
    (i * 3..i * 3 + 3).any(|k| i16::from(a.px[k].abs_diff(b.px[k])) > STROKE_THRESH)
}

/// Boxes around where a per pixel and channel difference of a `w` by `h` image really differs,
/// by the rules [`diff`] has for areas, without the one for thin strokes: each channel
/// blurred, more than [`PIX_THRESH`] apart, specks dropped. For a difference that is not one of
/// two images' pixels, such as their details without their background.
pub(crate) fn delta_boxes(w: usize, h: usize, delta: &[[i16; 3]]) -> Vec<Box4> {
    let far = |d: &[i16; 3]| d.iter().any(|v| v.abs() > PIX_THRESH);
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (i, d) in delta.iter().enumerate() {
        if far(d) {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    if x0 == usize::MAX {
        return Vec::new();
    }
    // A blur never raises the largest difference, so nothing further than its reach and the
    // opening's from a pixel that differs can come out different.
    let (x0, y0) = (x0.saturating_sub(8), y0.saturating_sub(8));
    let (x1, y1) = ((x1 + 9).min(w), (y1 + 9).min(h));
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut raw = Mask {
        w: cw,
        h: ch,
        on: vec![false; cw * ch],
    };
    for c in 0..3 {
        let plane: Vec<f32> = (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| f32::from(delta[y * w + x][c])))
            .collect();
        if plane.iter().any(|d| d.abs() > f32::from(PIX_THRESH)) {
            for (o, d) in raw.on.iter_mut().zip(blur(&plane, cw, ch)) {
                *o |= d.abs() > f32::from(PIX_THRESH);
            }
        }
    }
    let mut mask = raw.open();
    mask.drop_specks();
    mask.boxes_at(BOX_GROW, x0, y0)
}

/// Pixels around a region that are compared with it, so the blur sees what it borders on.
const MARGIN: usize = 4;

/// The part of `a` within `area` and [`MARGIN`] around it.
fn crop(a: &Image, area: Box4) -> Image {
    let (x0, y0) = (
        (area[0] as usize).saturating_sub(MARGIN),
        (area[1] as usize).saturating_sub(MARGIN),
    );
    let x1 = (area[2] as usize + MARGIN).min(a.w);
    let y1 = (area[3] as usize + MARGIN).min(a.h);
    let px = (y0..y1)
        .flat_map(|y| &a.px[(y * a.w + x0) * 3..(y * a.w + x1) * 3])
        .copied()
        .collect();
    Image {
        w: x1 - x0,
        h: y1 - y0,
        px,
    }
}

/// Whether two pictures of one size show the same within `area`.
pub(crate) fn same_in(a: &Image, b: &Image, area: Box4) -> bool {
    diff(&crop(a, area), &crop(b, area), false).px == 0
}

/// What of `picture` within `area` every picture in `held` still shows in its place and none in
/// `shown` does, pixel by pixel: how many pixels, and the box around them. Something moving in
/// the area takes only the pixels it passes out of it.
pub(crate) fn left_alone<'a>(
    picture: &Image,
    held: impl Iterator<Item = &'a Image>,
    shown: impl Iterator<Item = &'a Image>,
    area: Box4,
) -> Option<(usize, Box4)> {
    let part = crop(picture, area);
    let mut left = Mask {
        w: part.w,
        h: part.h,
        on: vec![true; part.w * part.h],
    };
    // Of what is left, the pixels far enough from every picture in `shown` to be thin strokes.
    let mut strokes = vec![true; part.w * part.h];
    for (other, same) in held.map(|x| (x, true)).chain(shown.map(|x| (x, false))) {
        let mut differs = vec![false; part.w * part.h];
        let other = crop(other, area);
        if let Some((mask, x0, y0)) = differing(&part, &other, true) {
            for (row, line) in mask.on.chunks(mask.w).enumerate() {
                differs[(y0 + row) * part.w + x0..][..mask.w].copy_from_slice(line);
            }
        }
        for (on, d) in left.on.iter_mut().zip(differs) {
            *on &= d != same;
        }
        if !left.on.contains(&true) {
            return None;
        }
        if !same {
            for (i, on) in strokes.iter_mut().enumerate() {
                *on &= stroke(&part, &other, i);
            }
        }
    }
    for (on, l) in strokes.iter_mut().zip(&left.on) {
        *on &= *l;
    }
    let left = left.counted(&Mask {
        w: part.w,
        h: part.h,
        on: strokes,
    });
    let (x, y) = (
        (area[0] as usize).saturating_sub(MARGIN),
        (area[1] as usize).saturating_sub(MARGIN),
    );
    let around = left.boxes_at(0, x, y).into_iter().reduce(both)?;
    Some((left.count(), around))
}

/// The box around two boxes.
pub(crate) fn both(a: Box4, b: Box4) -> Box4 {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

// ----- stills ------------------------------------------------------------------------------

/// The smallest change of a still a person sees, in pixels; fewer is render jitter (proven on
/// the proof host's own pages: an icon drawn a fraction of a pixel apart leaves up to 22).
const STILL_MIN: usize = 30;
/// The largest squared YIQ distance two colours of a still may be apart and still be the same
/// colour: pixelmatch's threshold 0.01 of the largest distance, 35215, about 2 levels of 255.
const STILL_DELTA: f64 = 35215.0 * 0.01 * 0.01;
/// How much of the spread of its ink ([`Spread`]) a thing on plain ground keeps at least when it
/// is only drawn a fraction of a pixel apart. Measured: such a move changes at most 3.6% of it for
/// icons of 18 to 38 pixels and 6.6% for words of up to four letters that move as one; an icon
/// drawn 2 pixels smaller loses 9.4% or more. A letter that alone moves a whole pixel in a word of
/// two or three can pass it, and is a change.
const SPREAD_KEPT: f64 = 0.92;

/// Pixels that differ between two stills, and boxes around them. Stills are lossless, so
/// unlike film frames they get no codec noise allowance: every pixel more than about 2
/// levels apart counts, however faint, unless it is antialiasing, and fewer than
/// [`STILL_MIN`] count as none. Where a whole thing is [`resized`], what looks like
/// antialiasing counts too. The colour distance and the antialiasing rule are pixelmatch's (ISC
/// licence, Mapbox), on RGB without alpha.
pub(crate) fn still_diff(a: &Image, b: &Image) -> Diff {
    if a.w != b.w || a.h != b.h {
        return Diff {
            px: a.w * a.h,
            boxes: vec![[0, 0, a.w as u32, a.h as u32]],
        };
    }
    let (w, h) = (a.w, a.h);
    let blank = || Mask {
        w,
        h,
        on: vec![false; w * h],
    };
    // Every pixel that differs, and those of them that are not antialiasing.
    let (mut differs, mut mask) = (blank(), blank());
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if delta(a, b, i, i, false).abs() > STILL_DELTA {
                differs.on[i] = true;
                mask.on[i] = !antialiased(a, b, x, y) && !antialiased(b, a, x, y);
            }
        }
    }
    if differs.count() >= STILL_MIN {
        for mut part in differs.grown(BOX_GROW).parts() {
            part.retain(|&i| differs.on[i]);
            let counted = part.iter().filter(|&&i| mask.on[i]).count();
            if part.len() >= STILL_MIN && counted < STILL_MIN && resized(a, b, bounds(&part, w)) {
                for i in part {
                    mask.on[i] = true;
                }
            }
        }
    }
    let px = mask.count();
    if px < STILL_MIN {
        return Diff {
            px: 0,
            boxes: Vec::new(),
        };
    }
    Diff {
        px,
        boxes: mask.boxes(BOX_GROW),
    }
}

/// Whether what differs within `area` is a whole thing on plain ground that is drawn larger or
/// smaller, or is there in one still only. Every edge of a thin icon a little smaller moves by
/// about a pixel, which pixel by pixel is what antialiasing does too, but a thing drawn a fraction
/// of a pixel apart keeps the spread of its ink. What is not surely a whole thing (the edge of a
/// large block, something on a gradient) is never said to be resized.
fn resized(a: &Image, b: &Image, area: Box4) -> bool {
    let [x0, y0, x1, y1] = area.map(|side| side as usize);
    // A part of the thing that did not change may stand out of the area, so it grows to the
    // first edge that is all ground.
    let whole = (1..=BOX_GROW as usize).find_map(|by| {
        let around = [x0.checked_sub(by)?, y0.checked_sub(by)?, x1 + by, y1 + by];
        let fits = around[2] <= a.w && around[3] <= a.h;
        (fits && plain_edge([a, b], around)).then_some(around)
    });
    let Some(whole) = whole else {
        return false;
    };
    match (Spread::of(a, whole), Spread::of(b, whole)) {
        (Some(a), Some(b)) => a.0.min(b.0) < a.0.max(b.0) * SPREAD_KEPT,
        (a, b) => a.is_some() != b.is_some(),
    }
}

/// The colour of the pixel at `x`, `y`.
fn colour(img: &Image, x: usize, y: usize) -> [u8; 3] {
    let i = (y * img.w + x) * 3;
    [img.px[i], img.px[i + 1], img.px[i + 2]]
}

/// Whether the outermost pixels of a box are exactly one colour, the same in both stills.
fn plain_edge(stills: [&Image; 2], [x0, y0, x1, y1]: [usize; 4]) -> bool {
    let ground = colour(stills[0], x0, y0);
    stills.iter().all(|img| {
        (x0..x1).all(|x| colour(img, x, y0) == ground && colour(img, x, y1 - 1) == ground)
            && (y0..y1).all(|y| colour(img, x0, y) == ground && colour(img, x1 - 1, y) == ground)
    })
}

/// How far the ink of a thing lies from its own middle: the mean squared distance in pixels,
/// each pixel weighing as much as it differs from the ground. Neither where the thing is nor how
/// strongly it is drawn changes it.
struct Spread(f64);

impl Spread {
    /// That of what is in a box whose first pixel is ground; none when all of it is ground.
    fn of(img: &Image, [x0, y0, x1, y1]: [usize; 4]) -> Option<Spread> {
        let ground = colour(img, x0, y0);
        // Whole numbers, so nothing is rounded before the end; the squares of a tall page need
        // more than 64 bits.
        let (mut ink, mut across, mut down, mut squares) = (0u64, 0u64, 0u64, 0u128);
        for y in y0..y1 {
            for x in x0..x1 {
                let apart = colour(img, x, y).into_iter().zip(ground);
                let weight: u64 = apart.map(|(c, g)| u64::from(c.abs_diff(g))).sum();
                let (dx, dy) = ((x - x0) as u64, (y - y0) as u64);
                ink += weight;
                across += weight * dx;
                down += weight * dy;
                squares += u128::from(weight * (dx * dx + dy * dy));
            }
        }
        if ink == 0 {
            return None;
        }
        let (n, x, y) = (
            ink as f64,
            across as f64 / ink as f64,
            down as f64 / ink as f64,
        );
        Some(Spread(squares as f64 / n - x * x - y * y))
    }
}

/// The box around the pixels `part` of a picture `w` wide.
fn bounds(part: &[usize], w: usize) -> Box4 {
    let mut b = [u32::MAX, u32::MAX, 0, 0];
    for i in part {
        let (x, y) = ((i % w) as u32, (i / w) as u32);
        b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
    }
    b
}

/// Some pixels of one row: the row, the first across and the one after the last.
pub(crate) type Run = [usize; 3];

/// `runs`, in order, with those of a row that touch or overlap as one.
fn joined(runs: impl IntoIterator<Item = Run>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for [y, x0, x1] in runs {
        match out.last_mut() {
            Some(last) if last[0] == y && x0 <= last[2] => last[2] = last[2].max(x1),
            _ => out.push([y, x0, x1]),
        }
    }
    out
}

/// One place in which pixels changed.
pub(crate) struct Area {
    /// The box around its changed pixels and those within [`BOX_GROW`] of them.
    pub(crate) around: Box4,
    /// The pixels that changed.
    pub(crate) changed: Vec<Run>,
    /// What says what changed: the whole box, and what is [`beside`] each piece of the change no
    /// higher than [`TEXT_HEIGHT`], which may be past the box.
    pub(crate) near: Vec<Run>,
}

/// How far to the left and right of a change its line says what it is, in times its height: past
/// two letters of its size.
const LINE: usize = 3;

/// How far above and below a change its own letter is looked for, in times its height: an accent
/// or a comma is that much lower than the letter it is on.
const LETTER: usize = 6;

/// How far to the left and right of a mark a row must be plain to end the letter it is on, in
/// times the mark's height: past the ends of a bar up to about five times as wide as the mark, as
/// on a T.
const BAR: usize = 2;

/// A connected piece of a change higher than this is taken for no text, so only the box around it
/// says what it is: an edge around a card, say. Text higher than this is told apart by that alone.
const TEXT_HEIGHT: usize = 96;

/// The places in which any pixel is not exactly the same in two stills of one size, also those
/// [`still_diff`] does not count.
pub(crate) fn unequal(a: &Image, b: &Image) -> Vec<Area> {
    let w = a.w;
    let on = a.px.chunks(3).zip(b.px.chunks(3)).map(|(a, b)| a != b);
    let mask = Mask {
        w,
        h: a.h,
        on: on.collect(),
    };
    let run = |i: &usize| [i / w, i % w, i % w + 1];
    // The area each pixel is in.
    let mut of = vec![0u32; mask.on.len()];
    let mut areas = Vec::new();
    for mut grown in mask.grown(BOX_GROW).parts() {
        grown.sort_unstable();
        for &i in &grown {
            of[i] = areas.len() as u32;
        }
        let around = bounds(&grown, w);
        areas.push(Area {
            around,
            changed: joined(grown.iter().filter(|i| mask.on[**i]).map(run)),
            near: whole(around),
        });
    }
    // Pieces that touch at a corner, or all but touch, are one.
    for mut piece in mask.grown(1).parts() {
        piece.retain(|&i| mask.on[i]);
        let around = bounds(&piece, w);
        if (around[3] - around[1]) as usize <= TEXT_HEIGHT {
            let area = &mut areas[of[piece[0]] as usize];
            area.near.extend(beside([a, b], around));
        }
    }
    for area in &mut areas {
        area.near.sort_unstable();
        area.near = joined(std::mem::take(&mut area.near));
    }
    areas
}

/// Every pixel of a box, row by row.
pub(crate) fn whole(around: Box4) -> Vec<Run> {
    let [x0, y0, x1, y1] = around.map(|side| side as usize);
    (y0..y1).map(|y| [y, x0, x1]).collect()
}

/// What says which word the `piece` of a change is in: what stands on its rows as far as [`LINE`]
/// reaches, and on those of the letter right above or below it, when it is a mark on one. The
/// letter begins within the piece's own height and ends at the first row that is plain as far as
/// [`BAR`] reaches, so the next line of text is no part of it.
fn beside(stills: [&Image; 2], piece: Box4) -> Vec<Run> {
    let (w, h) = (stills[0].w, stills[0].h);
    let [x0, y0, x1, y1] = piece.map(|side| side as usize);
    let high = y1 - y0;
    // Whether the pixel at `x` of the row is as the one before it, before and after.
    let same = |y: usize, x: usize| {
        let i = (y * w + x) * 3;
        stills
            .iter()
            .all(|img| img.px[i - 3..i] == img.px[i..i + 3])
    };
    let row = |y: usize| {
        // Plain ground at either end says no more than the still's own edge would, so the line
        // ends at the last thing on it.
        let mut from = x0.saturating_sub(LINE * high);
        let mut to = (x1 + LINE * high).min(w);
        while from < x0 && same(y, from + 1) {
            from += 1;
        }
        while to > x1 && same(y, to - 1) {
            to -= 1;
        }
        [y, from, to]
    };
    let plain = |y: usize| {
        let mut strip = x0.saturating_sub(BAR * high) + 1..(x1 + BAR * high).min(w);
        strip.all(|x| same(y, x))
    };
    let letter = |rows: &mut dyn Iterator<Item = usize>| {
        let mut said = Vec::new();
        let mut met = false;
        for (away, y) in rows.take(LETTER * high).enumerate() {
            let plain = plain(y);
            if plain && (met || away >= high) {
                break;
            }
            met |= !plain;
            said.push(row(y));
        }
        if met { said } else { Vec::new() }
    };
    let mut said: Vec<Run> = (y0..y1).map(row).collect();
    said.extend(letter(&mut (0..y0).rev()));
    said.extend(letter(&mut (y1..h)));
    said
}

/// Pixel `p` of `a` against pixel `q` of `b`: the squared YIQ distance, negative when `b`'s
/// is darker, or with `y_only` only the brightness difference.
fn delta(a: &Image, b: &Image, p: usize, q: usize, y_only: bool) -> f64 {
    let rgb = |img: &Image, i: usize| {
        img.px[i * 3..]
            .first_chunk::<3>()
            .copied()
            .unwrap_or_default()
    };
    let (pa, pb) = (rgb(a, p), rgb(b, q));
    if pa == pb {
        return 0.0;
    }
    let [r1, g1, b1] = pa.map(f64::from);
    let [r2, g2, b2] = pb.map(f64::from);
    let y1 = r1 * 0.298_895_31 + g1 * 0.586_622_47 + b1 * 0.114_482_23;
    let y2 = r2 * 0.298_895_31 + g2 * 0.586_622_47 + b2 * 0.114_482_23;
    let y = y1 - y2;
    if y_only {
        return y;
    }
    let i = (r1 * 0.595_977_99 - g1 * 0.274_176_10 - b1 * 0.321_801_89)
        - (r2 * 0.595_977_99 - g2 * 0.274_176_10 - b2 * 0.321_801_89);
    let q = (r1 * 0.211_470_17 - g1 * 0.522_617_11 + b1 * 0.311_146_94)
        - (r2 * 0.211_470_17 - g2 * 0.522_617_11 + b2 * 0.311_146_94);
    let d = 0.5053 * y * y + 0.299 * i * i + 0.1957 * q * q;
    if y1 > y2 { -d } else { d }
}

/// The 3 by 3 block around `(x, y)` clipped to the image, and whether it is clipped.
fn around(
    img: &Image,
    x: usize,
    y: usize,
) -> (
    std::ops::RangeInclusive<usize>,
    std::ops::RangeInclusive<usize>,
    bool,
) {
    let (x0, y0) = (x.saturating_sub(1), y.saturating_sub(1));
    let (x2, y2) = ((x + 1).min(img.w - 1), (y + 1).min(img.h - 1));
    (x0..=x2, y0..=y2, x == x0 || x == x2 || y == y0 || y == y2)
}

/// Whether pixel `(x, y)` of `img` is likely antialiasing: among its neighbours it has both a
/// darker and a brighter one, at most two of its own colour, and the darkest or the brightest
/// has three or more of its own colour around it in both images (Vysniauskas, 2009).
fn antialiased(img: &Image, other: &Image, x: usize, y: usize) -> bool {
    let (xs, ys, edge) = around(img, x, y);
    let p = y * img.w + x;
    let mut zeroes = usize::from(edge);
    let (mut min, mut max) = (0.0, 0.0);
    let (mut darkest, mut brightest) = ((0, 0), (0, 0));
    for nx in xs {
        for ny in ys.clone() {
            if nx == x && ny == y {
                continue;
            }
            let d = delta(img, img, p, ny * img.w + nx, true);
            if d == 0.0 {
                zeroes += 1;
                if zeroes > 2 {
                    return false;
                }
            } else if d < min {
                min = d;
                darkest = (nx, ny);
            } else if d > max {
                max = d;
                brightest = (nx, ny);
            }
        }
    }
    if min == 0.0 || max == 0.0 {
        return false;
    }
    let settled = |(x, y): (usize, usize)| many_siblings(img, x, y) && many_siblings(other, x, y);
    settled(darkest) || settled(brightest)
}

/// Whether pixel `(x, y)` of `img` has three or more neighbours of its exact colour.
fn many_siblings(img: &Image, x: usize, y: usize) -> bool {
    let (xs, ys, edge) = around(img, x, y);
    let p = (y * img.w + x) * 3;
    let mut zeroes = usize::from(edge);
    for nx in xs {
        for ny in ys.clone() {
            if nx == x && ny == y {
                continue;
            }
            let q = (ny * img.w + nx) * 3;
            if img.px[p..p + 3] == img.px[q..q + 3] {
                zeroes += 1;
            }
            if zeroes > 2 {
                return true;
            }
        }
    }
    false
}
