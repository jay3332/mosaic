//! Paints scenes with a graphics card, through the devices of `mosaic_gpu`.

use std::collections::HashMap;

use mosaic_gpu::device::{
    Attribute, Buffer, BufferKind, Cull, Depth, Device, Draw as Call, Edge, Filter, Format, Layout,
    Load, Mix, Pass, Pipeline, PipelineInfo, Primitive, Shader, Spirv, Target, Texture,
    TextureInfo,
};
use mosaic_paint::IRect;

use crate::Error;
use crate::environment::{SHEET_ROWS, SHEET_WIDTH, TABLE_SIZE, TABLES};
use crate::frame::{Draw, Frame, Shadow};
use crate::material::{Cover, Material};
use crate::math::{Projection, to_half};
use crate::mesh::{Mesh, Vertex};
use crate::model::Pose;
use crate::scene::Scene;
use crate::shade::tables;
use crate::texture::{self, Laid};
use crate::view::{Background, View};

/// How many frames may be on their way at once without waiting for each other.
const FRAMES: usize = 3;
/// How many frames something stays in memory that isn't painted.
const KEPT: u64 = 120;
/// Canvases of other sizes than those of the last pictures are freed at once when all have more pixels than this. Somebody who makes a window larger
/// needs a new one for each step.
const MOST_PIXELS: u64 = 4096 * 2160;
/// Rows of the sheet with the numbers of lights and shadows.
const NUMBER_ROWS: usize = 8;
/// How much nearer the surfaces of something that isn't there completely are painted the second time, so that exactly those
/// are before their own distances: this part of the smallest distance in the picture, or of all of them if rays are parallel.
/// Numbers in between are rounded, which matters most for triangles that are nearly seen from the side.
const NEARER: f32 = 1.0 / (1 << 17) as f32;
/// The same as a part of all depths, if that is more: some steps of 24 bits, for what is very far away.
const STEPS: f32 = 1.0 / (1 << 21) as f32;

/// A shader in the language of this system's device. The others are left out. The second one leaves out holes.
macro_rules! shader {
    ($name:literal) => {
        if cfg!(target_vendor = "apple") {
            (
                ["", ""],
                include_str!(concat!(env!("OUT_DIR"), "/", $name, ".metal")),
            )
        } else {
            (
                [
                    include_str!(concat!(env!("OUT_DIR"), "/", $name, ".vert")),
                    include_str!(concat!(env!("OUT_DIR"), "/", $name, ".frag")),
                ],
                "",
            )
        }
    };
}

type Text = ([&'static str; 2], &'static str);
const SCENE: Text = shader!("scene");
const CASTER: Text = shader!("caster");
const BEHIND: Text = shader!("behind");
const HOLES: &str = "#define HOLES\n";
const SOLID: &str = "#define SOLID\n";
const TINT: &str = "#define TINT\n";
const SHADOW: &str = "#define SHADOW\n";
const FADING: &str = "#define FADING\n";

/// The shaders for Vulkan, which `ci/spirv.py` has made of the others.
const PACKED: &[u8] = if Spirv::ARE_USED {
    include_bytes!("packed.spv")
} else {
    &[]
};

/// Bytes of a vertex: positions, then normals, tangents and colors as short numbers around the places in textures.
const VERTEX: u32 = 52;
const SCENE_VERTEX: &[(Attribute, u32)] = &[
    (Attribute::Float(3), 0),
    (Attribute::Short(4), 12),
    (Attribute::Short(4), 20),
    (Attribute::Float(4), 28),
    (Attribute::Short(4), 44),
];
const CASTER_VERTEX: &[(Attribute, u32)] = &[
    (Attribute::Float(3), 0),
    (Attribute::Float(4), 28),
    (Attribute::Short(4), 44),
];
/// Bytes of one of many copies of a mesh, and of one that casts a shadow.
const COPY: u32 = 120;
const COPIES: &[(Attribute, u32)] = &[
    (Attribute::Float(4), 0),
    (Attribute::Float(4), 16),
    (Attribute::Float(4), 32),
    (Attribute::Float(4), 48),
    (Attribute::Float(4), 64),
    (Attribute::Float(4), 80),
    (Attribute::Float(4), 96),
    (Attribute::Uint(2), 112),
];
const CASTER_COPY: u32 = 64;
const CASTER_COPIES: &[(Attribute, u32)] = &[
    (Attribute::Float(4), 0),
    (Attribute::Float(4), 16),
    (Attribute::Float(4), 32),
    (Attribute::Float(4), 48),
];

/// Which pipeline a call needs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    /// Surfaces, and whether they have holes.
    Solid { holes: bool },
    /// Surfaces that things can be seen through.
    Clear,
    /// Colored glass: first a `Tint`, and then what is `Clear`. Without a color, glass is `Clear` too.
    Glass,
    /// The color that glass gives to what is behind it.
    Tint,
    /// Those with [`Cover::Shadow`].
    Shadow,
    /// Surfaces of something that isn't there completely, and whether they have holes. They are painted twice: first only
    /// their distances, and then what is nearest.
    Fading { holes: bool },
    /// What casts shadows, and whether it has holes.
    Caster { holes: bool },
    /// The environment.
    Behind,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct How {
    kind: Kind,
    cull: Sides,
    samples: u32,
}

/// Which sides of triangles are painted, as seen on the screen.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Sides {
    Both,
    Front,
    Back,
    /// Both, one after the other, for what can be seen through itself.
    BackThenFront,
    FrontThenBack,
}

