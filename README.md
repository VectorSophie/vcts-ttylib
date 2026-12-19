# vcts-ttylib

Lightweight terminal graphics primitives for Rust programs that draw
full-screen animations in a terminal: cell framebuffers, half-block and
braille sub-cell raster graphics, a differential ANSI renderer and a
terminal session guard.

It is a library of building blocks, not a widget toolkit or layout engine.
The core has no dependencies and does no I/O; frames are built and encoded in
memory, so they can be tested headlessly.

## Contents

| module | what it provides |
|---|---|
| `FrameBuffer`, `Cell`, `Color`, `Attrs` | cell grid with clipped writes, strings, rectangles, layer composition (`blit`, `blit_over`), wide-glyph handling |
| `raster` | `PixelCanvas` → half-block (`▀`/`▄`, 1×2 pixels per cell), `BrailleCanvas` (2×4 dots per cell), brightness ramps, Bresenham lines, RGBA/BGRA/RGB image scaling (nearest, box), optional dithering |
| `output::Renderer` | differential renderer: only changed cells, shortest cursor moves, merged SGR sequences, one write per frame, no output when nothing changed, colour downgrade (truecolor → 256 → 16 → none) |
| `session` | `Session` guard: raw mode, alternate screen, hidden cursor, mouse capture; restores on drop and (opt-in) from a panic hook |
| `pacer::FramePacer` | sleep until the next frame deadline, drops frames instead of bursting when late |
| `depth` (feature) | depth buffers and depth-tested half-block/braille composition for 3D renderers |

## Installation

The crate is not published on crates.io. Use a git or path dependency:

```toml
[dependencies]
vcts-ttylib = { git = "https://github.com/VectorSophie/vcts-ttylib", branch = "main" }
# or, next to a local checkout:
# vcts-ttylib = { path = "../vcts-ttylib" }
```

## Examples

Draw text and present only what changed:

```rust
use vcts_ttylib::{output::Renderer, Attrs, Color, ColorMode, FrameBuffer};

let mut fb = FrameBuffer::new(40, 10);
let mut renderer = Renderer::new(ColorMode::detect());
let mut out = Vec::new(); // in a program: std::io::stdout()

fb.put_str(2, 1, "Earth  1.000 AU", Color::Indexed(7), Color::Default, Attrs::NONE);
renderer.present(&fb, &mut out).unwrap(); // first frame: full redraw

fb.put_str(9, 1, "0.999", Color::Indexed(7), Color::Default, Attrs::NONE);
let stats = renderer.present(&fb, &mut out).unwrap(); // only the changed cells
assert!(stats.cells_written <= 5);
```

Half-block pixels and braille dots:

```rust
use vcts_ttylib::raster::{compose_halfblock, BrailleCanvas, PixelCanvas};
use vcts_ttylib::{Color, FrameBuffer};

let (cols, rows) = (40, 12);
let mut fb = FrameBuffer::new(cols, rows);

// cols × 2·rows pixels; None = transparent.
let mut pixels = PixelCanvas::for_halfblock(cols, rows);
for y in 0..pixels.height() as i32 {
    for x in 0..pixels.width() as i32 {
        let (dx, dy) = (x - 20, y - 12);
        if dx * dx + dy * dy < 100 {
            pixels.set(x, y, Color::rgb(60, 120, 230));
        }
    }
}
compose_halfblock(&pixels, &mut fb, 0, 0, Color::Default);

// 2·cols × 4·rows dots, drawn over the pixels.
let mut dots = BrailleCanvas::new(cols, rows);
vcts_ttylib::raster::line_points(0, 40, 79, 0, |x, y| dots.plot(x, y, Color::Indexed(220)));
dots.compose(&mut fb, 0, 0, Color::Default);
```

A complete interactive program (session guard, panic hook, frame pacer,
resize handling) is in `examples/demo.rs`:

```text
cargo run --release --example demo --features crossterm
```

## Feature flags

| feature | default | effect |
|---|---|---|
| `depth` | off | `depth::DepthBuffer`, `compose_halfblock_depth`, `BrailleCanvas::{plot_depth, compose_depth}` |
| `dither` | off | `raster::dither::Quantizer`: 256/16-colour quantization with ordered (Bayer 4×4) or Floyd–Steinberg dithering |
| `unicode-width` | off | exact UAX #11 widths via the `unicode-width` crate instead of the built-in table |
| `crossterm-0_27`, `crossterm-0_28`, `crossterm-0_29` | off | crossterm session backend (`session::crossterm_backend`). Pick the version your program already uses so that only one crossterm is compiled. `crossterm` is an alias for `crossterm-0_28`. |

Without a crossterm feature, `Session` works with any type implementing
`session::Backend`.

## Behaviour notes

- **Wide glyphs.** A wide character (CJK, Hangul, most emoji) occupies two
  cells: the glyph and a continuation cell. Overwriting either half turns the
  other half into a space. A wide glyph does not fit in the last column and is
  stored as a space there. Combining marks are attached to the preceding
  glyph, up to 7 bytes per cell. After a wide glyph the renderer positions the
  cursor explicitly, so a terminal that disagrees about a width cannot shift
  the rest of the line.
