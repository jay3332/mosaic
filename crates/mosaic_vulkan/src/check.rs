//! The validation layer of Vulkan, which looks at every call and says what is wrong with it, and the clocks of cards. Only for tests and for
//! measuring.
//!
//! The layer is part of the SDK of Vulkan and of many systems. If it isn't in the usual places, `VK_LAYER_PATH` says where it is.

use std::ffi::{CStr, CString, c_char, c_void};
use std::io::{Write as _, stderr};
use std::path::Path;
use std::ptr::null;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::card::{Instance, list, text};
use crate::library::Library;
use crate::{Shared, vk};

const LAYER: &CStr = c"VK_LAYER_KHRONOS_validation";

static IS_ON: AtomicBool = AtomicBool::new(false);
static MESSAGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

static IS_TIMED: AtomicBool = AtomicBool::new(false);
static TIMES: Mutex<Vec<f64>> = Mutex::new(Vec::new());

/// Whether cards note for each submission that begins from now on how long they work on it.
pub fn time_submissions(is_timed: bool) {
    IS_TIMED.store(is_timed, Ordering::Relaxed);
}

/// Takes the milliseconds of all of these submissions that are known to be done, in their order.
pub fn times() -> Vec<f64> {
    let mut times = TIMES.lock().unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut times)
}

/// The time of a card at the begin and at the end of a submission.
pub(crate) struct Clock {
    pool: vk::QueryPool,
    /// Whether the submission has it.
    is_used: bool,
}

impl Clock {
    pub const fn new() -> Self {
        Self {
            pool: vk::QueryPool::NULL,
            is_used: false,
        }
    }

    /// Notes the time at the begin of these commands, if somebody wants to know.
    ///
    /// # Safety
    /// The commands have to belong to the device, and nothing may use the clock any more.
    pub unsafe fn begin(&mut self, shared: &Shared, commands: vk::CommandBuffer) {
        self.is_used = false;
        let vk = &shared.vk;
        if !IS_TIMED.load(Ordering::Relaxed) || shared.ticks() == 0 {
            return;
        }
        let two = vk::QueryPoolCreateInfo {
            query_type: vk::QUERY_TYPE_TIMESTAMP,
            query_count: 2,
            ..Default::default()
        };
        // SAFETY: there is room for the result, and the caller promises the rest.
        unsafe {
            if self.pool == vk::QueryPool::NULL
                && (vk.vkCreateQueryPool)(shared.handle, &raw const two, null(), &raw mut self.pool)
                    < 0
            {
                return;
            }
            (vk.vkCmdResetQueryPool)(commands, self.pool, 0, 2);
            (vk.vkCmdWriteTimestamp)(commands, vk::PIPELINE_STAGE_TOP_OF_PIPE_BIT, self.pool, 0);
        }
        self.is_used = true;
    }

    /// Notes the time at the end of the commands that had [`begin`](Self::begin).
    ///
    /// # Safety
    /// They have to be the same ones.
    pub unsafe fn end(&self, shared: &Shared, commands: vk::CommandBuffer) {
        if self.is_used {
            let last = vk::PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT;
            // SAFETY: the caller promises it.
            unsafe { (shared.vk.vkCmdWriteTimestamp)(commands, last, self.pool, 1) };
        }
    }

    /// Reads the clock after the commands are done.
    pub fn read(&mut self, shared: &Shared) {
        if !std::mem::take(&mut self.is_used) {
            return;
        }
        let mut ticks = [0_u64; 2];
        let (size, how) = (size_of_val(&ticks), vk::QUERY_RESULT_64_BIT);
        // SAFETY: there is room for both.
        let result = unsafe {
            let to = ticks.as_mut_ptr().cast();
            (shared.vk.vkGetQueryPoolResults)(shared.handle, self.pool, 0, 2, size, to, 8, how)
        };
        if result == vk::SUCCESS {
            let ticks = ticks[1].wrapping_sub(ticks[0]) & shared.ticks();
            let tick = f64::from(shared.card.limits.timestamp_period);
            let mut times = TIMES.lock().unwrap_or_else(|e| e.into_inner());
            times.push(ticks as f64 * tick / 1e6);
        }
    }

    /// Destroys it when nothing uses it any more.
    ///
    /// # Safety
    /// Nothing may use it any more.
    pub unsafe fn destroy(&self, shared: &Shared) {
        // SAFETY: the caller promises it, and nothing happens if there is none.
        unsafe { (shared.vk.vkDestroyQueryPool)(shared.handle, self.pool, null()) };
    }
}

/// Whether the layer was found, which is known when Vulkan was used.
pub fn is_on() -> bool {
    IS_ON.load(Ordering::Relaxed)
}

/// Takes what the layer has said since the last time.
pub fn messages() -> Vec<String> {
    let mut messages = MESSAGES.lock().unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut messages)
}

/// Ends the test if the layer has said something. Every device does this when it goes away.
///
/// # Panics
/// If it has.
pub fn assert_silent() {
    let messages = messages();
    if !messages.is_empty() && !std::thread::panicking() {
        panic!("the validation layer says:\n{}", messages.join("\n"));
    }
}