impl Sides {
    /// What to paint after each other.
    fn passes(self) -> &'static [Self] {
        match self {
            Self::Both => &[Self::Both],
            Self::Front => &[Self::Front],
            Self::Back => &[Self::Back],
            Self::BackThenFront => &[Self::Back, Self::Front],
            Self::FrontThenBack => &[Self::Front, Self::Back],
        }
    }
}

/// Something that is on the device, and when it was needed last.
struct Kept<T> {
    it: T,
    used: u64,
}

struct Triangles {
    vertices: Buffer,
    indices: Buffer,
    /// Whether indices have 32 bits.
    large: bool,
    /// Every movement of the camera makes a new one.
    passing: bool,
    count: u32,
}

/// Where a picture is painted before the samples of its pixels are averaged.
struct Canvas {
    size: (u32, u32),
    samples: u32,
    /// None if there is one sample, because the result is painted on then.
    color: Option<Texture>,
    depth: Texture,
}

/// What `paint` took, for measurements.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stats {
    /// Draw calls for the picture.
    pub calls: u32,
    /// Draw calls for shadows.
    pub shadow_calls: u32,
    /// Triangles in both.
    pub triangles: u64,
}

/// Paints scenes with a device. One of these is enough for all scenes that are painted with the same one.
///
/// What it made goes away with the device, or with [`GpuPainter::trim`]: one that is dropped leaves everything on the device.
/// After the device was lost, a new one of these is needed.
#[derive(Default)]
pub struct GpuPainter {
    frame: u64,
    pipelines: HashMap<How, Pipeline>,
    /// Those that the device can't make, and why. Compiling takes long, so it isn't asked again in every frame.
    refused: HashMap<How, String>,
    meshes: HashMap<u64, Kept<Triangles>>,
    /// Vertices of meshes that were bent.
    poses: HashMap<u64, Kept<Buffer>>,
    textures: HashMap<u64, Kept<Texture>>,
    /// The sheets of environments. 0 is for scenes without one.
    sheets: HashMap<u64, Kept<Texture>>,
    /// Buffers for what changes with every frame, and their sizes.
    streams: [Vec<(Buffer, u32)>; FRAMES],
    /// How many of them this frame used.
    used: usize,
    canvases: Vec<Kept<Canvas>>,
    /// The depths of all shadows, and their size.
    shadows: Option<(Texture, u32)>,
    shadows_id: Option<u64>,
    stats: Stats,
}

impl Frame<'_> {
    /// The row of the projection that gives depths, also for things that are a bit nearer.
    fn depths(&self, is_nearer: bool) -> [f32; 4] {
        let [_, _, mut row, w] = self.to_screen.0;
        if is_nearer {
            // If far things look smaller, moving all of them by a part of the smallest distance changes only this number.
            row[3] -= NEARER * if self.ahead[3] != 0.0 { -row[3] } else { 1.0 };
            row = std::array::from_fn(|i| row[i] - STEPS * w[i]);
        }
        row
    }
}

/// Meshes in many places that are painted at once.
struct Group<'a> {
    first: Draw<'a>,
    how: (Kind, Sides),
    bytes: Vec<u8>,
    count: u32,
}

fn put(out: &mut Vec<u8>, numbers: &[f32]) {
    out.extend(numbers.iter().flat_map(|n| n.to_ne_bytes()));
}

fn vertices(list: &[Vertex]) -> Vec<u8> {
    let mut out = Vec::with_capacity(list.len() * VERTEX as usize);
    let short = |out: &mut Vec<u8>, v: [f32; 4]| {
        let whole = v.map(|v| (v * 32767.0).round() as i16);
        out.extend(whole.iter().flat_map(|n| n.to_ne_bytes()));
    };
    for v in list {
        put(&mut out, &v.at.array());
        short(&mut out, v.normal.with(0.0));
        short(&mut out, v.tangent);
        put(&mut out, &v.uv);
        out.extend(v.color.iter().flat_map(|n| n.to_ne_bytes()));
    }
    out
}

/// Which textures a material has. Meshes with the same ones can be painted at once.
fn textures(m: &Material) -> [Option<&Laid>; 3] {
    let t = &m.textures;
    [t.color.as_ref(), t.relief.as_ref(), t.glow.as_ref()]
}

fn same_textures(a: &Material, b: &Material) -> bool {
    let pairs = textures(a).into_iter().zip(textures(b));
    pairs.into_iter().all(|(a, b)| match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.texture.id() == b.texture.id() && a.rows == b.rows && a.second == b.second
        }
        _ => false,
    })
}

