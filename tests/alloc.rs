//! Allocation counting: steady-state frames must not allocate.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        System.realloc(p, l, n)
    }
}

#[global_allocator]
static A: Counting = Counting;

use vcts_ttylib::output::{CountingWriter, Renderer};
use vcts_ttylib::raster::{compose_halfblock, BrailleCanvas, PixelCanvas};
use vcts_ttylib::{Attrs, Color, ColorMode, FrameBuffer};

fn draw(fb: &mut FrameBuffer, cv: &mut PixelCanvas, br: &mut BrailleCanvas, t: u32) {
    fb.clear();
    cv.clear();
    br.clear();
    for y in 0..cv.height() as i32 {
        for x in 0..cv.width() as i32 {
            if (x + y + t as i32) % 5 != 0 {
                cv.set(x, y, Color::rgb((x as u32 * 3 + t) as u8, y as u8, 90));
            }
        }
    }
    compose_halfblock(cv, fb, 0, 0, Color::Default);
    for i in 0..200 {
        br.plot((i * 7 + t as i32) % 300, (i * 3) % 90, Color::Indexed(33));
    }
    br.compose(fb, 0, 0, Color::Default);
    fb.put_str(1, 0, "frame stats 中文", Color::Indexed(15), Color::Indexed(4), Attrs::BOLD);
}

#[test]
fn steady_state_frames_do_not_allocate() {
    // Single test in this binary so other threads don't disturb the counter.
    let (w, h) = (160u16, 50u16);
    let mut fb = FrameBuffer::new(w, h);
    let mut cv = PixelCanvas::for_halfblock(w, h);
    let mut br = BrailleCanvas::new(w, h);
    for mode in [ColorMode::TrueColor, ColorMode::Ansi256, ColorMode::Ansi16] {
        let mut r = Renderer::new(mode);
        let mut sink = CountingWriter::discarding();
        // Warm-up: first frames size the internal buffer.
        for t in 0..3 {
            draw(&mut fb, &mut cv, &mut br, t);
            r.present(&fb, &mut sink).unwrap();
        }
        let before = ALLOCS.load(Ordering::SeqCst);
        for t in 3..53 {
            draw(&mut fb, &mut cv, &mut br, t % 3);
            r.present(&fb, &mut sink).unwrap();
        }
        let after = ALLOCS.load(Ordering::SeqCst);
        assert_eq!(after - before, 0, "{mode:?}: allocations in 50 steady-state frames");
    }
}
