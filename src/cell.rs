//! Cells: one glyph plus colours and text attributes.

use crate::color::Color;
use crate::width::char_width;

/// Maximum UTF-8 bytes of combining characters stored after a [`Glyph`]'s
/// base character.
pub const GLYPH_CAPACITY: usize = 7;

/// The content of one cell: a base character plus up to
/// [`GLYPH_CAPACITY`] bytes of zero-width characters (combining marks,
/// variation selectors), stored inline without heap allocation.
///
/// A glyph can also be a *continuation*: the right half of a wide glyph in
/// the cell to its left. Continuations are never printed.
///
/// A cluster whose extra characters do not fit is replaced by U+FFFD.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Glyph {
    // '\0' marks a continuation (NUL is never stored as content).
    ch: char,
    extra_len: u8,
    extra: [u8; GLYPH_CAPACITY],
}

impl Glyph {
    /// A space.
    pub const SPACE: Glyph = Glyph::from_char(' ');
    /// Right half of a wide glyph.
    pub const CONTINUATION: Glyph = Glyph { ch: '\0', extra_len: 0, extra: [0; GLYPH_CAPACITY] };

    /// Glyph for one character. NUL is stored as a space.
    #[inline]
    pub const fn from_char(c: char) -> Glyph {
        let ch = if c == '\0' { ' ' } else { c };
        Glyph { ch, extra_len: 0, extra: [0; GLYPH_CAPACITY] }
    }

    /// Glyph for a grapheme cluster: the first character is the base, the
    /// rest are stored as extra (normally zero-width) characters. The caller
    /// decides what a cluster is. An empty string yields a space.
    pub fn from_cluster(s: &str) -> Glyph {
        let mut it = s.chars();
        let Some(first) = it.next() else { return Glyph::SPACE };
        let mut g = Glyph::from_char(first);
        for c in it {
            if !g.push_combining(c) {
                return Glyph::from_char('\u{FFFD}');
            }
        }
        g
    }

    /// Append a zero-width character (combining mark, variation selector) to
    /// this glyph. Returns false (and leaves the glyph unchanged) if it does
    /// not fit or the glyph is a continuation.
    pub fn push_combining(&mut self, c: char) -> bool {
        let n = c.len_utf8();
        if self.is_continuation() || self.extra_len as usize + n > GLYPH_CAPACITY {
            return false;
        }
        c.encode_utf8(&mut self.extra[self.extra_len as usize..]);
        self.extra_len += n as u8;
        true
    }

    /// The base character (space for a continuation).
    #[inline]
    pub fn base(&self) -> char {
        if self.is_continuation() {
            ' '
        } else {
            self.ch
        }
    }

    /// True if extra characters follow the base character.
    #[inline]
    pub fn has_extra(&self) -> bool {
        self.extra_len != 0
    }

    /// True for the right half of a wide glyph.
    #[inline]
    pub fn is_continuation(&self) -> bool {
        self.ch == '\0'
    }

    /// True if this is a single ASCII character.
    #[inline]
    pub fn is_ascii(&self) -> bool {
        self.extra_len == 0 && (self.ch as u32) < 0x80 && self.ch != '\0'
    }

    /// Append the glyph's UTF-8 bytes to `out` (nothing for a continuation).
    #[inline]
    pub fn push_utf8(&self, out: &mut Vec<u8>) {
        if self.is_continuation() {
            return;
        }
        let mut b = [0u8; 4];
        out.extend_from_slice(self.ch.encode_utf8(&mut b).as_bytes());
        out.extend_from_slice(&self.extra[..self.extra_len as usize]);
    }

    /// Display width: 0 for continuations, otherwise the width of the base
    /// character (at least 1); a trailing emoji presentation selector
    /// (U+FE0F) makes it 2.
    pub fn width(&self) -> usize {
        if self.is_continuation() {
            return 0;
        }
        let w = char_width(self.ch).clamp(1, 2);
        if w == 1 && self.extra[..self.extra_len as usize].ends_with("\u{FE0F}".as_bytes()) {
            2
        } else {
            w
        }
    }
}

impl Default for Glyph {
    fn default() -> Self {
        Glyph::SPACE
    }
}

impl core::fmt::Display for Glyph {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.is_continuation() {
            return Ok(());
        }
        let mut b = [0u8; 4];
        f.write_str(self.ch.encode_utf8(&mut b))?;
        // Extra bytes were written from chars, so they are valid UTF-8.
        f.write_str(core::str::from_utf8(&self.extra[..self.extra_len as usize]).unwrap_or(""))
    }
}

impl core::fmt::Debug for Glyph {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.is_continuation() {
            f.write_str("Glyph(<cont>)")
        } else {
            write!(f, "Glyph({:?})", self.to_string())
        }
    }
}

impl From<char> for Glyph {
    fn from(c: char) -> Self {
        Glyph::from_char(c)
    }
}

/// Text attributes (SGR flags), a small bit set.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Attrs(u16);

