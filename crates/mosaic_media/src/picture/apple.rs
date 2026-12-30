//! `AVAssetReader`, which decodes the pictures of a file, and the buffers that it and the camera have them in.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{class, msg_send, msg_send_id};
use objc2_foundation::{NSDictionary, NSString};

use super::Frames;
use super::convert::{Colors, Matrix, Plane, Planes};
use crate::apple::{Status, code};
use crate::decode::{Error, Input};

/// `CMSampleBufferRef`
pub(crate) type Sample = *mut Opaque;

/// What the system tells nobody about.
#[repr(C)]
pub(crate) struct Opaque {
    _own: [u8; 0],
}

// SAFETY: this is how the system names it.
unsafe impl RefEncode for Opaque {
    const ENCODING_REF: Encoding =
        Encoding::Pointer(&Encoding::Struct("opaqueCMSampleBuffer", &[]));
}
type Pixels = *mut c_void;

/// `CMTime`
#[repr(C)]
#[derive(Clone, Copy)]
struct Time {
    value: i64,
    scale: i32,
    flags: u32,
    epoch: i64,
}

/// `CMTimeRange`
#[repr(C)]
#[derive(Clone, Copy)]
struct Range {
    start: Time,
    length: Time,
}

// SAFETY: these are the fields of the structs.
unsafe impl Encode for Time {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[
            Encoding::LongLong,
            Encoding::Int,
            Encoding::UInt,
            Encoding::LongLong,
        ],
    );
}

// SAFETY: as above.
unsafe impl Encode for Range {
    const ENCODING: Encoding = Encoding::Struct("?", &[Time::ENCODING, Time::ENCODING]);
}

/// `CGAffineTransform`
#[repr(C)]
#[derive(Clone, Copy)]
struct Transform([Length; 6]);

#[cfg(target_pointer_width = "64")]
type Length = f64;
#[cfg(not(target_pointer_width = "64"))]
type Length = f32;

// SAFETY: these are the fields of the struct.
unsafe impl Encode for Transform {
    const ENCODING: Encoding = Encoding::Struct("CGAffineTransform", &[Length::ENCODING; 6]);
}

const VALID: u32 = 1;
const ENDLESS: Time = Time {
    value: 0,
    scale: 0,
    flags: VALID | 4,
    epoch: 0,
};

impl Time {
    fn of(time: Duration) -> Self {
        Self {
            value: i64::try_from(time.as_micros()).unwrap_or(i64::MAX),
            scale: 1_000_000,
            flags: VALID,
            epoch: 0,
        }
    }

    /// Nothing if it isn't a time.
    fn get(self) -> Option<Duration> {
        if self.flags != VALID && self.flags != VALID | 2 || self.scale <= 0 {
            return None;
        }
        let nanoseconds = i128::from(self.value.max(0)) * 1_000_000_000 / i128::from(self.scale);
        u64::try_from(nanoseconds).ok().map(Duration::from_nanos)
    }
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetImageBuffer(sample: Sample) -> Pixels;
    fn CMSampleBufferGetPresentationTimeStamp(sample: Sample) -> Time;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: &'static NSString;
    static kCVImageBufferYCbCrMatrixKey: *const c_void;
    static kCVImageBufferYCbCrMatrix_ITU_R_709_2: *const c_void;
    static kCVImageBufferYCbCrMatrix_ITU_R_2020: *const c_void;
    fn CVPixelBufferGetPixelFormatType(pixels: Pixels) -> u32;
    fn CVPixelBufferLockBaseAddress(pixels: Pixels, flags: u64) -> Status;
    fn CVPixelBufferUnlockBaseAddress(pixels: Pixels, flags: u64) -> Status;
    fn CVPixelBufferGetWidth(pixels: Pixels) -> usize;
    fn CVPixelBufferGetHeight(pixels: Pixels) -> usize;
    fn CVPixelBufferGetPlaneCount(pixels: Pixels) -> usize;
    fn CVPixelBufferGetBaseAddressOfPlane(pixels: Pixels, plane: usize) -> *const u8;
    fn CVPixelBufferGetBytesPerRowOfPlane(pixels: Pixels, plane: usize) -> usize;
    fn CVPixelBufferGetHeightOfPlane(pixels: Pixels, plane: usize) -> usize;
    fn CVBufferGetAttachment(pixels: Pixels, key: *const c_void, mode: *mut u32) -> *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFEqual(a: *const c_void, b: *const c_void) -> u8;
    fn CFRelease(object: *const c_void);
}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeVideo: &'static NSString;
}

/// The kind of media whose pictures are wanted.
pub(crate) fn kind() -> &'static NSString {
    // SAFETY: the framework is linked, and never changes it.
    unsafe { AVMediaTypeVideo }
}

/// Brightness, and then both colors in turn: with black at 16, and at 0.
const NV12: u32 = code(b"420v");
const FULL_NV12: u32 = code(b"420f");

