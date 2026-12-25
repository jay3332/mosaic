//! Vulkan from 1.1 on, which needs no window and no context of others.
//!
//! Every piece of work is a submission of its own: what was written before, the kernel, and copies of what the processor wants to know about it.

use std::ptr::null;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread::JoinHandle;

use mosaic_vulkan::{Buffer as Memory, Card as Found, Device, Error, Place, vk};

use crate::card::{Answer, Buffer, Card, Program, Run, Slots, Ticket, Trouble};
use crate::{Shader, clock};

/// How many items start together: what the shaders say.
const GROUP: usize = 64;
/// How many buffers a kernel can have at most, with its results and the item that stopped. `mosaic_shader` makes none with more than eight.
const MOST_BUFFERS: usize = 16;

/// The memory that a piece of work shares with the processor, in bytes. First there are the numbers for all items.
const SHARED: usize = 512;
/// When it began and ended, with 64 bits each.
const TIMES: usize = 256;
/// The least position of an item that stopped.
const LEAST: usize = TIMES + 16;
/// Why it did.
const REASON: usize = LEAST + 4;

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

struct List {
    memory: Memory,
    /// Whether there was no memory for bringing its content.
    is_missing: bool,
}

/// What a kernel needs besides its lists while it runs.
struct Slot {
    shared: Memory,
    /// The least position of an item that stopped, where atomic operations are fast.
    least: Memory,
    /// For the set of its buffers.
    pool: vk::DescriptorPool,
    /// For the times when it begins and ends. Null if the card has no clock.
    times: vk::QueryPool,
}

/// Something that was started.
struct Work {
    /// Its submission.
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
    Read(Memory),
}

