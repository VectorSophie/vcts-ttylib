//! Palette quantization with dithering (feature `dither`).
//!
//! Converts the truecolor pixels of a [`PixelCanvas`] to palette indices
//! *before* composition, so terminals limited to 256 or 16 colours show
//! gradients as dither patterns instead of flat bands. Without this, the
//! renderer's [`ColorMode`](crate::ColorMode) downgrade maps each colour to
//! its nearest palette entry independently.

use super::canvas::PixelCanvas;
use crate::color::{ansi256_to_rgb, rgb_to_ansi16, rgb_to_ansi256, Color};

/// Target palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    /// xterm 256-colour cube + grey ramp (indices 16–255).
    Ansi256,
    /// The 16 classic colours (xterm default values).
    Ansi16,
}

impl Palette {
    #[inline]
    fn nearest(self, r: i32, g: i32, b: i32) -> (u8, (u8, u8, u8)) {
        let c = |v: i32| v.clamp(0, 255) as u8;
        let i = match self {
            Palette::Ansi256 => rgb_to_ansi256(c(r), c(g), c(b)),
            Palette::Ansi16 => rgb_to_ansi16(c(r), c(g), c(b)),
        };
        (i, ansi256_to_rgb(i))
    }
}

/// Dithering method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dither {
    /// Nearest colour, no dithering.
    None,
    /// 4×4 Bayer ordered dithering: stable between frames (no crawling
    /// patterns in animation), cheap.
    Ordered,
    /// Floyd–Steinberg error diffusion: best still-image quality, but
    /// patterns shift when the image changes.
    FloydSteinberg,
}

const BAYER4: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Reusable quantizer (keeps its error-diffusion buffer between calls).
#[derive(Debug, Default)]
pub struct Quantizer {
    err: Vec<[i32; 3]>,
}

impl Quantizer {
    /// A new quantizer.
    pub fn new() -> Quantizer {
        Quantizer::default()
    }

    /// Replace every RGB pixel of `canvas` by an indexed colour from
    /// `palette`. Transparent, default and already indexed pixels are left
    /// as they are (and do not receive diffused error).
    pub fn apply(&mut self, canvas: &mut PixelCanvas, palette: Palette, dither: Dither) {
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        // Spread of the ordered threshold per channel: about one palette step.
        let spread = match palette {
            Palette::Ansi256 => 40,
            Palette::Ansi16 => 128,
        };
        if dither == Dither::FloydSteinberg {
            self.err.clear();
            self.err.resize(2 * (w + 2), [0; 3]);
        }
        let px = canvas.pixels_mut();
        for y in 0..h {
            if dither == Dither::FloydSteinberg {
                // Row y uses err[cur], row y+1 accumulates into err[next].
                let (cur, next) = if y % 2 == 0 { (0, w + 2) } else { (w + 2, 0) };
                for e in &mut self.err[next..next + w + 2] {
                    *e = [0; 3];
                }
                let _ = cur;
            }
            for x in 0..w {
                let Some(Color::Rgb(r, g, b)) = px[y * w + x] else { continue };
                let (mut r, mut g, mut b) = (r as i32, g as i32, b as i32);
                match dither {
                    Dither::None => {}
                    Dither::Ordered => {
                        let t = (BAYER4[y % 4][x % 4] * 2 - 15) * spread / 32;
                        r += t;
                        g += t;
                        b += t;
                    }
                    Dither::FloydSteinberg => {
                        let cur = if y % 2 == 0 { 0 } else { w + 2 };
                        let e = self.err[cur + x + 1];
                        r += e[0] / 16;
                        g += e[1] / 16;
                        b += e[2] / 16;
                    }
                }
                let (idx, (qr, qg, qb)) = palette.nearest(r, g, b);
                px[y * w + x] = Some(Color::Indexed(idx));
                if dither == Dither::FloydSteinberg {
                    let (cur, next) = if y % 2 == 0 { (0, w + 2) } else { (w + 2, 0) };
                    let er = [r.clamp(0, 255) - qr as i32, g.clamp(0, 255) - qg as i32, b.clamp(0, 255) - qb as i32];
                    let mut add = |i: usize, k: i32| {
                        for c in 0..3 {
                            self.err[i][c] += er[c] * k;
                        }
                    };
                    add(cur + x + 2, 7);
                    add(next + x, 3);
                    add(next + x + 1, 5);
                    add(next + x + 2, 1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u16) -> PixelCanvas {
        let mut cv = PixelCanvas::new(w, 4);
        for y in 0..4 {
            for x in 0..w as i32 {
                let v = (x * 255 / (w as i32 - 1)) as u8;
                cv.set(x, y, Color::Rgb(v, v, v));
            }
        }
        cv
    }

    fn mean_luma(cv: &PixelCanvas, x0: usize, x1: usize) -> f64 {
        let mut s = 0.0;
        let mut n = 0.0;
        for y in 0..cv.height() as usize {
            for x in x0..x1 {
                if let Some(Color::Indexed(i)) = cv.pixels()[y * cv.width() as usize + x] {
                    let (r, _, _) = ansi256_to_rgb(i);
                    s += r as f64;
                    n += 1.0;
                }
            }
        }
        s / n
    }

    #[test]
    fn all_pixels_indexed_and_transparency_kept() {
        for d in [Dither::None, Dither::Ordered, Dither::FloydSteinberg] {
            let mut cv = gradient(32);
            cv.set_opt(3, 1, None);
            Quantizer::new().apply(&mut cv, Palette::Ansi16, d);
            assert!(cv.get(3, 1).is_none());
            for (i, p) in cv.pixels().iter().enumerate() {
                if i != 32 + 3 {
                    assert!(matches!(p, Some(Color::Indexed(n)) if *n < 16), "{d:?} {p:?}");
                }
            }
        }
    }

    #[test]
    fn dithering_preserves_mean_brightness_better() {
        // A mid-grey band quantized to 16 colours: plain nearest collapses
        // it to one palette grey; dithering keeps the average closer.
        let mut flat = PixelCanvas::new(16, 16);
        flat.fill(Some(Color::Rgb(64, 64, 64)));
        let mut a = flat.clone();
        let mut b = flat.clone();
        let mut c = flat.clone();
        let mut q = Quantizer::new();
        q.apply(&mut a, Palette::Ansi16, Dither::None);
        q.apply(&mut b, Palette::Ansi16, Dither::Ordered);
        q.apply(&mut c, Palette::Ansi16, Dither::FloydSteinberg);
        let err = |cv: &PixelCanvas| (mean_luma(cv, 0, 16) - 64.0).abs();
        assert!(err(&c) < err(&a), "fs {} vs none {}", err(&c), err(&a));
        assert!(err(&b) < err(&a), "ordered {} vs none {}", err(&b), err(&a));
    }
}
