//! Sending a recorded picture to the device.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};

use mosaic_paint::IRect;

use crate::blur::{self, From, Job};
use crate::canvas::Canvas;
use crate::damage;
use crate::device::{
    Attribute, Buffer, BufferKind, Cull, Depth, Device, Draw, Filter, Format, Info, Layout, Load,
    Mix, Pass, Pipeline, PipelineInfo, Primitive, Shader, Spirv, Target, Texture, TextureInfo,
};
use crate::record::{Combine, Extra, HARD, Layer, Plain, Quad, Recorder, Uses, bytes};
use crate::sheet::Sheet;

/// Texels per row of the texture with numbers for shaders.
const DATA_WIDTH: u32 = 1024;
/// How many frames may be on their way at once without waiting for each other.
const FRAMES: usize = 3;

/// The shaders for Vulkan, which `ci/spirv.py` has made of the others.
const PACKED: &[u8] = if Spirv::ARE_USED {
    include_bytes!("shaders/packed.spv")
} else {
    &[]
};

/// A shader in the language of this system's device. The others are left out.
macro_rules! shader {
    ($name:literal, $spirv:expr) => {
        if cfg!(target_vendor = "apple") {
            Shader {
                glsl: ["", ""],
                metal: &[include_str!(concat!(env!("OUT_DIR"), "/", $name, ".metal"))],
                spirv: Spirv::None,
            }
        } else {
            Shader {
                glsl: [
                    include_str!(concat!(env!("OUT_DIR"), "/", $name, ".vert")),
                    include_str!(concat!(env!("OUT_DIR"), "/", $name, ".frag")),
                ],
                metal: &[],
                spirv: $spirv,
            }
        }
    };
}

const QUAD: Shader = shader!("quad", Spirv::Packed(PACKED, 0, Some(1)));
const BLUR: Shader = shader!("blur", Spirv::Packed(PACKED, 3, Some(4)));
/// Comes before a shader for quads that see what is behind them.
const BEHIND: &str = "#define BEHIND\n";
/// The same for Vulkan.
const QUAD_BEHIND: Spirv = Spirv::Packed(PACKED, 0, Some(2));

const QUAD_LAYOUT: Layout = Layout {
    stride: size_of::<Quad>() as u32,
    instances: true,
    attributes: &[
        (Attribute::Short(4), 0),
        (Attribute::Float(4), 8),
        (Attribute::Float(2), 24),
        (Attribute::Color, 32),
        (Attribute::Uint(3), 36),
    ],
};

/// What a frame took, for measurements.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stats {
    /// Draw calls.
    pub draws: u32,
    /// Changes of what is painted on, and clears.
    pub passes: u32,
    /// Rectangles.
    pub quads: u32,
    /// Bytes that went to the device: quads, numbers for shaders, masks and pictures.
    pub bytes: usize,
    /// Pixels that shaders computed, not counting blurs. Compared to the pixels of the picture, this is the overdraw. Only
    /// counted after [`Renderer::count_pixels`], since it takes time.
    pub pixels: u64,
    /// Pixels that were computed to blur.
    pub blurred: u64,
}

impl Stats {
    /// Whether nothing was painted.
    pub fn is_empty(&self) -> bool {
        self.passes == 0
    }
}

/// Places that are much too large for so many frames are replaced by smaller ones.
const PATIENCE: u32 = 120;

/// Something that is sent again only when it has changed.
struct Ring<T, N> {
    now: Vec<T>,
    before: Vec<T>,
    names: [Option<(N, u32)>; FRAMES],
    at: usize,
    /// For how many frames there has been much more room than needed.
    idle: u32,
}

impl<T: Plain, N: Copy> Ring<T, N> {
    fn new() -> Self {
        Self {
            now: Vec::new(),
            before: Vec::new(),
            names: [None; FRAMES],
            at: 0,
            idle: 0,
        }
    }

    /// What is on the device, if it is right.
    fn same(&self) -> Option<N> {
        let name = self.names[self.at]?.0;
        (bytes(&self.now) == bytes(&self.before)).then_some(name)
    }

    /// Goes on to the next place to use. What is in `now` counts as sent, and is in `before`.
    fn next(&mut self) {
        std::mem::swap(&mut self.now, &mut self.before);
        self.at = (self.at + 1) % FRAMES;
    }

    /// Whether the place that is next has to be replaced for something that needs `room`, at least `least`.
    fn is_wrong(&mut self, room: u32, least: u32) -> bool {
        let much = room.max(least).saturating_mul(4);
        let is_large = |name: &Option<(N, u32)>| name.is_some_and(|(_, has)| has > much);
        self.idle = if self.names.iter().any(is_large) {
            self.idle + 1
        } else {
            0
        };
        let name = &self.names[self.at];
        name.is_none_or(|(_, has)| has < room) || self.idle > PATIENCE && is_large(name)
    }

