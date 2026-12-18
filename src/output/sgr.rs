//! Escape sequence encoding into a byte buffer, without `format!`.

use crate::cell::Attrs;
use crate::color::Color;

#[inline]
pub(crate) fn push_num(out: &mut Vec<u8>, n: u32) {
    if n < 10 {
        out.push(b'0' + n as u8);
    } else if n < 100 {
        out.push(b'0' + (n / 10) as u8);
        out.push(b'0' + (n % 10) as u8);
    } else {
        let mut buf = [0u8; 10];
        let mut i = buf.len();
        let mut n = n;
        while n > 0 {
            i -= 1;
            buf[i] = b'0' + (n % 10) as u8;
            n /= 10;
        }
        out.extend_from_slice(&buf[i..]);
    }
}

#[inline]
pub(crate) fn num_len(n: u32) -> usize {
    if n < 10 {
        1
    } else if n < 100 {
        2
    } else if n < 1000 {
        3
    } else if n < 10000 {
        4
    } else {
        5
    }
}

/// Current SGR state of the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pen {
    pub fg: Color,
    pub bg: Color,
    pub attrs: Attrs,
}

impl Pen {
    pub const RESET: Pen = Pen { fg: Color::Default, bg: Color::Default, attrs: Attrs::NONE };
}

const ATTR_ON: [(Attrs, u32); 8] = [
    (Attrs::BOLD, 1),
    (Attrs::DIM, 2),
    (Attrs::ITALIC, 3),
    (Attrs::UNDERLINE, 4),
    (Attrs::BLINK, 5),
    (Attrs::REVERSE, 7),
    (Attrs::HIDDEN, 8),
    (Attrs::STRIKETHROUGH, 9),
];

const ATTR_OFF: [(Attrs, u32); 6] = [
    (Attrs::ITALIC, 23),
    (Attrs::UNDERLINE, 24),
    (Attrs::BLINK, 25),
    (Attrs::REVERSE, 27),
    (Attrs::HIDDEN, 28),
    (Attrs::STRIKETHROUGH, 29),
];

struct Params<'a> {
    out: &'a mut Vec<u8>,
    any: bool,
}

impl Params<'_> {
    #[inline]
    fn sep(&mut self) {
        if self.any {
            self.out.push(b';');
        } else {
            self.out.extend_from_slice(b"\x1b[");
            self.any = true;
        }
    }
    #[inline]
    fn num(&mut self, n: u32) {
        self.sep();
        push_num(self.out, n);
    }
    fn color(&mut self, c: Color, fg: bool) {
        match c {
            Color::Default => self.num(if fg { 39 } else { 49 }),
            Color::Indexed(i) if i < 8 => self.num(i as u32 + if fg { 30 } else { 40 }),
            Color::Indexed(i) if i < 16 => self.num(i as u32 - 8 + if fg { 90 } else { 100 }),
            Color::Indexed(i) => {
                self.num(if fg { 38 } else { 48 });
                self.num(5);
                self.num(i as u32);
            }
            Color::Rgb(r, g, b) => {
                self.num(if fg { 38 } else { 48 });
                self.num(2);
                self.num(r as u32);
                self.num(g as u32);
                self.num(b as u32);
            }
        }
    }
}

/// Emit one SGR sequence moving the terminal from `from` (None = unknown)
/// to `to`. Emits nothing if already equal. Returns true if anything was
/// written.
pub(crate) fn transition(out: &mut Vec<u8>, from: Option<Pen>, to: Pen) -> bool {
    if from == Some(to) {
        return false;
    }
    let mut p = Params { out, any: false };
    let from = match from {
        Some(f) => f,
        None => {
            p.num(0);
            Pen::RESET
        }
    };
    let removed = from.attrs.difference(to.attrs);
    let mut from = from;
    if !removed.is_empty() {
        // Removing everything with non-default colours costs less via reset.
        if to.attrs.is_empty() && removed.bits().count_ones() > 1 {
            p.num(0);
            from = Pen::RESET;
        } else {
            if removed.contains(Attrs::BOLD) || removed.contains(Attrs::DIM) {
                p.num(22);
                // 22 clears both bold and dim.
                from.attrs = from.attrs.difference(Attrs::BOLD | Attrs::DIM);
            }
            for (a, code) in ATTR_OFF {
                if removed.contains(a) {
                    p.num(code);
                    from.attrs = from.attrs.difference(a);
                }
            }
        }
    }
    let added = to.attrs.difference(from.attrs);
    for (a, code) in ATTR_ON {
        if added.contains(a) {
            p.num(code);
        }
    }
    if to.fg != from.fg {
        p.color(to.fg, true);
    }
    if to.bg != from.bg {
        p.color(to.bg, false);
    }
    let any = p.any;
    if any {
        p.out.push(b'm');
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(from: Option<Pen>, to: Pen) -> String {
        let mut v = Vec::new();
        transition(&mut v, from, to);
        String::from_utf8(v).unwrap()
    }

    #[test]
    fn numbers() {
        for n in [0u32, 7, 10, 99, 100, 255, 1000, 65535, 4_000_000] {
            let mut v = Vec::new();
            push_num(&mut v, n);
            assert_eq!(String::from_utf8(v).unwrap(), n.to_string());
            if n < 100_000 {
                assert_eq!(num_len(n), n.to_string().len());
            }
        }
    }

    #[test]
    fn transitions() {
        let red = Pen { fg: Color::Rgb(255, 0, 0), ..Pen::RESET };
        assert_eq!(s(Some(Pen::RESET), Pen::RESET), "");
        assert_eq!(s(None, Pen::RESET), "\x1b[0m");
        assert_eq!(s(Some(Pen::RESET), red), "\x1b[38;2;255;0;0m");
        assert_eq!(s(None, red), "\x1b[0;38;2;255;0;0m");
        let both = Pen { fg: Color::Indexed(1), bg: Color::Indexed(12), attrs: Attrs::NONE };
        assert_eq!(s(Some(Pen::RESET), both), "\x1b[31;104m");
        let idx = Pen { fg: Color::Indexed(200), ..Pen::RESET };
        assert_eq!(s(Some(both), idx), "\x1b[38;5;200;49m");
        let bold = Pen { attrs: Attrs::BOLD | Attrs::DIM, ..Pen::RESET };
        let dim = Pen { attrs: Attrs::DIM, ..Pen::RESET };
        assert_eq!(s(Some(Pen::RESET), bold), "\x1b[1;2m");
        assert_eq!(s(Some(bold), dim), "\x1b[22;2m");
        let ul = Pen { attrs: Attrs::UNDERLINE | Attrs::ITALIC, fg: Color::Indexed(2), bg: Color::Default };
        assert_eq!(s(Some(ul), Pen { fg: Color::Indexed(2), ..Pen::RESET }), "\x1b[0;32m");
        assert_eq!(s(Some(ul), Pen { fg: Color::Indexed(2), attrs: Attrs::ITALIC, ..Pen::RESET }), "\x1b[24m");
    }
}