/// A graphics card.
pub(crate) struct Vulkan {
    device: Device,
    name: String,
    latency: f64,
    /// Which bits of its times count. None if it has no clock for kernels.
    clock: u64,
    kernels: Slots<Kernel>,
    lists: Slots<List>,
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
unsafe fn words(memory: &Memory, at: usize, count: usize) -> Vec<u32> {
    // SAFETY: the caller promises that nobody writes, and any bytes are a word.
    let (before, words, _) = unsafe { memory.bytes()[at..at + count * 4].align_to::<u32>() };
    assert!(before.is_empty(), "memory begins at a multiple of 4 bytes");
    words.to_vec()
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

/// A list whose content is there.
fn list(lists: &mut Slots<List>, buffer: Buffer) -> Result<&Memory, Trouble> {
    match lists.get(buffer.0) {
        None => Err(gone("a list")),
        // Whoever has sent it doesn't know that it isn't there.
        Some(list) if list.is_missing => Err(Trouble::Lost(
            "the graphics card had no memory for a list".into(),
        )),
        Some(list) => Ok(&list.memory),
    }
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

impl Vulkan {
    /// Opens the first card that may be used.
    pub fn new(may_use: &Choice) -> Result<Self, String> {
        let mut others = Vec::new();
        for card in Found::all()? {
            let queue = card.queue(vk::QUEUE_COMPUTE_BIT);
            if let Some(queue) = queue.filter(|_| may_use(&card)) {
                return Self::open(&card, queue).map_err(|error| error.to_string());
            }
            others.push(card.name);
        }
        Err(match &others[..] {
            [] => "there is no graphics card for Vulkan 1.1".into(),
            _ => format!("kernels don't run on {}", others.join(" and ")),
        })
    }

    fn open(card: &Found, queue: u32) -> Result<Self, Error> {
        let (major, minor) = card.version;
        let mut all = Self {
            device: Device::open(card, queue)?,
            name: format!("{}, Vulkan {major}.{minor}", card.name),
            latency: f64::INFINITY,
            clock: match card.queues[queue as usize].timestamp_valid_bits {
                0 => 0,
                bits => u64::MAX >> 64u32.saturating_sub(bits),
            },
            kernels: Slots::default(),
            lists: Slots::default(),
            work: Slots::default(),
            spare: Vec::new(),
            forgotten: Vec::new(),
        };
        for _ in 0..4 {
            let before = clock();
            let number = all.device.submit()?;
            all.device.wait(number)?;
            all.latency = all.latency.min(clock() - before);
        }
        Ok(all)
    }

    /// How many buffers the card takes for one kernel.
    fn most_buffers(&self) -> usize {
        let limits = &self.device.card.limits;
        let most = limits
            .max_per_stage_descriptor_storage_buffers
            .min(limits.max_descriptor_set_storage_buffers);
        MOST_BUFFERS.min(most as usize)
    }

    /// Whether the card promises about numbers with a point what the shader asks for. The numbers are from the specification of SPIR-V.
    fn promises(&self, spirv: &[u32]) -> bool {
        let floats = &self.device.card.floats;
        // Behind five words about the module, these are the first instructions.
        let (first, _) = spirv.get(5..).unwrap_or_default().as_chunks();
        let first = first.iter().take_while(|[start, _]| *start == CAPABILITY);
        let mut abilities = first.map(|[_, ability]| *ability);
        abilities.all(|ability| match ability {
            4466 => floats.shader_signed_zero_inf_nan_preserve_float32 != 0,
            4467 => floats.shader_rounding_mode_rte_float32 != 0,
            _ => true,
        })
    }

    /// Makes all parts of a kernel. If one doesn't work, those before it are there.
    fn make(
        &self,
        shader: &Shader,
        module: &mut vk::ShaderModule,
        kernel: &mut Kernel,
    ) -> Result<(), Error> {
        let (vk, device) = (&self.device.vk, self.device.handle);
        let code = vk::ShaderModuleCreateInfo {
            code_size: size_of_val(&*shader.spirv),
            p_code: shader.spirv.as_ptr(),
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
        let shared = self.device.buffer(SHARED, Place::FromCard)?;
        let least = match self.device.buffer(4, Place::Card) {
            Ok(least) => least,
            Err(error) => {
                self.device.free(shared);
                return Err(error);
            }
        };
        let mut slot = Slot {
            shared,
            least,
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
            if self.clock != 0 {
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
        self.device.free(slot.least);
    }

    /// Starts a kernel with a slot that nothing uses.
    fn start(&mut self, run: &Run, slot: &mut Slot) -> Result<u64, Trouble> {
        let kernel = self.kernels.get(run.program.0);
        let kernel = kernel.ok_or_else(|| gone("a kernel"))?;
        let numbers = bytes(run.numbers);
        if numbers.len() > TIMES {
            return Err(Trouble::Refused("a kernel has too many numbers".into()));
        }
        // SAFETY: nothing uses the slot.
        let shared = unsafe { slot.shared.bytes_mut() };
        shared[..numbers.len()].copy_from_slice(numbers);
        let part = |memory: &Memory, range| vk::DescriptorBufferInfo {
            buffer: memory.handle,
            offset: 0,
            range,
        };
        let mut buffers = vec![
            part(&slot.shared, numbers.len() as u64),
            part(&slot.least, vk::WHOLE_SIZE),
        ];
        for buffer in std::iter::once(&run.out).chain(run.lists) {
            buffers.push(part(list(&mut self.lists, *buffer)?, vk::WHOLE_SIZE));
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
            (vk.vkCmdFillBuffer)(commands, slot.least.handle, 0, 4, u32::MAX);
            let access = vk::ACCESS_SHADER_READ_BIT | vk::ACCESS_SHADER_WRITE_BIT;
            wait_for_writes(&self.device, commands, kernels, access);
            let compute = vk::PIPELINE_BIND_POINT_COMPUTE;
            (vk.vkCmdBindPipeline)(commands, compute, kernel.pipeline);
            let (bind, set) = (vk.vkCmdBindDescriptorSets, &raw const set);
            bind(commands, compute, kernel.layout, 0, 1, set, 0, null());
            if self.clock != 0 {
                (vk.vkCmdResetQueryPool)(commands, slot.times, 0, 2);
                (vk.vkCmdWriteTimestamp)(commands, kernels, slot.times, 0);
            }
            (vk.vkCmdDispatch)(commands, run.count().div_ceil(GROUP) as u32, 1, 1);
            let copies = vk::PIPELINE_STAGE_TRANSFER_BIT;
            if self.clock != 0 {
                (vk.vkCmdWriteTimestamp)(commands, kernels, slot.times, 1);
                let (get, to) = (vk.vkCmdCopyQueryPoolResults, slot.shared.handle);
                let how = vk::QUERY_RESULT_64_BIT | vk::QUERY_RESULT_WAIT_BIT;
                get(commands, slot.times, 0, 2, to, TIMES as u64, 8, how);
            }
            wait_for_writes(&self.device, commands, copies, vk::ACCESS_TRANSFER_READ_BIT);
        }
        let to = (&slot.shared, LEAST);
        copy(&self.device, commands, (&slot.least, 0), to, 4);
        let (stage, access) = (vk::PIPELINE_STAGE_HOST_BIT, vk::ACCESS_HOST_READ_BIT);
        wait_for_writes(&self.device, commands, stage, access);
        Ok(self.device.submit()?)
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
        if shader.lists.len() + 2 > self.most_buffers() {
            return Err(Trouble::Refused(
                "a kernel has too many lists for the graphics card".into(),
            ));
        }
        if !self.promises(&shader.spirv) {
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
        if size > self.device.card.limits.max_storage_buffer_range as usize {
            return Err(Trouble::Refused(
                "a list is too long for the graphics card".into(),
            ));
        }
        let list = List {
            memory: self.device.buffer(size, Place::Card)?,
            is_missing: false,
        };
        Ok(Buffer(self.lists.add(list)))
    }

    fn write(&mut self, buffer: Buffer, words: &[u32]) {
        let Some(list) = self.lists.get(buffer.0) else {
            return;
        };
        let bytes = bytes(words);
        let bytes = &bytes[..bytes.len().min(list.memory.size)];
        if list.memory.is_mapped() {
            // SAFETY: a buffer is only filled before anything uses it.
            let memory = unsafe { list.memory.bytes_mut() };
            memory[..bytes.len()].copy_from_slice(bytes);
            return;
        }
        let sent = self.device.buffer(bytes.len(), Place::ToCard);
        let sent = sent.and_then(|mut from| {
            // SAFETY: the card doesn't know it yet.
            unsafe { from.bytes_mut() }.copy_from_slice(bytes);
            let commands = self.device.commands();
            if let Ok(commands) = commands
                && !bytes.is_empty()
            {
                let to = (&list.memory, 0);
                copy(&self.device, commands, (&from, 0), to, bytes.len());
            }
            self.device.free(from);
            commands
        });
        list.is_missing = sent.is_err();
    }

    fn free(&mut self, buffer: Buffer) {
        if let Some(list) = self.lists.take(buffer.0) {
            self.device.free(list.memory);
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
        let list = list(&mut self.lists, buffer)?;
        let to = self.device.buffer(list.size, Place::FromCard)?;
        match fetch(&mut self.device, (list, 0), (&to, 0), list.size) {
            Ok(number) => {
                let what = What::Read(to);
                Ok(Ticket(self.work.add(Work { number, what })))
            }
            Err(trouble) => {
                self.device.free(to);
                Err(trouble)
            }
        }
    }

    fn answer(&mut self, ticket: Ticket, wait: bool) -> Result<Option<Answer>, Trouble> {
        loop {
            let work = self.work.get(ticket.0).ok_or_else(|| gone("some work"))?;
            if wait {
                self.device.wait(work.number)?;
            } else if !self.device.is_done(work.number)? {
                return Ok(None);
            }
            let What::Run {
                slot,
                out,
                words: size,
                stopped: stopped @ None,
            } = &mut work.what
            else {
                break;
            };
            // SAFETY: the card is done with it.
            let at = unsafe { words(&slot.shared, LEAST, 1) }[0] as usize;
            if at == u32::MAX as usize {
                break;
            }
            // The first word of its result says why.
            let from = (list(&mut self.lists, *out)?, at * *size * 4);
            work.number = fetch(&mut self.device, from, (&slot.shared, REASON), 4)?;
            *stopped = Some(at);
        }
        let work = self.work.take(ticket.0).ok_or_else(|| gone("some work"))?;
        // SAFETY: the card is done with all of this.
        unsafe {
            match work.what {
                What::Run { slot, stopped, .. } => {
                    let shared = &slot.shared;
                    let answer = Answer {
                        stopped,
                        words: words(shared, REASON, usize::from(stopped.is_some())),
                        time: self.time(&words(shared, TIMES, 4)),
                    };
                    self.spare.push(slot);
                    Ok(Some(answer))
                }
                What::Read(memory) => {
                    let words = words(&memory, 0, memory.size / 4);
                    self.device.free(memory);
                    Ok(Some(Answer {
                        words,
                        ..Answer::default()
                    }))
                }
            }
        }
    }

    fn forget(&mut self, ticket: Ticket) {
        if let Some(work) = self.work.take(ticket.0) {
            match work.what {
                What::Run { slot, .. } => self.forgotten.push((work.number, slot)),
                What::Read(memory) => self.device.free(memory),
            }
        }
    }
}

impl Vulkan {
    /// Nanoseconds between two times of the card, of which each has two words.
    fn time(&self, words: &[u32]) -> Option<f64> {
        let ticks = |i: usize| u64::from(words[i]) | u64::from(words[i + 1]) << 32;
        let time = ticks(2).wrapping_sub(ticks(0)) & self.clock;
        let period = f64::from(self.device.card.limits.timestamp_period);
        (self.clock != 0).then_some(time as f64 * period)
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
                What::Read(memory) => self.device.free(memory),
            }
        }
        for slot in slots {
            self.destroy_slot(slot);
        }
        for list in std::mem::take(&mut self.lists).into_iter() {
            self.device.free(list.memory);
        }
    }
}

/// A card that is being opened on another thread, because that takes more than a tenth of a second.
struct Opening {
    result: Receiver<Result<Vulkan, String>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Opening {
    fn drop(&mut self) {
        // Drivers don't like it if the program ends while they work.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Opens the first card that may be used when this is called for the first time, and gives it when it is ready.
pub(crate) fn connect(may_use: Choice) -> impl FnMut() -> Result<Option<Vulkan>, String> {
    let mut opening: Option<Opening> = None;
    move || {
        let Some(open) = &opening else {
            let (sender, result) = channel();
            let choice = may_use.clone();
            let thread = std::thread::Builder::new().name("kernels".into());
            let thread = thread.spawn(move || {
                // Nobody waits for it if the program doesn't compute any more.
                let _ = sender.send(Vulkan::new(&choice));
            });
            let Ok(thread) = thread else {
                return Vulkan::new(&may_use).map(Some);
            };
            opening = Some(Opening {
                result,
                thread: Some(thread),
            });
            return Ok(None);
        };
        let result = match open.result.try_recv() {
            Err(TryRecvError::Empty) => return Ok(None),
            Err(TryRecvError::Disconnected) => Err("the graphics card can't be opened".into()),
            Ok(result) => result.map(Some),
        };
        opening = None;
        result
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
            let queue = card.queue(vk::QUEUE_COMPUTE_BIT).unwrap();
            let card = Vulkan::open(card, queue).unwrap();
            eprintln!("{}: {:.1} µs there and back", card.name, card.latency / 1e3);
            card
        };
        cards.iter().map(open).collect()
    }

    /// A list with these numbers, and one for the results.
    fn lists(card: &mut Vulkan, numbers: &[u32]) -> (Buffer, Buffer) {
        let list = card.buffer(1, numbers.len()).unwrap();
        card.write(list, numbers);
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
                assert!((100.0..1e8).contains(&time), "{time}");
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
            card.device.card.limits.max_descriptor_set_storage_buffers = 2;
            refused(card.program(&shader), "too many lists");
            card.device.card.limits.max_descriptor_set_storage_buffers = 3;
            card.device.card.floats.shader_rounding_mode_rte_float32 = 0;
            refused(card.program(&floats), "round");
            card.device.card.floats.shader_rounding_mode_rte_float32 = 1;
            card.device
                .card
                .floats
                .shader_signed_zero_inf_nan_preserve_float32 = 0;
            refused(card.program(&floats), "round");
            card.device.card.limits.max_storage_buffer_range = 4000;
            assert!(matches!(card.buffer(1, 1001), Err(Trouble::Refused(_))));
            // Without a clock, and everything else goes on.
            card.clock = 0;
            let program = card.program(&shader).unwrap();
            let both = lists(&mut card, &[3; 1000]);
            let ticket = start(&mut card, &shader, program, both, [0, 1000, 0]).unwrap();
            assert_eq!(wait(&mut card, ticket).time, None);
            let read = card.read(both.1).unwrap();
            assert_eq!(wait(&mut card, read).words, [6; 1000]);
            // What couldn't be sent must not be used, so everything is made again.
            card.lists.get(both.0.0).unwrap().is_missing = true;
            let started = start(&mut card, &shader, program, both, [0, 1000, 0]);
            assert!(matches!(started, Err(Trouble::Lost(_))));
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
    }
}