/// What an output has to be told, so that [`look`] can read it.
pub(crate) fn settings() -> Retained<NSDictionary<NSString, AnyObject>> {
    // SAFETY: these are the documented types, and `CVPixelBuffer.h` says what the key means.
    unsafe {
        let number: Retained<AnyObject> =
            msg_send_id![class!(NSNumber), numberWithUnsignedInt: NV12];
        msg_send_id![
            class!(NSDictionary),
            dictionaryWithObject: &*number,
            forKey: kCVPixelBufferPixelFormatTypeKey
        ]
    }
}

/// Shows the picture of a sample. `false` if there is none that is known here.
///
/// # Safety
/// The sample must live.
pub(crate) unsafe fn look(sample: Sample, see: &mut dyn FnMut(&Planes<'_>)) -> bool {
    const ONLY_READ: u64 = 1;
    // SAFETY: the caller promises that the sample lives, and the buffer lives as long as it does. Its memory stays where it is as long as it is locked.
    unsafe {
        let pixels = CMSampleBufferGetImageBuffer(sample);
        if pixels.is_null() || CVPixelBufferGetPlaneCount(pixels) != 2 {
            return false;
        }
        let format = CVPixelBufferGetPixelFormatType(pixels);
        if format != NV12 && format != FULL_NV12 {
            return false;
        }
        if CVPixelBufferLockBaseAddress(pixels, ONLY_READ) != 0 {
            return false;
        }
        let bytes = |plane| {
            let row = CVPixelBufferGetBytesPerRowOfPlane(pixels, plane);
            let size = row * CVPixelBufferGetHeightOfPlane(pixels, plane);
            let start = CVPixelBufferGetBaseAddressOfPlane(pixels, plane);
            let bytes = if start.is_null() {
                &[][..]
            } else {
                std::slice::from_raw_parts(start, size)
            };
            (bytes, row)
        };
        let ((light, row), (colors, color_row)) = (bytes(0), bytes(1));
        let height = CVPixelBufferGetHeight(pixels);
        let matrix = CVBufferGetAttachment(pixels, kCVImageBufferYCbCrMatrixKey, null_mut());
        let is = |other| !matrix.is_null() && CFEqual(matrix, other) != 0;
        let matrix = if matrix.is_null() {
            Colors::usual(height).matrix
        } else if is(kCVImageBufferYCbCrMatrix_ITU_R_709_2) {
            Matrix::Bt709
        } else if is(kCVImageBufferYCbCrMatrix_ITU_R_2020) {
            Matrix::Bt2020
        } else {
            Matrix::Bt601
        };
        let part = |bytes, row, step| Plane { bytes, row, step };
        let planes = Planes {
            width: CVPixelBufferGetWidth(pixels),
            height,
            y: part(light, row, 1),
            u: part(colors, color_row, 2),
            v: part(colors.get(1..).unwrap_or_default(), color_row, 2),
            colors: Colors {
                matrix,
                is_full: format == FULL_NV12,
            },
        };
        see(&planes);
        CVPixelBufferUnlockBaseAddress(pixels, ONLY_READ);
        true
    }
}

/// A file with a path, which is all that the system reads.
struct Place {
    path: PathBuf,
    is_ours: bool,
}

impl Place {
    fn of(mut input: Box<dyn Input>) -> Result<Self, Error> {
        if let Some(path) = input.path() {
            return Ok(Self {
                path,
                is_ours: false,
            });
        }
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let mut bytes = vec![0; 256 * 1024];
        let first = input.read_at(0, &mut bytes).map_err(Error::Input)?;
        // The system goes by the end of the name.
        let ending = if bytes[..first].get(4..12) == Some(b"ftypqt  ") {
            "mov"
        } else {
            "mp4"
        };
        let name = format!(
            "mosaic-{}-{}.{ending}",
            std::process::id(),
            NUMBER.fetch_add(1, Ordering::Relaxed)
        );
        let this = Self {
            path: std::env::temp_dir().join(name),
            is_ours: true,
        };
        let mut file = File::create(&this.path).map_err(Error::Input)?;
        let (mut at, mut count) = (0, first);
        while count > 0 {
            file.write_all(&bytes[..count]).map_err(Error::Input)?;
            at += count as u64;
            count = input.read_at(at, &mut bytes).map_err(Error::Input)?;
        }
        Ok(this)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if self.is_ours {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Where an open file is.
pub(crate) fn path_of(file: &File) -> Option<PathBuf> {
    unsafe extern "C" {
        fn fcntl(file: c_int, command: c_int, ...) -> c_int;
    }
    const GET_PATH: c_int = 50;
    let mut path = [0 as c_char; 1024];
    // SAFETY: the file is open, and the memory is as large as the documentation says. It ends with a zero.
    unsafe {
        if fcntl(file.as_raw_fd(), GET_PATH, path.as_mut_ptr()) < 0 {
            return None;
        }
        Some(CStr::from_ptr(path.as_ptr()).to_str().ok()?.into())
    }
}

struct Film {
    asset: Retained<AnyObject>,
    track: Retained<AnyObject>,
    /// The reader and what it gives. Each one only goes forward.
    reader: Option<(Retained<AnyObject>, Retained<AnyObject>)>,
    is_known: bool,
    _place: Place,
}

// SAFETY: the objects may be used from any thread, and only one has them.
unsafe impl Send for Film {}

/// Decodes the pictures of a file.
pub(super) fn open(input: Box<dyn Input>) -> Result<Box<dyn Frames>, Error> {
    let place = Place::of(input)?;
    let path = place.path.to_str().ok_or(Error::Unsupported)?;
    let film = autoreleasepool(|_| {
        let path = NSString::from_str(path);
        // SAFETY: these are the documented types. An asset without pictures has no such track.
        unsafe {
            let url: Retained<AnyObject> = msg_send_id![class!(NSURL), fileURLWithPath: &*path];
            let none: Option<&AnyObject> = None;
            let asset: Option<Retained<AnyObject>> =
                msg_send_id![class!(AVURLAsset), URLAssetWithURL: &*url, options: none];
            let asset = asset?;
            let tracks: Retained<AnyObject> = msg_send_id![&asset, tracksWithMediaType: kind()];
            let track: Option<Retained<AnyObject>> = msg_send_id![&tracks, firstObject];
            Some((asset, track?))
        }
    });
    let (asset, track) = film.ok_or(Error::Unsupported)?;
    let mut film = Film {
        asset,
        track,
        reader: None,
        is_known: false,
        _place: place,
    };
    film.seek(Duration::ZERO)?;
    Ok(Box::new(film))
}

impl Film {
    fn stop(&mut self) {
        if let Some((reader, _)) = self.reader.take() {
            // SAFETY: the reader lives.
            let _: () = unsafe { msg_send![&reader, cancelReading] };
        }
    }
}

impl Frames for Film {
    fn length(&self) -> Option<Duration> {
        // SAFETY: the asset lives, and this is the documented type.
        let length: Time = unsafe { msg_send![&self.asset, duration] };
        length.get().filter(|length| !length.is_zero())
    }

    fn quarters(&self) -> u8 {
        // SAFETY: the track lives, and this is the documented type.
        let Transform([a, b, c, _, ..]) = unsafe { msg_send![&self.track, preferredTransform] };
        match () {
            () if b > 0.5 && c < -0.5 => 1,
            () if a < -0.5 => 2,
            () if b < -0.5 && c > 0.5 => 3,
            () => 0,
        }
    }

    fn next(&mut self, see: &mut dyn FnMut(Duration, &Planes<'_>)) -> Result<bool, Error> {
        let Some((_, output)) = &self.reader else {
            return Ok(false);
        };
        autoreleasepool(|_| {
            // SAFETY: the output lives, and the sample belongs to this function.
            unsafe {
                let sample: Sample = msg_send![output, copyNextSampleBuffer];
                if sample.is_null() {
                    return if self.is_known {
                        Ok(false)
                    } else {
                        Err(Error::Unsupported)
                    };
                }
                let time = CMSampleBufferGetPresentationTimeStamp(sample).get();
                let time = time.unwrap_or_default();
                look(sample, &mut |planes| see(time, planes));
                CFRelease(sample.cast());
            }
            self.is_known = true;
            Ok(true)
        })
    }

    fn seek(&mut self, to: Duration) -> Result<(), Error> {
        self.stop();
        let range = Range {
            start: Time::of(to),
            length: ENDLESS,
        };
        self.reader = autoreleasepool(|_| {
            let class = AnyClass::get("AVAssetReader")?;
            // SAFETY: these are the documented types.
            unsafe {
                let none: *mut *mut AnyObject = null_mut();
                let reader: Option<Retained<AnyObject>> =
                    msg_send_id![class, assetReaderWithAsset: &*self.asset, error: none];
                let reader = reader?;
                let output: Option<Retained<AnyObject>> = msg_send_id![
                    class!(AVAssetReaderTrackOutput),
                    assetReaderTrackOutputWithTrack: &*self.track,
                    outputSettings: &*settings()
                ];
                let output = output?;
                let _: () = msg_send![&output, setAlwaysCopiesSampleData: Bool::NO];
                let can: Bool = msg_send![&reader, canAddOutput: &*output];
                if !can.as_bool() {
                    return None;
                }
                let _: () = msg_send![&reader, addOutput: &*output];
                let _: () = msg_send![&reader, setTimeRange: range];
                let has_begun: Bool = msg_send![&reader, startReading];
                has_begun.as_bool().then_some((reader, output))
            }
        });
        match self.reader {
            Some(_) => Ok(()),
            None => Err(Error::Input(io::Error::other("the video can't be read"))),
        }
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_of_the_system() {
        let time = Duration::from_millis(1500);
        assert_eq!(Time::of(time).get(), Some(time));
        assert_eq!(ENDLESS.get(), None);
    }

    #[test]
    fn a_file_knows_where_it_is() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let file = File::open(&path).expect("a file");
        let found = path_of(&file).expect("a path");
        assert_eq!(found.canonicalize().ok(), path.canonicalize().ok());
    }
}
