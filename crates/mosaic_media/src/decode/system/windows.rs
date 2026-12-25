//! Media Foundation. Some editions of Windows come without it, so it is loaded when it is needed.

use std::ffi::{CStr, c_void};
use std::io;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use windows_sys::Win32::Foundation::{E_FAIL, E_NOTIMPL, S_OK};
use windows_sys::Win32::System::Com::{STATSTG, STGTY_STREAM};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl};

use super::{Error, Input, Part, Parts, Stream, fill, stream, with_length};
use crate::windows::com::{self, Com, Object, Unused, cast};
use crate::windows::wide;

type Any = unsafe extern "system" fn() -> isize;
type Start = unsafe extern "system" fn(u32, u32) -> HRESULT;
type MakeBytes = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
type MakeType = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type MakeReader = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;

/// The functions that are needed.
struct Library {
    make_bytes: MakeBytes,
    make_type: MakeType,
    make_reader: MakeReader,
}

impl Library {
    fn get() -> Option<&'static Self> {
        static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
        LIBRARY.get_or_init(Self::load).as_ref()
    }

    fn load() -> Option<Self> {
        const VERSION: u32 = 0x0002_0070;
        /// Without the network.
        const LITE: u32 = 1;
        let open = |name: &str| {
            let name = wide(name);
            // SAFETY: the name is a text with a zero at the end, and no file is given.
            let library =
                unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
            (!library.is_null()).then_some(library)
        };
        let platform = open("mfplat.dll")?;
        let reader = open("mfreadwrite.dll")?;
        // SAFETY: the libraries stay loaded, the names end with 0, and these functions have the types that the documentation
        // says.
        unsafe {
            let find = |library, name: &CStr| GetProcAddress(library, name.as_ptr().cast());
            let start = find(platform, c"MFStartup")?;
            let make_bytes = find(platform, c"MFCreateMFByteStreamOnStream")?;
            let make_type = find(platform, c"MFCreateMediaType")?;
            let make_reader = find(reader, c"MFCreateSourceReaderFromByteStream")?;
            let this = Self {
                make_bytes: std::mem::transmute::<Any, MakeBytes>(make_bytes),
                make_type: std::mem::transmute::<Any, MakeType>(make_type),
                make_reader: std::mem::transmute::<Any, MakeReader>(make_reader),
            };
            let start = std::mem::transmute::<Any, Start>(start);
            (start(VERSION, LITE) >= 0).then_some(this)
        }
    }
}

type Call = unsafe extern "system" fn(*mut c_void) -> HRESULT;
type Give = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;

/// `IMFAttributes`, and with it the beginning of `IMFMediaType` and `IMFSample`.
#[repr(C)]
#[allow(non_snake_case)]
struct IAttributes {
    base: IUnknown_Vtbl,
    before: [Unused; 4],
    GetUINT32: unsafe extern "system" fn(*mut c_void, *const GUID, *mut u32) -> HRESULT,
    between: [Unused; 13],
    SetUINT32: Unused,
    more: [Unused; 2],
    SetGUID: unsafe extern "system" fn(*mut c_void, *const GUID, *const GUID) -> HRESULT,
    SetString: unsafe extern "system" fn(*mut c_void, *const GUID, *const u16) -> HRESULT,
    after: [Unused; 7],
}

/// `IMFSample`.
#[repr(C)]
#[allow(non_snake_case)]
struct ISample {
    base: IAttributes,
    before: [Unused; 8],
    ConvertToContiguousBuffer: Give,
}

/// `IMFMediaBuffer`.
#[repr(C)]
#[allow(non_snake_case)]
struct IBuffer {
    base: IUnknown_Vtbl,
    Lock: unsafe extern "system" fn(*mut c_void, *mut *mut u8, *mut u32, *mut u32) -> HRESULT,
    Unlock: Call,
}

/// `IMFSourceReader`.
#[repr(C)]
#[allow(non_snake_case)]
struct IReader {
    base: IUnknown_Vtbl,
    GetStreamSelection: Unused,
    SetStreamSelection: unsafe extern "system" fn(*mut c_void, u32, i32) -> HRESULT,
    GetNativeMediaType: Unused,
    GetCurrentMediaType: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
    SetCurrentMediaType:
        unsafe extern "system" fn(*mut c_void, u32, *const u32, *mut c_void) -> HRESULT,
    SetCurrentPosition:
        unsafe extern "system" fn(*mut c_void, *const GUID, *const Variant) -> HRESULT,
    ReadSample: unsafe extern "system" fn(
        *mut c_void,
        u32,
        u32,
        *mut u32,
        *mut u32,
        *mut i64,
        *mut *mut c_void,
    ) -> HRESULT,
    Flush: Unused,
    GetServiceForStream: Unused,
    GetPresentationAttribute:
        unsafe extern "system" fn(*mut c_void, u32, *const GUID, *mut Variant) -> HRESULT,
}

