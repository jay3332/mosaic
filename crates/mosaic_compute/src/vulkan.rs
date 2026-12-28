//! Vulkan from 1.1 on, which needs no window and no context of others.
//!
//! Every piece of work is a submission of its own: what was written before, and the kernel.

use std::collections::VecDeque;
use std::mem::MaybeUninit;
use std::ptr::null;
use std::rc::Rc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use mosaic_vulkan::{Buffer as Memory, Card as Found, Device, Error, Place, vk};

use crate::card::{Answer, Buffer, Card, Program, Run, Slots, Ticket, Trouble};
use crate::{Shader, clock};

/// How many items start together: what the shaders say.
const GROUP: usize = 64;
/// How many buffers a kernel can have at most, with its results and the item that stopped. `mosaic_shader` makes none with more than eight.
const MOST_BUFFERS: usize = 16;

/// The memory that a piece of work shares with the processor, in bytes. First there are the numbers for all items.
const SHARED: usize = 512;
/// The least position of an item that stopped. No card wants more than this between the places where bindings begin.
const LEAST: usize = 256;
/// Why it did.
const REASON: usize = LEAST + 4;

/// How many bytes of a list come here together, and how many such parts are on their way at most. New memory for all of a long list would take longer
/// than everything else: the 33 MB of a picture in 4K need 62 ms with it, and 2 without. With parts of 1 MB they need 3.4.
const PART: usize = 2 << 20;
const PARTS: usize = 2;
/// How long one question may be busy with parts. The program perhaps paints, too.
const BUSY: Duration = Duration::from_millis(3);

/// The number of the instruction in SPIR-V that asks for an ability, with its length.
const CAPABILITY: u32 = 2 << 16 | 17;

/// How long it takes to open a card, in nanoseconds: 160 to 260 ms with the driver of NVIDIA, and 30 to 45 ms with Mesa's for the processor.
pub(crate) const PRICE: f64 = 200_000_000.0;

/// Which cards may be used.
pub(crate) type Choice = Arc<dyn Fn(&Found) -> bool + Send + Sync>;

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        match error {
            Error::Lost(why) => Self::Lost(why),
            Error::Refused(why) => Self::Refused(why),
        }
    }
}

struct Kernel {
    sets: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
}

/// What a kernel needs besides its lists while it runs.
struct Slot {
    shared: Memory,
    /// For the set of its buffers.
    pool: vk::DescriptorPool,
    /// For the times when it begins and ends. Null if the card has no clock.
    times: vk::QueryPool,
}

/// Something that was started.
struct Work {
    /// The submission to wait for.
    number: u64,
    what: What,
}

enum What {
    Run {
        slot: Slot,
        out: Buffer,
        /// How many of them a result has.
        words: usize,
        /// The item that stopped, once that is known and the reason is on its way.
        stopped: Option<usize>,
    },
    Read(Reading),
}

/// A list on its way here, in parts.
struct Reading {
    /// It stays until this is done, also if it was freed meanwhile.
    list: Rc<Memory>,
    /// Those parts that are on their way, in order: their submissions, and where they arrive.
    parts: VecDeque<(u64, Memory)>,
    /// How many bytes were asked for.
    asked: usize,
    /// How many words are here.
    here: usize,
    words: Rc<[MaybeUninit<u32>]>,
}

impl Reading {
    fn new(list: Rc<Memory>) -> Self {
        Self {
            parts: VecDeque::new(),
            asked: 0,
            here: 0,
            words: Rc::new_uninit_slice(list.size / 4),
            list,
        }
    }

    /// How many bytes nobody has asked for.
    fn rest(&self) -> usize {
        self.list.size - self.asked
    }

    /// Asks for the next part.
    fn ask(&mut self, device: &mut Device, to: Memory) -> Result<(), Trouble> {
        let size = to.size.min(self.rest());
        match fetch(device, (&self.list, self.asked), (&to, 0), size) {
            Ok(number) => {
                self.asked += size;
                self.parts.push_back((number, to));
                Ok(())
            }
            Err(trouble) => {
                device.free(to);
                Err(trouble)
            }
        }
    }

    /// Takes the first part, and asks for another one in its place. Returns the submission of the one that comes next, or nothing if all words are here.
    ///
    /// # Safety
    /// The card must be done with the first part.
    unsafe fn take(&mut self, device: &mut Device) -> Result<Option<u64>, Trouble> {
        if let Some((_, part)) = self.parts.pop_front() {
            let all = Rc::get_mut(&mut self.words).expect("nobody else has it before it is here");
            let to = &mut all[self.here..];
            let count = to.len().min(part.size / 4);
            // SAFETY: the caller promises it.
            let from = unsafe { words(&part, 0, count) };
            // SAFETY: both have so many words, and they are different memory.
            unsafe {
                from.as_ptr()
                    .copy_to_nonoverlapping(to.as_mut_ptr().cast(), count)
            };
            self.here += count;
            if self.rest() > 0 {
                self.ask(device, part)?;
            } else {
                device.free(part);
            }
        }
        match self.parts.front() {
            Some((number, _)) => Ok(Some(*number)),
            None if self.here == self.words.len() => Ok(None),
            None => Err(gone("a part of a list")),
        }
    }
}

