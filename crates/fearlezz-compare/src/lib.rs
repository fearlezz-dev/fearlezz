//! Comparing two stills or films of a UI, tolerant to timing shifts and codec noise, the same
//! way wherever it runs: the CLI and CI feed it frames ffmpeg decodes, the proof host's page
//! frames the browser decodes. It does no I/O, so it builds for `wasm32-unknown-unknown`.
//!
//! A film is compared by what stays on screen. Two recordings of one page never hold the same
//! frames (a load answers later, two parts come in another order, a scroll is caught at other
//! places), so each film is cut into stable states, the states of both are matched in order
//! over small thumbnails, one that looks like none left out, and wherever a state differs from
//! its match (a pixel diff per color channel after a light blur, ignoring blobs too small to
//! matter, and a stronger one without the blur, which keeps the thin strokes of small text)
//! each differing region is judged on its own: it is changed when it holds the same
//! content for 0.4 seconds that the other film shows there nowhere within a second of that
//! moment. Both films are asked, so what is gone counts as much as what is new. A flash and a
//! frame caught inside a motion rest on nothing, so neither is a change; what a film ends on
//! counts as staying, unless it stopped inside a motion or on the other half of a cursor's
//! blink. Where something moves in the region it is asked pixel by pixel.
//! Stills are lossless, so they get no codec noise allowance: every pixel more than about 2
//! levels apart counts, however faint, unless it is antialiasing, and a change of fewer than
//! 30 pixels is render jitter, no change a person sees. A thin icon drawn a little smaller is
//! all antialiasing by its pixels, so a whole thing on plain ground is also asked how far its
//! ink spreads, which a fraction of a pixel hardly changes and another size does.
//!
//! One algorithm, exact everywhere: a film arrives as its decoder's own YUV 4:2:0 planes, which
//! ffmpeg and the browser's WebCodecs give byte for byte alike, and [`Picture::rgb`] is the one
//! conversion to colour. A still arrives as RGB. Films are compared at 720p at most
//! ([`FILM_MAX`]), scaled by [`Picture::area`] on their planes, which keeps a UI's changes and
//! costs less than half of 1080p; stills keep their own size. Boxes and sizes are always in
//! the file's own pixels. Every step is integer or plain IEEE arithmetic in a fixed order, so
//! a native and a wasm build agree to the bit.
//!
//! A film is read twice: once, frame by frame, into a [`Cut`] that keeps its states' timing
//! and thumbnails, and once more in [`compare`], both films in step along their time, through a
//! [`Reread`] that gives the states' first frames. Only the states of about four seconds of
//! each film around the moment judged are in memory, however long a film is.

mod compare;
mod diff;
mod film;
mod parts;
mod picture;
mod stays;

pub use compare::compare;
pub use fearlezz_proof::media::{Box4, Comparison, Key, Marks, Moment, Pair, Part, Verdict};
pub use film::{Cut, Film, Reread, State};
pub use picture::{FILM_MAX, Format, Image, Picture, fit};

/// What a comparison cannot take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unfit {
    /// A picture's bytes do not fill its format at its size, or the size is empty.
    Bytes {
        /// The format it was given in.
        format: Format,
        /// Its width.
        w: usize,
        /// Its height.
        h: usize,
        /// How many bytes it had.
        len: usize,
    },
    /// A frame of another size than the film it is fed to.
    Size {
        /// The film's size.
        film: (usize, usize),
        /// The frame's size.
        frame: (usize, usize),
    },
    /// A film without a frame.
    Empty,
    /// The second read of a film ended before this frame, a state's first.
    Ended {
        /// The frame's index in the film.
        frame: usize,
    },
    /// The comparison asked for a state outside the frames it kept: a fault of this crate.
    Unread {
        /// The state's index in the film.
        state: usize,
    },
}

impl std::fmt::Display for Unfit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unfit::Bytes { format, w, h, len } => write!(
                f,
                "a {w}x{h} {format} picture takes {} bytes, not {len}",
                format.len(*w, *h)
            ),
            Unfit::Size { film, frame } => write!(
                f,
                "a frame of {}x{} in a film of {}x{}",
                frame.0, frame.1, film.0, film.1
            ),
            Unfit::Empty => write!(f, "a film without a single frame"),
            Unfit::Ended { frame } => {
                write!(f, "the film ended before frame {frame} on its second read")
            }
            Unfit::Unread { state } => write!(f, "state {state} of the film was not read"),
        }
    }
}

impl std::error::Error for Unfit {}
