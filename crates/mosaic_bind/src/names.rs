//! Names in Mosaic for things that have a name in another language. Every rule about them is here.
//!
//! - A **function** keeps its foreign name, so that it is found in the documentation of the library. It gets another one,
//!   and the foreign one behind `=`, only if that is no name in Mosaic, always means something else, or is taken.
//! - **Constants**, the **structs** of C and the fields of structs have no place for a foreign name. If theirs can't be
//!   used, they can't be declared.
//! - A **type** gets a name in upper camel case, and never one of the standard library: whoever reads `Date` thinks of
//!   Mosaic's.
//! - A **parameter** is only seen here, so it gets a name in snake case.

use std::collections::BTreeSet;

use mosaic_syntax::token::TokenKind;

/// Lower-case names that always mean a type of Mosaic, by the chapter about declarations.
const TYPES: &[&str] = &[
    "bool", "char", "string", "int", "int8", "int16", "int64", "uint8", "uint16", "uint32",
    "uint64", "float", "float32", "px", "fr", "deg", "image", "void", "never",
];

/// Types of the standard library. In a file that has one with the same name, `Bytes` would mean something else.
const LIBRARY: &[&str] = &[
    "Add",
    "Align",
    "Anchor",
    "AppWindow",
    "Axis",
    "Blend",
    "Body",
    "Border",
    "Bytes",
    "ByteSize",
    "CameraError",
    "CameraSide",
    "Canvas",
    "Child",
    "Children",
    "ClipShape",
    "Codable",
    "Color",
    "ColumnSpan",
    "Command",
    "Comparable",
    "Corners",
    "CoveringWindow",
    "Cue",
    "Cursor",
    "Date",
    "DateRange",
    "DateStyle",
    "Describable",
    "Direction",
    "Divide",
    "Drag",
    "DragPhase",
    "DropItem",
    "Duration",
    "EditedText",
    "Entry",
    "Equatable",
    "Extent",
    "Fidelity",
    "File",
    "FileError",
    "FileType",
    "FillRule",
    "Fit",
    "Font",
    "Found",
    "Hashable",
    "Hashed",
    "History",
    "Hours",
    "HttpError",
    "IconData",
    "ImageError",
    "InputKind",
    "Insets",
    "Instant",
    "Json",
    "JsonError",
    "Justify",
    "Key",
    "Label",
    "Lanes",
    "Leaving",
    "Limits",
    "LineCap",
    "LineJoin",
    "LineStyle",
    "List",
    "Listing",
    "Live",
    "Load",
    "Locale",
    "LocationError",
    "Map",
    "Measure",
    "Media",
    "MessageAnswer",
    "Method",
    "MicrophoneError",
    "Modifiers",
    "Motion",
    "Motions",
    "Multiply",
    "NamedKey",
    "Names",
    "NotAwake",
    "NumberBase",
    "Offset",
    "OpenMessage",
    "Optimize",
    "Order",
    "Overflow",
    "Pad",
    "PadButton",
    "PadKind",
    "PadPress",
    "PadProblem",
    "PadReading",
    "Paint",
    "Path",
    "PathCommand",
    "Pixels",
    "Place",
    "PlannedMessage",
    "Player",
    "PlayError",
    "Playing",
    "Point",
    "Pointer",
    "PointerButton",
    "PointerKind",
    "Precision",
    "Problem",
    "Pull",
    "Quantity",
    "Random",
    "Ratio",
    "Rect",
    "Regex",
    "RegexError",
    "RegexGroup",
    "RegexMatch",
    "RegexPlace",
    "RegexPlain",
    "RegexPlan",
    "RegexScan",
    "RegexStep",
    "Repeat",
    "Replay",
    "Request",
    "Response",
    "Rest",
    "Result",
    "Role",
    "Rumble",
    "Scheduled",
    "ScrollAlign",
    "ScrollGoal",
    "ScrollPosition",
    "SecretError",
    "Self",
    "ServerEvent",
    "Set",
    "Shadow",
    "ShadowLayer",
    "ShareResult",
    "Shortcut",
    "Shown",
    "Size",
    "Snapshot",
    "Socket",
    "SocketError",
    "Sounds",
    "SpeechError",
    "Sprite",
    "Sticky",
    "Stop",
    "StorageProblem",
    "Stroke",
    "Subtract",
    "Summable",
    "Tap",
    "Task",
    "TestCamera",
    "TestClipboard",
    "TestClock",
    "TestFiles",
    "TestGamepad",
    "TestHaptics",
    "TestHttp",
    "TestLocation",
    "TestLog",
    "TestMicrophone",
    "TestNotifications",
    "TestPlayer",
    "TestRandom",
    "TestSecrets",
    "TestSocket",
    "TestSounds",
    "TestSpeech",
    "TestStorage",
    "TestView",
    "TextAlign",
    "TextChange",
    "TextDirection",
    "TextLength",
    "TextRange",
    "TextSize",
    "TextWrap",
    "Theme",
    "Time",
    "Tracks",
    "Transfer",
    "Transition",
    "Tristate",
    "Url",
    "UrlQuery",
    "View",
    "Weekday",
    "Wheel",
];

