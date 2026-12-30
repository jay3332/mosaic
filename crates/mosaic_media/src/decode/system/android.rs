//! `AMediaExtractor` and `AMediaCodec`, which read from a program's own bytes from Android 9 on.

#[cfg(feature = "picture")]
pub(crate) mod pictures;

use std::ffi::{CStr, c_char, c_long, c_void};
use std::io;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, PoisonError};

use super::{Error, Input, Part, Parts, Stream, fill, stream};
use crate::dl::library;

type Object = *mut c_void;
type ReadAt = unsafe extern "C" fn(*mut c_void, i64, *mut c_void, usize) -> isize;
type GetSize = unsafe extern "C" fn(*mut c_void) -> isize;
type Close = unsafe extern "C" fn(*mut c_void);

library! {
    Media c"libmediandk.so" {
        fn AMediaDataSource_new() -> Object;
        fn AMediaDataSource_delete(Object);
        fn AMediaDataSource_setUserdata(Object, *mut c_void);
        fn AMediaDataSource_setReadAt(Object, ReadAt);
        fn AMediaDataSource_setGetSize(Object, GetSize);
        fn AMediaDataSource_setClose(Object, Close);
        fn AMediaExtractor_new() -> Object;
        fn AMediaExtractor_delete(Object) -> i32;
        fn AMediaExtractor_setDataSourceCustom(Object, Object) -> i32;
        fn AMediaExtractor_getTrackCount(Object) -> usize;
        fn AMediaExtractor_getTrackFormat(Object, usize) -> Object;
        fn AMediaExtractor_selectTrack(Object, usize) -> i32;
        fn AMediaExtractor_readSampleData(Object, *mut u8, usize) -> isize;
        fn AMediaExtractor_getSampleTime(Object) -> i64;
        fn AMediaExtractor_advance(Object) -> bool;
        fn AMediaExtractor_seekTo(Object, i64, i32) -> i32;
        fn AMediaFormat_delete(Object) -> i32;
        fn AMediaFormat_getInt32(Object, *const c_char, *mut i32) -> bool;
        fn AMediaFormat_getInt64(Object, *const c_char, *mut i64) -> bool;
        fn AMediaFormat_getString(Object, *const c_char, *mut *const c_char) -> bool;
        fn AMediaFormat_setInt32(Object, *const c_char, i32);
        fn AMediaCodec_createDecoderByType(*const c_char) -> Object;
        fn AMediaCodec_delete(Object) -> i32;
        fn AMediaCodec_configure(Object, Object, *mut c_void, *mut c_void, u32) -> i32;
        fn AMediaCodec_start(Object) -> i32;
        fn AMediaCodec_stop(Object) -> i32;
        fn AMediaCodec_flush(Object) -> i32;
        fn AMediaCodec_dequeueInputBuffer(Object, i64) -> isize;
        fn AMediaCodec_getInputBuffer(Object, usize, *mut usize) -> *mut u8;
        fn AMediaCodec_queueInputBuffer(Object, usize, c_long, usize, u64, u32) -> i32;
        fn AMediaCodec_dequeueOutputBuffer(Object, *mut About, i64) -> isize;
        fn AMediaCodec_getOutputBuffer(Object, usize, *mut usize) -> *mut u8;
        fn AMediaCodec_getOutputFormat(Object) -> Object;
        fn AMediaCodec_releaseOutputBuffer(Object, usize, bool) -> i32;
    }
}

/// `AMediaCodecBufferInfo`.
#[repr(C)]
#[derive(Default)]
struct About {
    offset: i32,
    size: i32,
    /// In millionths of a second, as all times here.
    time: i64,
    flags: u32,
}

const ENDED: u32 = 4;
const LATER: isize = -1;
const OTHER_FORMAT: isize = -2;
const OTHER_BUFFERS: isize = -3;
/// To the last place at or before the time from which something can be decoded.
const BEFORE: i32 = 0;

const ENCODING: &CStr = c"pcm-encoding";
const SHORTS: i32 = 2;
const FLOATS: i32 = 4;

/// The file, for the threads of the system.
struct Bytes(Mutex<File>);

struct File {
    input: Box<dyn Input>,
    problem: Option<io::Error>,
}

unsafe extern "C" fn read(bytes: *mut c_void, at: i64, into: *mut c_void, size: usize) -> isize {
    if size == 0 {
        return 0;
    }
    // SAFETY: this was given with the function, and lives until the extractor is gone. The memory has this size and any
    // content.
    let (bytes, into) = unsafe {
        into.write_bytes(0, size);
        (
            &*bytes.cast::<Bytes>(),
            std::slice::from_raw_parts_mut(into.cast::<u8>(), size),
        )
    };
    let Ok(at) = u64::try_from(at) else {
        return -1;
    };
    let mut file = bytes.0.lock().unwrap_or_else(PoisonError::into_inner);
    let file = &mut *file;
    match fill(&mut *file.input, &mut file.problem, at, into) {
        Some(count @ 1..) => count as isize,
        _ => -1,
    }
}

