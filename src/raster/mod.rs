//! Sub-cell raster graphics: pixel canvases rendered as half-block or
//! braille characters, brightness ramps, lines and image scaling.
//!
//! Coordinate systems: a [`PixelCanvas`] composed with
//! [`compose_halfblock`] has 1×2 pixels per cell (pixel `(x, y)` lands in
//! cell `(x, y / 2)`). A [`BrailleCanvas`] has 2×4 dots per cell. On a
//! typical terminal font (cell aspect ≈ 1:2) both give roughly square pixels.

mod braille;
mod canvas;
mod halfblock;
pub mod image;
mod line;
mod ramp;
#[cfg(feature = "dither")]
pub mod dither;

pub use braille::{braille_bit, BrailleCanvas};
pub use canvas::PixelCanvas;
pub use halfblock::compose_halfblock;
#[cfg(feature = "depth")]
pub use halfblock::compose_halfblock_depth;
pub use line::line_points;
pub use ramp::{ramp_char, ASCII_RAMP, BLOCK_RAMP};
