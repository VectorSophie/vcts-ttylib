//! Test support: a minimal VT emulator that applies the renderer's output
//! to a virtual screen, and fixture helpers.
#![allow(dead_code)]

use vcts_ttylib::{width::char_width, Attrs, Color, ColorMode, FrameBuffer};

#[derive(Clone, Debug, PartialEq)]
pub struct VCell {
    pub text: String,
    pub fg: Color,
    pub bg: Color,
    pub attrs: Attrs,
}

impl VCell {
    fn blank(bg: Color) -> VCell {
        VCell { text: " ".into(), fg: Color::Default, bg, attrs: Attrs::NONE }
    }
}

/// Supports exactly what the renderer emits: printable UTF-8, SGR, CUP,
/// CHA, CUF, ED 2, DEC private modes (ignored). Panics on anything else so
/// tests catch unexpected output.
pub struct Vt {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<VCell>,
    pub x: usize,
    pub y: usize,
    pending_wrap: bool,
    fg: Color,
    bg: Color,
    attrs: Attrs,
    pub writes_outside: usize,
}

impl Vt {
    pub fn new(w: usize, h: usize) -> Vt {
        Vt {
            w,
            h,
            cells: vec![VCell::blank(Color::Default); w * h],
            x: 0,
            y: 0,
            pending_wrap: false,
            fg: Color::Default,
            bg: Color::Default,
            attrs: Attrs::NONE,
            writes_outside: 0,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        let s = std::str::from_utf8(bytes).expect("renderer output must be UTF-8");
        let mut it = s.chars().peekable();
        while let Some(c) = it.next() {
            if c == '\x1b' {
                assert_eq!(it.next(), Some('['), "only CSI supported");
                let mut private = false;
                if it.peek() == Some(&'?') {
                    private = true;
                    it.next();
                }
                let mut params = String::new();
                let fin = loop {
                    let c = it.next().expect("unterminated CSI");
                    if c.is_ascii_digit() || c == ';' {
                        params.push(c);
                    } else {
                        break c;
                    }
                };
                let nums: Vec<u32> = if params.is_empty() { vec![] } else { params.split(';').map(|p| p.parse().unwrap_or(0)).collect() };
                if private {
                    assert!(fin == 'h' || fin == 'l');
                    continue;
                }
                self.csi(fin, &nums);
            } else {
                self.print(c);
            }
        }
    }

    fn csi(&mut self, fin: char, n: &[u32]) {
        let arg = |i: usize, d: u32| n.get(i).copied().filter(|&v| v != 0).unwrap_or(d) as usize;
        self.pending_wrap = false;
        match fin {
            'H' => {
                self.y = (arg(0, 1) - 1).min(self.h - 1);
                self.x = (arg(1, 1) - 1).min(self.w - 1);
            }
            'G' => self.x = (arg(0, 1) - 1).min(self.w - 1),
            'C' => self.x = (self.x + arg(0, 1)).min(self.w - 1),
            'J' => {
                assert_eq!(n, &[2]);
                let bg = self.bg;
                for c in &mut self.cells {
                    *c = VCell::blank(bg);
                }
            }
            'm' => self.sgr(n),
            other => panic!("unexpected CSI final {other:?}"),
        }
    }

    fn sgr(&mut self, n: &[u32]) {
        if n.is_empty() {
            self.reset();
            return;
        }
        let mut i = 0;
        while i < n.len() {
            let p = n[i];
            match p {
                0 => self.reset(),
                1 => self.attrs |= Attrs::BOLD,
                2 => self.attrs |= Attrs::DIM,
                3 => self.attrs |= Attrs::ITALIC,
                4 => self.attrs |= Attrs::UNDERLINE,
                5 => self.attrs |= Attrs::BLINK,
                7 => self.attrs |= Attrs::REVERSE,
                8 => self.attrs |= Attrs::HIDDEN,
                9 => self.attrs |= Attrs::STRIKETHROUGH,
                22 => self.attrs = self.attrs.difference(Attrs::BOLD | Attrs::DIM),
                23 => self.attrs = self.attrs.difference(Attrs::ITALIC),
                24 => self.attrs = self.attrs.difference(Attrs::UNDERLINE),
                25 => self.attrs = self.attrs.difference(Attrs::BLINK),
                27 => self.attrs = self.attrs.difference(Attrs::REVERSE),
                28 => self.attrs = self.attrs.difference(Attrs::HIDDEN),
                29 => self.attrs = self.attrs.difference(Attrs::STRIKETHROUGH),
                30..=37 => self.fg = Color::Indexed((p - 30) as u8),
                40..=47 => self.bg = Color::Indexed((p - 40) as u8),
                90..=97 => self.fg = Color::Indexed((p - 90 + 8) as u8),
                100..=107 => self.bg = Color::Indexed((p - 100 + 8) as u8),
                39 => self.fg = Color::Default,
                49 => self.bg = Color::Default,
                38 | 48 => {
                    let c = match n[i + 1] {
                        5 => {
                            i += 2;
                            Color::Indexed(n[i] as u8)
                        }
                        2 => {
                            let c = Color::Rgb(n[i + 2] as u8, n[i + 3] as u8, n[i + 4] as u8);
                            i += 4;
                            c
                        }
                        k => panic!("bad extended colour {k}"),
                    };
                    if p == 38 {
                        self.fg = c
                    } else {
                        self.bg = c
                    }
                }
                other => panic!("unexpected SGR {other}"),
            }
            i += 1;
        }
    }

    fn reset(&mut self) {
        self.fg = Color::Default;
        self.bg = Color::Default;
        self.attrs = Attrs::NONE;
    }

    fn print(&mut self, c: char) {
        let w = char_width(c);
        if w == 0 {
            // Combining: attach to the previous cell.
            let px = if self.pending_wrap { self.x } else { self.x.saturating_sub(1) };
            self.cells[self.y * self.w + px].text.push(c);
            return;
        }
        if self.pending_wrap {
            self.writes_outside += 1; // renderer must never rely on autowrap
            self.pending_wrap = false;
            self.x = 0;
            self.y = (self.y + 1).min(self.h - 1);
        }
        let i = self.y * self.w + self.x;
        self.cells[i] = VCell { text: c.to_string(), fg: self.fg, bg: self.bg, attrs: self.attrs };
        if w == 2 && self.x + 1 < self.w {
            self.cells[i + 1] = VCell { text: String::new(), fg: self.fg, bg: self.bg, attrs: self.attrs };
        }
        let nx = self.x + w;
        if nx >= self.w {
            self.x = self.w - 1;
            self.pending_wrap = true;
        } else {
            self.x = nx;
        }
    }

    /// Assert the virtual screen shows `fb` (colours downgraded by `mode`).
    pub fn assert_matches(&self, fb: &FrameBuffer, mode: ColorMode) {
        assert_eq!((self.w, self.h), (fb.width() as usize, fb.height() as usize));
        assert_eq!(self.writes_outside, 0, "renderer relied on autowrap");
        for y in 0..self.h {
            for x in 0..self.w {
                let c = fb.get(x as i32, y as i32).unwrap();
                let v = &self.cells[y * self.w + x];
                let want_text = c.glyph.to_string();
                let want_text = want_text.as_str();
                assert_eq!(v.text, want_text, "text at ({x},{y})");
                // Blank cells after ED inherit nothing but bg; fg of a space
                // is invisible, so only compare fg where a glyph is drawn.
                if want_text != " " {
                    assert_eq!(v.fg, mode.downgrade(c.fg), "fg at ({x},{y}) {want_text:?}");
                    assert_eq!(v.attrs, c.attrs, "attrs at ({x},{y})");
                }
                assert_eq!(v.bg, mode.downgrade(c.bg), "bg at ({x},{y})");
            }
        }
    }
}

/// Render bytes as readable text: ESC → `\e`, other controls as `\xNN`.
pub fn escape(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\x1b' => o.push_str("\\e"),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\x{:02x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

/// Compare against `tests/fixtures/<name>`; with `UPDATE_GOLDEN=1` write it.
pub fn golden(name: &str, actual: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing fixture {name}; run with UPDATE_GOLDEN=1"));
    assert_eq!(actual, expected, "golden mismatch for {name}");
}

/// Small deterministic PRNG (xorshift64*).
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}
