//! Metal, for macOS and iOS.
//!
//! Everything goes into one command buffer until it is sent. Textures get their pixels through memory that both processors
//! see, in the order of the calls, so nothing waits for earlier frames. Passes on the same target that follow each other
//! become one, because these graphics processors load and store the whole target for each.
//!
//! The first channel in memory is blue, as windows want it, so [`Format::Rgba8`] changes its order on the way in and out.

mod pipeline;

use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use mosaic_paint::IRect;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSProcessInfo;
use objc2_metal::{
    MTLBlitCommandEncoder, MTLBuffer, MTLClearColor, MTLCommandBuffer, MTLCommandBufferStatus,
    MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLDrawable, MTLGPUFamily, MTLIndexType,
    MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRenderCommandEncoder,
    MTLRenderPassDescriptor, MTLResourceOptions, MTLSamplerAddressMode, MTLSamplerDescriptor,
    MTLSamplerMinMagFilter, MTLSamplerMipFilter, MTLSamplerState, MTLScissorRect, MTLSize,
    MTLStorageMode, MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureType,
    MTLTextureUsage, MTLViewport, MTLWinding,
};
use objc2_quartz_core::CAMetalDrawable;

use crate::device::{
    Buffer, BufferKind, Device, Draw, Edge, Filter, Format, Info, Load, MAX_TEXTURES, MAX_UNIFORMS,
    Pass, Pipeline, PipelineInfo, Target, Texture, TextureInfo,
};
use crate::record::bytes;
use crate::slots::Slots;
use crate::window::Screen;
use pipeline::Pipelines;

/// Something of Metal, which counts who uses it.
type Object<T> = Retained<ProtocolObject<T>>;

/// The most buffers with vertices that a pipeline has.
const MAX_LAYOUTS: usize = 8;
/// Bytes of memory for sending pixels that are kept to be used again.
const STAGE: usize = 1 << 18;
/// How many of them are kept although nothing uses them.
const SPARE_STAGES: usize = 4;
/// How many bytes of pixels may wait before they are sent.
const MOST_WAITING: usize = 1 << 25;

/// What shaders see first: how large the target is, and the numbers of a draw.
type Numbers = [[f32; 4]; MAX_UNIFORMS + 1];

/// How a texture is read between its pixels, and beyond its edges.
type Sampling = (Filter, [Edge; 2]);

/// A device of Metal.
pub(crate) struct Metal {
    device: Object<dyn MTLDevice>,
    queue: Object<dyn MTLCommandQueue>,
    info: Info,
    /// Whether passes can leave out what is to the right of their area and below it.
    trims: bool,
    /// Whether samples can be averaged and kept at the same time.
    resolves: bool,
    /// Where windows are.
    screen: Rc<Screen>,
    /// The picture that will be shown.
    drawable: Option<Object<dyn CAMetalDrawable>>,
    commands: Option<Object<dyn MTLCommandBuffer>>,
    encoder: Encoder,
    /// The command buffers that were sent and haven't been seen to be done, and how many there were.
    sent: VecDeque<Object<dyn MTLCommandBuffer>>,
    count: u64,
    problem: Option<String>,
    lost: bool,
    buffers: Slots<Memory>,
    textures: Slots<Picture>,
    pipelines: Pipelines,
    samplers: Vec<(Sampling, Object<dyn MTLSamplerState>)>,
    stages: Vec<Memory>,
    /// How much of the last one of them is used.
    staged: usize,
    waiting: usize,
    /// The pass that is going on, or the last one if another could go on with it.
    pass: Option<Pass>,
    open: bool,
    /// What is there before everything else.
    first: Load,
    /// Parts to be cleared before anything is drawn.
    clears: Vec<(IRect, [f32; 4])>,
    /// Takes the average of all samples when only a part of it is wanted.
    average: Option<Object<dyn MTLTexture>>,
}

/// Memory that both processors see.
struct Memory {
    buffer: Option<Object<dyn MTLBuffer>>,
    size: usize,
    /// The number of the last command buffer that reads it.
    used: u64,
}

struct Picture {
    texture: Option<Object<dyn MTLTexture>>,
    sampler: Option<Object<dyn MTLSamplerState>>,
    info: TextureInfo,
}

/// What is being written into the command buffer.
// There is only one of it, and a box would be an allocation for each pass.
#[allow(clippy::large_enum_variant)]
enum Encoder {
    None,
    Copy(Object<dyn MTLBlitCommandEncoder>),
    Paint(Painting),
}

/// A pass of Metal, with what it was last told, so that it isn't told again.
struct Painting {
    encoder: Object<dyn MTLRenderCommandEncoder>,
    /// What is painted on, in the terms of pipelines.
    onto: Onto,
    size: (u32, u32),
    /// Nothing can be painted outside of this.
    extent: IRect,
    pipeline: Option<Pipeline>,
    numbers: Option<Numbers>,
    textures: [Option<Texture>; MAX_TEXTURES],
    /// Where there is a sampler.
    sampled: [bool; MAX_TEXTURES],
    buffers: [Option<(Buffer, u32)>; MAX_LAYOUTS],
    scissor: Option<IRect>,
}

