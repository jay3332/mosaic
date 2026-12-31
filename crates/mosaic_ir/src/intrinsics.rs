//! Facts about functions that backends implement.
//!
//! [`crate::FuncBody::Intrinsic`] names one as `type.function` with the type's name as in source, `list.push` and `List.push` being the
//! same, or just `function` outside of a type.
//!
//! `wrapping_add` and the others like it are functions of `int`, and members of every type of whole numbers: `int64.wrapping_add`. For
//! [`normalized`] they are the same, and the type of the result tells them apart.
//!
//! Those in [`crate::locale`] are gone after [`crate::mono`], so nobody implements them. Three others aren't in the standard library:
//! - `router.view(path: string) -> View` is what the app's `route` for a path shows, or nothing. The component `Router` is a slot with
//!   `router.view(router.path)`.
//! - `kernel.over` is `fade.over(old, new, 128)`: a function for each signature, whose first parameter is the kernel as a function value.
//!   The others are its arguments, a list or a single value each.
//! - `func.once(work: () -> T) -> () -> T` gives a function with the same result that works it out at the first call and remembers it. To give
//!   back `work` itself is right too, and only slower. [`crate::background`] makes calls of it.
//!
//! `system.platform`, `cli.given` and `cli.fact` are functions of services without effects, because what they say never changes while the program runs.
//! So are `tape.picture` and `camera.sight`: what they give stays the same picture, whatever is seen in it.

use crate::{Func, FuncBody, Program};

/// Functions of the standard library with a body for which graphics cards have their own, `asin` to `atan2` only with CUDA. In a program with
/// shaders or kernels they stay functions, because a shader is made from what the optimizer leaves.
pub const ON_CARDS: [&str; 19] = [
    "float.sin",
    "float.cos",
    "float.tan",
    "float.asin",
    "float.acos",
    "float.atan",
    "float.atan2",
    "float.exp",
    "float.ln",
    "float.log2",
    "float.log10",
    "float.pow",
    "float.cbrt",
    "float.hypot",
    "float.multiply_add",
    "float32.sin",
    "float32.exp",
    "float32.pow",
    "float32.multiply_add",
];

/// Whether a function with a name that a compiler looks for, such as those of [`ON_CARDS`], is the one of the standard library. A program can add
/// another one to the same type if calls tell both apart. Then it has more parameters or fewer, or other names for them.
pub fn is_from_library(func: &Func) -> bool {
    let name = func.name.as_str();
    let params: &[&str] = match name.rsplit('.').next() {
        Some("pow") => &["self", "exponent"],
        Some("compare" | "hypot") => &["self", "other"],
        Some("atan2") => &["self", "x"],
        Some("multiply_add") => &["self", "b", "c"],
        _ => &["self"],
    };
    let given = func.locals.raw.iter().skip(func.captures as usize);
    let given = given.take(func.params as usize);
    given
        .map(|param| param.name.as_str())
        .eq(params.iter().copied())
}

/// Functions of the standard library with a body that is only for machines without an instruction for them.
const ON_MACHINES: [&str; 2] = ["float.multiply_add", "float32.multiply_add"];

/// Makes intrinsics of functions that the backend has, instead of their bodies.
pub fn leave_to_machine(program: &mut Program) {
    for func in program.funcs.iter_mut() {
        if ON_MACHINES.contains(&func.name.as_str()) && is_from_library(func) {
            func.body = FuncBody::Intrinsic(func.name);
        }
    }
}

/// What passes may assume about an intrinsic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IntrinsicInfo {
    /// Same result for the same arguments, and nothing else happens.
    pub pure: bool,
    /// Can stop the program for some arguments.
    pub stops: bool,
}

