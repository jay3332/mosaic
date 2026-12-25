//! A card that is open.

use std::ffi::c_char;
use std::ptr::null;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use crate::card::{FLOAT_CONTROLS, Instance};
use crate::{Card, Error, vk};

/// A card that is open for painting, or for kernels. Everybody in a program who does the same shares it, because opening one takes a tenth of a
/// second, and because a card needs 85 µs to go from the work of one to that of another (measured with NVIDIA).
///
/// Painting and kernels don't share. Then a picture doesn't wait for kernels on cards that have only one queue, and a kernel that hangs leaves the
/// windows alone.
pub struct Shared {
    /// The functions of Vulkan for it.
    pub vk: vk::OfDevice,
    /// What Vulkan calls it.
    pub handle: vk::Device,
    /// The card.
    pub card: Card,
    /// The kind of its queue.
    pub kind: u32,
    /// Only one thread can use it at a time.
    queue: Mutex<vk::Queue>,
    /// Why nothing works any more.
    lost: OnceLock<String>,
}

// SAFETY: every thread can use these functions with the device at the same time. The queue is the exception, and has a lock.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

/// What is open in this program, for painting and for kernels. Each has a lock, so that no window waits until kernels have their card.
pub(crate) type Open = [Mutex<Vec<Weak<Shared>>>; 2];

impl Shared {
    /// Opens a card for some work, or finds it among those that are open and not lost. It is closed when nobody uses it any more.
    pub(crate) fn open(open: &Open, card: &Card, work: u32) -> Result<Arc<Self>, Error> {
        let kind = card.queue(work);
        // Others that want the same card wait here until it is open.
        let open = &open[usize::from(work == vk::QUEUE_COMPUTE_BIT)];
        let mut open = open.lock().unwrap_or_else(PoisonError::into_inner);
        open.retain(|shared| shared.strong_count() > 0);
        let mut there = open.iter().filter_map(Weak::upgrade);
        let is_same = |it: &Arc<Self>| it.card.handle == card.handle && Some(it.kind) == kind;
        if let Some(shared) = there.find(|it| is_same(it) && it.check().is_ok()) {
            return Ok(shared);
        }
        let new = Arc::new(Self::new(card, work)?);
        open.push(Arc::downgrade(&new));
        Ok(new)
    }

    /// Opens a card for some work.
    pub(crate) fn new(card: &Card, work: u32) -> Result<Self, Error> {
        let instance = Instance::get().map_err(Error::Refused)?;
        let kind = card.queue(work);
        let kind = kind.ok_or_else(|| Error::Refused("the card has no queue for this".into()))?;
        let paints = work & vk::QUEUE_GRAPHICS_BIT != 0;
        if paints && card.version < (1, 3) {
            return Err(Error::Refused("the driver is older than Vulkan 1.3".into()));
        }
        let priority = 1.0;
        let queues = vk::DeviceQueueCreateInfo {
            queue_family_index: kind,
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
        // Passes without an object of their own, and barriers that say for each thing which stages matter. Every card with 1.3 has them.
        let more = vk::PhysicalDeviceVulkan13Features {
            synchronization2: 1,
            dynamic_rendering: 1,
            ..Default::default()
        };
        let info = vk::DeviceCreateInfo {
            p_next: if paints {
                (&raw const more).cast()
            } else {
                null()
            },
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
        let mut queue = vk::Queue::NULL;
        // SAFETY: the device was made with this queue.
        unsafe { (vk.vkGetDeviceQueue)(handle, kind, 0, &raw mut queue) };
        Ok(Self {
            vk,
            handle,
            card: card.clone(),
            kind,
            queue: Mutex::new(queue),
            lost: OnceLock::new(),
        })
    }

    /// Its queue. Others who want it wait as long as somebody has it.
    ///
    /// Whoever makes a pipeline has it, too, although Vulkan doesn't ask for that. If one thread makes a pipeline while another one submits something
    /// to the same device, the card can wait forever with the driver of NVIDIA (seen with 580.159.04), which says after five seconds that it is lost.
    pub fn queue(&self) -> MutexGuard<'_, vk::Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The functions that only painting needs.
    ///
    /// # Errors
    /// If the card wasn't opened for painting.
    pub fn painting(&self) -> Result<vk::OfPainting, Error> {
        let of = &Instance::get().map_err(Error::Refused)?.vk;
        // SAFETY: the functions are only used as long as there is this device.
        let found = unsafe {
            vk::OfPainting::load(&mut |name| (of.vkGetDeviceProcAddr)(self.handle, name.as_ptr()))
        };
        found.map_err(Error::Refused)
    }

    /// The bits that the clock of its queue has, or 0 if there is none.
    #[cfg(feature = "check")]
    pub(crate) fn ticks(&self) -> u64 {
        let bits = self.card.queues[self.kind as usize].timestamp_valid_bits;
        u64::MAX.checked_shr(64 - bits).unwrap_or(0)
    }

    /// Whether everything still works.
    ///
    /// # Errors
    /// If one of those who share it has lost the card.
    pub fn check(&self) -> Result<(), Error> {
        match self.lost.get() {
            Some(why) => Err(Error::Lost(why.clone())),
            None => Ok(()),
        }
    }

    /// Notes when an error means that nothing works any more, also for the others.
    ///
    /// # Errors
    /// The same one.
    pub fn note<T>(&self, result: Result<T, Error>) -> Result<T, Error> {
        if let Err(Error::Lost(why)) = &result {
            // The first reason stays.
            let _ = self.lost.set(why.clone());
        }
        result
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // If the card is lost, nobody knows what it still uses. Then everything stays until the program ends.
        if self.lost.get().is_none() {
            // SAFETY: everybody who used it is gone, and has waited for the card and destroyed everything before.
            unsafe { (self.vk.vkDestroyDevice)(self.handle, null()) };
        }
        #[cfg(feature = "check")]
        crate::check::assert_silent();
    }
}
