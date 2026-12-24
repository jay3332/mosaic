//! CoreAudio's unit for output. On a Mac it follows the device that the person chooses, by itself.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use super::{Device, Fill, Moment};
use crate::play::Frame;

type Unit = *mut c_void;
type Status = i32;

/// Four letters, as CoreAudio names things.
const fn code(letters: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*letters)
}

#[repr(C)]
struct ComponentDescription {
    kind: u32,
    /// The device that is chosen, or on a phone the only one.
    sub_kind: u32,
    maker: u32,
    flags: u32,
    mask: u32,
}

#[repr(C)]
#[derive(Default)]
struct StreamDescription {
    rate: f64,
    format: u32,
    flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

#[repr(C)]
struct Buffer {
    channels: u32,
    size: u32,
    place: *mut c_void,
}

#[repr(C)]
struct BufferList {
    count: u32,
    first: Buffer,
}

#[repr(C)]
struct TimeStamp {
    sample: f64,
    host: u64,
    rate: f64,
    word: u64,
    /// The time of a tape.
    tape: [u32; 6],
    /// Which of these are there.
    flags: u32,
    reserved: u32,
}

/// In [`TimeStamp`]: the time of the computer is there.
const HAS_HOST: u32 = 2;

type Render = unsafe extern "C" fn(
    *mut c_void,
    *mut u32,
    *const TimeStamp,
    u32,
    u32,
    *mut BufferList,
) -> Status;

#[repr(C)]
struct RenderCallback {
    function: Render,
    data: *mut c_void,
}

#[repr(C)]
#[derive(Default)]
struct Timebase {
    numerator: u32,
    denominator: u32,
}

const _: () = {
    assert!(size_of::<StreamDescription>() == 40);
    assert!(size_of::<TimeStamp>() == 64);
};

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioComponentFindNext(
        after: *mut c_void,
        description: *const ComponentDescription,
    ) -> *mut c_void;
    fn AudioComponentInstanceNew(component: *mut c_void, unit: *mut Unit) -> Status;
    fn AudioComponentInstanceDispose(unit: Unit) -> Status;
    fn AudioUnitInitialize(unit: Unit) -> Status;
    fn AudioUnitUninitialize(unit: Unit) -> Status;
    fn AudioUnitSetProperty(
        unit: Unit,
        property: u32,
        scope: u32,
        element: u32,
        data: *const c_void,
        size: u32,
    ) -> Status;
    fn AudioUnitGetProperty(
        unit: Unit,
        property: u32,
        scope: u32,
        element: u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> Status;
    fn AudioOutputUnitStart(unit: Unit) -> Status;
    fn AudioOutputUnitStop(unit: Unit) -> Status;
}

unsafe extern "C" {
    fn mach_absolute_time() -> u64;
    fn mach_timebase_info(info: *mut Timebase) -> i32;
}

const STREAM_FORMAT: u32 = 8;
const RENDER_CALLBACK: u32 = 23;
const IS_RUNNING: u32 = 2001;
/// A property of the device, which its unit passes on. In frames.
#[cfg(target_os = "macos")]
const DEVICE_LATENCY: u32 = code(b"ltnc");
const GLOBAL: u32 = 0;
const INPUT: u32 = 1;
const OUTPUT: u32 = 2;
/// Floats in the order of this machine, without gaps.
const FLOAT: u32 = 1 | 8;

/// What the thread that sounds needs.
struct Asked {
    fill: Fill,
    rate: u32,
    /// How many frames it takes from the device to the ear, for headphones without a wire.
    way: AtomicU32,
    /// How many seconds a tick of the clock takes.
    tick: f64,
}

/// Fills what the device takes next.
unsafe extern "C" fn render(
    asked: *mut c_void,
    _: *mut u32,
    time: *const TimeStamp,
    _: u32,
    count: u32,
    list: *mut BufferList,
) -> Status {
    // SAFETY: this was given with the function, and lives until the unit is gone. Only this thread uses it. The list has one
    // buffer, because the samples of both channels alternate, and nobody else uses its memory now.
    unsafe {
        let asked = &mut *asked.cast::<Asked>();
        let buffer = &mut (*list).first;
        let count = (count as usize).min(buffer.size as usize / size_of::<Frame>());
        if buffer.place.is_null() || count == 0 {
            return 0;
        }
        // When the first of these frames leaves the device.
        let ahead = if !time.is_null() && (*time).flags & HAS_HOST != 0 {
            (*time).host.saturating_sub(mach_absolute_time()) as f64 * asked.tick
        } else {
            0.0
        };
        let moment = Moment {
            rate: asked.rate,
            latency: (ahead.min(1.0) * f64::from(asked.rate)) as u32
                + asked.way.load(Ordering::Relaxed),
            can_wait: false,
        };
        buffer.place.cast::<Frame>().write_bytes(0, count);
        let frames = std::slice::from_raw_parts_mut(buffer.place.cast::<Frame>(), count);
        (asked.fill)(frames, moment);
    }
    0
}

struct Speaker {
    unit: Unit,
    asked: *mut Asked,
    since: Instant,
}

// SAFETY: the functions for a unit may be called from any thread, and only one has it.
unsafe impl Send for Speaker {}

impl Speaker {
    fn open(fill: impl FnOnce() -> Fill) -> Option<Self> {
        #[cfg(not(target_os = "macos"))]
        crate::control::apple::session::prepare();
        let description = ComponentDescription {
            kind: code(b"auou"),
            sub_kind: code(if cfg!(target_os = "macos") {
                b"def "
            } else {
                b"rioc"
            }),
            maker: code(b"appl"),
            flags: 0,
            mask: 0,
        };
        let mut unit = null_mut();
        // SAFETY: the pointers are valid, and nothing is an allowed beginning for the search.
        unsafe {
            let component = AudioComponentFindNext(null_mut(), &description);
            if component.is_null()
                || AudioComponentInstanceNew(component, &mut unit) != 0
                || unit.is_null()
            {
                return None;
            }
        }
        let mut this = Self {
            unit,
            asked: null_mut(),
            since: Instant::now(),
        };
        let rate = this.device_rate().unwrap_or(48000);
        let mut timebase = Timebase::default();
        // SAFETY: the pointer is valid.
        unsafe { mach_timebase_info(&mut timebase) };
        let way = this.way();
        this.asked = Box::into_raw(Box::new(Asked {
            fill: fill(),
            rate,
            way: AtomicU32::new(way),
            tick: f64::from(timebase.numerator) / f64::from(timebase.denominator.max(1)) / 1e9,
        }));
        let size = size_of::<Frame>() as u32;
        let format = StreamDescription {
            rate: f64::from(rate),
            format: code(b"lpcm"),
            flags: FLOAT,
            bytes_per_packet: size,
            frames_per_packet: 1,
            bytes_per_frame: size,
            channels: 2,
            bits: 32,
            reserved: 0,
        };
        let callback = RenderCallback {
            function: render,
            data: this.asked.cast(),
        };
        // SAFETY: the unit lives, and what is given with the function lives longer than the unit.
        let is_open = unsafe {
            this.set(STREAM_FORMAT, INPUT, &format)
                && this.set(RENDER_CALLBACK, INPUT, &callback)
                && AudioUnitInitialize(unit) == 0
                && AudioOutputUnitStart(unit) == 0
        };
        is_open.then_some(this)
    }

