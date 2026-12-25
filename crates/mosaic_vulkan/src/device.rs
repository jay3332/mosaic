//! A way to use a card: its commands, and what has to wait for them.

use std::collections::VecDeque;
use std::ffi::c_char;
use std::ptr::null;
use std::time::{Duration, Instant};

use crate::card::{FLOAT_CONTROLS, Instance};
use crate::memory::Memory;
use crate::{Buffer, Card, Error, Place, vk};

#[cfg(test)]
mod tests;

/// How long a thread that waits asks again and again before it sleeps. Waking it up takes 20 to 35 µs, in which a card does a small piece of work and
/// says so (12 µs with the driver of NVIDIA).
const AWAKE: Duration = Duration::from_micros(100);

/// Commands that are started together.
struct Batch {
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    /// Says when they are done.
    fence: vk::Fence,
}

/// A way to use a card, with one queue, in which everything starts in order.
///
/// It can go to another thread, but only one can use it at a time. When it goes away, it waits for what was started. Things that others made with
/// [`vk`](Self::vk) have to be destroyed before, after [`finish`](Self::finish).
pub struct Device {
    /// The functions of Vulkan for it.
    pub vk: vk::OfDevice,
    /// What Vulkan calls it.
    pub handle: vk::Device,
    /// The card.
    pub card: Card,
    queue: vk::Queue,
    family: u32,
    memory: Memory,
    /// What is collected for the next submission.
    open: Option<Batch>,
    /// What was submitted and isn't known to be done, in order. The last one has the number `submitted`.
    running: VecDeque<Batch>,
    submitted: u64,
    /// When somebody asked for the oldest of these for the first time.
    asked: Option<Instant>,
    /// How long it may take. After that the card counts as lost, because some drivers never say so.
    patience: Duration,
    /// For later submissions.
    idle: Vec<Batch>,
    /// Buffers that go away when the submission with this number is done, in order.
    freed: VecDeque<(u64, Buffer)>,
    lost: Option<String>,
}

// SAFETY: nothing in it belongs to a thread. The addresses are those of mapped memory, which only this device has.
unsafe impl Send for Device {}

impl Device {
    /// Opens a card with a queue of a kind that [`Card::queue`] has found.
    ///
    /// # Errors
    /// If the driver doesn't want to.
    pub fn open(card: &Card, queue: u32) -> Result<Self, Error> {
        let instance = Instance::get().map_err(Error::Refused)?;
        let priority = 1.0;
        let queues = vk::DeviceQueueCreateInfo {
            queue_family_index: queue,
            queue_count: 1,
            p_queue_priorities: &raw const priority,
            ..Default::default()
        };
        let mut extensions: Vec<*const c_char> = Vec::new();
        if card.version < (1, 2) && card.has(FLOAT_CONTROLS) {
            extensions.push(FLOAT_CONTROLS.as_ptr());
        }
        // Every card has this. Shaders can't reach what isn't theirs then, also those that come from programs.
        let features = vk::PhysicalDeviceFeatures {
            robust_buffer_access: 1,
            ..Default::default()
        };
        let info = vk::DeviceCreateInfo {
            queue_create_info_count: 1,
            p_queue_create_infos: &raw const queues,
            enabled_extension_count: extensions.len() as u32,
            pp_enabled_extension_names: extensions.as_ptr(),
            p_enabled_features: &raw const features,
            ..Default::default()
        };
        let mut handle = vk::Device::NULL;
        let of = &instance.vk;
        // SAFETY: the card belongs to the instance, and everything that the structures point to lives until the call returns.
        Error::check(unsafe {
            (of.vkCreateDevice)(card.handle, &raw const info, null(), &raw mut handle)
        })?;
        // SAFETY: the functions are only used as long as there is this device.
        let vk = unsafe {
            vk::OfDevice::load(&mut |name| (of.vkGetDeviceProcAddr)(handle, name.as_ptr()))
        };
        // Such a driver doesn't even have the function that would destroy the device.
        let vk = vk.map_err(Error::Refused)?;
        let mut first = vk::Queue::NULL;
        // SAFETY: the device was made with this queue.
        unsafe { (vk.vkGetDeviceQueue)(handle, queue, 0, &raw mut first) };
        Ok(Self {
            vk,
            handle,
            memory: Memory::new(card.memory, card.most_memory),
            card: card.clone(),
            queue: first,
            family: queue,
            open: None,
            running: VecDeque::new(),
            submitted: 0,
            asked: None,
            patience: Duration::from_secs(10),
            idle: Vec::new(),
            freed: VecDeque::new(),
            lost: None,
        })
    }

