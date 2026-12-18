//! Display width of characters.
//!
//! A terminal cell holds one *narrow* glyph; East Asian wide/fullwidth
//! characters and most emoji occupy two cells. Combining marks and other
//! zero-width code points occupy none and are attached to the preceding
//! glyph.
//!
//! Without the `unicode-width` feature a small built-in table is used. It
//! covers ASCII, Latin/Greek/Cyrillic combining marks, CJK ideographs,
//! Hangul, kana, fullwidth forms and the main emoji blocks. It is an
//! approximation: rarely used wide ranges and the exact emoji presentation
//! rules are not modelled. Box drawing, block elements and braille
//! (everything the raster module produces) are always width 1. Ambiguous-width
//! characters are treated as narrow. Enable `unicode-width` for exact UAX #11
//! widths.

/// Display width of `c` in terminal cells: 0, 1 or 2. Control characters
/// return 0.
#[inline]
pub fn char_width(c: char) -> usize {
    let cp = c as u32;
    if (0x20..0x7f).contains(&cp) {
        return 1;
    }
    imp(c)
}

#[cfg(feature = "unicode-width")]
fn imp(c: char) -> usize {
    use unicode_width::UnicodeWidthChar;
    if (c as u32) < 0x20 || (0x7f..0xa0).contains(&(c as u32)) {
        return 0;
    }
    c.width().unwrap_or(0)
}

#[cfg(not(feature = "unicode-width"))]
fn imp(c: char) -> usize {
    builtin(c)
}

/// The built-in approximate table (always compiled so it can be compared
/// against `unicode-width` in tests).
#[cfg_attr(feature = "unicode-width", allow(dead_code))]
fn builtin(c: char) -> usize {
    let cp = c as u32;
    if cp < 0x20 || (0x7f..0xa0).contains(&cp) {
        return 0;
    }
    if cp < 0x300 || (0x2500..=0x25FC).contains(&cp) || (0x2800..=0x28FF).contains(&cp) {
        // Latin-1/Latin Extended, box drawing, block elements, most
        // geometric shapes and braille: the raster module's hot path.
        return 1;
    }
    if in_table(cp, ZERO) {
        0
    } else if in_table(cp, WIDE) {
        2
    } else {
        1
    }
}