/// Whether something can be declared with this name.
pub fn is_usable(name: &str) -> bool {
    is_free(name) && !TYPES.contains(&name)
}

/// Whether a field can have this name. Behind a point, `image` isn't the type. Every struct has a function `with` already.
pub fn is_field(name: &str) -> bool {
    is_free(name) && name != "with"
}

fn is_free(name: &str) -> bool {
    is_word(name) && !TokenKind::of_word(name).is_keyword() && name != "self"
}

/// Whether an enum can have a case with this name. A value of JavaScript is the name of a case, letter by letter.
pub fn is_case(name: &str) -> bool {
    is_free(name) && !name.chars().any(char::is_uppercase)
}

/// Whether the lexer reads it as one word. Letters outside of ASCII are left to the tables of Rust, which differ from
/// those of the lexer only in letters that no library has.
fn is_word(name: &str) -> bool {
    let mut chars = name.chars();
    let first = chars.next();
    let rest = chars.as_str();
    let starts = first.is_some_and(|c| c.is_alphabetic() || c == '_' && !rest.is_empty());
    starts && rest.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// The names of a module, each of which can be given once.
///
/// Ask first for what can't have another name, with [`keep`](Self::keep), then for functions, then for types.
#[derive(Clone, Debug)]
pub struct Names {
    /// The library in upper camel case, for types whose name is taken: `MaplibreGl`.
    prefix: String,
    taken: BTreeSet<String>,
}

impl Names {
    /// The names for a library, such as `sqlite3.h`, `maplibre-gl` or `@tanstack/virtual-core`.
    pub fn new(library: &str) -> Self {
        Self {
            prefix: upper_camel(&module(library)),
            taken: BTreeSet::new(),
        }
    }

    /// A name that can't be changed. `false` if it can't be used.
    #[must_use]
    pub fn keep(&mut self, name: &str) -> bool {
        is_usable(name) && self.taken.insert(name.to_owned())
    }

    /// A name for a function that is called `foreign`. If it is another one, `foreign` has to stand behind `=`.
    pub fn function(&mut self, foreign: &str) -> String {
        self.free(clean(foreign))
    }

    /// A name for a handle, a struct of JavaScript or an enum that is called `foreign`: `Sqlite3Stmt` for
    /// `sqlite3_stmt`.
    pub fn ty(&mut self, foreign: &str) -> String {
        let name = upper_camel(foreign);
        if LIBRARY.contains(&name.as_str()) || self.taken.contains(&name) {
            return self.free(format!("{}{name}", self.prefix));
        }
        self.free(name)
    }

    /// Whether a type can have a name as it is.
    pub fn is_free(&self, foreign: &str) -> bool {
        let name = upper_camel(foreign);
        !LIBRARY.contains(&name.as_str()) && !self.taken.contains(&name)
    }

    /// The first of `name`, `name_`, `name2`, … that is free.
    fn free(&mut self, name: String) -> String {
        first_free(&mut self.taken, name)
    }
}

/// The names of the parameters of one function.
#[derive(Clone, Debug, Default)]
pub struct Params {
    taken: BTreeSet<String>,
}

impl Params {
    /// A name for the parameter that is called `foreign`. An empty one has none, and is called by its position.
    pub fn name(&mut self, foreign: &str) -> String {
        let name = if foreign.is_empty() {
            format!("arg{}", self.taken.len() + 1)
        } else {
            snake(&clean(foreign))
        };
        first_free(&mut self.taken, name)
    }
}

fn first_free(taken: &mut BTreeSet<String>, name: String) -> String {
    let mut free = name.clone();
    if !is_usable(&free) {
        free.push('_');
    }
    let mut n = 2;
    while !is_usable(&free) || taken.contains(&free) {
        free = format!("{name}{n}");
        n += 1;
    }
    taken.insert(free.clone());
    free
}

/// A word that is as close as possible to `name`: `$el` becomes `el`, `3d` becomes `_3d`.
fn clean(name: &str) -> String {
    let word: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let word = word.split_whitespace().collect::<Vec<_>>().join("_");
    match word.chars().next() {
        None | Some('_') if word.trim_matches('_').is_empty() => "value".to_owned(),
        Some(c) if c.is_numeric() => format!("_{word}"),
        _ => word,
    }
}

/// `Sqlite3Stmt` for `sqlite3_stmt`, `SdlWindow` for `SDL_Window`, `Curl` for `CURL`, `HTMLElement` as it is.
pub fn upper_camel(name: &str) -> String {
    let name = clean(name);
    let parts: Vec<&str> = name.split('_').filter(|part| !part.is_empty()).collect();
    // `time_t`: every type is one.
    let parts = match parts.as_slice() {
        [rest @ .., "t"] if !rest.is_empty() => rest,
        all => all,
    };
    let mut out = String::new();
    for part in parts {
        let mut chars = part.chars();
        let Some(first) = chars.next() else { continue };
        out.extend(first.to_uppercase());
        // Letters that are all upper-case are an abbreviation or shouted. One in the middle is a word of its own.
        if part.chars().any(char::is_lowercase) || part.chars().count() == 1 {
            out.push_str(chars.as_str());
        } else {
            out.push_str(&chars.as_str().to_lowercase());
        }
    }
    if out.starts_with(|c: char| c.is_uppercase()) {
        out
    } else {
        format!("T{out}")
    }
}

/// `week_starts_on` for `weekStartsOn`, `html_element` for `HTMLElement`, `object3d` for `Object3D`, `ids` for `IDs`.
pub fn snake(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let is_small = |i: usize| chars.get(i).is_some_and(|c| c.is_lowercase());
    // The `s` in `IDs` is no word of its own.
    let is_plural = |i: usize| chars.get(i) == Some(&'s') && !is_small(i + 1);
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_uppercase() && i > 0 && chars[i - 1] != '_' {
            let after_small = chars[i - 1].is_lowercase();
            let is_plural = is_plural(i + 1) && chars[i - 1].is_uppercase();
            if after_small || is_small(i + 1) && !is_plural {
                out.push('_');
            }
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// The name of a module for a library: `sqlite3` for `sqlite3.h`, `sdl` for `SDL2/SDL.h`, `date_fns` for `date-fns`,
/// `virtual_core` for `@tanstack/virtual-core`.
pub fn module(library: &str) -> String {
    let path = library.trim_start_matches("./").trim_end_matches(".h");
    // `chart.js/auto` is an entry of a package, `curl/curl.h` a header in a folder.
    let is_header = library.ends_with(".h");
    let name = match path.strip_prefix('@').and_then(|rest| rest.split_once('/')) {
        Some((_, name)) => name,
        None if is_header => path.rsplit('/').next().unwrap_or(path),
        None => path,
    };
    let name = snake(&clean(name)).to_lowercase();
    // A name with `_` in front can't be imported, and one with a digit isn't a name.
    let name = match name.trim_start_matches('_') {
        rest if rest.starts_with(char::is_numeric) => format!("lib{rest}"),
        rest => rest.to_owned(),
    };
    if is_usable(&name) {
        name
    } else {
        format!("{name}_")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_keep_their_names_if_they_can() {
        let mut names = Names::new("sys/things.h");
        assert_eq!(names.function("sqlite3_open"), "sqlite3_open");
        assert_eq!(names.function("SDL_Init"), "SDL_Init");
        assert_eq!(names.function("addDays"), "addDays");
        for (foreign, name) in [
            ("spawn", "spawn_"),
            ("in", "in_"),
            ("float", "float_"),
            ("self", "self_"),
            ("$", "value"),
        ] {
            assert_eq!(names.function(foreign), name);
        }
        assert_eq!(names.function("$el"), "el");
        assert_eq!(names.function("el"), "el2");
        assert_eq!(names.function("_"), "value2");
    }

    #[test]
    fn some_names_cannot_change() {
        let mut names = Names::new("stat.h");
        assert!(names.keep("stat"));
        assert!(!names.keep("stat"));
        assert!(!names.keep("in"));
        assert!(!names.keep("$x"));
        // `struct stat` and `stat()`.
        assert_eq!(names.function("stat"), "stat2");
    }

    #[test]
    fn types() {
        let mut names = Names::new("maplibre-gl");
        for (foreign, name) in [
            ("sqlite3", "Sqlite3"),
            ("sqlite3_stmt", "Sqlite3Stmt"),
            ("SDL_Window", "SdlWindow"),
            ("CURL", "Curl"),
            ("gzFile", "GzFile"),
            ("time_t", "Time2"),
            ("HTMLElement", "HTMLElement"),
            ("Map", "MaplibreGlMap"),
            ("map", "MaplibreGlMap2"),
            ("_Hooks", "Hooks"),
            ("LngLatLike", "LngLatLike"),
            ("3d", "T3d"),
        ] {
            // `Time` belongs to the library, like `Map`.
            let name = if name == "Time2" {
                "MaplibreGlTime"
            } else {
                name
            };
            assert_eq!(names.ty(foreign), name, "{foreign}");
        }
    }

    #[test]
    fn parameters() {
        let mut names = Params::default();
        let given = [
            "weekStartsOn",
            "HTMLElement",
            "",
            "image",
            "in",
            "in",
            "w",
            "W",
            "x2Y",
        ];
        let wanted = [
            "week_starts_on",
            "html_element",
            "arg3",
            "image_",
            "in_",
            "in2",
            "w",
            "w2",
            "x2y",
        ];
        assert_eq!(given.map(|name| names.name(name)), wanted);
    }

    #[test]
    fn small_words() {
        for (name, small) in [
            ("weekStartsOn", "week_starts_on"),
            ("HTMLElement", "html_element"),
            ("Object3D", "object3d"),
            ("Box3Helper", "box3_helper"),
            ("IDs", "ids"),
            ("getIDsOf", "get_ids_of"),
            ("toBBoxString", "to_b_box_string"),
            ("EPSG3857", "epsg3857"),
            ("already_small", "already_small"),
        ] {
            assert_eq!(snake(name), small, "{name}");
        }
    }

    #[test]
    fn modules() {
        for (library, name) in [
            ("sqlite3.h", "sqlite3"),
            ("SDL2/SDL.h", "sdl"),
            ("./lib/tiny.h", "tiny"),
            ("date-fns", "date_fns"),
            ("chart.js", "chart_js"),
            ("chart.js/auto", "chart_js_auto"),
            ("@tanstack/virtual-core", "virtual_core"),
            ("import", "import_"),
            ("_config.h", "config"),
            ("3ds.h", "lib3ds"),
        ] {
            assert_eq!(module(library), name);
        }
    }

    /// The list of types is the one of the standard library. When this fails, bring it up to date.
    #[test]
    fn types_of_the_library() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std/core");
        let mut missing = Vec::new();
        for file in std::fs::read_dir(folder).expect("the library") {
            let file = file.expect("a file");
            // Only who imports these modules has their names, and no file of bindings does.
            let imported = [
                "binary",
                "cli",
                "compression",
                "csv",
                "hash",
                "paths",
                "tasks",
            ];
            let name = file.file_name();
            if (imported.iter()).any(|module| name.to_string_lossy().starts_with(module)) {
                continue;
            }
            let text = std::fs::read_to_string(file.path()).expect("a text");
            for line in text.lines() {
                let words: Vec<&str> = line.split([' ', '<', '(', '{', ':']).collect();
                let name = match words.as_slice() {
                    [
                        "export",
                        "struct" | "enum" | "type" | "trait" | "service",
                        name,
                        ..,
                    ]
                    | ["export", "intrinsic", "type", name, ..] => *name,
                    _ => continue,
                };
                let is_type = name.starts_with(|c: char| c.is_ascii_uppercase());
                if is_type && !LIBRARY.contains(&name) {
                    missing.push(name.to_owned());
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
        assert!(LIBRARY.is_sorted_by_key(|name| name.to_lowercase()));
    }
}
