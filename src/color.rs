//! Colours and terminal colour capabilities.

/// A cell colour.
///
/// `Default` means "whatever the terminal's default foreground/background
/// is" (SGR 39 / 49). `Indexed` is a 256-colour palette index (0–15 are the
/// classic ANSI colours). `Rgb` is 24-bit truecolor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Color {
    /// Terminal default colour.
    #[default]
    Default,
    /// 256-colour palette index.
    Indexed(u8),
    /// 24-bit colour.
    Rgb(u8, u8, u8),
}

impl Color {
    /// Shorthand for [`Color::Rgb`].
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color::Rgb(r, g, b)
    }

    /// Approximate RGB value of this colour using the xterm default palette.
    /// Returns `None` for [`Color::Default`].
    pub fn to_rgb(self) -> Option<(u8, u8, u8)> {
        match self {
            Color::Default => None,
            Color::Indexed(i) => Some(ansi256_to_rgb(i)),
            Color::Rgb(r, g, b) => Some((r, g, b)),
        }
    }

    /// Linear blend from `self` (t = 0) to `other` (t = 1) in RGB space.
    ///
    /// If either colour is [`Color::Default`] (no known RGB value) the result
    /// switches from `self` to `other` at `t > 0.5`.
    pub fn blend(self, other: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        match (self.to_rgb(), other.to_rgb()) {
            (Some(a), Some(b)) => {
                let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
                Color::Rgb(l(a.0, b.0), l(a.1, b.1), l(a.2, b.2))
            }
            _ => {
                if t > 0.5 {
                    other
                } else {
                    self
                }
            }
        }
    }
}

/// What colours the output terminal can display.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorMode {
    /// 24-bit colour (`COLORTERM=truecolor`).
    TrueColor,
    /// 256-colour palette.
    Ansi256,
    /// The 16 classic ANSI colours.
    Ansi16,
    /// No colour output at all (e.g. `NO_COLOR`, `TERM=dumb`). Text
    /// attributes such as bold are still emitted.
    NoColor,
}

impl ColorMode {
    /// Map `c` to the closest colour this mode can display.
    ///
    /// Truecolor keeps everything; 256 maps RGB to the 6×6×6 cube or the grey
    /// ramp; 16 maps to the nearest classic colour (xterm palette values);
    /// `NoColor` maps everything to [`Color::Default`].
    pub fn downgrade(self, c: Color) -> Color {
        match (self, c) {
            (_, Color::Default) => Color::Default,
            (ColorMode::TrueColor, c) => c,
            (ColorMode::Ansi256, Color::Rgb(r, g, b)) => Color::Indexed(rgb_to_ansi256(r, g, b)),
            (ColorMode::Ansi256, c) => c,
            (ColorMode::Ansi16, Color::Indexed(i)) if i < 16 => c,
            (ColorMode::Ansi16, Color::Indexed(i)) => {
                let (r, g, b) = ansi256_to_rgb(i);
                Color::Indexed(rgb_to_ansi16(r, g, b))
            }
            (ColorMode::Ansi16, Color::Rgb(r, g, b)) => Color::Indexed(rgb_to_ansi16(r, g, b)),
            (ColorMode::NoColor, _) => Color::Default,
        }
    }

    /// Detect the colour mode from the process environment. See
    /// [`ColorMode::detect_from`] for the rules.
    pub fn detect() -> ColorMode {
        Self::detect_from(|k| std::env::var(k).ok())
    }

    /// Detect the colour mode from an environment lookup function.
    ///
    /// Rules, first match wins:
    /// 1. `NO_COLOR` set and non-empty → `NoColor`
    /// 2. `COLORTERM` is `truecolor` or `24bit` → `TrueColor`
    /// 3. `WT_SESSION` set (Windows Terminal) → `TrueColor`
    /// 4. `TERM` is `dumb` → `NoColor`
    /// 5. `TERM` contains `256color` → `Ansi256`
    /// 6. `TERM` contains `truecolor` or `direct` → `TrueColor`
    /// 7. `TERM` set → `Ansi16`
    /// 8. nothing set → `Ansi16` on Unix, `TrueColor` on Windows (modern
    ///    Windows consoles support VT truecolor).
    pub fn detect_from<F: Fn(&str) -> Option<String>>(lookup: F) -> ColorMode {
        if lookup("NO_COLOR").map_or(false, |v| !v.is_empty()) {
            return ColorMode::NoColor;
        }
        if let Some(ct) = lookup("COLORTERM") {
            let ct = ct.to_ascii_lowercase();
            if ct == "truecolor" || ct == "24bit" {
                return ColorMode::TrueColor;
            }
        }
        if lookup("WT_SESSION").is_some() {
            return ColorMode::TrueColor;
        }
        match lookup("TERM") {
            Some(t) if t == "dumb" => ColorMode::NoColor,
            Some(t) if t.contains("256color") => ColorMode::Ansi256,
            Some(t) if t.contains("truecolor") || t.contains("direct") => ColorMode::TrueColor,
            Some(_) => ColorMode::Ansi16,
            None => {
                if cfg!(windows) {
                    ColorMode::TrueColor
                } else {
                    ColorMode::Ansi16
                }
            }
        }
    }
}

/// xterm default values of the 16 classic colours.
pub const ANSI16_RGB: [(u8, u8, u8); 16] = [
    (0, 0, 0),
    (205, 0, 0),
    (0, 205, 0),
    (205, 205, 0),
    (0, 0, 238),
    (205, 0, 205),
    (0, 205, 205),
    (229, 229, 229),
    (127, 127, 127),
    (255, 0, 0),
    (0, 255, 0),
    (255, 255, 0),
    (92, 92, 255),
    (255, 0, 255),
    (0, 255, 255),
    (255, 255, 255),
];

