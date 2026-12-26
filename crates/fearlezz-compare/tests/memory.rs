//! How much of two films a comparison keeps in memory at once, in a process of its own since it is
//! read from what the process used at most.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]
#![cfg(target_os = "linux")]

use fearlezz_compare::{Cut, Film, Format, Picture, Reread, Unfit, compare};

const W: usize = 640;
const H: usize = 360;
const FPS: usize = 10;

/// A film that is drawn as it is read, so only what the comparison keeps is in memory: for
/// `load` frames something that moves on each, or nothing that does, then a page that stands still.
struct Loading {
    load: usize,
    moves: bool,
    next: usize,
    frame: Vec<u8>,
}

impl Loading {
    fn new(load: usize, moves: bool) -> Loading {
        Loading {
            load,
            moves,
            next: 0,
            frame: Vec::new(),
        }
    }

    fn draw(&mut self, i: usize) {
        self.frame.clear();
        self.frame.resize(W * H * 3, 255);
        let (x0, y0, w) = if i < self.load {
            (if self.moves { i * 37 % (W - 40) } else { 0 }, 40, 40)
        } else {
            (100, 200, 300)
        };
        for y in y0..y0 + 40 {
            self.frame[(y * W + x0) * 3..][..w * 3].fill(20);
        }
    }

    fn frames(&self) -> usize {
        self.load + 2 * FPS
    }

    fn cut(&mut self) -> Film {
        let mut cut = Cut::new(W, H, self.frames());
        for i in 0..self.frames() {
            self.draw(i);
            let picture = Picture::new(Format::Rgb, W, H, &self.frame).unwrap();
            cut.push(&picture, i as f64 / FPS as f64, 1.0 / FPS as f64)
                .unwrap();
        }
        cut.finish()
    }
}

impl Reread for Loading {
    type Error = Unfit;

    fn next(&mut self) -> Result<Option<(usize, Picture<'_>)>, Unfit> {
        let i = self.next;
        if i >= self.frames() {
            return Ok(None);
        }
        self.next += 1;
        self.draw(i);
        Ok(Some((i, Picture::new(Format::Rgb, W, H, &self.frame)?)))
    }
}

/// The most memory this process used so far, in megabytes.
fn most() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
    let kb: usize = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    kb / 1024
}

/// A load nobody marked free, a still moment in one film and half a minute of movement in the other: only the
/// pictures around the moment compared are kept, not the whole load.
#[test]
fn a_load_many_times_as_long_is_not_kept_whole() {
    let long = Loading::new(300, true).cut();
    assert!(long.states.len() >= 300, "{}", long.states.len());
    // A short load, and none at all.
    let shorts = [7, 0].map(|load| (load, Loading::new(load, false).cut()));
    let had = most();
    for (load, short) in &shorts {
        let (quick, slow) = (|| Loading::new(*load, false), || Loading::new(300, true));
        compare(short, quick(), &long, slow()).unwrap();
        compare(&long, slow(), short, quick()).unwrap();
    }
    let used = most() - had;
    // A picture is 0.7 MB: all of the load would be over 200 MB, four seconds of it under 30.
    assert!(used < 80, "{used} MB");
}
