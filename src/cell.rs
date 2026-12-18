//! Cells: one glyph plus colours and text attributes.

use crate::color::Color;
use crate::width::char_width;

/// Maximum UTF-8 bytes of a grapheme cluster stored inline in a [`Glyph`].
pub const GLYPH_CAPACITY: usize = 11;

/// The content of one cell: a single character or a short grapheme cluster
/// (base character plus combining marks / variation selectors), stored
/// inline without heap allocation.
///
/// A glyph can also be a *continuation*: the right half of a wide glyph in
/// the cell to its left. Continuations are never printed.
///
/// Clusters longer than [`GLYPH_CAPACITY`] bytes are replaced by U+FFFD.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Glyph {
    len: u8,
    bytes: [u8; GLYPH_CAPACITY],
}

impl Glyph {
    /// A space.
    pub const SPACE: Glyph = Glyph::from_ascii(b' ');
    /// Right half of a wide glyph.
    pub const CONTINUATION: Glyph = Glyph { len: 0, bytes: [0; GLYPH_CAPACITY] };

    const fn from_ascii(b: u8) -> Glyph {
        let mut bytes = [0; GLYPH_CAPACITY];
        bytes[0] = b;
        Glyph { len: 1, bytes }
    }

    /// Glyph for one character.
    #[inline]
    pub fn from_char(c: char) -> Glyph {
        let mut bytes = [0; GLYPH_CAPACITY];
        let n = c.encode_utf8(&mut bytes).len();
        Glyph { len: n as u8, bytes }
    }

    /// Glyph for a grapheme cluster. The caller decides what a cluster is;
    /// typically a base character followed by zero-width characters.
    /// An empty string yields a space.
    pub fn from_cluster(s: &str) -> Glyph {
        if s.is_empty() {
            return Glyph::SPACE;
        }
        if s.len() > GLYPH_CAPACITY {
            return Glyph::from_char('\u{FFFD}');
        }
        let mut bytes = [0; GLYPH_CAPACITY];
        bytes[..s.len()].copy_from_slice(s.as_bytes());
        Glyph { len: s.len() as u8, bytes }
    }

    /// Append a zero-width character (combining mark, variation selector) to
    /// this glyph. Returns false (and leaves the glyph unchanged) if it does
    /// not fit or the glyph is a continuation.
    pub fn push_combining(&mut self, c: char) -> bool {
        let n = c.len_utf8();
        if self.len == 0 || self.len as usize + n > GLYPH_CAPACITY {
            return false;
        }
        c.encode_utf8(&mut self.bytes[self.len as usize..]);
        self.len += n as u8;
        true
    }

    /// The glyph text. Empty for a continuation.
    #[inline]
    pub fn as_str(&self) -> &str {
        // Only ever filled from valid UTF-8.
        core::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("\u{FFFD}")
    }

    /// First character (space for a continuation).
    pub fn first_char(&self) -> char {
        self.as_str().chars().next().unwrap_or(' ')
    }

    /// True for the right half of a wide glyph.
    #[inline]
    pub fn is_continuation(&self) -> bool {
        self.len == 0
    }

    /// True if this is a single ASCII byte.
    #[inline]
    pub(crate) fn is_ascii_byte(&self) -> bool {
        self.len == 1 && self.bytes[0] < 0x80
    }

    /// Display width: 0 for continuations, otherwise the width of the first
    /// character (zero-width leading characters count as 1); a trailing
    /// emoji presentation selector (U+FE0F) makes it 2.
    pub fn width(&self) -> usize {
        if self.len == 0 {
            return 0;
        }
        if self.is_ascii_byte() {
            return 1;
        }
        let s = self.as_str();
        let w = char_width(s.chars().next().unwrap_or(' ')).max(1);
        if w == 1 && s.ends_with('\u{FE0F}') {
            2
        } else {
            w.min(2)
        }
    }
}

impl Default for Glyph {
    fn default() -> Self {
        Glyph::SPACE
    }
}

impl core::fmt::Debug for Glyph {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.is_continuation() {
            f.write_str("Glyph(<cont>)")
        } else {
            write!(f, "Glyph({:?})", self.as_str())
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
        self.glyph.first_char()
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
        assert_eq!(Glyph::from_char('x').as_str(), "x");
        assert_eq!(Glyph::from_char('中').width(), 2);
        assert_eq!(Glyph::CONTINUATION.width(), 0);
        assert_eq!(Glyph::from_cluster("e\u{301}").width(), 1);
        assert_eq!(Glyph::from_cluster("\u{2764}\u{FE0F}").width(), 2);
        assert_eq!(Glyph::from_cluster("a very long cluster").as_str(), "\u{FFFD}");
        let mut g = Glyph::from_char('e');
        assert!(g.push_combining('\u{301}'));
        assert_eq!(g.as_str(), "e\u{301}");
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