/// What a card can do.
struct Limits {
    /// Buffers of one kernel.
    buffers: usize,
    /// Bytes of one list.
    bytes: usize,
    /// Whether NaN, infinities and the sign of zero stay, if a shader asks for that.
    keeps_zero_and_nan: bool,
    /// Whether it rounds to the nearest, if a shader asks for that.
    rounds_to_nearest: bool,
    /// Which bits of its times count. None if it has no clock for kernels.
    clock: u64,
    /// How many nanoseconds one more means.
    tick: f64,
}

impl Limits {
    fn of(card: &Found, queue: u32) -> Self {
        let (limits, floats) = (&card.limits, &card.floats);
        let buffers = limits
            .max_per_stage_descriptor_storage_buffers
            .min(limits.max_descriptor_set_storage_buffers);
        Self {
            buffers: MOST_BUFFERS.min(buffers as usize),
            bytes: limits.max_storage_buffer_range as usize,
            keeps_zero_and_nan: floats.shader_signed_zero_inf_nan_preserve_float32 != 0,
            rounds_to_nearest: floats.shader_rounding_mode_rte_float32 != 0,
            clock: match card.queues[queue as usize].timestamp_valid_bits {
                0 => 0,
                bits => u64::MAX >> 64u32.saturating_sub(bits),
            },
            tick: limits.timestamp_period.into(),
        }
    }

    /// Whether the card promises about numbers with a point what the shader asks for. The numbers are from the specification of SPIR-V.
    fn allow(&self, spirv: &[u32]) -> bool {
        // Behind five words about the module, these are the first instructions.
        let (first, _) = spirv.get(5..).unwrap_or_default().as_chunks();
        let first = first.iter().take_while(|[start, _]| *start == CAPABILITY);
        let mut abilities = first.map(|[_, ability]| *ability);
        abilities.all(|ability| match ability {
            4466 => self.keeps_zero_and_nan,
            4467 => self.rounds_to_nearest,
            _ => true,
        })
    }
}

/// A graphics card.
pub(crate) struct Vulkan {
    device: Device,
    name: String,
    latency: f64,
    limits: Limits,
    kernels: Slots<Kernel>,
    lists: Slots<Rc<Memory>>,
    work: Slots<Work>,
    spare: Vec<Slot>,
    /// Those of kernels that nobody will ask for, with their submissions.
    forgotten: Vec<(u64, Slot)>,
}

fn gone(what: &str) -> Trouble {
    Trouble::Refused(format!("{what} isn't on the graphics card"))
}

fn bytes(words: &[u32]) -> &[u8] {
    // SAFETY: a word has four bytes, which can be anything.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), size_of_val(words)) }
}

/// Some words of memory that nothing on the card uses.
///
/// # Safety
/// It must be so.
unsafe fn words(memory: &Memory, at: usize, count: usize) -> &[u32] {
    // SAFETY: the caller promises that nobody writes, and any bytes are a word.
    let (before, words, _) = unsafe { memory.bytes()[at..at + count * 4].align_to::<u32>() };
    assert!(before.is_empty(), "memory begins at a multiple of 4 bytes");
    words
}

/// What comes later waits for what kernels and copies have written before.
fn wait_for_writes(device: &Device, commands: vk::CommandBuffer, stage: u32, access: u32) {
    let barrier = vk::MemoryBarrier {
        src_access_mask: vk::ACCESS_SHADER_WRITE_BIT | vk::ACCESS_TRANSFER_WRITE_BIT,
        dst_access_mask: access,
        ..Default::default()
    };
    let before = vk::PIPELINE_STAGE_COMPUTE_SHADER_BIT | vk::PIPELINE_STAGE_TRANSFER_BIT;
    let barrier = &raw const barrier;
    // SAFETY: the commands are being collected, and there is one barrier for all memory.
    unsafe {
        let wait = device.vk.vkCmdPipelineBarrier;
        wait(commands, before, stage, 0, 1, barrier, 0, null(), 0, null());
    }
}

/// Copies bytes from a place in one buffer to a place in another.
fn copy(
    device: &Device,
    commands: vk::CommandBuffer,
    from: (&Memory, usize),
    to: (&Memory, usize),
    size: usize,
) {
    assert!(from.1 + size <= from.0.size && to.1 + size <= to.0.size);
    let part = vk::BufferCopy {
        src_offset: from.1 as u64,
        dst_offset: to.1 as u64,
        size: size as u64,
    };
    let (from, to) = (from.0.handle, to.0.handle);
    // SAFETY: the commands are being collected, and both buffers have these bytes. `Device::free` keeps them until all of this is done.
    unsafe { (device.vk.vkCmdCopyBuffer)(commands, from, to, 1, &raw const part) };
}

fn list(lists: &mut Slots<Rc<Memory>>, buffer: Buffer) -> Result<&Rc<Memory>, Trouble> {
    let list = lists.get(buffer.0).map(|list| &*list);
    list.ok_or_else(|| gone("a list"))
}

/// Starts to bring bytes to where the processor reads them.
fn fetch(
    device: &mut Device,
    from: (&Memory, usize),
    to: (&Memory, usize),
    size: usize,
) -> Result<u64, Trouble> {
    let commands = device.commands()?;
    let (stage, access) = (
        vk::PIPELINE_STAGE_TRANSFER_BIT,
        vk::ACCESS_TRANSFER_READ_BIT,
    );
    wait_for_writes(device, commands, stage, access);
    copy(device, commands, from, to, size);
    let (stage, access) = (vk::PIPELINE_STAGE_HOST_BIT, vk::ACCESS_HOST_READ_BIT);
    wait_for_writes(device, commands, stage, access);
    Ok(device.submit()?)
}