/// A number for the textures of a material: the same for the same ones, and hardly ever for others.
fn textures_key(m: &Material) -> u64 {
    let mut key = 0_u64;
    let mut add = |v: u64| key = (key.rotate_left(5) ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for laid in textures(m) {
        add(laid.map_or(0, |l| l.texture.id()));
        if let Some(laid) = laid {
            for v in laid.rows.as_flattened() {
                // There are two zeros, which are equal.
                add(u64::from((v + 0.0).to_bits()));
            }
            add(u64::from(laid.second));
        }
    }
    key
}

impl Draw<'_> {
    /// Its numbers for the shader, which explains them.
    fn copy(&self, out: &mut Vec<u8>) {
        let m = self.material;
        for row in self.world.rows() {
            put(out, &row);
        }
        put(out, &[0, 1, 2, 3].map(|i| m.color[i] * self.color[i]));
        put(out, &[m.roughness, m.metal, m.reflection, m.relief]);
        put(out, &m.glow.with(m.occlusion));
        let least = if let Cover::Cut(least) = m.cover {
            least
        } else {
            0.0
        };
        put(out, &[m.coat, m.coat_roughness, least, self.fade]);
        let t = &m.textures;
        let whole = m.cover == Cover::Whole;
        let bits = [
            m.plain,
            self.is_mirrored(),
            t.color.is_some(),
            t.relief.is_some(),
            t.glow.is_some(),
            t.color_has_occlusion,
            whole,
            matches!(m.cover, Cover::Cut(_)),
            m.cover == Cover::Add,
            m.both_sides,
            m.cover == Cover::Glass,
        ];
        let bits = bits
            .iter()
            .enumerate()
            .fold(0_u32, |all, (i, &bit)| all | u32::from(bit) << i);
        out.extend(self.lamps.to_ne_bytes());
        out.extend(bits.to_ne_bytes());
    }

    fn caster_copy(&self, out: &mut Vec<u8>) {
        let m = self.material;
        for row in self.world.rows() {
            put(out, &row);
        }
        // With 0 there are no holes, and with less than that only a part of it is there.
        let least = match m.cover {
            Cover::Whole => 0.0,
            Cover::Cut(least) => least.max(0.0),
            _ => -1.0,
        };
        let texture = m.textures.color.is_some() && !m.textures.color_has_occlusion;
        let opacity = m.color[3] * self.color[3];
        put(out, &[opacity, least, f32::from(texture), self.fade]);
    }

    /// How it is painted in a picture.
    fn how(&self) -> (Kind, Sides) {
        let holes = matches!(self.material.cover, Cover::Cut(_));
        let kind = match self.material.cover {
            Cover::Glass if !self.is_gray() => Kind::Glass,
            Cover::Shadow => Kind::Shadow,
            Cover::Partly | Cover::Add | Cover::Glass => Kind::Clear,
            _ if self.layer != 0 => Kind::Fading { holes },
            _ if self.fade < 1.0 => Kind::Clear,
            _ => Kind::Solid { holes },
        };
        let through = self.is_seen_through_itself();
        let sides = match (self.material.both_sides, through, self.is_mirrored()) {
            (false, _, false) => Sides::Front,
            (false, _, true) => Sides::Back,
            (true, false, _) => Sides::Both,
            (true, true, false) => Sides::BackThenFront,
            (true, true, true) => Sides::FrontThenBack,
        };
        (kind, sides)
    }

    /// How it is painted as a light sees it.
    fn how_casting(&self) -> (Kind, Sides) {
        let holes = self.casts_holes();
        let sides = match self.casting() {
            0 => Sides::Both,
            1 => Sides::Front,
            _ => Sides::Back,
        };
        (Kind::Caster { holes }, sides)
    }

    /// Whether light that goes through it keeps its color.
    fn is_gray(&self) -> bool {
        let m = self.material;
        let [r, g, b] = [0, 1, 2].map(|i| m.color[i] * self.color[i]);
        r == g && g == b && m.textures.color.is_none() && !self.mesh.is_colored()
    }
}

impl<'a> Group<'a> {
    /// What has to be painted for it, in this order.
    fn passes(&self, samples: u32) -> impl Iterator<Item = How> + use<> {
        let (kind, sides) = self.how;
        let kinds = match kind {
            Kind::Glass => [Some(Kind::Tint), Some(Kind::Clear)],
            kind => [Some(kind), None],
        };
        let of = move |&cull: &Sides| {
            let how = move |kind| How {
                kind,
                cull,
                samples,
            };
            kinds.into_iter().flatten().map(how)
        };
        sides.passes().iter().flat_map(of)
    }

    fn new(first: Draw<'a>, how: (Kind, Sides)) -> Self {
        Self {
            first,
            how,
            bytes: Vec::new(),
            count: 0,
        }
    }

    /// How many triangles one of its passes has.
    fn triangles(&self) -> u64 {
        u64::from(self.count) * self.first.mesh.triangles() as u64
    }

    /// Whether something can be painted together with it.
    fn takes(&self, draw: &Draw, how: (Kind, Sides), with_textures: bool) -> bool {
        // All passes for one thing have to be done before something is in front of it.
        self.how == how
            && self.passes(1).count() == 1
            && self.first.mesh.id() == draw.mesh.id()
            && self.first.pose.map(|p| p.id) == draw.pose.map(|p| p.id)
            && (!with_textures || same_textures(self.first.material, draw.material))
    }
}

