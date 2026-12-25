//! A device for Vulkan from version 1.3 on.
//!
//! What is written goes into memory that the card can read, and is copied from there in the order of the calls, so nothing has to wait for frames that
//! are still being painted.
//!
//! Textures rest in the way in which shaders look at them. A pass or a copy changes that for the textures that it needs, and the next pass changes it
//! back, for all at once. These barriers only name the stages that matter: on a card of NVIDIA, they cost 1.3 µs for each pass, and those that wait
//! for everything 3.4.

mod packed;
mod pipeline;

use std::collections::VecDeque;
use std::num::NonZeroU32;
use std::ops::Range;
use std::ptr::null;

use mosaic_paint::IRect;
use mosaic_vulkan::{Card, Error, Part, Place, vk};

use crate::device::{
    Buffer, BufferKind, Device, Draw, Edge, Filter, Format, Info, Load, MAX_TEXTURES, MAX_UNIFORMS,
    Pass, Pipeline, PipelineInfo, Spirv, Target, Texture, TextureInfo,
};
use crate::record::bytes;
use crate::slots::Slots;
use pipeline::{Fits, MAX_BUFFERS, Program};

/// The numbers that shaders get: about the target, and those of the draw.
type Numbers = [[f32; 4]; 1 + MAX_UNIFORMS];

/// Bytes of a piece of memory in which numbers and small copies wait for the card. A frame of a usual window needs less.
const ROOM: usize = 256 << 10;

/// So many bytes may wait for a pass or a picture before they are sent early.
const MOST_WAITING: usize = 32 << 20;

/// How many combinations of textures there are room for in a pool.
const SETS: u32 = 64;

/// How many frames may be on their way at once. A ring of three buffers then always has one that nobody uses.
const FRAMES: u64 = 2;

/// How many writes to a texture are compared with a new one before all of them are waited for.
const MOST_FRESH: usize = 64;

/// The name of something that couldn't be made. Everything treats it like something that is gone.
const NOTHING: NonZeroU32 = NonZeroU32::MAX;

/// How Vulkan calls a format, and how many bytes a pixel has.
fn pixel(format: Format) -> (i32, usize) {
    match format {
        Format::R8 => (vk::FORMAT_R8_UNORM, 1),
        Format::Rgba8 => (vk::FORMAT_R8G8B8A8_UNORM, 4),
        Format::Rgba16f => (vk::FORMAT_R16G16B16A16_SFLOAT, 8),
        Format::Rgba32f => (vk::FORMAT_R32G32B32A32_SFLOAT, 16),
        Format::Depth => (vk::FORMAT_D32_SFLOAT, 4),
    }
}

/// What a texture consists of, as Vulkan calls it.
fn aspect(format: Format) -> u32 {
    match format {
        Format::Depth => vk::IMAGE_ASPECT_DEPTH_BIT,
        _ => vk::IMAGE_ASPECT_COLOR_BIT,
    }
}

/// All pixels of something with this size.
fn all((width, height): (u32, u32)) -> IRect {
    IRect::new(0, 0, width as i32, height as i32)
}

fn refused<T>(why: &str) -> Result<T, Error> {
    Err(Error::Refused(why.into()))
}

/// What the card did last with a texture. That says how it lies in memory, and what has to end before something else begins.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Use {
    /// Nothing yet, so there can be anything in it.
    New,
    /// Shaders look at it.
    Look,
    /// It is painted on.
    Paint,
    /// Something is copied from it.
    Give,
    /// Something is copied to it.
    Take,
}

impl Use {
    /// How it lies in memory, the stages that do this, and what they do there.
    fn place(self, format: Format) -> (i32, u64, u64) {
        match self {
            Self::New => (vk::IMAGE_LAYOUT_UNDEFINED, 0, 0),
            Self::Look => (
                vk::IMAGE_LAYOUT_READ_ONLY_OPTIMAL,
                vk::PIPELINE_STAGE_2_VERTEX_SHADER_BIT | vk::PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT,
                vk::ACCESS_2_SHADER_SAMPLED_READ_BIT,
            ),
            Self::Paint if format == Format::Depth => (
                vk::IMAGE_LAYOUT_ATTACHMENT_OPTIMAL,
                vk::PIPELINE_STAGE_2_EARLY_FRAGMENT_TESTS_BIT
                    | vk::PIPELINE_STAGE_2_LATE_FRAGMENT_TESTS_BIT,
                vk::ACCESS_2_DEPTH_STENCIL_ATTACHMENT_READ_BIT
                    | vk::ACCESS_2_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT,
            ),
            Self::Paint => (
                vk::IMAGE_LAYOUT_ATTACHMENT_OPTIMAL,
                vk::PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT,
                vk::ACCESS_2_COLOR_ATTACHMENT_READ_BIT | vk::ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT,
            ),
            Self::Give => (
                vk::IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                vk::PIPELINE_STAGE_2_ALL_TRANSFER_BIT,
                vk::ACCESS_2_TRANSFER_READ_BIT,
            ),
            Self::Take => (
                vk::IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                vk::PIPELINE_STAGE_2_ALL_TRANSFER_BIT,
                vk::ACCESS_2_TRANSFER_WRITE_BIT,
            ),
        }
    }
}

/// A texture.
struct Picture {
    image: vk::Image,
    part: Option<Part>,
    /// To look at all of its versions, and to paint on the largest. They are the same if there is only one.
    views: [vk::ImageView; 2],
    sampler: vk::Sampler,
    info: TextureInfo,
    now: Use,
    /// What was copied to it since the last barrier: which version, and where.
    fresh: Vec<(u32, IRect)>,
}

/// A buffer.
struct Numbered {
    buffer: mosaic_vulkan::Buffer,
    /// The part that was read or written since a barrier for copies, and the number of that barrier.
    touched: (u64, Range<u32>),
}

/// Something that the card may still use after it was freed.
enum Gone {
    Picture(Picture),
    Pipeline(vk::Pipeline),
    /// It can be used again.
    Pool(vk::DescriptorPool),
}

/// The pass that is being painted.
#[derive(Clone, Copy)]
struct Painting {
    fits: Fits,
    area: IRect,
    /// Of what is painted on.
    size: (u32, u32),
}

/// The textures of a draw, with their samplers.
type Looks = [(vk::ImageView, vk::Sampler); MAX_TEXTURES];

/// What the commands that are being collected have said, so that nothing is said twice. It ends with them.
#[derive(Default)]
struct Said {
    pipeline: vk::Pipeline,
    size: (u32, u32),
    clip: Option<IRect>,
    buffers: [(vk::Buffer, u64); MAX_BUFFERS],
    indices: (vk::Buffer, u64, bool),
    /// The last numbers, how many of them there were, and where they are.
    numbers: Numbers,
    count: usize,
    at: (vk::Buffer, u64),
    /// The last set, for the textures and the memory in it.
    set: vk::DescriptorSet,
    looks: Looks,
    room: vk::Buffer,
    /// The set and the place of the numbers that draws use.
    bound: (vk::DescriptorSet, u64),
}

