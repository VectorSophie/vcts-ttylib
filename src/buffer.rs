//! The cell framebuffer.

use crate::cell::{Attrs, Cell, Glyph};
use crate::color::Color;
use crate::width::char_width;

/// An axis-aligned rectangle in cell coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    /// Left column.
    pub x: u16,
    /// Top row.
    pub y: u16,
    /// Width in cells.
    pub width: u16,
    /// Height in cells.
    pub height: u16,
}

impl Rect {
    /// Construct a rectangle.
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Rect {
        Rect { x, y, width, height }
    }

    /// One past the right edge.
    pub fn right(&self) -> u32 {
        self.x as u32 + self.width as u32
    }

    /// One past the bottom edge.
    pub fn bottom(&self) -> u32 {
        self.y as u32 + self.height as u32
    }

    /// Overlap of two rectangles (zero-sized if disjoint).
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        Rect {
            x,
            y,
            width: r.saturating_sub(x as u32) as u16,
            height: b.saturating_sub(y as u32) as u16,
        }
    }

    /// True if the rectangle has no area.
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// True if `(x, y)` lies inside.
    pub fn contains(&self, x: u16, y: u16) -> bool {
        x >= self.x && y >= self.y && (x as u32) < self.right() && (y as u32) < self.bottom()
    }
}

/// A grid of [`Cell`]s.
///
/// All writes are clipped to the buffer. Wide glyphs occupy two cells: the
/// glyph itself and a [`Glyph::CONTINUATION`] cell to its right carrying the
/// same colours. Overwriting either half of a wide glyph turns the other
/// half into a space, so the buffer never holds a dangling half. A wide glyph
/// that would start in the last column is replaced by a space. Lone
/// zero-width or control characters are stored as spaces.
///
/// Mutable access to cells only goes through these methods so that the wide
/// glyph invariant holds; the differential renderer relies on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameBuffer {
    width: u16,
    height: u16,
    cells: Vec<Cell>,
}

impl FrameBuffer {
    /// A buffer of blank cells.
    pub fn new(width: u16, height: u16) -> FrameBuffer {
        FrameBuffer { width, height, cells: vec![Cell::BLANK; width as usize * height as usize] }
    }

    /// Width in cells.
    #[inline]
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Height in cells.
    #[inline]
    pub fn height(&self) -> u16 {
        self.height
    }

    /// `(width, height)`.
    #[inline]
    pub fn size(&self) -> (u16, u16) {
        (self.width, self.height)
    }

    /// The whole buffer as a rectangle.
    pub fn area(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    /// Resize, keeping the overlapping top-left content and filling new cells
    /// with blanks. Reuses the allocation when it is large enough. A wide
    /// glyph cut in half at the new right edge becomes a space.
    pub fn resize(&mut self, width: u16, height: u16) {
        if (width, height) == (self.width, self.height) {
            return;
        }
        let (ow, oh) = (self.width as usize, self.height as usize);
        let (nw, nh) = (width as usize, height as usize);
        let mut cells = core::mem::take(&mut self.cells);
        if nw == ow {
            cells.resize(nw * nh, Cell::BLANK);
        } else {
            let mut next = vec![Cell::BLANK; nw * nh];
            let cw = ow.min(nw);
            for y in 0..oh.min(nh) {
                next[y * nw..y * nw + cw].copy_from_slice(&cells[y * ow..y * ow + cw]);
            }
            cells = next;
        }
        self.cells = cells;
        self.width = width;
        self.height = height;
        if nw < ow && nw > 0 {
            for y in 0..self.height {
                let i = self.idx(width - 1, y);
                if self.cells[i].glyph.width() == 2 {
                    self.cells[i].glyph = Glyph::SPACE;
                }
            }
        }
    }

    /// Make this buffer an exact copy of `src`, reusing the allocation.
    pub fn copy_from(&mut self, src: &FrameBuffer) {
        if self.cells.len() == src.cells.len() {
            self.cells.copy_from_slice(&src.cells);
        } else {
            self.cells.clear();
            self.cells.extend_from_slice(&src.cells);
        }
        self.width = src.width;
        self.height = src.height;
    }

    /// Reset every cell to [`Cell::BLANK`].
    pub fn clear(&mut self) {
        self.cells.fill(Cell::BLANK);
    }

    /// Set every cell to `cell` (a wide glyph is stored as a space).
    pub fn fill(&mut self, cell: Cell) {
        let cell = narrow_only(cell);
        self.cells.fill(cell);
    }

    /// Fill the part of `rect` inside the buffer with `cell`.
    pub fn fill_rect(&mut self, rect: Rect, cell: Cell) {
        let r = rect.intersect(&self.area());
        let cell = narrow_only(cell);
        for y in r.y..r.y + r.height {
            for x in r.x..r.x + r.width {
                self.set(x as i32, y as i32, cell);
            }
        }
    }

    #[inline]
    fn idx(&self, x: u16, y: u16) -> usize {
        y as usize * self.width as usize + x as usize
    }

    #[inline]
    fn index_of(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            None
        } else {
            Some(y as usize * self.width as usize + x as usize)
        }
    }

