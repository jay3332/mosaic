//! GStreamer, which most desktops on Linux have, with the parts that the person has installed.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::io;
use std::ptr::null_mut;
use std::sync::{Mutex, PoisonError};

use super::super::input::Reader;
use super::super::{Decode, Error, Format, Info, Stream};
use super::Input;
use crate::linux::dl::library;

type Object = *mut c_void;

library! {
    Core c"libgstreamer-1.0.so.0" {
        fn gst_init_check(*mut c_int, *mut c_void, *mut c_void) -> c_int;
        fn gst_parse_launch(*const c_char, *mut c_void) -> Object;
        fn gst_bin_get_by_name(Object, *const c_char) -> Object;
        fn gst_element_get_bus(Object) -> Object;
        fn gst_element_set_state(Object, c_int) -> c_int;
        fn gst_element_seek_simple(Object, c_int, c_int, i64) -> c_int;
        fn gst_element_query_duration(Object, c_int, *mut i64) -> c_int;
        fn gst_bus_pop_filtered(Object, c_int) -> Object;
        fn gst_object_unref(Object) -> ();
        fn gst_mini_object_unref(Object) -> ();
        fn gst_buffer_new_allocate(Object, usize, *mut c_void) -> Object;
        fn gst_buffer_fill(Object, usize, *const c_void, usize) -> usize;
        fn gst_buffer_extract(Object, usize, *mut c_void, usize) -> usize;
        fn gst_buffer_get_size(Object) -> usize;
        fn gst_sample_get_buffer(Object) -> *const Buffer;
        fn gst_sample_get_caps(Object) -> Object;
        fn gst_sample_get_segment(Object) -> *const Segment;
        fn gst_caps_get_structure(Object, u32) -> Object;
        fn gst_structure_get_int(Object, *const c_char, *mut c_int) -> c_int;
    }
}

library! {
    App c"libgstapp-1.0.so.0" {
        fn gst_app_src_set_callbacks(Object, *const Callbacks, *mut c_void, *mut c_void) -> ();
        fn gst_app_src_push_buffer(Object, Object) -> c_int;
        fn gst_app_src_end_of_stream(Object) -> c_int;
        fn gst_app_sink_try_pull_sample(Object, u64) -> Object;
        fn gst_app_sink_is_eos(Object) -> c_int;
    }
}

/// The beginning of `GstBuffer`.
#[repr(C)]
struct Buffer {
    kind: usize,
    counts: [c_int; 3],
    functions: [*mut c_void; 3],
    private: c_int,
    more: *mut c_void,
    pool: *mut c_void,
    /// When it begins, in nanoseconds.
    time: u64,
}

/// The beginning of `GstSegment`: which part of the recording is played.
#[repr(C)]
struct Segment {
    flags: c_int,
    rate: f64,
    applied_rate: f64,
    format: c_int,
    base: u64,
    offset: u64,
    start: u64,
    stop: u64,
    /// Where `start` is in the recording.
    time: u64,
}

#[repr(C)]
struct Callbacks {
    need: unsafe extern "C" fn(Object, u32, *mut c_void),
    enough: unsafe extern "C" fn(Object, *mut c_void),
    seek: unsafe extern "C" fn(Object, u64, *mut c_void) -> c_int,
    reserved: [*mut c_void; 4],
}

/// No time.
const NONE: u64 = u64::MAX;
/// States of a pipeline.
const NOTHING: c_int = 1;
const PLAYING: c_int = 4;
/// Counting in nanoseconds.
const TIME: c_int = 3;
/// Forget what was decoded, and find the exact place.
const FLUSH_AND_EXACT: c_int = 1 | 2;
/// The kind of message.
const ERROR: c_int = 2;

/// The file, for the threads of GStreamer.
struct Feed {
    core: &'static Core,
    app: &'static App,
    file: Mutex<File>,
}

struct File {
    input: Box<dyn Input>,
    at: u64,
    problem: Option<io::Error>,
}

