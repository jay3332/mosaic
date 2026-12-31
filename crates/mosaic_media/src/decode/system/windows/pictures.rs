//! The pictures of videos, and those of cameras. Both are asked for brightness and color, which is what decoders of films give.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
#[cfg(feature = "picture")]
use std::time::Duration;

use windows_sys::core::{GUID, HRESULT};

use super::{
    ALL, ENDED, FAILED, File, IAttributes, IBuffer, IReader, ISample, Library, MAJOR_TYPE, SUB_TYPE,
};
#[cfg(feature = "picture")]
use super::{
    DURATION, Error, Input, NOTHING, SIGNED, UNSIGNED, Variant, WHOLE_FILE, open_file, problem,
};
#[cfg(feature = "picture")]
use crate::picture::Frames;
use crate::picture::convert::{Colors, Matrix, Plane, Planes};
use crate::windows::com::Com;

const VIDEO: GUID = GUID::from_u128(0x73646976_0000_0010_8000_00aa00389b71);
const NV12: GUID = GUID::from_u128(0x3231564e_0000_0010_8000_00aa00389b71);
pub(crate) const SIZE: GUID = GUID::from_u128(0x1652c33d_d6b2_4012_b834_72030849a37d);
pub(crate) const RATE: GUID = GUID::from_u128(0xc459a2e8_3d2c_4e44_b132_fee5156c7bb0);
const STRIDE: GUID = GUID::from_u128(0x644b4e48_1e02_4516_b0eb_c01ca9d49ac6);
const VISIBLE: GUID = GUID::from_u128(0xd7388766_18fe_48c6_a177_ee894867c8c4);
const MATRIX: GUID = GUID::from_u128(0x3e23d450_2c75_4d25_a00e_b91670d12327);
const BLACK: GUID = GUID::from_u128(0xc21b8ee5_b956_4071_8daf_325edf5cab11);
const ROTATION: GUID = GUID::from_u128(0xc380465d_2271_428c_9b83_ecea3b4a85c1);

/// Instead of the number of a stream.
pub(crate) const FIRST_VIDEO: u32 = -4_i32 as u32;
/// What reading says: the pictures have another form from now on.
const OTHER_TYPE: u32 = 0x20;

/// What a type says.
pub(crate) fn number(facts: &Com<IAttributes>, name: &GUID) -> Option<u32> {
    let mut number = 0;
    // SAFETY: the object lives, and the pointers are valid.
    unsafe { ((facts.GetUINT32)(facts.this(), name, &mut number) >= 0).then_some(number) }
}

/// Two numbers of a type, such as a width and a height.
pub(crate) fn pair(facts: &Com<IAttributes>, name: &GUID) -> Option<(u32, u32)> {
    let mut number = 0;
    // SAFETY: as above.
    let result = unsafe { (facts.GetUINT64)(facts.this(), name, &mut number) };
    (result >= 0).then_some(((number >> 32) as u32, number as u32))
}

/// How far a form of pictures is from the one that is wanted.
pub(crate) type Wish = dyn Fn(&Com<IAttributes>) -> u32;

/// How pictures lie in memory.
#[derive(Clone, Copy)]
struct Form {
    /// Bytes from one row to the next, and how many there are before the colors begin.
    row: usize,
    rows: usize,
    left: usize,
    top: usize,
    width: usize,
    height: usize,
    colors: Colors,
}

impl Form {
    fn of(facts: &Com<IAttributes>) -> Option<Self> {
        let (width, height) = pair(facts, &SIZE)?;
        let (width, height) = (width as usize, height as usize);
        let row = number(facts, &STRIDE).map(u32::cast_signed);
        let row = row.and_then(|row| usize::try_from(row).ok());
        // `MFVideoArea`: two numbers with 16 bits before the point and 16 behind it, and a size.
        let (mut area, mut size) = ([0_u8; 16], 0);
        // SAFETY: the object lives, and there is memory of this size.
        let has_area = unsafe {
            let get = facts.GetBlob;
            get(facts.this(), &VISIBLE, area.as_mut_ptr(), 16, &mut size) >= 0 && size == 16
        };
        let half = |at: usize| usize::from(u16::from_le_bytes([area[at + 2], area[at + 3]]));
        let whole = |at: usize| {
            let bytes = [area[at], area[at + 1], area[at + 2], area[at + 3]];
            u32::from_le_bytes(bytes) as usize
        };
        let (left, top, seen_width, seen_height) = if has_area && whole(8) > 0 && whole(12) > 0 {
            (half(0) & !1, half(4) & !1, whole(8), whole(12))
        } else {
            (0, 0, width, height)
        };
        let usual = Colors::usual(height);
        Some(Self {
            row: row.filter(|row| *row >= width).unwrap_or(width),
            rows: height,
            left,
            top,
            width: seen_width.min(width.saturating_sub(left)),
            height: seen_height.min(height.saturating_sub(top)),
            colors: Colors {
                matrix: match number(facts, &MATRIX) {
                    Some(1) => Matrix::Bt709,
                    Some(2) => Matrix::Bt601,
                    Some(4 | 5) => Matrix::Bt2020,
                    _ => usual.matrix,
                },
                is_full: number(facts, &BLACK) == Some(1),
            },
        })
    }

