//! How long pictures take, with the middle of several runs in milliseconds:
//!
//! - `speed [<name>]` paints with the processor.
//! - `speed card` shows what this crate itself needs to paint with graphics cards: a device takes all calls and does nothing.
//! - `speed find` shows how long it takes to find what is at a point, and where a thing is in a picture.
//! - `speed stop` shows how long the processor goes on with a picture after it was told to stop.
//! - `speed driver [<name>]` paints with the card that is there, which says itself how long it worked where it can, in turns with the processor.

use std::sync::Arc;
use std::time::{Duration, Instant};

use mosaic_3d::{
    Camera, Cover, Environment, Id, Light, Many, Material, Mesh, Painter, Place, Quality, Scene,
    Thing, View, vec3,
};

#[cfg(feature = "gpu")]
#[path = "../../mosaic_gpu/examples/measure/mod.rs"]
mod measure;
#[path = "../tests/scenes/mod.rs"]
mod scenes;

const QUALITIES: [(&str, Quality); 3] = [
    ("low", Quality::LOW),
    ("medium", Quality::MEDIUM),
    ("high", Quality::HIGH),
];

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

/// A crystal of balls in three sizes, each of which is a thing of its own, but all have the same mesh.
fn atoms(side: i32) -> (Scene, View, Id) {
    let mut scene = Scene::new();
    let ball = Arc::new(Mesh::sphere(1.0));
    let materials: Vec<Arc<Material>> = [0xe0_e0e8, 0xd0_4040, 0x40_60d0]
        .map(|c| Arc::new(Material::new(c)))
        .to_vec();
    let mut last = None;
    for i in 0..side * side * side {
        let at = [i % side, i / side % side, i / side / side];
        let kind = (at.iter().sum::<i32>() % 3) as usize;
        let thing = Thing::Mesh(ball.clone(), materials[kind].clone());
        let id = scene.add(thing, mosaic_3d::Vec3::from(at.map(|v| v as f32)));
        let size = [0.2, 0.3, 0.4][kind];
        scene.set_own_place(id, Place::ORIGIN.scaled(size));
        last = Some(id);
    }
    scene.set_environment(Some(Environment::studio()), 0.7, 0.0);
    scene.add(Light::sun(vec3(-1.0, -2.0, -0.7), 2.0), Place::ORIGIN);
    let camera = Camera::showing(&scene.bounds(), vec3(-0.5, -0.4, -1.0), 40.0);
    let view = View::new(1920, 1080, camera);
    (scene, view, last.expect("there are some"))
}

/// Finds things in scenes with many of them. Every number is the middle of 21 runs, in microseconds.
fn find() {
    println!("scene            things  one ray  each of 256  a pin  a box in the picture  a copy");
    let many = [
        ("1,024 boxes", boxes(32)),
        ("10,000 boxes", boxes(100)),
        ("1,728 atoms", atoms(12)),
    ];
    for (name, (mut scene, view, id)) in many {
        let place = scene.place(id).expect("it is there");
        let mut number = 0;
        let mut measure = |scene: &mut Scene, count: usize, one: &dyn Fn(&mut Scene, usize)| {
            let time = middle(21, || {
                // As after something moved.
                number += 1;
                let mut place = place;
                place.at.y += (number % 7) as f32 * 0.01;
                scene.set_place(id, place);
                scene.update();
                (0..count).for_each(|i| one(scene, i));
            });
            time * 1000.0 / count as f64
        };
        let ray = |i: usize| {
            let (x, y) = ((i % 16) as f32 + 0.5, (i / 16) as f32 + 0.5);
            view.ray(x / 16.0 * view.width as f32, y / 16.0 * view.height as f32)
        };
        let hit = |scene: &mut Scene, i: usize| {
            std::hint::black_box(scene.hit(&ray(i)));
        };
        let first = measure(&mut scene, 1, &|scene, _| hit(scene, 120));
        let each = measure(&mut scene, 256, &hit);
        let pin = measure(&mut scene, 256, &|scene, i| {
            let ray = ray(i);
            std::hint::black_box(scene.is_seen(ray.at(30.0), &view));
        });
        let area = measure(&mut scene, 256, &|scene, _| {
            std::hint::black_box(scene.area_in(id, &view));
        });
        let copy = measure(&mut scene, 1, &|scene, _| {
            std::hint::black_box(scene.clone());
        });
        println!(
            "{name:15} {:7}  {first:7.1}  {each:11.2}  {pin:5.2}  {area:20.2}  {copy:6.0}",
            scene.len()
        );
    }
}

