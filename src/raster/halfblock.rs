use super::canvas::PixelCanvas;
use crate::buffer::FrameBuffer;
use crate::cell::{Attrs, Cell, Glyph};
use crate::color::Color;

const UPPER: char = '\u{2580}'; // ▀
const LOWER: char = '\u{2584}'; // ▄

#[inline]
fn halfblock_cell(top: Option<Color>, bot: Option<Color>, background: Color) -> Option<Cell> {
    let (ch, fg, bg) = match (top, bot) {
        (Some(t), Some(b)) => (UPPER, t, b),
        (Some(t), None) => (UPPER, t, background),
        (None, Some(b)) => (LOWER, b, background),
        (None, None) => return None,
    };
    Some(Cell { glyph: Glyph::from_char(ch), fg, bg, attrs: Attrs::NONE })
}

/// Compose a pixel canvas into `fb` as half-block characters with its
/// top-left pixel at cell `(x, y)`.
///
/// For each cell, pixel row `2r` is the upper half and `2r + 1` the lower:
/// both opaque → `▀` with fg = top, bg = bottom; only top → `▀` with bg =
/// `background`; only bottom → `▄` with bg = `background`; both transparent
/// → the cell is left unchanged.
pub fn compose_halfblock(canvas: &PixelCanvas, fb: &mut FrameBuffer, x: i32, y: i32, background: Color) {
    let w = canvas.width() as usize;
    let h = canvas.height() as usize;
    let px = canvas.pixels();
    // Visible column range of the canvas.
    let c0 = (-x).max(0) as usize;
    let c1 = ((fb.width() as i32 - x).max(0) as usize).min(w);
    let rows = (h + 1) / 2;
    for r in 0..rows {
        let cy = y + r as i32;
        if cy < 0 || cy >= fb.height() as i32 {
            continue;
        }
        let top = &px[2 * r * w..2 * r * w + w];
        let bot = if 2 * r + 1 < h { &px[(2 * r + 1) * w..(2 * r + 2) * w] } else { &[][..] };
        for (c, &t) in top.iter().enumerate().take(c1).skip(c0) {
            if let Some(cell) = halfblock_cell(t, bot.get(c).copied().flatten(), background) {
                fb.set(x + c as i32, cy, cell);
            }
        }
    }
}

/// Depth-tested half-block composition (feature `depth`).
///
/// `pixel_depth` has the canvas's dimensions and holds each pixel's depth;
/// `cell_depth` has the framebuffer's dimensions and holds the depth of
/// what is already in each cell. A cell's depth is the maximum (closest) of
/// its opaque pixels; it is written only if it passes `cell_depth`'s test,
/// which then records it.
#[cfg(feature = "depth")]
pub fn compose_halfblock_depth(
    canvas: &PixelCanvas,
    pixel_depth: &crate::depth::DepthBuffer,
    fb: &mut FrameBuffer,
    cell_depth: &mut crate::depth::DepthBuffer,
    x: i32,
    y: i32,
    background: Color,
) {
    let w = canvas.width() as i32;
    let rows = (canvas.height() as i32 + 1) / 2;
    for r in 0..rows {
        let cy = y + r;
        if cy < 0 || cy >= fb.height() as i32 {
            continue;
        }
        for c in 0..w {
            let cx = x + c;
            if cx < 0 || cx >= fb.width() as i32 {
                continue;
            }
            let (t, b) = (canvas.get(c, 2 * r), canvas.get(c, 2 * r + 1));
            let Some(cell) = halfblock_cell(t, b, background) else { continue };
            let dt = if t.is_some() { pixel_depth.get(c, 2 * r) } else { f32::NEG_INFINITY };
            let db = if b.is_some() { pixel_depth.get(c, 2 * r + 1) } else { f32::NEG_INFINITY };
            if cell_depth.test_and_set(cx, cy, dt.max(db)) {
                fb.set(cx, cy, cell);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_cases() {
        let mut cv = PixelCanvas::for_halfblock(4, 1);
        let (r, g) = (Color::rgb(255, 0, 0), Color::rgb(0, 255, 0));
        cv.set(0, 0, r);
        cv.set(0, 1, g);
        cv.set(1, 0, r);
        cv.set(2, 1, g);
        let mut fb = FrameBuffer::new(4, 1);
        fb.set(3, 0, Cell::new('k'));
        let bg = Color::Indexed(4);
        compose_halfblock(&cv, &mut fb, 0, 0, bg);
        let c = |x| *fb.get(x, 0).unwrap();
        assert_eq!((c(0).ch(), c(0).fg, c(0).bg), ('▀', r, g));
        assert_eq!((c(1).ch(), c(1).fg, c(1).bg), ('▀', r, bg));
        assert_eq!((c(2).ch(), c(2).fg, c(2).bg), ('▄', g, bg));
        assert_eq!(c(3).ch(), 'k');
    }

    #[test]
    fn offset_and_odd_height() {
        let mut cv = PixelCanvas::new(2, 3);
        cv.fill(Some(Color::rgb(1, 1, 1)));
        let mut fb = FrameBuffer::new(3, 3);
        compose_halfblock(&cv, &mut fb, 2, 1, Color::Default);
        assert_eq!(fb.to_text(), "   \n  ▀\n  ▀\n");
        assert_eq!(fb.get(2, 2).unwrap().bg, Color::Default);
    }
}
