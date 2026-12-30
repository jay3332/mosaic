//! Paints scenes: with WebGL 2, or with the processor in a module for browsers that have none.

use mosaic_abi::Shot;

use crate::Stage;

/// Paints with the graphics card on the only canvas that has a context.
#[cfg(feature = "card")]
mod by {
    use mosaic_3d::{GpuPainter, Quality, View};
    use mosaic_gpu::device::{Format, Texture, TextureInfo};
    use mosaic_gpu::mosaic_paint::IRect;
    use mosaic_gpu::{Device, Gl, Target};

    use super::{Shot, Stage};

    pub struct Painter {
        device: Gl,
        painter: GpuPainter,
        /// What it paints on, with its size.
        texture: Option<(Texture, [u32; 2])>,
        /// The size of the canvas, which only grows.
        canvas: [u32; 2],
    }

    impl Painter {
        /// Nothing if there is no WebGL 2.
        pub fn open() -> Option<Self> {
            Some(Self {
                device: Gl::web().ok()?,
                painter: GpuPainter::new(),
                texture: None,
                canvas: [0; 2],
            })
        }

        /// Gives how many pixels at the left and at the top of the canvas don't belong to the picture. Nothing if the context is lost.
        pub fn paint(&mut self, stage: &mut Stage, scene: u32, shot: &Shot) -> Option<[usize; 2]> {
            if self.device.is_lost() {
                return None;
            }
            let number = stage.number(scene)?;
            let painted = stage.space.paint_with(number, shot, |world, view, from| {
                let size = [view.width, view.height];
                if size
                    .iter()
                    .any(|side| *side > self.device.info().max_texture)
                {
                    return Some(from);
                }
                if let Some((old, _)) = self.texture.take_if(|(_, had)| *had != size) {
                    self.device.free_texture(old);
                }
                let (to, _) = *self.texture.get_or_insert_with(|| {
                    let info = TextureInfo::new(size[0], size[1], Format::Rgba8);
                    (self.device.texture(&info), size)
                });
                let view = View {
                    quality: Quality::HIGH,
                    ..*view
                };
                self.painter.begin_frame(&mut self.device);
                self.painter
                    .paint(&mut self.device, world, &view, to)
                    .ok()?;
                let [width, height] = [0, 1].map(|side| self.canvas[side].max(size[side]));
                if self.canvas != [width, height] {
                    self.canvas = [width, height];
                    self.device.resize(width, height);
                }
                let all = IRect::new(0, 0, size[0] as i32, size[1] as i32);
                let window = Target::Window(width, height);
                (self.device).copy(Target::Texture(to), all, window, (0, 0));
                self.device.submit();
                (!self.device.is_lost()).then_some(from)
            });
            // Without anything to see, nobody looks at the canvas.
            painted.unwrap_or(Some([usize::MAX; 2]))
        }
    }
}

/// Paints with the processor.
#[cfg(not(feature = "card"))]
mod by {
    use mosaic_abi::Space as _;

    use super::{Shot, Stage};

    pub struct Painter {
        /// The colors aren't multiplied with the opacity, as a canvas wants them.
        pub pixels: Vec<u32>,
    }

    impl Painter {
        pub fn open() -> Option<Self> {
            Some(Self { pixels: Vec::new() })
        }

        /// Always succeeds. The picture is in `pixels`.
        pub fn paint(&mut self, stage: &mut Stage, scene: u32, shot: &Shot) -> Option<[usize; 2]> {
            let number = stage.number(scene)?;
            self.pixels.clear();
            self.pixels
                .resize(shot.width as usize * shot.height as usize, 0);
            stage.space.paint(number, shot, &mut self.pixels);
            for pixel in &mut self.pixels {
                let [r, g, b, a] = pixel.to_le_bytes();
                if a != 0 && a != 255 {
                    let part = |v: u8| {
                        ((u32::from(v) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                    };
                    *pixel = u32::from_le_bytes([part(r), part(g), part(b), a]);
                }
            }
            Some([0; 2])
        }
    }
}

pub(crate) use by::Painter;