/// SwiftShader, which computes with the processor and comes with Chrome. Tests take it where nothing else is there, as on the computers of GitHub. It is
/// all of Vulkan in one library, but without the layer.
pub(crate) fn of_chrome() -> Option<Library> {
    let (folder, name) = if cfg!(windows) {
        (
            r"C:\Program Files\Google\Chrome\Application",
            "vk_swiftshader.dll",
        )
    } else if cfg!(target_vendor = "apple") {
        (
            "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Libraries",
            "libvk_swiftshader.dylib",
        )
    } else {
        ("/opt/google/chrome", "libvk_swiftshader.so")
    };
    let folder = Path::new(folder);
    // On Windows, each version has a folder of its own.
    let inside = folder.read_dir().into_iter().flatten().flatten();
    let folders = inside.map(|entry| entry.path()).chain([folder.into()]);
    let place = folders
        .map(|folder| folder.join(name))
        .find(|place| place.is_file())?;
    // This way it is seen for tests that pass, too.
    let _ = writeln!(stderr(), "Vulkan is that of Chrome: {}", place.display());
    Library::named(&CString::new(place.into_os_string().into_encoded_bytes()).ok()?)
}

unsafe extern "system" fn note(
    _: u32,
    _: u32,
    data: *const vk::DebugUtilsMessengerCallbackDataEXT,
    _: *mut c_void,
) -> u32 {
    // SAFETY: the layer gives a structure with a text that ends with a zero byte.
    let message = unsafe { CStr::from_ptr((*data).p_message) };
    let message = message.to_string_lossy().into_owned();
    eprintln!("{message}");
    let mut messages = MESSAGES.lock().unwrap_or_else(|e| e.into_inner());
    messages.push(message);
    // The call goes on.
    0
}

/// What the layer says goes through this.
pub(crate) struct Listener {
    vk: vk::OfDebugUtils,
    handle: vk::DebugUtilsMessengerEXT,
}

impl Listener {
    /// Stops listening, except to what the layer says about the end of the instance.
    ///
    /// # Safety
    /// It has to belong to the instance.
    pub unsafe fn destroy(&self, instance: vk::Instance) {
        // SAFETY: the caller promises it.
        unsafe { (self.vk.vkDestroyDebugUtilsMessengerEXT)(instance, self.handle, null()) };
    }
}

/// Makes an instance with the layer, or without it if it isn't installed.
///
/// # Panics
/// If only the layer doesn't work. Tests would then look as if everything were right.
pub(crate) fn create(
    global: &vk::Global,
    find: unsafe extern "system" fn(vk::Instance, *const c_char) -> *const c_void,
) -> Result<(vk::Instance, Option<Listener>), String> {
    // SAFETY: there is room for as many as announced.
    let layers =
        list(|count, out| unsafe { (global.vkEnumerateInstanceLayerProperties)(count, out) });
    let layers = layers.unwrap_or_default();
    if !layers
        .iter()
        .any(|layer| text(&layer.layer_name).as_bytes() == LAYER.to_bytes())
    {
        eprintln!("without the validation layer");
        return Ok((Instance::create(global, &[], &[], null())?, None));
    }
    let listener = vk::DebugUtilsMessengerCreateInfoEXT {
        message_severity: vk::DEBUG_UTILS_MESSAGE_SEVERITY_WARNING_BIT_EXT
            | vk::DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT,
        message_type: vk::DEBUG_UTILS_MESSAGE_TYPE_VALIDATION_BIT_EXT
            | vk::DEBUG_UTILS_MESSAGE_TYPE_PERFORMANCE_BIT_EXT,
        pfn_user_callback: Some(note),
        ..Default::default()
    };
    // Whether the right things wait for each other is only looked at if somebody asks for it. There is a newer way to do that, which older loaders of
    // Vulkan refuse.
    let wanted = [vk::VALIDATION_FEATURE_ENABLE_SYNCHRONIZATION_VALIDATION_EXT];
    let features = vk::ValidationFeaturesEXT {
        p_next: (&raw const listener).cast(),
        enabled_validation_feature_count: 1,
        p_enabled_validation_features: wanted.as_ptr(),
        ..Default::default()
    };
    let instance = Instance::create(
        global,
        &[LAYER.as_ptr()],
        &[
            c"VK_EXT_debug_utils".as_ptr(),
            c"VK_EXT_validation_features".as_ptr(),
        ],
        (&raw const features).cast(),
    );
    let instance = instance.or_else(|why| {
        let without = Instance::create(global, &[], &[], null());
        assert!(without.is_err(), "the validation layer doesn't work: {why}");
        without
    })?;
    IS_ON.store(true, Ordering::Relaxed);
    let mut handle = vk::DebugUtilsMessengerEXT::NULL;
    // SAFETY: the instance has this extension, and the functions are only used as long as it is there.
    let vk = unsafe {
        let vk = vk::OfDebugUtils::load(&mut |name| find(instance, name.as_ptr()))?;
        (vk.vkCreateDebugUtilsMessengerEXT)(
            instance,
            &raw const listener,
            null(),
            &raw mut handle,
        );
        vk
    };
    Ok((instance, Some(Listener { vk, handle })))
}
