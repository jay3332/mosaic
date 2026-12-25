//! Shaders of Metal, and everything about them that doesn't change between draws.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSString, ns_string};
use objc2_metal::{
    MTLBlendFactor, MTLCompareFunction, MTLCompileOptions, MTLCullMode, MTLDepthStencilDescriptor,
    MTLDepthStencilState, MTLDevice, MTLLibrary, MTLPixelFormat, MTLPrimitiveType,
    MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLVertexDescriptor, MTLVertexFormat,
    MTLVertexStepFunction,
};

use super::{MAX_LAYOUTS, Object, Onto, pixel_format};
use crate::device::{Attribute, Cull, Depth, Mix, Pipeline, PipelineInfo, Primitive};
use crate::slots::Slots;

/// What comes before every shader. [`Shader::metal`](crate::device::Shader::metal) describes it.
const COMMON: &str = "#include <metal_stdlib>
using namespace metal;
struct Numbers{float4 target;float4 u[16];float4 place(float2 p)constant{return float4(p.x*target.x-1.,1.-p.y*target.y,0.,1.);}};
";

/// Paints a part of the target in one color.
const FILL: &str =
    "vertex float4 vertex_main(uint i[[vertex_id]]){return float4(i&1?1.:-1.,i>>1?1.:-1.,0.,1.);}
fragment float4 fragment_main(constant Numbers&n[[buffer(0)]]){return n.u[0];}
";

struct Made {
    descriptor: Retained<MTLRenderPipelineDescriptor>,
    /// For passes without and with distances, each made when it is needed for the first time.
    states: [Option<Object<dyn MTLRenderPipelineState>>; 2],
    depth: Depth,
    cull: MTLCullMode,
    primitive: MTLPrimitiveType,
}

/// What an encoder has to be told about a pipeline.
pub(super) struct Program<'a> {
    pub state: &'a ProtocolObject<dyn MTLRenderPipelineState>,
    pub depth: Option<&'a ProtocolObject<dyn MTLDepthStencilState>>,
    pub cull: MTLCullMode,
}

/// All pipelines of a device.
pub(super) struct Pipelines {
    all: Slots<Made>,
    /// For each way to use distances.
    depths: [Option<Object<dyn MTLDepthStencilState>>; 3],
    fills: Vec<(Onto, Object<dyn MTLRenderPipelineState>)>,
}

/// Makes both functions of a shader, and the description of a pipeline with them.
fn compile(
    device: &ProtocolObject<dyn MTLDevice>,
    parts: &[&str],
) -> Result<Retained<MTLRenderPipelineDescriptor>, String> {
    let mut text = String::from(COMMON);
    parts.iter().for_each(|part| text.push_str(part));
    let options = MTLCompileOptions::new();
    // Otherwise numbers that aren't any may become anything.
    #[allow(deprecated)]
    options.setFastMathEnabled(false);
    let library = device
        .newLibraryWithSource_options_error(&NSString::from_str(&text), Some(&options))
        .map_err(|e| e.localizedDescription().to_string())?;
    let find = |name: &NSString| {
        library
            .newFunctionWithName(name)
            .ok_or_else(|| format!("the shader has no {name}"))
    };
    let descriptor = MTLRenderPipelineDescriptor::new();
    descriptor.setVertexFunction(Some(&*find(ns_string!("vertex_main"))?));
    descriptor.setFragmentFunction(Some(&*find(ns_string!("fragment_main"))?));
    Ok(descriptor)
}

fn state(
    device: &ProtocolObject<dyn MTLDevice>,
    descriptor: &MTLRenderPipelineDescriptor,
    depth: bool,
) -> Result<Object<dyn MTLRenderPipelineState>, String> {
    descriptor.setDepthAttachmentPixelFormat(if depth {
        MTLPixelFormat::Depth32Float
    } else {
        MTLPixelFormat::Invalid
    });
    device
        .newRenderPipelineStateWithDescriptor_error(descriptor)
        .map_err(|e| e.localizedDescription().to_string())
}

fn vertex_format(kind: Attribute) -> Option<MTLVertexFormat> {
    Some(match kind {
        Attribute::Float(1) => MTLVertexFormat::Float,
        Attribute::Float(2) => MTLVertexFormat::Float2,
        Attribute::Float(3) => MTLVertexFormat::Float3,
        Attribute::Float(4) => MTLVertexFormat::Float4,
        Attribute::Short(1) => MTLVertexFormat::Short,
        Attribute::Short(2) => MTLVertexFormat::Short2,
        Attribute::Short(3) => MTLVertexFormat::Short3,
        Attribute::Short(4) => MTLVertexFormat::Short4,
        Attribute::Color => MTLVertexFormat::UChar4Normalized,
        Attribute::Uint(1) => MTLVertexFormat::UInt,
        Attribute::Uint(2) => MTLVertexFormat::UInt2,
        Attribute::Uint(3) => MTLVertexFormat::UInt3,
        Attribute::Uint(4) => MTLVertexFormat::UInt4,
        _ => return None,
    })
}

impl Pipelines {
    pub fn new(device: &ProtocolObject<dyn MTLDevice>) -> Self {
        let depths = [Depth::Ignore, Depth::Nearer, Depth::Test].map(|depth| {
            // SAFETY: a plain constructor.
            let descriptor = unsafe { MTLDepthStencilDescriptor::new() };
            descriptor.setDepthCompareFunction(if depth == Depth::Ignore {
                MTLCompareFunction::Always
            } else {
                MTLCompareFunction::Less
            });
            descriptor.setDepthWriteEnabled(depth == Depth::Nearer);
            device.newDepthStencilStateWithDescriptor(&descriptor)
        });
        Self {
            all: Slots::new(),
            depths,
            fills: Vec::new(),
        }
    }

