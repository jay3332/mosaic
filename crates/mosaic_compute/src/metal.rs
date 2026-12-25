//! Metal, for macOS and iOS.
//!
//! All memory is seen by both processors, so bringing something back only means to wait for it. Each piece of work is a command buffer of its
//! own, and Metal itself takes care that one that reads something runs after the one that writes it.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBuffer, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandEncoder, MTLCommandQueue,
    MTLCompileOptions, MTLComputeCommandEncoder, MTLComputePipelineState,
    MTLCreateSystemDefaultDevice, MTLDevice, MTLLibrary, MTLResourceOptions, MTLSize,
};

use crate::card::{Answer, Buffer, Card, Program, Run, Slots, Ticket, Trouble};
use crate::{Shader, clock};

// `MTLCreateSystemDefaultDevice` needs it.
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {}

type Object<T> = Retained<ProtocolObject<T>>;

/// How many items start together. Kernels leave out those that are too many.
const GROUP: usize = 64;

struct Memory {
    buffer: Object<dyn MTLBuffer>,
    /// In words.
    size: usize,
    /// The last commands that write to it.
    written: Option<Object<dyn MTLCommandBuffer>>,
}

enum Work {
    /// Items that are computed, and where the least one that stopped is.
    Run {
        commands: Object<dyn MTLCommandBuffer>,
        least: Object<dyn MTLBuffer>,
        out: Object<dyn MTLBuffer>,
        words: usize,
    },
    /// Something that is read as soon as it is written.
    Read(Buffer),
}

/// A graphics card.
pub(crate) struct Metal {
    device: Object<dyn MTLDevice>,
    queue: Object<dyn MTLCommandQueue>,
    name: String,
    latency: f64,
    programs: Slots<Object<dyn MTLComputePipelineState>>,
    buffers: Slots<Memory>,
    work: Slots<Work>,
    /// Room for positions of items that stopped, which nothing uses now.
    spare: Vec<Object<dyn MTLBuffer>>,
}

fn gone(what: &str) -> Trouble {
    Trouble::Refused(format!("{what} isn't on the graphics card"))
}

/// Whether commands are done.
fn is_done(commands: &ProtocolObject<dyn MTLCommandBuffer>, wait: bool) -> Result<bool, Trouble> {
    if wait {
        // SAFETY: they were committed.
        unsafe { commands.waitUntilCompleted() };
    }
    match commands.status() {
        MTLCommandBufferStatus::Completed => Ok(true),
        MTLCommandBufferStatus::Error => {
            // It took too long, there is no memory, the program is in the background, or the card was taken away. Whatever it is, what should have
            // been written isn't there.
            // SAFETY: a plain query.
            let error = unsafe { commands.error() };
            let text = error.map(|e| e.localizedDescription().to_string());
            Err(Trouble::Lost(text.unwrap_or_default()))
        }
        _ => Ok(false),
    }
}

impl Metal {
    /// Connects to the graphics card that the system prefers.
    pub fn new() -> Result<Self, String> {
        // SAFETY: gives a new reference or nothing.
        let device = unsafe { Retained::from_raw(MTLCreateSystemDefaultDevice()) }
            .ok_or("there is no graphics card")?;
        let queue = device
            .newCommandQueue()
            .ok_or("the graphics card takes no commands")?;
        let name = autoreleasepool(|_| device.name().to_string());
        let mut metal = Self {
            device,
            queue,
            name,
            latency: 0.0,
            programs: Slots::default(),
            buffers: Slots::default(),
            work: Slots::default(),
            spare: Vec::new(),
        };
        metal.measure().ok_or("the graphics card does nothing")?;
        Ok(metal)
    }

    /// Measures how long commands take that do nothing. The first ones take longer.
    fn measure(&mut self) -> Option<()> {
        self.latency = f64::INFINITY;
        for _ in 0..4 {
            let before = clock();
            autoreleasepool(|_| {
                let commands = self.queue.commandBuffer()?;
                commands.commit();
                is_done(&commands, true).ok()
            })?;
            self.latency = self.latency.min(clock() - before);
        }
        Some(())
    }

    fn memory(&self, words: usize) -> Result<Object<dyn MTLBuffer>, Trouble> {
        let size = words.max(1) * 4;
        let most = self.device.maxBufferLength();
        // Positions in shaders have 32 bits.
        if size > most || words > u32::MAX as usize {
            return Err(Trouble::Refused(
                "a list is too long for the graphics card".into(),
            ));
        }
        self.device
            .newBufferWithLength_options(size, MTLResourceOptions::MTLResourceStorageModeShared)
            .ok_or_else(|| Trouble::Refused("the graphics card has no more memory".into()))
    }

