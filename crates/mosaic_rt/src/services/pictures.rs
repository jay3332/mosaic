//! The pixels of a picture in a file, and files of pixels, as `std/core/style.mos` asks for them. Only the two functions for programs name the decoders,
//! so that others don't contain them.

use mosaic_image::Error;

use crate::abi::{Converted, List, Op};
use crate::core::{Aside, MOST, give_bytes, give_new};
use crate::ops::{Answer, Arrival, Content, Give, arrive, done, work_with};
use crate::runtime::with;

/// The width and the bytes.
type Made = Result<(u32, Vec<u8>), Error>;

/// Does it on a thread of its own, and gives the program what comes of it.
fn start(op: *mut Op, job: impl FnOnce() -> Made + Send + 'static) {
    let ticket = with(|rt| rt.ops.add(op));
    let tell = move |made| {
        let give = Give(Box::new(move |op| give(op, made)));
        arrive(Arrival::Answer(ticket, Answer::Other(give)));
    };
    let has_thread = work_with("pictures", 1 << 20, move || tell(job().and_then(placed)));
    if !has_thread {
        tell(Err(Error::OutOfMemory));
    }
}

/// Many bytes are put where the program can take them without a copy, as long as this is another thread.
fn placed((width, bytes): (u32, Vec<u8>)) -> Result<(u32, Content<Vec<u8>>), Error> {
    let count = bytes.len();
    if count > MOST {
        return Err(Error::TooLarge);
    }
    let content = match Aside::bytes(count) {
        Some(mut block) => {
            block.place(count).copy_from_slice(&bytes);
            Content::Bytes(block, count)
        }
        None => Content::Copied(bytes),
    };
    Ok((width, content))
}

fn give(op: *mut Op, made: Result<(u32, Content<Vec<u8>>), Error>) {
    let (what, width, why, content) = match made {
        Ok((width, content)) => (0, width, String::new(), content),
        Err(error) => {
            let (what, why) = match error {
                Error::UnknownFormat => (1, String::new()),
                Error::TooLarge | Error::OutOfMemory => (3, String::new()),
                why => (2, why.to_string()),
            };
            (what, 0, why, Content::Copied(Vec::new()))
        }
    };
    let data = match content {
        Content::Copied(bytes) => give_bytes(&bytes),
        Content::Bytes(block, count) | Content::Text(block, count, _) => block.give_bytes(count),
    };
    done(
        op,
        Converted {
            what,
            width: width as i32,
            why: give_new(&why),
            data,
        },
    );
}

/// `decode_picture`
///
/// # Safety
/// `file` is a list of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_picture_decode(
    op: *mut Op,
    file: *const List<u8>,
    max_side: i32,
    max_pixels: i32,
) {
    // SAFETY: the caller promises it.
    let file = unsafe { List::items(file) }.to_vec();
    let max_side = u32::try_from(max_side).ok().filter(|side| *side > 0);
    let max_pixels = u64::try_from(max_pixels).unwrap_or(0);
    start(op, move || {
        let pixels = mosaic_image::decode_straight(&file, max_side, max_pixels)?;
        Ok((pixels.width, pixels.data))
    });
}

/// `encode_picture`
///
/// # Safety
/// `pixels` is a list of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_picture_encode(op: *mut Op, pixels: *const List<u8>, width: i32) {
    // SAFETY: the caller promises it.
    let data = unsafe { List::items(pixels) }.to_vec();
    let width = u32::try_from(width).unwrap_or(0);
    start(op, move || encoded(width, data));
}

#[cfg(feature = "png")]
fn encoded(width: u32, data: Vec<u8>) -> Made {
    let rows = data.len() / 4 / width.max(1) as usize;
    let pixels = mosaic_image::Pixels {
        width,
        height: u32::try_from(rows).unwrap_or(0),
        data,
    };
    Ok((width, mosaic_image::encode_png_straight(&pixels)?))
}

#[cfg(not(feature = "png"))]
fn encoded(_: u32, _: Vec<u8>) -> Made {
    Err(Error::Unsupported("this program was built without PNG"))
}
