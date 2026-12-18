mod common;

use common::{escape, Rng, Vt};
use vcts_ttylib::output::{CountingWriter, Renderer};
use vcts_ttylib::{Attrs, Cell, Color, ColorMode, FrameBuffer, Glyph, Rect};

fn render(r: &mut Renderer, fb: &FrameBuffer) -> Vec<u8> {
    let mut out = Vec::new();
    r.render(fb, &mut out);
    out
}

#[test]
fn idle_frames_emit_nothing() {
    let mut fb = FrameBuffer::new(80, 24);
    fb.put_str(0, 0, "status", Color::Indexed(3), Color::Default, Attrs::NONE);
    let mut r = Renderer::new(ColorMode::TrueColor);
    let mut w = CountingWriter::recording();
    let st = r.present(&fb, &mut w).unwrap();
    assert!(st.full_redraw);
    assert_eq!((w.writes, w.flushes), (1, 1));
    for _ in 0..10 {
        let st = r.present(&fb, &mut w).unwrap();
        assert_eq!(st.bytes, 0);
    }
    assert_eq!((w.writes, w.flushes), (1, 1), "idle frames must not write or flush");
}

#[test]
fn single_cell_change_is_minimal() {
    let mut fb = FrameBuffer::new(10, 3);
    let mut r = Renderer::new(ColorMode::TrueColor);
    render(&mut r, &fb);
    fb.set(5, 1, Cell::new('x'));
    assert_eq!(escape(&render(&mut r, &fb)), "\\e[?2026h\\e[2;6Hx\\e[?2026l");
    let mut r = Renderer::new(ColorMode::TrueColor).with_synchronized_update(false);
    render(&mut r, &FrameBuffer::new(10, 3));
    assert_eq!(escape(&render(&mut r, &fb)), "\\e[2;6Hx");
}

#[test]
fn cursor_movement_choices() {
    let mut fb = FrameBuffer::new(40, 3);
    let mut r = Renderer::new(ColorMode::TrueColor).with_synchronized_update(false);
    render(&mut r, &fb);
    // Adjacent run: one move.
    fb.put_str(0, 0, "abc", Color::Default, Color::Default, Attrs::NONE);
    assert_eq!(escape(&render(&mut r, &fb)), "\\e[Habc");
    // Gap of one unchanged ASCII cell in the same pen: re-printed.
    fb.set(4, 1, Cell::new('p'));
    fb.set(6, 1, Cell::new('q'));
    assert_eq!(escape(&render(&mut r, &fb)), "\\e[2;5Hp q");
    // Gap of 20: CUF.
    fb.set(10, 2, Cell::new('m'));
    fb.set(31, 2, Cell::new('n'));
    assert_eq!(escape(&render(&mut r, &fb)), "\\e[3;11Hm\\e[20Cn");
    // Gap with a coloured cell in between: not re-printed (different pen).
    fb.set(1, 0, Cell::new('B').fg(Color::Indexed(1)));
    render(&mut r, &fb);
    fb.set(0, 0, Cell::new('A'));
    fb.set(2, 0, Cell::new('C'));
    assert_eq!(escape(&render(&mut r, &fb)), "\\e[G\\e[39mA\\e[CC");
}

#[test]
fn resize_and_invalidate_force_full_redraw() {
    let mut fb = FrameBuffer::new(8, 2);
    fb.put_str(0, 0, "hi", Color::Default, Color::Default, Attrs::NONE);
    let mut r = Renderer::new(ColorMode::TrueColor).with_synchronized_update(false);
    let first = render(&mut r, &fb);
    assert_eq!(escape(&first), "\\e[0m\\e[2J\\e[Hhi");
    fb.resize(10, 3);
    let mut out = Vec::new();
    let st = r.render(&fb, &mut out);
    assert!(st.full_redraw);
    assert_eq!(escape(&out), "\\e[0m\\e[2J\\e[Hhi");
    assert_eq!(render(&mut r, &fb).len(), 0);
    r.invalidate();
    let mut out = Vec::new();
    assert!(r.render(&fb, &mut out).full_redraw);
    assert!(escape(&out).contains("\\e[2J"));
}

#[test]
fn colour_state_carries_across_frames_correctly() {
    // Regression for the colour-bleed bug in the original apps: a frame
    // ending with a coloured cell followed by a default-colour cell.
    let mut fb = FrameBuffer::new(4, 1);
    let mut r = Renderer::new(ColorMode::TrueColor).with_synchronized_update(false);
    fb.set(3, 0, Cell::new('R').fg(Color::rgb(255, 0, 0)));
    render(&mut r, &fb);
    fb.set(0, 0, Cell::new('d'));
    assert_eq!(escape(&render(&mut r, &fb)), "\\e[H\\e[39md");
}