impl Painting {
    /// Names may stand for something else from now on.
    fn forget(&mut self) {
        self.pipeline = None;
        self.textures = [None; MAX_TEXTURES];
        self.buffers = [None; MAX_LAYOUTS];
    }

    fn clip(&mut self, area: &IRect) {
        if self.scissor != Some(*area) {
            self.scissor = Some(*area);
            self.encoder.setScissorRect(MTLScissorRect {
                x: area.left as usize,
                y: area.top as usize,
                width: area.width(),
                height: area.height(),
            });
        }
    }

    /// Gives the numbers to both parts of the shader.
    fn tell(&mut self, uniforms: &[[f32; 4]]) {
        let mut numbers = self.numbers.unwrap_or_default();
        numbers[0] = [
            2.0 / self.size.0 as f32,
            2.0 / self.size.1 as f32,
            self.size.0 as f32,
            self.size.1 as f32,
        ];
        let n = uniforms.len().min(MAX_UNIFORMS);
        numbers[1..=n].copy_from_slice(&uniforms[..n]);
        // The two zeros are equal, but not for a shader.
        if self.numbers.is_some_and(|n| bytes(&n) == bytes(&numbers)) {
            return;
        }
        let first = NonNull::from(&numbers).cast::<c_void>();
        // SAFETY: as many bytes as `numbers` has are copied.
        unsafe {
            let e = &self.encoder;
            e.setVertexBytes_length_atIndex(first, size_of::<Numbers>(), 0);
            e.setFragmentBytes_length_atIndex(first, size_of::<Numbers>(), 0);
        }
        self.numbers = Some(numbers);
    }
}

/// The properties of a target that pipelines are made for.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Onto {
    format: MTLPixelFormat,
    samples: usize,
    depth: bool,
}

fn pixel_format(format: Format) -> MTLPixelFormat {
    match format {
        Format::R8 => MTLPixelFormat::R8Unorm,
        Format::Rgba8 => MTLPixelFormat::BGRA8Unorm,
        Format::Rgba16f => MTLPixelFormat::RGBA16Float,
        Format::Rgba32f => MTLPixelFormat::RGBA32Float,
        Format::Depth => MTLPixelFormat::Depth32Float,
    }
}

/// Bytes per pixel.
fn pixel_size(format: Format) -> usize {
    match format {
        Format::R8 => 1,
        Format::Rgba8 | Format::Depth => 4,
        Format::Rgba16f => 8,
        Format::Rgba32f => 16,
    }
}

fn origin(x: i32, y: i32) -> MTLOrigin {
    MTLOrigin {
        x: x as usize,
        y: y as usize,
        z: 0,
    }
}

fn size(area: &IRect) -> MTLSize {
    MTLSize {
        width: area.width(),
        height: area.height(),
        depth: 1,
    }
}

fn all((width, height): (u32, u32)) -> IRect {
    IRect::new(0, 0, width as i32, height as i32)
}

/// Whether the pass is only about colors, so that others can go on with it.
fn is_plain(pass: &Pass) -> bool {
    pass.depth.is_none() && pass.resolve.is_none()
}

impl Metal {
    /// Uses a device, and paints windows on what `screen` says.
    ///
    /// # Errors
    /// If it doesn't do what every device has to.
    pub fn new(device: Object<dyn MTLDevice>, screen: Rc<Screen>) -> Result<Self, String> {
        let queue = device
            .newCommandQueue()
            .ok_or("the graphics processor takes no commands")?;
        let has = |family| device.supportsFamily(family);
        let info = autoreleasepool(|_| Info {
            name: device.name().to_string(),
            driver: format!(
                "Metal, {}",
                // SAFETY: a plain query.
                unsafe { NSProcessInfo::processInfo().operatingSystemVersionString() }
            ),
            // There is none without a graphics processor. In virtual machines it is that of the computer.
            software: false,
            max_texture: if has(MTLGPUFamily::Apple3) || has(MTLGPUFamily::Mac2) {
                16384
            } else {
                8192
            },
            float_targets: true,
            max_samples: if device.supportsTextureSampleCount(8) {
                8
            } else {
                4
            },
            window: Format::Rgba8,
        });
        Ok(Self {
            trims: has(MTLGPUFamily::Apple4),
            resolves: has(MTLGPUFamily::Apple3) || has(MTLGPUFamily::Mac2),
            pipelines: Pipelines::new(&device),
            device,
            queue,
            info,
            screen,
            drawable: None,
            commands: None,
            encoder: Encoder::None,
            sent: VecDeque::new(),
            count: 0,
            problem: None,
            lost: false,
            buffers: Slots::new(),
            textures: Slots::new(),
            samplers: Vec::new(),
            stages: Vec::new(),
            staged: 0,
            waiting: 0,
            pass: None,
            open: false,
            first: Load::Keep,
            clears: Vec::new(),
            average: None,
        })
    }

    /// Something went wrong that can't be put right on this device.
    fn fail(&mut self, problem: impl Into<String>) {
        self.lost = true;
        self.problem.get_or_insert(problem.into());
    }

