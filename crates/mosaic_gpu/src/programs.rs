//! Rectangles whose pixels are computed by shaders that come with the program: a `draw` with `pixel`, and effects.
//!
//! Each paints into a place of its own on a sheet, and from there it goes into the picture like a layer. So everything that is done with
//! quads works for it too.

use mosaic_paint::{Affine, Computed, IRect, PixelShader};

use crate::canvas::Canvas;
use crate::device::{
    Cull, Depth, Device, Draw, Load, MAX_TEXTURES, MAX_UNIFORMS, Mix, Pass, Pipeline, PipelineInfo,
    Primitive, Shader, Spirv, Texture,
};
use crate::record::Capture;
use crate::renderer::Stats;
use crate::sheet::{Place, Sheet};

/// Numbers that come before the values of a shader, without and with something behind it. `mosaic_shader::Frame` says what they are.
const FRAME: usize = 15;
const BACKDROP: usize = 10;

/// Numbers for each picture: its width, and its height, which is negative if it has numbers and not colors.
const PICTURE: usize = 2;

/// The pictures that a shader reads, in the textures after the first, with these numbers.
pub(crate) type Pictures = [Option<(Texture, [f32; PICTURE])>; MAX_TEXTURES - 1];

/// How many pixels in each direction are looked at together when it is asked where functions stopped.
const STEP: usize = 8;

/// Frames after which a shader that isn't used is freed.
const PATIENCE: u64 = 1000;

/// Makes what runs shaders of programs. That is only reached through [`PixelShader::runner`], so programs without such shaders don't have the
/// code for it.
pub struct Shaders {
    pub(crate) start: fn() -> Box<dyn Runner>,
}

/// For [`PixelShader::runner`].
pub static SHADERS: Shaders = Shaders {
    start: || Box::new(Programs::default()),
};

/// What the canvas and the renderer need of [`Programs`], which aren't there before the first shader.
pub(crate) trait Runner {
    /// Paints on a canvas, which doesn't have this at that time.
    fn computed(&mut self, canvas: &mut Canvas, computed: &Computed, shader: &PixelShader);
    /// Forgets the picture.
    fn forget(&mut self);
    /// Decides where everything goes, and tells the shader for quads. The size is the width of the picture and the largest one of a texture.
    /// `watches` says whether somebody wants to know the stops.
    fn plan(
        &mut self,
        data: &mut [[f32; 4]],
        size: (u32, u32),
        watches: bool,
        device: &mut dyn Device,
    );
    /// Computes the pixels of the effects that need some captures, or of everything that isn't an effect.
    fn paint(
        &mut self,
        captures: Option<(&[Capture], &Sheet)>,
        device: &mut dyn Device,
        stats: &mut Stats,
    );
    /// Where a result is.
    fn texture(&self, run: u32) -> Option<Texture>;
    /// Reads which stops there were.
    fn stops(&mut self, device: &mut dyn Device) -> Vec<(u64, u32)>;
    /// What the device said about the first shader that it refused, once.
    fn refused(&mut self) -> Option<String>;
    /// Ends a frame.
    fn next(&mut self, device: &mut dyn Device);
    /// Frees textures.
    fn clear(&mut self, device: &mut dyn Device);
}

/// One rectangle in a picture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub key: u64,
    pub pipeline: Pipeline,
    /// The pixels of the picture that are computed.
    pub area: IRect,
    /// From these pixels to positions in the view, and the size of that.
    pub to_view: Affine,
    pub size: [f32; 2],
    /// Where its values are, and how many.
    pub values: (u32, u32),
    pub pictures: Pictures,
    /// For an effect, from the view to the pixels of the picture.
    pub to_picture: Option<Affine>,
    /// Where the shader for quads finds out about it.
    pub record: u32,
    /// Where it paints, and where its stops go if somebody wants to know them.
    pub place: Place,
    pub probe: Place,
}

impl Run {
    /// Whether there is room for so many values and pictures.
    pub fn fits(values: usize, pictures: usize, is_effect: bool) -> bool {
        let behind = if is_effect { BACKDROP } else { 0 };
        FRAME + behind + pictures * PICTURE + values <= MAX_UNIFORMS * 4
    }

    /// The pixels that it paints on a sheet, if each stands for `step` in both directions.
    fn target(&self, step: usize) -> IRect {
        let place = if step > 1 { self.probe } else { self.place };
        let size = |v: usize| v.div_ceil(step);
        place.area(size(self.area.width()), size(self.area.height()))
    }

