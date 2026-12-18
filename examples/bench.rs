//! Headless benchmark: frame generation and output cost of the renderer.
//!
//! cargo run --release --example bench
//!
//! Reports per scenario and terminal size: draw time (building the frame),
//! output time (diff + encoding), bytes, write calls and heap allocations
//! per frame. Output goes to an in-memory counting writer, so terminal
//! speed is not measured.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use vcts_ttylib::output::{CountingWriter, Renderer};
use vcts_ttylib::raster::image::{scale_into, Filter, ImageView, PixelFormat};
use vcts_ttylib::raster::{compose_halfblock, BrailleCanvas, PixelCanvas};
use vcts_ttylib::{Attrs, Color, ColorMode, FrameBuffer};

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

#[derive(Clone, Copy, PartialEq)]
enum Scene {
    Idle,
    FullHalfblock,
    Sparse,
    Text,
    Image,
}

impl Scene {
    fn name(self) -> &'static str {
        match self {
            Scene::Idle => "idle (unchanged)",
            Scene::FullHalfblock => "full half-block",
            Scene::Sparse => "sparse braille",
            Scene::Text => "text panel",
            Scene::Image => "image 1920x1080",
        }
    }
}

struct State {
    fb: FrameBuffer,
    cv: PixelCanvas,
    br: BrailleCanvas,
    img: Vec<u8>,
}

fn draw(s: &mut State, scene: Scene, t: u32) {
    let h = s.fb.height();
    match scene {
        Scene::Idle => {
            if t == 0 {
                s.fb.clear();
                s.fb.put_str(0, 0, "idle", Color::Indexed(7), Color::Default, Attrs::NONE);
            }
        }
        Scene::FullHalfblock => {
            s.cv.clear();
            for y in 0..s.cv.height() as i32 {
                for x in 0..s.cv.width() as i32 {
                    let v = (x as u32 * 2 + y as u32 * 3 + t * 5) as u8;
                    s.cv.set(x, y, Color::rgb(v, v.wrapping_mul(3), 255 - v));
                }
            }
            compose_halfblock(&s.cv, &mut s.fb, 0, 0, Color::Default);
        }
        Scene::Sparse => {
            // A moving body plus an accumulating trail, ~1-3% of cells change.
            let (dw, dh) = s.br.dots();
            let a = t as f32 * 0.05;
            let x = dw as f32 / 2.0 + a.cos() * dw as f32 * 0.4;
            let y = dh as f32 / 2.0 + a.sin() * dh as f32 * 0.4;
            s.br.plot(x as i32, y as i32, Color::rgb(230, 210, 90));
            s.fb.clear();
            s.br.compose(&mut s.fb, 0, 0, Color::Default);
            let (cx, cy) = ((x / 2.0) as i32, (y / 4.0) as i32);
            for dy in -1..=1 {
                for dx in -2..=2 {
                    s.fb.put_char(cx + dx, cy + dy, '█', Color::rgb(80, 140, 255), Color::Default);
                }
            }
        }
        Scene::Text => {
            s.fb.clear();
            for row in 0..h as i32 {
                let line = format!("{:>4} body-{:02} r={:.3} AU v={:.2} km/s", row, row % 17, (row as f32 + t as f32 * 0.01).sin().abs(), t as f32 * 0.1 + row as f32);
                s.fb.put_str(0, row, &line, Color::Indexed(7), Color::Default, Attrs::NONE);
            }
        }
        Scene::Image => {
            // Scroll the source 4 px per frame, like a video/capture stream.
            let off = (t as usize * 4) % 1920;
            let view = ImageView::with_stride(&s.img[off * 4..], 1920 - off as u32, 1080, 1920 * 4, PixelFormat::Bgra8).unwrap();
            scale_into(&view, &mut s.cv, Filter::Nearest);
            compose_halfblock(&s.cv, &mut s.fb, 0, 0, Color::Default);
        }
    }
}

fn main() {
    let sizes = [(80u16, 24u16), (160, 50), (240, 67)];
    let scenes = [Scene::Idle, Scene::Sparse, Scene::Text, Scene::FullHalfblock, Scene::Image];
    let frames = 300u32;
    let mut img = vec![0u8; 1920 * 1080 * 4];
    for (i, px) in img.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % 1920) as u32, (i / 1920) as u32);
        px.copy_from_slice(&[(x / 8) as u8, (y / 5) as u8, ((x + y) / 12) as u8, 255]);
    }
    println!("vcts-ttylib bench, {frames} frames per case, truecolor, in-memory sink");
    println!("{:<18} {:>8} {:>10} {:>10} {:>11} {:>9} {:>9} {:>9}", "scene", "size", "draw/f", "output/f", "bytes/f", "writes/f", "alloc/out", "alloc/drw");
    for scene in scenes {
        for &(w, h) in &sizes {
            let mut s = State { fb: FrameBuffer::new(w, h), cv: PixelCanvas::for_halfblock(w, h), br: BrailleCanvas::new(w, h), img: Vec::new() };
            if scene == Scene::Image {
                s.img = std::mem::take(&mut img);
            }
            let mut r = Renderer::new(ColorMode::TrueColor);
            let mut sink = CountingWriter::discarding();
            // Warm-up (first frame is a full redraw; buffers grow).
            for t in 0..5 {
                draw(&mut s, scene, t);
                r.present(&s.fb, &mut sink).unwrap();
            }
            sink.reset_counts();
            let (mut td, mut to) = (Duration::ZERO, Duration::ZERO);
            let (mut alloc_draw, mut alloc_out) = (0usize, 0usize);
            for t in 5..5 + frames {
                let a0 = ALLOCS.load(Ordering::Relaxed);
                let t0 = Instant::now();
                draw(&mut s, scene, t);
                let t1 = Instant::now();
                let a1 = ALLOCS.load(Ordering::Relaxed);
                r.present(&s.fb, &mut sink).unwrap();
                let t2 = Instant::now();
                let a2 = ALLOCS.load(Ordering::Relaxed);
                td += t1 - t0;
                to += t2 - t1;
                alloc_draw += a1 - a0;
                alloc_out += a2 - a1;
            }
            let f = frames as f64;
            println!(
                "{:<18} {:>8} {:>8.3}ms {:>8.3}ms {:>11.0} {:>9.2} {:>9.2} {:>9.2}",
                scene.name(),
                format!("{w}x{h}"),
                td.as_secs_f64() * 1e3 / f,
                to.as_secs_f64() * 1e3 / f,
                sink.bytes as f64 / f,
                sink.writes as f64 / f,
                alloc_out as f64 / f,
                alloc_draw as f64 / f,
            );
            if scene == Scene::Image {
                img = s.img;
            }
        }
    }
}