fn in_table(cp: u32, table: &[(u32, u32)]) -> bool {
    table
        .binary_search_by(|&(lo, hi)| {
            if hi < cp {
                core::cmp::Ordering::Less
            } else if lo > cp {
                core::cmp::Ordering::Greater
            } else {
                core::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

const ZERO: &[(u32, u32)] = &[
    (0x0300, 0x036F),
    (0x0483, 0x0489),
    (0x0591, 0x05BD),
    (0x05BF, 0x05BF),
    (0x05C1, 0x05C2),
    (0x05C4, 0x05C5),
    (0x05C7, 0x05C7),
    (0x0610, 0x061A),
    (0x064B, 0x065F),
    (0x0670, 0x0670),
    (0x06D6, 0x06DC),
    (0x06DF, 0x06E4),
    (0x06E7, 0x06E8),
    (0x06EA, 0x06ED),
    (0x0E31, 0x0E31),
    (0x0E34, 0x0E3A),
    (0x0E47, 0x0E4E),
    (0x1160, 0x11FF),
    (0x1AB0, 0x1AFF),
    (0x1DC0, 0x1DFF),
    (0x200B, 0x200F),
    (0x2028, 0x202E),
    (0x2060, 0x2064),
    (0x20D0, 0x20FF),
    (0x302A, 0x302D),
    (0x3099, 0x309A),
    (0xFE00, 0xFE0F),
    (0xFE20, 0xFE2F),
    (0xFEFF, 0xFEFF),
    (0x1F3FB, 0x1F3FF),
    (0xE0001, 0xE007F),
    (0xE0100, 0xE01EF),
];

const WIDE: &[(u32, u32)] = &[
    (0x1100, 0x115F),
    (0x231A, 0x231B),
    (0x2329, 0x232A),
    (0x23E9, 0x23EC),
    (0x23F0, 0x23F0),
    (0x23F3, 0x23F3),
    (0x25FD, 0x25FE),
    (0x2614, 0x2615),
    (0x2648, 0x2653),
    (0x267F, 0x267F),
    (0x2693, 0x2693),
    (0x26A1, 0x26A1),
    (0x26AA, 0x26AB),
    (0x26BD, 0x26BE),
    (0x26C4, 0x26C5),
    (0x26CE, 0x26CE),
    (0x26D4, 0x26D4),
    (0x26EA, 0x26EA),
    (0x26F2, 0x26F3),
    (0x26F5, 0x26F5),
    (0x26FA, 0x26FA),
    (0x26FD, 0x26FD),
    (0x2705, 0x2705),
    (0x270A, 0x270B),
    (0x2728, 0x2728),
    (0x274C, 0x274C),
    (0x274E, 0x274E),
    (0x2753, 0x2755),
    (0x2757, 0x2757),
    (0x2795, 0x2797),
    (0x27B0, 0x27B0),
    (0x27BF, 0x27BF),
    (0x2B1B, 0x2B1C),
    (0x2B50, 0x2B50),
    (0x2B55, 0x2B55),
    (0x2E80, 0x3029),
    (0x302E, 0x303E),
    (0x3041, 0x3098),
    (0x309B, 0x33FF),
    (0x3400, 0x4DBF),
    (0x4E00, 0x9FFF),
    (0xA000, 0xA4CF),
    (0xA960, 0xA97F),
    (0xAC00, 0xD7A3),
    (0xF900, 0xFAFF),
    (0xFE10, 0xFE19),
    (0xFE30, 0xFE6F),
    (0xFF00, 0xFF60),
    (0xFFE0, 0xFFE6),
    (0x16FE0, 0x16FE4),
    (0x17000, 0x18CFF),
    (0x1B000, 0x1B2FF),
    (0x1F004, 0x1F004),
    (0x1F0CF, 0x1F0CF),
    (0x1F18E, 0x1F18E),
    (0x1F191, 0x1F19A),
    (0x1F200, 0x1F202),
    (0x1F210, 0x1F23B),
    (0x1F240, 0x1F248),
    (0x1F250, 0x1F251),
    (0x1F260, 0x1F265),
    (0x1F300, 0x1F320),
    (0x1F32D, 0x1F335),
    (0x1F337, 0x1F37C),
    (0x1F37E, 0x1F393),
    (0x1F3A0, 0x1F3CA),
    (0x1F3CF, 0x1F3D3),
    (0x1F3E0, 0x1F3F0),
    (0x1F3F4, 0x1F3F4),
    (0x1F3F8, 0x1F3FA),
    (0x1F400, 0x1F43E),
    (0x1F440, 0x1F440),
    (0x1F442, 0x1F4FC),
    (0x1F4FF, 0x1F53D),
    (0x1F54B, 0x1F54E),
    (0x1F550, 0x1F567),
    (0x1F57A, 0x1F57A),
    (0x1F595, 0x1F596),
    (0x1F5A4, 0x1F5A4),
    (0x1F5FB, 0x1F64F),
    (0x1F680, 0x1F6C5),
    (0x1F6CC, 0x1F6CC),
    (0x1F6D0, 0x1F6D2),
    (0x1F6D5, 0x1F6D7),
    (0x1F6DC, 0x1F6DF),
    (0x1F6EB, 0x1F6EC),
    (0x1F6F4, 0x1F6FC),
    (0x1F7E0, 0x1F7EB),
    (0x1F7F0, 0x1F7F0),
    (0x1F90C, 0x1F93A),
    (0x1F93C, 0x1F945),
    (0x1F947, 0x1F9FF),
    (0x1FA70, 0x1FAFF),
    (0x20000, 0x2FFFD),
    (0x30000, 0x3FFFD),
];

/// Display width of a string: the sum of [`char_width`] over its chars.
pub fn str_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basics() {
        assert_eq!(char_width('a'), 1);
        assert_eq!(char_width(' '), 1);
        assert_eq!(char_width('\n'), 0);
        assert_eq!(char_width('\u{1b}'), 0);
        assert_eq!(char_width('\u{301}'), 0);
        assert_eq!(char_width('中'), 2);
        assert_eq!(char_width('한'), 2);
        assert_eq!(char_width('ア'), 2);
        assert_eq!(char_width('Ａ'), 2);
        assert_eq!(char_width('😀'), 2);
        assert_eq!(char_width('é'), 1);
        assert_eq!(str_width("a中b"), 4);
    }

    #[test]
    fn raster_glyphs_are_narrow() {
        for c in ['▀', '▄', '█', '░', '▒', '▓', '─', '│', '┌', '·', '⠀', '⣿', '●'] {
            assert_eq!(char_width(c), 1, "{c:?}");
        }
    }

    #[cfg(feature = "unicode-width")]
    #[test]
    fn builtin_agrees_with_unicode_width_on_main_scripts() {
        let ranges: &[(u32, u32)] = &[
            (0x20, 0x7E),     // ASCII
            (0xA0, 0x2FF),    // Latin-1, Latin Extended
            (0x370, 0x3FF),   // Greek
            (0x400, 0x4FF),   // Cyrillic
            (0x2500, 0x25FC), // box drawing, blocks, shapes
            (0x2800, 0x28FF), // braille
            (0x3041, 0x3096), // hiragana
            (0x30A1, 0x30FA), // katakana
            (0x4E00, 0x9FFF), // CJK
            (0xAC00, 0xD7A3), // Hangul syllables
            (0xFF01, 0xFF60), // fullwidth forms
        ];
        for &(a, b) in ranges {
            for cp in a..=b {
                // U+00AD SOFT HYPHEN: unicode-width says 0, most terminals
                // (glibc wcwidth) draw it in one column; the table says 1.
                if let Some(c) = char::from_u32(cp).filter(|_| cp != 0xAD) {
                    assert_eq!(builtin(c), imp(c), "U+{cp:04X}");
                }
            }
        }
        // Report overall disagreement (informational).
        let mut diff = 0;
        let mut total = 0;
        for cp in 0x20..0x40000u32 {
            if let Some(c) = char::from_u32(cp) {
                total += 1;
                if builtin(c) != imp(c) {
                    diff += 1;
                }
            }
        }
        println!("builtin vs unicode-width: {diff} of {total} code points differ");
    }

    #[test]
    fn tables_sorted() {
        for t in [ZERO, WIDE] {
            for w in t.windows(2) {
                assert!(w[0].1 < w[1].0, "{:x?}", w);
            }
            for &(a, b) in t {
                assert!(a <= b);
            }
        }
    }
}
