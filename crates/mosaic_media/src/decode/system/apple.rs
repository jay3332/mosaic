//! AudioToolbox, which reads all files that Apple's players read.

use std::ffi::c_void;
use std::io;
use std::ptr::null_mut;

use super::{Error, Input, Part, Parts, Stream, fill, stream, with_length};
use crate::apple::{Buffer, BufferList, Status, StreamDescription, code};

/// `AudioFileID`.
type File = *mut c_void;
/// `ExtAudioFileRef`, which decodes what is in a file.
type Reader = *mut c_void;

type Read = unsafe extern "C" fn(*mut c_void, i64, u32, *mut c_void, *mut u32) -> Status;
type Write = unsafe extern "C" fn(*mut c_void, i64, u32, *const c_void, *mut u32) -> Status;
type GetSize = unsafe extern "C" fn(*mut c_void) -> i64;
type SetSize = unsafe extern "C" fn(*mut c_void, i64) -> Status;

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioFileOpenWithCallbacks(
        data: *mut c_void,
        read: Read,
        write: Option<Write>,
        get_size: GetSize,
        set_size: Option<SetSize>,
        kind: u32,
        file: *mut File,
    ) -> Status;
    fn AudioFileClose(file: File) -> Status;
    fn ExtAudioFileWrapAudioFileID(file: File, is_for_writing: u8, reader: *mut Reader) -> Status;
    fn ExtAudioFileDispose(reader: Reader) -> Status;
    fn ExtAudioFileRead(reader: Reader, count: *mut u32, list: *mut BufferList) -> Status;
    fn ExtAudioFileSeek(reader: Reader, frame: i64) -> Status;
    fn ExtAudioFileGetProperty(
        reader: Reader,
        property: u32,
        size: *mut u32,
        value: *mut c_void,
    ) -> Status;
    fn ExtAudioFileSetProperty(
        reader: Reader,
        property: u32,
        size: u32,
        value: *const c_void,
    ) -> Status;
}

const FILE_FORMAT: u32 = code(b"ffmt");
const OUR_FORMAT: u32 = code(b"cfmt");
const OUR_LAYOUT: u32 = code(b"cclo");
const LENGTH: u32 = code(b"#frm");

/// `AudioChannelLayout` with a known order.
#[repr(C)]
struct Layout {
    tag: u32,
    bits: u32,
    count: u32,
    first: [u32; 5],
}

/// What the functions for reading get.
struct Bytes {
    input: Box<dyn Input>,
    length: u64,
    problem: Option<io::Error>,
}

unsafe extern "C" fn read(
    bytes: *mut c_void,
    at: i64,
    count: u32,
    into: *mut c_void,
    read: *mut u32,
) -> Status {
    /// Any error ends it.
    const FAILED: Status = -1;
    // SAFETY: this was given with the function, and only the thread that reads or opens the file comes here. The memory has
    // this size and any content.
    let (bytes, into) = unsafe {
        into.write_bytes(0, count as usize);
        (
            &mut *bytes.cast::<Bytes>(),
            std::slice::from_raw_parts_mut(into.cast::<u8>(), count as usize),
        )
    };
    let Ok(at) = u64::try_from(at) else {
        return FAILED;
    };
    let count = fill(&mut *bytes.input, &mut bytes.problem, at, into);
    // SAFETY: it is a valid pointer.
    unsafe { *read = count.unwrap_or(0) as u32 };
    if count.is_none() { FAILED } else { 0 }
}

unsafe extern "C" fn size(bytes: *mut c_void) -> i64 {
    // SAFETY: as above.
    let length = unsafe { (*bytes.cast::<Bytes>()).length };
    i64::try_from(length).unwrap_or(i64::MAX)
}

struct Recording {
    bytes: *mut Bytes,
    file: File,
    reader: Reader,
    channels: u8,
    /// How many there are in all, as far as the file says.
    frames: i64,
    /// The next frame.
    at: i64,
}

// SAFETY: the functions may be called from any thread, and only one has it.
unsafe impl Send for Recording {}

