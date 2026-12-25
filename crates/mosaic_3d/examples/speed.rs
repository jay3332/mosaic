//! How long pictures take: `speed [<name>]` for the processor, with the middle of several runs in milliseconds, and
//! `speed card` for what this crate itself needs to paint with graphics cards.

use std::sync::Arc;
use std::time::Instant;

use mosaic_3d::{
    Camera, Environment, Id, Light, Material, Mesh, Painter, Place, Quality, Scene, Thing, View,
    vec3,
};

#[path = "../tests/scenes/mod.rs"]
mod scenes;

fn middle(runs: usize, mut run: impl FnMut()) -> f64 {
    let mut times: Vec<f64> = (0..runs)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[runs / 2]
}

/// Many boxes, each of which is a thing of its own.
fn boxes(side: i32) -> (Scene, View, Id) {
    let mut scene = Scene::new();
    let mesh = Arc::new(Mesh::rounded(0.6, 0.6, 0.6, 0.08));
    let materials: Vec<Arc<Material>> = [0xd0_4040, 0x40_a060, 0x40_60d0]
        .map(|c| Arc::new(Material::new(c)))
        .to_vec();
    let mut last = None;
    for i in 0..side * side {
        let (x, z) = (i % side - side / 2, i / side - side / 2);
        let thing = Thing::Mesh(mesh.clone(), materials[i as usize % 3].clone());
        last = Some(scene.add(thing, vec3(x as f32, 0.0, z as f32)));
    }
    scene.set_environment(Some(Environment::studio()), 0.7, 0.0);
    scene.add(Light::sun(vec3(-1.0, -2.0, -0.7), 2.0), Place::ORIGIN);
    let camera = Camera::showing(&scene.bounds(), vec3(-0.3, -0.7, -1.0), 40.0);
    let view = View::new(1920, 1080, camera);
    (scene, view, last.expect("there are some"))
}

/// What this crate itself takes for graphics cards: a device takes all calls and does nothing.
#[cfg(feature = "gpu")]
mod card {
    use std::num::NonZeroU32;

    use mosaic_3d::{GpuPainter, Place, Scene, View};
    use mosaic_gpu::device::{
        Buffer, BufferKind, Device, Draw, Info, Pass, Pipeline, PipelineInfo, Target, Texture,
        TextureInfo,
    };
    use mosaic_paint::IRect;

    struct Nothing {
        info: Info,
        names: u32,
        bytes: usize,
        /// Of all textures that are there.
        room: i64,
        sizes: std::collections::HashMap<NonZeroU32, i64>,
    }

    impl Nothing {
        fn name(&mut self) -> NonZeroU32 {
            self.names += 1;
            NonZeroU32::new(self.names).expect("not that many")
        }
    }

    impl Device for Nothing {
        fn info(&self) -> &Info {
            &self.info
        }
        fn is_lost(&mut self) -> bool {
            false
        }
        fn check(&mut self) -> Option<String> {
            None
        }
        fn buffer(&mut self, _: BufferKind, _: u32) -> Buffer {
            Buffer(self.name())
        }
        fn write_buffer(&mut self, _: Buffer, _: u32, data: &[u8]) {
            self.bytes += data.len();
        }
        fn free_buffer(&mut self, _: Buffer) {}
        fn texture(&mut self, info: &TextureInfo) -> Texture {
            use mosaic_gpu::device::Format;
            let name = self.name();
            let bytes = match info.format {
                Format::R8 => 1,
                Format::Rgba32f => 16,
                Format::Rgba16f => 8,
                _ => 4,
            };
            let size = [info.width, info.height, info.samples, bytes];
            let size = size.into_iter().map(i64::from).product();
            self.room += size;
            self.sizes.insert(name, size);
            Texture(name)
        }
        fn size(&mut self, _: Texture) -> Option<(u32, u32)> {
            None
        }
        fn write_texture(&mut self, _: Texture, _: u32, _: IRect, data: &[u8]) {
            self.bytes += data.len();
        }
        fn make_mipmaps(&mut self, _: Texture) {}
        fn free_texture(&mut self, texture: Texture) {
            self.room -= self.sizes.remove(&texture.0).unwrap_or(0);
        }
        fn pipeline(&mut self, _: &PipelineInfo) -> Result<Pipeline, String> {
            Ok(Pipeline(self.name()))
        }
        fn free_pipeline(&mut self, _: Pipeline) {}
        fn begin(&mut self, _: &Pass) {}
        fn draw(&mut self, _: &Draw) {}
        fn end(&mut self) {}
        fn copy(&mut self, _: Target, _: IRect, _: Target, _: (i32, i32)) {}
        fn read(&mut self, _: Target, _: IRect) -> Vec<u32> {
            Vec::new()
        }
        fn submit(&mut self) {}
    }