/// `PROPVARIANT` with a number.
#[repr(C)]
#[derive(Default)]
struct Variant {
    kind: u16,
    reserved: [u16; 3],
    value: i64,
    #[cfg(target_pointer_width = "64")]
    more: usize,
}

/// The kinds of numbers.
const SIGNED: u16 = 20;
const UNSIGNED: u16 = 21;

const NOTHING: GUID = GUID::from_u128(0);
const MAJOR_TYPE: GUID = GUID::from_u128(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
const SUB_TYPE: GUID = GUID::from_u128(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
const AUDIO: GUID = GUID::from_u128(0x73647561_0000_0010_8000_00aa00389b71);
const FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const CHANNELS: GUID = GUID::from_u128(0x37e48bf5_645e_4c5b_89de_ada9e29b696a);
const RATE: GUID = GUID::from_u128(0x5faeeae7_0290_4c31_9e8a_c534f68d9dba);
/// `IMFAttributes`.
const ATTRIBUTES_ID: GUID = GUID::from_u128(0x2cd2d921_c447_44a7_a13c_4adabfc247e3);
const CONTENT_TYPE: GUID = GUID::from_u128(0xfc358289_3cb6_460c_a424_b6681260375a);
const DURATION: GUID = GUID::from_u128(0x6c990d33_bb8e_477a_8598_0d5d96fcd88a);

/// Instead of the number of a stream.
const ALL: u32 = -2_i32 as u32;
const FIRST_AUDIO: u32 = -3_i32 as u32;
const WHOLE_FILE: u32 = -1_i32 as u32;

/// What reading says.
const FAILED: u32 = 1;
const ENDED: u32 = 2;

/// Times are counted in units of 100 nanoseconds.
const SECOND: i64 = 10_000_000;

/// The file, for the threads of Media Foundation.
type File = Arc<Mutex<Place>>;

struct Place {
    input: Box<dyn Input>,
    at: u64,
    problem: Option<io::Error>,
}

/// `IStream`.
#[repr(C)]
#[allow(non_snake_case)]
struct IStream {
    base: IUnknown_Vtbl,
    Read: unsafe extern "system" fn(*mut c_void, *mut u8, u32, *mut u32) -> HRESULT,
    Write: unsafe extern "system" fn(*mut c_void, *const u8, u32, *mut u32) -> HRESULT,
    Seek: unsafe extern "system" fn(*mut c_void, i64, u32, *mut u64) -> HRESULT,
    SetSize: unsafe extern "system" fn(*mut c_void, u64) -> HRESULT,
    CopyTo: unsafe extern "system" fn(*mut c_void, *mut c_void, u64, *mut u64, *mut u64) -> HRESULT,
    Commit: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
    Revert: Call,
    LockRegion: unsafe extern "system" fn(*mut c_void, u64, u64, u32) -> HRESULT,
    UnlockRegion: unsafe extern "system" fn(*mut c_void, u64, u64, u32) -> HRESULT,
    Stat: unsafe extern "system" fn(*mut c_void, *mut STATSTG, u32) -> HRESULT,
    Clone: Give,
}

type Bytes = Object<IStream, File>;

static BYTES: IStream = IStream {
    base: Bytes::BASE,
    Read: read,
    Write: write,
    Seek: seek,
    SetSize: set_size,
    CopyTo: copy_to,
    Commit: commit,
    Revert: revert,
    LockRegion: lock,
    UnlockRegion: lock,
    Stat: stat,
    Clone: clone,
};

const SEQUENTIAL_ID: GUID = GUID::from_u128(0x0c733a30_2a1c_11ce_ade5_00aa0044773d);
const STREAM_ID: GUID = GUID::from_u128(0x0000000c_0000_0000_c000_000000000046);

/// The file behind an object.
///
/// # Safety
/// It must be one of ours that lives.
unsafe fn place<'a>(this: *mut c_void) -> std::sync::MutexGuard<'a, Place> {
    // SAFETY: the caller promises it.
    let file: &File = unsafe { Bytes::inner(this) };
    file.lock().unwrap_or_else(PoisonError::into_inner)
}

unsafe extern "system" fn read(
    this: *mut c_void,
    into: *mut u8,
    count: u32,
    read: *mut u32,
) -> HRESULT {
    // SAFETY: Windows gives an object that lives, and memory of this size, which has any content.
    let (mut place, into) = unsafe {
        into.write_bytes(0, count as usize);
        (
            place(this),
            std::slice::from_raw_parts_mut(into, count as usize),
        )
    };
    let place = &mut *place;
    let count = fill(&mut *place.input, &mut place.problem, place.at, into);
    place.at += count.unwrap_or(0) as u64;
    if !read.is_null() {
        // SAFETY: it is a valid pointer.
        unsafe { *read = count.unwrap_or(0) as u32 };
    }
    if count.is_none() { E_FAIL } else { S_OK }
}

unsafe extern "system" fn seek(this: *mut c_void, by: i64, from: u32, new: *mut u64) -> HRESULT {
    // SAFETY: Windows gives an object that lives.
    let mut place = unsafe { place(this) };
    let start = match from {
        0 => Some(0),
        1 => Some(place.at),
        _ => place.input.length(),
    };
    let Some(to) = start.and_then(|start| start.checked_add_signed(by)) else {
        return E_FAIL;
    };
    place.at = to;
    if !new.is_null() {
        // SAFETY: it is a valid pointer.
        unsafe { *new = to };
    }
    S_OK
}

unsafe extern "system" fn stat(this: *mut c_void, into: *mut STATSTG, _: u32) -> HRESULT {
    // SAFETY: Windows gives an object that lives, and a valid pointer. Zeros are a value of this type.
    unsafe {
        let Some(length) = place(this).input.length() else {
            return E_FAIL;
        };
        let mut facts: STATSTG = std::mem::zeroed();
        facts.r#type = STGTY_STREAM as u32;
        facts.cbSize = length;
        into.write(facts);
    }
    S_OK
}

unsafe extern "system" fn write(_: *mut c_void, _: *const u8, _: u32, _: *mut u32) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn set_size(_: *mut c_void, _: u64) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn copy_to(
    _: *mut c_void,
    _: *mut c_void,
    _: u64,
    _: *mut u64,
    _: *mut u64,
) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn commit(_: *mut c_void, _: u32) -> HRESULT {
    S_OK
}

unsafe extern "system" fn revert(_: *mut c_void) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn lock(_: *mut c_void, _: u64, _: u64, _: u32) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn clone(_: *mut c_void, new: *mut *mut c_void) -> HRESULT {
    // SAFETY: it is a valid pointer.
    unsafe { *new = null_mut() };
    E_NOTIMPL
}

struct Media {
    reader: Com<IReader>,
    file: File,
    rate: u32,
    channels: u8,
}

pub(super) fn open(input: Box<dyn Input>) -> Result<Stream, Error> {
    let media = Media::new(input)?;
    let mut length = Variant::default();
    // SAFETY: the reader lives, and the pointers are valid. A number doesn't have to be given back.
    let result = unsafe {
        let get = media.reader.GetPresentationAttribute;
        get(media.reader.this(), WHOLE_FILE, &DURATION, &mut length)
    };
    let is_known = result >= 0 && matches!(length.kind, SIGNED | UNSIGNED) && length.value > 0;
    let frames = is_known.then(|| media.frame_at(length.value).unsigned_abs());
    let (rate, channels) = (media.rate, media.channels);
    stream(media, rate, channels, frames)
}

impl Media {
    fn new(input: Box<dyn Input>) -> Result<Self, Error> {
        com::enter();
        let library = Library::get().ok_or(Error::Unknown)?;
        let mut input = with_length(input)?;
        let mut start = [0; 16];
        let count = input.read_at(0, &mut start).map_err(Error::Input)?;
        let kind = kind(&start[..count.min(start.len())]);
        let file = Arc::new(Mutex::new(Place {
            input,
            at: 0,
            problem: None,
        }));
        // SAFETY: each table belongs to its interface, and all pointers are valid.
        unsafe {
            let bytes = Bytes::object(&BYTES, &[SEQUENTIAL_ID, STREAM_ID], Arc::clone(&file));
            let mut stream = null_mut();
            let result = (library.make_bytes)(bytes.this(), &mut stream);
            let stream: Com<IUnknown_Vtbl> = Com::from(result, stream).ok_or(Error::Unknown)?;
            // Otherwise it goes by the end of a name, and there is none.
            if let (Some(kind), Some(facts)) = (kind, cast(&stream, &ATTRIBUTES_ID)) {
                let facts: Com<IAttributes> = facts;
                (facts.SetString)(facts.this(), &CONTENT_TYPE, wide(kind).as_ptr());
            }
            let mut reader = null_mut();
            let result = (library.make_reader)(stream.this(), null_mut(), &mut reader);
            let Some(reader): Option<Com<IReader>> = Com::from(result, reader) else {
                return Err(problem(&file).unwrap_or(Error::Unsupported));
            };
            // Films in the file aren't decoded.
            (reader.SetStreamSelection)(reader.this(), ALL, 0);
            (reader.SetStreamSelection)(reader.this(), FIRST_AUDIO, 1);
            let mut wanted = null_mut();
            let result = (library.make_type)(&mut wanted);
            let wanted: Com<IAttributes> = Com::from(result, wanted).ok_or(Error::Unknown)?;
            (wanted.SetGUID)(wanted.this(), &MAJOR_TYPE, &AUDIO);
            (wanted.SetGUID)(wanted.this(), &SUB_TYPE, &FLOAT);
            let set = reader.SetCurrentMediaType;
            if set(reader.this(), FIRST_AUDIO, null(), wanted.this()) < 0 {
                return Err(problem(&file).unwrap_or(Error::Unsupported));
            }
            let mut given = null_mut();
            let result = (reader.GetCurrentMediaType)(reader.this(), FIRST_AUDIO, &mut given);
            let given: Com<IAttributes> = Com::from(result, given).ok_or(Error::Unsupported)?;
            let number = |name: &GUID| {
                let mut number = 0;
                ((given.GetUINT32)(given.this(), name, &mut number) >= 0).then_some(number)
            };
            let rate = number(&RATE).filter(|rate| *rate > 0);
            let channels = number(&CHANNELS).and_then(|channels| u8::try_from(channels).ok());
            let (Some(rate), Some(channels @ 1..)) = (rate, channels) else {
                return Err(Error::Unsupported);
            };
            Ok(Self {
                reader,
                file,
                rate,
                channels,
            })
        }
    }

    fn frame_at(&self, time: i64) -> i64 {
        let frame = (i128::from(time) * i128::from(self.rate) * 2 + i128::from(SECOND))
            .div_euclid(i128::from(SECOND) * 2);
        i64::try_from(frame).unwrap_or(i64::MAX)
    }

    fn samples(&self, sample: &Com<ISample>) -> Option<Vec<f32>> {
        let mut buffer = null_mut();
        // SAFETY: the sample lives, all pointers are valid, and the memory is there until it is unlocked.
        unsafe {
            let result = (sample.ConvertToContiguousBuffer)(sample.this(), &mut buffer);
            let buffer: Com<IBuffer> = Com::from(result, buffer)?;
            let (mut bytes, mut size) = (null_mut(), 0);
            if (buffer.Lock)(buffer.this(), &mut bytes, null_mut(), &mut size) < 0 {
                return None;
            }
            let size_of_frame = size_of::<f32>() * usize::from(self.channels);
            let count = size as usize / size_of_frame * usize::from(self.channels);
            let mut samples = vec![0.0_f32; count];
            bytes.copy_to_nonoverlapping(samples.as_mut_ptr().cast(), count * size_of::<f32>());
            (buffer.Unlock)(buffer.this());
            Some(samples)
        }
    }
}

/// The name of a kind of file, as in the web.
fn kind(start: &[u8]) -> Option<&'static str> {
    const ASF: [u8; 4] = [0x30, 0x26, 0xb2, 0x75];
    const EBML: [u8; 4] = [0x1a, 0x45, 0xdf, 0xa3];
    Some(match start {
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "audio/mp4",
        [0xff, second, ..] if second & 0xf6 == 0xf0 => "audio/aac",
        _ if start.starts_with(&EBML) => "audio/webm",
        _ if start.starts_with(&ASF) => "audio/x-ms-wma",
        _ if start.starts_with(b"#!AMR") => "audio/amr",
        _ => return None,
    })
}

/// What the disk or the network said.
fn problem(file: &File) -> Option<Error> {
    let mut place = file.lock().unwrap_or_else(PoisonError::into_inner);
    place.problem.take().map(Error::Input)
}

impl Parts for Media {
    fn pull(&mut self) -> Result<Option<Part>, Error> {
        /// How often it may say nothing at all.
        const PATIENCE: u32 = 10_000;
        for _ in 0..PATIENCE {
            let (mut stream, mut flags, mut time) = (0, 0, 0);
            let mut sample = null_mut();
            // SAFETY: the reader lives, all pointers are valid, and the table belongs to what it gives.
            let (result, sample) = unsafe {
                let result = (self.reader.ReadSample)(
                    self.reader.this(),
                    FIRST_AUDIO,
                    0,
                    &mut stream,
                    &mut flags,
                    &mut time,
                    &mut sample,
                );
                (result, Com::<ISample>::from(result, sample))
            };
            if result < 0 || flags & FAILED != 0 {
                // A damaged end is an end.
                return problem(&self.file).map_or(Ok(None), Err);
            }
            if let Some(sample) = sample {
                let samples = self.samples(&sample).ok_or(Error::Unsupported)?;
                if !samples.is_empty() {
                    let frame = self.frame_at(time);
                    return Ok(Some(Part { frame, samples }));
                }
            }
            if flags & ENDED != 0 {
                return problem(&self.file).map_or(Ok(None), Err);
            }
        }
        Err(Error::Unsupported)
    }

    fn jump(&mut self, frame: i64) -> Result<(), Error> {
        // Rounded up, because just before it is still the frame before.
        let rate = i128::from(self.rate);
        let time = (i128::from(frame) * i128::from(SECOND) + rate - 1) / rate;
        let to = Variant {
            kind: SIGNED,
            value: i64::try_from(time).unwrap_or(i64::MAX),
            ..Variant::default()
        };
        // SAFETY: the reader lives, and the pointers are valid.
        let result = unsafe { (self.reader.SetCurrentPosition)(self.reader.this(), &NOTHING, &to) };
        if result < 0 {
            return Err(problem(&self.file).unwrap_or(Error::Unsupported));
        }
        Ok(())
    }
}

#[cfg(test)]
mod trial {
    use super::*;

    /// Where in `all` the best match for `part` is, by the sum of the differences.
    fn place(all: &[f32], part: &[f32]) -> (usize, f32) {
        let mut best = (usize::MAX, f32::MAX);
        for at in 0..all.len().saturating_sub(part.len()) {
            let far = all[at..].iter().zip(part).step_by(7);
            let far: f32 = far.map(|(a, b)| (a - b).abs()).sum();
            if far < best.1 {
                best = (at, far);
            }
        }
        (best.0, best.1 * 7.0 / part.len().max(1) as f32)
    }

    #[test]
    fn what_windows_says() {
        let Some(folder) = std::env::var_os("MEDIA_TRIAL") else {
            return;
        };
        for entry in std::fs::read_dir(folder).expect("a folder").flatten() {
            println!("== {}", entry.path().display());
            let open = || {
                let file = std::fs::File::open(entry.path()).expect("a file");
                Media::new(Box::new(file))
            };
            let mut media = match open() {
                Ok(media) => media,
                Err(error) => {
                    println!("{error}");
                    continue;
                }
            };
            let channels = usize::from(media.channels);
            let pull = |media: &mut Media, most: usize| {
                let mut parts = Vec::new();
                while parts.len() < most
                    && let Ok(Some(part)) = media.pull()
                {
                    parts.push(part);
                }
                parts
            };
            let parts = pull(&mut media, usize::MAX);
            let all: Vec<f32> = parts
                .iter()
                .flat_map(|part| &part.samples)
                .copied()
                .collect();
            let first = parts.first().map_or(0, |part| part.frame);
            println!(
                "rate {} channels {channels} parts {} frames {}",
                media.rate,
                parts.len(),
                all.len() / channels
            );
            for part in parts.iter().take(4).chain(parts.iter().rev().take(2).rev()) {
                println!(
                    "  time {} count {}",
                    part.frame,
                    part.samples.len() / channels
                );
            }
            for to in [0, 1, 1023, 1024, 1025, 1800, 5000, 9000, 9999, 15000, 1800] {
                for fresh in [false, true] {
                    if fresh {
                        media = open().unwrap_or_else(|error| panic!("{error}"));
                    }
                    if let Err(error) = media.jump(to) {
                        println!("  to {to}: {error}");
                        continue;
                    }
                    let rest = pull(&mut media, usize::MAX);
                    let count: usize = rest.iter().map(|part| part.samples.len() / channels).sum();
                    let labels: Vec<_> = rest
                        .iter()
                        .take(4)
                        .map(|part| {
                            let (at, far) = place(&all, &part.samples);
                            (
                                part.frame,
                                part.samples.len() / channels,
                                (at / channels) as i64 + first,
                                far,
                            )
                        })
                        .collect();
                    println!(
                        "  to {to} fresh {fresh}: {} parts, {count} frames, (time, count, true time, far) {labels:?}",
                        rest.len()
                    );
                }
            }
        }
    }
}
