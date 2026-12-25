//! What the parts of CoreAudio have in common.

use std::ffi::c_void;

/// 0 if it worked.
pub(crate) type Status = i32;

/// Four letters, as CoreAudio names things.
pub(crate) const fn code(letters: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*letters)
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct StreamDescription {
    pub rate: f64,
    pub format: u32,
    pub flags: u32,
    pub bytes_per_packet: u32,
    pub frames_per_packet: u32,
    pub bytes_per_frame: u32,
    pub channels: u32,
    pub bits: u32,
    pub reserved: u32,
}

#[repr(C)]
pub(crate) struct Buffer {
    pub channels: u32,
    pub size: u32,
    pub place: *mut c_void,
}

#[repr(C)]
pub(crate) struct BufferList {
    pub count: u32,
    pub first: Buffer,
}

const _: () = assert!(size_of::<StreamDescription>() == 40);

/// Floats in the order of this machine, without gaps.
const FLOAT: u32 = 1 | 8;

impl StreamDescription {
    /// Floats of all channels, one after the other.
    pub fn floats(rate: u32, channels: u32) -> Self {
        let size = channels * size_of::<f32>() as u32;
        Self {
            rate: f64::from(rate),
            format: code(b"lpcm"),
            flags: FLOAT,
            bytes_per_packet: size,
            frames_per_packet: 1,
            bytes_per_frame: size,
            channels,
            bits: 32,
            reserved: 0,
        }
    }
}