/// A card that is open, and how long the shortest way there and back takes, in nanoseconds.
type Opened = (Device, f64);

/// Opens the first card that may be used.
fn open_first(may_use: &Choice) -> Result<Opened, String> {
    let mut others = Vec::new();
    for card in Found::all()? {
        if card.queue(vk::QUEUE_COMPUTE_BIT).is_some() && may_use(&card) {
            return open(&card).map_err(|error| error.to_string());
        }
        others.push(card.name);
    }
    Err(match &others[..] {
        [] => "there is no graphics card for Vulkan 1.1".into(),
        _ => format!("kernels don't run on {}", others.join(" and ")),
    })
}

fn open(card: &Found) -> Result<Opened, Error> {
    let mut device = Device::open(card, vk::QUEUE_COMPUTE_BIT)?;
    let mut latency = f64::INFINITY;
    for _ in 0..4 {
        let before = clock();
        let number = device.submit()?;
        device.wait(number)?;
        latency = latency.min(clock() - before);
    }
    Ok((device, latency))
}

impl Vulkan {
    fn new((device, latency): Opened) -> Self {
        let card = &device.card;
        let (major, minor) = card.version;
        Self {
            name: format!("{}, Vulkan {major}.{minor}", card.name),
            latency,
            limits: Limits::of(card, device.kind),
            device,
            kernels: Slots::default(),
            lists: Slots::default(),
            work: Slots::default(),
            spare: Vec::new(),
            forgotten: Vec::new(),
        }
    }

    /// Frees a list as soon as nobody reads it any more.
    fn give(&mut self, list: Rc<Memory>) {
        if let Some(list) = Rc::into_inner(list) {
            self.device.free(list);
        }
    }

    /// Stops reading a list.
    fn stop(&mut self, reading: Reading) {
        for (_, part) in reading.parts {
            self.device.free(part);
        }
        self.give(reading.list);
    }

    /// Makes all parts of a kernel. If one doesn't work, those before it are there.
    fn make(
        &self,
        shader: &Shader,
        module: &mut vk::ShaderModule,
        kernel: &mut Kernel,
    ) -> Result<(), Error> {
        let (vk, device) = (&self.device.vk, self.device.handle);
        let spirv = self.device.card.module(&shader.spirv);
        let code = vk::ShaderModuleCreateInfo {
            code_size: size_of_val(&*spirv),
            p_code: spirv.as_ptr(),
            ..Default::default()
        };
        // The numbers, the item that stopped, the results, and the lists.
        let bindings =
            (0..shader.lists.len() as u32 + 3).map(|binding| vk::DescriptorSetLayoutBinding {
                binding,
                descriptor_type: kind(binding),
                descriptor_count: 1,
                stage_flags: vk::SHADER_STAGE_COMPUTE_BIT,
                ..Default::default()
            });
        let bindings: Vec<_> = bindings.collect();
        let sets = vk::DescriptorSetLayoutCreateInfo {
            binding_count: bindings.len() as u32,
            p_bindings: bindings.as_ptr(),
            ..Default::default()
        };
        let (code, sets) = (&raw const code, &raw const sets);
        // SAFETY: everything that the structures point to lives until the calls return, and there is room for what is made. The tools have made the
        // module, and it was checked there.
        unsafe {
            Error::check((vk.vkCreateShaderModule)(device, code, null(), module))?;
            let made = &raw mut kernel.sets;
            Error::check((vk.vkCreateDescriptorSetLayout)(device, sets, null(), made))?;
            let layout = vk::PipelineLayoutCreateInfo {
                set_layout_count: 1,
                p_set_layouts: &raw const kernel.sets,
                ..Default::default()
            };
            let (layout, made) = (&raw const layout, &raw mut kernel.layout);
            Error::check((vk.vkCreatePipelineLayout)(device, layout, null(), made))?;
            let pipeline = vk::ComputePipelineCreateInfo {
                stage: vk::PipelineShaderStageCreateInfo {
                    stage: vk::SHADER_STAGE_COMPUTE_BIT,
                    module: *module,
                    p_name: c"mo_main".as_ptr(),
                    ..Default::default()
                },
                layout: kernel.layout,
                ..Default::default()
            };
            let (cache, pipeline) = (vk::PipelineCache::NULL, &raw const pipeline);
            let made = &raw mut kernel.pipeline;
            let make = vk.vkCreateComputePipelines;
            // Nobody else may submit something now: see there.
            let _queue = self.device.queue();
            Error::check(make(device, cache, 1, pipeline, null(), made))?;
        }
        Ok(())
    }

    /// Destroys a kernel that nothing uses. Parts of it may be missing.
    fn destroy_kernel(&self, kernel: &Kernel) {
        let (vk, device) = (&self.device.vk, self.device.handle);
        // SAFETY: the card is done with it, and nothing happens where something is missing.
        unsafe {
            (vk.vkDestroyPipeline)(device, kernel.pipeline, null());
            (vk.vkDestroyPipelineLayout)(device, kernel.layout, null());
            (vk.vkDestroyDescriptorSetLayout)(device, kernel.sets, null());
        }
    }

