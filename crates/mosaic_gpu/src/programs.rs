//! Rectangles whose pixels are computed by shaders that come with the program: a `draw` with `pixel`, and effects.
//!
//! Each paints into a place of its own on a sheet, and from there it goes into the picture like a layer. So everything that is done with
//! quads works for it too.

use mosaic_paint::{Affine, IRect, PixelShader};

use crate::device::{
    Cull, Depth, Device, Draw, Load, MAX_UNIFORMS, Mix, Pass, Pipeline, PipelineInfo, Primitive,
    Shader, Texture,
};
use crate::record::Capture;
use crate::renderer::Stats;
use crate::sheet::{Place, Sheet};

/// Numbers that come before the values of a shader, without and with something behind it. `mosaic_shader::Frame` says what they are.
const FRAME: usize = 15;
const BACKDROP: usize = 10;

/// How many pixels in each direction are looked at together when it is asked where functions stopped.
const STEP: usize = 8;

/// Frames after which a shader that isn't used is freed.
const PATIENCE: u64 = 1000;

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
    /// For an effect, from the view to the pixels of the picture.
    pub to_picture: Option<Affine>,
    /// Where the shader for quads finds out about it.
    pub record: u32,
    /// Where it paints, and where its stops go if somebody wants to know them.
    pub place: Place,
    pub probe: Place,
}

impl Run {
    /// Whether there is room for so many values.
    pub fn fits(values: usize, is_effect: bool) -> bool {
        FRAME + if is_effect { BACKDROP } else { 0 } + values <= MAX_UNIFORMS * 4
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

/// What a picture needs of them, and the shaders of all pictures.
#[derive(Default)]
pub(crate) struct Programs {
    known: Vec<Known>,
    now: u64,
    pub runs: Vec<Run>,
    pub values: Vec<f32>,
    /// What the device said about the first one that it refused.
    pub problem: Option<String>,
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
            },
            layouts: &[],
            primitive: Primitive::Strip,
            mix: Mix::Replace,
            depth: Depth::Ignore,
            cull: Cull::None,
            format: device.info().window,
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

    /// Forgets the picture.
    pub fn clear(&mut self) {
        self.runs.clear();
        self.values.clear();
    }

    /// Ends a frame.
    pub fn next(&mut self, device: &mut dyn Device) {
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
}

/// Where the results are.
#[derive(Default)]
pub(crate) struct Results {
    sheet: Sheet,
    /// The stops, if [`watches`](Self::watches).
    probes: Sheet,
    pub watches: bool,
    /// What there is to look at: keys, pages and pixels.
    found: Vec<(u64, u32, IRect)>,
}

impl Results {
    /// Decides where everything goes, and tells the shader for quads.
    pub fn plan(
        &mut self,
        runs: &mut [Run],
        data: &mut [[f32; 4]],
        (width, limit): (u32, u32),
        device: &mut dyn Device,
    ) {
        self.sheet.begin(width, limit);
        self.probes.begin(width, limit);
        self.found.clear();
        for run in runs {
            run.place = self.sheet.place(run.area.width(), run.area.height());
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
        self.sheet.prepare(device.info().window, device);
        self.probes.prepare(Default::default(), device);
    }

    /// Computes the pixels of some runs. For effects, there is a copy of what is behind each.
    pub fn paint<'a>(
        &mut self,
        runs: impl Iterator<Item = (&'a Run, Option<(&'a Capture, Option<Texture>)>)> + Clone,
        values: &[f32],
        device: &mut dyn Device,
        stats: &mut Stats,
    ) {
        let steps = if self.watches { &[1, STEP][..] } else { &[1] };
        for &step in steps {
            let sheet = if step > 1 { &self.probes } else { &self.sheet };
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
                    target,
                    depth: None,
                    resolve: None,
                    load: Load::Keep,
                    area,
                });
                stats.passes += 1;
                for (run, behind) in here {
                    let clip = run.target(step);
                    device.draw(&Draw {
                        pipeline: run.pipeline,
                        uniforms: &run.numbers(step, behind.map(|(c, _)| c), values),
                        textures: &[behind.and_then(|(_, texture)| texture)],
                        buffers: &[],
                        indices: None,
                        clip,
                        count: 4,
                        instances: 1,
                    });
                    stats.draws += 1;
                    if step > 1 {
                        self.found.push((run.key, number, clip));
                    }
                }
                device.end();
            }
        }
    }

    pub fn texture(&self, run: &Run) -> Option<Texture> {
        self.sheet.texture(run.place.page)
    }

    /// Reads which stops there were.
    pub fn stops(&mut self, device: &mut dyn Device) -> Vec<(u64, u32)> {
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

    pub fn clear(&mut self, device: &mut dyn Device) {
        self.sheet.clear(device);
        self.probes.clear(device);
        self.found.clear();
    }
}

/// The effects that need some captures.
pub(crate) fn effects<'a>(
    runs: &'a [Run],
    captures: &'a [Capture],
    behind: &'a Sheet,
) -> impl Iterator<Item = (&'a Run, Option<(&'a Capture, Option<Texture>)>)> + Clone {
    captures.iter().filter_map(move |c| {
        let run = &runs[c.run? as usize];
        Some((run, Some((c, behind.texture(c.place.page)))))
    })
}
