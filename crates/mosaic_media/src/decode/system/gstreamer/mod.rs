//! GStreamer, which most desktops on Linux have, with the parts that the person has installed.

#[cfg(any(feature = "picture", feature = "camera"))]
pub(crate) mod pictures;

use std::ffi::{CStr, c_char, c_int, c_void};
use std::io;
use std::ptr::null_mut;
use std::sync::{Mutex, PoisonError};

use super::{Error, Input, Part, Parts, Stream, stream};
use crate::dl::library;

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
        fn gst_structure_get_string(Object, *const c_char) -> *const c_char;
        fn gst_buffer_map(Object, *mut Map, c_int) -> c_int;
        fn gst_buffer_unmap(Object, *mut Map) -> ();
        fn gst_element_factory_find(*const c_char) -> Object;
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

/// `GstMapInfo`: the bytes of a buffer.
#[repr(C)]
struct Map {
    memory: *mut c_void,
    flags: c_int,
    data: *mut u8,
    size: usize,
    most: usize,
    user: [*mut c_void; 4],
    reserved: [*mut c_void; 4],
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

/// Some parts that work together, with a sink called `out`, and perhaps a source called `in`.
struct Pipe {
    core: &'static Core,
    app: &'static App,
    object: Object,
    source: Object,
    sink: Object,
    bus: Object,
    /// Nothing if there is no source.
    feed: *mut Feed,
}

// SAFETY: the objects may be used from any thread, and only one has them.
unsafe impl Send for Pipe {}

/// What a sink has.
enum Pulled {
    /// It belongs to whoever gets it.
    Sample(Object),
    End,
}

struct Pipeline {
    pipe: Pipe,
    /// What was decoded to know what is in the file.
    next: Option<Part>,
    /// Whether nothing has been given since the beginning or a jump.
    is_new: bool,
    /// Where the first part after that ended.
    end: Option<i64>,
    rate: u32,
    channels: u8,
}

pub(super) fn open(input: Box<dyn Input>) -> Result<Stream, Error> {
    let pipeline = Pipeline::new(input)?;
    let frames = pipeline
        .pipe
        .length()
        .map(|length| frame_at(length, pipeline.rate));
    let (rate, channels) = (pipeline.rate, pipeline.channels);
    stream(pipeline, rate, channels, frames)
}

/// What a source has to be told about its file.
fn source_for(input: &mut dyn Input) -> String {
    // Without a length, nobody can look for something at the end.
    let (size, kind) = match input.length() {
        Some(size) => (size.to_string(), "random-access"),
        None => ("-1".to_owned(), "seekable"),
    };
    format!("appsrc name=in format=bytes size={size} stream-type={kind}")
}

impl Pipe {
    /// Begins to work. `parts` ends with a zero.
    fn new(parts: &str, input: Option<Box<dyn Input>>) -> Result<Self, Error> {
        let (Some(core), Some(app)) = (Core::get(), App::get()) else {
            return Err(Error::Unknown);
        };
        let parts = CStr::from_bytes_with_nul(parts.as_bytes()).map_err(|_| Error::Unknown)?;
        // SAFETY: the arguments are as the documentation says: nothing where that is allowed, and names that end with 0. What
        // it gives is taken back in `drop`.
        let this = unsafe {
            if (core.gst_init_check)(null_mut(), null_mut(), null_mut()) == 0 {
                return Err(Error::Unknown);
            }
            let object = (core.gst_parse_launch)(parts.as_ptr(), null_mut());
            if object.is_null() {
                return Err(Error::Unknown);
            }
            let feed = input.map_or(null_mut(), |input| {
                let file = File {
                    input,
                    at: 0,
                    problem: None,
                };
                Box::into_raw(Box::new(Feed {
                    core,
                    app,
                    file: Mutex::new(file),
                }))
            });
            Self {
                core,
                app,
                object,
                source: if feed.is_null() {
                    null_mut()
                } else {
                    (core.gst_bin_get_by_name)(object, c"in".as_ptr())
                },
                sink: (core.gst_bin_get_by_name)(object, c"out".as_ptr()),
                bus: (core.gst_element_get_bus)(object),
                feed,
            }
        };
        if this.source.is_null() != this.feed.is_null() || this.sink.is_null() || this.bus.is_null()
        {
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
            if !this.feed.is_null() {
                let feed = this.feed.cast();
                (app.gst_app_src_set_callbacks)(this.source, &callbacks, feed, null_mut());
            }
            (core.gst_element_set_state)(this.object, PLAYING);
        }
        Ok(this)
    }

    /// In nanoseconds, if it is known.
    fn length(&self) -> Option<u64> {
        let mut length = 0;
        // SAFETY: the pipeline lives, and the pointer is valid.
        let is_known =
            unsafe { (self.core.gst_element_query_duration)(self.object, TIME, &mut length) != 0 };
        is_known.then(|| u64::try_from(length).ok()).flatten()
    }

    /// Goes on at a time in nanoseconds.
    fn jump(&self, time: u64) -> Result<(), Error> {
        let time = i64::try_from(time).unwrap_or(i64::MAX);
        // SAFETY: the pipeline lives.
        let is_there = unsafe {
            (self.core.gst_element_seek_simple)(self.object, TIME, FLUSH_AND_EXACT, time)
        } != 0;
        if is_there {
            Ok(())
        } else {
            Err(Error::Unsupported)
        }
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
        let feed = unsafe { self.feed.as_ref() }?;
        feed.file.try_lock().ok().map(|file| file.at)
    }