const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// RGB value of a 256-colour palette index (xterm defaults).
pub fn ansi256_to_rgb(i: u8) -> (u8, u8, u8) {
    match i {
        0..=15 => ANSI16_RGB[i as usize],
        16..=231 => {
            let n = i - 16;
            (CUBE[(n / 36) as usize], CUBE[((n / 6) % 6) as usize], CUBE[(n % 6) as usize])
        }
        _ => {
            let v = 8 + 10 * (i - 232);
            (v, v, v)
        }
    }
}

#[inline]
fn dist2(a: (u8, u8, u8), b: (u8, u8, u8)) -> u32 {
    let d = |x: u8, y: u8| {
        let d = x as i32 - y as i32;
        (d * d) as u32
    };
    d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
}

#[inline]
fn cube_index(v: u8) -> u8 {
    // Nearest of 0,95,135,175,215,255.
    if v < 48 {
        0
    } else if v < 115 {
        1
    } else {
        ((v as u16 - 35) / 40) as u8
    }
}

/// Nearest 256-colour index (cube 16–231 or grey ramp 232–255) for an RGB
/// value. The 16 classic colours are not considered because their actual
/// values vary between terminals.
pub fn rgb_to_ansi256(r: u8, g: u8, b: u8) -> u8 {
    let (ri, gi, bi) = (cube_index(r), cube_index(g), cube_index(b));
    let cube = (CUBE[ri as usize], CUBE[gi as usize], CUBE[bi as usize]);
    let cube_idx = 16 + 36 * ri + 6 * gi + bi;
    let avg = (r as u32 + g as u32 + b as u32) / 3;
    let gi = if avg < 8 {
        0
    } else if avg > 238 {
        23
    } else {
        ((avg - 8 + 5) / 10).min(23) as u8
    };
    let gv = 8 + 10 * gi;
    if dist2((r, g, b), (gv, gv, gv)) < dist2((r, g, b), cube) {
        232 + gi
    } else {
        cube_idx
    }
}

/// Nearest classic ANSI colour index (0–15) for an RGB value, using xterm's
/// default palette values.
pub fn rgb_to_ansi16(r: u8, g: u8, b: u8) -> u8 {
    let mut best = 0u8;
    let mut best_d = u32::MAX;
    for (i, &c) in ANSI16_RGB.iter().enumerate() {
        let d = dist2((r, g, b), c);
        if d < best_d {
            best_d = d;
            best = i as u8;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_roundtrip() {
        for i in 16u8..=255 {
            let (r, g, b) = ansi256_to_rgb(i);
            assert_eq!(rgb_to_ansi256(r, g, b), i, "index {i}");
        }
    }

    #[test]
    fn cube_index_matches_brute_force() {
        for v in 0..=255u8 {
            let brute = (0..6)
                .min_by_key(|&k| (CUBE[k] as i32 - v as i32).abs())
                .unwrap() as u8;
            let d1 = (CUBE[cube_index(v) as usize] as i32 - v as i32).abs();
            let d2 = (CUBE[brute as usize] as i32 - v as i32).abs();
            assert_eq!(d1, d2, "v={v}");
        }
    }

    #[test]
    fn downgrade_modes() {
        let c = Color::Rgb(250, 10, 10);
        assert_eq!(ColorMode::TrueColor.downgrade(c), c);
        assert_eq!(ColorMode::Ansi256.downgrade(c), Color::Indexed(196));
        assert_eq!(ColorMode::Ansi16.downgrade(c), Color::Indexed(9));
        assert_eq!(ColorMode::NoColor.downgrade(c), Color::Default);
        assert_eq!(ColorMode::Ansi16.downgrade(Color::Indexed(4)), Color::Indexed(4));
        assert_eq!(ColorMode::Ansi16.downgrade(Color::Indexed(232)), Color::Indexed(0));
        assert_eq!(ColorMode::Ansi16.downgrade(Color::Default), Color::Default);
        assert_eq!(ColorMode::Ansi256.downgrade(Color::Rgb(128, 128, 128)), Color::Indexed(244));
    }

    #[test]
    fn detect_rules() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
        };
        assert_eq!(ColorMode::detect_from(env(&[("NO_COLOR", "1"), ("COLORTERM", "truecolor")])), ColorMode::NoColor);
        assert_eq!(ColorMode::detect_from(env(&[("NO_COLOR", ""), ("COLORTERM", "truecolor")])), ColorMode::TrueColor);
        assert_eq!(ColorMode::detect_from(env(&[("TERM", "xterm-256color")])), ColorMode::Ansi256);
        assert_eq!(ColorMode::detect_from(env(&[("TERM", "dumb")])), ColorMode::NoColor);
        assert_eq!(ColorMode::detect_from(env(&[("TERM", "vt100")])), ColorMode::Ansi16);
        assert_eq!(ColorMode::detect_from(env(&[("TERM", "xterm-direct")])), ColorMode::TrueColor);
        assert_eq!(ColorMode::detect_from(env(&[("WT_SESSION", "x"), ("TERM", "vt100")])), ColorMode::TrueColor);
    }

    #[test]
    fn blend() {
        assert_eq!(Color::Rgb(0, 0, 0).blend(Color::Rgb(200, 100, 50), 0.5), Color::Rgb(100, 50, 25));
        assert_eq!(Color::Default.blend(Color::Rgb(1, 2, 3), 0.4), Color::Default);
        assert_eq!(Color::Default.blend(Color::Rgb(1, 2, 3), 0.6), Color::Rgb(1, 2, 3));
    }
}