    /// Forgets everything, and says what has to be freed.
    fn clear(&mut self) -> impl Iterator<Item = N> + use<T, N> {
        std::mem::replace(self, Self::new())
            .names
            .into_iter()
            .flatten()
            .map(|n| n.0)
    }
}

/// Gives back memory of a list that is much too long.
fn shrink<T>(list: &mut Vec<T>, least: usize) {
    if list.capacity() > list.len().max(least).saturating_mul(8) {
        list.shrink_to(list.len().max(least) * 2);
    }
}

/// Which program a draw needs.
#[derive(Clone, Copy)]
enum Program {
    Over,
    Plus,
    Screen,
    Behind,
    Blur,
}

impl Program {
    #[cfg(any(test, not(target_arch = "wasm32")))]
    const ALL: [Self; 5] = [
        Self::Over,
        Self::Plus,
        Self::Screen,
        Self::Behind,
        Self::Blur,
    ];
}

/// Paints on a device.
///
/// ```no_run
/// # fn paint(device: Box<dyn mosaic_gpu::Device>) -> Result<(), String> {
/// use mosaic_gpu::{Load, Renderer, Target};
/// use mosaic_paint::{Color, IRect, Painter, Rect};
///
/// let mut renderer = Renderer::new(device)?;
/// let all = IRect::new(0, 0, 640, 480);
/// let mut canvas = renderer.paint(640, 480, all);
/// canvas.fill_rect(Rect::new(10.0, 10.0, 80.0, 30.0), Color::WHITE);
/// drop(canvas);
/// renderer.finish(Target::Window(640, 480), &[all], Load::Clear([0.0; 4]));
/// # Ok(())
/// # }
/// ```
pub struct Renderer {
    device: Box<dyn Device>,
    r: Recorder,
    pipelines: [Option<Pipeline>; 5],
    /// Which of them the device has refused.
    refused: [bool; 5],
    /// Something to look at where a shader needs a texture but won't use it.
    blank: Texture,
    quads: Ring<Quad, Buffer>,
    data: Ring<[f32; 4], Texture>,
    layers: [Sheet; 2],
    behind: Sheet,
    blurs: blur::Sheets,
    jobs: Vec<Job>,
    /// For each depth, the jobs that blur its layers.
    rounds: Vec<std::ops::Range<usize>>,
    /// The layers that are painted, by depth.
    order: Vec<u32>,
    /// For each depth, where it starts in `order`.
    starts: Vec<usize>,
    /// The rectangles that are painted.
    parts: Vec<IRect>,
    size: (u32, u32),
    /// Whether a picture was started that isn't finished.
    is_open: bool,
    stats: Stats,
    /// Whether [`Stats::pixels`] is wanted.
    counts: bool,
    /// Whether [`Renderer::stops`] is wanted.
    watches: bool,
    error: Option<String>,
}

/// Lists the layers that are used by their depth, and where each depth starts, followed by the end.
fn sort(layers: &[Layer], order: &mut Vec<u32>, starts: &mut Vec<usize>) {
    starts.clear();
    let all = layers.iter().enumerate().filter(|(_, l)| l.used);
    for (_, layer) in all.clone() {
        let depth = layer.depth as usize;
        if starts.len() < depth + 2 {
            starts.resize(depth + 2, 0);
        }
        starts[depth] += 1;
    }
    let mut end = 0;
    for start in starts.iter_mut() {
        end += *start;
        *start = end;
    }
    order.clear();
    order.resize(end, 0);
    for (i, layer) in all.rev() {
        let start = &mut starts[layer.depth as usize];
        *start -= 1;
        order[*start] = i as u32;
    }
}

/// A pass, which starts when there is something to draw.
struct Painting {
    pass: Pass,
    open: bool,
    offset: (i32, i32),
}

impl Renderer {
    /// Prepares painting on a device.
    ///
    /// # Errors
    /// If the device doesn't take the shaders, with what it says about them.
    pub fn new(mut device: Box<dyn Device>) -> Result<Self, String> {
        let limit = device.info().max_texture.min(16384);
        let blank = device.texture(&TextureInfo::new(1, 1, Format::Rgba8));
        device.write_texture(blank, 0, IRect::new(0, 0, 1, 1), &[0; 4]);
        let mut renderer = Self {
            device,
            r: Recorder::new(limit),
            pipelines: [None; 5],
            refused: [false; 5],
            blank,
            quads: Ring::new(),
            data: Ring::new(),
            layers: Default::default(),
            behind: Sheet::default(),
            blurs: Default::default(),
            jobs: Vec::new(),
            rounds: Vec::new(),
            order: Vec::new(),
            starts: Vec::new(),
            parts: Vec::new(),
            size: (0, 0),
            is_open: false,
            stats: Stats::default(),
            counts: false,
            watches: false,
            error: None,
        };
        renderer.r.forget();
        // The others are made when they are needed for the first time.
        match renderer.pipeline(Program::Over) {
            Some(_) => Ok(renderer),
            None => Err(renderer.error.take().unwrap_or_default()),
        }
    }

