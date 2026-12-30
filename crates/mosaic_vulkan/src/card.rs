//! Vulkan itself, and the graphics cards that it knows.

use std::borrow::Cow;
use std::ffi::{CStr, c_char, c_void};
use std::ptr::null;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use crate::library::Library;
use crate::{Error, vk};

/// The newest version that is used where it is there. 1.1 is enough for a card to be listed.
const VERSION: u32 = version(1, 3);

/// The number of a version, as Vulkan writes it.
const fn version(major: u32, minor: u32) -> u32 {
    major << 22 | minor << 12
}

type GetInstanceProcAddr = unsafe extern "system" fn(vk::Instance, *const c_char) -> *const c_void;

/// Vulkan with its drivers. All cards of a program share it, because loading the drivers takes a tenth of a second, and it goes away with the last of
/// them. It can't stay until the program ends: if OpenGL is open then, too, the driver of NVIDIA (seen with 580.159.04) ruins the memory of the
/// program, which the system ends with an error.
pub(crate) struct Instance {
    handle: vk::Instance,
    pub vk: vk::OfInstance,
    #[cfg(feature = "check")]
    listener: Option<crate::check::Listener>,
}

/// The one that there is. Whoever makes or destroys one has the lock.
static OPEN: Mutex<Weak<Instance>> = Mutex::new(Weak::new());

impl Instance {
    /// Loads Vulkan, if nobody has a card yet.
    fn get() -> Result<Arc<Self>, String> {
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(instance) = open.upgrade() {
            return Ok(instance);
        }
        let new = Arc::new(Self::new()?);
        *open = Arc::downgrade(&new);
        Ok(new)
    }

    fn new() -> Result<Self, String> {
        let library = Library::open().ok_or_else(|| "Vulkan isn't installed".into());
        let instance = library.and_then(Self::of);
        #[cfg(feature = "check")]
        if instance.is_err()
            && let Some(library) = crate::check::of_chrome()
        {
            return Self::of(library);
        }
        instance
    }

    fn of(library: Library) -> Result<Self, String> {
        let find = library.find(c"vkGetInstanceProcAddr");
        if find.is_null() {
            return Err("vkGetInstanceProcAddr is missing".into());
        }
        // SAFETY: every library of Vulkan has this function, with this type.
        let find = unsafe { std::mem::transmute::<*const c_void, GetInstanceProcAddr>(find) };
        // SAFETY: these are the functions that work without an instance. The library stays.
        let global =
            unsafe { vk::Global::load(&mut |name| find(vk::Instance::NULL, name.as_ptr())) }?;
        let mut newest = 0;
        // SAFETY: there is room for a number.
        unsafe { (global.vkEnumerateInstanceVersion)(&raw mut newest) };
        if newest < version(1, 1) {
            return Err("Vulkan is too old".into());
        }
        #[cfg(feature = "check")]
        let (handle, listener) = crate::check::create(&global, find)?;
        #[cfg(not(feature = "check"))]
        let handle = Self::create(&global, &[], &[], null())?;
        // SAFETY: the instance was made a moment ago, and the functions are only used as long as it is there.
        let vk = unsafe { vk::OfInstance::load(&mut |name| find(handle, name.as_ptr())) }?;
        Ok(Self {
            handle,
            vk,
            #[cfg(feature = "check")]
            listener,
        })
    }

