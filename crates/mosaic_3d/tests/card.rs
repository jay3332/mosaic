//! What `GpuPainter` asks of a device, written down by a device that paints nothing. Browsers are stricter than the drivers
//! that other tests find, so some mistakes can only be seen here.
#![cfg(feature = "gpu")]

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;

use mosaic_3d::{
    Camera, Cover, Error, GpuPainter, Light, Look, Material, Mesh, Parts, Picture, Pictures, Place,
    Quality, Scene, Stats, Textures, Vec3, View, vec3,
};
use mosaic_gpu::device::{
    Buffer, BufferKind, Device, Draw, Info, MAX_TEXTURES, Pass, Pipeline, PipelineInfo, Target,
    Texture, TextureInfo,
};
use mosaic_paint::IRect;

/// A call: in which pass, with which textures, and the vertices of its triangles.
struct Drawn {
    pass: Pass,
    textures: Vec<Option<Texture>>,
    indices: Vec<u32>,
    /// Whether these have 32 bits.
    large: bool,
}

struct Notes {
    info: Info,
    names: u32,
    buffers: HashMap<Buffer, Vec<u8>>,
    pass: Option<Pass>,
    drawn: Vec<Drawn>,
    /// How many pipelines it was asked for.
    asked: usize,
    /// Whether it refuses new ones.
    refuses: bool,
}

impl Notes {
    /// With a texture to paint on.
    fn new() -> (Self, Texture) {
        let info = Info {
            max_texture: 8192,
            max_samples: 4,
            ..Info::default()
        };
        let notes = Self {
            info,
            names: 1,
            buffers: HashMap::new(),
            pass: None,
            drawn: Vec::new(),
            asked: 0,
            refuses: false,
        };
        (notes, Texture(NonZeroU32::MIN))
    }

    fn name(&mut self) -> NonZeroU32 {
        self.names += 1;
        NonZeroU32::new(self.names).unwrap()
    }
}

impl Device for Notes {
    fn info(&self) -> &Info {
        &self.info
    }
    fn is_lost(&mut self) -> bool {
        false
    }
    fn check(&mut self) -> Option<String> {
        None
    }
    fn buffer(&mut self, _: BufferKind, size: u32) -> Buffer {
        let buffer = Buffer(self.name());
        self.buffers.insert(buffer, vec![0; size as usize]);
        buffer
    }
    fn write_buffer(&mut self, buffer: Buffer, offset: u32, data: &[u8]) {
        let bytes = self.buffers.get_mut(&buffer).unwrap();
        bytes[offset as usize..][..data.len()].copy_from_slice(data);
    }
    fn free_buffer(&mut self, buffer: Buffer) {
        self.buffers.remove(&buffer).unwrap();
    }
    fn texture(&mut self, _: &TextureInfo) -> Texture {
        Texture(self.name())
    }
    fn size(&mut self, _: Texture) -> Option<(u32, u32)> {
        None
    }
    fn write_texture(&mut self, _: Texture, _: u32, _: IRect, _: &[u8]) {}
    fn make_mipmaps(&mut self, _: Texture) {}
    fn free_texture(&mut self, _: Texture) {}
    fn pipeline(&mut self, _: &PipelineInfo) -> Result<Pipeline, String> {
        self.asked += 1;
        if self.refuses {
            return Err("no".into());
        }
        Ok(Pipeline(self.name()))
    }
    fn free_pipeline(&mut self, _: Pipeline) {}
    fn begin(&mut self, pass: &Pass) {
        self.pass = Some(*pass);
    }
    fn draw(&mut self, draw: &Draw) {
        let short = |b: &[u8; 2]| u32::from(u16::from_ne_bytes(*b));
        let (indices, large) = match draw.indices {
            None => (Vec::new(), false),
            Some((buffer, start, large)) => {
                let bytes = &self.buffers[&buffer][start as usize..];
                let list = if large {
                    let all = bytes.as_chunks().0.iter();
                    all.map(|b| u32::from_ne_bytes(*b)).collect()
                } else {
                    bytes.as_chunks().0.iter().map(short).collect()
                };
                (list, large)
            }
        };
        self.drawn.push(Drawn {
            pass: self.pass.unwrap(),
            textures: draw.textures.to_vec(),
            indices,
            large,
        });
    }
    fn end(&mut self) {
        self.pass = None;
    }
    fn copy(&mut self, _: Target, _: IRect, _: Target, _: (i32, i32)) {}
    fn read(&mut self, _: Target, _: IRect) -> Vec<u32> {
        Vec::new()
    }
    fn submit(&mut self) {}
}

