/// Call `plot(x, y)` for every point of the line from `(x0, y0)` to
/// `(x1, y1)` inclusive (Bresenham). Works in any pixel space: cells,
/// half-block pixels or braille dots.
pub fn line_points<F: FnMut(i32, i32)>(mut x0: i32, mut y0: i32, x1: i32, y1: i32, mut plot: F) {
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        plot(x0, y0);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints_and_count() {
        let mut v = Vec::new();
        line_points(0, 0, 5, 2, |x, y| v.push((x, y)));
        assert_eq!(v.first(), Some(&(0, 0)));
        assert_eq!(v.last(), Some(&(5, 2)));
        assert_eq!(v.len(), 6);
        let mut n = 0;
        line_points(3, 3, 3, 3, |_, _| n += 1);
        assert_eq!(n, 1);
    }
}