    /// Looks which command buffers are done, and returns the number of the last one.
    fn done(&mut self) -> u64 {
        while let Some(first) = self.sent.front() {
            let status = first.status();
            if status == MTLCommandBufferStatus::Error {
                // SAFETY: a plain query.
                let error = autoreleasepool(|_| {
                    unsafe { first.error() }.map(|e| e.localizedDescription().to_string())
                });
                self.fail(error.unwrap_or_else(|| "a command buffer failed".into()));
            } else if status != MTLCommandBufferStatus::Completed {
                break;
            }
            self.sent.pop_front();
        }
        self.count - self.sent.len() as u64
    }

    /// Frees memory for pixels on their way that nothing uses any more, except some for the next ones.
    fn tidy(&mut self, spare: usize) {
        let done = self.done();
        // The last one may still have room.
        let mut others = self.stages.len();
        let mut free = 0;
        self.stages.retain(|stage| {
            others -= 1;
            let is_free = others > 0 && stage.used <= done;
            free += usize::from(is_free);
            !is_free || free <= spare
        });
    }

    /// The number of the command buffer that is being filled.
    fn now(&self) -> u64 {
        self.count + 1
    }

    fn memory(&mut self, size: usize) -> Memory {
        // The processor writes, and hardly ever reads.
        let options = MTLResourceOptions::MTLResourceStorageModeShared;
        // There are none without any bytes.
        let buffer = self
            .device
            .newBufferWithLength_options(size.max(1), options);
        if buffer.is_none() {
            self.fail("there is no memory for a buffer");
        }
        Memory {
            buffer,
            size,
            used: 0,
        }
    }

    fn commands(&mut self) -> Option<Object<dyn MTLCommandBuffer>> {
        if self.commands.is_none() {
            // It waits here if very many are on their way.
            self.commands = autoreleasepool(|_| self.queue.commandBuffer());
            if self.commands.is_none() {
                self.fail("there are no more command buffers");
            }
        }
        self.commands.clone()
    }

    /// Sends the command buffer.
    fn send(&mut self) {
        self.finish();
        if let Some(commands) = self.commands.take() {
            commands.commit();
            self.sent.push_back(commands);
            self.count += 1;
            self.waiting = 0;
        }
        self.tidy(SPARE_STAGES);
    }

    /// Waits until everything that was sent is done.
    fn wait(&mut self) {
        if let Some(last) = self.sent.back() {
            // SAFETY: it was sent, so this ends.
            unsafe { last.waitUntilCompleted() };
        }
        self.done();
    }

    /// Ends what is being written, after doing what passes have to even if nothing was drawn.
    fn finish(&mut self) {
        if !self.clears.is_empty() || matches!(self.first, Load::Clear(_)) {
            self.paint();
        }
        match std::mem::replace(&mut self.encoder, Encoder::None) {
            Encoder::None => {}
            Encoder::Copy(encoder) => encoder.endEncoding(),
            Encoder::Paint(painting) => painting.encoder.endEncoding(),
        }
        self.pass = None;
        self.open = false;
        self.first = Load::Keep;
        self.clears.clear();
    }

    fn copier(&mut self) -> Option<Object<dyn MTLBlitCommandEncoder>> {
        if let Encoder::Copy(encoder) = &self.encoder {
            return Some(encoder.clone());
        }
        self.finish();
        let commands = self.commands()?;
        let encoder = autoreleasepool(|_| commands.blitCommandEncoder())?;
        self.encoder = Encoder::Copy(encoder.clone());
        Some(encoder)
    }

    /// The texture behind a target, with its format and the samples per pixel.
    fn target(&mut self, target: Target) -> Option<(Object<dyn MTLTexture>, Format, usize)> {
        match target {
            Target::Texture(texture) => {
                let t = self.textures.get(texture.0)?;
                let samples = t.info.samples.max(1) as usize;
                Some((t.texture.clone()?, t.info.format, samples))
            }
            Target::Window(..) => {
                if self.drawable.is_none() {
                    // If there is none, the screen remembers that this frame wasn't shown.
                    self.drawable = self.screen.next();
                }
                // SAFETY: a plain query.
                let texture = autoreleasepool(|_| unsafe {
                    self.drawable.as_ref().map(|drawable| drawable.texture())
                });
                Some((texture?, Format::Rgba8, 1))
            }
        }
    }

    /// Makes sure that there is a pass of Metal for the current one, in which everything that was to be cleared is.
    fn paint(&mut self) -> Option<&mut Painting> {
        if !matches!(self.encoder, Encoder::Paint(_)) {
            let painting = self.start();
            // It is done, or can't be.
            self.first = Load::Keep;
            self.encoder = Encoder::Paint(painting?);
        }
        let Encoder::Paint(painting) = &mut self.encoder else {
            return None;
        };
        if !self.clears.is_empty() {
            let state = self.pipelines.fill(&self.device, painting.onto);
            if let Some(state) = state {
                painting.pipeline = None;
                painting.encoder.setRenderPipelineState(&state);
                let depth = self.pipelines.no_depth();
                painting.encoder.setDepthStencilState(depth);
                painting.encoder.setCullMode(objc2_metal::MTLCullMode::None);
                for (area, color) in &self.clears {
                    painting.clip(area);
                    painting.tell(&[*color]);
                    // SAFETY: the shader reads nothing but the numbers.
                    unsafe {
                        painting
                            .encoder
                            .drawPrimitives_vertexStart_vertexCount_instanceCount(
                                MTLPrimitiveType::TriangleStrip,
                                0,
                                4,
                                1,
                            );
                    }
                }
            }
            self.clears.clear();
        }
        Some(painting)
    }

