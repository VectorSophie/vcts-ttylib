//! Scaling raw RGBA/BGRA/RGB images onto a [`PixelCanvas`].

use super::canvas::PixelCanvas;
use crate::color::Color;

/// Byte layout of a source pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    /// 4 bytes: R, G, B, A.
    Rgba8,
    /// 4 bytes: B, G, R, A (Windows capture APIs).
    Bgra8,
    /// 3 bytes: R, G, B (opaque).
    Rgb8,
}

impl PixelFormat {
    /// Bytes per pixel.
    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            PixelFormat::Rgb8 => 3,
            _ => 4,
        }
    }
}

/// A borrowed image.
#[derive(Clone, Copy, Debug)]
pub struct ImageView<'a> {
    data: &'a [u8],
    width: u32,
    height: u32,
    stride: usize,
    format: PixelFormat,
}

impl<'a> ImageView<'a> {
    /// Tightly packed image. Returns `None` if `data` is too short.
    pub fn new(data: &'a [u8], width: u32, height: u32, format: PixelFormat) -> Option<Self> {
        Self::with_stride(data, width, height, width as usize * format.bytes_per_pixel(), format)
    }

    /// Image whose rows are `stride` bytes apart (padding allowed).
    pub fn with_stride(data: &'a [u8], width: u32, height: u32, stride: usize, format: PixelFormat) -> Option<Self> {
        let row = width as usize * format.bytes_per_pixel();
        if stride < row {
            return None;
        }
        let need = if height == 0 { 0 } else { stride * (height as usize - 1) + row };
        if data.len() < need {
            return None;
        }
        Some(ImageView { data, width, height, stride, format })
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// `(r, g, b, a)` at `(x, y)`; caller guarantees bounds.
    #[inline]
    pub fn rgba(&self, x: u32, y: u32) -> (u8, u8, u8, u8) {
        let i = y as usize * self.stride + x as usize * self.format.bytes_per_pixel();
        let d = &self.data[i..];
        match self.format {
            PixelFormat::Rgba8 => (d[0], d[1], d[2], d[3]),
            PixelFormat::Bgra8 => (d[2], d[1], d[0], d[3]),
            PixelFormat::Rgb8 => (d[0], d[1], d[2], 255),
        }
    }
}

/// Resampling filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Nearest neighbour: one source pixel per target pixel. Cheapest.
    Nearest,
    /// Box filter: average of all source pixels covered by the target pixel.
    /// Better for strong downscaling (no aliasing shimmer), slower.
    Box,
}

/// Largest target size `(w, h)` within `max_w × max_h` that keeps the
/// source aspect ratio, for target pixels of aspect `pixel_aspect`
/// (pixel width / pixel height; 1.0 for half-block and braille pixels on a
/// 1:2 font, 0.5 for whole cells). Never returns a zero dimension unless a
/// maximum is zero.
pub fn fit_size(src_w: u32, src_h: u32, max_w: u32, max_h: u32, pixel_aspect: f32) -> (u32, u32) {
    if src_w == 0 || src_h == 0 || max_w == 0 || max_h == 0 {
        return (0, 0);
    }
    // Displayed aspect must equal source aspect: w*pa / h = sw / sh.
    let h_for_w = |w: u32| (w as f64 * pixel_aspect as f64 * src_h as f64 / src_w as f64).round() as u32;
    let h = h_for_w(max_w);
    if h <= max_h {
        return (max_w, h.max(1));
    }
    let w = (max_h as f64 * src_w as f64 / (src_h as f64 * pixel_aspect as f64)).round() as u32;
    (w.clamp(1, max_w), max_h)
}

