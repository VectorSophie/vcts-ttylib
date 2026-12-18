use std::io::{self, Write};

use super::sgr::{num_len, push_num, transition, Pen};
use crate::buffer::FrameBuffer;
use crate::cell::{Attrs, Cell, Glyph};
use crate::color::ColorMode;

/// What one call to [`Renderer::render`] / [`Renderer::present`] produced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
    /// Cells whose glyph was printed.
    pub cells_written: usize,
    /// Cursor movement sequences emitted.
    pub cursor_moves: usize,
    /// SGR sequences emitted.
    pub sgr_changes: usize,
    /// Bytes produced for this frame (0 if nothing changed).
    pub bytes: usize,
    /// True if this frame was a full redraw (first frame, resize or
    /// [`Renderer::invalidate`]).
    pub full_redraw: bool,
}

/// Differential renderer.
///
/// Keeps a copy of the last presented frame and the terminal's cursor
/// position and SGR state, and emits only what changed:
///
/// * unchanged frames produce **no bytes at all** (and `present` performs no
///   write or flush);
/// * cursor movement picks the shortest of absolute positioning (CUP),
///   column positioning (CHA) and forward movement (CUF), or simply
///   re-prints up to three unchanged cells in the current style when that is
///   shorter;
/// * colour and attribute changes are merged into one SGR sequence;
/// * colours are downgraded to the configured [`ColorMode`];
/// * the frame is wrapped in synchronized-update markers (DEC mode 2026) so
///   supporting terminals show it atomically; others ignore them.
///
/// The first frame, a size change, or [`invalidate`](Self::invalidate)
/// produce a full redraw: reset SGR, clear the screen (`ESC[2J`) and print
/// every non-blank cell.
///
/// The renderer assumes it is the only thing writing to the screen. If the
/// application prints something else, call
/// [`forget_terminal_state`](Self::forget_terminal_state) (cursor/SGR
/// changed, screen intact) or [`invalidate`](Self::invalidate) (screen
/// changed).
///
/// Coordinates are 0-based from the top-left of the screen; the renderer
/// draws a full-screen frame.
#[derive(Debug)]
pub struct Renderer {
    prev: FrameBuffer,
    mode: ColorMode,
    sync: bool,
    reposition_after_wide: bool,
    valid: bool,
    cursor: Option<(u16, u16)>,
    pen: Option<Pen>,
    buf: Vec<u8>,
}

const SYNC_BEGIN: &[u8] = b"\x1b[?2026h";
const SYNC_END: &[u8] = b"\x1b[?2026l";

impl Renderer {
    /// A renderer for the given colour capability. The first frame is a
    /// full redraw.
    pub fn new(mode: ColorMode) -> Renderer {
        Renderer {
            prev: FrameBuffer::new(0, 0),
            mode,
            sync: true,
            reposition_after_wide: true,
            valid: false,
            cursor: None,
            pen: None,
            buf: Vec::new(),
        }
    }

    /// Enable or disable synchronized-update markers (default on).
    pub fn with_synchronized_update(mut self, on: bool) -> Renderer {
        self.sync = on;
        self
    }

    /// After printing a wide glyph or multi-codepoint cluster, position the
    /// cursor explicitly for the next cell instead of trusting that the
    /// terminal advanced it by the width this crate computed (default on).
    /// Protects against width-table disagreements at the cost of a few
    /// bytes per wide glyph.
    pub fn with_reposition_after_wide(mut self, on: bool) -> Renderer {
        self.reposition_after_wide = on;
        self
    }

    /// The colour capability in use.
    pub fn color_mode(&self) -> ColorMode {
        self.mode
    }

    /// Change the colour capability; forces a full redraw.
    pub fn set_color_mode(&mut self, mode: ColorMode) {
        if mode != self.mode {
            self.mode = mode;
            self.invalidate();
        }
    }

    /// Force a full redraw on the next frame (e.g. after something else
    /// drew on the screen, or after resuming from suspend).
    pub fn invalidate(&mut self) {
        self.valid = false;
    }

    /// Forget the cursor position and SGR state (something else printed),
    /// but keep diffing against the previous frame.
    pub fn forget_terminal_state(&mut self) {
        self.cursor = None;
        self.pen = None;
    }

    /// The last frame this renderer emitted.
    pub fn previous(&self) -> &FrameBuffer {
        &self.prev
    }