    /// Starts a pass of Metal.
    fn start(&mut self) -> Option<Painting> {
        let pass = self.pass?;
        let has_colors = pass.target.is_some();
        let (texture, format, samples) = self.target(pass.place()?)?;
        let size = (texture.width() as u32, texture.height() as u32);
        let resolve = pass
            .resolve
            .filter(|_| has_colors && self.resolves_at_once(&pass, size));
        let mut other = |t: Option<Texture>| self.textures.get(t?.0)?.texture.clone();
        let (depth, resolve) = (other(pass.depth), other(resolve));
        let first = self.first;
        let extent = if matches!(first, Load::Clear(_)) {
            // An earlier pass wants all of it to be cleared.
            all(size)
        } else {
            let clears = self.clears.iter();
            clears.fold(pass.area, |all, (area, _)| all.union(area))
        };
        let commands = self.commands()?;
        let trims = self.trims && is_plain(&pass);
        let encoder = autoreleasepool(|_| {
            let descriptor = MTLRenderPassDescriptor::renderPassDescriptor();
            // SAFETY: there are 8 of them.
            let color = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
            color.setTexture(has_colors.then_some(&*texture));
            color.setLoadAction(match first {
                _ if !has_colors => MTLLoadAction::DontCare,
                Load::Keep => MTLLoadAction::Load,
                Load::Clear(_) => MTLLoadAction::Clear,
                Load::Discard => MTLLoadAction::DontCare,
            });
            if let Load::Clear(channels) = first {
                let [red, green, blue, alpha] = channels.map(f64::from);
                color.setClearColor(MTLClearColor {
                    red,
                    green,
                    blue,
                    alpha,
                });
            }
            color.setStoreAction(if has_colors {
                MTLStoreAction::Store
            } else {
                MTLStoreAction::DontCare
            });
            if let Some(resolve) = &resolve {
                color.setResolveTexture(Some(resolve));
                color.setStoreAction(MTLStoreAction::StoreAndMultisampleResolve);
            }
            if let Some(depth) = &depth {
                let attachment = descriptor.depthAttachment();
                attachment.setTexture(Some(depth));
                attachment.setLoadAction(MTLLoadAction::Clear);
                attachment.setClearDepth(1.0);
                // Shaders can only look at those with one sample.
                attachment.setStoreAction(if samples == 1 {
                    MTLStoreAction::Store
                } else {
                    MTLStoreAction::DontCare
                });
            }
            if trims {
                // The rest isn't loaded, nor stored.
                descriptor.setRenderTargetWidth(extent.right as usize);
                descriptor.setRenderTargetHeight(extent.bottom as usize);
            }
            commands.renderCommandEncoderWithDescriptor(&descriptor)
        })?;
        encoder.setViewport(MTLViewport {
            originX: 0.0,
            originY: 0.0,
            width: size.0.into(),
            height: size.1.into(),
            znear: 0.0,
            zfar: 1.0,
        });
        encoder.setFrontFacingWinding(MTLWinding::CounterClockwise);
        Some(Painting {
            encoder,
            onto: Onto {
                format: if has_colors {
                    pixel_format(format)
                } else {
                    MTLPixelFormat::Invalid
                },
                samples,
                depth: depth.is_some(),
            },
            size,
            extent: if trims { extent } else { all(size) },
            pipeline: None,
            numbers: None,
            textures: [None; MAX_TEXTURES],
            sampled: [false; MAX_TEXTURES],
            buffers: [None; MAX_LAYOUTS],
            scissor: None,
        })
    }

    /// Whether samples can be averaged at the end of the pass. That writes the whole texture, and old graphics processors
    /// can't also keep the samples then.
    fn resolves_at_once(&self, pass: &Pass, size: (u32, u32)) -> bool {
        self.resolves && pass.area == all(size)
    }

    /// Averages the samples of the area of a pass that has ended.
    fn resolve(&mut self, pass: &Pass) -> Option<()> {
        let (from, format, _) = self.target(pass.target?)?;
        let size = (from.width() as u32, from.height() as u32);
        let to = self.textures.get(pass.resolve?.0)?.texture.clone()?;
        if self.resolves_at_once(pass, size) || pass.area.is_empty() {
            return Some(());
        }
        let is_whole = pass.area == all(size);
        let average = if is_whole {
            to.clone()
        } else {
            let fits = |t: &Object<dyn MTLTexture>| {
                (t.width() as u32, t.height() as u32) == size
                    && t.pixelFormat() == pixel_format(format)
            };
            match self.average.take().filter(fits) {
                Some(average) => average,
                None => self.make_texture(&TextureInfo::new(size.0, size.1, format))?,
            }
        };
        let commands = self.commands()?;
        let action = if self.resolves {
            MTLStoreAction::StoreAndMultisampleResolve
        } else {
            MTLStoreAction::MultisampleResolve
        };
        autoreleasepool(|_| {
            let descriptor = MTLRenderPassDescriptor::renderPassDescriptor();
            // SAFETY: there are 8 of them.
            let color = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
            color.setTexture(Some(&from));
            color.setLoadAction(MTLLoadAction::Load);
            color.setResolveTexture(Some(&average));
            color.setStoreAction(action);
            commands.renderCommandEncoderWithDescriptor(&descriptor)
        })?
        .endEncoding();
        if !is_whole {
            let area = &pass.area;
            self.copy_pixels(&average, area, &to, (area.left, area.top));
            self.average = Some(average);
        }
        Some(())
    }