/// Pure intrinsics that never stop, in alphabetical order.
const TOTAL: &[&str] = &[
    "about_model",
    "ago_text",
    "asset",
    "asset_address",
    "bytes",
    "camera.sight",
    "char.code",
    "char.from_code",
    "char.is_letter",
    "char.is_space",
    "cli.fact",
    "cli.given",
    "color.alpha",
    "color.blue",
    "color.chroma",
    "color.contrast",
    "color.covered",
    "color.from_channels",
    "color.green",
    "color.hex",
    "color.hue",
    "color.lightness",
    "color.mix",
    "color.parse",
    "color.red",
    "compact_text",
    "date_iso",
    "date_parse",
    "date_text",
    "dates_text",
    "days_ago_text",
    "decimal",
    "decode",
    "duration_text",
    "encode",
    "field_names",
    "files",
    "float.floored",
    "float.from_bits",
    "float.multiply_add",
    "float.parse",
    "float.sqrt",
    "float.to_bits",
    "float.to_float32",
    "float32.from_bits",
    "float32.multiply_add",
    "float32.to_bits",
    "fonts_now",
    "found",
    "func.once",
    "image.at",
    "image.bytes",
    "image.pixels",
    "image.url",
    "image.value",
    "image.values",
    "instant_iso",
    "instant_parse",
    "int.from",
    "int.parse",
    "int16.from",
    "int64.from",
    "int64.parse",
    "int64.to_float",
    "int64.to_int",
    "int8.from",
    "json.decode",
    "json.encode",
    "lanes.abs",
    "lanes.add",
    "lanes.all",
    "lanes.and",
    "lanes.average",
    "lanes.bit_and",
    "lanes.bit_or",
    "lanes.bit_xor",
    "lanes.div",
    "lanes.equals",
    "lanes.is_less",
    "lanes.max",
    "lanes.min",
    "lanes.mul",
    "lanes.multiply_high",
    "lanes.not",
    "lanes.or",
    "lanes.saturating_add",
    "lanes.saturating_sub",
    "lanes.select",
    "lanes.sqrt",
    "lanes.sub",
    "lanes.to_float32",
    "lanes.to_int",
    "lanes.to_int16",
    "lanes.to_int16_clamped",
    "lanes.to_int_clamped",
    "lanes.to_uint8_clamped",
    "lanes.wrapping_add",
    "lanes.wrapping_mul",
    "lanes.wrapping_sub",
    "layer.at",
    "list.concat",
    "list.count",
    "list.get",
    "list.join",
    "list.push",
    "list.slice",
    "list_text",
    "locale.current",
    "locale_first_weekday",
    "locale_has_24_hours",
    "locale_is_weekend",
    "locale_name",
    "locale_right_to_left",
    "locale_tag",
    "map.count",
    "map.get",
    "map.keys",
    "map.remove",
    "map.take",
    "map.values",
    "moment_text",
    "money_digits",
    "money_text",
    "month_text",
    "names",
    "number_text",
    "oklch",
    "open_window",
    "page_is_on_apple",
    "percent_text",
    "read_number",
    "router.view",
    "saturating_add",
    "saturating_sub",
    "set.contains",
    "set.count",
    "set.from",
    "set.insert",
    "set.remove",
    "set.to_list",
    "shape_of",
    "still_picture",
    "storage_problem",
    "string.cells",
    "string.chars",
    "string.count",
    "string.from_bytes",
    "string.from_chars",
    "string.graphemes",
    "string.index_of",
    "string.lower",
    "string.replace",
    "string.slice",
    "string.split",
    "string.to_bytes",
    "string.trim",
    "string.upper",
    "system.platform",
    "tape.picture",
    "text",
    "text_size",
    "theme.dark",
    "theme.light",
    "time_iso",
    "time_parse",
    "time_text",
    "times_text",
    "typing_now",
    "uint16.from",
    "uint32.from",
    "uint64.from",
    "uint64.to_int64",
    "uint8.clamped",
    "uint8.from",
    "unit_text",
    "value",
    "weekday_text",
    "wrapping_add",
    "wrapping_mul",
    "wrapping_sub",
    "zone_now",
    "zone_offset",
    "zone_offset_in",
];

/// Pure intrinsics that can stop, in alphabetical order.
const STOPPING: &[&str] = &[
    "float.ceil",
    "float.fixed",
    "float.floor",
    "float.round",
    "float.truncate",
    "lanes.shift_left",
    "lanes.shift_right",
    "list.at",
    "list.filled",
    "list.insert",
    "list.remove",
    "list.sort",
    "panic",
];