    fn numbers(
        &self,
        step: usize,
        behind: Option<&Capture>,
        values: &[f32],
    ) -> [[f32; 4]; MAX_UNIFORMS] {
        let target = self.target(step);
        // The first pixel, among those that the ones of the target stand for.
        let (x, y) = (target.left * step as i32, target.top * step as i32);
        let m = &self.to_view;
        let (dx, dy) = ((self.area.left - x) as f32, (self.area.top - y) as f32);
        let mut all = [0.0; MAX_UNIFORMS * 4];
        let last = |from: i32, size: usize| (from + size as i32) as f32 - 0.5;
        let frame: [f32; FRAME] = [
            target.left as f32,
            target.top as f32,
            target.right as f32,
            target.bottom as f32,
            m.a,
            m.b,
            m.c,
            m.d,
            m.e + m.a * dx + m.c * dy,
            m.f + m.b * dx + m.d * dy,
            self.size[0],
            self.size[1],
            step as f32,
            last(x, self.area.width()),
            last(y, self.area.height()),
        ];
        all[..FRAME].copy_from_slice(&frame);
        let mut n = FRAME;
        if let Some((m, c)) = self.to_picture.zip(behind) {
            let place = c.place.area(c.area.width(), c.area.height());
            let backdrop: [f32; BACKDROP] = [
                m.a,
                m.b,
                m.c,
                m.d,
                m.e + (place.left - c.area.left) as f32,
                m.f + (place.top - c.area.top) as f32,
                place.left as f32,
                place.top as f32,
                (place.right - 1) as f32,
                (place.bottom - 1) as f32,
            ];
            all[n..n + BACKDROP].copy_from_slice(&backdrop);
            n += BACKDROP;
        }
        for (_, size) in self.pictures.iter().flatten() {
            all[n..n + PICTURE].copy_from_slice(size);
            n += PICTURE;
        }
        let from = self.values.0 as usize;
        let values = &values[from..from + self.values.1 as usize];
        all[n..n + values.len()].copy_from_slice(values);
        let mut out = [[0.0; 4]; MAX_UNIFORMS];
        for (out, part) in out.iter_mut().zip(all.as_chunks().0) {
            *out = *part;
        }
        out
    }
}

/// A shader that was used before.
struct Known {
    key: u64,
    /// Nothing if the device refused it.
    pipeline: Option<Pipeline>,
    used: u64,
}

/// What a picture needs, and what is kept from one to the next.
#[derive(Default)]
pub(crate) struct Programs {
    known: Vec<Known>,
    now: u64,
    pub runs: Vec<Run>,
    pub values: Vec<f32>,
    problem: Option<String>,
    results: Sheet,
    /// The stops, if somebody watches.
    probes: Sheet,
    watches: bool,
    /// What there is to look at: keys, pages and pixels.
    found: Vec<(u64, u32, IRect)>,
}

impl Programs {
    /// Finds a shader, or makes it. Nothing if the device refuses it.
    pub fn get(&mut self, shader: &PixelShader, device: &mut dyn Device) -> Option<Pipeline> {
        if let Some(known) = self.known.iter_mut().find(|k| k.key == shader.key) {
            known.used = self.now;
            return known.pipeline;
        }
        let made = device.pipeline(&PipelineInfo {
            shader: Shader {
                glsl: shader.glsl,
                metal: &[shader.metal],
                spirv: if shader.spirv[1].is_empty() {
                    Spirv::None
                } else {
                    Spirv::Words(shader.spirv)
                },
            },
            layouts: &[],
            primitive: Primitive::Strip,
            mix: Mix::Replace,
            depth: Depth::Ignore,
            cull: Cull::None,
            format: Some(device.info().window),
            samples: 1,
        });
        let pipeline = match made {
            Ok(pipeline) => Some(pipeline),
            Err(problem) => {
                self.problem.get_or_insert(problem);
                None
            }
        };
        self.known.push(Known {
            key: shader.key,
            pipeline,
            used: self.now,
        });
        pipeline
    }

