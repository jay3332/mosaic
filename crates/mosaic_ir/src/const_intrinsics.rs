//! What pure intrinsics and operators compute, as plain Rust functions.
//!
//! This is the reference: the optimizer folds constants with these functions, the interpreter calls them, and the other
//! backends are tested against them. Each function says what it gives for every input, including the odd ones.
//!
//! A result of `None` where a value is expected, or an `Err`, means that the program stops (or, for functions whose Mosaic
//! type is optional, `none`); each function says which.

pub mod arithmetic;
pub mod color;
pub mod json;
pub mod moment;
pub mod number;
pub mod text;

pub use arithmetic::{
    Stop, bytes_op, bytes_ratio, bytes_scale, float_op, int_compare, int_negate, int_not, int_op,
};
pub use color::{
    chroma, color_from_channels, color_hex, contrast, covered, hue, lightness, mix, oklch,
    parse_color,
};
pub use json::{JsonNames, json_name};
pub use moment::{
    date_iso, instant_iso, parse_date, parse_day, parse_instant, parse_time, time_iso,
};
pub use number::{
    ceil, dimension_to_string, fixed, float_bits, float_to_string, float32_bits, float32_to_string,
    floor, int_from_float, int64_from_float, parse_float, parse_int, parse_whole, round, truncate,
};
pub use text::{
    count, index_of, is_letter, is_space, join, lower, replace, slice, split, trim, upper,
};
