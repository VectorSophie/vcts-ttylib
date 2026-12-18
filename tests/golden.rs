//! Deterministic frames → expected ANSI bytes and text, stored under
//! tests/fixtures. Regenerate deliberately with `UPDATE_GOLDEN=1`.
mod common;

use common::{escape, golden, Vt};
use vcts_ttylib::output::Renderer;
use vcts_ttylib::raster::{compose_halfblock, line_points, ramp_char, BrailleCanvas, PixelCanvas, ASCII_RAMP};
use vcts_ttylib::{Attrs, Cell, Color, ColorMode, FrameBuffer, Rect};

/// A small status-panel style scene with text, colours, attributes, wide
/// glyphs and a filled box.
fn ui_scene() -> FrameBuffer {
    let mut fb = FrameBuffer::new(24, 6);
    fb.fill_rect(Rect::new(0, 0, 24, 1), Cell::new(' ').bg(Color::rgb(30, 30, 60)));
    fb.put_str(1, 0, "solaris", Color::rgb(230, 210, 90), Color::rgb(30, 30, 60), Attrs::BOLD);
    fb.put_str(1, 2, "Earth  1.000 AU", Color::Indexed(7), Color::Default, Attrs::NONE);
    fb.put_str(1, 3, "목성 Jupiter", Color::Indexed(214), Color::Default, Attrs::UNDERLINE);
    fb.put_str(1, 5, "q quit", Color::Indexed(8), Color::Default, Attrs::DIM);
    fb
}

/// Shaded sphere on a half-block canvas (like a body in solaris).
fn sphere_scene() -> FrameBuffer {
    let (w, h) = (16u16, 8u16);
    let mut cv = PixelCanvas::for_halfblock(w, h);
    let (cx, cy, r) = (7.5f32, 7.5f32, 6.5f32);
    for y in 0..cv.height() as i32 {
        for x in 0..cv.width() as i32 {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            let d2 = dx * dx + dy * dy;
            if d2 <= r * r {
                let nz = (1.0 - d2 / (r * r)).sqrt();
                let l = (0.2 + 0.8 * (nz * 0.8 - dx / r * 0.4 - dy / r * 0.3).max(0.0)).min(1.0);
                cv.set(x, y, Color::rgb((60.0 * l) as u8 + 20, (120.0 * l) as u8 + 20, (220.0 * l) as u8 + 20));
            }
        }
    }
    let mut fb = FrameBuffer::new(w, h);
    compose_halfblock(&cv, &mut fb, 0, 0, Color::Default);
    fb
}

/// Braille ellipse orbit plus an ASCII ramp row.
fn braille_scene() -> FrameBuffer {
    let mut fb = FrameBuffer::new(20, 6);
    let mut b = BrailleCanvas::new(20, 5);
    let (dw, dh) = b.dots();
    let mut prev: Option<(i32, i32)> = None;
    for i in 0..=48 {
        let t = i as f32 / 48.0 * std::f32::consts::TAU;
        let x = (dw as f32 / 2.0 + t.cos() * (dw as f32 / 2.0 - 2.0)).round() as i32;
        let y = (dh as f32 / 2.0 + t.sin() * (dh as f32 / 2.0 - 2.0)).round() as i32;
        if let Some((px, py)) = prev {
            line_points(px, py, x, y, |x, y| b.plot(x, y, Color::Indexed(33)));
        }
        prev = Some((x, y));
    }
    b.compose(&mut fb, 0, 0, Color::Default);
    for x in 0..20 {
        fb.set(x, 5, Cell::new(ramp_char(x as f32 / 19.0, ASCII_RAMP)).fg(Color::Indexed(250)));
    }
    fb
}

fn check(name: &str, fb: &FrameBuffer) {
    golden(&format!("{name}.txt"), &fb.to_text());
    for (mode, tag) in [(ColorMode::TrueColor, "truecolor"), (ColorMode::Ansi256, "256"), (ColorMode::Ansi16, "16"), (ColorMode::NoColor, "nocolor")] {
        let mut r = Renderer::new(mode);
        let mut out = Vec::new();
        r.render(fb, &mut out);
        // The bytes must reproduce the frame...
        let mut vt = Vt::new(fb.width() as usize, fb.height() as usize);
        vt.feed(&out);
        vt.assert_matches(fb, mode);
        // ...and stay byte-identical across versions unless deliberately changed.
        golden(&format!("{name}.{tag}.ansi"), &escape(&out));
    }
}

#[test]
fn golden_ui() {
    check("ui", &ui_scene());
}

#[test]
fn golden_sphere() {
    check("sphere", &sphere_scene());
}

#[test]
fn golden_braille() {
    check("braille", &braille_scene());
}

#[test]
fn golden_diff_after_change() {
    let mut fb = ui_scene();
    let mut r = Renderer::new(ColorMode::TrueColor);
    let mut out = Vec::new();
    r.render(&fb, &mut out);
    let mut vt = Vt::new(24, 6);
    vt.feed(&out);
    out.clear();
    fb.put_str(8, 2, "0.999", Color::Indexed(7), Color::Default, Attrs::NONE);
    fb.put_str(1, 3, "Saturn     ", Color::Indexed(214), Color::Default, Attrs::UNDERLINE);
    let st = r.render(&fb, &mut out);
    vt.feed(&out);
    vt.assert_matches(&fb, ColorMode::TrueColor);
    golden("ui.diff.ansi", &format!("{}\ncells={} moves={} sgr={} bytes={}\n", escape(&out), st.cells_written, st.cursor_moves, st.sgr_changes, st.bytes));
}