/// A graphics card with Vulkan.
pub struct Vulkan {
    device: mosaic_vulkan::Device,
    vk: vk::OfPainting,
    info: Info,
    /// How many samples per pixel there can be, one bit for each number.
    samples: u32,
    buffers: Slots<Numbered>,
    textures: Slots<Picture>,
    pipelines: Slots<Program>,
    samplers: Vec<((Filter, [Edge; 2]), vk::Sampler)>,
    /// What all shaders get: the numbers, and the textures.
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    /// The files with fixed shaders that were used, by their addresses.
    unpacked: Vec<(usize, Vec<Vec<u32>>)>,
    /// Stands for textures that a draw doesn't have.
    blank: Texture,
    /// The textures that don't rest.
    restless: Vec<Texture>,
    /// Barriers that belong before the next command.
    images: Vec<vk::ImageMemoryBarrier2>,
    memory: Vec<vk::MemoryBarrier2>,
    /// Barriers between what was done with buffers and copies to them, until now.
    turns: u64,
    /// Whether something was copied to buffers since the last pass began.
    copied: bool,
    /// Memory for numbers and small copies, and how much of it is used.
    room: Option<mosaic_vulkan::Buffer>,
    filled: usize,
    /// Bytes that were written since the last submission.
    waiting: usize,
    /// The pools of this submission, and how many sets the last one still has.
    pools: Vec<vk::DescriptorPool>,
    left: u32,
    idle: Vec<vk::DescriptorPool>,
    /// What goes away when the submission with this number is done, in order.
    gone: VecDeque<(u64, Gone)>,
    painting: Option<Painting>,
    said: Said,
    problem: Option<String>,
}

impl Vulkan {
    /// Opens the best card. Those that the processor imitates are only taken if there is no other.
    ///
    /// # Errors
    /// If there is none with Vulkan 1.3.
    pub fn open() -> Result<Self, String> {
        let mut cards = Card::all()?;
        let paints = |card: &Card| card.queue(vk::QUEUE_GRAPHICS_BIT).is_some();
        cards.retain(|card| card.version >= (1, 3) && paints(card));
        // The others keep their order, in which the best comes first.
        cards.sort_by_key(|card| card.is_software);
        let card = cards
            .first()
            .ok_or("there is no graphics card with Vulkan 1.3")?;
        Self::with(card).map_err(|error| error.to_string())
    }

    fn with(card: &Card) -> Result<Self, Error> {
        let device = mosaic_vulkan::Device::open(card, vk::QUEUE_GRAPHICS_BIT)?;
        let limits = &card.limits;
        let (name, driver) = card.name.rsplit_once(", ").unwrap_or((&card.name, ""));
        let samples =
            limits.framebuffer_color_sample_counts & limits.framebuffer_depth_sample_counts;
        let info = Info {
            name: name.into(),
            driver: driver.into(),
            software: card.is_software,
            max_texture: limits
                .max_image_dimension2_d
                .min(limits.max_framebuffer_width)
                .min(limits.max_framebuffer_height),
            float_targets: true,
            max_samples: 1 << samples.max(1).ilog2(),
            window: Format::Rgba8,
        };
        let mut new = Self {
            vk: device.painting()?,
            device,
            info,
            samples: samples | 1,
            buffers: Slots::new(),
            textures: Slots::new(),
            pipelines: Slots::new(),
            samplers: Vec::new(),
            set_layout: vk::DescriptorSetLayout::NULL,
            layout: vk::PipelineLayout::NULL,
            unpacked: Vec::new(),
            blank: Texture(NOTHING),
            restless: Vec::new(),
            images: Vec::new(),
            memory: Vec::new(),
            turns: 1,
            copied: false,
            room: None,
            filled: 0,
            waiting: 0,
            pools: Vec::new(),
            left: 0,
            idle: Vec::new(),
            gone: VecDeque::new(),
            painting: None,
            said: Said::default(),
            problem: None,
        };
        // If one of these fails, the others go away with the device.
        new.make_layouts()?;
        new.blank = new.make_texture(&TextureInfo::new(1, 1, Format::Rgba8))?;
        new.fill_texture(new.blank, 0, all((1, 1)), &[0; 4])?;
        Ok(new)
    }

    fn make_layouts(&mut self) -> Result<(), Error> {
        let bindings: [_; 1 + MAX_TEXTURES] =
            std::array::from_fn(|i| vk::DescriptorSetLayoutBinding {
                binding: i as u32,
                descriptor_type: if i == 0 {
                    vk::DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC
                } else {
                    vk::DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER
                },
                descriptor_count: 1,
                stage_flags: vk::SHADER_STAGE_VERTEX_BIT | vk::SHADER_STAGE_FRAGMENT_BIT,
                ..Default::default()
            });
        let set = vk::DescriptorSetLayoutCreateInfo {
            binding_count: bindings.len() as u32,
            p_bindings: bindings.as_ptr(),
            ..Default::default()
        };
        let (of, device) = (&self.device.vk, self.device.handle);
        // SAFETY: everything that the structures point to lives until the calls return, and there is room for the results.
        unsafe {
            let made = &raw mut self.set_layout;
            Error::check((of.vkCreateDescriptorSetLayout)(
                device,
                &raw const set,
                null(),
                made,
            ))?;
            let layout = vk::PipelineLayoutCreateInfo {
                set_layout_count: 1,
                p_set_layouts: made,
                ..Default::default()
            };
            let made = &raw mut self.layout;
            Error::check((of.vkCreatePipelineLayout)(
                device,
                &raw const layout,
                null(),
                made,
            ))?;
        }
        Ok(())
    }

