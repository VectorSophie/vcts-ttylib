//! Depth buffers for 3D renderers (feature `depth`).
//!
//! Convention: larger values are closer (e.g. inverse depth `1/w`). A cleared
//! buffer holds `0.0`, so anything with positive depth passes. This matches
//! renderers that store perspective `1/w` per cell or pixel.

/// Comparison used by [`DepthBuffer::test_and_set`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthTest {
    /// Pass if the new depth is strictly greater (earlier writes win ties).
    Greater,
    /// Pass if the new depth is greater or equal (later writes win ties).
    GreaterEqual,
}

/// A 2D grid of depths.
#[derive(Clone, Debug, PartialEq)]
pub struct DepthBuffer {
    width: u16,
    height: u16,
    test: DepthTest,
    data: Vec<f32>,
}

impl DepthBuffer {
    /// A cleared buffer (all `0.0`).
    pub fn new(width: u16, height: u16, test: DepthTest) -> DepthBuffer {
        DepthBuffer { width, height, test, data: vec![0.0; width as usize * height as usize] }
    }

    /// `(width, height)`.
    pub fn size(&self) -> (u16, u16) {
        (self.width, self.height)
    }

    /// The comparison in use.
    pub fn test(&self) -> DepthTest {
        self.test
    }

    /// Resize and clear, reusing the allocation.
    pub fn resize(&mut self, width: u16, height: u16) {
        self.width = width;
        self.height = height;
        self.data.clear();
        self.data.resize(width as usize * height as usize, 0.0);
    }

    /// Reset every entry to `0.0`.
    pub fn clear(&mut self) {
        self.data.fill(0.0);
    }

    #[inline]
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            None
        } else {
            Some(y as usize * self.width as usize + x as usize)
        }
    }

    /// Depth at `(x, y)`; `0.0` outside.
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> f32 {
        self.index(x, y).map_or(0.0, |i| self.data[i])
    }

    /// Overwrite the depth at `(x, y)` without testing.
    #[inline]
    pub fn set(&mut self, x: i32, y: i32, depth: f32) {
        if let Some(i) = self.index(x, y) {
            self.data[i] = depth;
        }
    }

    /// If `depth` passes the test against the stored value, store it and
    /// return true. Out-of-bounds and NaN depths fail.
    #[inline]
    pub fn test_and_set(&mut self, x: i32, y: i32, depth: f32) -> bool {
        let Some(i) = self.index(x, y) else { return false };
        let pass = match self.test {
            DepthTest::Greater => depth > self.data[i],
            DepthTest::GreaterEqual => depth >= self.data[i],
        };
        if pass {
            self.data[i] = depth;
        }
        pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tie_rules() {
        let mut g = DepthBuffer::new(2, 1, DepthTest::Greater);
        assert!(g.test_and_set(0, 0, 0.5));
        assert!(!g.test_and_set(0, 0, 0.5));
        assert!(!g.test_and_set(0, 0, 0.0) && !g.test_and_set(1, 0, 0.0));
        let mut ge = DepthBuffer::new(2, 1, DepthTest::GreaterEqual);
        assert!(ge.test_and_set(0, 0, 0.5));
        assert!(ge.test_and_set(0, 0, 0.5));
        assert!(!ge.test_and_set(0, 0, 0.4));
        assert!(!ge.test_and_set(5, 0, 9.0));
        assert!(!ge.test_and_set(1, 0, f32::NAN));
        ge.clear();
        assert_eq!(ge.get(0, 0), 0.0);
    }
}