    /// Whether everything still works.
    fn check(&self) -> Result<(), Error> {
        match &self.lost {
            Some(why) => Err(Error::Lost(why.clone())),
            None => Ok(()),
        }
    }

    /// Notes when an error means that nothing works any more.
    fn note<T>(&mut self, result: Result<T, Error>) -> Result<T, Error> {
        if let Err(Error::Lost(why)) = &result {
            self.lost = Some(why.clone());
        }
        result
    }

    /// Makes a buffer with so many bytes. What is in it at first can be anything.
    ///
    /// # Errors
    /// If there is no memory for it.
    pub fn buffer(&mut self, size: usize, place: Place) -> Result<Buffer, Error> {
        self.check()?;
        let made = self.memory.buffer(&self.vk, self.handle, size, place);
        self.note(made)
    }

    /// Gives a buffer back when everything is done that was submitted or collected with it.
    pub fn free(&mut self, buffer: Buffer) {
        let last = self.submitted + u64::from(self.open.is_some());
        self.freed.push_back((last, buffer));
        self.clean();
    }

    /// The number of the last submission that is known to be done.
    fn done(&self) -> u64 {
        self.submitted - self.running.len() as u64
    }

    /// Destroys what nobody uses any more.
    fn clean(&mut self) {
        let done = self.done();
        while self.lost.is_none()
            && self.freed.front().is_some_and(|(last, _)| *last <= done)
            && let Some((_, buffer)) = self.freed.pop_front()
        {
            self.memory.free(&self.vk, self.handle, buffer);
        }
    }

    /// The commands that are being collected. [`submit`](Self::submit) starts them.
    ///
    /// # Errors
    /// If the card is lost, or has no memory for them.
    pub fn commands(&mut self) -> Result<vk::CommandBuffer, Error> {
        self.check()?;
        if let Some(batch) = &self.open {
            return Ok(batch.commands);
        }
        self.look()?;
        let batch = match self.idle.pop() {
            Some(batch) => batch,
            None => {
                let made = self.batch();
                self.note(made)?
            }
        };
        let info = vk::CommandBufferBeginInfo {
            flags: vk::COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
            ..Default::default()
        };
        // SAFETY: the card is done with these commands.
        let begun = unsafe {
            Error::check((self.vk.vkResetCommandPool)(self.handle, batch.pool, 0)).and_then(|_| {
                Error::check((self.vk.vkBeginCommandBuffer)(
                    batch.commands,
                    &raw const info,
                ))
            })
        };
        let commands = batch.commands;
        match self.note(begun) {
            Ok(_) => self.open = Some(batch),
            Err(error) => {
                self.idle.push(batch);
                return Err(error);
            }
        }
        Ok(commands)
    }

    fn batch(&self) -> Result<Batch, Error> {
        let (vk, device) = (&self.vk, self.handle);
        let mut batch = Batch {
            pool: vk::CommandPool::NULL,
            commands: vk::CommandBuffer::NULL,
            fence: vk::Fence::NULL,
        };
        let pool = vk::CommandPoolCreateInfo {
            queue_family_index: self.family,
            ..Default::default()
        };
        let fence = vk::FenceCreateInfo::default();
        // SAFETY: there is room for one of each, and what was made is destroyed if something else isn't.
        unsafe {
            let made = Error::check((vk.vkCreateCommandPool)(
                device,
                &raw const pool,
                null(),
                &raw mut batch.pool,
            ))
            .and_then(|_| {
                let commands = vk::CommandBufferAllocateInfo {
                    command_pool: batch.pool,
                    command_buffer_count: 1,
                    ..Default::default()
                };
                let commands = &raw const commands;
                Error::check((vk.vkAllocateCommandBuffers)(
                    device,
                    commands,
                    &raw mut batch.commands,
                ))
            })
            .and_then(|_| {
                let made = &raw mut batch.fence;
                Error::check((vk.vkCreateFence)(device, &raw const fence, null(), made))
            });
            match made {
                Ok(_) => Ok(batch),
                Err(error) => {
                    self.destroy(&batch);
                    Err(error)
                }
            }
        }
    }

    /// Destroys a batch, of which parts may be missing.
    ///
    /// # Safety
    /// The card must be done with it.
    unsafe fn destroy(&self, batch: &Batch) {
        // SAFETY: the caller promises that nothing uses them. Commands go with their pool, and nothing happens where something is missing.
        unsafe {
            (self.vk.vkDestroyFence)(self.handle, batch.fence, null());
            (self.vk.vkDestroyCommandPool)(self.handle, batch.pool, null());
        }
    }