    /// Notes what is wrong, for [`Device::check`]. That the card is lost isn't a mistake, and [`Device::is_lost`] says it.
    fn note<T>(&mut self, result: Result<T, Error>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(Error::Lost(_)) => None,
            Err(Error::Refused(why)) => {
                self.problem.get_or_insert(why);
                None
            }
        }
    }

    /// Refuses what isn't possible while something is painted.
    fn outside(&self, what: &str) -> Result<(), Error> {
        match self.painting {
            Some(_) => Err(Error::Refused(format!("{what} during a pass"))),
            None => Ok(()),
        }
    }

    /// Destroys what the card doesn't use any more.
    fn clean(&mut self) {
        let done = self.device.done();
        while self.device.check().is_ok()
            && self.gone.front().is_some_and(|(last, _)| *last <= done)
            && let Some((_, gone)) = self.gone.pop_front()
        {
            self.destroy(gone);
        }
    }

    /// Destroys something that the card is done with.
    fn destroy(&mut self, gone: Gone) {
        let device = self.device.handle;
        match gone {
            Gone::Picture(it) => {
                let [first, second] = it.views;
                // SAFETY: the caller says that the card is done with it, and nobody else has it. Nothing happens where something is missing.
                unsafe {
                    (self.vk.vkDestroyImageView)(device, first, null());
                    if second != first {
                        (self.vk.vkDestroyImageView)(device, second, null());
                    }
                    (self.vk.vkDestroyImage)(device, it.image, null());
                }
                if let Some(part) = it.part {
                    self.device.free_memory(part);
                }
            }
            // SAFETY: as above.
            Gone::Pipeline(it) => unsafe {
                (self.device.vk.vkDestroyPipeline)(device, it, null());
            },
            Gone::Pool(it) => self.idle.push(it),
        }
    }

    /// Destroys the pools that nobody needs at the moment.
    fn destroy_pools(&mut self) {
        for pool in self.idle.drain(..) {
            // SAFETY: the card is done with its sets.
            unsafe {
                (self.device.vk.vkDestroyDescriptorPool)(self.device.handle, pool, null());
            }
        }
    }

    /// Sends everything that was collected, and waits until the card only has as many frames to do as it may have.
    fn send(&mut self) -> Result<u64, Error> {
        self.outside("something is sent")?;
        if let Some(room) = self.room.take() {
            self.device.free(room);
        }
        let last = self.device.last();
        self.gone
            .extend(self.pools.drain(..).map(|pool| (last, Gone::Pool(pool))));
        (self.left, self.waiting) = (0, 0);
        self.said = Said::default();
        let number = self.device.submit()?;
        self.device.wait(number.saturating_sub(FRAMES))?;
        self.clean();
        Ok(number)
    }

    /// Writes something where the card finds it, and says where that is.
    fn stage(
        &mut self,
        size: usize,
        write: impl FnOnce(&mut [u8]),
    ) -> Result<(vk::Buffer, u64), Error> {
        // What is freed here belongs to these commands, so they have to be there.
        self.device.commands()?;
        self.waiting += size;
        if size > ROOM / 2 {
            let mut own = self.device.buffer(size, Place::ToCard)?;
            // SAFETY: the card doesn't know it yet.
            write(unsafe { own.bytes_mut() });
            let handle = own.handle;
            self.device.free(own);
            return Ok((handle, 0));
        }
        let limit = self.device.card.limits.min_uniform_buffer_offset_alignment;
        let mut start = self.filled.next_multiple_of(limit.max(16) as usize);
        if self.room.is_none() || start + size > ROOM {
            let new = self.device.buffer(ROOM, Place::ToCard)?;
            if let Some(full) = self.room.replace(new) {
                self.device.free(full);
            }
            start = 0;
        }
        self.filled = start + size;
        let Some(room) = &mut self.room else {
            return refused("there is no memory");
        };
        // SAFETY: it belongs to the commands that are being collected, and none of them uses this part.
        write(&mut unsafe { room.bytes_mut() }[start..start + size]);
        Ok((room.handle, start as u64))
    }

    /// Asks for a barrier between what the card did last with a texture and what it does next.
    fn turn(&mut self, name: Texture, next: Use) {
        let Some(it) = self.textures.get(name.0) else {
            return;
        };
        it.fresh.clear();
        let last = std::mem::replace(&mut it.now, next);
        if last == next && matches!(next, Use::Look | Use::Give) {
            // Whoever only reads doesn't have to wait.
            return;
        }
        let (old_layout, src_stage_mask, src_access_mask) = last.place(it.info.format);
        let (new_layout, dst_stage_mask, dst_access_mask) = next.place(it.info.format);
        self.images.push(vk::ImageMemoryBarrier2 {
            src_stage_mask,
            src_access_mask,
            dst_stage_mask,
            dst_access_mask,
            old_layout,
            new_layout,
            src_queue_family_index: vk::QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: vk::QUEUE_FAMILY_IGNORED,
            image: it.image,
            subresource_range: vk::ImageSubresourceRange {
                aspect_mask: aspect(it.info.format),
                level_count: it.info.levels.max(1),
                layer_count: 1,
                ..Default::default()
            },
            ..Default::default()
        });
        // Shaders never look at what has several samples.
        if last == Use::Look && it.info.samples <= 1 {
            self.restless.push(name);
        }
    }

    /// Asks for a barrier between all copies to buffers and everything that was done with buffers before.
    fn turn_buffers(&mut self) {
        self.turns += 1;
        self.memory.push(vk::MemoryBarrier2 {
            src_stage_mask: vk::PIPELINE_STAGE_2_VERTEX_INPUT_BIT
                | vk::PIPELINE_STAGE_2_ALL_TRANSFER_BIT,
            src_access_mask: vk::ACCESS_2_TRANSFER_WRITE_BIT,
            dst_stage_mask: vk::PIPELINE_STAGE_2_ALL_TRANSFER_BIT,
            dst_access_mask: vk::ACCESS_2_TRANSFER_WRITE_BIT,
            ..Default::default()
        });
    }

    /// Says all barriers that were asked for, and gives the commands to go on with.
    fn commands(&mut self) -> Result<vk::CommandBuffer, Error> {
        let commands = self.device.commands()?;
        if !self.images.is_empty() || !self.memory.is_empty() {
            let info = vk::DependencyInfo {
                memory_barrier_count: self.memory.len() as u32,
                p_memory_barriers: self.memory.as_ptr(),
                image_memory_barrier_count: self.images.len() as u32,
                p_image_memory_barriers: self.images.as_ptr(),
                ..Default::default()
            };
            // SAFETY: the commands are being collected, and the lists live until the call returns.
            unsafe { (self.vk.vkCmdPipelineBarrier2)(commands, &raw const info) };
            self.images.clear();
            self.memory.clear();
        }
        Ok(commands)
    }

    /// The image of a texture and what it is.
    fn picture(&mut self, name: Texture) -> Option<(vk::Image, TextureInfo)> {
        let it = self.textures.get(name.0)?;
        Some((it.image, it.info))
    }

    fn sampler(&mut self, info: &TextureInfo) -> Result<vk::Sampler, Error> {
        // Cards don't have to look between numbers of 32 bits.
        let filter = if info.format == Format::Rgba32f {
            Filter::Nearest
        } else {
            info.filter
        };
        let key = (filter, info.edges);
        if let Some((_, sampler)) = self.samplers.iter().find(|s| s.0 == key) {
            return Ok(*sampler);
        }
        let filter = if filter == Filter::Nearest {
            0
        } else {
            vk::FILTER_LINEAR
        };
        let [across, down] = info.edges.map(|edge| match edge {
            Edge::Hold => vk::SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            Edge::Repeat => vk::SAMPLER_ADDRESS_MODE_REPEAT,
            Edge::Mirror => vk::SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT,
        });
        let info = vk::SamplerCreateInfo {
            mag_filter: filter,
            min_filter: filter,
            mipmap_mode: vk::SAMPLER_MIPMAP_MODE_LINEAR,
            address_mode_u: across,
            address_mode_v: down,
            address_mode_w: vk::SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            // Without smaller versions, only the largest one counts. There are never as many as this.
            max_lod: if info.filter == Filter::Mipmaps {
                1000.0
            } else {
                0.0
            },
            ..Default::default()
        };
        let mut sampler = vk::Sampler::NULL;
        // SAFETY: there is room for the sampler.
        let made = unsafe {
            (self.vk.vkCreateSampler)(
                self.device.handle,
                &raw const info,
                null(),
                &raw mut sampler,
            )
        };
        Error::check(made)?;
        self.samplers.push((key, sampler));
        Ok(sampler)
    }

    fn is_possible(&self, info: &TextureInfo) -> bool {
        let sides = 1..=self.info.max_texture;
        let (levels, samples) = (info.levels.max(1), info.samples.max(1));
        sides.contains(&info.width)
            && sides.contains(&info.height)
            && levels <= info.width.max(info.height).ilog2() + 1
            && samples.is_power_of_two()
            && self.samples & samples != 0
            && (samples == 1 || levels == 1 && info.format != Format::Rgba32f)
    }

    fn make_texture(&mut self, info: &TextureInfo) -> Result<Texture, Error> {
        if !self.is_possible(info) {
            return refused(
                "a texture that is empty or too large, or has too many levels or samples",
            );
        }
        let mut new = Picture {
            image: vk::Image::NULL,
            part: None,
            views: [vk::ImageView::NULL; 2],
            sampler: self.sampler(info)?,
            info: *info,
            now: Use::New,
            fresh: Vec::new(),
        };
        if let Err(error) = self.fill_in(&mut new) {
            // The card doesn't know it.
            self.destroy(Gone::Picture(new));
            return Err(error);
        }
        let name = Texture(self.textures.add(new));
        if info.samples <= 1 {
            self.restless.push(name);
        }
        Ok(name)
    }

    /// Makes the image, its memory and its views.
    fn fill_in(&mut self, new: &mut Picture) -> Result<(), Error> {
        let info = &new.info;
        let paints = match info.format {
            Format::Depth => vk::IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT,
            Format::Rgba32f => 0,
            _ => vk::IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
        };
        let copies = vk::IMAGE_USAGE_TRANSFER_SRC_BIT | vk::IMAGE_USAGE_TRANSFER_DST_BIT;
        let usage = match info.format {
            _ if info.samples > 1 => paints,
            Format::Depth => paints | vk::IMAGE_USAGE_SAMPLED_BIT,
            _ => paints | vk::IMAGE_USAGE_SAMPLED_BIT | copies,
        };
        let (format, _) = pixel(info.format);
        let levels = info.levels.max(1);
        let image = vk::ImageCreateInfo {
            image_type: vk::IMAGE_TYPE_2D,
            format,
            extent: vk::Extent3D {
                width: info.width,
                height: info.height,
                depth: 1,
            },
            mip_levels: levels,
            array_layers: 1,
            samples: info.samples.max(1),
            usage,
            ..Default::default()
        };
        let device = self.device.handle;
        let mut needs = vk::MemoryRequirements::default();
        // SAFETY: there is room for the results, and the image was made a moment before it is asked what it needs.
        unsafe {
            let made = &raw mut new.image;
            Error::check((self.vk.vkCreateImage)(
                device,
                &raw const image,
                null(),
                made,
            ))?;
            (self.vk.vkGetImageMemoryRequirements)(device, new.image, &raw mut needs);
        }
        let part = self.device.memory(&needs)?;
        new.part = Some(part);
        // SAFETY: nothing else has this part, which is as the image needs it.
        Error::check(unsafe {
            (self.vk.vkBindImageMemory)(device, new.image, part.memory, part.start)
        })?;
        for (view, level_count) in new.views.iter_mut().zip([levels, 1]) {
            let info = vk::ImageViewCreateInfo {
                image: new.image,
                view_type: vk::IMAGE_VIEW_TYPE_2D,
                format,
                subresource_range: vk::ImageSubresourceRange {
                    aspect_mask: aspect(info.format),
                    level_count,
                    layer_count: 1,
                    ..Default::default()
                },
                ..Default::default()
            };
            // SAFETY: the image has its memory, and there is room for the view.
            Error::check(unsafe {
                (self.vk.vkCreateImageView)(device, &raw const info, null(), &raw mut *view)
            })?;
            if levels == 1 {
                break;
            }
        }
        if levels == 1 {
            new.views[1] = new.views[0];
        }
        Ok(())
    }

    /// Whether a texture has these pixels in a version, and what can be copied.
    fn has(info: &TextureInfo, level: u32, area: &IRect) -> bool {
        let half = |size: u32| (size >> level).max(1);
        info.samples <= 1
            && info.format != Format::Depth
            && level < info.levels.max(1)
            && all((half(info.width), half(info.height))).contains(area)
    }

    fn fill_texture(
        &mut self,
        texture: Texture,
        level: u32,
        area: IRect,
        data: &[u8],
    ) -> Result<(), Error> {
        self.outside("a texture is written")?;
        let Some((image, info)) = self.picture(texture) else {
            return Ok(());
        };
        let size = area.width() * area.height() * pixel(info.format).1;
        if size == 0 || data.len() < size || info.samples > 1 {
            return Ok(());
        }
        if !Self::has(&info, level, &area) {
            return refused("pixels that a texture doesn't have are written");
        }
        if self.waiting > MOST_WAITING {
            self.send()?;
        }
        let (buffer, start) = self.stage(size, |to| to.copy_from_slice(&data[..size]))?;
        let Some(it) = self.textures.get(texture.0) else {
            return Ok(());
        };
        let again =
            |(before, there): &(u32, IRect)| *before == level && !there.intersect(&area).is_empty();
        if it.now != Use::Take || it.fresh.len() == MOST_FRESH || it.fresh.iter().any(again) {
            self.turn(texture, Use::Take);
        }
        if let Some(it) = self.textures.get(texture.0) {
            it.fresh.push((level, area));
        }
        let commands = self.commands()?;
        let region = vk::BufferImageCopy {
            buffer_offset: start,
            image_subresource: layers(info.format, level),
            image_offset: offset(area.left, area.top),
            image_extent: extent(&area),
            ..Default::default()
        };
        let layout = vk::IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
        // SAFETY: the memory has all of these bytes, and the texture these pixels, as was checked.
        unsafe {
            (self.vk.vkCmdCopyBufferToImage)(commands, buffer, image, layout, 1, &raw const region);
        }
        Ok(())
    }

    fn fill_buffer(&mut self, name: Buffer, offset: u32, data: &[u8]) -> Result<(), Error> {
        self.outside("a buffer is written")?;
        let Some(it) = self.buffers.get(name.0) else {
            return Ok(());
        };
        let size = data.len();
        if data.is_empty() || offset as usize + size > it.buffer.size {
            return Ok(());
        }
        let handle = it.buffer.handle;
        if self.waiting > MOST_WAITING {
            self.send()?;
        }
        let (from, start) = self.stage(size, |to| to.copy_from_slice(data))?;
        let turns = self.turns;
        let end = offset + size as u32;
        let Some(it) = self.buffers.get(name.0) else {
            return Ok(());
        };
        let (when, touched) = &mut it.touched;
        if *when == turns && touched.start < end && offset < touched.end {
            // Somebody has to be done with this part first.
            (*when, *touched) = (turns + 1, offset..end);
            self.turn_buffers();
        } else if *when == turns {
            *touched = touched.start.min(offset)..touched.end.max(end);
        } else {
            (*when, *touched) = (turns, offset..end);
        }
        self.copied = true;
        let commands = self.commands()?;
        let region = vk::BufferCopy {
            src_offset: start,
            dst_offset: offset.into(),
            size: size as u64,
        };
        // SAFETY: both have these bytes, as was checked.
        unsafe {
            (self.device.vk.vkCmdCopyBuffer)(commands, from, handle, 1, &raw const region);
        }
        Ok(())
    }

    fn halve(&mut self, texture: Texture) -> Result<(), Error> {
        self.outside("smaller versions are made")?;
        let Some((image, info)) = self.picture(texture) else {
            return Ok(());
        };
        if info.levels <= 1 || info.samples > 1 {
            return Ok(());
        }
        if matches!(info.format, Format::Rgba32f | Format::Depth) {
            return refused("smaller versions of a texture that can't be interpolated");
        }
        self.device.commands()?;
        self.turn(texture, Use::Take);
        // Between two uses of one version, or of several.
        let turn = |level: u32, count: u32, last: Use, next: Use| {
            let (old_layout, src_stage_mask, src_access_mask) = last.place(info.format);
            let (new_layout, dst_stage_mask, dst_access_mask) = next.place(info.format);
            vk::ImageMemoryBarrier2 {
                src_stage_mask,
                src_access_mask,
                dst_stage_mask,
                dst_access_mask,
                old_layout,
                new_layout,
                src_queue_family_index: vk::QUEUE_FAMILY_IGNORED,
                dst_queue_family_index: vk::QUEUE_FAMILY_IGNORED,
                image,
                subresource_range: vk::ImageSubresourceRange {
                    aspect_mask: aspect(info.format),
                    base_mip_level: level,
                    level_count: count,
                    layer_count: 1,
                    ..Default::default()
                },
                ..Default::default()
            }
        };
        // The far corner of a version.
        let corner = |level: u32| {
            let half = |size: u32| (size >> level).max(1) as i32;
            let (x, y) = (half(info.width), half(info.height));
            vk::Offset3D { x, y, z: 1 }
        };
        let nothing = vk::Offset3D::default();
        for level in 1..info.levels {
            // All of them are ready to be written, in the first round because of the barrier above.
            self.commands()?;
            self.images.push(turn(level - 1, 1, Use::Take, Use::Give));
            let commands = self.commands()?;
            let region = vk::ImageBlit {
                src_subresource: layers(info.format, level - 1),
                src_offsets: [nothing, corner(level - 1)],
                dst_subresource: layers(info.format, level),
                dst_offsets: [nothing, corner(level)],
            };
            // SAFETY: the texture has both versions with these sizes.
            unsafe {
                (self.vk.vkCmdBlitImage)(
                    commands,
                    image,
                    vk::IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                    image,
                    vk::IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                    1,
                    &raw const region,
                    vk::FILTER_LINEAR,
                );
            }
        }
        // Then all are the same again, and at rest.
        let last = info.levels - 1;
        self.images.push(turn(0, last, Use::Give, Use::Look));
        self.images.push(turn(last, 1, Use::Take, Use::Look));
        self.commands()?;
        if let Some(it) = self.textures.get(texture.0) {
            it.now = Use::Look;
        }
        self.restless.retain(|name| *name != texture);
        Ok(())
    }

    /// Makes the words of a shader into a pipeline.
    fn make_pipeline(&mut self, info: &PipelineInfo) -> Result<Pipeline, Error> {
        let samples = info.samples.max(1);
        if !samples.is_power_of_two() || self.samples & samples == 0 {
            return refused("the graphics card doesn't have so many samples");
        }
        let program = match info.shader.spirv {
            Spirv::None => return refused("the shader has no words for Vulkan"),
            Spirv::Words(words) => {
                let words = words.map(|words| self.device.card.module(words));
                let words = [Some(&*words[0]), Some(&*words[1])];
                pipeline::make(&self.device, &self.vk, self.layout, words, info)?
            }
            Spirv::Packed(file, vertices, pixels) => {
                let place = file.as_ptr().addr();
                let known = self.unpacked.iter().position(|(at, _)| *at == place);
                let known = known.unwrap_or_else(|| {
                    self.unpacked.push((place, packed::unpack(file)));
                    self.unpacked.len() - 1
                });
                let modules = &self.unpacked[known].1;
                let words = [Some(vertices), pixels].map(|i| Some(modules.get(i?)?.as_slice()));
                pipeline::make(&self.device, &self.vk, self.layout, words, info)?
            }
        };
        Ok(Pipeline(self.pipelines.add(program)))
    }

    fn start(&mut self, pass: &Pass) -> Result<(), Error> {
        self.outside("a pass begins")?;
        let target = match pass.target {
            Some(Target::Window(..)) => return refused("there is no window to paint on"),
            Some(Target::Texture(texture)) => Some(texture),
            None => None,
        };
        let resolve = pass.resolve.filter(|_| target.is_some());
        let mut views = [vk::ImageView::NULL; 3];
        let mut first: Option<TextureInfo> = None;
        let painted = [target, pass.depth, resolve];
        for (i, name) in painted.iter().enumerate() {
            let Some(name) = name else { continue };
            let Some(it) = self.textures.get(name.0) else {
                // Nothing can be painted on what is gone.
                return Ok(());
            };
            let (info, first) = (it.info, *first.get_or_insert(it.info));
            let fits = match i {
                0 => !matches!(info.format, Format::Depth | Format::Rgba32f),
                1 => info.format == Format::Depth && info.samples.max(1) == first.samples.max(1),
                _ => info.format == first.format && info.samples <= 1 && first.samples > 1,
            };
            if !fits || (info.width, info.height) != (first.width, first.height) {
                return refused("the textures of a pass don't fit together");
            }
            views[i] = it.views[1];
        }
        let Some(info) = first else { return Ok(()) };
        let size = (info.width, info.height);
        let area = pass.area.intersect(&all(size));
        if area.is_empty() {
            return Ok(());
        }
        self.device.commands()?;
        let mut restless = std::mem::take(&mut self.restless);
        restless.retain(|&name| {
            let stays = painted.contains(&Some(name));
            if !stays {
                self.turn(name, Use::Look);
            }
            stays
        });
        self.restless = restless;
        for name in painted.into_iter().flatten() {
            self.turn(name, Use::Paint);
        }
        if std::mem::take(&mut self.copied) {
            self.memory.push(vk::MemoryBarrier2 {
                src_stage_mask: vk::PIPELINE_STAGE_2_ALL_TRANSFER_BIT,
                src_access_mask: vk::ACCESS_2_TRANSFER_WRITE_BIT,
                dst_stage_mask: vk::PIPELINE_STAGE_2_VERTEX_INPUT_BIT,
                dst_access_mask: vk::ACCESS_2_VERTEX_ATTRIBUTE_READ_BIT
                    | vk::ACCESS_2_INDEX_READ_BIT,
                ..Default::default()
            });
        }
        let commands = self.commands()?;
        let (load_op, color) = match pass.load {
            Load::Keep => (vk::ATTACHMENT_LOAD_OP_LOAD, [0.0; 4]),
            Load::Clear(color) => (vk::ATTACHMENT_LOAD_OP_CLEAR, color),
            Load::Discard => (vk::ATTACHMENT_LOAD_OP_DONT_CARE, [0.0; 4]),
        };
        let colors = vk::RenderingAttachmentInfo {
            image_view: views[0],
            image_layout: vk::IMAGE_LAYOUT_ATTACHMENT_OPTIMAL,
            resolve_mode: match resolve {
                Some(_) => vk::RESOLVE_MODE_AVERAGE_BIT,
                None => 0,
            },
            resolve_image_view: views[2],
            resolve_image_layout: vk::IMAGE_LAYOUT_ATTACHMENT_OPTIMAL,
            load_op,
            clear_value: vk::ClearValue {
                color: vk::ClearColorValue { float32: color },
            },
            ..Default::default()
        };
        let distances = vk::RenderingAttachmentInfo {
            image_view: views[1],
            image_layout: vk::IMAGE_LAYOUT_ATTACHMENT_OPTIMAL,
            load_op: vk::ATTACHMENT_LOAD_OP_CLEAR,
            clear_value: vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            },
            ..Default::default()
        };
        let info_of_pass = vk::RenderingInfo {
            render_area: rect(&area),
            layer_count: 1,
            color_attachment_count: target.is_some().into(),
            p_color_attachments: &raw const colors,
            p_depth_attachment: if pass.depth.is_some() {
                &raw const distances
            } else {
                null()
            },
            ..Default::default()
        };
        // SAFETY: the commands are being collected outside of a pass, and everything that the structures point to lives until the calls return.
        unsafe {
            (self.vk.vkCmdBeginRendering)(commands, &raw const info_of_pass);
            if self.said.size != size {
                self.said.size = size;
                // Positions have y going up, and pixels go down.
                let viewport = vk::Viewport {
                    x: 0.0,
                    y: size.1 as f32,
                    width: size.0 as f32,
                    height: -(size.1 as f32),
                    min_depth: 0.0,
                    max_depth: 1.0,
                };
                (self.vk.vkCmdSetViewport)(commands, 0, 1, &raw const viewport);
            }
        }
        self.painting = Some(Painting {
            fits: Fits {
                format: target.map(|_| info.format),
                distances: pass.depth.is_some(),
                samples: info.samples.max(1),
            },
            area,
            size,
        });
        Ok(())
    }

    /// A set with these textures, for numbers in this memory.
    fn set(&mut self, room: vk::Buffer, looks: Looks) -> Result<vk::DescriptorSet, Error> {
        if self.said.set != vk::DescriptorSet::NULL
            && (self.said.room, self.said.looks) == (room, looks)
        {
            return Ok(self.said.set);
        }
        let (of, device) = (&self.device.vk, self.device.handle);
        if self.left == 0 {
            let pool = match self.idle.pop() {
                Some(pool) => {
                    // SAFETY: the card is done with its sets.
                    Error::check(unsafe { (of.vkResetDescriptorPool)(device, pool, 0) })?;
                    pool
                }
                None => {
                    let size = |ty, count| vk::DescriptorPoolSize {
                        ty,
                        descriptor_count: count * SETS,
                    };
                    let sizes = [
                        size(vk::DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC, 1),
                        size(
                            vk::DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                            MAX_TEXTURES as u32,
                        ),
                    ];
                    let info = vk::DescriptorPoolCreateInfo {
                        max_sets: SETS,
                        pool_size_count: sizes.len() as u32,
                        p_pool_sizes: sizes.as_ptr(),
                        ..Default::default()
                    };
                    let mut pool = vk::DescriptorPool::NULL;
                    // SAFETY: there is room for the pool, and the sizes live until the call returns.
                    Error::check(unsafe {
                        (of.vkCreateDescriptorPool)(device, &raw const info, null(), &raw mut pool)
                    })?;
                    pool
                }
            };
            self.pools.push(pool);
            self.left = SETS;
        }
        let info = vk::DescriptorSetAllocateInfo {
            descriptor_pool: self.pools.last().copied().unwrap_or_default(),
            descriptor_set_count: 1,
            p_set_layouts: &raw const self.set_layout,
            ..Default::default()
        };
        let mut set = vk::DescriptorSet::NULL;
        // SAFETY: the pool has room for so many sets, and there is room for the result.
        Error::check(unsafe {
            (of.vkAllocateDescriptorSets)(device, &raw const info, &raw mut set)
        })?;
        self.left -= 1;
        let numbers = vk::DescriptorBufferInfo {
            buffer: room,
            offset: 0,
            range: size_of::<Numbers>() as u64,
        };
        let images = looks.map(|(image_view, sampler)| vk::DescriptorImageInfo {
            sampler,
            image_view,
            image_layout: vk::IMAGE_LAYOUT_READ_ONLY_OPTIMAL,
        });
        let writes = [
            vk::WriteDescriptorSet {
                dst_set: set,
                descriptor_count: 1,
                descriptor_type: vk::DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC,
                p_buffer_info: &raw const numbers,
                ..Default::default()
            },
            // One goes on at the next binding when there are more.
            vk::WriteDescriptorSet {
                dst_set: set,
                dst_binding: 1,
                descriptor_count: images.len() as u32,
                descriptor_type: vk::DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                p_image_info: images.as_ptr(),
                ..Default::default()
            },
        ];
        // SAFETY: nothing uses the set yet, and everything that the structures point to lives until the call returns.
        unsafe {
            (of.vkUpdateDescriptorSets)(device, writes.len() as u32, writes.as_ptr(), 0, null());
        }
        (self.said.set, self.said.room, self.said.looks) = (set, room, looks);
        Ok(set)
    }

    /// Writes the numbers for a draw, unless they are the last ones, bit for bit.
    fn numbers(&mut self, (width, height): (u32, u32), u: &[[f32; 4]]) -> Result<(), Error> {
        let mut numbers: Numbers = [[0.0; 4]; 1 + MAX_UNIFORMS];
        // As with OpenGL, so that the same shader can be used, which asks the third one whether y goes up.
        numbers[0] = [2.0 / width as f32, 2.0 / height as f32, -1.0, height as f32];
        let count = u.len().min(MAX_UNIFORMS) + 1;
        numbers[1..count].copy_from_slice(&u[..count - 1]);
        let said = &self.said;
        if said.count >= count && bytes(&said.numbers[..count]) == bytes(&numbers[..count]) {
            return Ok(());
        }
        let whole = bytes(&numbers);
        let at = self.stage(whole.len(), |to| to.copy_from_slice(whole))?;
        (self.said.numbers, self.said.count, self.said.at) = (numbers, count, at);
        Ok(())
    }

    fn paint(&mut self, draw: &Draw) -> Result<(), Error> {
        let Some(painting) = self.painting else {
            return Ok(());
        };
        let clip = draw.clip.intersect(&painting.area);
        if clip.is_empty() || draw.count == 0 || draw.instances == 0 {
            return Ok(());
        }
        let Some(&mut program) = self.pipelines.get(draw.pipeline.0) else {
            return Ok(());
        };
        if program.fits != painting.fits {
            return refused("a pipeline doesn't fit to its pass");
        }
        if draw.buffers.len() < program.buffers {
            return refused("a draw has too few buffers");
        }
        let whole = |it: &Numbered| 0..it.buffer.size as u32;
        let mut buffers = [(vk::Buffer::NULL, 0); MAX_BUFFERS];
        for (to, &(name, start)) in buffers.iter_mut().zip(&draw.buffers[..program.buffers]) {
            let Some(it) = self.buffers.get(name.0) else {
                return Ok(());
            };
            if start as usize >= it.buffer.size {
                return refused("a draw begins behind the end of a buffer");
            }
            it.touched = (self.turns, whole(it));
            *to = (it.buffer.handle, u64::from(start));
        }
        let mut indices = None;
        if let Some((name, start, wide)) = draw.indices {
            let Some(it) = self.buffers.get(name.0) else {
                return Ok(());
            };
            let bytes = u64::from(draw.count) * if wide { 4 } else { 2 };
            // Cards promise nothing about indices that aren't there.
            if u64::from(start) + bytes > it.buffer.size as u64 {
                return refused("a draw has more indices than there are");
            }
            it.touched = (self.turns, whole(it));
            indices = Some((it.buffer.handle, u64::from(start), wide));
        }
        let mut looks = Looks::default();
        for (i, look) in looks.iter_mut().enumerate() {
            let name = draw.textures.get(i).copied().flatten();
            // What isn't there is left out, and so is what is painted on at the moment.
            let there = name.and_then(|name| self.textures.get(name.0));
            let there = there.filter(|it| it.now == Use::Look);
            let there = there.map(|it| (it.views[0], it.sampler));
            *look = match there {
                Some(look) => look,
                None => {
                    let blank = self.textures.get(self.blank.0);
                    blank
                        .map(|it| (it.views[0], it.sampler))
                        .unwrap_or_default()
                }
            };
        }
        self.numbers(painting.size, draw.uniforms)?;
        let (room, start) = self.said.at;
        let set = self.set(room, looks)?;
        let commands = self.commands()?;
        let (of, said) = (&self.device.vk, &mut self.said);
        let graphics = vk::PIPELINE_BIND_POINT_GRAPHICS;
        // SAFETY: the commands are being collected within a pass, and everything that they use stays until they are done.
        unsafe {
            if said.pipeline != program.handle {
                said.pipeline = program.handle;
                (of.vkCmdBindPipeline)(commands, graphics, program.handle);
            }
            if said.clip != Some(clip) {
                said.clip = Some(clip);
                let clip = rect(&clip);
                (self.vk.vkCmdSetScissor)(commands, 0, 1, &raw const clip);
            }
            if said.bound != (set, start) {
                said.bound = (set, start);
                let start = start as u32;
                (of.vkCmdBindDescriptorSets)(
                    commands,
                    graphics,
                    self.layout,
                    0,
                    1,
                    &raw const set,
                    1,
                    &raw const start,
                );
            }
            for (i, now) in (0..).zip(&buffers[..program.buffers]) {
                let before = &mut said.buffers[i as usize];
                if before != now {
                    *before = *now;
                    (self.vk.vkCmdBindVertexBuffers)(
                        commands,
                        i,
                        1,
                        &raw const now.0,
                        &raw const now.1,
                    );
                }
            }
            match indices {
                None => (self.vk.vkCmdDraw)(commands, draw.count, draw.instances, 0, 0),
                Some(now) => {
                    if said.indices != now {
                        said.indices = now;
                        let kind = if now.2 {
                            vk::INDEX_TYPE_UINT32
                        } else {
                            vk::INDEX_TYPE_UINT16
                        };
                        (self.vk.vkCmdBindIndexBuffer)(commands, now.0, now.1, kind);
                    }
                    (self.vk.vkCmdDrawIndexed)(commands, draw.count, draw.instances, 0, 0, 0);
                }
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), Error> {
        if self.painting.take().is_some() {
            let commands = self.device.commands()?;
            // SAFETY: a pass began in these commands.
            unsafe { (self.vk.vkCmdEndRendering)(commands) };
        }
        Ok(())
    }

    fn copy_pixels(
        &mut self,
        from: Target,
        area: IRect,
        to: Target,
        at: (i32, i32),
    ) -> Result<(), Error> {
        self.outside("pixels are copied")?;
        let (Target::Texture(from), Target::Texture(to)) = (from, to) else {
            return refused("there is no window to copy");
        };
        if area.is_empty() {
            return Ok(());
        }
        let (Some((source, a)), Some((destination, b))) = (self.picture(from), self.picture(to))
        else {
            return Ok(());
        };
        let there = IRect::new(at.0, at.1, area.width() as i32, area.height() as i32);
        let fits = Self::has(&a, 0, &area) && Self::has(&b, 0, &there);
        if from == to || a.format != b.format || !fits {
            return refused("a copy between textures that don't have these pixels");
        }
        self.device.commands()?;
        self.turn(from, Use::Give);
        self.turn(to, Use::Take);
        if let Some(it) = self.textures.get(to.0) {
            it.fresh.push((0, there));
        }
        let commands = self.commands()?;
        let region = vk::ImageCopy {
            src_subresource: layers(a.format, 0),
            src_offset: offset(area.left, area.top),
            dst_subresource: layers(b.format, 0),
            dst_offset: offset(at.0, at.1),
            extent: extent(&area),
        };
        // SAFETY: both have these pixels, as was checked, and are ready for this.
        unsafe {
            (self.vk.vkCmdCopyImage)(
                commands,
                source,
                vk::IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                destination,
                vk::IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
                1,
                &raw const region,
            );
        }
        Ok(())
    }

    /// Reads pixels into `out`, which has room for them.
    fn read_pixels(&mut self, from: Target, area: IRect, out: &mut [u32]) -> Result<(), Error> {
        self.outside("pixels are read")?;
        let Target::Texture(texture) = from else {
            return refused("there is no window to read");
        };
        let Some((image, info)) = self.picture(texture) else {
            return Ok(());
        };
        let there = area.intersect(&all((info.width, info.height)));
        if there.is_empty() {
            return Ok(());
        }
        if !matches!(info.format, Format::Rgba8 | Format::R8) || info.samples > 1 {
            return refused("a texture whose pixels can't be read");
        }
        let size = pixel(info.format).1;
        let row = there.width() * size;
        self.device.commands()?;
        let back = self.device.buffer(row * there.height(), Place::FromCard)?;
        self.turn(texture, Use::Give);
        let commands = self.commands()?;
        let region = vk::BufferImageCopy {
            image_subresource: layers(info.format, 0),
            image_offset: offset(there.left, there.top),
            image_extent: extent(&there),
            ..Default::default()
        };
        let layout = vk::IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
        // SAFETY: the texture has these pixels and is ready for this, and the buffer has room for them.
        unsafe {
            (self.vk.vkCmdCopyImageToBuffer)(
                commands,
                image,
                layout,
                back.handle,
                1,
                &raw const region,
            );
        }
        self.memory.push(vk::MemoryBarrier2 {
            src_stage_mask: vk::PIPELINE_STAGE_2_ALL_TRANSFER_BIT,
            src_access_mask: vk::ACCESS_2_TRANSFER_WRITE_BIT,
            dst_stage_mask: vk::PIPELINE_STAGE_2_HOST_BIT,
            dst_access_mask: vk::ACCESS_2_HOST_READ_BIT,
            ..Default::default()
        });
        let done = self
            .commands()
            .and_then(|_| self.send())
            .and_then(|number| self.device.wait(number));
        if done.is_ok() {
            // SAFETY: the card is done with it.
            let data = unsafe { back.bytes() };
            let width = area.width();
            let (x, y) = (
                (there.left - area.left) as usize,
                (there.top - area.top) as usize,
            );
            for (data, out) in data
                .chunks_exact(row)
                .zip(out.chunks_exact_mut(width).skip(y))
            {
                let out = &mut out[x..x + there.width()];
                if info.format == Format::R8 {
                    for (out, &red) in out.iter_mut().zip(data) {
                        *out = u32::from_le_bytes([red, 0, 0, 255]);
                    }
                } else {
                    for (out, pixel) in out.iter_mut().zip(data.as_chunks().0) {
                        *out = u32::from_le_bytes(*pixel);
                    }
                }
            }
        }
        self.device.free(back);
        self.clean();
        done
    }
}

/// One version of a texture.
fn layers(format: Format, level: u32) -> vk::ImageSubresourceLayers {
    vk::ImageSubresourceLayers {
        aspect_mask: aspect(format),
        mip_level: level,
        base_array_layer: 0,
        layer_count: 1,
    }
}

fn offset(x: i32, y: i32) -> vk::Offset3D {
    vk::Offset3D { x, y, z: 0 }
}

fn extent(area: &IRect) -> vk::Extent3D {
    vk::Extent3D {
        width: area.width() as u32,
        height: area.height() as u32,
        depth: 1,
    }
}

fn rect(area: &IRect) -> vk::Rect2D {
    vk::Rect2D {
        offset: vk::Offset2D {
            x: area.left,
            y: area.top,
        },
        extent: vk::Extent2D {
            width: area.width() as u32,
            height: area.height() as u32,
        },
    }
}

impl Device for Vulkan {
    fn info(&self) -> &Info {
        &self.info
    }

    fn is_lost(&mut self) -> bool {
        self.device.check().is_err()
    }

    fn check(&mut self) -> Option<String> {
        let mut said = mosaic_vulkan::messages();
        said.extend(self.problem.take());
        (!said.is_empty()).then(|| said.join("\n"))
    }

    fn buffer(&mut self, _: BufferKind, size: u32) -> Buffer {
        let made = self.device.buffer(size as usize, Place::Card);
        let new = self.note(made).map(|buffer| Numbered {
            buffer,
            touched: (0, 0..0),
        });
        Buffer(new.map_or(NOTHING, |new| self.buffers.add(new)))
    }

    fn write_buffer(&mut self, buffer: Buffer, offset: u32, data: &[u8]) {
        let done = self.fill_buffer(buffer, offset, data);
        self.note(done);
    }

    fn free_buffer(&mut self, buffer: Buffer) {
        if let Some(it) = self.buffers.take(buffer.0) {
            self.device.free(it.buffer);
        }
    }

    fn texture(&mut self, info: &TextureInfo) -> Texture {
        let made = self.make_texture(info);
        self.note(made).unwrap_or(Texture(NOTHING))
    }

    fn size(&mut self, texture: Texture) -> Option<(u32, u32)> {
        let info = &self.textures.get(texture.0)?.info;
        Some((info.width, info.height))
    }

    fn write_texture(&mut self, texture: Texture, level: u32, area: IRect, data: &[u8]) {
        let done = self.fill_texture(texture, level, area, data);
        self.note(done);
    }

    fn make_mipmaps(&mut self, texture: Texture) {
        let done = self.halve(texture);
        self.note(done);
    }

    fn free_texture(&mut self, texture: Texture) {
        if let Some(it) = self.textures.take(texture.0) {
            self.restless.retain(|name| *name != texture);
            self.gone.push_back((self.device.last(), Gone::Picture(it)));
            self.clean();
        }
    }

    fn pipeline(&mut self, info: &PipelineInfo) -> Result<Pipeline, String> {
        self.make_pipeline(info).map_err(|error| error.to_string())
    }

    fn free_pipeline(&mut self, pipeline: Pipeline) {
        if let Some(it) = self.pipelines.take(pipeline.0) {
            let last = self.device.last();
            self.gone.push_back((last, Gone::Pipeline(it.handle)));
            self.clean();
        }
    }

    fn begin(&mut self, pass: &Pass) {
        let done = self.start(pass);
        self.note(done);
    }

    fn draw(&mut self, draw: &Draw) {
        let done = self.paint(draw);
        self.note(done);
    }

    fn end(&mut self) {
        let done = self.finish();
        self.note(done);
    }

    fn copy(&mut self, from: Target, area: IRect, to: Target, at: (i32, i32)) {
        let done = self.copy_pixels(from, area, to, at);
        self.note(done);
    }

    fn read(&mut self, from: Target, area: IRect) -> Vec<u32> {
        let mut out = vec![0; area.width() * area.height()];
        let done = self.read_pixels(from, area, &mut out);
        self.note(done);
        out
    }

    fn submit(&mut self) {
        if self.device.is_collecting() {
            let done = self.send().map(drop);
            self.note(done);
        }
    }

    fn rest(&mut self) {
        self.submit();
        let done = self.device.wait(self.device.last());
        if self.note(done).is_some() {
            self.clean();
            self.destroy_pools();
            self.device.trim();
        }
    }
}

impl Drop for Vulkan {
    fn drop(&mut self) {
        // If the card is lost, nobody knows what it still uses. Then everything stays until the program ends.
        if !self.device.finish() {
            return;
        }
        let buffers = self.buffers.all.drain(..).flatten();
        for buffer in buffers.map(|it| it.buffer).chain(self.room.take()) {
            self.device.free(buffer);
        }
        let mut gone: Vec<_> = self.gone.drain(..).map(|(_, gone)| gone).collect();
        gone.extend(self.textures.all.drain(..).flatten().map(Gone::Picture));
        let pipelines = self.pipelines.all.drain(..).flatten();
        gone.extend(pipelines.map(|it| Gone::Pipeline(it.handle)));
        gone.extend(self.pools.drain(..).map(Gone::Pool));
        for gone in gone {
            self.destroy(gone);
        }
        self.destroy_pools();
        let (of, device) = (&self.device.vk, self.device.handle);
        // SAFETY: the card is done with everything, and nobody else has these.
        unsafe {
            for (_, sampler) in self.samplers.drain(..) {
                (self.vk.vkDestroySampler)(device, sampler, null());
            }
            (of.vkDestroyPipelineLayout)(device, self.layout, null());
            (of.vkDestroyDescriptorSetLayout)(device, self.set_layout, null());
        }
    }
}
