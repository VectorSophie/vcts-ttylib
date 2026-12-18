#![cfg(feature = "depth")]
use vcts_ttylib::depth::{DepthBuffer, DepthTest};
use vcts_ttylib::raster::{compose_halfblock_depth, BrailleCanvas, PixelCanvas};
use vcts_ttylib::{Cell, Color, FrameBuffer};

#[test]
fn halfblock_depth_composite_respects_cell_depth() {
    // Two pixels in one column: near red on top, far green below.
    let mut cv = PixelCanvas::for_halfblock(2, 1);
    let mut pd = DepthBuffer::new(2, 2, DepthTest::GreaterEqual);
    cv.set(0, 0, Color::rgb(255, 0, 0));
    pd.set(0, 0, 0.8);
    cv.set(0, 1, Color::rgb(0, 255, 0));
    pd.set(0, 1, 0.2);
    cv.set(1, 1, Color::rgb(0, 0, 255));
    pd.set(1, 1, 0.3);
    let mut fb = FrameBuffer::new(2, 1);
    let mut cd = DepthBuffer::new(2, 1, DepthTest::GreaterEqual);
    // An existing cell at depth 0.5 in column 1 (closer than 0.3): kept.
    fb.set(1, 0, Cell::new('L'));
    cd.set(1, 0, 0.5);
    compose_halfblock_depth(&cv, &pd, &mut fb, &mut cd, 0, 0, Color::Default);
    let c0 = fb.get(0, 0).unwrap();
    assert_eq!((c0.ch(), c0.fg, c0.bg), ('▀', Color::rgb(255, 0, 0), Color::rgb(0, 255, 0)));
    assert_eq!(cd.get(0, 0), 0.8, "cell depth = closest pixel");
    assert_eq!(fb.get(1, 0).unwrap().ch(), 'L');
}

#[test]
fn braille_depth_keeps_nearest_colour_and_tests_cells() {
    let mut b = BrailleCanvas::new(2, 1);
    b.plot_depth(0, 0, Color::Indexed(1), 0.2);
    b.plot_depth(1, 1, Color::Indexed(2), 0.9);
    b.plot_depth(0, 2, Color::Indexed(3), 0.5);
    b.plot_depth(2, 0, Color::Indexed(4), 0.1);
    let mut fb = FrameBuffer::new(2, 1);
    let mut cd = DepthBuffer::new(2, 1, DepthTest::Greater);
    cd.set(1, 0, 0.4); // something closer already in cell 1
    b.compose_depth(&mut fb, &mut cd, 0, 0, Color::Default);
    let c = fb.get(0, 0).unwrap();
    assert_eq!(c.fg, Color::Indexed(2));
    assert_eq!(c.ch(), char::from_u32(0x2800 + 0x01 + 0x10 + 0x04).unwrap());
    assert_eq!(fb.get(1, 0).unwrap().ch(), ' ');
}
