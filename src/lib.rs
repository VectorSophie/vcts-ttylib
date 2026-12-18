//! Lightweight terminal graphics primitives.
//!
//! * [`FrameBuffer`] / [`Cell`] / [`Color`]: an in-memory cell grid with
//!   clipping, wide-glyph handling and layer composition.
//! * [`raster`]: half-block (1×2) and braille (2×4) sub-cell graphics,
//!   brightness ramps, lines, image scaling, optional dithering.
//! * [`output::Renderer`]: differential ANSI output — minimal cursor
//!   movement and SGR changes, one write per frame, nothing when idle,
//!   colour downgrade to the terminal's capability.
//! * [`session`]: terminal mode guard restoring the terminal on drop and on
//!   panic (crossterm backend behind a feature).
//! * [`pacer::FramePacer`]: sleep-until-next-frame pacing.
//! * `depth` (feature): depth buffers for 3D renderers.
//!
//! The core has no dependencies and performs no I/O; everything renders
//! into memory, so frames can be tested headlessly.
//!
//! ```
//! use vcts_ttylib::{Attrs, Color, ColorMode, FrameBuffer, output::Renderer};
//!
//! let mut fb = FrameBuffer::new(20, 2);
//! fb.put_str(1, 0, "hello", Color::Indexed(2), Color::Default, Attrs::BOLD);
//! let mut r = Renderer::new(ColorMode::Ansi256);
//! let mut out = Vec::new();
//! r.render(&fb, &mut out);           // first frame: full redraw
//! out.clear();
//! let stats = r.render(&fb, &mut out); // unchanged: no output
//! assert_eq!(stats.bytes, 0);
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod buffer;
mod cell;
mod color;
#[cfg(feature = "depth")]
pub mod depth;
pub mod output;
pub mod pacer;
pub mod raster;
pub mod session;
pub mod width;

pub use buffer::{FrameBuffer, Rect};
pub use cell::{Attrs, Cell, Glyph, GLYPH_CAPACITY};
pub use color::{ansi256_to_rgb, rgb_to_ansi16, rgb_to_ansi256, Color, ColorMode, ANSI16_RGB};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