fn gray() -> Arc<Material> {
    Arc::new(Material::new(0x80_8080))
}

/// A box on a floor in the sun.
fn scene() -> Scene {
    let mut scene = Scene::new();
    scene.add((Arc::new(Mesh::plane(4.0, 4.0)), gray()), Place::ORIGIN);
    let cube = Arc::new(Mesh::cuboid(1.0, 1.0, 1.0));
    scene.add((cube, gray()), vec3(0.0, 0.5, 0.0));
    scene.add(Light::sun(vec3(-0.3, -1.0, -0.4), 3.0), Place::ORIGIN);
    scene
}

fn view(samples: u32, shadows: u32) -> View {
    let mut view = View::new(64, 48, Camera::looking(vec3(3.0, 4.0, 5.0), Vec3::ZERO));
    view.quality = Quality {
        samples,
        shadows,
        ..Quality::LOW
    };
    view
}

/// Paints a frame, and gives all calls for it.
fn paint(
    painter: &mut GpuPainter,
    (device, target): (&mut Notes, Texture),
    scene: &mut Scene,
    view: &View,
) -> Result<Vec<Drawn>, Error> {
    device.drawn.clear();
    painter.begin_frame(device);
    painter.paint(device, scene, view, target)?;
    Ok(std::mem::take(&mut device.drawn))
}

/// WebGL doesn't draw if a texture that is painted on is there for one of the shader's names, also if the shader never looks at
/// it. A name without a texture keeps the last one, whatever that was, so there has to be one for each.
#[test]
fn nothing_looks_at_what_is_painted_on() {
    for (samples, shadows) in [(1, 0), (4, 0), (1, 256), (4, 256)] {
        let (mut device, target) = Notes::new();
        let mut painter = GpuPainter::new();
        let view = view(samples, shadows);
        let drawn = paint(&mut painter, (&mut device, target), &mut scene(), &view).unwrap();
        let picture = || drawn.iter().filter(|d| d.pass.target.is_some());
        assert_eq!(picture().count(), 2);
        for d in picture() {
            let what = format!("{samples} samples, {shadows}: {:?}", d.textures);
            assert_eq!(d.textures.len(), MAX_TEXTURES, "{what}");
            for texture in &d.textures {
                let on = [d.pass.depth, d.pass.resolve, Some(target)];
                assert!(texture.is_some() && !on.contains(texture), "{what}");
            }
        }
    }
}

/// In WebGL 2, the largest number that 16 bits can have always begins something new.
#[test]
fn the_largest_short_number_is_no_vertex() {
    for (count, large) in [(65_535, false), (65_536, true)] {
        let square = |i: u32| vec3((i % 2) as f32, (i / 2 % 2) as f32, 0.0);
        let mesh = Mesh::new(Parts {
            positions: (0..count).map(square).collect(),
            normals: vec![Vec3::Z; count as usize],
            indices: vec![count - 1, 0, 1],
            ..Parts::default()
        });
        let mut scene = Scene::new();
        scene.add((Arc::new(mesh.unwrap()), gray()), Place::ORIGIN);
        let (mut device, target) = Notes::new();
        let to = (&mut device, target);
        let drawn = paint(&mut GpuPainter::new(), to, &mut scene, &view(4, 0)).unwrap();
        assert_eq!(drawn.len(), 1);
        assert_eq!(drawn[0].indices, [count - 1, 0, 1]);
        assert_eq!(drawn[0].large, large, "{count}");
    }
}

