use crate::buffer::FrameBuffer;
use crate::cell::{Attrs, Cell, Glyph};
use crate::color::Color;

/// Bit for dot `(dx, dy)` (dx in 0..2, dy in 0..4) in a Unicode braille
/// pattern (U+2800 + bits). Standard layout:
///
/// ```text
/// (0,0)=0x01 (1,0)=0x08
/// (0,1)=0x02 (1,1)=0x10
/// (0,2)=0x04 (1,2)=0x20
/// (0,3)=0x40 (1,3)=0x80
/// ```
#[inline]
pub const fn braille_bit(dx: u8, dy: u8) -> u8 {
    const T: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    if dx < 2 && dy < 4 {
        T[dx as usize][dy as usize]
    } else {
        0
    }
}

/// A canvas of braille dots, 2×4 per cell. Each cell has one colour (a
/// terminal cell has one foreground): by default the last plotted dot's
/// colour; with [`plot_depth`](Self::plot_depth) the colour of the closest
/// dot.
#[derive(Clone, Debug, PartialEq)]
pub struct BrailleCanvas {
    cols: u16,
    rows: u16,
    mask: Vec<u8>,
    color: Vec<Color>,
    #[cfg(feature = "depth")]
    depth: Vec<f32>,
}

impl BrailleCanvas {
    /// A canvas covering `cols × rows` cells (`2·cols × 4·rows` dots).
    pub fn new(cols: u16, rows: u16) -> BrailleCanvas {
        let n = cols as usize * rows as usize;
        BrailleCanvas {
            cols,
            rows,
            mask: vec![0; n],
            color: vec![Color::Default; n],
            #[cfg(feature = "depth")]
            depth: vec![f32::NEG_INFINITY; n],
        }
    }

    /// Size in cells.
    pub fn cells(&self) -> (u16, u16) {
        (self.cols, self.rows)
    }

    /// Size in dots.
    pub fn dots(&self) -> (u32, u32) {
        (self.cols as u32 * 2, self.rows as u32 * 4)
    }

    /// Resize and clear, reusing allocations.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let n = cols as usize * rows as usize;
        self.cols = cols;
        self.rows = rows;
        self.mask.clear();
        self.mask.resize(n, 0);
        self.color.clear();
        self.color.resize(n, Color::Default);
        #[cfg(feature = "depth")]
        {
            self.depth.clear();
            self.depth.resize(n, f32::NEG_INFINITY);
        }
    }

    /// Remove all dots.
    pub fn clear(&mut self) {
        self.mask.fill(0);
        #[cfg(feature = "depth")]
        self.depth.fill(f32::NEG_INFINITY);
    }

    #[inline]
    fn locate(&self, sx: i32, sy: i32) -> Option<(usize, u8)> {
        if sx < 0 || sy < 0 {
            return None;
        }
        let (cx, cy) = (sx as u32 / 2, sy as u32 / 4);
        if cx >= self.cols as u32 || cy >= self.rows as u32 {
            return None;
        }
        Some((cy as usize * self.cols as usize + cx as usize, braille_bit((sx % 2) as u8, (sy % 4) as u8)))
    }

    /// Set dot `(sx, sy)` (clipped); the cell takes `color`.
    #[inline]
    pub fn plot(&mut self, sx: i32, sy: i32, color: Color) {
        if let Some((i, bit)) = self.locate(sx, sy) {
            self.mask[i] |= bit;
            self.color[i] = color;
        }
    }

    /// Set dot `(sx, sy)` with a depth (larger = closer). The dot is always
    /// added; the cell keeps the colour and depth of its closest dot.
    #[cfg(feature = "depth")]
    #[inline]
    pub fn plot_depth(&mut self, sx: i32, sy: i32, color: Color, depth: f32) {
        if let Some((i, bit)) = self.locate(sx, sy) {
            self.mask[i] |= bit;
            if depth > self.depth[i] {
                self.depth[i] = depth;
                self.color[i] = color;
            }
        }
    }

    /// Clear dot `(sx, sy)`.
    pub fn unset(&mut self, sx: i32, sy: i32) {
        if let Some((i, bit)) = self.locate(sx, sy) {
            self.mask[i] &= !bit;
        }
    }

    /// True if dot `(sx, sy)` is set.
    pub fn is_set(&self, sx: i32, sy: i32) -> bool {
        self.locate(sx, sy).map_or(false, |(i, bit)| self.mask[i] & bit != 0)
    }

    /// Dot mask of cell `(cx, cy)`.
    pub fn mask(&self, cx: u16, cy: u16) -> u8 {
        self.mask[cy as usize * self.cols as usize + cx as usize]
    }

    fn cell_at(&self, i: usize, background: Color) -> Cell {
        let ch = char::from_u32(0x2800 + self.mask[i] as u32).unwrap_or(' ');
        Cell { glyph: Glyph::from_char(ch), fg: self.color[i], bg: background, attrs: Attrs::NONE }
    }

    /// Write every cell with at least one dot into `fb` at cell offset
    /// `(x, y)` as a braille character (fg = cell colour, bg =
    /// `background`). Empty cells are left unchanged.
    pub fn compose(&self, fb: &mut FrameBuffer, x: i32, y: i32, background: Color) {
        for cy in 0..self.rows as i32 {
            for cx in 0..self.cols as i32 {
                let i = cy as usize * self.cols as usize + cx as usize;
                if self.mask[i] != 0 {
                    fb.set(x + cx, y + cy, self.cell_at(i, background));
                }
            }
        }
    }

    /// Depth-tested composition: a cell is written only if its closest dot
    /// passes `cell_depth`'s test (which then records it). Requires dots
    /// plotted with [`plot_depth`](Self::plot_depth).
    #[cfg(feature = "depth")]
    pub fn compose_depth(&self, fb: &mut FrameBuffer, cell_depth: &mut crate::depth::DepthBuffer, x: i32, y: i32, background: Color) {
        for cy in 0..self.rows as i32 {
            for cx in 0..self.cols as i32 {
                let i = cy as usize * self.cols as usize + cx as usize;
                if self.mask[i] != 0 && cell_depth.test_and_set(x + cx, y + cy, self.depth[i]) {
                    fb.set(x + cx, y + cy, self.cell_at(i, background));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_layout_matches_unicode() {
        // U+28FF is all eight dots; each bit is a distinct dot.
        let mut all = 0u8;
        for dx in 0..2 {
            for dy in 0..4 {
                let b = braille_bit(dx, dy);
                assert_eq!(b.count_ones(), 1);
                assert_eq!(all & b, 0);
                all |= b;
            }
        }
        assert_eq!(all, 0xFF);
        assert_eq!(braille_bit(0, 3), 0x40); // dot 7
        assert_eq!(braille_bit(1, 3), 0x80); // dot 8
    }

    #[test]
    fn plot_and_compose() {
        let mut b = BrailleCanvas::new(2, 1);
        b.plot(0, 0, Color::Indexed(1));
        b.plot(1, 3, Color::Indexed(2));
        b.plot(-1, 0, Color::Indexed(3));
        b.plot(4, 0, Color::Indexed(3));
        assert_eq!(b.mask(0, 0), 0x81);
        assert!(b.is_set(1, 3));
        b.unset(1, 3);
        assert_eq!(b.mask(0, 0), 0x01);
        let mut fb = FrameBuffer::new(2, 1);
        fb.set(1, 0, Cell::new('z'));
        b.compose(&mut fb, 0, 0, Color::Default);
        assert_eq!(fb.to_text(), "⠁z\n");
        assert_eq!(fb.get(0, 0).unwrap().fg, Color::Indexed(2));
    }
}