/// Puts what can be painted at once together. The order of the first ones stays, or that of all if it matters.
fn grouped<'a>(
    draws: impl IntoIterator<Item = Draw<'a>>,
    ordered: bool,
    how: impl Fn(&Draw<'a>) -> (Kind, Sides),
    copy: impl Fn(&Draw<'a>, &mut Vec<u8>),
) -> Vec<Group<'a>> {
    let mut groups: Vec<Group> = Vec::new();
    // Where groups with a mesh and textures are. Those that are bent are different meshes. There can be as many as things.
    let mut places: HashMap<(u64, u64, u64), Vec<usize>> = HashMap::new();
    for draw in draws {
        let how = how(&draw);
        let with_textures = !matches!(how.0, Kind::Caster { holes: false });
        let takes = |i: &usize| groups[*i].takes(&draw, how, with_textures);
        // Often the same comes several times in a row.
        let mut found = groups.len().checked_sub(1).filter(takes);
        if found.is_none() && !ordered {
            let textures = if with_textures {
                textures_key(draw.material)
            } else {
                0
            };
            let key = (draw.mesh.id(), draw.pose.map_or(0, |p| p.id), textures);
            let places = places.entry(key).or_default();
            found = places.iter().copied().find(takes);
            if found.is_none() {
                places.push(groups.len());
            }
        }
        let index = found.unwrap_or(groups.len());
        if index == groups.len() {
            groups.push(Group::new(draw, how));
        }
        copy(&draw, &mut groups[index].bytes);
        groups[index].count += 1;
    }
    groups
}

/// Four numbers as those of the sheet: 11, 11 and 10 bits of each in one texel's number, which has exactly as many.
fn exact(out: &mut Vec<u8>, numbers: &[[f32; 4]]) {
    for v in numbers.iter().flatten() {
        let bits = v.to_bits();
        for part in [bits & 2047, bits >> 11 & 2047, bits >> 22] {
            out.extend(to_half(part as f32).to_ne_bytes());
        }
    }
}

impl GpuPainter {
    /// With nothing on the device yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// What the last picture took.
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Has to be called once before the pictures of every frame. Frees what wasn't needed for some time.
    pub fn begin_frame(&mut self, device: &mut dyn Device) {
        self.frame += 1;
        self.used = 0;
        let now = self.frame;
        let old = |used: u64| used + KEPT < now;
        self.meshes.retain(|_, m| {
            let gone = old(m.used) || m.it.passing && m.used + 1 < now;
            if gone {
                device.free_buffer(m.it.vertices);
                device.free_buffer(m.it.indices);
            }
            !gone
        });
        // Every movement makes a new one.
        self.poses.retain(|_, p| {
            let gone = p.used + 1 < now;
            if gone {
                device.free_buffer(p.it);
            }
            !gone
        });
        for list in [&mut self.textures, &mut self.sheets] {
            list.retain(|_, t| {
                if old(t.used) {
                    device.free_texture(t.it);
                }
                !old(t.used)
            });
        }
        let pixels = |c: &Kept<Canvas>| u64::from(c.it.size.0) * u64::from(c.it.size.1);
        let is_much = self.canvases.iter().map(pixels).sum::<u64>() > MOST_PIXELS;
        let old = |used: u64| old(used) || is_much && used + 1 < now;
        self.canvases.retain(|c| {
            if old(c.used) {
                device.free_texture(c.it.depth);
                if let Some(color) = c.it.color {
                    device.free_texture(color);
                }
            }
            !old(c.used)
        });
    }

    /// Frees everything, for example because the program is in the background. The next picture makes it again.
    pub fn trim(&mut self, device: &mut dyn Device) {
        let frame = self.frame;
        self.frame = u64::MAX - 1;
        self.begin_frame(device);
        for pipeline in self.pipelines.drain() {
            device.free_pipeline(pipeline.1);
        }
        self.refused.clear();
        for (buffer, _) in self.streams.iter_mut().flat_map(|s| s.drain(..)) {
            device.free_buffer(buffer);
        }
        if let Some((depth, _)) = self.shadows.take() {
            device.free_texture(depth);
        }
        self.shadows_id = None;
        self.frame = frame;
    }