/// Panes that can be seen through, each of which covers the picture, in four lights. All of it would take minutes.
fn panes() -> (Scene, View) {
    let mut scene = Scene::new();
    let glass = Material {
        cover: Cover::Partly,
        color: [1.0, 1.0, 1.0, 0.5],
        ..Material::default()
    };
    let places = (0..30_000).map(|i| (Place::at(0.0, 0.0, i as f32 * -1e-4), [1.0; 4]));
    let many = Many {
        mesh: Arc::new(Mesh::panel(60.0, 60.0)),
        material: Arc::new(glass),
        places: places.collect(),
        facing: false,
    };
    scene.add(Thing::Many(Arc::new(many)), Place::ORIGIN);
    for i in 0..4 {
        scene.add(Light::point(9.0), vec3(i as f32, 0.0, 9.0));
    }
    let camera = Camera::looking(vec3(0.0, 0.0, 5.0), vec3(0.0, 0.0, 0.0));
    (scene, View::new(960, 600, camera))
}

/// Stops pictures of four threads at 60 moments, and says how long they went on after that.
fn stop() {
    println!("scene         goes on for (ms): middle  longest");
    let mut all: Vec<(&str, (Scene, View))> = Vec::new();
    all.extend(scenes::ALL.iter().map(|(name, make)| (*name, make())));
    let (boxes, view, _) = boxes(100);
    all.push(("10,000 boxes", (boxes, view)));
    all.push(("30,000 panes", panes()));
    for (name, (mut scene, view)) in all {
        // What is computed once for everything.
        Painter::new().paint_until(&mut scene, &view, 4, &|| true);
        let mut late: Vec<f64> = Vec::new();
        for i in 0..60 {
            let until = Duration::from_millis(i * 5);
            let start = Instant::now();
            let stop = || start.elapsed() > until;
            // One that has painted nothing yet needs all shadows.
            let picture = Painter::new().paint_until(&mut scene, &view, 4, &stop);
            if picture.is_none() {
                late.push((start.elapsed() - until).as_secs_f64() * 1000.0);
            }
        }
        late.sort_by(f64::total_cmp);
        let (middle, longest) = (late[late.len() / 2], late[late.len() - 1]);
        println!("{name:12} {middle:26.1} {longest:8.1}");
    }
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

/// The scenes with a real card.
#[cfg(feature = "gpu")]
mod driver {
    use std::sync::Arc;
    use std::time::Instant;

    use mosaic_3d::{GpuPainter, Id, Material, Mesh, Painter, Scene, Thing, View, vec3};
    use mosaic_gpu::Gpu;
    use mosaic_gpu::device::{Device, Format, TextureInfo};

    use super::measure::{Samples, Timer, Watch, since};

    /// Until all commands are given to the driver, by the clock of the card, and until the picture is there.
    #[derive(Default)]
    struct Times([Samples; 3]);

    /// Something small, which casts a shadow. When it moves, all shadows are painted again.
    fn speck(scene: &mut Scene) -> Id {
        let mesh = Arc::new(Mesh::cuboid(0.02, 0.02, 0.02));
        let thing = Thing::Mesh(mesh, Arc::new(Material::new(0x80_8080)));
        scene.add(thing, vec3(0.0, 1.0, 0.0))
    }

    fn frames(
        device: &mut dyn Device,
        painter: &mut GpuPainter,
        timer: Option<&Timer>,
        (scene, view): (&mut Scene, &View),
        change: &mut dyn FnMut(&mut Scene),
        times: &mut Times,
    ) {
        let info = TextureInfo::new(view.width, view.height, Format::Rgba8);
        let target = device.texture(&info);
        for i in 0..16 {
            change(scene);
            let start = Instant::now();
            if let Some(timer) = timer {
                timer.start();
            }
            painter.begin_frame(device);
            painter
                .paint(device, scene, view, target)
                .expect("the card takes the shaders");
            if let Some(timer) = timer {
                timer.stop();
            }
            device.submit();
            let commands = since(start);
            let card = timer.and_then(Timer::wait).or_else(|| {
                let pixel = mosaic_paint::IRect::new(0, 0, 1, 1);
                device.read(mosaic_gpu::Target::Texture(target), pixel);
                timer.and_then(Timer::wait)
            });
            // The first ones make what the next ones find.
            if i > 3 {
                times.0[0].add(commands);
                times.0[1].add(card.unwrap_or(f64::NAN));
                times.0[2].add(since(start));
            }
        }
        device.free_texture(target);
    }

    pub fn scenes(only: Option<&str>) {
        let gpu = match Gpu::offscreen() {
            Ok(gpu) => gpu,
            Err(why) => return println!("no graphics card: {why}"),
        };
        println!("{} ({})", gpu.info().name, gpu.info().driver);
        let timer = Timer::new(&gpu);
        let watch = Watch::new();
        for (width, height) in [(960, 600), (1920, 1080)] {
            let begin = Instant::now();
            println!(
                "\n{:28} nothing changes: commands   the card               until it is done       new shadows: commands  the card               \
                 the processor: one     as many threads as it wants",
                format!("{width} x {height}")
            );
            for (name, make) in super::scenes::ALL {
                if only.is_some_and(|only| only != name) {
                    continue;
                }
                let (mut scene, mut view) = make();
                (view.width, view.height) = (width, height);
                let speck = speck(&mut scene);
                let mut number = 0;
                for (what, quality) in super::QUALITIES {
                    view.quality = quality;
                    let (mut same, mut moved) = (Times::default(), Times::default());
                    let mut processor = [Samples::default(), Samples::default()];
                    let (mut card, mut other) = (GpuPainter::new(), Painter::new());
                    other.paint(&mut scene, &view);
                    for _ in 0..5 {
                        gpu.with_renderer(|r| {
                            let device = r.device();
                            let timer = timer.as_ref();
                            let with = (&mut scene, &view);
                            frames(device, &mut card, timer, with, &mut |_| (), &mut same);
                            let mut change = |scene: &mut Scene| {
                                number += 1;
                                let x = (number % 100) as f32 * 0.001;
                                scene.set_place(speck, vec3(x, 1.0, 0.0));
                            };
                            let with = (&mut scene, &view);
                            frames(device, &mut card, timer, with, &mut change, &mut moved);
                        })
                        .expect("the card is there");
                        // Shadows have changed.
                        other.paint(&mut scene, &view);
                        let [one, many] = &mut processor;
                        for _ in 0..2 {
                            // One thread takes long for many pixels.
                            if width < 1000 {
                                let start = Instant::now();
                                other.paint_with(&mut scene, &view, 1);
                                one.add(since(start));
                            }
                            let start = Instant::now();
                            other.paint(&mut scene, &view);
                            many.add(since(start));
                        }
                    }
                    let [commands, on_card, whole] = &same.0;
                    let [again, shadows, _] = &moved.0;
                    let [one, many] = &processor;
                    println!(
                        "{name:8} {what:18}  {commands:25}  {on_card:21}  {whole:21}  {again:21}  {shadows:21}  {one:21}  {many}"
                    );
                }
            }
            println!("nvidia-smi: {}", watch.since(begin));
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
    let (mut scene, view, id) = atoms(12);
    card::frames("1728 atoms", &mut scene, &view, &|scene, number| {
        scene.set_place(id, card::turned(number));
    });
}

#[cfg(not(feature = "gpu"))]
fn card() {}

fn main() {
    let only = std::env::args().nth(1);
    match only.as_deref() {
        Some("card") => return card(),
        Some("find") => return find(),
        Some("stop") => return stop(),
        #[cfg(feature = "gpu")]
        Some("driver") => return driver::scenes(std::env::args().nth(2).as_deref()),
        _ => {}
    }
    println!("scene       size  quality  threads  picture  with shadows");
    for (name, scene) in scenes::ALL {
        if only.as_ref().is_some_and(|only| only != name) {
            continue;
        }
        let (mut scene, mut view) = scene();
        for (what, quality) in QUALITIES {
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