    /// Produce the bytes that update the screen from the previous frame to
    /// `fb`, appending them to `out`. Returns statistics.
    pub fn render(&mut self, fb: &FrameBuffer, out: &mut Vec<u8>) -> FrameStats {
        let start = out.len();
        let mut st = FrameStats::default();
        let full = !self.valid || self.prev.size() != fb.size();
        if full {
            st.full_redraw = true;
            if self.prev.size() != fb.size() {
                self.prev = FrameBuffer::new(fb.width(), fb.height());
            } else {
                self.prev.clear();
            }
            if self.sync {
                out.extend_from_slice(SYNC_BEGIN);
            }
            out.extend_from_slice(b"\x1b[0m\x1b[2J");
            self.pen = Some(Pen::RESET);
            self.cursor = None;
            st.sgr_changes += 1;
        }
        let mut began = full;
        let w = fb.width() as usize;
        let cur = fb.cells();
        let prev_fb = core::mem::replace(&mut self.prev, FrameBuffer::new(0, 0));
        let prev = prev_fb.cells();
        for y in 0..fb.height() as usize {
            let row = &cur[y * w..(y + 1) * w];
            let prow = &prev[y * w..(y + 1) * w];
            if row == prow {
                continue;
            }
            let mut x = 0usize;
            while x < w {
                let c = &row[x];
                if *c == prow[x] || c.glyph.is_continuation() {
                    x += 1;
                    continue;
                }
                if !began {
                    if self.sync {
                        out.extend_from_slice(SYNC_BEGIN);
                    }
                    began = true;
                }
                self.move_to(out, row, x as u16, y as u16, &mut st);
                let pen = self.pen_for(c);
                if transition(out, self.pen, pen) {
                    st.sgr_changes += 1;
                }
                self.pen = Some(pen);
                out.extend_from_slice(c.glyph.as_str().as_bytes());
                st.cells_written += 1;
                let gw = c.glyph.width().max(1);
                let nx = x + gw;
                self.cursor = if nx >= w {
                    // Pending-wrap state at the right margin: position unknown.
                    None
                } else if self.reposition_after_wide && !c.glyph.is_ascii_byte() && (gw == 2 || c.glyph.as_str().chars().nth(1).is_some()) {
                    None
                } else {
                    Some((nx as u16, y as u16))
                };
                x = nx;
            }
        }
        if began && self.sync {
            out.extend_from_slice(SYNC_END);
        }
        // prev <- fb without reallocating.
        self.prev = prev_fb;
        self.prev.copy_from(fb);
        self.valid = true;
        st.bytes = out.len() - start;
        st
    }

    /// Render `fb` and write the result to `w` with a single `write_all`
    /// followed by `flush`. When nothing changed, nothing is written and
    /// `w` is not flushed.
    pub fn present<W: Write>(&mut self, fb: &FrameBuffer, w: &mut W) -> io::Result<FrameStats> {
        let mut buf = core::mem::take(&mut self.buf);
        buf.clear();
        let st = self.render(fb, &mut buf);
        let res = if buf.is_empty() {
            Ok(())
        } else {
            w.write_all(&buf).and_then(|_| w.flush())
        };
        self.buf = buf;
        if res.is_err() {
            // The terminal may have received part of the frame.
            self.invalidate();
        }
        res.map(|_| st)
    }

    /// SGR state needed to draw `c`. A space without underline, reverse or
    /// strikethrough shows no foreground, so it keeps the current pen's
    /// foreground instead of forcing a colour change.
    #[inline]
    fn pen_for(&self, c: &Cell) -> Pen {
        let invisible_fg = c.glyph == Glyph::SPACE && !c.attrs.contains(Attrs::UNDERLINE) && !c.attrs.contains(Attrs::REVERSE) && !c.attrs.contains(Attrs::STRIKETHROUGH);
        let fg = match (invisible_fg, self.pen) {
            (true, Some(p)) => p.fg,
            _ => self.mode.downgrade(c.fg),
        };
        Pen { fg, bg: self.mode.downgrade(c.bg), attrs: c.attrs }
    }

    fn move_to(&mut self, out: &mut Vec<u8>, row: &[Cell], x: u16, y: u16, st: &mut FrameStats) {
        if let Some((cx, cy)) = self.cursor {
            if cy == y && cx == x {
                return;
            }
            if cy == y && x > cx {
                let gap = (x - cx) as usize;
                let cuf_len = if gap == 1 { 3 } else { 3 + num_len(gap as u32) };
                // Re-print unchanged cells in the gap if they are plain ASCII
                // in the current pen and that is shorter than moving.
                if gap <= 3 && gap < cuf_len {
                    if let Some(pen) = self.pen {
                        let cells = &row[cx as usize..x as usize];
                        let reprintable = cells.iter().all(|c| c.glyph.is_ascii_byte() && self.pen_for(c) == pen);
                        if reprintable {
                            for c in cells {
                                out.extend_from_slice(c.glyph.as_str().as_bytes());
                            }
                            return;
                        }
                    }
                }
                let cha_len = 3 + num_len(x as u32 + 1);
                if cuf_len <= cha_len {
                    out.extend_from_slice(b"\x1b[");
                    if gap > 1 {
                        push_num(out, gap as u32);
                    }
                    out.push(b'C');
                    st.cursor_moves += 1;
                    return;
                }
            }
            if cy == y {
                out.extend_from_slice(b"\x1b[");
                if x > 0 {
                    push_num(out, x as u32 + 1);
                }
                out.push(b'G');
                st.cursor_moves += 1;
                return;
            }
        }
        out.extend_from_slice(b"\x1b[");
        if x == 0 && y == 0 {
            // ESC[H
        } else if x == 0 {
            push_num(out, y as u32 + 1);
        } else {
            push_num(out, y as u32 + 1);
            out.push(b';');
            push_num(out, x as u32 + 1);
        }
        out.push(b'H');
        st.cursor_moves += 1;
    }
}