    /// Copies pixels that both textures have.
    fn copy_pixels(
        &mut self,
        from: &ProtocolObject<dyn MTLTexture>,
        area: &IRect,
        to: &ProtocolObject<dyn MTLTexture>,
        at: (i32, i32),
    ) {
        let Some(copier) = self.copier() else { return };
        // SAFETY: the callers have checked that both have them.
        unsafe {
            copier.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                from,
                0,
                0,
                origin(area.left, area.top),
                size(area),
                to,
                0,
                0,
                origin(at.0, at.1),
            );
        }
    }

    /// Something was asked for that isn't possible, and is left out.
    fn refuse(&mut self, problem: &str) {
        self.problem.get_or_insert_with(|| problem.into());
    }

    /// Whether there can be such a texture. Metal ends the program if one is made that can't be.
    fn is_possible(&self, info: &TextureInfo) -> bool {
        let sides = 1..=self.info.max_texture;
        let longest = info.width.max(info.height);
        sides.contains(&info.width)
            && sides.contains(&info.height)
            && info.levels <= longest.ilog2() + 1
            && (info.samples <= 1
                || info.levels <= 1
                    && self
                        .device
                        .supportsTextureSampleCount(info.samples as usize))
    }

    /// Makes a texture that is possible.
    fn make_texture(&mut self, info: &TextureInfo) -> Option<Object<dyn MTLTexture>> {
        let texture = autoreleasepool(|_| {
            // SAFETY: a plain constructor.
            let descriptor = unsafe {
                MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                    pixel_format(info.format),
                    info.width as usize,
                    info.height as usize,
                    false,
                )
            };
            descriptor.setStorageMode(MTLStorageMode::Private);
            let mut usage = MTLTextureUsage::ShaderRead;
            if info.format != Format::Rgba32f {
                usage |= MTLTextureUsage::RenderTarget;
            }
            // SAFETY: `is_possible` has looked at these numbers.
            unsafe {
                descriptor.setMipmapLevelCount(info.levels.max(1) as usize);
                if info.samples > 1 {
                    descriptor.setTextureType(MTLTextureType::MTLTextureType2DMultisample);
                    descriptor.setSampleCount(info.samples as usize);
                    usage = MTLTextureUsage::RenderTarget;
                }
            }
            descriptor.setUsage(usage);
            self.device.newTextureWithDescriptor(&descriptor)
        });
        if texture.is_none() {
            self.fail("there is no memory for a texture");
        }
        texture
    }

    /// Finds memory for pixels on their way, and returns where it starts.
    fn stage(&mut self, size: usize) -> Option<(Object<dyn MTLBuffer>, usize)> {
        let now = self.now();
        if size > STAGE {
            self.waiting += size;
            // Only for this. The command buffer keeps it until it is done.
            return Some((self.memory(size).buffer?, 0));
        }
        let start = self.staged.next_multiple_of(256);
        let fits = start + size <= STAGE;
        if let Some(last) = self.stages.last_mut()
            && fits
        {
            last.used = now;
            self.staged = start + size;
            return Some((last.buffer.clone()?, start));
        }
        self.waiting += STAGE;
        let done = self.done();
        let stage = match self.stages.iter().position(|s| s.used <= done) {
            Some(i) => self.stages.remove(i),
            None => self.memory(STAGE),
        };
        let buffer = stage.buffer.clone();
        self.stages.push(Memory { used: now, ..stage });
        self.staged = size;
        Some((buffer?, 0))
    }

    fn sampler(&mut self, filter: Filter, edges: [Edge; 2]) -> Option<Object<dyn MTLSamplerState>> {
        let kind = (filter, edges);
        if let Some((_, sampler)) = self.samplers.iter().find(|s| s.0 == kind) {
            return Some(sampler.clone());
        }
        let descriptor = MTLSamplerDescriptor::new();
        let smooth = match filter {
            Filter::Nearest => MTLSamplerMinMagFilter::Nearest,
            Filter::Linear | Filter::Mipmaps => MTLSamplerMinMagFilter::Linear,
        };
        descriptor.setMinFilter(smooth);
        descriptor.setMagFilter(smooth);
        if filter == Filter::Mipmaps {
            descriptor.setMipFilter(MTLSamplerMipFilter::Linear);
        }
        let [across, down] = edges.map(|e| match e {
            Edge::Hold => MTLSamplerAddressMode::ClampToEdge,
            Edge::Repeat => MTLSamplerAddressMode::Repeat,
            Edge::Mirror => MTLSamplerAddressMode::MirrorRepeat,
        });
        descriptor.setSAddressMode(across);
        descriptor.setTAddressMode(down);
        let sampler = self.device.newSamplerStateWithDescriptor(&descriptor)?;
        self.samplers.push((kind, sampler.clone()));
        Some(sampler)
    }

    /// Names may stand for something else from now on.
    fn forget(&mut self) {
        if let Encoder::Paint(painting) = &mut self.encoder {
            painting.forget();
        }
    }
}