impl Attrs {
    /// No attributes.
    pub const NONE: Attrs = Attrs(0);
    /// SGR 1.
    pub const BOLD: Attrs = Attrs(1 << 0);
    /// SGR 2.
    pub const DIM: Attrs = Attrs(1 << 1);
    /// SGR 3.
    pub const ITALIC: Attrs = Attrs(1 << 2);
    /// SGR 4.
    pub const UNDERLINE: Attrs = Attrs(1 << 3);
    /// SGR 5.
    pub const BLINK: Attrs = Attrs(1 << 4);
    /// SGR 7.
    pub const REVERSE: Attrs = Attrs(1 << 5);
    /// SGR 8.
    pub const HIDDEN: Attrs = Attrs(1 << 6);
    /// SGR 9.
    pub const STRIKETHROUGH: Attrs = Attrs(1 << 7);

    /// Raw bits.
    pub const fn bits(self) -> u16 {
        self.0
    }
    /// True if no flag is set.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
    /// True if all flags of `other` are set.
    pub const fn contains(self, other: Attrs) -> bool {
        self.0 & other.0 == other.0
    }
    /// Union.
    pub const fn union(self, other: Attrs) -> Attrs {
        Attrs(self.0 | other.0)
    }
    /// Flags in `self` that are not in `other`.
    pub const fn difference(self, other: Attrs) -> Attrs {
        Attrs(self.0 & !other.0)
    }
    /// Intersection.
    pub const fn intersection(self, other: Attrs) -> Attrs {
        Attrs(self.0 & other.0)
    }
}

impl core::ops::BitOr for Attrs {
    type Output = Attrs;
    fn bitor(self, rhs: Attrs) -> Attrs {
        self.union(rhs)
    }
}

impl core::ops::BitOrAssign for Attrs {
    fn bitor_assign(&mut self, rhs: Attrs) {
        self.0 |= rhs.0;
    }
}

impl core::fmt::Debug for Attrs {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        const NAMES: [&str; 8] = ["BOLD", "DIM", "ITALIC", "UNDERLINE", "BLINK", "REVERSE", "HIDDEN", "STRIKETHROUGH"];
        let mut first = true;
        f.write_str("Attrs(")?;
        for (i, n) in NAMES.iter().enumerate() {
            if self.0 & (1 << i) != 0 {
                if !first {
                    f.write_str("|")?;
                }
                f.write_str(n)?;
                first = false;
            }
        }
        f.write_str(")")
    }
}

/// One terminal cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Cell {
    /// Content.
    pub glyph: Glyph,
    /// Foreground colour.
    pub fg: Color,
    /// Background colour.
    pub bg: Color,
    /// Text attributes.
    pub attrs: Attrs,
}

impl Cell {
    /// A space with default colours and no attributes.
    pub const BLANK: Cell = Cell { glyph: Glyph::SPACE, fg: Color::Default, bg: Color::Default, attrs: Attrs::NONE };

    /// A cell holding `c` with default colours.
    #[inline]
    pub fn new(c: char) -> Cell {
        Cell { glyph: Glyph::from_char(c), ..Cell::BLANK }
    }

    /// Builder: set foreground.
    #[inline]
    pub fn fg(mut self, fg: Color) -> Cell {
        self.fg = fg;
        self
    }

    /// Builder: set background.
    #[inline]
    pub fn bg(mut self, bg: Color) -> Cell {
        self.bg = bg;
        self
    }

    /// Builder: set attributes.
    #[inline]
    pub fn attrs(mut self, attrs: Attrs) -> Cell {
        self.attrs = attrs;
        self
    }

    /// The cell's first character (space for continuations).
    pub fn ch(&self) -> char {
        self.glyph.base()
    }

    /// True for a space with default background and no attributes
    /// (foreground is irrelevant because nothing visible is drawn with it).
    /// Used as the transparent cell by [`crate::FrameBuffer::blit_over`].
    #[inline]
    pub fn is_blank(&self) -> bool {
        self.glyph == Glyph::SPACE && self.bg == Color::Default && self.attrs.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_basics() {
        assert_eq!(Glyph::from_char('x').to_string(), "x");
        assert_eq!(Glyph::from_char('中').width(), 2);
        assert_eq!(Glyph::CONTINUATION.width(), 0);
        assert_eq!(Glyph::from_cluster("e\u{301}").width(), 1);
        assert_eq!(Glyph::from_cluster("\u{2764}\u{FE0F}").width(), 2);
        assert_eq!(Glyph::from_cluster("e\u{301}\u{302}\u{303}\u{304}").to_string(), "\u{FFFD}");
        assert_eq!(Glyph::from_cluster("e\u{301}\u{302}\u{303}").to_string(), "e\u{301}\u{302}\u{303}");
        assert!(Glyph::from_char('a').is_ascii() && !Glyph::CONTINUATION.is_ascii());
        let mut v = Vec::new();
        Glyph::from_cluster("e\u{301}").push_utf8(&mut v);
        assert_eq!(v, "e\u{301}".as_bytes());
        let mut g = Glyph::from_char('e');
        assert!(g.push_combining('\u{301}'));
        assert_eq!(g.to_string(), "e\u{301}");
    }

    #[test]
    fn cell_size_is_small() {
        assert!(core::mem::size_of::<Cell>() <= 24, "{}", core::mem::size_of::<Cell>());
    }

    #[test]
    fn attrs_ops() {
        let a = Attrs::BOLD | Attrs::UNDERLINE;
        assert!(a.contains(Attrs::BOLD));
        assert_eq!(a.difference(Attrs::BOLD), Attrs::UNDERLINE);
        assert_eq!(format!("{a:?}"), "Attrs(BOLD|UNDERLINE)");
    }
}