- **Built-in width table.** It covers ASCII, Latin, Greek, Cyrillic, CJK,
  kana, Hangul, fullwidth forms and the main emoji blocks. On those scripts it
  matches `unicode-width`, except U+00AD (soft hyphen), which it treats as one
  column like glibc's `wcwidth`. Across all code points up to U+3FFFF it
  disagrees on about 1.2%, mostly rare scripts. Ambiguous-width characters
  are narrow. Use the `unicode-width` feature for exact widths.
- **Renderer state.** The renderer assumes it alone writes to the screen.
  After printing anything else, call `forget_terminal_state()` (the cursor or
  colours changed) or `invalidate()` (the screen contents changed). A size
  change triggers a full redraw by itself.
- **Synchronized output.** Each frame is wrapped in DEC mode 2026 markers.
  Supporting terminals show it atomically; others ignore the markers. You can
  turn them off with `Renderer::with_synchronized_update(false)`.

## Platforms and terminals

The core and renderer are platform independent. The output uses only ECMA-48
sequences: CUP, CHA, CUF, ED and SGR, including 256-colour and truecolor, plus
DEC private mode 2026. Any xterm-compatible terminal handles them, as does
Windows Terminal or a Windows 10+ console with VT processing. Crossterm turns
VT processing on when it enters a session. `ColorMode::detect()` reads
`NO_COLOR`, `COLORTERM`, `WT_SESSION` and `TERM`.

Tested on Linux in a pseudo-terminal. Windows and macOS have not been run.

MSRV: Rust 1.70 for the core and for the `depth`, `dither`, `unicode-width`,
`crossterm-0_27` and `crossterm-0_28` features. With these features, older
toolchains need a lockfile generated with
`CARGO_RESOLVER_INCOMPATIBLE_RUST_VERSIONS=fallback`, because the newest
releases of some transitive dependencies need a newer Rust. Crossterm 0.29's
dependencies need Rust 1.81.

## Performance

Measured on Linux x86-64 with a release build and an in-memory sink, using
`cargo run --release --example bench`. The table shows the cost per frame.
Terminal parsing time is not included.

| scene | size | draw | output | bytes | writes | output allocations |
|---|---|---|---|---|---|---|
| idle (unchanged) | 80×24 | – | 0.005 ms | 0 | 0 | 0 |
| idle (unchanged) | 240×67 | – | 0.046 ms | 0 | 0 | 0 |
| sparse braille (moving body + trail) | 160×50 | 0.011 ms | 0.025 ms | 127 | 1 | 0 |
| text panel (every row changes) | 160×50 | 0.038 ms | 0.030 ms | 744 | 1 | 0 |
| full-screen half-block, every cell new truecolor | 80×24 | 0.028 ms | 0.141 ms | 70 045 | 1 | 0 |
| full-screen half-block, every cell new truecolor | 240×67 | 0.251 ms | 1.245 ms | 586 003 | 1 | 0 |
| 1920×1080 BGRA image scaled to half-blocks | 240×67 | 0.356 ms | 0.657 ms | 270 393 | 1 | 0 |

`writes` counts `write` calls on the output writer: one per changed frame,
none when idle. `output allocations` counts heap allocations made by `present` per frame once the
renderer has warmed up. The test suite asserts zero.

To compare against the existing hand-written output code, the same frames
were fed through each application's original output code and through this
renderer. Both wrote to a 1 KiB line-buffered writer, which is how stdout is
buffered. Times cover the output stage only:

| application frames | size | original bytes / writes | vcts-ttylib bytes / writes |
|---|---|---|---|
| solaris-tty (solar scene) | 160×50 | 7 081 / 7.4 | 2 773 / 1 |
| checkmate-tty (rotating board) | 160×50 | 34 757 / 34.5 | 15 170 / 1 |
| limbus-terminal-stream (moving region, 1080p capture) | 160×50 | 1 439 / 91.7 | 1 344 / 1 |
| customsay animation | 160×50 | 2 438 / 39 | 895 / 1 |
| termatama LCD (100 Hz loop, image changes every 0.5 s) | 80×24 | 1 195 / 18 | 19 / 0.02 |

Most of the byte savings come from merged SGR sequences, shorter cursor
moves, and skipping colour changes for spaces. The write savings come from
encoding a frame into one buffer.

## Integration status

| application | status |
|---|---|
| checkmate-tty | merged into `main` (pinned to `777bfa0`) |
| solaris-tty | merged into `main` (pinned to `777bfa0`) |
| customsay | merged into `main` (pinned to `777bfa0`; yisangsay-independent unchanged) |
| limbus-terminal-stream | merged into `master` (pinned to `777bfa0`); smoke-tested under Wine with the GDI backend, real Windows run pending |
| termatama | merged into `master` (pinned to `777bfa0`); ROM-less checks pass, run with a real ROM pending |
| gachaos | not applicable (desktop app without terminal rendering) |

## License

MIT. See [LICENSE](LICENSE).