    /// The cell at `(x, y)`, or `None` outside the buffer.
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> Option<&Cell> {
        self.index_of(x, y).map(|i| &self.cells[i])
    }

    /// All cells, row-major.
    #[inline]
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// One row of cells.
    pub fn row(&self, y: u16) -> &[Cell] {
        let s = y as usize * self.width as usize;
        &self.cells[s..s + self.width as usize]
    }

    /// Write `cell` at `(x, y)` (clipped). Handles wide glyphs as described
    /// on the type. Returns the number of columns the glyph occupies (0 if
    /// clipped).
    pub fn set(&mut self, x: i32, y: i32, cell: Cell) -> usize {
        let Some(i) = self.index_of(x, y) else { return 0 };
        let mut cell = cell;
        // Fast path: ASCII printable over a narrow, non-continuation cell.
        if cell.glyph.is_ascii_byte() && cell.glyph.as_str().as_bytes()[0] >= 0x20 && cell.glyph.as_str().as_bytes()[0] != 0x7f {
            self.break_wide_at(i, x as u16);
            self.cells[i] = cell;
            return 1;
        }
        let w = if cell.glyph.is_continuation() { 0 } else { cell.glyph.width_checked() };
        if w == 0 {
            cell.glyph = Glyph::SPACE;
        }
        let w = w.max(1);
        if w == 2 && x as u16 + 1 >= self.width {
            cell.glyph = Glyph::SPACE;
            self.break_wide_at(i, x as u16);
            self.cells[i] = cell;
            return 1;
        }
        self.break_wide_at(i, x as u16);
        self.cells[i] = cell;
        if w == 2 {
            self.break_wide_at(i + 1, x as u16 + 1);
            self.cells[i + 1] = Cell { glyph: Glyph::CONTINUATION, ..cell };
        }
        w
    }

    /// Before overwriting cell `i` (column `x`), turn the other half of any
    /// wide glyph it belongs to into a space.
    #[inline]
    fn break_wide_at(&mut self, i: usize, x: u16) {
        let c = self.cells[i];
        if c.glyph.is_continuation() {
            if x > 0 {
                self.cells[i - 1].glyph = Glyph::SPACE;
            }
        } else if x + 1 < self.width && self.cells[i + 1].glyph.is_continuation() {
            self.cells[i + 1].glyph = Glyph::SPACE;
        }
    }

    /// Write a character with colours (clipped). Returns columns used.
    pub fn put_char(&mut self, x: i32, y: i32, c: char, fg: Color, bg: Color) -> usize {
        self.set(x, y, Cell { glyph: Glyph::from_char(c), fg, bg, attrs: Attrs::NONE })
    }

