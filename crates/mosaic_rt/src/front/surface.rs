//! The picture of a window, kept from frame to frame, and painted by the processor.

use mosaic_paint::{IRect, Pixmap, Renderer};
use mosaic_scene::{Frame, Scene};

pub(super) struct Surface {
    renderer: Renderer,
    pub pixmap: Pixmap,
}

impl Surface {
    pub fn new() -> Self {
        Self {
            renderer: Renderer::new(),
            pixmap: Pixmap::default(),
        }
    }

    /// Paints what a frame changes, and gives `changed` each part that isn't as before.
    pub fn paint(
        &mut self,
        scene: &mut Scene,
        frame: &Frame,
        (width, height): (u32, u32),
        mut changed: impl FnMut(IRect),
    ) {
        if (width, height) != (self.pixmap.width(), self.pixmap.height()) {
            self.pixmap.reset(width, height);
            let all = self.pixmap.bounds();
            scene.paint(&mut self.renderer.paint(&mut self.pixmap, all), all);
            return changed(all);
        }
        for part in &frame.moves {
            part.apply(&mut self.pixmap);
            changed(part.area);
        }
        for area in &frame.damage {
            scene.paint(&mut self.renderer.paint(&mut self.pixmap, *area), *area);
            changed(*area);
        }
    }

    /// Frees what can be made again.
    #[cfg(feature = "desktop")]
    pub fn trim(&mut self) {
        self.renderer = Renderer::new();
    }
}
