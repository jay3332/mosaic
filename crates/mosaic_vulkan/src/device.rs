//! A way to use a card: its commands, and what has to wait for them.

use std::collections::VecDeque;
use std::ops::Deref;
use std::ptr::null;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::memory::{Memory, Tenants};
use crate::shared::{Open, Shared};
use crate::{Buffer, Card, Error, Part, Place, vk};

#[cfg(test)]
mod tests;

/// How long a thread that waits asks again and again before it sleeps. Waking it up takes 20 to 35 µs, in which a card does a small piece of work and
/// says so (12 µs with the driver of NVIDIA).
const AWAKE: Duration = Duration::from_micros(100);

/// How much of the time between two questions counts at most. A program that was stopped for a while hasn't waited for the card, and a processor that
/// imitates one was perhaps stopped, too.
const MOST: Duration = Duration::from_secs(1);

/// How long something may take on a card, and on a processor that imitates one. That can need a minute for a large picture.
const PATIENCE: [Duration; 2] = [Duration::from_secs(10), Duration::from_secs(600)];

/// Commands that are started together.
struct Batch {
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    /// Says when they are done.
    fence: vk::Fence,
    #[cfg(feature = "check")]
    clock: crate::check::Clock,
}

/// A way to use a card, with one queue, in which everything starts in order. It has what it shares with the others for this card, too: [`Shared`].
///
/// It can go to another thread, but only one can use it at a time. When it goes away, it waits for what was started. Things that others made with
/// [`vk`](Shared::vk) have to be destroyed before, after [`finish`](Self::finish).
pub struct Device {
    shared: Arc<Shared>,
    memory: Memory,
    /// What is collected for the next submission.
    open: Option<Batch>,
    /// What was submitted and isn't known to be done, in order. The last one has the number `submitted`.
    running: VecDeque<Batch>,
    submitted: u64,
    /// When somebody asked for the oldest of these the last time, and how long all have waited for it.
    asked: Option<Instant>,
    waited: Duration,
    /// How long it may take. After that the card counts as lost, because some drivers never say so.
    patience: Duration,
    /// For later submissions.
    idle: Vec<Batch>,
    /// Buffers that go away when the submission with this number is done, in order.
    freed: VecDeque<(u64, Buffer)>,
}

// SAFETY: nothing in it belongs to a thread. The addresses are those of mapped memory, which only this device has.
unsafe impl Send for Device {}

impl Deref for Device {
    type Target = Shared;

    fn deref(&self) -> &Shared {
        &self.shared
    }
}

impl Device {
    /// Opens a card for painting ([`vk::QUEUE_GRAPHICS_BIT`]) or for kernels ([`vk::QUEUE_COMPUTE_BIT`]), if nobody else in this program has done it.
    ///
    /// # Errors
    /// If the card can't do that, or the driver doesn't want to.
    pub fn open(card: &Card, work: u32) -> Result<Self, Error> {
        static OPEN: Open = [const { Mutex::new(Vec::new()) }; 2];
        Shared::open(&OPEN, card, work).map(Self::new)
    }

    fn new(shared: Arc<Shared>) -> Self {
        let card = &shared.card;
        Self {
            memory: Memory::new(card.memory, card.most_memory),
            shared,
            open: None,
            running: VecDeque::new(),
            submitted: 0,
            asked: None,
            waited: Duration::ZERO,
            patience: PATIENCE[usize::from(card.is_software)],
            idle: Vec::new(),
            freed: VecDeque::new(),
        }
    }

    /// Makes a buffer with so many bytes. What is in it at first can be anything.
    ///
    /// # Errors
    /// If there is no memory for it.
    pub fn buffer(&mut self, size: usize, place: Place) -> Result<Buffer, Error> {
        self.check()?;
        let Shared { vk, handle, .. } = &*self.shared;
        let made = self.memory.buffer(vk, *handle, size, place);
        self.note(made)
    }

    /// Gives a buffer back when everything is done that was submitted or collected with it.
    pub fn free(&mut self, buffer: Buffer) {
        self.freed.push_back((self.last(), buffer));
        self.clean();
    }

    /// Takes memory of the card for an image that needs this. Images aren't there for the processor.
    ///
    /// # Errors
    /// If there is none.
    pub fn memory(&mut self, needs: &vk::MemoryRequirements) -> Result<Part, Error> {
        self.check()?;
        let Shared { vk, handle, .. } = &*self.shared;
        let place = (Place::Card, Tenants::Images);
        let taken = self.memory.take(vk, *handle, needs, place);
        self.note(taken.map(|(part, _)| part))
    }

    /// Gives memory back at once, so what was in it has to be destroyed, and the card done with it.
    pub fn free_memory(&mut self, part: Part) {
        let Shared { vk, handle, .. } = &*self.shared;
        self.memory.give(vk, *handle, part);
    }

    /// Whether there are commands that wait for [`submit`](Self::submit).
    pub fn is_collecting(&self) -> bool {
        self.open.is_some()
    }