unsafe extern "C" fn size(bytes: *mut c_void) -> isize {
    // SAFETY: as above.
    let bytes = unsafe { &*bytes.cast::<Bytes>() };
    let mut file = bytes.0.lock().unwrap_or_else(PoisonError::into_inner);
    let length = file.input.length();
    length.map_or(-1, |length| isize::try_from(length).unwrap_or(isize::MAX))
}

/// What it uses goes when the decoder does.
unsafe extern "C" fn close(_: *mut c_void) {}

struct Codec {
    media: &'static Media,
    bytes: *mut Bytes,
    source: Object,
    extractor: Object,
    codec: Object,
    /// What was decoded to know the format.
    next: Option<Part>,
    rate: u32,
    channels: u8,
    is_float: bool,
    /// Whether the decoder has everything of the file.
    is_fed: bool,
    is_over: bool,
}

// SAFETY: the objects may be used from any thread, and only one has them.
unsafe impl Send for Codec {}

pub(super) fn open(input: Box<dyn Input>) -> Result<Stream, Error> {
    let (codec, length) = Codec::new(input)?;
    let frames = length.map(|length| codec.frame_at(length).unsigned_abs());
    let (rate, channels) = (codec.rate, codec.channels);
    stream(codec, rate, channels, frames)
}

impl Codec {
    /// Decodes from the beginning. Also gives how long it is, in millionths of a second.
    fn new(input: Box<dyn Input>) -> Result<(Self, Option<i64>), Error> {
        let media = Media::get().ok_or(Error::Unsupported)?;
        let file = File {
            input,
            problem: None,
        };
        // SAFETY: the functions exist, and what they give is taken back in `drop`.
        let mut this = unsafe {
            Self {
                media,
                bytes: Box::into_raw(Box::new(Bytes(Mutex::new(file)))),
                source: (media.AMediaDataSource_new)(),
                extractor: (media.AMediaExtractor_new)(),
                codec: null_mut(),
                next: None,
                rate: 0,
                channels: 0,
                is_float: false,
                is_fed: false,
                is_over: false,
            }
        };
        if this.source.is_null() || this.extractor.is_null() {
            return Err(Error::Unsupported);
        }
        // SAFETY: the objects live, and what the functions get lives longer than the extractor.
        let count = unsafe {
            (media.AMediaDataSource_setUserdata)(this.source, this.bytes.cast());
            (media.AMediaDataSource_setReadAt)(this.source, read);
            (media.AMediaDataSource_setGetSize)(this.source, size);
            (media.AMediaDataSource_setClose)(this.source, close);
            if (media.AMediaExtractor_setDataSourceCustom)(this.extractor, this.source) != 0 {
                return Err(this.problem().unwrap_or(Error::Unsupported));
            }
            (media.AMediaExtractor_getTrackCount)(this.extractor)
        };
        for track in 0..count {
            // SAFETY: the extractor lives and has this track.
            let format = unsafe { (media.AMediaExtractor_getTrackFormat)(this.extractor, track) };
            if format.is_null() {
                continue;
            }
            let format = Facts { media, format };
            // Films in the file aren't decoded.
            let is_sound = format
                .text(c"mime")
                .is_some_and(|kind| kind.to_bytes().starts_with(b"audio/"));
            if !is_sound {
                continue;
            }
            // SAFETY: as above.
            unsafe { (media.AMediaExtractor_selectTrack)(this.extractor, track) };
            this.begin(&format)?;
            let Some(mut first) = this.decode()? else {
                return Err(Error::Damaged("there is no sound in it"));
            };
            // What the encoder added in front is already gone, but the time is still that of the whole block.
            if let Some(delay) = format.number(c"encoder-delay").map(i64::from)
                && (0..1024).contains(&(delay - first.frame))
            {
                first.frame = delay;
            }
            this.next = Some(first);
            let length = format.long(c"durationUs").filter(|length| *length > 0);
            return Ok((this, length));
        }
        Err(this.problem().unwrap_or(Error::Unsupported))
    }