    /// # Safety
    /// `T` must be what this property is.
    unsafe fn set<T>(&self, property: u32, scope: u32, value: &T) -> bool {
        let (value, size) = (&raw const *value, size_of::<T>() as u32);
        // SAFETY: the unit lives, the pointer and the size are right, and the caller promises the rest.
        unsafe { AudioUnitSetProperty(self.unit, property, scope, 0, value.cast(), size) == 0 }
    }

    /// # Safety
    /// `T` must be what this property is.
    unsafe fn get<T: Default>(&self, property: u32, scope: u32) -> Option<T> {
        let (mut value, mut size) = (T::default(), size_of::<T>() as u32);
        let place = &raw mut value;
        // SAFETY: the unit lives, the pointers and the size are right, and the caller promises the rest.
        let status =
            unsafe { AudioUnitGetProperty(self.unit, property, scope, 0, place.cast(), &mut size) };
        (status == 0).then_some(value)
    }

    /// How many frames the device takes in a second.
    fn device_rate(&self) -> Option<u32> {
        // SAFETY: this is the type of the property.
        let format = unsafe { self.get::<StreamDescription>(STREAM_FORMAT, OUTPUT) }?;
        (8000.0..=384_000.0)
            .contains(&format.rate)
            .then_some(format.rate as u32)
    }

    /// How many frames it takes from the device to the ear.
    #[cfg(target_os = "macos")]
    fn way(&self) -> u32 {
        // SAFETY: this is the type of the property. A device that doesn't know it gives an error.
        unsafe { self.get::<u32>(DEVICE_LATENCY, OUTPUT) }.map_or(0, |way| way.min(96_000))
    }

    #[cfg(not(target_os = "macos"))]
    fn way(&self) -> u32 {
        let latency = crate::control::apple::session::latency();
        // SAFETY: before anything asks for the latency, nothing is there.
        let rate = unsafe { self.asked.as_ref() }.map_or(48000, |asked| asked.rate);
        (latency.clamp(0.0, 2.0) * f64::from(rate)) as u32
    }
}

impl Device for Speaker {
    fn rate(&self) -> u32 {
        // SAFETY: it lives as long as the unit, and nobody changes this field.
        unsafe { (*self.asked).rate }
    }

    fn is_lost(&self) -> bool {
        // SAFETY: the field may be used by several threads.
        unsafe { (*self.asked).way.store(self.way(), Ordering::Relaxed) };
        // SAFETY: this is the type of the property.
        let is_running = unsafe { self.get::<u32>(IS_RUNNING, GLOBAL) } != Some(0);
        // Another device may take another rate. The unit would convert it, but not as well as the player does.
        let is_other = self.device_rate().is_some_and(|rate| rate != self.rate());
        is_other || !is_running && self.since.elapsed() > Duration::from_secs(1)
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        // SAFETY: the function isn't called any more once the unit is stopped and gone, and only then what it uses goes.
        unsafe {
            AudioOutputUnitStop(self.unit);
            AudioUnitUninitialize(self.unit);
            AudioComponentInstanceDispose(self.unit);
            if !self.asked.is_null() {
                drop(Box::from_raw(self.asked));
            }
        }
    }
}

pub(super) fn open(fill: impl FnOnce() -> Fill) -> Option<Box<dyn Device>> {
    Some(Box::new(Speaker::open(fill)?))
}