    /// The number of the submission that has everything until now, which perhaps only gets it later.
    pub fn last(&self) -> u64 {
        self.submitted + u64::from(self.is_collecting())
    }

    /// The number of the last submission that is known to be done.
    pub fn done(&self) -> u64 {
        self.submitted - self.running.len() as u64
    }

    /// Gives back the memory that is kept for later, although nothing is in it.
    pub fn trim(&mut self) {
        self.clean();
        let Shared { vk, handle, .. } = &*self.shared;
        self.memory.rest(vk, *handle);
    }

    /// Destroys what nobody uses any more.
    fn clean(&mut self) {
        let done = self.done();
        let Shared { vk, handle, .. } = &*self.shared;
        while self.shared.check().is_ok()
            && self.freed.front().is_some_and(|(last, _)| *last <= done)
            && let Some((_, buffer)) = self.freed.pop_front()
        {
            self.memory.free(vk, *handle, buffer);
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
        #[cfg_attr(not(feature = "check"), allow(unused_mut))]
        let mut batch = match self.idle.pop() {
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
            Ok(_) => {
                #[cfg(feature = "check")]
                // SAFETY: the card is done with the batch.
                unsafe {
                    batch.clock.begin(&self.shared, commands);
                }
                self.open = Some(batch);
            }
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
            #[cfg(feature = "check")]
            clock: crate::check::Clock::new(),
        };
        let pool = vk::CommandPoolCreateInfo {
            queue_family_index: self.kind,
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
            #[cfg(feature = "check")]
            batch.clock.destroy(&self.shared);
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
        #[cfg(feature = "check")]
        // SAFETY: its begin is in these commands.
        unsafe {
            batch.clock.end(&self.shared, commands);
        }
        let queue = self.shared.queue();
        // SAFETY: the card is done with this fence, and everything that the structure points to lives until the call returns.
        let started = unsafe {
            Error::check((self.vk.vkEndCommandBuffer)(commands))
                .and_then(|_| {
                    let fence = &raw const batch.fence;
                    Error::check((self.vk.vkResetFences)(self.handle, 1, fence))
                })
                .and_then(|_| {
                    let info = &raw const info;
                    Error::check((self.vk.vkQueueSubmit)(*queue, 1, info, batch.fence))
                })
        };
        drop(queue);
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
    /// As [`wait`](Self::wait).
    pub fn is_done(&mut self, number: u64) -> Result<bool, Error> {
        self.wait_for(number, Duration::ZERO)
    }

    /// Waits until the submission with this number is done.
    ///
    /// # Errors
    /// If the card is lost, also if it is only suspected of that because something takes ten seconds.
    pub fn wait(&mut self, number: u64) -> Result<(), Error> {
        self.wait_for(number, Duration::MAX).map(drop)
    }

    /// Whether the submission with this number is done, after waiting for it so long at most.
    ///
    /// # Errors
    /// As [`wait`](Self::wait).
    pub fn wait_for(&mut self, number: u64, most: Duration) -> Result<bool, Error> {
        let start = Instant::now();
        while self.done() < number.min(self.submitted) {
            self.check()?;
            let waited = start.elapsed();
            let left = most.saturating_sub(waited);
            let sleep = if waited < AWAKE {
                Duration::ZERO
            } else {
                left.min(MOST)
            };
            if !self.ask(sleep)? && left.is_zero() {
                break;
            }
        }
        self.clean();
        Ok(self.done() >= number)
    }

    /// Looks which submissions are done.
    fn look(&mut self) -> Result<(), Error> {
        self.check()?;
        while self.ask(Duration::ZERO)? {}
        self.clean();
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
        if self.note(Error::check(result))? != vk::TIMEOUT {
            #[cfg_attr(not(feature = "check"), allow(unused_mut))]
            if let Some(mut batch) = self.running.pop_front() {
                #[cfg(feature = "check")]
                batch.clock.read(&self.shared);
                self.idle.push(batch);
            }
            (self.asked, self.waited) = (None, Duration::ZERO);
            return Ok(true);
        }
        let now = Instant::now();
        let before = self.asked.replace(now).unwrap_or(now);
        self.waited += (now - before).min(MOST);
        if self.waited > self.patience {
            let why = "the graphics card doesn't answer any more";
            return self.note(Err(Error::Lost(why.into())));
        }
        Ok(false)
    }

    /// Waits for everything, and says whether what was made with this device can be destroyed now. If the card is lost, nobody knows what it still
    /// uses, and everything stays until the program ends.
    pub fn finish(&mut self) -> bool {
        let done = self.wait(self.submitted);
        // Whoever can't wait for another reason doesn't know it either.
        let done = done.map_err(|error| Error::Lost(error.to_string()));
        self.note(done).is_ok()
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
                let Shared { vk, handle, .. } = &*self.shared;
                for (_, buffer) in std::mem::take(&mut self.freed) {
                    self.memory.free(vk, *handle, buffer);
                }
                self.memory.clear(vk, *handle);
            }
        }
        #[cfg(feature = "check")]
        crate::check::assert_silent();
    }
}