/// Copies pixels whose first and third channel change places.
fn swap_channels(from: &[u8], to: &mut [u8]) {
    let pixels = from.as_chunks::<4>().0.iter();
    for (&[a, b, c, d], to) in pixels.zip(to.as_chunks_mut::<4>().0) {
        *to = [c, b, a, d];
    }
}

/// The bytes of a buffer from `start` on. They live as long as the buffer, and may be used while no command buffer that
/// isn't done does so.
///
/// # Safety
/// `start + len` must not be more than its size.
unsafe fn contents(buffer: &ProtocolObject<dyn MTLBuffer>, start: usize, len: usize) -> *mut [u8] {
    // SAFETY: the memory is shared, and the caller promises that this is a part of it.
    let first = unsafe { buffer.contents().as_ptr().cast::<u8>().add(start) };
    std::ptr::slice_from_raw_parts_mut(first, len)
}

impl Device for Metal {
    fn info(&self) -> &Info {
        &self.info
    }

    fn is_lost(&mut self) -> bool {
        self.done();
        self.lost
    }

    fn check(&mut self) -> Option<String> {
        self.done();
        self.problem.take()
    }

    fn buffer(&mut self, _: BufferKind, size: u32) -> Buffer {
        let memory = self.memory(size as usize);
        Buffer(self.buffers.add(memory))
    }

    fn write_buffer(&mut self, buffer: Buffer, offset: u32, data: &[u8]) {
        let now = self.now();
        let Some(&mut Memory { size, used, .. }) = self.buffers.get(buffer.0) else {
            return;
        };
        let offset = offset as usize;
        if data.is_empty() || offset + data.len() > size {
            return;
        }
        if used == now && !self.open {
            // Another frame begins, although nobody has sent the last one.
            self.send();
        }
        if used > self.done() {
            // It is still read, so this one gets new memory. Only the processor writes there, so the old one can be copied
            // at any time.
            let new = self.memory(size);
            let Some(memory) = self.buffers.get(buffer.0) else {
                return;
            };
            let old = std::mem::replace(memory, new);
            if let (Some(old), Some(new)) = (&old.buffer, &memory.buffer)
                && data.len() < size
            {
                // SAFETY: both have this size. Nobody writes to the old one, and the new one isn't used yet.
                unsafe { (*contents(new, 0, size)).copy_from_slice(&*contents(old, 0, size)) };
            }
            self.forget();
        }
        if let Some(memory) = self.buffers.get(buffer.0)
            && let Some(buffer) = &memory.buffer
        {
            // SAFETY: checked above, and no command buffer uses it.
            unsafe { &mut *contents(buffer, offset, data.len()) }.copy_from_slice(data);
        }
    }

    fn free_buffer(&mut self, buffer: Buffer) {
        // Command buffers keep what they use.
        self.buffers.take(buffer.0);
        self.forget();
    }

    fn texture(&mut self, info: &TextureInfo) -> Texture {
        let texture = if self.is_possible(info) {
            self.make_texture(info)
        } else {
            self.refuse("a texture that is empty or too large, or has too many levels or samples");
            None
        };
        let sampler = self.sampler(info.filter, info.edges);
        Texture(self.textures.add(Picture {
            texture,
            sampler,
            info: *info,
        }))
    }

    fn size(&mut self, texture: Texture) -> Option<(u32, u32)> {
        let info = &self.textures.get(texture.0)?.info;
        Some((info.width, info.height))
    }