    pub fn frames(name: &str, scene: &mut Scene, view: &View, change: &dyn Fn(&mut Scene, u32)) {
        let mut device = Nothing {
            info: Info {
                max_texture: 8192,
                max_samples: 4,
                ..Info::default()
            },
            names: 0,
            bytes: 0,
            room: 0,
            sizes: std::collections::HashMap::new(),
        };
        let target = Texture(device.name());
        let mut painter = GpuPainter::new();
        let mut number = 0;
        for (what, runs) in [("first", 1), ("same", 51), ("changed", 51)] {
            device.bytes = 0;
            let time = super::middle(runs, || {
                if what == "changed" {
                    number += 1;
                    change(scene, number);
                }
                painter.begin_frame(&mut device);
                painter
                    .paint(&mut device, scene, view, target)
                    .expect("nothing fails here");
            });
            let stats = painter.stats();
            println!(
                "{name:8} {what:8} {:6} {:6} {:10} {:10} {:8.1} {time:8.3}",
                stats.calls,
                stats.shadow_calls,
                stats.triangles,
                device.bytes / runs,
                device.room as f64 / 1e6,
            );
        }
    }

    pub fn turned(number: u32) -> Place {
        let turn = mosaic_3d::Turn::y(number as f32);
        Place {
            turn,
            ..Place::ORIGIN
        }
    }
}

#[cfg(feature = "gpu")]
fn card() {
    println!("scene    frame     calls shadow  triangles      bytes  textures MB    ms");
    for (name, scene) in scenes::ALL {
        let (mut scene, view) = scene();
        let id = scene.add(Thing::Group, Place::ORIGIN);
        card::frames(name, &mut scene, &view, &|scene, number| {
            scene.set_place(id, card::turned(number));
        });
    }
    for side in [32, 100] {
        let (mut scene, view, id) = boxes(side);
        let name = format!("{} boxes", side * side);
        card::frames(&name, &mut scene, &view, &|scene, number| {
            scene.set_place(id, card::turned(number));
        });
    }
}

#[cfg(not(feature = "gpu"))]
fn card() {}

fn main() {
    let only = std::env::args().nth(1);
    if only.as_deref() == Some("card") {
        return card();
    }
    println!("scene       size  quality  threads  picture  with shadows");
    for (name, scene) in scenes::ALL {
        if only.as_ref().is_some_and(|only| only != name) {
            continue;
        }
        let (mut scene, mut view) = scene();
        for (what, quality) in [
            ("low", Quality::LOW),
            ("medium", Quality::MEDIUM),
            ("high", Quality::HIGH),
        ] {
            view.quality = quality;
            for threads in [1, 4] {
                let mut painter = Painter::new();
                painter.paint_with(&mut scene, &view, threads);
                let again = middle(5, || {
                    painter.paint_with(&mut scene, &view, threads);
                });
                let first = middle(5, || {
                    Painter::new().paint_with(&mut scene, &view, threads);
                });
                println!(
                    "{name:8} {:4}x{:<3}  {what:7} {threads:8} {again:8.1} {first:13.1}",
                    view.width, view.height
                );
            }
        }
    }
}
