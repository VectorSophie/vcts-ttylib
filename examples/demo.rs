//! Interactive demo: a shaded half-block sphere orbited by a braille trail,
//! drawn with the differential renderer inside a crossterm session.
//!
//! cargo run --example demo --features crossterm [-- --frames N] [--panic-after N]
//!
//! Press q (or wait for --frames) to quit. `--panic-after N` panics on
//! frame N to demonstrate that the terminal is restored before the panic
//! message is printed.

use std::io::{self, Write};
use std::time::Duration;

use crossterm_028 as _;
use vcts_ttylib::output::Renderer;
use vcts_ttylib::pacer::FramePacer;
use vcts_ttylib::raster::{compose_halfblock, BrailleCanvas, PixelCanvas};
use vcts_ttylib::session::{crossterm_backend, install_panic_hook, Backend, SessionOptions};
use vcts_ttylib::{Attrs, Color, ColorMode, FrameBuffer};

fn arg(name: &str) -> Option<u64> {
    let a: Vec<String> = std::env::args().collect();
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1)).and_then(|v| v.parse().ok())
}

fn quit_pressed() -> bool {
    use crossterm_028::event::{poll, read, Event, KeyCode};
    while poll(Duration::ZERO).unwrap_or(false) {
        if let Ok(Event::Key(k)) = read() {
            if k.code == KeyCode::Char('q') || k.code == KeyCode::Esc {
                return true;
            }
        }
    }
    false
}

fn main() -> io::Result<()> {
    let frames = arg("--frames");
    let panic_after = arg("--panic-after");
    install_panic_hook(crossterm_backend::restore_if_active);
    let mut session = crossterm_backend::enter(SessionOptions::fullscreen())?;
    let (mut w, mut h) = session.backend().size()?;
    let mut fb = FrameBuffer::new(w, h);
    let mut cv = PixelCanvas::for_halfblock(w, h);
    let mut trail = BrailleCanvas::new(w, h);
    let mut r = Renderer::new(ColorMode::detect());
    let mut pacer = FramePacer::new(30);
    let mut out = io::stdout();
    let mut n = 0u64;
    loop {
        if quit_pressed() || frames.is_some_and(|f| n >= f) {
            break;
        }
        if panic_after == Some(n) {
            panic!("demo panic on frame {n}");
        }
        let size = session.backend().size()?;
        if size != (w, h) {
            (w, h) = size;
            fb.resize(w, h);
            cv.resize(w, h * 2);
            trail.resize(w, h);
        }
        let t = n as f32 / 30.0;
        fb.clear();
        cv.clear();
        let (cx, cy) = (w as f32 / 2.0, h as f32);
        let rad = (h as f32 * 0.6).min(w as f32 * 0.25);
        for y in 0..cv.height() as i32 {
            for x in 0..cv.width() as i32 {
                let (dx, dy) = ((x as f32 - cx) / rad, (y as f32 - cy) / rad);
                let d2 = dx * dx + dy * dy;
                if d2 <= 1.0 {
                    let nz = (1.0 - d2).sqrt();
                    let (lx, ly) = (t.cos(), -0.4);
                    let l = (0.15 + 0.85 * (nz * 0.6 - dx * lx * 0.6 - dy * ly).max(0.0)).min(1.0);
                    cv.set(x, y, Color::rgb((40.0 + 60.0 * l) as u8, (60.0 + 120.0 * l) as u8, (90.0 + 160.0 * l) as u8));
                }
            }
        }
        compose_halfblock(&cv, &mut fb, 0, 0, Color::Default);
        let (dw, dh) = trail.dots();
        let ox = dw as f32 / 2.0 + t.cos() * dw as f32 * 0.42;
        let oy = dh as f32 / 2.0 + t.sin() * dh as f32 * 0.35;
        trail.plot(ox as i32, oy as i32, Color::rgb(230, 210, 90));
        trail.compose(&mut fb, 0, 0, Color::Default);
        fb.put_str(1, 0, &format!("vcts-ttylib demo  frame {n}  {}x{}  q quits", w, h), Color::Indexed(250), Color::Default, Attrs::NONE);
        r.present(&fb, &mut out)?;
        pacer.wait();
        n += 1;
    }
    session.restore()?;
    out.flush()?;
    println!("rendered {n} frames, {} dropped", pacer.dropped());
    Ok(())
}