pub(super) fn open(input: Box<dyn Input>) -> Result<Stream, Error> {
    let mut input = with_length(input)?;
    let mut start = [0; 2];
    let count = input.read_at(0, &mut start).map_err(Error::Input)?;
    // Only the end of a name would say what AAC without a container is.
    let is_aac = count == 2 && start[0] == 0xff && start[1] & 0xf6 == 0xf0;
    let kind = if is_aac { code(b"adts") } else { 0 };
    let length = input.length().unwrap_or(0);
    let bytes = Bytes {
        input,
        length,
        problem: None,
    };
    let mut recording = Recording {
        bytes: Box::into_raw(Box::new(bytes)),
        file: null_mut(),
        reader: null_mut(),
        channels: 0,
        frames: 0,
        at: 0,
    };
    // SAFETY: the pointers are valid, and what the functions get lives until the file is closed.
    let is_open = unsafe {
        AudioFileOpenWithCallbacks(
            recording.bytes.cast(),
            read,
            None,
            size,
            None,
            kind,
            &mut recording.file,
        ) == 0
            && ExtAudioFileWrapAudioFileID(recording.file, 0, &mut recording.reader) == 0
    };
    if !is_open {
        return Err(recording.problem().unwrap_or(Error::Unsupported));
    }
    // SAFETY: this is the type of the property.
    let format = unsafe { recording.get::<StreamDescription>(FILE_FORMAT) };
    let format = format.ok_or(Error::Unsupported)?;
    let channels = u8::try_from(format.channels).unwrap_or(0);
    if !(1.0..=1e6).contains(&format.rate) || channels == 0 {
        return Err(Error::Unsupported);
    }
    let rate = format.rate as u32;
    recording.channels = channels;
    // SAFETY: these are the types of the properties.
    unsafe {
        let ours = StreamDescription::floats(rate, u32::from(channels));
        if !recording.set(OUR_FORMAT, &ours) {
            return Err(Error::Unsupported);
        }
        // Left, right, center, low, and then those behind. Without this, they come as they are in the file.
        let order = match channels {
            3 => 113,
            4 => 108,
            5 => 117,
            6 => 121,
            7 => 125,
            8 => 128,
            _ => 0,
        };
        if order != 0 {
            let layout = Layout {
                tag: order << 16 | u32::from(channels),
                bits: 0,
                count: 0,
                first: [0; 5],
            };
            recording.set(OUR_LAYOUT, &layout);
        }
    }
    // SAFETY: this is the type of the property.
    let frames = unsafe { recording.get::<i64>(LENGTH) };
    recording.frames = frames.unwrap_or(0);
    let frames = frames.and_then(|frames| u64::try_from(frames).ok());
    stream(recording, rate, channels, frames)
}

impl Recording {
    /// # Safety
    /// `T` must be what this property is.
    unsafe fn get<T: Default>(&self, property: u32) -> Option<T> {
        let (mut value, mut size) = (T::default(), size_of::<T>() as u32);
        let place = (&raw mut value).cast();
        // SAFETY: the reader lives, the pointers and the size are right, and the caller promises the rest.
        let status = unsafe { ExtAudioFileGetProperty(self.reader, property, &mut size, place) };
        (status == 0).then_some(value)
    }

    /// # Safety
    /// `T` must be what this property is.
    unsafe fn set<T>(&self, property: u32, value: &T) -> bool {
        let (value, size) = (&raw const *value, size_of::<T>() as u32);
        // SAFETY: the reader lives, the pointer and the size are right, and the caller promises the rest.
        unsafe { ExtAudioFileSetProperty(self.reader, property, size, value.cast()) == 0 }
    }

    /// What the disk or the network said.
    fn problem(&mut self) -> Option<Error> {
        // SAFETY: it lives as long as this, and nobody reads now.
        unsafe { (*self.bytes).problem.take().map(Error::Input) }
    }
}

impl Parts for Recording {
    fn pull(&mut self) -> Result<Option<Part>, Error> {
        const COUNT: u32 = 4096;
        /// How many frames are left out at once where something is damaged: a packet of AAC.
        const STEP: i64 = 1024;
        /// How often in a row. After that, the rest counts as gone.
        const TIMES: usize = 500;
        let channels = u32::from(self.channels);
        let mut samples = vec![0.0_f32; (COUNT * channels) as usize];
        let start = self.at;
        for _ in 0..TIMES {
            let mut count = COUNT;
            let mut list = BufferList {
                count: 1,
                first: Buffer {
                    channels,
                    size: COUNT * channels * size_of::<f32>() as u32,
                    place: samples.as_mut_ptr().cast(),
                },
            };
            // SAFETY: the reader lives, and the list has memory of the size that it says.
            let status = unsafe { ExtAudioFileRead(self.reader, &mut count, &mut list) };
            if status == 0 && count > 0 {
                samples.truncate((count.min(COUNT) * channels) as usize);
                // What is damaged is silent, so that everything after it is where it belongs.
                let missing = (self.at - start) as usize * channels as usize;
                samples.splice(0..0, std::iter::repeat_n(0.0, missing));
                self.at += i64::from(count);
                return Ok(Some(Part {
                    frame: start,
                    samples,
                }));
            }
            if let Some(problem) = self.problem() {
                return Err(problem);
            }
            // After a damaged part it may also say that this is the end, although it isn't.
            let next = self.at.saturating_add(STEP);
            if next >= self.frames || self.jump(next).is_err() {
                break;
            }
        }
        // A damaged end is an end, and stays one for whoever asks again.
        if self.at != start {
            let _ = self.jump(start);
        }
        Ok(None)
    }

    fn jump(&mut self, frame: i64) -> Result<(), Error> {
        // SAFETY: the reader lives.
        if unsafe { ExtAudioFileSeek(self.reader, frame) } != 0 {
            return Err(self.problem().unwrap_or(Error::Unsupported));
        }
        self.at = frame;
        Ok(())
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // SAFETY: the reader doesn't close the file that it was given, and once both are gone, nobody uses the bytes.
        unsafe {
            if !self.reader.is_null() {
                ExtAudioFileDispose(self.reader);
            }
            if !self.file.is_null() {
                AudioFileClose(self.file);
            }
            drop(Box::from_raw(self.bytes));
        }
    }
}