    /// Starts a decoder for a track.
    fn begin(&mut self, format: &Facts) -> Result<(), Error> {
        let media = self.media;
        let kind = format.text(c"mime").ok_or(Error::Unsupported)?;
        // Some decoders only know whole numbers and refuse everything else.
        for encoding in [FLOATS, SHORTS] {
            // SAFETY: the format lives, the names end with 0, and nothing is allowed for the picture and the key.
            unsafe {
                (media.AMediaFormat_setInt32)(format.format, ENCODING.as_ptr(), encoding);
                self.codec = (media.AMediaCodec_createDecoderByType)(kind.as_ptr());
                if self.codec.is_null() {
                    return Err(Error::Unsupported);
                }
                let configure = media.AMediaCodec_configure;
                if configure(self.codec, format.format, null_mut(), null_mut(), 0) == 0
                    && (media.AMediaCodec_start)(self.codec) == 0
                {
                    return Ok(());
                }
                (media.AMediaCodec_delete)(self.codec);
                self.codec = null_mut();
            }
        }
        Err(Error::Unsupported)
    }

    /// Gives the decoder more of the file, if it takes some.
    fn feed(&mut self) -> bool {
        let media = self.media;
        if self.is_fed {
            return false;
        }
        // SAFETY: the codec and the extractor live. A buffer that was given may be written until it is given back.
        unsafe {
            let at = (media.AMediaCodec_dequeueInputBuffer)(self.codec, 0);
            let Ok(at) = usize::try_from(at) else {
                return false;
            };
            let mut size = 0;
            let buffer = (media.AMediaCodec_getInputBuffer)(self.codec, at, &mut size);
            let count = if buffer.is_null() {
                -1
            } else {
                (media.AMediaExtractor_readSampleData)(self.extractor, buffer, size)
            };
            let queue = media.AMediaCodec_queueInputBuffer;
            if let Ok(count) = usize::try_from(count) {
                let time = (media.AMediaExtractor_getSampleTime)(self.extractor);
                queue(self.codec, at, 0, count, time.cast_unsigned(), 0);
                (media.AMediaExtractor_advance)(self.extractor);
            } else {
                queue(self.codec, at, 0, 0, 0, ENDED);
                self.is_fed = true;
            }
        }
        true
    }

    fn decode(&mut self) -> Result<Option<Part>, Error> {
        /// In millionths of a second, and how often.
        const PATIENCE: i64 = 10_000;
        const TIMES: u32 = 500;
        let media = self.media;
        let mut idle = 0;
        while !self.is_over {
            let is_fed = self.feed();
            let mut about = About::default();
            // SAFETY: the codec lives, and the pointer is valid.
            let at = unsafe {
                (media.AMediaCodec_dequeueOutputBuffer)(self.codec, &mut about, PATIENCE)
            };
            match at {
                0.. => {
                    let at = at.unsigned_abs();
                    self.is_over = about.flags & ENDED != 0;
                    let samples = self.samples(at, &about);
                    // SAFETY: the buffer was given and isn't used any more.
                    unsafe { (media.AMediaCodec_releaseOutputBuffer)(self.codec, at, false) };
                    let samples = samples?;
                    if !samples.is_empty() {
                        let frame = self.frame_at(about.time);
                        return Ok(Some(Part { frame, samples }));
                    }
                    idle = 0;
                }
                OTHER_FORMAT => {
                    self.look()?;
                    idle = 0;
                }
                OTHER_BUFFERS => {}
                LATER => {
                    idle = if is_fed { 0 } else { idle + 1 };
                    if idle == TIMES {
                        return Err(Error::Unsupported);
                    }
                }
                // A damaged end is an end.
                _ => self.is_over = true,
            }
        }
        match self.problem() {
            Some(problem) => Err(problem),
            None if self.rate == 0 => Err(Error::Unsupported),
            None => Ok(None),
        }
    }

    /// Asks what comes out.
    fn look(&mut self) -> Result<(), Error> {
        // SAFETY: the codec lives.
        let format = unsafe { (self.media.AMediaCodec_getOutputFormat)(self.codec) };
        if format.is_null() {
            return Err(Error::Unsupported);
        }
        let format = Facts {
            media: self.media,
            format,
        };
        let number = |name| format.number(name).filter(|number| *number > 0);
        let rate = number(c"sample-rate").map(i32::unsigned_abs);
        let channels = number(c"channel-count").and_then(|channels| u8::try_from(channels).ok());
        let (Some(rate), Some(channels)) = (rate, channels) else {
            return Err(Error::Unsupported);
        };
        self.is_float = match format.number(ENCODING) {
            None | Some(SHORTS) => false,
            Some(FLOATS) => true,
            _ => return Err(Error::Unsupported),
        };
        if self.rate != 0 && (rate, channels) != (self.rate, self.channels) {
            return Err(Error::Unsupported);
        }
        (self.rate, self.channels) = (rate, channels);
        Ok(())
    }

