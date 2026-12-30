//! The pictures of videos, and those of cameras.

use std::ffi::CStr;
use std::ptr::null_mut;
use std::time::Duration;

use super::{Core, Error, Map, NONE, Object, Pipe, Pulled};
#[cfg(feature = "picture")]
use super::{Input, source_for};
use crate::picture::Frames;
use crate::picture::convert::{Colors, Matrix, Plane, Planes};

/// What every picture becomes: brightness and color apart, and pixels as wide as high.
const FORM: &str = "videoconvert ! videoscale ! video/x-raw,format=I420,pixel-aspect-ratio=1/1 ! appsink name=out sync=false";

struct Film {
    pipe: Pipe,
    /// Whether there was a picture.
    is_known: bool,
}

/// Decodes the pictures of a file.
#[cfg(feature = "picture")]
pub(crate) fn open(mut input: Box<dyn Input>) -> Result<Box<dyn Frames>, Error> {
    let core = Core::get().ok_or(Error::Unknown)?;
    // Phones write films on their side, and say so. This part comes with nearly every GStreamer, but not with all.
    let turn = if has(core, c"videoflip") {
        "videoflip video-direction=auto ! "
    } else {
        ""
    };
    // Sound in the file isn't decoded.
    let parts = format!(
        "{} ! decodebin caps=video/x-raw expose-all-streams=false ! {turn}{FORM} max-buffers=1\0",
        source_for(&mut *input)
    );
    let pipe = Pipe::new(&parts, Some(input))?;
    Ok(Box::new(Film {
        pipe,
        is_known: false,
    }))
}

/// Shows what a camera gives, until `see` says that it is enough or the camera is gone.
#[cfg(feature = "camera")]
pub(crate) fn watch(source: &str, see: &mut dyn FnMut(&Planes<'_>) -> bool) -> Result<(), Error> {
    let parts = format!("{source} ! {FORM} max-buffers=1 drop=true\0");
    let mut film = Film {
        pipe: Pipe::new(&parts, None)?,
        is_known: false,
    };
    let mut goes_on = true;
    while goes_on {
        if !film.next(&mut |_, planes| goes_on = see(planes))? {
            break;
        }
    }
    Ok(())
}

/// Whether a part is installed.
#[cfg_attr(not(feature = "picture"), allow(dead_code))]
fn has(core: &'static Core, name: &CStr) -> bool {
    // SAFETY: GStreamer may be begun as often as one likes, the name is a C string, and what is found belongs to this function.
    unsafe {
        if (core.gst_init_check)(null_mut(), null_mut(), null_mut()) == 0 {
            return false;
        }
        let found = (core.gst_element_factory_find)(name.as_ptr());
        if !found.is_null() {
            (core.gst_object_unref)(found);
        }
        !found.is_null()
    }
}

/// `colorimetry` as GStreamer writes it: the name of a standard, or numbers for the range, the matrix and more.
fn colors_of(text: &str) -> Colors {
    let mut parts = text.split(':');
    let (range, matrix) = (parts.next().unwrap_or_default(), parts.next());
    let (is_full, matrix) = match (range, matrix) {
        ("bt709", None) => (false, Matrix::Bt709),
        ("bt2020" | "bt2020-10" | "bt2100-pq" | "bt2100-hlg", None) => (false, Matrix::Bt2020),
        (range, Some(matrix)) => (
            range == "1",
            match matrix {
                "3" => Matrix::Bt709,
                "6" => Matrix::Bt2020,
                _ => Matrix::Bt601,
            },
        ),
        _ => (false, Matrix::Bt601),
    };
    Colors { matrix, is_full }
}

impl Film {
    /// Shows a sample.
    ///
    /// # Safety
    /// It must be one of this pipeline.
    unsafe fn see(&self, sample: Object, see: &mut dyn FnMut(Duration, &Planes<'_>)) -> Option<()> {
        let core = self.pipe.core;
        // SAFETY: a sample of the sink has all of these, and they live as long as it does.
        unsafe {
            let structure = (core.gst_caps_get_structure)((core.gst_sample_get_caps)(sample), 0);
            let number = |name: &CStr| {
                let mut value = 0;
                let is_there =
                    (core.gst_structure_get_int)(structure, name.as_ptr(), &mut value) != 0;
                usize::try_from(value).ok().filter(|_| is_there)
            };
            let (width, height) = (number(c"width")?, number(c"height")?);
            let colors = (core.gst_structure_get_string)(structure, c"colorimetry".as_ptr());
            let colors = if colors.is_null() {
                Colors::usual(height)
            } else {
                colors_of(&CStr::from_ptr(colors).to_string_lossy())
            };
            let buffer = (core.gst_sample_get_buffer)(sample);
            let segment = &*(core.gst_sample_get_segment)(sample);
            let time = match (*buffer).time {
                NONE => segment.start,
                time => time,
            };
            let time = time
                .saturating_sub(segment.start)
                .saturating_add(segment.time);
            let mut map = std::mem::zeroed::<Map>();
            const READ: i32 = 1;
            if (core.gst_buffer_map)(buffer.cast_mut().cast(), &mut map, READ) == 0 {
                return None;
            }
            let bytes = std::slice::from_raw_parts(map.data, map.size);
            // Where the parts are, as `gst_video_info_set_format` says for I420.
            let row = width.next_multiple_of(4);
            let half = width.div_ceil(2);
            let half = half.next_multiple_of(4);
            let rows = height.next_multiple_of(2);
            let (blue, red) = (row * rows, row * rows + half * rows / 2);
            let part = |from: usize, row| Plane {
                bytes: bytes.get(from..).unwrap_or_default(),
                row,
                step: 1,
            };
            let planes = Planes {
                width,
                height,
                y: part(0, row),
                u: part(blue, half),
                v: part(red, half),
                colors,
            };
            see(Duration::from_nanos(time), &planes);
            (core.gst_buffer_unmap)(buffer.cast_mut().cast(), &mut map);
            Some(())
        }
    }
}

impl Frames for Film {
    fn length(&self) -> Option<Duration> {
        self.pipe.length().map(Duration::from_nanos)
    }

    fn next(&mut self, see: &mut dyn FnMut(Duration, &Planes<'_>)) -> Result<bool, Error> {
        let Pulled::Sample(sample) = self.pipe.pull(self.is_known)? else {
            return Ok(false);
        };
        // SAFETY: it is one, and it isn't used after it is given back.
        let seen = unsafe {
            let seen = self.see(sample, see);
            (self.pipe.core.gst_mini_object_unref)(sample);
            seen
        };
        self.is_known = true;
        seen.map(|()| true).ok_or(Error::Unsupported)
    }

    fn seek(&mut self, to: Duration) -> Result<(), Error> {
        self.pipe
            .jump(u64::try_from(to.as_nanos()).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_that_a_file_says() {
        let of = |text| {
            let Colors { matrix, is_full } = colors_of(text);
            (matrix, is_full)
        };
        assert_eq!(of("bt709"), (Matrix::Bt709, false));
        assert_eq!(of("bt601"), (Matrix::Bt601, false));
        assert_eq!(of("2:3:7:1"), (Matrix::Bt709, false));
        assert_eq!(of("1:4:0:0"), (Matrix::Bt601, true));
        assert_eq!(of("bt2100-pq"), (Matrix::Bt2020, false));
    }
}