    fn see(&self, bytes: &[u8], see: &mut dyn FnMut(&Planes<'_>)) {
        let from = |at: usize| bytes.get(at..).unwrap_or_default();
        let colors = self.row * (self.rows + self.top / 2) + self.left;
        let part = |bytes, step| Plane {
            bytes,
            row: self.row,
            step,
        };
        see(&Planes {
            width: self.width,
            height: self.height,
            y: part(from(self.row * self.top + self.left), 1),
            u: part(from(colors), 2),
            v: part(from(colors + 1), 2),
            colors: self.colors,
        });
    }
}

/// A reader for pictures. Those of a camera have no file and aren't turned.
#[cfg_attr(not(feature = "picture"), allow(dead_code))]
pub(crate) struct Film {
    reader: Com<IReader>,
    /// Nothing for a camera.
    file: Option<File>,
    form: Form,
    quarters: u8,
    /// Whether there was a picture.
    is_known: bool,
}

/// What has come.
pub(crate) enum Found {
    Picture,
    End,
    /// The error of the system, which only cameras tell.
    #[cfg_attr(not(feature = "camera"), allow(dead_code))]
    Failed(HRESULT),
}

impl Film {
    /// Asks a reader for pictures, those of a camera in the form that `wish` says best.
    pub(crate) fn new(
        reader: Com<IReader>,
        file: Option<File>,
        wish: Option<&Wish>,
    ) -> Result<Self, HRESULT> {
        const UNKNOWN: HRESULT = -1;
        let library = Library::get().ok_or(UNKNOWN)?;
        // SAFETY: each table belongs to its interface, and all pointers are valid.
        unsafe {
            // Sound in the file isn't decoded.
            (reader.SetStreamSelection)(reader.this(), ALL, 0);
            (reader.SetStreamSelection)(reader.this(), FIRST_VIDEO, 1);
            let native = |at| {
                let mut native = null_mut();
                let get = reader.GetNativeMediaType;
                let result = get(reader.this(), FIRST_VIDEO, at, &mut native);
                Com::<IAttributes>::from(result, native).ok_or(result)
            };
            let first = native(0)?;
            let set = |facts: &Com<IAttributes>| {
                (reader.SetCurrentMediaType)(reader.this(), FIRST_VIDEO, null(), facts.this())
            };
            let mut wanted = null_mut();
            let result = (library.make_type)(&mut wanted);
            let wanted: Com<IAttributes> = Com::from(result, wanted).ok_or(result)?;
            (wanted.SetGUID)(wanted.this(), &MAJOR_TYPE, &VIDEO);
            (wanted.SetGUID)(wanted.this(), &SUB_TYPE, &NV12);
            if let Some(wish) = wish {
                let all = (0..).map_while(|at| native(at).ok());
                if let Some(best) = all.min_by_key(|facts| wish(facts)) {
                    set(&best);
                    for name in [&SIZE, &RATE] {
                        if let Some((a, b)) = pair(&best, name) {
                            let both = u64::from(a) << 32 | u64::from(b);
                            (wanted.SetUINT64)(wanted.this(), name, both);
                        }
                    }
                }
            }
            let result = set(&wanted);
            if result < 0 {
                return Err(result);
            }
            // The picture was turned to the left by so much.
            let quarters = number(&first, &ROTATION).unwrap_or(0) / 90 % 4;
            Ok(Self {
                form: form_of(&reader).ok_or(UNKNOWN)?,
                reader,
                file,
                quarters: quarters as u8,
                is_known: false,
            })
        }
    }