/// GStreamer wants so many of the next bytes.
unsafe extern "C" fn need(source: Object, count: u32, feed: *mut c_void) {
    /// How much it gets if it doesn't say what it wants, and the most that it gets.
    const USUAL: usize = 64 * 1024;
    const MOST: usize = 16 * 1024 * 1024;
    // SAFETY: this was given with the function, and lives until the pipeline is gone.
    let feed = unsafe { &*feed.cast::<Feed>() };
    let mut file = feed.file.lock().unwrap_or_else(PoisonError::into_inner);
    let file = &mut *file;
    let count = match count {
        0 | u32::MAX => USUAL,
        count => (count as usize).min(MOST),
    };
    // A file may claim to have a large part that isn't there.
    let rest = file.input.length().map(|all| all.saturating_sub(file.at));
    let count = rest.map_or(count, |rest| {
        count.min(usize::try_from(rest).unwrap_or(usize::MAX))
    });
    let mut bytes = vec![0; count];
    let mut read = 0;
    while read < count && file.problem.is_none() {
        match file.input.read_at(file.at, &mut bytes[read..]) {
            Ok(0) => break,
            Ok(new) => {
                let new = new.min(count - read);
                read += new;
                file.at += new as u64;
            }
            Err(error) => file.problem = Some(error),
        }
    }
    // SAFETY: the source lives, and the buffer is given to it.
    unsafe {
        if read == 0 {
            (feed.app.gst_app_src_end_of_stream)(source);
            return;
        }
        let buffer = (feed.core.gst_buffer_new_allocate)(null_mut(), read, null_mut());
        if buffer.is_null() {
            (feed.app.gst_app_src_end_of_stream)(source);
            return;
        }
        (feed.core.gst_buffer_fill)(buffer, 0, bytes.as_ptr().cast(), read);
        (feed.app.gst_app_src_push_buffer)(source, buffer);
    }
}

unsafe extern "C" fn enough(_: Object, _: *mut c_void) {}

/// The next bytes come from another place.
unsafe extern "C" fn seek(_: Object, at: u64, feed: *mut c_void) -> c_int {
    // SAFETY: as above.
    let feed = unsafe { &*feed.cast::<Feed>() };
    feed.file.lock().unwrap_or_else(PoisonError::into_inner).at = at;
    1
}

/// Some decoded frames.
struct Part {
    /// The first of them, counted from the beginning.
    frame: u64,
    samples: Vec<f32>,
    rate: u32,
    channels: u8,
}

struct Pipeline {
    core: &'static Core,
    app: &'static App,
    object: Object,
    source: Object,
    sink: Object,
    bus: Object,
    feed: *mut Feed,
    /// What was decoded to know what is in the file, or where a jump went.
    next: Option<Part>,
    /// Where the first part after a jump ended.
    end: Option<u64>,
    rate: u32,
    channels: u8,
}

// SAFETY: the objects may be used from any thread, and only one has them.
unsafe impl Send for Pipeline {}

pub(super) fn open(input: Box<dyn Input>) -> Result<Stream, Error> {
    let pipeline = Pipeline::new(input)?;
    let mut length = 0;
    // SAFETY: the pipeline lives, and the pointer is valid.
    let is_known = unsafe {
        (pipeline.core.gst_element_query_duration)(pipeline.object, TIME, &mut length) != 0
    };
    let frames = is_known
        .then_some(length)
        .and_then(|length| u64::try_from(length).ok())
        .map(|length| frame_at(length, pipeline.rate));
    Ok(Stream {
        info: Info {
            format: Format::Other,
            rate: pipeline.rate,
            channels: pipeline.channels,
            frames,
        },
        delay: 0,
        is_exact: false,
        decode: Box::new(pipeline),
    })
}

impl Pipeline {
    /// Decodes from the beginning.
    fn new(mut input: Box<dyn Input>) -> Result<Self, Error> {
        let (Some(core), Some(app)) = (Core::get(), App::get()) else {
            return Err(Error::Unknown);
        };
        // Without a length, nobody can look for something at the end.
        let (size, kind) = match input.length() {
            Some(size) => (size.to_string(), "random-access"),
            None => ("-1".to_owned(), "seekable"),
        };
        let format = if cfg!(target_endian = "little") {
            "F32LE"
        } else {
            "F32BE"
        };
        // Pictures and films in the file aren't decoded.
        let parts = format!(
            "appsrc name=in format=bytes size={size} stream-type={kind} ! decodebin caps=audio/x-raw expose-all-streams=false \
             ! audioconvert ! audio/x-raw,format={format},layout=interleaved ! appsink name=out sync=false max-buffers=4\0"
        );
        let parts = CStr::from_bytes_with_nul(parts.as_bytes()).map_err(|_| Error::Unknown)?;
        // SAFETY: the arguments are as the documentation says: nothing where that is allowed, and names that end with 0. What
        // it gives is taken back in `drop`.
        let mut this = unsafe {
            if (core.gst_init_check)(null_mut(), null_mut(), null_mut()) == 0 {
                return Err(Error::Unknown);
            }
            let object = (core.gst_parse_launch)(parts.as_ptr(), null_mut());
            if object.is_null() {
                return Err(Error::Unknown);
            }
            let file = File {
                input,
                at: 0,
                problem: None,
            };
            let feed = Feed {
                core,
                app,
                file: Mutex::new(file),
            };
            Self {
                core,
                app,
                object,
                source: (core.gst_bin_get_by_name)(object, c"in".as_ptr()),
                sink: (core.gst_bin_get_by_name)(object, c"out".as_ptr()),
                bus: (core.gst_element_get_bus)(object),
                feed: Box::into_raw(Box::new(feed)),
                next: None,
                end: None,
                rate: 0,
                channels: 0,
            }
        };
        if this.source.is_null() || this.sink.is_null() || this.bus.is_null() {
            return Err(Error::Unknown);
        }
        let callbacks = Callbacks {
            need,
            enough,
            seek,
            reserved: [null_mut(); 4],
        };
        // SAFETY: the functions and what they get live longer than the pipeline, which copies the table.
        unsafe {
            (app.gst_app_src_set_callbacks)(this.source, &callbacks, this.feed.cast(), null_mut());
            (core.gst_element_set_state)(this.object, PLAYING);
        }
        let Some(first) = this.pull()? else {
            return Err(Error::Damaged("there is no sound in it"));
        };
        (this.rate, this.channels) = (first.rate, first.channels);
        this.next = Some(first);
        Ok(this)
    }