/// Those that every type of whole numbers has. The type of the result says what fits.
const OF_WHOLE_NUMBERS: [&str; 5] = [
    "saturating_add",
    "saturating_sub",
    "wrapping_add",
    "wrapping_mul",
    "wrapping_sub",
];

/// The name in the form used by this module: lower case, and without the type for functions that all whole numbers have.
pub fn normalized(name: &str) -> String {
    let mut name = name.to_ascii_lowercase();
    if let Some((of, function)) = name.split_once('.')
        && of != "lanes"
        && OF_WHOLE_NUMBERS.contains(&function)
    {
        name.drain(..=of.len());
    }
    name
}

/// What is known about the intrinsic called `name`. One that isn't listed is assumed to have effects and to stop.
pub fn info(name: &str) -> IntrinsicInfo {
    let name = normalized(name);
    let listed = |table: &[&str]| table.binary_search(&name.as_str()).is_ok();
    let stops = !listed(TOTAL);
    IntrinsicInfo {
        pure: !stops || listed(STOPPING),
        stops,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_sorted() {
        for table in [TOTAL, STOPPING] {
            assert!(table.windows(2).all(|w| w[0] < w[1]));
        }
    }

    /// Every intrinsic of the standard library is either listed, or belongs to something whose functions have effects.
    #[test]
    fn covers_the_standard_library() {
        let core = concat!(env!("CARGO_MANIFEST_DIR"), "/../../std/core");
        let mut found = 0;
        for entry in std::fs::read_dir(core).unwrap() {
            let source = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            let mut owner = String::new();
            for line in source.lines() {
                if line == "}" {
                    owner.clear();
                }
                let declaration = line.strip_prefix("export ").unwrap_or(line);
                if let Some(rest) = declaration
                    .strip_prefix("extend")
                    .or_else(|| declaration.strip_prefix("service "))
                    .or_else(|| declaration.strip_prefix("struct "))
                {
                    let rest = rest
                        .strip_prefix('<')
                        .map_or(rest, |r| r.split_once("> ").map_or(r, |(_, rest)| rest));
                    owner = rest
                        .trim_start()
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect::<String>()
                        + ".";
                }
                let Some((_, rest)) = line
                    .split_once("intrinsic func ")
                    .or_else(|| line.split_once("intrinsic computed "))
                else {
                    continue;
                };
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                let name = format!("{owner}{name}");
                let effects = [
                    "Canvas.",
                    "Child.",
                    "TestView.",
                    "Found.",
                    "TestClock.",
                    "TestRandom.",
                    "TestHttp.",
                    "TestLocation.",
                    "TestNotifications.",
                    "TestSocket.",
                    "TestSpeech.",
                    "TestGamepad.",
                    "cli.chunk",
                    "cli.finish",
                    "cli.leave",
                    "cli.put",
                    "cli.screen",
                    "clock.",
                    "random.",
                    "http.",
                    "location.",
                    "wire.",
                    "tape.",
                    "microphone.",
                    "camera.",
                    "pad_port.",
                    "vault.",
                    "doorway.",
                    "storage.",
                    "files.",
                    "clipboard.",
                    "window.",
                    "system.language",
                    "focus.",
                    "print",
                    "advise",
                    "haptics.",
                    "notifications.",
                    "share.",
                    "speech.",
                    "log.",
                    "router.",
                    // Runs a function that waits.
                    "List.map_async",
                    "first_of",
                    "until_holds",
                    "next_turn",
                    "decode_picture",
                    "encode_picture",
                    "in_background",
                    "claim",
                ]
                .iter()
                .any(|p| name.starts_with(p));
                // What is shown of a video and of the camera is the same value for as long as it is there.
                let effects = effects && !["camera.sight", "tape.picture"].contains(&&*name);
                assert_eq!(info(&name).pure, !effects, "`{name}` is not classified");
                found += 1;
            }
        }
        assert!(found > 100, "only {found} intrinsics found");
    }
}