    /// What a kernel needs to run, which nothing uses now.
    fn slot(&mut self) -> Result<Slot, Error> {
        let mut i = 0;
        while let Some((number, _)) = self.forgotten.get(i) {
            if self.device.is_done(*number)? {
                self.spare.push(self.forgotten.swap_remove(i).1);
            } else {
                i += 1;
            }
        }
        if let Some(slot) = self.spare.pop() {
            return Ok(slot);
        }
        let mut slot = Slot {
            shared: self.device.buffer(SHARED, Place::Both)?,
            pool: vk::DescriptorPool::NULL,
            times: vk::QueryPool::NULL,
        };
        match self.make_pools(&mut slot) {
            Ok(()) => Ok(slot),
            Err(error) => {
                self.destroy_slot(slot);
                Err(error)
            }
        }
    }

    fn make_pools(&self, slot: &mut Slot) -> Result<(), Error> {
        let size = |binding, count| vk::DescriptorPoolSize {
            ty: kind(binding),
            descriptor_count: count,
        };
        let sizes = [size(0, 1), size(1, MOST_BUFFERS as u32)];
        let pool = vk::DescriptorPoolCreateInfo {
            max_sets: 1,
            pool_size_count: sizes.len() as u32,
            p_pool_sizes: sizes.as_ptr(),
            ..Default::default()
        };
        let times = vk::QueryPoolCreateInfo {
            query_type: vk::QUERY_TYPE_TIMESTAMP,
            query_count: 2,
            ..Default::default()
        };
        let (vk, device) = (&self.device.vk, self.device.handle);
        let (pool, times) = (&raw const pool, &raw const times);
        // SAFETY: everything that the structures point to lives until the calls return, and there is room for both.
        unsafe {
            let made = &raw mut slot.pool;
            Error::check((vk.vkCreateDescriptorPool)(device, pool, null(), made))?;
            if self.limits.clock != 0 {
                let made = &raw mut slot.times;
                Error::check((vk.vkCreateQueryPool)(device, times, null(), made))?;
            }
        }
        Ok(())
    }

    /// Destroys a slot that nothing uses. Its pools may be missing.
    fn destroy_slot(&mut self, slot: Slot) {
        let (vk, device) = (&self.device.vk, self.device.handle);
        // SAFETY: the card is done with it, and nothing happens where something is missing.
        unsafe {
            (vk.vkDestroyDescriptorPool)(device, slot.pool, null());
            (vk.vkDestroyQueryPool)(device, slot.times, null());
        }
        self.device.free(slot.shared);
    }

    /// Starts a kernel with a slot that nothing uses.
    fn start(&mut self, run: &Run, slot: &mut Slot) -> Result<u64, Trouble> {
        let kernel = self.kernels.get(run.program.0);
        let kernel = kernel.ok_or_else(|| gone("a kernel"))?;
        let numbers = bytes(run.numbers);
        if numbers.len() > LEAST {
            return Err(Trouble::Refused("a kernel has too many numbers".into()));
        }
        // SAFETY: nothing uses the slot.
        let shared = unsafe { slot.shared.bytes_mut() };
        shared[..numbers.len()].copy_from_slice(numbers);
        shared[LEAST..][..4].copy_from_slice(&u32::MAX.to_ne_bytes());
        let part = |memory: &Memory, start: usize, size: usize| vk::DescriptorBufferInfo {
            buffer: memory.handle,
            offset: start as u64,
            range: size as u64,
        };
        let mut buffers = vec![
            part(&slot.shared, 0, numbers.len()),
            part(&slot.shared, LEAST, 4),
        ];
        for buffer in std::iter::once(&run.out).chain(run.lists) {
            let list = list(&mut self.lists, *buffer)?;
            buffers.push(part(list, 0, list.size));
        }
        let commands = self.device.commands()?;
        let (vk, device) = (&self.device.vk, self.device.handle);
        let mut set = vk::DescriptorSet::NULL;
        let wanted = vk::DescriptorSetAllocateInfo {
            descriptor_pool: slot.pool,
            descriptor_set_count: 1,
            p_set_layouts: &raw const kernel.sets,
            ..Default::default()
        };
        let wanted = &raw const wanted;
        // SAFETY: nothing uses the slot, nor what its pool gave before. There is room for one set.
        unsafe {
            Error::check((vk.vkResetDescriptorPool)(device, slot.pool, 0))?;
            Error::check((vk.vkAllocateDescriptorSets)(device, wanted, &raw mut set))?;
        }
        let writes = (0..)
            .zip(&buffers)
            .map(|(binding, info)| vk::WriteDescriptorSet {
                dst_set: set,
                dst_binding: binding,
                descriptor_count: 1,
                descriptor_type: kind(binding),
                p_buffer_info: info,
                ..Default::default()
            });
        let writes: Vec<_> = writes.collect();
        let kernels = vk::PIPELINE_STAGE_COMPUTE_SHADER_BIT;
        // SAFETY: the kernel has these buffers, which stay until all of this is done, and the commands are being collected. `Job` never starts more
        // groups than every card takes.
        unsafe {
            let (count, writes) = (writes.len() as u32, writes.as_ptr());
            (vk.vkUpdateDescriptorSets)(device, count, writes, 0, null());
            let access = vk::ACCESS_SHADER_READ_BIT | vk::ACCESS_SHADER_WRITE_BIT;
            wait_for_writes(&self.device, commands, kernels, access);
            let compute = vk::PIPELINE_BIND_POINT_COMPUTE;
            (vk.vkCmdBindPipeline)(commands, compute, kernel.pipeline);
            let (bind, set) = (vk.vkCmdBindDescriptorSets, &raw const set);
            bind(commands, compute, kernel.layout, 0, 1, set, 0, null());
            if self.limits.clock != 0 {
                (vk.vkCmdResetQueryPool)(commands, slot.times, 0, 2);
                (vk.vkCmdWriteTimestamp)(commands, kernels, slot.times, 0);
            }
            (vk.vkCmdDispatch)(commands, run.count().div_ceil(GROUP) as u32, 1, 1);
            if self.limits.clock != 0 {
                (vk.vkCmdWriteTimestamp)(commands, kernels, slot.times, 1);
            }
        }
        let (stage, access) = (vk::PIPELINE_STAGE_HOST_BIT, vk::ACCESS_HOST_READ_BIT);
        wait_for_writes(&self.device, commands, stage, access);
        Ok(self.device.submit()?)
    }