    /// Makes an instance.
    pub fn create(
        global: &vk::Global,
        layers: &[*const c_char],
        extensions: &[*const c_char],
        next: *const c_void,
    ) -> Result<vk::Instance, String> {
        let program = vk::ApplicationInfo {
            p_engine_name: c"Mosaic".as_ptr(),
            api_version: VERSION,
            ..Default::default()
        };
        let info = vk::InstanceCreateInfo {
            p_next: next,
            p_application_info: &raw const program,
            enabled_layer_count: layers.len() as u32,
            pp_enabled_layer_names: layers.as_ptr(),
            enabled_extension_count: extensions.len() as u32,
            pp_enabled_extension_names: extensions.as_ptr(),
            ..Default::default()
        };
        let mut handle = vk::Instance::NULL;
        // SAFETY: everything that the structures point to lives until the call returns.
        match unsafe { (global.vkCreateInstance)(&raw const info, null(), &raw mut handle) } {
            vk::SUCCESS => Ok(handle),
            result => Err(format!(
                "Vulkan has no driver, or it doesn't work: {result}"
            )),
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: nobody has a card any more, so everything that was made with this is gone.
        unsafe {
            #[cfg(feature = "check")]
            if let Some(listener) = &self.listener {
                listener.destroy(self.handle);
            }
            (self.vk.vkDestroyInstance)(self.handle, null());
        }
        drop(open);
        #[cfg(feature = "check")]
        crate::check::assert_silent();
    }
}

/// Asks for a list of things, which can grow between two calls: first for their number, and then for them.
pub(crate) fn list<T: Clone + Default>(
    mut ask: impl FnMut(*mut u32, *mut T) -> i32,
) -> Result<Vec<T>, Error> {
    loop {
        let mut count = 0;
        Error::check(ask(&raw mut count, std::ptr::null_mut()))?;
        let mut all = vec![T::default(); count as usize];
        if Error::check(ask(&raw mut count, all.as_mut_ptr()))? != vk::INCOMPLETE {
            all.truncate(count as usize);
            return Ok(all);
        }
    }
}

/// The text in an array that has a zero byte behind it.
pub(crate) fn text(chars: &[c_char]) -> String {
    let bytes = chars.iter().map(|&c| c as u8).take_while(|&c| c != 0);
    String::from_utf8_lossy(&bytes.collect::<Vec<u8>>()).into_owned()
}

/// A graphics card, or a program that does the work of one.
#[derive(Clone)]
pub struct Card {
    pub(crate) instance: Arc<Instance>,
    pub(crate) handle: vk::PhysicalDevice,
    /// What it is called, with its driver and the version of that.
    pub name: String,
    /// Whether the processor does its work.
    pub is_software: bool,
    /// The number of its driver, for example [`vk::DRIVER_ID_NVIDIA_PROPRIETARY`]. Zero if it doesn't say.
    pub driver: i32,
    /// The newest version of Vulkan that can be used with it, for example `(1, 3)`.
    pub version: (u32, u32),
    /// How much of everything it has.
    pub limits: vk::PhysicalDeviceLimits,
    /// The most bytes of memory in one piece.
    pub most_memory: u64,
    /// What it promises about rounding and special numbers, if a shader asks for it.
    pub floats: vk::PhysicalDeviceFloatControlsProperties,
    /// What its queues can do.
    pub queues: Vec<vk::QueueFamilyProperties>,
    pub(crate) memory: vk::PhysicalDeviceMemoryProperties,
    pub(crate) extensions: Vec<String>,
}

/// The same module without barriers for memory.
fn without_barriers(spirv: &[u32]) -> Vec<u32> {
    const BARRIER: u32 = 3 << 16 | 225;
    let mut out = Vec::with_capacity(spirv.len());
    // First there are five words about the module. The upper half of the first word of an instruction is its length.
    let (mut length, mut rest) = (5, spirv);
    while let Some((instruction, more)) = rest.split_at_checked(length) {
        if instruction[0] != BARRIER {
            out.extend(instruction);
        }
        let Some(next) = more.first() else { break };
        (length, rest) = ((next >> 16).max(1) as usize, more);
    }
    out
}

/// How to ask for what a card promises about numbers, before Vulkan 1.2.
pub(crate) const FLOAT_CONTROLS: &CStr = c"VK_KHR_shader_float_controls";

impl Card {
    /// All cards with at least Vulkan 1.1, in the order of the drivers, in which the best usually comes first.
    ///
    /// This loads the drivers, which may take a tenth of a second, unless there are cards from before.
    ///
    /// # Errors
    /// If there is no Vulkan, or no driver for it.
    pub fn all() -> Result<Vec<Self>, String> {
        let instance = Instance::get()?;
        let vk = &instance.vk;
        // SAFETY: the instance stays, and there is room for as many as announced.
        let handles = list(|count, out| unsafe {
            (vk.vkEnumeratePhysicalDevices)(instance.handle, count, out)
        });
        let handles = handles.map_err(|error| error.to_string())?;
        // A driver that can't say what its card can do is as good as none, and the others still work.
        let cards = handles
            .into_iter()
            .flat_map(|handle| Self::new(&instance, handle));
        Ok(cards.filter(|card| card.version >= (1, 1)).collect())
    }