    fn try_run(&mut self, run: &Run) -> Result<Ticket, Trouble> {
        let least = match self.spare.pop() {
            Some(buffer) => buffer,
            None => self.memory(1)?,
        };
        // SAFETY: the buffer has a word, and no commands use it now.
        unsafe { least.contents().cast::<u32>().write(u32::MAX) };
        let none = || Trouble::Lost("the graphics card takes no commands".into());
        let commands = self.queue.commandBuffer().ok_or_else(none)?;
        let encoder = commands.computeCommandEncoder().ok_or_else(none)?;
        let pipeline = self.programs.get(run.program.0);
        encoder.setComputePipelineState(pipeline.ok_or_else(|| gone("a kernel"))?);
        // SAFETY: as many bytes as the slice has are copied.
        unsafe {
            encoder.setBytes_length_atIndex(
                NonNull::from(run.numbers).cast::<c_void>(),
                size_of_val(run.numbers),
                0,
            );
        }
        let memory = self.buffers.get(run.out.0).ok_or_else(|| gone("a list"))?;
        memory.written = Some(commands.clone());
        let out = memory.buffer.clone();
        // SAFETY: the kernel has these buffers. It only touches items that the caller says are there.
        unsafe {
            encoder.setBuffer_offset_atIndex(Some(&least), 0, 1);
            encoder.setBuffer_offset_atIndex(Some(&out), 0, 2);
            for (i, list) in run.lists.iter().enumerate() {
                let memory = self.buffers.get(list.0).ok_or_else(|| gone("a list"))?;
                encoder.setBuffer_offset_atIndex(Some(&memory.buffer), 0, 3 + i);
            }
        }
        let line = |width| MTLSize {
            width,
            height: 1,
            depth: 1,
        };
        encoder.dispatchThreadgroups_threadsPerThreadgroup(
            line(run.count().div_ceil(GROUP)),
            line(GROUP),
        );
        encoder.endEncoding();
        commands.commit();
        Ok(Ticket(self.work.add(Work::Run {
            commands,
            least,
            out,
            words: run.shader.result,
        })))
    }
}

impl Card for Metal {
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
        autoreleasepool(|_| {
            let options = MTLCompileOptions::new();
            // The option that replaces it is newer than the oldest systems that programs run on.
            #[allow(deprecated)]
            options.setFastMathEnabled(false);
            let text = NSString::from_str(&shader.metal);
            let refused = |e: Retained<objc2_foundation::NSError>| {
                Trouble::Refused(e.localizedDescription().to_string())
            };
            let library = self
                .device
                .newLibraryWithSource_options_error(&text, Some(&options))
                .map_err(refused)?;
            let function = library
                .newFunctionWithName(&NSString::from_str("mo_main"))
                .ok_or_else(|| gone("`mo_main`"))?;
            let pipeline = self
                .device
                .newComputePipelineStateWithFunction_error(&function)
                .map_err(refused)?;
            if pipeline.maxTotalThreadsPerThreadgroup() < GROUP {
                return Err(Trouble::Refused(
                    "a kernel needs too much memory for each item".into(),
                ));
            }
            Ok(Program(self.programs.add(pipeline)))
        })
    }

    fn buffer(&mut self, words: usize, items: usize) -> Result<Buffer, Trouble> {
        let size = words.saturating_mul(items);
        let buffer = self.memory(size)?;
        Ok(Buffer(self.buffers.add(Memory {
            buffer,
            size,
            written: None,
        })))
    }

    fn write(&mut self, buffer: Buffer, words: &[u32]) -> Result<(), Trouble> {
        let memory = self.buffers.get(buffer.0).ok_or_else(|| gone("a list"))?;
        let count = words.len().min(memory.size);
        // SAFETY: the buffer has room for so many words. It is new, so no commands use it.
        unsafe {
            let to = memory.buffer.contents().cast::<u32>().as_ptr();
            to.copy_from_nonoverlapping(words.as_ptr(), count);
        }
        Ok(())
    }

    fn free(&mut self, buffer: Buffer) {
        // Commands keep what they use.
        self.buffers.take(buffer.0);
    }

    fn run(&mut self, run: &Run) -> Result<Ticket, Trouble> {
        autoreleasepool(|_| self.try_run(run))
    }

    fn read(&mut self, buffer: Buffer) -> Result<Ticket, Trouble> {
        Ok(Ticket(self.work.add(Work::Read(buffer))))
    }

    fn answer(&mut self, ticket: Ticket, wait: bool) -> Result<Option<Answer>, Trouble> {
        let Some(work) = self.work.get(ticket.0) else {
            return Err(gone("some work"));
        };
        let commands = match work {
            Work::Run { commands, .. } => Some(commands.clone()),
            Work::Read(buffer) => {
                let memory = self.buffers.get(buffer.0).ok_or_else(|| gone("a list"))?;
                memory.written.clone()
            }
        };
        if let Some(commands) = &commands
            && !autoreleasepool(|_| is_done(commands, wait))?
        {
            return Ok(None);
        }
        let mut answer = Answer::default();
        match self.work.take(ticket.0) {
            Some(Work::Run {
                commands,
                least,
                out,
                words,
            }) => {
                // SAFETY: the commands are done, so nothing writes to these any more. The position is one of an item in the list.
                unsafe {
                    let at = least.contents().cast::<u32>().read() as usize;
                    if at != u32::MAX as usize {
                        answer.stopped = Some(at);
                        let why = out.contents().cast::<u32>().add(at * words).read();
                        answer.words = Rc::new([why]);
                    }
                    let time = commands.GPUEndTime() - commands.GPUStartTime();
                    answer.time = (time > 0.0).then_some(time * 1e9);
                }
                self.spare.push(least);
            }
            Some(Work::Read(buffer)) => {
                let memory = self.buffers.get(buffer.0).ok_or_else(|| gone("a list"))?;
                memory.written = None;
                // SAFETY: the buffer has so many words, and everything that writes to it is done.
                answer.words = unsafe {
                    let from = memory.buffer.contents().cast::<u32>().as_ptr();
                    Rc::from(std::slice::from_raw_parts(from, memory.size))
                };
            }
            None => {}
        }
        Ok(Some(answer))
    }

    fn forget(&mut self, ticket: Ticket) {
        // Its commands may still write where the least position is, so that isn't used again.
        self.work.take(ticket.0);
    }
}