    /// What it paints with.
    pub fn info(&self) -> &Info {
        self.device.info()
    }

    /// The device, for painting other things between frames.
    pub fn device(&mut self) -> &mut dyn Device {
        &mut *self.device
    }

    /// Whether to count [`Stats::pixels`] from now on.
    pub fn count_pixels(&mut self, on: bool) {
        self.counts = on;
    }

    /// Whether to find out from now on where functions of [`Computed`](mosaic_paint::Computed) stop. That takes as long as computing the
    /// pixels once more.
    pub fn watch(&mut self, on: bool) {
        self.watches = on;
    }

    /// Where functions stopped in the last frame, after [`Renderer::watch`]: the keys of the shaders, and what `mosaic_shader::Pixel::stop` takes.
    /// Of each eight by eight pixels, one tells. This waits for the device.
    pub fn stops(&mut self) -> Vec<(u64, u32)> {
        let programs = self.r.programs.as_mut();
        programs.map_or_else(Vec::new, |p| p.stops(&mut *self.device))
    }

    /// What the device said about a shader for [`Computed`](mosaic_paint::Computed) that it refused, once.
    pub fn refused(&mut self) -> Option<String> {
        self.r.programs.as_mut()?.refused()
    }

    /// Starts a picture of `width` by `height` pixels, of which only `area` will be painted.
    ///
    /// Nothing is painted beyond [`Info::max_texture`], which is also the largest size that devices can paint on.
    pub fn paint(&mut self, width: u32, height: u32, area: IRect) -> Canvas<'_> {
        if std::mem::replace(&mut self.is_open, true) {
            // The one before was given up. If that happens again and again, what they needed must not stay.
            self.next();
        }
        self.start(width, height, area)
    }

    fn start(&mut self, width: u32, height: u32, area: IRect) -> Canvas<'_> {
        let (width, height) = (width.min(self.r.limit), height.min(self.r.limit));
        self.size = (width, height);
        let all = IRect::new(0, 0, width as i32, height as i32);
        self.r.begin(all, all.intersect(&area));
        Canvas {
            r: &mut self.r,
            device: &mut *self.device,
        }
    }

    /// Records a picture of `width` by `height` pixels, of which `parts` have to be painted. These are for
    /// [`Renderer::finish`] then, and may be fewer and larger ones than before.
    ///
    /// `draw` is called again if it turns out that more is needed: something that blurs what is behind it can only be
    /// painted as a whole.
    pub fn record(
        &mut self,
        width: u32,
        height: u32,
        parts: &mut Vec<IRect>,
        draw: &mut dyn FnMut(&mut Canvas),
    ) {
        let all = IRect::new(0, 0, width as i32, height as i32);
        for round in 0.. {
            damage::tidy(parts, &all, &mut self.parts);
            std::mem::swap(parts, &mut self.parts);
            let area = parts.iter().fold(IRect::EMPTY, |all, r| all.union(r));
            draw(&mut if round == 0 {
                self.paint(width, height, area)
            } else {
                self.start(width, height, area)
            });
            if !damage::complete(parts, &all, &self.r.backdrops) {
                return;
            }
            if round == 3 {
                parts.clear();
                parts.push(all);
            }
        }
    }

    /// Adds what must be painted together with some of the pixels in `parts`, for the picture that was recorded last.
    pub(crate) fn complete(&self, parts: &mut Vec<IRect>, all: &IRect) {
        while damage::complete(parts, all, &self.r.backdrops) {
            let before = std::mem::take(parts);
            damage::tidy(&before, all, parts);
        }
    }

    /// Sends the picture to the device, which paints the pixels inside `rects`, or inside a rectangle around all of them
    /// if that is less work. `load` says what is there before.
    ///
    /// The target must not be smaller than the size that was given to [`Renderer::paint`]. The picture is gone after that:
    /// nothing happens if there was no other one since the last time.
    pub fn finish(&mut self, target: Target, rects: &[IRect], load: Load) -> Stats {
        self.stats = Stats::default();
        let mut parts = std::mem::take(&mut self.parts);
        damage::tidy(rects, &self.r.layers[0].bounds, &mut parts);
        if !parts.is_empty() {
            self.plan();
            self.send();
            if let Some(programs) = &mut self.r.programs {
                programs.paint(None, &mut *self.device, &mut self.stats);
            }
            for depth in (1..self.starts.len() - 1).rev() {
                self.paint_layers(depth);
                self.blur(self.rounds[depth].clone());
            }
            self.paint_root(target, &parts, load);
        }
        self.parts = parts;
        self.next();
        self.r.forget();
        self.is_open = false;
        self.stats
    }

    /// Ends a frame, after which what isn't needed any more can go.
    fn next(&mut self) {
        let device = &mut *self.device;
        self.r.masks.next(device);
        self.r.colors.next(device);
        self.r.hard.next(device);
        self.r.pictures.next(device);
        if let Some(programs) = &mut self.r.programs {
            programs.next(device);
        }
        // Something large may never be painted again.
        let needed = std::mem::take(&mut self.r.needed);
        self.r.scratch.clear();
        shrink(&mut self.r.scratch, needed.max(1 << 17));
    }

    /// Lets go of a device whose functions can't be called any more, not even to free something.
    pub(crate) fn abandon(self) {
        std::mem::forget(self.device);
    }

    /// Frees masks, pictures, sheets and lists of shapes, which are made again when they are needed. A picture that isn't finished is
    /// gone, too.
    pub fn trim(&mut self) {
        self.r.trim();
        let device = &mut *self.device;
        for buffer in self.quads.clear() {
            device.free_buffer(buffer);
        }
        for texture in self.data.clear() {
            device.free_texture(texture);
        }
        self.r.masks.clear(device);
        self.r.colors.clear(device);
        self.r.hard.clear(device);
        self.r.pictures.clear(device);
        let [a, b] = &mut self.layers;
        let [c, d] = &mut self.blurs;
        for sheet in [a, b, c, d, &mut self.behind] {
            sheet.clear(device);
        }
        if let Some(programs) = &mut self.r.programs {
            programs.clear(device);
        }
        device.rest();
    }

    /// Makes everything that takes long and that a picture may need, so that none has to wait for it. If `stop` becomes
    /// true, it ends early.
    ///
    /// # Errors
    /// What the compiler says about a shader.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn prepare(&mut self, stop: &AtomicBool) -> Result<(), String> {
        for program in Program::ALL {
            if stop.load(Ordering::Relaxed) {
                return Err("nobody needs it any more".into());
            }
            self.pipeline(program);
        }
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        // Metal has no command that clears only a part, so its device has a shader for that.
        let device = &mut *self.device;
        let texture = device.texture(&TextureInfo::new(2, 2, device.info().window));
        device.begin(&Pass {
            target: Some(Target::Texture(texture)),
            depth: None,
            resolve: None,
            load: Load::Clear([0.0; 4]),
            area: IRect::new(0, 0, 1, 1),
        });
        device.end();
        device.submit();
        device.free_texture(texture);
        Ok(())
    }

    fn pipeline(&mut self, program: Program) -> Option<Pipeline> {
        let i = program as usize;
        if self.pipelines[i].is_none() && !self.refused[i] {
            let mix = match program {
                Program::Over => Mix::Over,
                Program::Plus => Mix::Plus,
                Program::Screen => Mix::Screen,
                Program::Behind | Program::Blur => Mix::Replace,
            };
            let mut behind = String::new();
            let metal;
            let (shader, layouts) = match program {
                Program::Blur => (BLUR, &[][..]),
                Program::Behind => {
                    behind.push_str(BEHIND);
                    behind.push_str(QUAD.glsl[1]);
                    metal = [BEHIND, QUAD.metal.first().copied().unwrap_or_default()];
                    let shader = Shader {
                        glsl: [QUAD.glsl[0], &behind],
                        metal: &metal,
                        spirv: QUAD_BEHIND,
                    };
                    (shader, &[QUAD_LAYOUT][..])
                }
                _ => (QUAD, &[QUAD_LAYOUT][..]),
            };
            let made = self.device.pipeline(&PipelineInfo {
                shader,
                layouts,
                primitive: Primitive::Strip,
                mix,
                depth: Depth::Ignore,
                cull: Cull::None,
                format: Some(self.device.info().window),
                samples: 1,
            });
            match made {
                Ok(pipeline) => self.pipelines[i] = Some(pipeline),
                // Not asked again in each frame, but the others may work.
                Err(error) => {
                    self.refused[i] = true;
                    self.error = Some(error);
                }
            }
        }
        self.pipelines[i]
    }

    /// Decides where layers, copies and blurs go, and tells the shaders.
    fn plan(&mut self) {
        let Self {
            r,
            layers: sheets,
            behind,
            blurs,
            jobs,
            rounds,
            order,
            starts,
            ..
        } = self;
        let limit = r.limit;
        let [a, b] = sheets;
        let [c, d] = &mut *blurs;
        for sheet in [a, b, c, d, &mut *behind] {
            sheet.begin(self.size.0, limit);
        }
        jobs.clear();
        let used = &mut r.layers[..r.used];
        used[0].used = true;
        sort(used, order, starts);
        let depths = starts.len() - 1;
        rounds.clear();
        rounds.resize(depths + 1, 0..0);
        for depth in (0..depths).rev() {
            // First come the blurred layers that are painted on those of this depth, and stay until all are done.
            for sheet in blurs.iter_mut() {
                sheet.reset(Default::default());
            }
            let first = jobs.len();
            let next = starts
                .get(depth + 2)
                .map_or(&[][..], |&end| &order[starts[depth + 1]..end]);
            for &i in next {
                let layer = &mut used[i as usize];
                if layer.sigma > 0.0 {
                    let area = layer.touched.grow(blur::reach(layer.sigma));
                    let from = From::Layers(layer.depth % 2, layer.place.page);
                    let area = area.intersect(&layer.bounds);
                    let job = Job::new(
                        from,
                        layer.place,
                        layer.touched,
                        area,
                        layer.sigma,
                        false,
                        blurs,
                    );
                    let (_, record) = job.result();
                    r.data[layer.record as usize..][..3].copy_from_slice(&record);
                    layer.blur = Some(jobs.len() as u32);
                    jobs.push(job);
                }
            }
            rounds[depth + 1] = first..jobs.len();
            let marks = blurs.each_ref().map(Sheet::mark);
            let sheet = &mut sheets[depth % 2];
            sheet.reset(Default::default());
            for &i in &order[starts[depth]..starts[depth + 1]] {
                let layer = &mut used[i as usize];
                if depth > 0 {
                    let area = layer.touched;
                    layer.place = sheet.place(area.width(), area.height());
                    let place = layer.place.area(area.width(), area.height());
                    if layer.sigma == 0.0 {
                        let (x, y) = (place.left - area.left, place.top - area.top);
                        r.data[layer.record as usize..][..3].copy_from_slice(&[
                            [1.0, 0.0, 0.0, 1.0],
                            [x as f32, y as f32, 0.0, 0.0],
                            blur::limits(&place),
                        ]);
                    }
                }
                for i in 0..layer.cuts.len() {
                    behind.reset(Default::default());
                    for (sheet, mark) in blurs.iter_mut().zip(marks) {
                        sheet.reset(mark);
                    }
                    let end = layer
                        .cuts
                        .get(i + 1)
                        .map_or(layer.captures.len(), |c| c.capture as usize);
                    for c in &mut layer.captures[layer.cuts[i].capture as usize..end] {
                        c.place = behind.place(c.area.width(), c.area.height());
                        let record = &mut r.data[c.record as usize..][..4];
                        let (x, y) = (c.place.x - c.area.left, c.place.y - c.area.top);
                        record[3] = [x as f32, y as f32, 0.0, 0.0];
                        if c.sigma > 0.0 {
                            let from = From::Behind(c.place.page);
                            let job = Job::new(from, c.place, c.area, c.area, c.sigma, true, blurs);
                            record[..3].copy_from_slice(&job.result().1);
                            c.blur = Some(jobs.len() as u32);
                            jobs.push(job);
                        }
                    }
                }
            }
        }
        let format = self.device.info().window;
        let [a, b] = sheets;
        let [c, d] = blurs;
        for sheet in [a, b, c, d, behind] {
            sheet.prepare(format, &mut *self.device);
        }
        let r = &mut self.r;
        if let Some(programs) = &mut r.programs {
            let size = (self.size.0, r.limit);
            programs.plan(&mut r.data, size, self.watches, &mut *self.device);
        }
    }

    /// Sends everything that has changed to the device.
    fn send(&mut self) {
        let device = &mut *self.device;
        let sent = &mut self.stats.bytes;
        *sent += self.r.masks.send(device);
        *sent += self.r.colors.send(device);
        *sent += self.r.hard.send(device);
        *sent += self.r.pictures.sent;
        let quads = &mut self.quads;
        quads.now.clear();
        for layer in &mut self.r.layers[..self.r.used] {
            if layer.used {
                layer.first = quads.now.len() as u32;
                if layer.first == 0 {
                    // Most are in the first one, and nothing looks at them there any more.
                    std::mem::swap(&mut quads.now, &mut layer.quads);
                } else {
                    quads.now.extend_from_slice(&layer.quads);
                }
            }
        }
        self.stats.quads = quads.now.len() as u32;
        if quads.same().is_none() {
            quads.next();
            let size = (quads.before.len() * size_of::<Quad>()) as u32;
            let is_wrong = quads.is_wrong(size, 1 << 14);
            let slot = &mut quads.names[quads.at];
            if is_wrong {
                shrink(&mut quads.before, 1 << 10);
                shrink(&mut quads.now, 1 << 10);
                if let Some((old, _)) = slot.take() {
                    device.free_buffer(old);
                }
                let room = size.next_power_of_two().max(1 << 14);
                *slot = Some((device.buffer(BufferKind::Stream, room), room));
            }
            if let Some((buffer, _)) = *slot {
                device.write_buffer(buffer, 0, bytes(&quads.before));
                *sent += size as usize;
            }
        }
        let data = &mut self.data;
        // More than this would be millions of shapes.
        let rows = self.r.data.len().div_ceil(DATA_WIDTH as usize);
        let rows = (rows as u32).min(self.r.limit);
        if rows > 1 {
            // Whole ones.
            self.r.data.resize((rows * DATA_WIDTH) as usize, [0.0; 4]);
        }
        std::mem::swap(&mut data.now, &mut self.r.data);
        if data.same().is_none() {
            data.next();
            let is_wrong = data.is_wrong(rows, 4);
            let slot = &mut data.names[data.at];
            if is_wrong {
                shrink(&mut data.before, 1 << 12);
                shrink(&mut data.now, 1 << 12);
                if let Some((old, _)) = slot.take() {
                    device.free_texture(old);
                }
                let room = rows.next_power_of_two();
                let info = TextureInfo {
                    filter: Filter::Nearest,
                    ..TextureInfo::new(DATA_WIDTH, room, Format::Rgba32f)
                };
                *slot = Some((device.texture(&info), room));
            }
            if let Some((texture, _)) = *slot {
                let width = data.before.len().min(DATA_WIDTH as usize);
                let area = IRect::new(0, 0, width as i32, rows as i32);
                device.write_texture(texture, 0, area, bytes(&data.before));
                *sent += width * rows as usize * size_of::<[f32; 4]>();
            }
        }
    }

    /// Runs some jobs, all of them stage by stage.
    fn blur(&mut self, jobs: std::ops::Range<usize>) {
        let stages = self.jobs[jobs.clone()].iter().map(Job::len).max();
        let Some(pipeline) = stages.and_then(|_| self.pipeline(Program::Blur)) else {
            return;
        };
        for after in (0..stages.unwrap_or(0)).rev() {
            for page in 0..self.blurs[after % 2].pages() {
                let here = |j: &&Job| j.page(after) == Some(page);
                let all = self.jobs[jobs.clone()].iter().filter(here);
                let draws = all.filter_map(|j| Some((j.from, j.draw(after)?)));
                let area = draws
                    .clone()
                    .fold(IRect::EMPTY, |all, (_, d)| all.union(&d.target));
                let Some(target) = self.blurs[after % 2].target(page) else {
                    continue;
                };
                if area.is_empty() {
                    continue;
                }
                self.device.begin(&Pass {
                    target: Some(target),
                    depth: None,
                    resolve: None,
                    load: Load::Keep,
                    area,
                });
                self.stats.passes += 1;
                for (from, draw) in draws {
                    let texture = match (draw.from, from) {
                        (Some(from), _) => blur::texture(&self.blurs, from),
                        (None, From::Layers(sheet, page)) => {
                            self.layers[sheet as usize].texture(page)
                        }
                        (None, From::Behind(page)) => self.behind.texture(page),
                    };
                    self.stats.draws += 1;
                    self.stats.blurred += (draw.target.width() * draw.target.height()) as u64;
                    self.device.draw(&Draw {
                        pipeline,
                        uniforms: &draw.uniforms,
                        textures: &[None, None, None, texture],
                        buffers: &[],
                        indices: None,
                        clip: draw.target,
                        count: 4,
                        instances: 1,
                    });
                }
                self.device.end();
            }
        }
    }

    /// Paints all layers of a depth on their sheets.
    fn paint_layers(&mut self, depth: usize) {
        let sheet = depth % 2;
        let place = |l: &Layer| l.place.area(l.touched.width(), l.touched.height());
        let mut rest = self.starts[depth]..self.starts[depth + 1];
        // Layers that share a page follow each other.
        while let Some(&first) = self.order[rest.clone()].first() {
            let page = self.r.layers[first as usize].place.page;
            let all = self.order[rest.clone()].iter();
            let layers = all.map(|&i| &self.r.layers[i as usize]);
            let (mut n, mut area) = (0, IRect::EMPTY);
            for layer in layers.take_while(|l| l.place.page == page) {
                (n, area) = (n + 1, area.union(&place(layer)));
            }
            let here = rest.start..rest.start + n;
            rest.start += n;
            let Some(target) = self.layers[sheet].target(page) else {
                continue;
            };
            let mut painting = Painting {
                pass: Pass {
                    target: Some(target),
                    depth: None,
                    resolve: None,
                    load: Load::Clear([0.0; 4]),
                    area,
                },
                open: false,
                offset: (0, 0),
            };
            for at in here {
                let i = self.order[at] as usize;
                let layer = &self.r.layers[i];
                let area = place(layer);
                painting.offset = (area.left - layer.touched.left, area.top - layer.touched.top);
                self.paint_layer(i, &mut painting, &[area], 0);
            }
            if painting.open {
                self.device.end();
            }
        }
    }

    fn paint_root(&mut self, target: Target, parts: &[IRect], load: Load) {
        let mut load = load;
        let mut skip = 0;
        if let Some(color) = self.r.background {
            load = Load::Clear(color.to_le_bytes().map(|c| f32::from(c) / 255.0));
            skip = 1;
        }
        let area = parts.iter().fold(IRect::EMPTY, |all, r| all.union(r));
        let pass = |area, load| Pass {
            target: Some(target),
            depth: None,
            resolve: None,
            load,
            area,
        };
        if parts.len() > 1 && load != Load::Keep {
            // Only the parts may change.
            for &part in parts {
                self.device.begin(&pass(part, load));
                self.device.end();
                self.stats.passes += 1;
            }
            load = Load::Keep;
        }
        let mut painting = Painting {
            pass: pass(area, load),
            open: false,
            offset: (0, 0),
        };
        if load != Load::Keep {
            // Even if there is nothing to paint.
            self.begin(&mut painting);
        }
        self.paint_layer(0, &mut painting, parts, skip);
        if painting.open {
            self.device.end();
        }
    }

    fn begin(&mut self, painting: &mut Painting) {
        if !painting.open {
            self.device.begin(&painting.pass);
            self.stats.passes += 1;
            painting.pass.load = Load::Keep;
            painting.open = true;
        }
    }

    /// Paints a layer, all but its first quads, inside some rectangles of the target.
    fn paint_layer(&mut self, i: usize, painting: &mut Painting, parts: &[IRect], skip: u32) {
        let mut from = 0;
        for cut in 0..=self.r.layers[i].cuts.len() {
            let layer = &self.r.layers[i];
            let to = layer
                .cuts
                .get(cut)
                .map_or(layer.batches.len(), |c| c.batch as usize);
            if from < to {
                self.begin(painting);
                self.paint_batches(i, from..to, painting, parts, skip);
            }
            from = to;
            if cut < self.r.layers[i].cuts.len() {
                if painting.pass.load != Load::Keep {
                    self.begin(painting);
                }
                if painting.open {
                    self.device.end();
                    painting.open = false;
                }
                self.copy_behind(i, cut, painting);
            }
        }
    }

    /// Copies what later quads need to see, and blurs it.
    fn copy_behind(&mut self, i: usize, cut: usize, painting: &Painting) {
        let layer = &self.r.layers[i];
        let end = layer
            .cuts
            .get(cut + 1)
            .map_or(layer.captures.len(), |c| c.capture as usize);
        let range = layer.cuts[cut].capture as usize..end;
        let captures = &layer.captures[range.clone()];
        let has = if layer.depth == 0 {
            layer.bounds
        } else {
            layer.touched
        };
        for c in captures {
            let Some(to) = self.behind.target(c.place.page) else {
                continue;
            };
            let area = c.area.intersect(&has);
            let place = c.place.area(c.area.width(), c.area.height());
            if area != c.area {
                // Nothing has been painted around it.
                self.device.begin(&Pass {
                    target: Some(to),
                    depth: None,
                    resolve: None,
                    load: Load::Clear([0.0; 4]),
                    area: place,
                });
                self.device.end();
                self.stats.passes += 1;
            }
            let (x, y) = painting.offset;
            let source = IRect {
                left: area.left + x,
                top: area.top + y,
                right: area.right + x,
                bottom: area.bottom + y,
            };
            let at = (
                place.left + area.left - c.area.left,
                place.top + area.top - c.area.top,
            );
            if let Some(from) = painting.pass.target {
                self.device.copy(from, source, to, at);
            }
        }
        let mut jobs = captures.iter().filter_map(|c| c.blur);
        if let Some(first) = jobs.next() {
            let last = jobs.next_back().unwrap_or(first);
            self.blur(first as usize..last as usize + 1);
        }
        let r = &mut self.r;
        if let Some(programs) = &mut r.programs {
            let captures = Some((&r.layers[i].captures[range], &self.behind));
            programs.paint(captures, &mut *self.device, &mut self.stats);
        }
    }

    fn textures(&self, uses: &Uses, combine: Combine, layer: usize) -> [Option<Texture>; 5] {
        let page = |page: u16| page.checked_sub(1);
        let masks = |p| self.r.masks.texture(page(p)?);
        let result = |blur: Option<u32>| {
            // Without the shader nothing is painted there, and what was in that memory before isn't for anybody's eyes.
            let job = blur.filter(|_| !self.refused[Program::Blur as usize])?;
            blur::texture(&self.blurs, (0, self.jobs[job as usize].result().0))
        };
        let extra = match uses.extra {
            Extra::None => None,
            Extra::Texture(texture) => Some(texture),
            Extra::Picture(i) => self.r.pictures.texture(i),
            Extra::Layer(i) => {
                let from = &self.r.layers[i as usize];
                if from.blur.is_some() {
                    result(from.blur)
                } else {
                    self.layers[from.depth as usize % 2].texture(from.place.page)
                }
            }
            Extra::Run(i) => self.r.programs.as_ref().and_then(|p| p.texture(i)),
            Extra::Behind(i, c) => result(self.r.layers[i as usize].captures[c as usize].blur),
        };
        let second = match combine {
            Combine::Fixed(_) if uses.color & HARD != 0 => {
                page(uses.color & !HARD).and_then(|p| self.r.hard.texture(p))
            }
            Combine::Fixed(_) => page(uses.color).and_then(|p| self.r.colors.texture(p)),
            Combine::Behind(c) => {
                let capture = &self.r.layers[layer].captures[c as usize];
                self.behind.texture(capture.place.page)
            }
        };
        [
            self.data.names[self.data.at].map(|d| d.0),
            masks(uses.mask),
            second,
            extra,
            masks(uses.clip),
        ]
    }

    fn paint_batches(
        &mut self,
        i: usize,
        range: std::ops::Range<usize>,
        painting: &Painting,
        parts: &[IRect],
        skip: u32,
    ) {
        let Some((buffer, _)) = self.quads.names[self.quads.at] else {
            return;
        };
        let (x, y) = painting.offset;
        let uniforms = [[x as f32, y as f32, 0.0, 0.0]];
        for b in range {
            let mut batch = self.r.layers[i].batches[b];
            if batch.first < skip {
                let n = (skip - batch.first).min(batch.count);
                batch.first += n;
                batch.count -= n;
            }
            let program = match batch.combine {
                Combine::Fixed(Mix::Plus) => Program::Plus,
                Combine::Fixed(Mix::Screen) => Program::Screen,
                Combine::Fixed(_) => Program::Over,
                Combine::Behind(_) => Program::Behind,
            };
            // Without the shader that blurs there is nothing to put in the place of what is behind.
            let is_missing = matches!(batch.uses.extra, Extra::Behind(..))
                && self.refused[Program::Blur as usize];
            let Some(pipeline) = self.pipeline(program).filter(|_| !is_missing) else {
                continue;
            };
            let textures = self
                .textures(&batch.uses, batch.combine, i)
                .map(|t| t.or(Some(self.blank)));
            let first = self.r.layers[i].first + batch.first;
            let bounds = IRect {
                left: batch.bounds.left + x,
                top: batch.bounds.top + y,
                right: batch.bounds.right + x,
                bottom: batch.bounds.bottom + y,
            };
            for part in parts {
                if batch.count == 0 || bounds.intersect(part).is_empty() {
                    continue;
                }
                self.stats.draws += 1;
                self.device.draw(&Draw {
                    pipeline,
                    uniforms: &uniforms,
                    textures: &textures,
                    buffers: &[(buffer, first * QUAD_LAYOUT.stride)],
                    indices: None,
                    clip: *part,
                    count: 4,
                    instances: batch.count,
                });
            }
            if !self.counts {
                continue;
            }
            for quad in &self.quads.before[first as usize..][..batch.count as usize] {
                let mut area = quad.area();
                (area.left, area.right) = (area.left + x, area.right + x);
                (area.top, area.bottom) = (area.top + y, area.bottom + y);
                for part in parts {
                    let part = area.intersect(part);
                    self.stats.pixels += (part.width() * part.height()) as u64;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::left_out::left_out;

    /// If one of them doesn't work, the rest of a picture is still painted. So this says why it is wrong.
    #[test]
    fn all_programs_work() {
        let gpu = match crate::Gpu::offscreen() {
            Ok(gpu) => gpu,
            Err(reason) => return left_out(reason),
        };
        let work = gpu.with_renderer(|r| Program::ALL.map(|program| r.pipeline(program).is_some()));
        let error = gpu.with_renderer(|r| r.error.take()).unwrap();
        assert_eq!((work.unwrap(), error), ([true; 5], None));
    }
}