    /// Paints a scene onto a texture with the size of the view and [`Format::Rgba8`].
    ///
    /// # Errors
    /// If the device can't make a pipeline.
    pub fn paint(
        &mut self,
        device: &mut dyn Device,
        scene: &mut Scene,
        view: &View,
        target: Texture,
    ) -> Result<(), Error> {
        scene.prepare(view);
        let mut view = *view;
        let info = device.info();
        view.quality.shadows = view.quality.shadows.min(info.max_texture);
        view.quality.samples = view.quality.samples.min(info.max_samples);
        let frame = Frame::new(scene, &view);
        self.stats = Stats::default();
        self.make_shadows(device, &frame)?;
        let sheet = self.sheet(device, &frame);

        let samples = frame.view.quality.samples;
        let looks = frame.view.quality.shadow_samples as f32;
        let mut groups: Vec<Group> = Vec::new();
        // What to paint after each other: the group, how, how often it looks at shadows, and whether it is a bit nearer.
        let mut calls: Vec<(usize, How, (f32, bool))> = Vec::new();
        let clear = frame.clear.chunk_by(|a, b| a.layer == b.layer);
        for (i, list) in std::iter::once(&frame.solid[..]).chain(clear).enumerate() {
            let is_fading = list.first().is_some_and(|d| d.layer != 0);
            let rounds: &[_] = if is_fading {
                &[(-1.0, false), (looks, true)]
            } else {
                &[(looks, false)]
            };
            // Where only the nearest surface can be seen, it doesn't matter what comes first.
            let ordered = i > 0 && !is_fading;
            let list = grouped(list.iter().copied(), ordered, Draw::how, Draw::copy);
            for &round in rounds {
                for (k, g) in list.iter().enumerate() {
                    let own = g.passes(samples);
                    calls.extend(own.map(|how| (groups.len() + k, how, round)));
                }
            }
            groups.extend(list);
        }
        // Everything has to be there before the pass begins.
        let copies = self.stream(device, groups.iter().map(|g| &g.bytes[..]));
        for g in &groups {
            self.prepare(device, &g.first);
        }
        for &(_, how, _) in &calls {
            self.pipeline(device, how)?;
        }
        let behind = How {
            kind: Kind::Behind,
            cull: Sides::Both,
            samples,
        };
        let around = match frame.view.background {
            Background::Environment(blur) if frame.around.is_some() => Some(blur),
            _ => None,
        };
        if around.is_some() {
            self.pipeline(device, behind)?;
        }

        let size = (frame.view.width, frame.view.height);
        let canvas = self.canvas(device, size, samples);
        let area = IRect {
            left: 0,
            top: 0,
            right: size.0 as i32,
            bottom: size.1 as i32,
        };
        let color = match frame.view.background {
            Background::Clear => [0.0; 4],
            Background::Color([r, g, b, a]) => [r * a, g * a, b * a, a],
            Background::Environment(_) => [0.0, 0.0, 0.0, 1.0],
        };
        let (paint_on, depth) = (canvas.color, canvas.depth);
        device.begin(&Pass {
            target: Some(Target::Texture(paint_on.unwrap_or(target))),
            depth: Some(depth),
            resolve: paint_on.map(|_| target),
            load: Load::Clear(color),
            area,
        });
        let shadows = self.shadows.map(|s| s.0);
        let mut uniforms = [[0.0; 4]; 13];
        if let Some(blur) = around {
            self.behind(device, &frame, blur, sheet, area, self.pipelines[&behind]);
        }
        uniforms[..4].copy_from_slice(&frame.to_screen.0);
        uniforms[4] = frame.ahead;
        uniforms[5] = around_numbers(&frame);
        let has_around = f32::from(frame.around.is_some());
        for (i, how, (looks, is_nearer)) in calls {
            let g = &groups[i];
            // Every name that the shader has gets a texture, also if it doesn't look at it. One of an earlier call could be
            // painted on now, and browsers don't draw then.
            let mut own = [Some(sheet); 5];
            own[4] = shadows.or(own[4]);
            for (i, laid) in textures(g.first.material).into_iter().enumerate() {
                if let Some(laid) = laid {
                    own[i] = self.textures.get(&laid.texture.id()).map(|t| t.it);
                    lay(&mut uniforms[7 + 2 * i..], laid);
                }
            }
            uniforms[2] = frame.depths(is_nearer);
            uniforms[6] = [looks, frame.lamps.len() as f32, has_around, 0.0];
            let copies = (copies.0, copies.1[i]);
            self.call(device, g, how, &uniforms, &own, copies, area);
            self.stats.calls += 1;
            self.stats.triangles += g.triangles();
        }
        device.end();
        Ok(())
    }

    /// Paints what is behind everything.
    fn behind(
        &self,
        device: &mut dyn Device,
        frame: &Frame,
        blur: f32,
        sheet: Texture,
        area: IRect,
        pipeline: Pipeline,
    ) {
        let (w, h) = (area.right as f32, area.bottom as f32);
        let [middle, to_right, to_top] = frame.view.window();
        let wide = frame.ahead[3];
        device.draw(&Call {
            pipeline,
            uniforms: &[
                [w, h, wide, blur.clamp(0.0, 1.0)],
                to_right.with(0.0),
                (-to_top).with(0.0),
                // All rays are parallel to the first one, or go through what is one unit ahead.
                if wide != 0.0 {
                    middle.with(0.0)
                } else {
                    frame.ahead
                },
                [0.0; 4],
                around_numbers(frame),
            ],
            textures: &[None, None, None, Some(sheet)],
            buffers: &[],
            indices: None,
            clip: area,
            count: 4,
            instances: 1,
        });
    }