    /// Starts what was collected after everything before it, and returns its number for [`is_done`](Self::is_done) and [`wait`](Self::wait).
    ///
    /// # Errors
    /// If the card is lost. It also counts as lost if this fails for another reason, because what was collected is gone.
    pub fn submit(&mut self) -> Result<u64, Error> {
        let commands = self.commands()?;
        let Some(batch) = self.open.take() else {
            return Err(Error::Refused("there are no commands".into()));
        };
        let info = vk::SubmitInfo {
            command_buffer_count: 1,
            p_command_buffers: &raw const commands,
            ..Default::default()
        };
        // SAFETY: the card is done with this fence, and everything that the structure points to lives until the call returns.
        let started = unsafe {
            Error::check((self.vk.vkEndCommandBuffer)(commands))
                .and_then(|_| {
                    let fence = &raw const batch.fence;
                    Error::check((self.vk.vkResetFences)(self.handle, 1, fence))
                })
                .and_then(|_| {
                    let info = &raw const info;
                    Error::check((self.vk.vkQueueSubmit)(self.queue, 1, info, batch.fence))
                })
        };
        self.running.push_back(batch);
        self.submitted += 1;
        if let Err(Error::Lost(why) | Error::Refused(why)) = started {
            return self.note(Err(Error::Lost(why)));
        }
        Ok(self.submitted)
    }

    /// Whether the submission with this number is done.
    ///
    /// # Errors
    /// If the card is lost.
    pub fn is_done(&mut self, number: u64) -> Result<bool, Error> {
        if self.done() < number {
            self.look()?;
        }
        Ok(self.done() >= number)
    }

    /// Waits until the submission with this number is done.
    ///
    /// # Errors
    /// If the card is lost, also if it is only suspected of that because something takes ten seconds.
    pub fn wait(&mut self, number: u64) -> Result<(), Error> {
        let start = Instant::now();
        while self.done() < number.min(self.submitted) {
            self.check()?;
            if start.elapsed() < AWAKE {
                self.ask(Duration::ZERO)?;
            } else if !self.ask(self.patience)? {
                return self.silent();
            }
        }
        self.clean();
        Ok(())
    }

    /// Looks which submissions are done.
    fn look(&mut self) -> Result<(), Error> {
        self.check()?;
        while self.ask(Duration::ZERO)? {}
        self.clean();
        if self.running.is_empty() {
            return Ok(());
        }
        let asked = self.asked.get_or_insert_with(Instant::now);
        if asked.elapsed() > self.patience {
            return self.silent();
        }
        Ok(())
    }

    /// Whether the oldest submission is done, after waiting so long for it. No if there is none.
    fn ask(&mut self, wait: Duration) -> Result<bool, Error> {
        let Some(batch) = self.running.front() else {
            return Ok(false);
        };
        let fence = &raw const batch.fence;
        // SAFETY: the fence belongs to something that was submitted.
        let result =
            unsafe { (self.vk.vkWaitForFences)(self.handle, 1, fence, 1, wait.as_nanos() as u64) };
        if self.note(Error::check(result))? == vk::TIMEOUT {
            return Ok(false);
        }
        self.idle.extend(self.running.pop_front());
        self.asked = None;
        Ok(true)
    }

    /// Gives up a card that says nothing.
    fn silent(&mut self) -> Result<(), Error> {
        let why = "the graphics card doesn't answer any more";
        self.note(Err(Error::Lost(why.into())))
    }

    /// Waits for everything, and says whether what was made with this device can be destroyed now. If the card is lost, nobody knows what it still
    /// uses, and everything stays until the program ends.
    pub fn finish(&mut self) -> bool {
        self.wait(self.submitted).is_ok()
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        if self.finish() {
            let batches = std::mem::take(&mut self.idle);
            // SAFETY: the card is done with everything, and what was only collected never starts.
            unsafe {
                for batch in batches.iter().chain(&self.open) {
                    self.destroy(batch);
                }
                for (_, buffer) in std::mem::take(&mut self.freed) {
                    self.memory.free(&self.vk, self.handle, buffer);
                }
                self.memory.clear(&self.vk, self.handle);
                (self.vk.vkDestroyDevice)(self.handle, null());
            }
        }
        #[cfg(feature = "check")]
        crate::check::assert_silent();
    }
}
