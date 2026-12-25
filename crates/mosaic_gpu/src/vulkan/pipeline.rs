//! What draws on the card: shaders with everything that is fixed about them.

use std::ptr::null;

use mosaic_vulkan::{Error, Shared, vk};

use super::pixel;
use crate::device::{Attribute, Cull, Depth, Format, Mix, PipelineInfo, Primitive};

/// As many attributes and buffers as every card takes.
const MAX_ATTRIBUTES: usize = 16;
pub(super) const MAX_BUFFERS: usize = 8;

/// A pipeline, and what the passes and the draws with it have to be like.
#[derive(Clone, Copy)]
pub(super) struct Program {
    pub handle: vk::Pipeline,
    pub fits: Fits,
    /// How many buffers it reads.
    pub buffers: usize,
}

/// What a pass and the pipelines in it have in common.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Fits {
    pub format: Option<Format>,
    pub distances: bool,
    pub samples: u32,
}

/// How Vulkan calls so many numbers in a row. The names of those with one, two, three and four have the same distance.
fn row(first: i32, distance: i32, count: u8) -> i32 {
    first + distance * (i32::from(count.clamp(1, 4)) - 1)
}

fn attribute(kind: Attribute) -> i32 {
    match kind {
        Attribute::Float(n) => row(vk::FORMAT_R32_SFLOAT, 3, n),
        Attribute::Uint(n) => row(vk::FORMAT_R32_UINT, 3, n),
        Attribute::Short(n) => row(vk::FORMAT_R16_SINT, 7, n),
        Attribute::Color => vk::FORMAT_R8G8B8A8_UNORM,
    }
}

fn blending(mix: Mix) -> vk::PipelineColorBlendAttachmentState {
    // What the new color, the old one and the old opacity are multiplied with.
    let (new, old, old_alpha) = match mix {
        Mix::Replace => (
            vk::BLEND_FACTOR_ONE,
            vk::BLEND_FACTOR_ZERO,
            vk::BLEND_FACTOR_ZERO,
        ),
        Mix::Over => {
            let rest = vk::BLEND_FACTOR_ONE_MINUS_SRC_ALPHA;
            (vk::BLEND_FACTOR_ONE, rest, rest)
        }
        Mix::Plus => (
            vk::BLEND_FACTOR_ONE,
            vk::BLEND_FACTOR_ONE,
            vk::BLEND_FACTOR_ONE,
        ),
        Mix::Screen => (
            vk::BLEND_FACTOR_ONE,
            vk::BLEND_FACTOR_ONE_MINUS_SRC_COLOR,
            vk::BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        ),
        Mix::Times => (
            vk::BLEND_FACTOR_ZERO,
            vk::BLEND_FACTOR_SRC_COLOR,
            vk::BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        ),
    };
    vk::PipelineColorBlendAttachmentState {
        blend_enable: (mix != Mix::Replace).into(),
        src_color_blend_factor: new,
        dst_color_blend_factor: old,
        src_alpha_blend_factor: vk::BLEND_FACTOR_ONE,
        dst_alpha_blend_factor: old_alpha,
        // All four channels. The two are always added, which is 0.
        color_write_mask: 0xf,
        ..Default::default()
    }
}

/// The words of a shader for the card, which is only needed until the pipeline is there.
struct Module<'a>(&'a Shared, vk::ShaderModule);

impl<'a> Module<'a> {
    fn new(shared: &'a Shared, words: &[u32]) -> Result<Self, Error> {
        let info = vk::ShaderModuleCreateInfo {
            code_size: size_of_val(words),
            p_code: words.as_ptr(),
            ..Default::default()
        };
        let mut module = Self(shared, vk::ShaderModule::NULL);
        // SAFETY: there is room for the module, and as many words as it says.
        let made = unsafe {
            (shared.vk.vkCreateShaderModule)(
                shared.handle,
                &raw const info,
                null(),
                &raw mut module.1,
            )
        };
        Error::check(made)?;
        Ok(module)
    }
}

impl Drop for Module<'_> {
    fn drop(&mut self) {
        // SAFETY: pipelines don't need it any more once they are made.
        unsafe { (self.0.vk.vkDestroyShaderModule)(self.0.handle, self.1, null()) };
    }
}