    /// Ends it, and gives the file back.
    fn take_input(&mut self) -> Box<dyn Input> {
        // SAFETY: the pipeline and the feed live, and nobody uses the feed once nothing runs any more.
        unsafe {
            (self.core.gst_element_set_state)(self.object, NOTHING);
            let mut file = (*self.feed)
                .file
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut file.input, Box::new(&[][..]))
        }
    }

    /// Where the next bytes come from, or nothing while it waits for the disk or the network.
    fn place(&self) -> Option<u64> {
        // SAFETY: the feed lives as long as the pipeline.
        let file = unsafe { (*self.feed).file.try_lock() };
        file.ok().map(|file| file.at)
    }

    /// The next frames, or nothing at the end.
    fn pull(&mut self) -> Result<Option<Part>, Error> {
        /// In nanoseconds, and how often.
        const PATIENCE: u64 = 50_000_000;
        const TIMES: u32 = 100;
        let mut place = None;
        let mut idle = 0;
        loop {
            // SAFETY: the sink lives, and the sample belongs to this function.
            let sample = unsafe { (self.app.gst_app_sink_try_pull_sample)(self.sink, PATIENCE) };
            if !sample.is_null() {
                // SAFETY: it is one, and it isn't used after it is given back.
                let part = unsafe {
                    let part = self.part(sample);
                    (self.core.gst_mini_object_unref)(sample);
                    part
                };
                match part {
                    Some(part) if part.samples.is_empty() => continue,
                    Some(part) => return Ok(Some(part)),
                    None => return Err(Error::Unsupported),
                }
            }
            // SAFETY: the bus lives, and the message belongs to this function.
            let message = unsafe { (self.core.gst_bus_pop_filtered)(self.bus, ERROR) };
            let is_error = !message.is_null();
            if is_error {
                // SAFETY: it isn't used any more.
                unsafe { (self.core.gst_mini_object_unref)(message) };
            }
            // SAFETY: the sink lives, and so does the feed.
            let (is_at_end, feed) =
                unsafe { ((self.app.gst_app_sink_is_eos)(self.sink) != 0, &*self.feed) };
            if is_error || is_at_end {
                let mut file = feed.file.lock().unwrap_or_else(PoisonError::into_inner);
                return match file.problem.take() {
                    Some(problem) => Err(Error::Input(problem)),
                    // A part is missing for this kind of file, or nobody knows it.
                    None if self.rate == 0 => Err(Error::Unsupported),
                    None => Ok(None),
                };
            }
            // It has all that it wanted and yet does nothing: a strange file has confused it.
            let now = self.place();
            idle = if now.is_some() && now == place {
                idle + 1
            } else {
                0
            };
            place = now;
            if idle == TIMES {
                return Err(Error::Unsupported);
            }
        }
    }

    /// Takes what is in a sample.
    ///
    /// # Safety
    /// It must be a sample of this pipeline.
    unsafe fn part(&self, sample: Object) -> Option<Part> {
        let core = self.core;
        // SAFETY: a sample of the sink has all of these, and they live as long as it does.
        unsafe {
            let structure = (core.gst_caps_get_structure)((core.gst_sample_get_caps)(sample), 0);
            let number = |name: &CStr| {
                let mut value = 0;
                let is_there =
                    (core.gst_structure_get_int)(structure, name.as_ptr(), &mut value) != 0;
                is_there.then_some(value)
            };
            let rate = u32::try_from(number(c"rate")?)
                .ok()
                .filter(|rate| *rate > 0)?;
            let channels = u8::try_from(number(c"channels")?).ok().filter(|c| *c > 0)?;
            if self.rate != 0 && (rate, channels) != (self.rate, self.channels) {
                return None;
            }
            let buffer = (core.gst_sample_get_buffer)(sample);
            let size = size_of::<f32>() * usize::from(channels);
            let count = (core.gst_buffer_get_size)(buffer.cast_mut().cast()) / size;
            let mut samples = vec![0.0_f32; count * usize::from(channels)];
            let bytes = count * size;
            (core.gst_buffer_extract)(
                buffer.cast_mut().cast(),
                0,
                samples.as_mut_ptr().cast(),
                bytes,
            );
            // The part of the recording that is to be heard doesn't end where a block ends.
            let segment = &*(core.gst_sample_get_segment)(sample);
            let time = match (*buffer).time {
                NONE => segment.start,
                time => time,
            };
            let before = frame_at(segment.start.saturating_sub(time), rate);
            let before = usize::try_from(before).unwrap_or(usize::MAX).min(count);
            let after = match segment.stop {
                NONE => count,
                stop => {
                    let heard = frame_at(stop.saturating_sub(time), rate);
                    usize::try_from(heard).unwrap_or(usize::MAX).min(count)
                }
            };
            samples.truncate(after.max(before) * usize::from(channels));
            samples.drain(..before * usize::from(channels));
            let start = time.max(segment.start) - segment.start;
            Some(Part {
                frame: frame_at(start.saturating_add(segment.time), rate),
                samples,
                rate,
                channels,
            })
        }
    }
}