    fn new(instance: &Arc<Instance>, handle: vk::PhysicalDevice) -> Result<Self, Error> {
        let vk = &instance.vk;
        // SAFETY: the card belongs to the instance, and there is room for as many as announced.
        let extensions = list(|count, out| unsafe {
            (vk.vkEnumerateDeviceExtensionProperties)(handle, null(), count, out)
        })?;
        // SAFETY: as above. This has no result.
        let queues = list(|count, out| unsafe {
            (vk.vkGetPhysicalDeviceQueueFamilyProperties)(handle, count, out);
            vk::SUCCESS
        })?;
        let mut memory = vk::PhysicalDeviceMemoryProperties::default();
        // Drivers leave out what they don't know, which stays zero then.
        let mut floats = vk::PhysicalDeviceFloatControlsProperties::default();
        let mut driver = vk::PhysicalDeviceDriverProperties {
            p_next: (&raw mut floats).cast(),
            ..Default::default()
        };
        let mut sizes = vk::PhysicalDeviceMaintenance3Properties {
            p_next: (&raw mut driver).cast(),
            ..Default::default()
        };
        let mut all = vk::PhysicalDeviceProperties2 {
            p_next: (&raw mut sizes).cast(),
            ..Default::default()
        };
        // SAFETY: there is room for all of these, which live until the calls return.
        unsafe {
            (vk.vkGetPhysicalDeviceMemoryProperties)(handle, &raw mut memory);
            (vk.vkGetPhysicalDeviceProperties2)(handle, &raw mut all);
        }
        let about = all.properties;
        let extensions: Vec<_> = extensions.iter().map(|e| text(&e.extension_name)).collect();
        let newest = about.api_version.min(VERSION);
        if newest < version(1, 2)
            && !extensions
                .iter()
                .any(|e| e.as_bytes() == FLOAT_CONTROLS.to_bytes())
        {
            floats = Default::default();
        }
        floats.p_next = std::ptr::null_mut();
        let version = match (text(&driver.driver_name), text(&driver.driver_info)) {
            (name, _) if name.is_empty() => format!("driver {:#x}", about.driver_version),
            (name, version) => format!("{name} {version}"),
        };
        Ok(Self {
            instance: instance.clone(),
            handle,
            name: format!("{}, {version}", text(&about.device_name)),
            is_software: about.device_type == vk::PHYSICAL_DEVICE_TYPE_CPU,
            driver: driver.driver_id,
            version: (newest >> 22, newest >> 12 & 0x3ff),
            limits: about.limits,
            most_memory: sizes.max_memory_allocation_size,
            floats,
            queues,
            memory,
            extensions,
        })
    }

    /// The first kind of queue that can do all of this, which [`Device::open`](crate::Device::open) takes. One that can do nothing else goes first,
    /// because others then don't wait for it.
    pub fn queue(&self, work: u32) -> Option<u32> {
        let able = |flags: u32| flags & work == work;
        let others = vk::QUEUE_GRAPHICS_BIT | vk::QUEUE_COMPUTE_BIT;
        let flags = || self.queues.iter().map(|queue| queue.queue_flags);
        let only = flags().position(|flags| able(flags) && flags & others == work);
        only.or_else(|| flags().position(able)).map(|i| i as u32)
    }

    /// A module of `mosaic_spirv` as this card should get it.
    ///
    /// Those have barriers in their branches, because the compiler of NVIDIA computes wrong numbers without them. Others would only be slower.
    pub fn module<'a>(&self, spirv: &'a [u32]) -> Cow<'a, [u32]> {
        match self.driver {
            // This one, and drivers that don't say what they are.
            vk::DRIVER_ID_NVIDIA_PROPRIETARY | 0 => spirv.into(),
            _ => without_barriers(spirv).into(),
        }
    }

    /// Whether it has an extension.
    pub fn has(&self, extension: &CStr) -> bool {
        self.extensions
            .iter()
            .any(|name| name.as_bytes() == extension.to_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modules_without_barriers() {
        const HEAD: [u32; 5] = [0x0723_0203, 0x0001_0300, 0, 9, 0];
        const BARRIER: [u32; 3] = [3 << 16 | 225, 7, 8];
        // The number of a barrier can also stand inside of another instruction.
        const OTHERS: [&[u32]; 3] = [
            &[2 << 16 | 248, 5],
            &[1 << 16 | 253],
            &[3 << 16 | 62, 1, BARRIER[0]],
        ];
        let [first, second, third] = OTHERS;
        let without = [&HEAD[..], first, second, third].concat();
        let with = [
            &HEAD[..],
            &BARRIER,
            first,
            &BARRIER,
            second,
            third,
            &BARRIER,
        ]
        .concat();
        assert_eq!(without_barriers(&with), without);
        assert_eq!(without_barriers(&without), without);
        assert_eq!(without_barriers(&HEAD), HEAD);
        assert_eq!(without_barriers(&[]), [0; 0]);
    }
}