    /// Write a string starting at `(x, y)` on one row, clipped to the buffer.
    /// Wide characters take two columns; zero-width characters are appended
    /// to the previous glyph; control characters are skipped. Returns the
    /// column after the last written glyph (may exceed the width when
    /// clipped).
    pub fn put_str(&mut self, x: i32, y: i32, s: &str, fg: Color, bg: Color, attrs: Attrs) -> i32 {
        let mut cx = x;
        let mut last: Option<i32> = None;
        for c in s.chars() {
            let w = char_width(c);
            if w == 0 {
                if (c as u32) < 0x20 || c == '\u{7f}' {
                    continue;
                }
                if let Some(lx) = last {
                    if let Some(i) = self.index_of(lx, y) {
                        let mut g = self.cells[i].glyph;
                        if g.push_combining(c) {
                            self.cells[i].glyph = g;
                            // Mirror onto a continuation is unnecessary: it
                            // stores no text.
                        }
                    }
                }
                continue;
            }
            if cx >= self.width as i32 {
                // Keep counting columns for the return value only.
                cx += w as i32;
                continue;
            }
            if cx >= 0 && y >= 0 && y < self.height as i32 {
                self.set(cx, y, Cell { glyph: Glyph::from_char(c), fg, bg, attrs });
                last = Some(cx);
            } else if cx == -1 && w == 2 && y >= 0 && y < self.height as i32 {
                // Right half of a wide glyph at column 0: show a space.
                self.set(0, y, Cell { glyph: Glyph::SPACE, fg, bg, attrs });
                last = None;
            } else {
                last = None;
            }
            cx += w as i32;
        }
        cx
    }

    /// Copy `src_rect` of `src` to `(dx, dy)` in this buffer, clipped.
    pub fn blit(&mut self, src: &FrameBuffer, src_rect: Rect, dx: i32, dy: i32) {
        self.blit_with(src, src_rect, dx, dy, |s, _| Some(*s));
    }

    /// Like [`blit`](Self::blit) but skips [`Cell::is_blank`] source cells,
    /// so blank areas of `src` are transparent (layer composition).
    pub fn blit_over(&mut self, src: &FrameBuffer, src_rect: Rect, dx: i32, dy: i32) {
        self.blit_with(src, src_rect, dx, dy, |s, _| if s.is_blank() { None } else { Some(*s) });
    }

    /// General composition: for each source cell in `src_rect`, `f(src, dst)`
    /// returns the cell to write, or `None` to leave the destination as is.
    /// Continuation cells of the source are skipped (their wide glyph writes
    /// both halves).
    pub fn blit_with<F>(&mut self, src: &FrameBuffer, src_rect: Rect, dx: i32, dy: i32, mut f: F)
    where
        F: FnMut(&Cell, &Cell) -> Option<Cell>,
    {
        let r = src_rect.intersect(&src.area());
        for sy in r.y..r.y + r.height {
            let ty = dy + (sy - r.y) as i32;
            if ty < 0 || ty >= self.height as i32 {
                continue;
            }
            for sx in r.x..r.x + r.width {
                let tx = dx + (sx - r.x) as i32;
                if tx < 0 || tx >= self.width as i32 {
                    continue;
                }
                let s = &src.cells[src.idx(sx, sy)];
                if s.glyph.is_continuation() {
                    continue;
                }
                let d = &self.cells[self.idx(tx as u16, ty as u16)];
                if let Some(c) = f(s, d) {
                    self.set(tx, ty, c);
                }
            }
        }
    }

    /// The glyphs as plain text, one line per row (continuations omitted,
    /// so wide glyphs keep their visual width). For tests and snapshots.
    pub fn to_text(&self) -> String {
        let mut s = String::with_capacity((self.width as usize + 1) * self.height as usize);
        for y in 0..self.height {
            for c in self.row(y) {
                s.push_str(c.glyph.as_str());
            }
            s.push('\n');
        }
        s
    }
}

impl Glyph {
    /// Width with control characters reported as 0.
    #[inline]
    fn width_checked(&self) -> usize {
        let c = self.first_char();
        if char_width(c) == 0 && self.as_str().chars().count() == 1 {
            0
        } else {
            self.width()
        }
    }
}