/// Makes a pipeline from the words for vertices and for pixels. The second ones can be missing if there are no colors.
pub(super) fn make(
    shared: &Shared,
    of: &vk::OfPainting,
    layout: vk::PipelineLayout,
    words: [Option<&[u32]>; 2],
    info: &PipelineInfo,
) -> Result<Program, Error> {
    let fits = Fits {
        format: info.format,
        distances: info.depth != Depth::Ignore,
        samples: info.samples.max(1),
    };
    let count: usize = info.layouts.iter().map(|l| l.attributes.len()).sum();
    if count > MAX_ATTRIBUTES || info.layouts.len() > MAX_BUFFERS {
        return Err(Error::Refused("too many attributes".into()));
    }
    let mut modules = Vec::new();
    for words in words.into_iter().flatten() {
        modules.push(Module::new(shared, words)?);
    }
    let stages = [vk::SHADER_STAGE_VERTEX_BIT, vk::SHADER_STAGE_FRAGMENT_BIT];
    let stages: Vec<_> = stages
        .into_iter()
        .zip(&modules)
        .map(|(stage, module)| vk::PipelineShaderStageCreateInfo {
            stage,
            module: module.1,
            p_name: c"main".as_ptr(),
            ..Default::default()
        })
        .collect();
    let (mut buffers, mut attributes) = (Vec::new(), Vec::new());
    for (binding, layout) in (0..).zip(info.layouts) {
        buffers.push(vk::VertexInputBindingDescription {
            binding,
            stride: layout.stride,
            input_rate: if layout.instances {
                vk::VERTEX_INPUT_RATE_INSTANCE
            } else {
                0
            },
        });
        for &(kind, offset) in layout.attributes {
            attributes.push(vk::VertexInputAttributeDescription {
                location: attributes.len() as u32,
                binding,
                format: attribute(kind),
                offset,
            });
        }
    }
    let vertices = vk::PipelineVertexInputStateCreateInfo {
        vertex_binding_description_count: buffers.len() as u32,
        p_vertex_binding_descriptions: buffers.as_ptr(),
        vertex_attribute_description_count: attributes.len() as u32,
        p_vertex_attribute_descriptions: attributes.as_ptr(),
        ..Default::default()
    };
    let assembly = vk::PipelineInputAssemblyStateCreateInfo {
        topology: match info.primitive {
            Primitive::Triangles => vk::PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
            Primitive::Strip => vk::PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP,
            Primitive::Lines => vk::PRIMITIVE_TOPOLOGY_LINE_LIST,
        },
        ..Default::default()
    };
    let viewport = vk::PipelineViewportStateCreateInfo {
        viewport_count: 1,
        scissor_count: 1,
        ..Default::default()
    };
    let raster = vk::PipelineRasterizationStateCreateInfo {
        cull_mode: match info.cull {
            Cull::None => 0,
            Cull::Back => vk::CULL_MODE_BACK_BIT,
            Cull::Front => vk::CULL_MODE_FRONT_BIT,
        },
        front_face: vk::FRONT_FACE_COUNTER_CLOCKWISE,
        line_width: 1.0,
        ..Default::default()
    };
    let samples = vk::PipelineMultisampleStateCreateInfo {
        rasterization_samples: fits.samples,
        ..Default::default()
    };
    let depth = vk::PipelineDepthStencilStateCreateInfo {
        depth_test_enable: fits.distances.into(),
        depth_write_enable: (info.depth == Depth::Nearer).into(),
        depth_compare_op: vk::COMPARE_OP_LESS,
        ..Default::default()
    };
    let mixing = blending(info.mix);
    let mixing = vk::PipelineColorBlendStateCreateInfo {
        attachment_count: fits.format.is_some().into(),
        p_attachments: &raw const mixing,
        ..Default::default()
    };
    let changing = [vk::DYNAMIC_STATE_VIEWPORT, vk::DYNAMIC_STATE_SCISSOR];
    let changing = vk::PipelineDynamicStateCreateInfo {
        dynamic_state_count: changing.len() as u32,
        p_dynamic_states: changing.as_ptr(),
        ..Default::default()
    };
    let format = fits.format.map_or(0, |format| pixel(format).0);
    let targets = vk::PipelineRenderingCreateInfo {
        color_attachment_count: fits.format.is_some().into(),
        p_color_attachment_formats: &raw const format,
        depth_attachment_format: if fits.distances {
            pixel(Format::Depth).0
        } else {
            0
        },
        ..Default::default()
    };
    let info = vk::GraphicsPipelineCreateInfo {
        p_next: (&raw const targets).cast(),
        stage_count: stages.len() as u32,
        p_stages: stages.as_ptr(),
        p_vertex_input_state: &raw const vertices,
        p_input_assembly_state: &raw const assembly,
        p_viewport_state: &raw const viewport,
        p_rasterization_state: &raw const raster,
        p_multisample_state: &raw const samples,
        p_depth_stencil_state: &raw const depth,
        p_color_blend_state: &raw const mixing,
        p_dynamic_state: &raw const changing,
        layout,
        base_pipeline_index: -1,
        ..Default::default()
    };
    let mut handle = vk::Pipeline::NULL;
    // As long as this has the queue, nobody submits anything: see `Shared::queue`.
    let queue = shared.queue();
    // SAFETY: everything that the structures point to lives until the call returns.
    let made = unsafe {
        (of.vkCreateGraphicsPipelines)(
            shared.handle,
            vk::PipelineCache::NULL,
            1,
            &raw const info,
            null(),
            &raw mut handle,
        )
    };
    drop(queue);
    Error::check(made)?;
    Ok(Program {
        handle,
        fits,
        buffers: buffers.len(),
    })
}