    /// How many nanoseconds a kernel took that is done, if the card has a clock.
    fn time(&self, slot: &Slot) -> Option<f64> {
        if self.limits.clock == 0 {
            return None;
        }
        let mut ticks = [0u64; 2];
        let (get, device) = (self.device.vk.vkGetQueryPoolResults, self.device.handle);
        let (size, to) = (size_of_val(&ticks), ticks.as_mut_ptr().cast());
        let how = vk::QUERY_RESULT_64_BIT;
        // SAFETY: there is room for both times, which the card has written.
        let result = unsafe { get(device, slot.times, 0, 2, size, to, 8, how) };
        let time = ticks[1].wrapping_sub(ticks[0]) & self.limits.clock;
        (result == vk::SUCCESS).then_some(time as f64 * self.limits.tick)
    }
}

/// What a binding of a kernel is.
fn kind(binding: u32) -> i32 {
    match binding {
        0 => vk::DESCRIPTOR_TYPE_UNIFORM_BUFFER,
        _ => vk::DESCRIPTOR_TYPE_STORAGE_BUFFER,
    }
}

impl Card for Vulkan {
    fn name(&self) -> &str {
        &self.name
    }

    fn latency(&self) -> f64 {
        self.latency
    }

    fn step(&self) -> usize {
        GROUP
    }

    fn program(&mut self, shader: &Shader) -> Result<Program, Trouble> {
        if shader.lists.len() + 2 > self.limits.buffers {
            return Err(Trouble::Refused(
                "a kernel has too many lists for the graphics card".into(),
            ));
        }
        if !self.limits.allow(&shader.spirv) {
            return Err(Trouble::Refused(
                "the graphics card may round in another way".into(),
            ));
        }
        let mut module = vk::ShaderModule::NULL;
        let mut kernel = Kernel {
            sets: vk::DescriptorSetLayout::NULL,
            layout: vk::PipelineLayout::NULL,
            pipeline: vk::Pipeline::NULL,
        };
        let made = self.make(shader, &mut module, &mut kernel);
        let vk = &self.device.vk;
        // SAFETY: the kernel doesn't need the module any more, and nothing happens if there is none.
        unsafe { (vk.vkDestroyShaderModule)(self.device.handle, module, null()) };
        if let Err(error) = made {
            self.destroy_kernel(&kernel);
            return Err(error.into());
        }
        Ok(Program(self.kernels.add(kernel)))
    }

    fn buffer(&mut self, words: usize, items: usize) -> Result<Buffer, Trouble> {
        let size = words.saturating_mul(items).max(1).saturating_mul(4);
        if size > self.limits.bytes {
            return Err(Trouble::Refused(
                "a list is too long for the graphics card".into(),
            ));
        }
        let list = self.device.buffer(size, Place::Card)?;
        Ok(Buffer(self.lists.add(Rc::new(list))))
    }

    fn write(&mut self, buffer: Buffer, words: &[u32]) -> Result<(), Trouble> {
        let list = self.lists.get(buffer.0).and_then(Rc::get_mut);
        let list = list.ok_or_else(|| gone("a list"))?;
        let bytes = bytes(words);
        let bytes = &bytes[..bytes.len().min(list.size)];
        if list.is_mapped() {
            // SAFETY: a buffer is only filled before anything uses it.
            let memory = unsafe { list.bytes_mut() };
            memory[..bytes.len()].copy_from_slice(bytes);
            return Ok(());
        }
        if bytes.is_empty() {
            return Ok(());
        }
        let mut from = self.device.buffer(bytes.len(), Place::ToCard)?;
        // SAFETY: the card doesn't know it yet.
        unsafe { from.bytes_mut() }.copy_from_slice(bytes);
        let commands = self.device.commands();
        if let Ok(commands) = commands {
            copy(&self.device, commands, (&from, 0), (&*list, 0), bytes.len());
        }
        self.device.free(from);
        commands?;
        Ok(())
    }

    fn free(&mut self, buffer: Buffer) {
        if let Some(list) = self.lists.take(buffer.0) {
            self.give(list);
        }
    }