#[inline]
fn narrow_only(mut cell: Cell) -> Cell {
    if cell.glyph.width() != 1 {
        cell.glyph = Glyph::SPACE;
    }
    cell
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(fb: &FrameBuffer) -> String {
        fb.to_text()
    }

    #[test]
    fn clipping() {
        let mut fb = FrameBuffer::new(4, 2);
        assert_eq!(fb.set(-1, 0, Cell::new('x')), 0);
        assert_eq!(fb.set(4, 0, Cell::new('x')), 0);
        assert_eq!(fb.set(0, 2, Cell::new('x')), 0);
        fb.put_str(-2, 0, "abcdef", Color::Default, Color::Default, Attrs::NONE);
        assert_eq!(text(&fb), "cdef\n    \n");
        fb.fill_rect(Rect::new(2, 1, 10, 10), Cell::new('#'));
        assert_eq!(text(&fb), "cdef\n  ##\n");
        assert!(fb.get(4, 0).is_none());
    }

    #[test]
    fn wide_glyphs() {
        let mut fb = FrameBuffer::new(5, 1);
        let end = fb.put_str(0, 0, "中a", Color::Default, Color::Default, Attrs::NONE);
        assert_eq!(end, 3);
        assert!(fb.get(1, 0).unwrap().glyph.is_continuation());
        assert_eq!(text(&fb), "中a  \n");
        // Overwrite the continuation: head becomes a space.
        fb.set(1, 0, Cell::new('x'));
        assert_eq!(text(&fb), " xa  \n");
        // Wide over narrow then overwrite head with narrow.
        fb.put_str(2, 0, "日", Color::Default, Color::Default, Attrs::NONE);
        assert_eq!(text(&fb), " x日 \n");
        fb.set(2, 0, Cell::new('y'));
        assert_eq!(text(&fb), " xy  \n");
        // Wide glyph in the last column does not fit.
        fb.put_str(4, 0, "日", Color::Default, Color::Default, Attrs::NONE);
        assert_eq!(fb.get(4, 0).unwrap().glyph, Glyph::SPACE);
        // Wide glyph overlapping another wide glyph's right half.
        let mut fb = FrameBuffer::new(4, 1);
        fb.put_str(0, 0, "中中", Color::Default, Color::Default, Attrs::NONE);
        fb.put_str(1, 0, "日", Color::Default, Color::Default, Attrs::NONE);
        assert_eq!(text(&fb), " 日 \n");
        assert!(!fb.get(3, 0).unwrap().glyph.is_continuation());
    }

    #[test]
    fn combining_and_controls() {
        let mut fb = FrameBuffer::new(4, 1);
        fb.put_str(0, 0, "e\u{301}\x07b", Color::Default, Color::Default, Attrs::NONE);
        assert_eq!(fb.get(0, 0).unwrap().glyph.as_str(), "e\u{301}");
        assert_eq!(fb.get(1, 0).unwrap().ch(), 'b');
        fb.set(2, 0, Cell::new('\u{1}'));
        assert_eq!(fb.get(2, 0).unwrap().ch(), ' ');
    }

    #[test]
    fn resize_keeps_content() {
        let mut fb = FrameBuffer::new(3, 2);
        fb.put_str(0, 0, "abc", Color::Default, Color::Default, Attrs::NONE);
        fb.put_str(0, 1, "def", Color::Default, Color::Default, Attrs::NONE);
        fb.resize(2, 3);
        assert_eq!(text(&fb), "ab\nde\n  \n");
        fb.resize(4, 1);
        assert_eq!(text(&fb), "ab  \n");
        let mut fb = FrameBuffer::new(4, 1);
        fb.put_str(2, 0, "中", Color::Default, Color::Default, Attrs::NONE);
        fb.resize(3, 1);
        assert_eq!(text(&fb), "   \n");
    }

    #[test]
    fn blit_and_compose() {
        let mut bg = FrameBuffer::new(4, 2);
        bg.fill(Cell::new('.'));
        let mut layer = FrameBuffer::new(3, 1);
        layer.set(1, 0, Cell::new('@'));
        let mut a = bg.clone();
        a.blit(&layer, layer.area(), 1, 1);
        assert_eq!(text(&a), "....\n. @ \n");
        let mut b = bg.clone();
        b.blit_over(&layer, layer.area(), 1, 1);
        assert_eq!(text(&b), "....\n..@.\n");
        let mut c = bg.clone();
        c.blit_over(&layer, layer.area(), -2, 0);
        assert_eq!(text(&c), "....\n....\n");
        c.blit_over(&layer, layer.area(), 2, 1);
        assert_eq!(text(&c), "....\n...@\n");
    }

    #[test]
    fn rect_ops() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 8, 10, 10);
        assert_eq!(a.intersect(&b), Rect::new(5, 8, 5, 2));
        assert!(a.intersect(&Rect::new(20, 20, 1, 1)).is_empty());
        assert!(b.contains(5, 8) && !b.contains(15, 8));
    }
}
