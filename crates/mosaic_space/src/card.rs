//! Painting with a graphics card.

use mosaic_3d::{GpuPainter, Quality, Scene, View};
use mosaic_gpu::device::{Format, Texture, TextureInfo};
use mosaic_gpu::mosaic_paint::IRect;
use mosaic_gpu::{Device, Gpu, Target, window};

use crate::beside::Other;

/// A device of its own, apart from the one that paints windows.
pub(crate) struct Card {
    gpu: Gpu,
    painter: GpuPainter,
    /// What it paints on, with its width and its height.
    canvas: Option<(Texture, [u32; 2])>,
}

impl Card {
    /// Opens one, and not a program that does the work of one: the processor is faster by itself.
    pub fn open() -> Result<Box<dyn Other>, String> {
        if !window::has_processor() {
            return Err("there is no graphics processor".to_owned());
        }
        let gpu = Gpu::offscreen()?;
        let info = gpu.info();
        if info.software {
            return Err(format!("{} is no graphics processor", info.name));
        }
        Ok(Self::with(gpu))
    }

    fn with(gpu: Gpu) -> Box<dyn Other> {
        Box::new(Self {
            gpu,
            painter: GpuPainter::new(),
            canvas: None,
        })
    }
}

impl Other for Card {
    fn paint(&mut self, scene: &mut Scene, view: &View) -> Option<Vec<u32>> {
        let Self {
            gpu,
            painter,
            canvas,
        } = self;
        let mut work = |device: &mut dyn Device| {
            let size = [view.width, view.height];
            if size.iter().any(|side| *side > device.info().max_texture) {
                return None;
            }
            if let Some((old, _)) = canvas.take_if(|(_, had)| *had != size) {
                device.free_texture(old);
            }
            let (to, _) = *canvas.get_or_insert_with(|| {
                let info = TextureInfo::new(view.width, view.height, Format::Rgba8);
                (device.texture(&info), size)
            });
            let view = View {
                quality: Quality::HIGH,
                ..*view
            };
            painter.begin_frame(device);
            painter.paint(device, scene, &view, to).ok()?;
            let all = IRect::new(0, 0, view.width as i32, view.height as i32);
            let pixels = device.read(Target::Texture(to), all);
            // What it has read is nothing if it was lost meanwhile.
            let is_whole = pixels.len() == view.width as usize * view.height as usize;
            (is_whole && !device.is_lost()).then_some(pixels)
        };
        gpu.with_renderer(|renderer| work(renderer.device()))
            .ok()
            .flatten()
    }
}

#[cfg(test)]
#[path = "../../../ci/left_out.rs"]
mod left_out;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mosaic_3d::{Background, Camera, Material, Mesh, Painter, Place, Thing, Vec3, vec3};

    use super::*;

    /// Of a size, then of another one, and again of the first.
    #[test]
    fn paints_what_the_processor_does() {
        let gpu = match Gpu::offscreen() {
            Ok(gpu) => gpu,
            Err(why) => return left_out::left_out(why),
        };
        let mut card = Card::with(gpu);
        let mut scene = Scene::new();
        let red = Arc::new(Material::plain(0xff0000));
        scene.add(Thing::Mesh(Arc::new(Mesh::sphere(1.0)), red), Place::ORIGIN);
        let camera = Camera::looking(vec3(0.0, 0.0, 5.0), Vec3::ZERO);
        for [width, height] in [[64, 48], [32, 48], [64, 48]] {
            let view = View {
                background: Background::Clear,
                ..View::new(width, height, camera)
            };
            let made = card.paint(&mut scene, &view).expect("a picture");
            let picture = Painter::new().paint(&mut scene, &view);
            let differs = |(a, b): (&u32, &u32)| {
                let (a, b) = (a.to_ne_bytes(), b.to_ne_bytes());
                a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > 40)
            };
            let all = made.iter().zip(picture.pixels());
            let far = all.filter(|both| differs(*both)).count();
            assert!(far * 50 < made.len(), "{far} of {}", made.len());
        }
    }
}