    /// Draws a group.
    #[allow(clippy::too_many_arguments)]
    fn call(
        &self,
        device: &mut dyn Device,
        g: &Group,
        how: How,
        uniforms: &[[f32; 4]],
        textures: &[Option<Texture>],
        copies: (Buffer, u32),
        clip: IRect,
    ) {
        let (Some(mesh), Some(&pipeline)) = (
            self.meshes.get(&g.first.mesh.id()),
            self.pipelines.get(&how),
        ) else {
            return;
        };
        let pose = g.first.pose.and_then(|p| self.poses.get(&p.id));
        let vertices = pose.map_or(mesh.it.vertices, |p| p.it);
        device.draw(&Call {
            pipeline,
            uniforms,
            textures,
            buffers: &[(vertices, 0), copies],
            indices: Some((mesh.it.indices, 0, mesh.it.large)),
            clip,
            count: mesh.it.count,
            instances: g.count,
        });
    }

    /// Makes sure that the mesh and the textures of something are on the device.
    fn prepare(&mut self, device: &mut dyn Device, draw: &Draw) {
        self.mesh(device, draw.mesh);
        if let Some(pose) = draw.pose {
            self.pose(device, pose);
        }
        for laid in textures(draw.material).into_iter().flatten() {
            self.texture(device, &laid.texture);
        }
    }

    fn mesh(&mut self, device: &mut dyn Device, mesh: &Mesh) {
        let now = self.frame;
        if let Some(m) = self.meshes.get_mut(&mesh.id()) {
            m.used = now;
            return;
        }
        let bytes = vertices(mesh.vertices());
        let vertices = device.buffer(BufferKind::Vertices, bytes.len() as u32);
        device.write_buffer(vertices, 0, &bytes);
        // In WebGL 2, the largest number of 16 bits isn't a vertex: it always begins something new.
        let large = mesh.vertices().len() > 65_535;
        let bytes: Vec<u8> = if large {
            mesh.indices()
                .iter()
                .flat_map(|i| i.to_ne_bytes())
                .collect()
        } else {
            let short = mesh.indices().iter().map(|&i| i as u16);
            short.flat_map(u16::to_ne_bytes).collect()
        };
        let indices = device.buffer(BufferKind::Indices, bytes.len() as u32);
        device.write_buffer(indices, 0, &bytes);
        let it = Triangles {
            vertices,
            indices,
            large,
            passing: mesh.passing,
            count: mesh.indices().len() as u32,
        };
        self.meshes.insert(mesh.id(), Kept { it, used: now });
    }

    fn pose(&mut self, device: &mut dyn Device, pose: &Pose) {
        let now = self.frame;
        if let Some(p) = self.poses.get_mut(&pose.id) {
            p.used = now;
            return;
        }
        let bytes = vertices(&pose.vertices);
        let it = device.buffer(BufferKind::Vertices, bytes.len() as u32);
        device.write_buffer(it, 0, &bytes);
        self.poses.insert(pose.id, Kept { it, used: now });
    }

    fn texture(&mut self, device: &mut dyn Device, texture: &texture::Texture) {
        let now = self.frame;
        if let Some(t) = self.textures.get_mut(&texture.id()) {
            t.used = now;
            return;
        }
        let (width, height) = texture.size();
        let it = device.texture(&TextureInfo {
            filter: if texture.sharp {
                Filter::Nearest
            } else {
                Filter::Mipmaps
            },
            edges: texture.edges.map(|e| match e {
                texture::Edge::Hold => Edge::Hold,
                texture::Edge::Repeat => Edge::Repeat,
                texture::Edge::Mirror => Edge::Mirror,
            }),
            levels: texture.levels.len() as u32,
            ..TextureInfo::new(width, height, Format::Rgba8)
        });
        for (i, level) in texture.levels.iter().enumerate() {
            let area = whole(level.width, level.height);
            device.write_texture(it, i as u32, area, level.pixels.as_flattened());
        }
        self.textures.insert(texture.id(), Kept { it, used: now });
    }

    /// The sheet with the environment, and the numbers of lights and shadows.
    fn sheet(&mut self, device: &mut dyn Device, frame: &Frame) -> Texture {
        let now = self.frame;
        let id = frame.around.map_or(0, |(e, ..)| e.id());
        let kept = self.sheets.entry(id).or_insert_with(|| {
            let mut texels = vec![[0_u16; 4]; SHEET_WIDTH * SHEET_ROWS];
            if let Some((e, ..)) = frame.around {
                for (texel, light) in texels.iter_mut().zip(e.sheet()) {
                    let [r, g, b] = light.array().map(to_half);
                    *texel = [r, g, b, 0];
                }
            }
            for (i, numbers) in tables().iter().enumerate() {
                let (x, y) = (i % TABLE_SIZE, i / TABLE_SIZE);
                for (table, half) in TABLES.iter().zip(numbers.as_chunks::<4>().0) {
                    texels[(table.1 + y) * SHEET_WIDTH + table.0 + x] = half.map(to_half);
                }
            }
            let it = device.texture(&TextureInfo::new(
                SHEET_WIDTH as u32,
                (SHEET_ROWS + NUMBER_ROWS) as u32,
                Format::Rgba16f,
            ));
            let bytes: Vec<u8> = texels
                .iter()
                .flatten()
                .flat_map(|h| h.to_ne_bytes())
                .collect();
            let area = whole(SHEET_WIDTH as u32, SHEET_ROWS as u32);
            device.write_texture(it, 0, area, &bytes);
            Kept { it, used: now }
        });
        kept.used = now;
        let mut bytes = Vec::new();
        for l in &frame.lamps {
            exact(&mut bytes, &[l.kind, l.at, l.light, l.to, l.right]);
        }
        for s in &frame.shadows {
            exact(&mut bytes, &[s.right, s.up, s.ahead, s.scale, s.tile]);
        }
        let row = SHEET_WIDTH * 8;
        let rows = bytes.len().div_ceil(row).min(NUMBER_ROWS);
        if rows > 0 {
            bytes.resize(rows * row, 0);
            let area = IRect {
                left: 0,
                top: SHEET_ROWS as i32,
                right: SHEET_WIDTH as i32,
                bottom: (SHEET_ROWS + rows) as i32,
            };
            device.write_texture(kept.it, 0, area, &bytes);
        }
        kept.it
    }