    /// The next sample. `is_known` says that there was one before.
    fn pull(&self, is_known: bool) -> Result<Pulled, Error> {
        /// In nanoseconds, and how often.
        const PATIENCE: u64 = 50_000_000;
        const TIMES: u32 = 100;
        let mut place = None;
        let mut idle = 0;
        loop {
            // SAFETY: the sink lives, and the sample belongs to whoever gets it.
            let sample = unsafe { (self.app.gst_app_sink_try_pull_sample)(self.sink, PATIENCE) };
            if !sample.is_null() {
                return Ok(Pulled::Sample(sample));
            }
            // SAFETY: the bus lives, and the message belongs to this function.
            let message = unsafe { (self.core.gst_bus_pop_filtered)(self.bus, ERROR) };
            let is_error = !message.is_null();
            if is_error {
                // SAFETY: it isn't used any more.
                unsafe { (self.core.gst_mini_object_unref)(message) };
            }
            // SAFETY: the sink lives.
            let is_at_end = unsafe { (self.app.gst_app_sink_is_eos)(self.sink) != 0 };
            if is_error || is_at_end {
                // SAFETY: the feed lives as long as the pipeline.
                let problem = unsafe { self.feed.as_ref() }.and_then(|feed| {
                    let mut file = feed.file.lock().unwrap_or_else(PoisonError::into_inner);
                    file.problem.take()
                });
                return match problem {
                    Some(problem) => Err(Error::Input(problem)),
                    // A part is missing for this kind of file, or nobody knows it.
                    None if !is_known => Err(Error::Unsupported),
                    None => Ok(Pulled::End),
                };
            }
            // It has all that it wanted and yet does nothing: a strange file has confused it.
            let now = self.place();
            idle = if self.feed.is_null() || now.is_some() && now == place {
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
}

impl Drop for Pipe {
    fn drop(&mut self) {
        // SAFETY: once nothing runs any more, nobody uses the feed. The objects belong to this, and nothing isn't one.
        unsafe {
            (self.core.gst_element_set_state)(self.object, NOTHING);
            for object in [self.source, self.sink, self.bus, self.object] {
                if !object.is_null() {
                    (self.core.gst_object_unref)(object);
                }
            }
            if !self.feed.is_null() {
                drop(Box::from_raw(self.feed));
            }
        }
    }
}

impl Pipeline {
    /// Decodes from the beginning.
    fn new(mut input: Box<dyn Input>) -> Result<Self, Error> {
        let format = if cfg!(target_endian = "little") {
            "F32LE"
        } else {
            "F32BE"
        };
        // Pictures and films in the file aren't decoded.
        let parts = format!(
            "{} ! decodebin caps=audio/x-raw expose-all-streams=false \
             ! audioconvert ! audio/x-raw,format={format},layout=interleaved ! appsink name=out sync=false max-buffers=4\0",
            source_for(&mut *input)
        );
        let mut this = Self {
            pipe: Pipe::new(&parts, Some(input))?,
            next: None,
            is_new: true,
            end: None,
            rate: 0,
            channels: 0,
        };
        let Some((first, rate, channels)) = this.decode()? else {
            return Err(Error::Damaged("there is no sound in it"));
        };
        (this.rate, this.channels) = (rate, channels);
        this.next = Some(first);
        Ok(this)
    }

    /// The next frames, or nothing at the end.
    fn decode(&mut self) -> Result<Option<(Part, u32, u8)>, Error> {
        loop {
            let Pulled::Sample(sample) = self.pipe.pull(self.rate != 0)? else {
                return Ok(None);
            };
            // SAFETY: it is one, and it isn't used after it is given back.
            let part = unsafe {
                let part = self.part(sample);
                (self.pipe.core.gst_mini_object_unref)(sample);
                part
            };
            match part {
                Some((part, ..)) if part.samples.is_empty() => {}
                Some(part) => return Ok(Some(part)),
                None => return Err(Error::Unsupported),
            }
        }
    }

    /// Takes what is in a sample, with its rate and its channels.
    ///
    /// # Safety
    /// It must be a sample of this pipeline.
    unsafe fn part(&self, sample: Object) -> Option<(Part, u32, u8)> {
        let core = self.pipe.core;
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
            let frame = frame_at(start.saturating_add(segment.time), rate);
            let part = Part {
                frame: i64::try_from(frame).ok()?,
                samples,
            };
            Some((part, rate, channels))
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

impl Parts for Pipeline {
    fn pull(&mut self) -> Result<Option<Part>, Error> {
        let part = match self.next.take() {
            Some(part) => Some(part),
            None => self.decode()?.map(|(part, _, _)| part),
        };
        let Some(mut part) = part else {
            return Ok(None);
        };
        let channels = usize::from(self.channels);
        if std::mem::take(&mut self.is_new) {
            let count = i64::try_from(part.samples.len() / channels).unwrap_or(i64::MAX);
            self.end = part.frame.checked_add(count);
        } else if self.end.take() == part.frame.checked_add(1) {
            // GStreamer rounds times when it cuts the first part, which can then have one frame too many.
            part.samples.drain(..channels.min(part.samples.len()));
            part.frame += 1;
        }
        Ok(Some(part))
    }

    fn jump(&mut self, frame: i64) -> Result<(), Error> {
        if frame <= 0 {
            // Some decoders keep what they heard before a jump, and before the beginning there is nothing to drop.
            *self = Self::new(self.pipe.take_input())?;
            return Ok(());
        }
        self.pipe.jump(time_of(frame.unsigned_abs(), self.rate))?;
        self.next = None;
        self.is_new = true;
        Ok(())
    }
}