    /// Computes the pixels of some runs. For effects, there is a copy of what is behind each.
    fn run<'a>(
        &self,
        found: &mut Vec<(u64, u32, IRect)>,
        runs: impl Iterator<Item = (&'a Run, Option<(&'a Capture, Option<Texture>)>)> + Clone,
        device: &mut dyn Device,
        stats: &mut Stats,
    ) {
        let steps = if self.watches { &[1, STEP][..] } else { &[1] };
        for &step in steps {
            let sheet = if step > 1 {
                &self.probes
            } else {
                &self.results
            };
            let page = |run: &Run| {
                if step > 1 {
                    run.probe.page
                } else {
                    run.place.page
                }
            };
            for number in 0..sheet.pages() {
                let here = runs.clone().filter(|(run, _)| page(run) == number);
                let targets = here.clone().map(|(run, _)| run.target(step));
                let area = targets.fold(IRect::EMPTY, |all, r| all.union(&r));
                let Some(target) = sheet.target(number).filter(|_| !area.is_empty()) else {
                    continue;
                };
                device.begin(&Pass {
                    target: Some(target),
                    depth: None,
                    resolve: None,
                    load: Load::Keep,
                    area,
                });
                stats.passes += 1;
                for (run, behind) in here {
                    let clip = run.target(step);
                    let mut textures = [None; MAX_TEXTURES];
                    textures[0] = behind.and_then(|(_, texture)| texture);
                    for (texture, picture) in textures[1..].iter_mut().zip(run.pictures) {
                        *texture = picture.map(|(texture, _)| texture);
                    }
                    device.draw(&Draw {
                        pipeline: run.pipeline,
                        uniforms: &run.numbers(step, behind.map(|(c, _)| c), &self.values),
                        textures: &textures,
                        buffers: &[],
                        indices: None,
                        clip,
                        count: 4,
                        instances: 1,
                    });
                    stats.draws += 1;
                    if step > 1 {
                        found.push((run.key, number, clip));
                    }
                }
                device.end();
            }
        }
    }
}

impl Runner for Programs {
    fn computed(&mut self, canvas: &mut Canvas, computed: &Computed, shader: &PixelShader) {
        canvas.run(self, computed, shader);
    }

    fn forget(&mut self) {
        self.runs.clear();
        self.values.clear();
    }

    fn plan(
        &mut self,
        data: &mut [[f32; 4]],
        (width, limit): (u32, u32),
        watches: bool,
        device: &mut dyn Device,
    ) {
        self.watches = watches;
        self.results.begin(width, limit);
        self.probes.begin(width, limit);
        self.found.clear();
        for run in &mut self.runs {
            run.place = self.results.place(run.area.width(), run.area.height());
            let place = run.target(1);
            data[run.record as usize..][..3].copy_from_slice(&[
                [1.0, 0.0, 0.0, 1.0],
                [
                    (place.left - run.area.left) as f32,
                    (place.top - run.area.top) as f32,
                    0.0,
                    0.0,
                ],
                crate::blur::limits(&place),
            ]);
            if self.watches {
                let size = |v: usize| v.div_ceil(STEP);
                run.probe = self
                    .probes
                    .place(size(run.area.width()), size(run.area.height()));
            }
        }
        self.results.prepare(device.info().window, device);
        self.probes.prepare(Default::default(), device);
    }

    fn paint(
        &mut self,
        captures: Option<(&[Capture], &Sheet)>,
        device: &mut dyn Device,
        stats: &mut Stats,
    ) {
        let mut found = std::mem::take(&mut self.found);
        match captures {
            None => {
                let runs = self.runs.iter().filter(|r| r.to_picture.is_none());
                self.run(&mut found, runs.map(|r| (r, None)), device, stats);
            }
            Some((captures, behind)) => {
                let runs = captures.iter().filter_map(|c| {
                    let run = &self.runs[c.run? as usize];
                    Some((run, Some((c, behind.texture(c.place.page)))))
                });
                self.run(&mut found, runs, device, stats);
            }
        }
        self.found = found;
    }

    fn texture(&self, run: u32) -> Option<Texture> {
        self.results.texture(self.runs[run as usize].place.page)
    }

    fn stops(&mut self, device: &mut dyn Device) -> Vec<(u64, u32)> {
        let mut out = Vec::new();
        for (key, page, area) in self.found.drain(..) {
            let Some(target) = self.probes.target(page) else {
                continue;
            };
            for pixel in device.read(target, area) {
                let stop = (key, u32::from_be_bytes(pixel.to_le_bytes()));
                if stop.1 != 0 && !out.contains(&stop) {
                    out.push(stop);
                }
            }
        }
        out
    }

    fn refused(&mut self) -> Option<String> {
        self.problem.take()
    }

    fn next(&mut self, device: &mut dyn Device) {
        let now = self.now;
        self.known.retain(|known| {
            let keep = now - known.used < PATIENCE;
            if !keep && let Some(pipeline) = known.pipeline {
                device.free_pipeline(pipeline);
            }
            keep
        });
        self.now += 1;
    }

    fn clear(&mut self, device: &mut dyn Device) {
        self.results.clear(device);
        self.probes.clear(device);
        self.found.clear();
    }
}