    /// What is in a buffer.
    fn samples(&mut self, at: usize, about: &About) -> Result<Vec<f32>, Error> {
        if about.size <= 0 {
            return Ok(Vec::new());
        }
        if self.rate == 0 {
            self.look()?;
        }
        let mut size = 0;
        // SAFETY: the codec lives, and the buffer was given and is there until it is given back.
        let bytes = unsafe {
            let buffer = (self.media.AMediaCodec_getOutputBuffer)(self.codec, at, &mut size);
            if buffer.is_null() {
                return Err(Error::Unsupported);
            }
            std::slice::from_raw_parts(buffer, size)
        };
        let start = usize::try_from(about.offset).unwrap_or(0);
        let end = start.saturating_add(about.size.unsigned_abs() as usize);
        // Old versions give a buffer of only the size that is used.
        let bytes = bytes.get(start..end).unwrap_or(bytes);
        let mut samples: Vec<f32> = if self.is_float {
            let (all, _) = bytes.as_chunks();
            all.iter()
                .map(|sample| f32::from_ne_bytes(*sample))
                .collect()
        } else {
            let (all, _) = bytes.as_chunks();
            all.iter()
                .map(|sample| f32::from(i16::from_ne_bytes(*sample)) / 32768.0)
                .collect()
        };
        samples.truncate(samples.len() / usize::from(self.channels) * usize::from(self.channels));
        Ok(samples)
    }

    fn frame_at(&self, time: i64) -> i64 {
        let frame = (i128::from(time) * i128::from(self.rate) + 500_000).div_euclid(1_000_000);
        i64::try_from(frame).unwrap_or(i64::MAX)
    }

    fn file(&self) -> std::sync::MutexGuard<'_, File> {
        // SAFETY: it lives as long as this.
        let bytes = unsafe { &*self.bytes };
        bytes.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the disk or the network said.
    fn problem(&self) -> Option<Error> {
        self.file().problem.take().map(Error::Input)
    }
}

impl Parts for Codec {
    fn pull(&mut self) -> Result<Option<Part>, Error> {
        match self.next.take() {
            Some(part) => Ok(Some(part)),
            None => self.decode(),
        }
    }

    fn jump(&mut self, frame: i64) -> Result<(), Error> {
        if frame <= 0 {
            // Only a new decoder leaves out what the encoder added in front.
            let input = std::mem::replace(&mut self.file().input, Box::new(&[][..]));
            *self = Self::new(input)?.0;
            return Ok(());
        }
        let time = i128::from(frame) * 1_000_000 / i128::from(self.rate);
        let time = i64::try_from(time).unwrap_or(i64::MAX);
        // SAFETY: the extractor and the codec live.
        let is_there = unsafe {
            (self.media.AMediaExtractor_seekTo)(self.extractor, time, BEFORE) == 0
                && (self.media.AMediaCodec_flush)(self.codec) == 0
        };
        if !is_there {
            return Err(self.problem().unwrap_or(Error::Unsupported));
        }
        self.next = None;
        self.is_fed = false;
        self.is_over = false;
        Ok(())
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        let media = self.media;
        // SAFETY: once the extractor is gone, nobody uses the source, and then nobody uses the bytes.
        unsafe {
            if !self.codec.is_null() {
                (media.AMediaCodec_stop)(self.codec);
                (media.AMediaCodec_delete)(self.codec);
            }
            if !self.extractor.is_null() {
                (media.AMediaExtractor_delete)(self.extractor);
            }
            if !self.source.is_null() {
                (media.AMediaDataSource_delete)(self.source);
            }
            drop(Box::from_raw(self.bytes));
        }
    }
}

/// What the system says about a track or about what comes out.
struct Facts {
    media: &'static Media,
    format: Object,
}

impl Facts {
    fn number(&self, name: &CStr) -> Option<i32> {
        let mut value = 0;
        // SAFETY: the format lives, and the pointers are valid.
        unsafe { (self.media.AMediaFormat_getInt32)(self.format, name.as_ptr(), &mut value) }
            .then_some(value)
    }

    fn long(&self, name: &CStr) -> Option<i64> {
        let mut value = 0;
        // SAFETY: the format lives, and the pointers are valid.
        unsafe { (self.media.AMediaFormat_getInt64)(self.format, name.as_ptr(), &mut value) }
            .then_some(value)
    }

    fn text(&self, name: &CStr) -> Option<&CStr> {
        let mut value = null();
        // SAFETY: the format lives, and the pointers are valid. The text lives until the next one is asked for, and nobody
        // asks for two.
        unsafe {
            let is_there =
                (self.media.AMediaFormat_getString)(self.format, name.as_ptr(), &mut value);
            (is_there && !value.is_null()).then(|| CStr::from_ptr(value))
        }
    }
}

impl Drop for Facts {
    fn drop(&mut self) {
        // SAFETY: the format belongs to this.
        unsafe { (self.media.AMediaFormat_delete)(self.format) };
    }
}
