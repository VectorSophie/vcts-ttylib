use crate::color::Color;

/// A grid of optional colours. `None` is transparent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PixelCanvas {
    width: u16,
    height: u16,
    px: Vec<Option<Color>>,
}

impl PixelCanvas {
    /// A fully transparent canvas.
    pub fn new(width: u16, height: u16) -> PixelCanvas {
        PixelCanvas { width, height, px: vec![None; width as usize * height as usize] }
    }

    /// A canvas sized to cover `cols × rows` cells with half-blocks
    /// (`cols × 2·rows` pixels).
    pub fn for_halfblock(cols: u16, rows: u16) -> PixelCanvas {
        PixelCanvas::new(cols, rows.saturating_mul(2))
    }

    /// Width in pixels.
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u16 {
        self.height
    }

    /// Resize and clear, reusing the allocation.
    pub fn resize(&mut self, width: u16, height: u16) {
        self.width = width;
        self.height = height;
        self.px.clear();
        self.px.resize(width as usize * height as usize, None);
    }

    /// Make every pixel transparent.
    pub fn clear(&mut self) {
        self.px.fill(None);
    }

    /// Fill with one colour (or transparency).
    pub fn fill(&mut self, c: Option<Color>) {
        self.px.fill(c);
    }

    #[inline]
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            None
        } else {
            Some(y as usize * self.width as usize + x as usize)
        }
    }

    /// Set a pixel (clipped).
    #[inline]
    pub fn set(&mut self, x: i32, y: i32, c: Color) {
        if let Some(i) = self.index(x, y) {
            self.px[i] = Some(c);
        }
    }

    /// Set or clear a pixel (clipped).
    #[inline]
    pub fn set_opt(&mut self, x: i32, y: i32, c: Option<Color>) {
        if let Some(i) = self.index(x, y) {
            self.px[i] = c;
        }
    }

    /// Pixel value; `None` if transparent or outside.
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> Option<Color> {
        self.index(x, y).and_then(|i| self.px[i])
    }

    /// Alpha-blend `c` over the existing pixel (`alpha` 0 = keep, 255 =
    /// replace). Over a transparent pixel the colour is set as is when
    /// `alpha >= 128`, otherwise left transparent.
    pub fn blend(&mut self, x: i32, y: i32, c: Color, alpha: u8) {
        if let Some(i) = self.index(x, y) {
            self.px[i] = match self.px[i] {
                Some(under) => Some(under.blend(c, alpha as f32 / 255.0)),
                None if alpha >= 128 => Some(c),
                None => None,
            };
        }
    }

    /// Draw `src` over this canvas at `(dx, dy)`; transparent source pixels
    /// are skipped.
    pub fn draw_over(&mut self, src: &PixelCanvas, dx: i32, dy: i32) {
        for sy in 0..src.height as i32 {
            for sx in 0..src.width as i32 {
                if let Some(c) = src.px[sy as usize * src.width as usize + sx as usize] {
                    self.set(dx + sx, dy + sy, c);
                }
            }
        }
    }

    /// Raw pixels, row-major.
    pub fn pixels(&self) -> &[Option<Color>] {
        &self.px
    }

    /// Raw pixels, row-major, mutable.
    pub fn pixels_mut(&mut self) -> &mut [Option<Color>] {
        &mut self.px
    }
}