/// Compiling takes long, also if nothing comes of it.
#[test]
fn a_device_refuses_only_once() {
    let (mut device, target) = Notes::new();
    let (mut painter, mut scene, view) = (GpuPainter::new(), scene(), view(4, 0));
    device.refuses = true;
    for _ in 0..3 {
        let error = paint(&mut painter, (&mut device, target), &mut scene, &view).err();
        assert_eq!(error, Some(Error::Device("no".into())));
    }
    assert_eq!(device.asked, 1);
    // Whoever frees everything begins anew.
    painter.trim(&mut device);
    device.refuses = false;
    assert!(paint(&mut painter, (&mut device, target), &mut scene, &view).is_ok());
}

/// Shadows of another size need another texture. If the device refuses something then, those of before are gone.
#[test]
fn shadows_after_an_error() {
    let (mut device, target) = Notes::new();
    let (mut painter, mut scene) = (GpuPainter::new(), scene());
    let mut shadows = |device: &mut Notes, scene: &mut Scene, size| -> Result<usize, Error> {
        let drawn = paint(&mut painter, (device, target), scene, &view(4, size))?;
        Ok(drawn.iter().filter(|d| d.pass.target.is_none()).count())
    };
    let all = shadows(&mut device, &mut scene, 1024).unwrap();
    assert!(all > 0);
    assert_eq!(shadows(&mut device, &mut scene, 1024), Ok(0));
    // Something new for this device.
    let holes = Material {
        cover: Cover::Cut(0.5),
        ..Material::new(0x80_8080)
    };
    let small = Arc::new(Mesh::cuboid(0.5, 0.5, 0.5));
    let id = scene.add((small, Arc::new(holes)), vec3(1.0, 1.0, 0.0));
    device.refuses = true;
    let refused = Err(Error::Device("no".into()));
    assert_eq!(shadows(&mut device, &mut scene, 2048), refused);
    scene.remove(id);
    assert_eq!(shadows(&mut device, &mut scene, 1024), Ok(all));
}

/// The same mesh with the same textures is one call, whatever is between, and with every other place in them it is one more.
#[test]
fn what_is_painted_at_once() {
    let dots = Picture {
        width: 2,
        height: 1,
        pixels: vec![[255; 4], [0, 0, 0, 255]],
    };
    let pictures = Pictures {
        color: Some(&dots),
        ..Pictures::default()
    };
    let textures = Textures::pack(&pictures, true, Look::default()).unwrap();
    let mesh = Arc::new(Mesh::panel(0.1, 0.1));
    let mut scene = Scene::new();
    for i in 0..60_u32 {
        let mut material = Material::new(i * 1000);
        if !i.is_multiple_of(4) {
            material.textures = textures.clone();
            let laid = material.textures.color.as_mut().unwrap();
            laid.rows[0][2] = (i % 4 - 1) as f32 * 0.5;
            // This is the same zero.
            laid.rows[1][2] = if i % 8 < 4 { 0.0 } else { -0.0 };
        }
        let at = vec3((i % 10) as f32 * 0.2 - 1.0, 0.0, (i / 10) as f32 * 0.2);
        scene.add((mesh.clone(), Arc::new(material)), at);
    }
    let (mut device, target) = Notes::new();
    let mut painter = GpuPainter::new();
    paint(&mut painter, (&mut device, target), &mut scene, &view(4, 0)).unwrap();
    assert_eq!(painter.stats().calls, 4);
}

#[test]
fn triangles_are_counted() {
    let mut scene = Scene::new();
    let cube = Arc::new(Mesh::cuboid(1.0, 1.0, 1.0));
    scene.add((cube, gray()), Place::ORIGIN);
    let (mut device, target) = Notes::new();
    let mut painter = GpuPainter::new();
    paint(&mut painter, (&mut device, target), &mut scene, &view(4, 0)).unwrap();
    let right = Stats {
        calls: 1,
        shadow_calls: 0,
        triangles: 12,
    };
    assert_eq!(painter.stats(), right);
}