/// The frame at a time in nanoseconds.
fn frame_at(nanoseconds: u64, rate: u32) -> u64 {
    let frame = (u128::from(nanoseconds) * u128::from(rate) + 500_000_000) / 1_000_000_000;
    u64::try_from(frame).unwrap_or(u64::MAX)
}

/// When a frame begins, in nanoseconds.
fn time_of(frame: u64, rate: u32) -> u64 {
    let time = (u128::from(frame) * 1_000_000_000).div_ceil(u128::from(rate));
    u64::try_from(time).unwrap_or(u64::MAX)
}

impl Decode for Pipeline {
    fn next(&mut self, _: &mut Reader, out: &mut Vec<f32>) -> Result<bool, Error> {
        let channels = usize::from(self.channels);
        if let Some(first) = self.next.take() {
            self.end = Some(first.frame + (first.samples.len() / channels) as u64);
            out.extend(first.samples);
            return Ok(true);
        }
        let Some(part) = self.pull()? else {
            return Ok(false);
        };
        // GStreamer rounds times when it cuts the first part, which can then have one frame too many.
        let is_twice = self.end.take() == Some(part.frame + 1);
        let from = if is_twice { channels } else { 0 };
        out.extend_from_slice(&part.samples[from.min(part.samples.len())..]);
        Ok(true)
    }

    fn seek(&mut self, _: &mut Reader, frame: u64) -> Result<u64, Error> {
        // What is decoded first after a jump misses what came before it, by up to 80 ms in Opus. So it begins earlier, and that
        // part isn't heard.
        let frame = frame.saturating_sub(u64::from(self.rate / 10));
        self.next = None;
        if frame == 0 {
            // Some decoders keep what they heard before a jump, and before the beginning there is nothing to drop.
            let new = Self::new(self.take_input())?;
            *self = new;
            return Ok(self.next.as_ref().map_or(0, |part| part.frame));
        }
        let time = i64::try_from(time_of(frame, self.rate)).unwrap_or(i64::MAX);
        // SAFETY: the pipeline lives.
        let is_there = unsafe {
            (self.core.gst_element_seek_simple)(self.object, TIME, FLUSH_AND_EXACT, time)
        } != 0;
        if !is_there {
            return Err(Error::Unsupported);
        }
        self.next = self.pull()?;
        Ok(self.next.as_ref().map_or(frame, |part| part.frame))
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        // SAFETY: once nothing runs any more, nobody uses the feed. The objects belong to this, and nothing isn't one.
        unsafe {
            (self.core.gst_element_set_state)(self.object, NOTHING);
            for object in [self.source, self.sink, self.bus, self.object] {
                if !object.is_null() {
                    (self.core.gst_object_unref)(object);
                }
            }
            drop(Box::from_raw(self.feed));
        }
    }
}
