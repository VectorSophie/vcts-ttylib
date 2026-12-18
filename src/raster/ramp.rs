/// Ten-step ASCII brightness ramp, dark to bright.
pub const ASCII_RAMP: &[char] = &[' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];
/// Six-step block/shade ramp, dark to bright.
pub const BLOCK_RAMP: &[char] = &[' ', '\u{00B7}', '\u{2591}', '\u{2592}', '\u{2593}', '\u{2588}'];

/// Pick the ramp character for `brightness` in `[0, 1]` (clamped; NaN is
/// treated as 0). `ramp` must not be empty.
#[inline]
pub fn ramp_char(brightness: f32, ramp: &[char]) -> char {
    let b = if brightness.is_nan() { 0.0 } else { brightness.clamp(0.0, 1.0) };
    let i = (b * (ramp.len() - 1) as f32) as usize;
    ramp[i.min(ramp.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ends_and_clamp() {
        assert_eq!(ramp_char(0.0, ASCII_RAMP), ' ');
        assert_eq!(ramp_char(1.0, ASCII_RAMP), '@');
        assert_eq!(ramp_char(7.0, BLOCK_RAMP), '\u{2588}');
        assert_eq!(ramp_char(-1.0, BLOCK_RAMP), ' ');
        assert_eq!(ramp_char(f32::NAN, BLOCK_RAMP), ' ');
        assert_eq!(ramp_char(0.5, ASCII_RAMP), '=');
    }
}