    pub fn make(
        &mut self,
        device: &ProtocolObject<dyn MTLDevice>,
        info: &PipelineInfo,
    ) -> Result<Pipeline, String> {
        if info.layouts.len() > MAX_LAYOUTS {
            return Err("too many buffers".into());
        }
        let descriptor = compile(device, info.shader.metal)?;
        // SAFETY: a plain constructor.
        let vertices = unsafe { MTLVertexDescriptor::new() };
        let mut index = 0;
        for (i, layout) in info.layouts.iter().enumerate() {
            // The numbers are in the first buffer.
            let place = i + 1;
            // SAFETY: there are 31 of each, and what is wrong makes the pipeline fail.
            unsafe {
                let to = vertices.layouts().objectAtIndexedSubscript(place);
                to.setStride(layout.stride as usize);
                to.setStepFunction(if layout.instances {
                    MTLVertexStepFunction::PerInstance
                } else {
                    MTLVertexStepFunction::PerVertex
                });
                for &(kind, offset) in layout.attributes {
                    if index == 16 {
                        return Err("too many attributes".into());
                    }
                    let to = vertices.attributes().objectAtIndexedSubscript(index);
                    to.setFormat(vertex_format(kind).ok_or("an attribute with too many numbers")?);
                    to.setOffset(offset as usize);
                    to.setBufferIndex(place);
                    index += 1;
                }
            }
        }
        descriptor.setVertexDescriptor(Some(&vertices));
        // SAFETY: there are 8 of them.
        let color = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
        color.setPixelFormat(info.format.map_or(MTLPixelFormat::Invalid, pixel_format));
        // What the new color, the old one and the old opacity are multiplied with.
        type By = MTLBlendFactor;
        let by = match info.mix {
            _ if info.format.is_none() => None,
            Mix::Replace => None,
            Mix::Over => Some((By::One, By::OneMinusSourceAlpha, By::OneMinusSourceAlpha)),
            Mix::Plus => Some((By::One, By::One, By::One)),
            Mix::Screen => Some((By::One, By::OneMinusSourceColor, By::OneMinusSourceColor)),
            Mix::Times => Some((By::Zero, By::SourceColor, By::OneMinusSourceAlpha)),
        };
        if let Some((new, old, old_alpha)) = by {
            color.setBlendingEnabled(true);
            color.setSourceRGBBlendFactor(new);
            color.setSourceAlphaBlendFactor(By::One);
            color.setDestinationRGBBlendFactor(old);
            color.setDestinationAlphaBlendFactor(old_alpha);
        }
        descriptor.setRasterSampleCount(info.samples.max(1) as usize);
        let depth = info.depth != Depth::Ignore;
        let mut states = [None, None];
        states[usize::from(depth)] = Some(state(device, &descriptor, depth)?);
        Ok(Pipeline(self.all.add(Made {
            descriptor,
            states,
            depth: info.depth,
            cull: match info.cull {
                Cull::None => MTLCullMode::None,
                Cull::Back => MTLCullMode::Back,
                Cull::Front => MTLCullMode::Front,
            },
            primitive: match info.primitive {
                Primitive::Triangles => MTLPrimitiveType::Triangle,
                Primitive::Strip => MTLPrimitiveType::TriangleStrip,
                Primitive::Lines => MTLPrimitiveType::Line,
            },
        })))
    }

    pub fn free(&mut self, pipeline: Pipeline) {
        self.all.take(pipeline.0);
    }

    pub fn primitive(&mut self, pipeline: Pipeline) -> Option<MTLPrimitiveType> {
        self.all.get(pipeline.0).map(|p| p.primitive)
    }

    /// A pipeline for a pass with or without distances.
    pub fn get(
        &mut self,
        device: &ProtocolObject<dyn MTLDevice>,
        pipeline: Pipeline,
        depth: bool,
    ) -> Option<Program<'_>> {
        let made = self.all.get(pipeline.0)?;
        let slot = &mut made.states[usize::from(depth)];
        if slot.is_none() {
            *slot = state(device, &made.descriptor, depth).ok();
        }
        Some(Program {
            state: slot.as_deref()?,
            depth: self.depths[made.depth as usize].as_deref(),
            cull: made.cull,
        })
    }

    /// For painting without looking at distances.
    pub fn no_depth(&self) -> Option<&ProtocolObject<dyn MTLDepthStencilState>> {
        self.depths[Depth::Ignore as usize].as_deref()
    }

    /// What fills a part of such a target with one color.
    pub fn fill(
        &mut self,
        device: &ProtocolObject<dyn MTLDevice>,
        onto: Onto,
    ) -> Option<Object<dyn MTLRenderPipelineState>> {
        if let Some((_, state)) = self.fills.iter().find(|f| f.0 == onto) {
            return Some(state.clone());
        }
        let descriptor = compile(device, &[FILL]).ok()?;
        // SAFETY: there are 8 of them.
        let color = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
        color.setPixelFormat(onto.format);
        descriptor.setRasterSampleCount(onto.samples);
        let made = state(device, &descriptor, onto.depth).ok()?;
        self.fills.push((onto, made.clone()));
        Some(made)
    }
}