    /// Writes some lists into one buffer of this frame, and gives the places where they start.
    fn stream<'b>(
        &mut self,
        device: &mut dyn Device,
        parts: impl Iterator<Item = &'b [u8]>,
    ) -> (Buffer, Vec<u32>) {
        let mut all = Vec::new();
        let mut places = Vec::new();
        for part in parts {
            places.push(all.len() as u32);
            all.extend_from_slice(part);
        }
        let list = &mut self.streams[(self.frame % FRAMES as u64) as usize];
        let needed = (all.len() as u32).max(1024);
        let i = self.used;
        self.used += 1;
        if i >= list.len() {
            let size = needed.next_power_of_two();
            list.push((device.buffer(BufferKind::Stream, size), size));
        } else if list[i].1 < needed {
            device.free_buffer(list[i].0);
            let size = needed.next_power_of_two();
            list[i] = (device.buffer(BufferKind::Stream, size), size);
        }
        device.write_buffer(list[i].0, 0, &all);
        (list[i].0, places)
    }

    fn canvas(&mut self, device: &mut dyn Device, size: (u32, u32), samples: u32) -> &Canvas {
        let now = self.frame;
        let found = self
            .canvases
            .iter()
            .position(|c| c.it.size == size && c.it.samples == samples);
        let i = found.unwrap_or_else(|| {
            let mut make = |format| {
                device.texture(&TextureInfo {
                    samples,
                    filter: Filter::Nearest,
                    ..TextureInfo::new(size.0, size.1, format)
                })
            };
            let color = (samples > 1).then(|| make(Format::Rgba8));
            let depth = make(Format::Depth);
            self.canvases.push(Kept {
                it: Canvas {
                    size,
                    samples,
                    color,
                    depth,
                },
                used: now,
            });
            self.canvases.len() - 1
        });
        self.canvases[i].used = now;
        &self.canvases[i].it
    }

    /// Paints what all lights see, unless it is there already.
    fn make_shadows(&mut self, device: &mut dyn Device, frame: &Frame) -> Result<(), Error> {
        if frame.shadows.is_empty() {
            return Ok(());
        }
        let size = frame.shadow_size;
        let id = Some(frame.shadows_id());
        if self.shadows_id == id {
            return Ok(());
        }
        if self.shadows.is_none_or(|s| s.1 != size) {
            if let Some((depth, _)) = self.shadows.take() {
                device.free_texture(depth);
            }
            let depth = device.texture(&TextureInfo {
                filter: Filter::Nearest,
                ..TextureInfo::new(size, size, Format::Depth)
            });
            self.shadows = Some((depth, size));
            // Nothing is on it yet, also if the device refuses something before that.
            self.shadows_id = None;
        }
        let lists: Vec<(&Shadow, Vec<Group>)> = frame
            .shadows
            .iter()
            .zip(&frame.casters)
            .filter(|(s, _)| !s.is_empty())
            .map(|(s, on)| {
                let on = on.iter().map(|&i| frame.caster(s, i));
                (s, grouped(on, false, Draw::how_casting, Draw::caster_copy))
            })
            .collect();
        let all = || lists.iter().flat_map(|(_, groups)| groups);
        let copies = self.stream(device, all().map(|g| &g.bytes[..]));
        for g in all() {
            self.prepare(device, &g.first);
            self.pipeline(
                device,
                How {
                    kind: g.how.0,
                    cull: g.how.1,
                    samples: 1,
                },
            )?;
        }
        let Some((depth, _)) = self.shadows else {
            return Ok(());
        };
        device.begin(&Pass {
            target: None,
            depth: Some(depth),
            resolve: None,
            load: Load::Discard,
            area: whole(size, size),
        });
        let mut places = copies.1.into_iter();
        for (shadow, groups) in &lists {
            let [x, y, own, _] = shadow.tile;
            let k = 1.0 / size as f32;
            let tile = [
                (2.0 * x + own) * k - 1.0,
                1.0 - (2.0 * y + own) * k,
                own * k,
                own * k,
            ];
            let clip = IRect {
                left: x as i32,
                top: y as i32,
                right: (x + own) as i32,
                bottom: (y + own) as i32,
            };
            let Projection(rows) = shadow.projection();
            for (g, place) in groups.iter().zip(&mut places) {
                let mut uniforms = [[0.0; 4]; 7];
                uniforms[..4].copy_from_slice(&rows);
                uniforms[4] = tile;
                let mut texture = None;
                if let Some(laid) = &g.first.material.textures.color {
                    texture = self.textures.get(&laid.texture.id()).map(|t| t.it);
                    lay(&mut uniforms[5..], laid);
                }
                let how = How {
                    kind: g.how.0,
                    cull: g.how.1,
                    samples: 1,
                };
                self.call(
                    device,
                    g,
                    how,
                    &uniforms,
                    &[texture],
                    (copies.0, place),
                    clip,
                );
                self.stats.shadow_calls += 1;
                self.stats.triangles += g.triangles();
            }
        }
        device.end();
        self.shadows_id = id;
        Ok(())
    }

    /// Makes a pipeline when it is needed for the first time.
    fn pipeline(&mut self, device: &mut dyn Device, how: How) -> Result<(), Error> {
        if self.pipelines.contains_key(&how) {
            return Ok(());
        }
        if let Some(reason) = self.refused.get(&how) {
            return Err(Error::Device(reason.clone()));
        }
        let (text, layouts): (Text, &[Layout]) = match how.kind {
            Kind::Caster { .. } => (
                CASTER,
                &[
                    Layout {
                        stride: VERTEX,
                        instances: false,
                        attributes: CASTER_VERTEX,
                    },
                    Layout {
                        stride: CASTER_COPY,
                        instances: true,
                        attributes: CASTER_COPIES,
                    },
                ],
            ),
            Kind::Behind => (BEHIND, &[]),
            _ => (
                SCENE,
                &[
                    Layout {
                        stride: VERTEX,
                        instances: false,
                        attributes: SCENE_VERTEX,
                    },
                    Layout {
                        stride: COPY,
                        instances: true,
                        attributes: COPIES,
                    },
                ],
            ),
        };
        let ([vertex, fragment], metal) = text;
        let holes = match how.kind {
            Kind::Solid { holes: true }
            | Kind::Fading { holes: true }
            | Kind::Caster { holes: true } => HOLES,
            _ => "",
        };
        let more = match how.kind {
            Kind::Solid { .. } => SOLID,
            Kind::Tint => TINT,
            Kind::Shadow => SHADOW,
            Kind::Fading { .. } => FADING,
            _ => "",
        };
        let before = [holes, more].concat();
        let fragment = [&before[..], fragment].concat();
        // The places of both parts in that file.
        let (corners, pixels) = match how.kind {
            Kind::Clear | Kind::Glass => (0, Some(1)),
            Kind::Solid { holes: false } => (0, Some(2)),
            Kind::Solid { holes: true } => (0, Some(3)),
            Kind::Tint => (0, Some(4)),
            Kind::Shadow => (0, Some(5)),
            Kind::Fading { holes: false } => (0, Some(6)),
            Kind::Fading { holes: true } => (0, Some(7)),
            Kind::Caster { holes: false } => (8, None),
            Kind::Caster { holes: true } => (9, Some(10)),
            Kind::Behind => (11, Some(12)),
        };
        let mix = match how.kind {
            Kind::Clear | Kind::Shadow | Kind::Fading { .. } => Mix::Over,
            Kind::Tint => Mix::Times,
            _ => Mix::Replace,
        };
        let pipeline = device
            .pipeline(&PipelineInfo {
                shader: Shader {
                    glsl: [vertex, &fragment],
                    metal: &[&before, metal],
                    spirv: Spirv::Packed(PACKED, corners, pixels),
                },
                layouts,
                primitive: if how.kind == Kind::Behind {
                    Primitive::Strip
                } else {
                    Primitive::Triangles
                },
                mix,
                depth: match how.kind {
                    // The environment comes first, and everything else covers it.
                    Kind::Behind | Kind::Clear | Kind::Tint | Kind::Shadow => Depth::Test,
                    _ => Depth::Nearer,
                },
                cull: match how.cull {
                    Sides::Front => Cull::Back,
                    Sides::Back => Cull::Front,
                    _ => Cull::None,
                },
                format: if let Kind::Caster { .. } = how.kind {
                    None
                } else {
                    Some(Format::Rgba8)
                },
                samples: how.samples,
            })
            .map_err(|reason| {
                self.refused.insert(how, reason.clone());
                Error::Device(reason)
            })?;
        self.pipelines.insert(how, pipeline);
        Ok(())
    }
}

fn whole(width: u32, height: u32) -> IRect {
    IRect {
        left: 0,
        top: 0,
        right: width as i32,
        bottom: height as i32,
    }
}

/// How strong the light from all around is, how it is turned, and the exposure.
fn around_numbers(frame: &Frame) -> [f32; 4] {
    let (strength, (sin, cos)) = frame.around.map_or((0.0, (0.0, 1.0)), |(_, s, t)| (s, t));
    [strength, sin, cos, frame.view.exposure]
}

/// Where a texture lies, in two rows.
fn lay(uniforms: &mut [[f32; 4]], laid: &Laid) {
    let [[a, b, c], [d, e, f]] = laid.rows;
    uniforms[0] = [a, b, c, f32::from(laid.second)];
    uniforms[1] = [d, e, f, 0.0];
}