    /// Shows the next picture, with its time in units of 100 nanoseconds.
    pub(crate) fn read(&mut self, see: &mut dyn FnMut(i64, &Planes<'_>)) -> Found {
        loop {
            let (mut stream, mut flags, mut time) = (0, 0, 0);
            let mut sample = null_mut();
            // SAFETY: the reader lives, all pointers are valid, and the table belongs to what it gives.
            let (result, sample) = unsafe {
                let result = (self.reader.ReadSample)(
                    self.reader.this(),
                    FIRST_VIDEO,
                    0,
                    &mut stream,
                    &mut flags,
                    &mut time,
                    &mut sample,
                );
                (result, Com::<ISample>::from(result, sample))
            };
            if result < 0 || flags & FAILED != 0 {
                return Found::Failed(result);
            }
            if flags & OTHER_TYPE != 0
                && let Some(form) = form_of(&self.reader)
            {
                self.form = form;
            }
            if let Some(sample) = sample {
                self.see(&sample, &mut |planes| see(time, planes));
                self.is_known = true;
                return Found::Picture;
            }
            if flags & ENDED != 0 {
                return Found::End;
            }
        }
    }

    fn see(&self, sample: &Com<ISample>, see: &mut dyn FnMut(&Planes<'_>)) {
        let mut buffer = null_mut();
        // SAFETY: the sample lives, all pointers are valid, and the memory is there until it is unlocked.
        unsafe {
            let result = (sample.ConvertToContiguousBuffer)(sample.this(), &mut buffer);
            let Some(buffer) = Com::<IBuffer>::from(result, buffer) else {
                return;
            };
            let (mut bytes, mut size) = (null_mut(), 0);
            if (buffer.Lock)(buffer.this(), &mut bytes, null_mut(), &mut size) >= 0 {
                self.form
                    .see(std::slice::from_raw_parts(bytes, size as usize), see);
                (buffer.Unlock)(buffer.this());
            }
        }
    }
}

/// The form that the pictures have now.
fn form_of(reader: &Com<IReader>) -> Option<Form> {
    let mut given: *mut c_void = null_mut();
    // SAFETY: the reader lives, and the pointer is valid.
    let given = unsafe {
        let result = (reader.GetCurrentMediaType)(reader.this(), FIRST_VIDEO, &mut given);
        Com::<IAttributes>::from(result, given)
    };
    Form::of(&given?)
}

/// Decodes the pictures of a file.
#[cfg(feature = "picture")]
pub(crate) fn open(input: Box<dyn Input>) -> Result<Box<dyn Frames>, Error> {
    let library = Library::get().ok_or(Error::Unknown)?;
    let (reader, file, _) = open_file(library, input)?;
    let film = Film::new(reader, Some(std::sync::Arc::clone(&file)), None);
    match film {
        Ok(film) => Ok(Box::new(film)),
        Err(_) => Err(problem(&file).unwrap_or(Error::Unsupported)),
    }
}

#[cfg(feature = "picture")]
impl Film {
    fn problem(&self) -> Option<Error> {
        self.file.as_ref().and_then(problem)
    }
}

#[cfg(feature = "picture")]
impl Frames for Film {
    fn length(&self) -> Option<Duration> {
        let mut length = Variant::default();
        // SAFETY: the reader lives, and the pointers are valid. A number doesn't have to be given back.
        let result = unsafe {
            let get = self.reader.GetPresentationAttribute;
            get(self.reader.this(), WHOLE_FILE, &DURATION, &mut length)
        };
        let is_known = result >= 0 && matches!(length.kind, SIGNED | UNSIGNED) && length.value > 0;
        is_known.then(|| time(length.value))
    }

    fn quarters(&self) -> u8 {
        self.quarters
    }

    fn next(&mut self, see: &mut dyn FnMut(Duration, &Planes<'_>)) -> Result<bool, Error> {
        match self.read(&mut |at, planes| see(time(at), planes)) {
            Found::Picture => Ok(true),
            // A damaged end is an end.
            Found::End | Found::Failed(_) => match self.problem() {
                Some(problem) => Err(problem),
                None if !self.is_known => Err(Error::Unsupported),
                None => Ok(false),
            },
        }
    }

    fn seek(&mut self, to: Duration) -> Result<(), Error> {
        let to = Variant {
            kind: SIGNED,
            value: i64::try_from(to.as_nanos() / 100).unwrap_or(i64::MAX),
            ..Variant::default()
        };
        // SAFETY: the reader lives, and the pointers are valid.
        let result = unsafe { (self.reader.SetCurrentPosition)(self.reader.this(), &NOTHING, &to) };
        if result < 0 {
            return Err(self.problem().unwrap_or(Error::Unsupported));
        }
        Ok(())
    }
}

/// From units of 100 nanoseconds.
#[cfg(feature = "picture")]
fn time(at: i64) -> Duration {
    Duration::from_nanos(at.max(0).unsigned_abs().saturating_mul(100))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a decoder gives for a film with 1080 rows: 8 more below.
    #[test]
    fn only_what_is_visible() {
        let form = Form {
            row: 8,
            rows: 4,
            left: 2,
            top: 2,
            width: 4,
            height: 2,
            colors: Colors::default(),
        };
        let bytes: Vec<u8> = (0..48).collect();
        form.see(&bytes, &mut |planes| {
            assert_eq!((planes.width, planes.height), (4, 2));
            assert_eq!(planes.y.bytes[0], 18);
            assert_eq!((planes.u.bytes[0], planes.v.bytes[0]), (42, 43));
        });
    }
}