    fn run(&mut self, run: &Run) -> Result<Ticket, Trouble> {
        let mut slot = self.slot()?;
        match self.start(run, &mut slot) {
            Ok(number) => {
                let what = What::Run {
                    slot,
                    out: run.out,
                    words: run.shader.result,
                    stopped: None,
                };
                Ok(Ticket(self.work.add(Work { number, what })))
            }
            Err(trouble) => {
                self.spare.push(slot);
                Err(trouble)
            }
        }
    }

    fn read(&mut self, buffer: Buffer) -> Result<Ticket, Trouble> {
        let mut reading = Reading::new(list(&mut self.lists, buffer)?.clone());
        while reading.parts.len() < PARTS && reading.rest() > 0 {
            let room = self
                .device
                .buffer(reading.rest().min(PART), Place::FromCard);
            let asked = room.map_err(Trouble::from);
            if let Err(trouble) = asked.and_then(|to| reading.ask(&mut self.device, to)) {
                self.stop(reading);
                return Err(trouble);
            }
        }
        let first = reading.parts.front().map(|(number, _)| *number);
        let (number, what) = (first.unwrap_or(0), What::Read(reading));
        Ok(Ticket(self.work.add(Work { number, what })))
    }

    fn answer(&mut self, ticket: Ticket, wait: bool) -> Result<Option<Answer>, Trouble> {
        let start = Instant::now();
        let mut most = if wait { Duration::MAX } else { Duration::ZERO };
        loop {
            let work = self.work.get(ticket.0).ok_or_else(|| gone("some work"))?;
            if !self.device.wait_for(work.number, most)? {
                return Ok(None);
            }
            match &mut work.what {
                What::Run {
                    slot,
                    out,
                    words: size,
                    stopped: stopped @ None,
                } => {
                    // SAFETY: the card is done with it.
                    let at = unsafe { words(&slot.shared, LEAST, 1) }[0] as usize;
                    if at == u32::MAX as usize {
                        break;
                    }
                    // The first word of its result says why.
                    let from = (&**list(&mut self.lists, *out)?, at * *size * 4);
                    work.number = fetch(&mut self.device, from, (&slot.shared, REASON), 4)?;
                    *stopped = Some(at);
                }
                What::Run { .. } => break,
                What::Read(reading) => {
                    // SAFETY: the card is done with it.
                    match unsafe { reading.take(&mut self.device) }? {
                        Some(next) => work.number = next,
                        None => break,
                    }
                }
            }
            if !wait {
                // What follows is there within microseconds, and nobody knows when the next question comes.
                most = BUSY.saturating_sub(start.elapsed());
                if most.is_zero() {
                    return Ok(None);
                }
            }
        }
        let work = self.work.take(ticket.0).ok_or_else(|| gone("some work"))?;
        Ok(Some(match work.what {
            What::Run { slot, stopped, .. } => {
                // SAFETY: the card is done with it.
                let why = unsafe { words(&slot.shared, REASON, usize::from(stopped.is_some())) };
                let answer = Answer {
                    stopped,
                    words: why.into(),
                    time: self.time(&slot),
                };
                self.spare.push(slot);
                answer
            }
            What::Read(reading) => {
                self.give(reading.list);
                Answer {
                    // SAFETY: `Reading::take` has said that all words are here.
                    words: unsafe { reading.words.assume_init() },
                    ..Answer::default()
                }
            }
        }))
    }

    fn forget(&mut self, ticket: Ticket) {
        if let Some(work) = self.work.take(ticket.0) {
            match work.what {
                What::Run { slot, .. } => self.forgotten.push((work.number, slot)),
                What::Read(reading) => self.stop(reading),
            }
        }
    }
}

impl Drop for Vulkan {
    fn drop(&mut self) {
        // If the card is lost, nobody knows what it still uses. Then all of this stays until the program ends.
        if !self.device.finish() {
            return;
        }
        for kernel in std::mem::take(&mut self.kernels).into_iter() {
            self.destroy_kernel(&kernel);
        }
        let forgotten = std::mem::take(&mut self.forgotten).into_iter();
        let mut slots: Vec<_> = forgotten.map(|(_, slot)| slot).collect();
        slots.append(&mut self.spare);
        for work in std::mem::take(&mut self.work).into_iter() {
            match work.what {
                What::Run { slot, .. } => slots.push(slot),
                What::Read(reading) => self.stop(reading),
            }
        }
        for slot in slots {
            self.destroy_slot(slot);
        }
        for list in std::mem::take(&mut self.lists).into_iter() {
            self.give(list);
        }
    }
}

/// A card that is being opened on another thread, because that takes more than a tenth of a second.
struct Opening(Option<JoinHandle<Result<Opened, String>>>);

impl Drop for Opening {
    fn drop(&mut self) {
        // Drivers don't like it if the program ends while they work. But that of NVIDIA doesn't always come back after it has lost a card.
        if let Some(thread) = self.0.take() {
            leave(thread, Duration::from_secs(5));
        }
    }
}