    fn write_texture(&mut self, texture: Texture, level: u32, area: IRect, data: &[u8]) {
        if self.open {
            return self.refuse("a texture written during a pass");
        }
        let Some(t) = self.textures.get(texture.0) else {
            return;
        };
        let info = t.info;
        let Some(to) = t.texture.clone() else { return };
        let row = area.width() * pixel_size(info.format);
        let bytes = row * area.height();
        let half = |v: u32| (v >> level).max(1);
        let room = all((half(info.width), half(info.height)));
        let fits = level < info.levels.max(1) && room.contains(&area) && data.len() >= bytes;
        if bytes == 0 || !fits || info.samples > 1 {
            return;
        }
        if self.waiting > MOST_WAITING {
            self.send();
        }
        let Some((buffer, start)) = self.stage(bytes) else {
            return;
        };
        // SAFETY: `stage` found room for so many bytes that nothing uses.
        let room = unsafe { &mut *contents(&buffer, start, bytes) };
        if info.format == Format::Rgba8 {
            swap_channels(&data[..bytes], room);
        } else {
            room.copy_from_slice(&data[..bytes]);
        }
        let Some(copier) = self.copier() else { return };
        // SAFETY: both have these pixels, as checked above.
        unsafe {
            copier.copyFromBuffer_sourceOffset_sourceBytesPerRow_sourceBytesPerImage_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                &buffer,
                start,
                row,
                bytes,
                size(&area),
                &to,
                0,
                level as usize,
                origin(area.left, area.top),
            );
        }
    }

    fn make_mipmaps(&mut self, texture: Texture) {
        if self.open {
            return self.refuse("smaller versions made during a pass");
        }
        let Some(t) = self.textures.get(texture.0) else {
            return;
        };
        if t.info.levels > 1
            && let Some(texture) = t.texture.clone()
            && let Some(copier) = self.copier()
        {
            copier.generateMipmapsForTexture(&texture);
        }
    }

    fn free_texture(&mut self, texture: Texture) {
        if self
            .pass
            .is_some_and(|p| p.place() == Some(Target::Texture(texture)))
        {
            self.finish();
        }
        self.textures.take(texture.0);
        self.forget();
    }

    fn pipeline(&mut self, info: &PipelineInfo) -> Result<Pipeline, String> {
        self.pipelines.make(&self.device, info)
    }

    fn free_pipeline(&mut self, pipeline: Pipeline) {
        self.pipelines.free(pipeline);
        self.forget();
    }

    fn begin(&mut self, pass: &Pass) {
        let size = match pass.place() {
            None => return self.finish(),
            Some(Target::Window(width, height)) => (width, height),
            Some(Target::Texture(t)) => match self.textures.get(t.0) {
                Some(t) => (t.info.width, t.info.height),
                None => return self.finish(),
            },
        };
        let pass = Pass {
            area: pass.area.intersect(&all(size)),
            ..*pass
        };
        let whole = pass.area == all(size);
        let goes_on = self
            .pass
            .is_some_and(|last| last.target == pass.target && is_plain(&last) && is_plain(&pass))
            && (!whole || pass.load == Load::Keep)
            && match &self.encoder {
                Encoder::Paint(painting) => painting.extent.contains(&pass.area),
                _ => true,
            };
        if !goes_on {
            self.finish();
            if whole {
                self.first = pass.load;
            }
        }
        if let Load::Clear(color) = pass.load
            && !whole
            && !pass.area.is_empty()
            && pass.target.is_some()
        {
            self.clears.push((pass.area, color));
        }
        (self.pass, self.open) = (Some(pass), true);
    }

    fn draw(&mut self, draw: &Draw) {
        let Some(pass) = self.pass.filter(|_| self.open) else {
            return;
        };
        let clip = draw.clip.intersect(&pass.area);
        if clip.is_empty() || draw.count == 0 || draw.instances == 0 {
            return;
        }
        if self.paint().is_none() {
            return;
        }
        let now = self.now();
        let spare = self.sampler(Filter::Nearest, [Edge::Hold; 2]);
        let Self {
            encoder: Encoder::Paint(painting),
            pipelines,
            buffers,
            textures,
            device,
            ..
        } = self
        else {
            return;
        };
        if painting.pipeline != Some(draw.pipeline) {
            let Some(program) = pipelines.get(device, draw.pipeline, painting.onto.depth) else {
                return;
            };
            painting.pipeline = Some(draw.pipeline);
            painting.encoder.setRenderPipelineState(program.state);
            painting.encoder.setDepthStencilState(program.depth);
            painting.encoder.setCullMode(program.cull);
        }
        let Some(primitive) = pipelines.primitive(draw.pipeline) else {
            return;
        };
        painting.clip(&clip);
        painting.tell(draw.uniforms);
        let encoder = &painting.encoder;
        for (i, texture) in draw.textures.iter().take(MAX_TEXTURES).enumerate() {
            if texture.is_none() && !painting.sampled[i] {
                // Shaders that name one need it even if they don't use it.
                painting.sampled[i] = true;
                // SAFETY: there are more places than this.
                unsafe {
                    encoder.setFragmentSamplerState_atIndex(spare.as_deref(), i);
                    encoder.setVertexSamplerState_atIndex(spare.as_deref(), i);
                }
            }
            if texture.is_none() || painting.textures[i] == *texture {
                continue;
            }
            let Some(t) = texture.and_then(|t| textures.get(t.0)) else {
                continue;
            };
            painting.textures[i] = *texture;
            painting.sampled[i] = true;
            let (picture, sampler) = (t.texture.as_deref(), t.sampler.as_deref());
            // SAFETY: there are more places than this.
            unsafe {
                encoder.setFragmentTexture_atIndex(picture, i);
                encoder.setFragmentSamplerState_atIndex(sampler, i);
                encoder.setVertexTexture_atIndex(picture, i);
                encoder.setVertexSamplerState_atIndex(sampler, i);
            }
        }
        for (i, &(name, start)) in draw.buffers.iter().take(MAX_LAYOUTS).enumerate() {
            let before = painting.buffers[i];
            if before == Some((name, start)) {
                continue;
            }
            let Some(memory) = buffers.get(name.0) else {
                return;
            };
            memory.used = now;
            painting.buffers[i] = Some((name, start));
            // SAFETY: shaders read what the layouts and the number of vertices say, which the caller has to get right.
            unsafe {
                if before.is_some_and(|b| b.0 == name) {
                    encoder.setVertexBufferOffset_atIndex(start as usize, i + 1);
                } else {
                    let buffer = memory.buffer.as_deref();
                    encoder.setVertexBuffer_offset_atIndex(buffer, start as usize, i + 1);
                }
            }
        }
        let (count, instances) = (draw.count as usize, draw.instances as usize);
        let Some((name, start, wide)) = draw.indices else {
            // SAFETY: as above.
            unsafe {
                encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                    primitive, 0, count, instances,
                );
            }
            return;
        };
        let Some(memory) = buffers.get(name.0) else {
            return;
        };
        memory.used = now;
        let (kind, bytes) = if wide {
            (MTLIndexType::UInt32, 4)
        } else {
            (MTLIndexType::UInt16, 2)
        };
        if let Some(buffer) = &memory.buffer
            && start as usize + count * bytes <= memory.size
        {
            // SAFETY: the buffer has so many indices, and what they mean is as above.
            unsafe {
                encoder.drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset_instanceCount(
                    primitive,
                    count,
                    kind,
                    buffer,
                    start as usize,
                    instances,
                );
            }
        }
    }

    fn end(&mut self) {
        let Some(pass) = self.pass.filter(|_| self.open) else {
            return;
        };
        self.open = false;
        if !is_plain(&pass) {
            // Even if nothing was drawn.
            self.paint();
            self.finish();
            if pass.resolve.is_some() {
                self.resolve(&pass);
            }
        }
    }

    fn copy(&mut self, from: Target, area: IRect, to: Target, at: (i32, i32)) {
        if area.is_empty() {
            return;
        }
        if self.open {
            return self.refuse("a copy during a pass");
        }
        // What has been painted so far is what counts.
        self.finish();
        let (Some(from), Some(to)) = (self.target(from), self.target(to)) else {
            return;
        };
        let there = IRect::new(at.0, at.1, area.width() as i32, area.height() as i32);
        let has = |t: &ProtocolObject<dyn MTLTexture>, area: &IRect| {
            all((t.width() as u32, t.height() as u32)).contains(area)
        };
        if from.1 != to.1 || !has(&from.0, &area) || !has(&to.0, &there) {
            return self.refuse("a copy between targets that don't fit");
        }
        self.copy_pixels(&from.0, &area, &to.0, at);
    }

    fn read(&mut self, from: Target, area: IRect) -> Vec<u32> {
        let pixels = area.width() * area.height();
        let mut out = vec![0_u32; pixels];
        self.finish();
        let Some((texture, format, samples)) = self.target(from) else {
            return out;
        };
        let room = all((texture.width() as u32, texture.height() as u32));
        if pixels == 0 {
            return out;
        }
        let is_known = matches!(format, Format::Rgba8 | Format::R8);
        if !is_known || samples > 1 || !room.contains(&area) {
            self.refuse("pixels that can't be read");
            return out;
        }
        let row = pixel_size(format) * area.width();
        let bytes = row * area.height();
        let (Some(buffer), Some(copier)) = (self.memory(bytes).buffer, self.copier()) else {
            return out;
        };
        // SAFETY: the texture has these pixels, and the buffer has room for them.
        unsafe {
            copier.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toBuffer_destinationOffset_destinationBytesPerRow_destinationBytesPerImage(
                &texture,
                0,
                0,
                origin(area.left, area.top),
                size(&area),
                &buffer,
                0,
                row,
                bytes,
            );
        }
        self.send();
        self.wait();
        // SAFETY: it has so many bytes, and everything that uses it is done.
        let bytes = unsafe { &*contents(&buffer, 0, bytes) };
        if format == Format::R8 {
            for (out, &red) in out.iter_mut().zip(bytes) {
                *out = u32::from_le_bytes([red, 0, 0, 255]);
            }
            return out;
        }
        for (out, &[b, g, r, a]) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *out = u32::from_le_bytes([r, g, b, a]);
        }
        out
    }

    fn submit(&mut self) {
        self.finish();
        let Some(drawable) = self.drawable.take() else {
            return self.send();
        };
        let drawable: &ProtocolObject<dyn MTLDrawable> = ProtocolObject::from_ref(&*drawable);
        if self.screen.is_resizing() {
            // Together with the window's new size, which needs the picture to be on its way.
            self.send();
            if let Some(last) = self.sent.back() {
                last.waitUntilScheduled();
            }
            drawable.present();
        } else {
            if let Some(commands) = self.commands() {
                commands.presentDrawable(drawable);
            }
            self.send();
        }
    }

    fn rest(&mut self) {
        self.send();
        if let Some(last) = self.sent.back() {
            last.waitUntilScheduled();
        }
        self.average = None;
        self.tidy(0);
    }
}

impl Drop for Metal {
    fn drop(&mut self) {
        // Encoders must have an end.
        self.first = Load::Keep;
        self.clears.clear();
        self.finish();
    }
}