#[test]
fn forget_terminal_state_reemits_position_and_pen() {
    let mut fb = FrameBuffer::new(4, 1);
    let mut r = Renderer::new(ColorMode::TrueColor).with_synchronized_update(false);
    render(&mut r, &fb);
    r.forget_terminal_state();
    fb.set(1, 0, Cell::new('z'));
    assert_eq!(escape(&render(&mut r, &fb)), "\\e[1;2H\\e[0mz");
}

#[test]
fn present_writes_once_per_changed_frame() {
    let mut fb = FrameBuffer::new(160, 50);
    let mut r = Renderer::new(ColorMode::TrueColor);
    let mut w = CountingWriter::discarding();
    for f in 0..20u16 {
        fb.fill(Cell::new('.').fg(Color::rgb(f as u8 * 10, 0, 0)));
        r.present(&fb, &mut w).unwrap();
    }
    assert_eq!(w.writes, 20);
    assert_eq!(w.flushes, 20);
}

fn random_cell(rng: &mut Rng) -> Cell {
    const GLYPHS: [&str; 10] = ["a", "Z", " ", "▀", "⣿", "中", "é", "e\u{301}", "한", "#"];
    let colors = |rng: &mut Rng| match rng.below(4) {
        0 => Color::Default,
        1 => Color::Indexed(rng.below(256) as u8),
        _ => Color::Rgb(rng.below(256) as u8, rng.below(256) as u8, rng.below(256) as u8),
    };
    let attrs = match rng.below(6) {
        0 => Attrs::BOLD,
        1 => Attrs::BOLD | Attrs::UNDERLINE,
        2 => Attrs::DIM | Attrs::ITALIC,
        3 => Attrs::REVERSE,
        _ => Attrs::NONE,
    };
    Cell { glyph: Glyph::from_cluster(GLYPHS[rng.below(10) as usize]), fg: colors(rng), bg: colors(rng), attrs }
}

#[test]
fn random_frames_reproduce_exactly_on_a_virtual_terminal() {
    for &mode in &[ColorMode::TrueColor, ColorMode::Ansi256, ColorMode::Ansi16, ColorMode::NoColor] {
        for &(w, h) in &[(1u16, 1u16), (7, 3), (33, 9), (80, 24)] {
            let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (w as u64 * 131 + h as u64));
            let mut fb = FrameBuffer::new(w, h);
            let mut r = Renderer::new(mode);
            let mut vt = Vt::new(w as usize, h as usize);
            for frame in 0..60 {
                // Mutate a random number of cells, sometimes whole rects or text.
                let n = rng.below(1 + (w as u64 * h as u64) / 2);
                for _ in 0..n {
                    let x = rng.below(w as u64) as i32;
                    let y = rng.below(h as u64) as i32;
                    fb.set(x, y, random_cell(&mut rng));
                }
                if frame % 7 == 3 {
                    let c = random_cell(&mut rng);
                    fb.fill_rect(Rect::new(rng.below(w as u64) as u16, rng.below(h as u64) as u16, 5, 2), c);
                }
                if frame % 11 == 5 {
                    fb.put_str(rng.below(w as u64) as i32 - 2, rng.below(h as u64) as i32, "Mix中文text", Color::Indexed(5), Color::Default, Attrs::BOLD);
                }
                if frame == 30 {
                    r.invalidate();
                }
                let mut out = Vec::new();
                r.render(&fb, &mut out);
                vt.feed(&out);
                vt.assert_matches(&fb, mode);
            }
        }
    }
}

#[test]
fn resize_sequence_on_virtual_terminal() {
    let mut rng = Rng(42);
    let mut r = Renderer::new(ColorMode::TrueColor);
    let mut fb = FrameBuffer::new(20, 5);
    for &(w, h) in &[(20u16, 5u16), (30, 8), (10, 2), (10, 2), (25, 6)] {
        fb.resize(w, h);
        let mut vt = Vt::new(w as usize, h as usize); // terminal resized: fresh screen state is unknown,
        for _ in 0..50 {
            let x = rng.below(w as u64) as i32;
            let y = rng.below(h as u64) as i32;
            fb.set(x, y, random_cell(&mut rng));
        }
        let mut out = Vec::new();
        let st = r.render(&fb, &mut out);
        assert!(st.full_redraw || (w, h) == (10, 2));
        if st.full_redraw {
            vt = Vt::new(w as usize, h as usize);
        }
        vt.feed(&out);
        if st.full_redraw {
            vt.assert_matches(&fb, ColorMode::TrueColor);
        }
    }
}