/// Waits until a thread is done, but no longer than this.
fn leave<T>(thread: JoinHandle<T>, most: Duration) {
    let start = Instant::now();
    while !thread.is_finished() {
        if start.elapsed() > most {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let _ = thread.join();
}

/// Opens the first card that may be used when this is called for the first time, and gives it when it is ready.
pub(crate) fn connect(may_use: Choice) -> impl FnMut() -> Result<Option<Vulkan>, String> {
    let mut opening = Opening(None);
    move || {
        if let Some(thread) = opening.0.take_if(|thread| thread.is_finished()) {
            let opened = thread.join();
            let opened = opened.map_err(|_| "the graphics card can't be opened")??;
            return Ok(Some(Vulkan::new(opened)));
        }
        if opening.0.is_none() {
            let choice = may_use.clone();
            let thread = std::thread::Builder::new().name("kernels".into());
            let Ok(thread) = thread.spawn(move || open_first(&choice)) else {
                return open_first(&may_use).map(|opened| Some(Vulkan::new(opened)));
            };
            opening.0 = Some(thread);
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Doubles every number, and stops at the one that it is told.
    const DOUBLE: &str = "
@group(0) @binding(0) var<uniform> mo_c: array<vec4<u32>, 2>;
@group(0) @binding(1) var<storage, read_write> mo_least: atomic<u32>;
@group(0) @binding(2) var<storage, read_write> mo_o: array<u32>;
@group(0) @binding(3) var<storage, read> mo_l0: array<u32>;
@compute @workgroup_size(64) fn mo_main(@builtin(global_invocation_id) mo_g: vec3<u32>) {
  if mo_g.x >= mo_c[0].y { return; }
  let at = mo_c[0].x + mo_g.x;
  if mo_l0[at] == mo_c[1].x {
    mo_o[at] = 77u;
    atomicMin(&mo_least, at);
  } else {
    mo_o[at] = mo_l0[at] * 2u;
  }
}";

    fn double() -> Shader {
        Shader {
            spirv: mosaic_spirv::kernel(DOUBLE).unwrap().into(),
            lists: vec![1].into(),
            ..Shader::none(1)
        }
    }

    /// Every card that there is, also those that the processor imitates.
    fn cards() -> Vec<Vulkan> {
        let cards = Found::all().unwrap_or_else(|why| {
            eprintln!("not tested, because of this: {why}");
            Vec::new()
        });
        let open = |card: &Found| {
            let card = Vulkan::new(open(card).unwrap());
            eprintln!("{}: {:.1} µs there and back", card.name, card.latency / 1e3);
            card
        };
        cards.iter().map(open).collect()
    }

    /// A list with these numbers, and one for the results.
    fn lists(card: &mut Vulkan, numbers: &[u32]) -> (Buffer, Buffer) {
        let list = card.buffer(1, numbers.len()).unwrap();
        card.write(list, numbers).unwrap();
        (list, card.buffer(1, numbers.len()).unwrap())
    }

    fn start(
        card: &mut Vulkan,
        shader: &Shader,
        program: Program,
        (list, out): (Buffer, Buffer),
        numbers: [u32; 3],
    ) -> Result<Ticket, Trouble> {
        let [first, count, stop] = numbers;
        card.run(&Run {
            program,
            shader,
            numbers: &[first, count, 0, 0, stop, 0, 0, 0],
            lists: &[list],
            out,
        })
    }

    fn wait(card: &mut Vulkan, ticket: Ticket) -> Answer {
        loop {
            if let Some(answer) = card.answer(ticket, true).unwrap() {
                return answer;
            }
        }
    }

    #[test]
    fn pieces_stops_and_times() {
        let shader = double();
        for mut card in cards() {
            let program = card.program(&shader).unwrap();
            let numbers: Vec<u32> = (0..100_000).collect();
            let both = lists(&mut card, &numbers);
            let pieces = [[0, 64_000, 1 << 31], [64_000, 36_000, 1 << 31]];
            let pieces = pieces.map(|piece| start(&mut card, &shader, program, both, piece));
            let all = card.read(both.1).unwrap();
            for piece in pieces {
                let answer = wait(&mut card, piece.unwrap());
                assert_eq!((answer.stopped, &answer.words[..]), (None, &[][..]));
                let time = answer.time.expect("both have a clock");
                // Where the processor computes, other programs take their part of the time.
                let most = if card.device.card.is_software {
                    1e11
                } else {
                    1e8
                };
                assert!((100.0..most).contains(&time), "{time}");
            }
            let doubled = wait(&mut card, all).words;
            assert!(
                doubled
                    .iter()
                    .eq(&numbers.iter().map(|x| x * 2).collect::<Vec<_>>())
            );
            // Asked for without waiting, and with the reason.
            let ticket = start(&mut card, &shader, program, both, [0, 64_000, 777]).unwrap();
            let answer = loop {
                if let Some(answer) = card.answer(ticket, false).unwrap() {
                    break answer;
                }
            };
            assert_eq!((answer.stopped, &answer.words[..]), (Some(777), &[77][..]));
            assert!(card.answer(ticket, true).is_err(), "it was answered");
        }
    }

    /// Nobody waits for some work, and lists go away while they are used.
    #[test]
    fn what_nobody_needs_any_more() {
        let shader = double();
        for mut card in cards() {
            let program = card.program(&shader).unwrap();
            for round in 0..200u32 {
                let numbers: Vec<u32> = (0..5000).map(|i| i + round).collect();
                let both = lists(&mut card, &numbers);
                let ticket = start(&mut card, &shader, program, both, [0, 5000, 0]).unwrap();
                let read = card.read(both.1).unwrap();
                card.free(both.0);
                card.free(both.1);
                match round % 4 {
                    0 => card.forget(ticket),
                    1 => assert_eq!(wait(&mut card, ticket).stopped, None),
                    // Until the card goes away.
                    2 => {}
                    _ => {
                        card.forget(ticket);
                        assert_eq!(wait(&mut card, read).words[7], (7 + round) * 2);
                        continue;
                    }
                }
                if round % 8 < 4 {
                    card.forget(read);
                }
            }
            // The first ones are used again.
            assert!(card.spare.len() + card.forgotten.len() < 150);
        }
    }

    #[test]
    fn long_lists_come_in_parts() {
        const PART: usize = super::PART / 4;
        for mut card in cards() {
            for count in [PART, PART + 1, PARTS * PART, 5 * PART + 7] {
                let numbers = (0..count as u32).map(|i| i.wrapping_mul(0x9e37_79b9));
                let numbers: Vec<_> = numbers.collect();
                for waits in [false, true] {
                    let list = card.buffer(1, count).unwrap();
                    card.write(list, &numbers).unwrap();
                    let [first, second] = [(); 2].map(|()| card.read(list).unwrap());
                    // What was started still gets done, unless nobody needs it any more.
                    card.free(list);
                    let _ = card.answer(second, false).unwrap();
                    card.forget(second);
                    let answer = loop {
                        if let Some(answer) = card.answer(first, waits).unwrap() {
                            break answer;
                        }
                    };
                    assert!(answer.words[..] == numbers, "{count}");
                }
            }
        }
    }

    /// Cards that can do less than those here.
    #[test]
    fn what_a_card_cannot_do_is_refused() {
        let shader = double();
        let floats = Shader {
            spirv: mosaic_spirv::kernel(&DOUBLE.replace(
                "mo_l0[at] * 2u",
                "bitcast<u32>(bitcast<f32>(mo_l0[at]) * 2f)",
            ))
            .unwrap()
            .into(),
            ..shader.clone()
        };
        for mut card in cards() {
            let refused = |made: Result<Program, Trouble>, why: &str| {
                let Err(Trouble::Refused(text)) = made else {
                    panic!("{made:?}");
                };
                assert!(text.contains(why), "{text}");
            };
            card.limits.buffers = 2;
            refused(card.program(&shader), "too many lists");
            card.limits.buffers = 3;
            card.limits.rounds_to_nearest = false;
            refused(card.program(&floats), "round");
            card.limits.rounds_to_nearest = true;
            card.limits.keeps_zero_and_nan = false;
            refused(card.program(&floats), "round");
            card.limits.bytes = 4000;
            assert!(matches!(card.buffer(1, 1001), Err(Trouble::Refused(_))));
            // Without a clock, and everything else goes on.
            card.limits.clock = 0;
            let program = card.program(&shader).unwrap();
            let both = lists(&mut card, &[3; 1000]);
            let ticket = start(&mut card, &shader, program, both, [0, 1000, 0]).unwrap();
            assert_eq!(wait(&mut card, ticket).time, None);
            let read = card.read(both.1).unwrap();
            assert_eq!(wait(&mut card, read).words[..], [6; 1000]);
            // A list that is gone.
            card.free(both.0);
            let sent = card.write(both.0, &[1]);
            assert!(matches!(sent, Err(Trouble::Refused(_))));
            let started = start(&mut card, &shader, program, both, [0, 1000, 0]);
            assert!(matches!(started, Err(Trouble::Refused(_))));
        }
    }

    #[test]
    fn a_card_is_opened_by_another_thread() {
        let mut nothing = connect(Arc::new(|_| false));
        assert!(matches!(nothing(), Ok(None)));
        let why = loop {
            match nothing() {
                Ok(None) => std::thread::yield_now(),
                Ok(Some(card)) => panic!("{}", card.name),
                Err(why) => break why,
            }
        };
        eprintln!("{why}");
        // Nobody waits for this one.
        let mut first = connect(Arc::new(|_| true));
        assert!(matches!(first(), Ok(None)));
        drop(first);
        // And this one never comes back.
        let stuck = std::thread::spawn(|| {
            loop {
                std::thread::park();
            }
        });
        leave(stuck, Duration::from_millis(20));
    }

    /// The card was lost by this with the driver of NVIDIA: see `Shared::queue`.
    #[test]
    fn one_thread_makes_kernels_while_another_starts_them() {
        let shader = double();
        for i in 0..Found::all().map_or(0, |cards| cards.len()) {
            let open = move || Vulkan::new(open(&Found::all().unwrap()[i]).unwrap());
            let maker = std::thread::spawn(move || {
                let mut card = open();
                for by in 0..200 {
                    let other = DOUBLE.replace("* 2u", &format!("* {by}u"));
                    let spirv = mosaic_spirv::kernel(&other).unwrap().into();
                    card.program(&Shader { spirv, ..double() }).unwrap();
                }
            });
            let mut card = open();
            let program = card.program(&shader).unwrap();
            let both = lists(&mut card, &[1; 64]);
            while !maker.is_finished() {
                let ticket = start(&mut card, &shader, program, both, [0, 64, 0]).unwrap();
                assert_eq!(wait(&mut card, ticket).stopped, None);
            }
            maker.join().unwrap();
        }
    }
}
