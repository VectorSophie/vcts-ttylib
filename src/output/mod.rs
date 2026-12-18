//! Differential ANSI output.
//!
//! [`Renderer`] compares each frame with the previous one and emits only
//! the changed cells, with the shortest cursor movement and minimal SGR
//! (colour/attribute) changes, into one byte buffer that is written with a
//! single `write_all` call.

mod renderer;
mod sgr;
mod sink;

pub use renderer::{FrameStats, Renderer};
pub use sink::CountingWriter;