/// Scale `src` to exactly the canvas's size and write it into `canvas`.
/// Pixels whose (averaged) alpha is below 128 become transparent.
///
/// Source coordinates use exact integer mapping: target pixel `x` samples
/// source column `x * src_w / dst_w` (nearest) or averages columns
/// `[x * src_w / dst_w, (x + 1) * src_w / dst_w)` (box, at least one).
pub fn scale_into(src: &ImageView<'_>, canvas: &mut PixelCanvas, filter: Filter) {
    let (dw, dh) = (canvas.width() as u32, canvas.height() as u32);
    if dw == 0 || dh == 0 {
        return;
    }
    if src.width == 0 || src.height == 0 {
        canvas.clear();
        return;
    }
    let (sw, sh) = (src.width as u64, src.height as u64);
    // Exact floor(x * sw / dw) via a rounded-up 32.32 fixed-point step: the
    // overshoot stays below 1/dw for x, dw < 2^16, so the floor never
    // crosses to the next integer, and no division happens per pixel.
    let step_x = ((sw << 32) + dw as u64 - 1) / dw as u64;
    let px = canvas.pixels_mut();
    for y in 0..dh {
        let y0 = (y as u64 * sh / dh as u64) as u32;
        let y1 = (((y as u64 + 1) * sh / dh as u64) as u32).max(y0 + 1);
        let row = &mut px[y as usize * dw as usize..(y as usize + 1) * dw as usize];
        for (x, out) in row.iter_mut().enumerate() {
            let x0 = ((x as u64 * step_x) >> 32) as u32;
            let (r, g, b, a) = match filter {
                Filter::Nearest => src.rgba(x0, y0),
                Filter::Box => {
                    let x1 = ((((x as u64 + 1) * step_x) >> 32) as u32).max(x0 + 1).min(src.width);
                    let (mut sr, mut sg, mut sb, mut sa, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
                    for yy in y0..y1 {
                        for xx in x0..x1 {
                            let (r, g, b, a) = src.rgba(xx, yy);
                            // Alpha-weighted colour so transparent pixels do
                            // not darken edges.
                            sr += r as u64 * a as u64;
                            sg += g as u64 * a as u64;
                            sb += b as u64 * a as u64;
                            sa += a as u64;
                            n += 1;
                        }
                    }
                    match (sr.checked_div(sa), sg.checked_div(sa), sb.checked_div(sa)) {
                        (Some(r), Some(g), Some(b)) => (r as u8, g as u8, b as u8, (sa / n) as u8),
                        _ => (0, 0, 0, 0),
                    }
                }
            };
            *out = if a >= 128 { Some(Color::Rgb(r, g, b)) } else { None };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit() {
        // 16:9 into an 80×48 half-block pixel area.
        assert_eq!(fit_size(1920, 1080, 80, 48, 1.0), (80, 45));
        // Tall image limited by height.
        assert_eq!(fit_size(100, 400, 80, 48, 1.0), (12, 48));
        // Whole cells (aspect 0.5): 80 cols of a square image → 40 rows.
        assert_eq!(fit_size(10, 10, 80, 100, 0.5), (80, 40));
        assert_eq!(fit_size(0, 10, 80, 100, 1.0), (0, 0));
    }

    #[test]
    fn view_validation() {
        assert!(ImageView::new(&[0; 11], 2, 2, PixelFormat::Rgb8).is_none());
        assert!(ImageView::new(&[0; 12], 2, 2, PixelFormat::Rgb8).is_some());
        assert!(ImageView::with_stride(&[0; 14], 2, 2, 8, PixelFormat::Rgb8).is_some());
        assert!(ImageView::with_stride(&[0; 14], 2, 2, 5, PixelFormat::Rgb8).is_none());
    }

    #[test]
    fn bgra_nearest_downscale() {
        // 4×2 BGRA: left half blue, right half red; second row same.
        let mut d = Vec::new();
        for _ in 0..2 {
            for x in 0..4 {
                if x < 2 {
                    d.extend_from_slice(&[255, 0, 0, 255]);
                } else {
                    d.extend_from_slice(&[0, 0, 255, 255]);
                }
            }
        }
        let img = ImageView::new(&d, 4, 2, PixelFormat::Bgra8).unwrap();
        let mut cv = PixelCanvas::new(2, 1);
        scale_into(&img, &mut cv, Filter::Nearest);
        assert_eq!(cv.get(0, 0), Some(Color::Rgb(0, 0, 255)));
        assert_eq!(cv.get(1, 0), Some(Color::Rgb(255, 0, 0)));
        scale_into(&img, &mut cv, Filter::Box);
        assert_eq!(cv.get(0, 0), Some(Color::Rgb(0, 0, 255)));
        let mut one = PixelCanvas::new(1, 1);
        scale_into(&img, &mut one, Filter::Box);
        assert_eq!(one.get(0, 0), Some(Color::Rgb(127, 0, 127)));
    }

    #[test]
    fn fixed_point_mapping_is_exact() {
        for (sw, dw) in [(1920u64, 80u64), (1920, 240), (7, 3), (3, 7), (65535, 65535), (100, 1), (1, 100), (1366, 239)] {
            let step = ((sw << 32) + dw - 1) / dw;
            for x in 0..dw {
                assert_eq!((x * step) >> 32, x * sw / dw, "sw={sw} dw={dw} x={x}");
            }
        }
    }

    #[test]
    fn alpha_threshold_and_upscale() {
        let d = [10, 20, 30, 255, 0, 0, 0, 0];
        let img = ImageView::new(&d, 2, 1, PixelFormat::Rgba8).unwrap();
        let mut cv = PixelCanvas::new(4, 2);
        scale_into(&img, &mut cv, Filter::Box);
        assert_eq!(cv.get(1, 1), Some(Color::Rgb(10, 20, 30)));
        assert_eq!(cv.get(2, 0), None);
    }
}
