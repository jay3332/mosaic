//! Painting in both orders of the colors.

use mosaic_paint::kernels::swap_rb_px;
use mosaic_paint::{IRect, Order, Painter, Pixmap, Renderer, Target};

/// What the memory between two rows holds. Nothing may change it.
const GAP: u32 = 0x0123_4567;
/// Pixels between two rows.
const BETWEEN: usize = 5;

/// The memory of a window with the same content: blue first, and with rows that are longer than the picture is wide.
pub struct Window {
    pixels: Vec<u32>,
    width: u32,
    height: u32,
}

impl Window {
    pub fn new(pixmap: &Pixmap) -> Self {
        let width = pixmap.width() as usize;
        let row = |row: &[u32]| {
            let gap = [GAP; BETWEEN];
            let row = row.iter().map(|&p| swap_rb_px(p));
            row.chain(gap).collect::<Vec<u32>>()
        };
        Self {
            pixels: pixmap.pixels().chunks_exact(width).flat_map(row).collect(),
            width: pixmap.width(),
            height: pixmap.height(),
        }
    }

    pub fn target(&mut self) -> Target<'_> {
        let stride = self.width as usize + BETWEEN;
        let (width, height) = (self.width, self.height);
        Target::new(&mut self.pixels, width, height, stride, Order::Bgra).expect("a size that fits")
    }

    /// The same picture with red first.
    pub fn pixmap(&self) -> Pixmap {
        let mut pixels = Vec::new();
        for row in self.pixels.chunks_exact(self.width as usize + BETWEEN) {
            let (row, gap) = row.split_at(self.width as usize);
            assert_eq!(gap, [GAP; BETWEEN], "painted between two rows");
            pixels.extend(row.iter().map(|&p| swap_rb_px(p)));
        }
        Pixmap::from_pixels(self.width, self.height, pixels).expect("a size that fits")
    }
}

/// Paints a part of a picture. Then paints it with blue first as well, which must look the same.
pub fn paint(
    renderer: &mut Renderer,
    pixmap: &mut Pixmap,
    area: IRect,
    draw: impl Fn(&mut dyn Painter),
) {
    let mut window = Window::new(pixmap);
    draw(&mut renderer.paint(&mut *pixmap, area));
    draw(&mut renderer.paint(window.target(), area));
    let window = window.pixmap();
    let mut pairs = pixmap.pixels().iter().zip(window.pixels());
    if let Some(i) = pairs.position(|(a, b)| a != b) {
        let (a, b) = (pixmap.pixels()[i], window.pixels()[i]);
        let (x, y) = (i % pixmap.width() as usize, i / pixmap.width() as usize);
        panic!("{x} {y}: {a:08x} with red first, {b:08x} with blue first");
    }
}
