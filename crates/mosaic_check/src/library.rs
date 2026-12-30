//! Where every name of the standard library lives: known without an import, behind a word such as `consume`, or in one of the public
//! modules, such as `std.ui`.
//!
//! The files that the library is made of are something else. Programs never name them.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use mosaic_syntax::ast::{Item, ItemKind};

use crate::project::Project;

mod fragment;

pub use fragment::imports_for;

/// What every file knows without an import. A name joins only if the language itself knows it, if nearly every program needs it, if it is a
/// view without a look, or if such a view can't be used without writing it. When in doubt, it is imported.
pub const PRELUDE: [&str; 59] = [
    // Types of the language.
    "bool",
    "char",
    "string",
    "int",
    "int8",
    "int16",
    "int64",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "float",
    "float32",
    "void",
    "never",
    // Types of literals.
    "px",
    "fr",
    "deg",
    "Color",
    "Duration",
    "Ratio",
    "ByteSize",
    // `[…]`, `[a: b]`, and what `for` goes through.
    "List",
    "Map",
    "Set",
    // What a component shows.
    "View",
    "TextPart",
    // Traits that are needed in bounds, or that operators stand for.
    "Equatable",
    "Hashable",
    "Codable",
    "Comparable",
    "Order",
    "Describable",
    // Behind `try` and `?`, and what `async computed` gives.
    "Result",
    "Load",
    // Files of the program.
    "image",
    "asset",
    "min",
    "max",
    "run",
    "panic",
    "print",
    // Views without a look.
    "Row",
    "Column",
    "Box",
    "Grid",
    "Flow",
    "Scroll",
    "Spacer",
    "Text",
    "Span",
    "TextInput",
    "Image",
    "Icon",
    "Layer",
    "Router",
    // What has to be written by name to use them.
    "Border",
    "Font",
    "Transition",
];

/// Services, and one context, that are found only where a service or context is meant: behind `consume`, `needs`, `provide` and `with`, and in
/// `service S for`. The list is closed. A service that comes later is imported from its module, as `toasts` is.
pub const BEHIND_WORDS: [&str; 14] = [
    "clock",
    "random",
    "http",
    "storage",
    "files",
    "notifications",
    "share",
    "clipboard",
    "router",
    "window",
    "focus",
    "system",
    "log",
    "locale",
];

/// The files that declare them.
const WORDS_IN: [&str; 2] = ["core.services", "core.locale"];

/// A module of the library as programs import it.
#[derive(Debug)]
pub struct Public {
    /// As it is written after `std.`: `ui`.
    pub name: &'static str,
    /// One sentence about it.
    pub about: &'static str,
    /// The files whose names it exports, unless [`ELSEWHERE`] says something else.
    files: &'static [&'static str],
    /// The file that stands for all of it.
    main: &'static str,
}

impl Public {
    /// As a program writes it: `std.ui`.
    pub fn path(&self) -> String {
        format!("std.{}", self.name)
    }

    /// The path of the file that stands for it: `ui/basics.mos`.
    pub fn main_file(&self) -> String {
        format!("{}.mos", self.main.replace('.', "/"))
    }

    /// The path of that file as a module: `ui.basics`.
    pub(crate) fn main(&self) -> &'static str {
        self.main
    }

    /// The names that it exports, sorted.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        let is_here = |home: &Home| match home {
            Home::Module(name) => *name == self.name,
            Home::Prelude | Home::Behind => self.name == EVERYTHING,
        };
        HOMES
            .iter()
            .filter(move |(_, homes)| homes.iter().any(is_here))
            .map(|(name, _)| &**name)
    }
}

/// The first part of the paths of all public modules.
pub(crate) const LIBRARY: &str = "std";

/// The module that exports what needs no import, for a file with a name of its own in its place.
pub(crate) const EVERYTHING: &str = "prelude";

/// All public modules.
pub const MODULES: [Public; 37] = [
    Public {
        name: "app",
        about: "What the program itself can say and hear",
        files: &[],
        main: "core.types",
    },
    Public {
        name: "binary",
        about: "Bytes, and values as bytes",
        files: &["core.binary"],
        main: "core.binary",
    },
    Public {
        name: "cli",
        about: "Programs for the command line",
        files: &[CLI],
        main: CLI,
    },
    Public {
        name: "code",
        about: "Programs as text in colors",
        files: &["ui.code"],
        main: "ui.code",
    },
    Public {
        name: "compression",
        about: "Packing and unpacking gzip, zlib and deflate",
        files: &["core.compression"],
        main: "core.compression",
    },
    Public {
        name: "csv",
        about: "Tables as text",
        files: &["core.csv"],
        main: "core.csv",
    },
    Public {
        name: "drawing",
        about: "Drawing by hand, and layouts of your own",
        files: &["core.drawing"],
        main: "core.drawing",
    },
    Public {
        name: "facts",
        about: "What a page is about, for search engines, and opening hours",
        files: &["core.facts"],
        main: "core.facts",
    },
    Public {
        name: "feed",
        about: "Feeds in Atom, and texts in XML",
        files: &["core.feed"],
        main: "core.feed",
    },
    Public {
        name: "files",
        about: "What the services `files` and `storage` give",
        files: &[],
        main: "core.services",
    },
    Public {
        name: "gamepad",
        about: "Gamepads: sticks, buttons, and moving through a program with them",
        files: &["core.gamepad"],
        main: "core.gamepad",
    },
    Public {
        name: "haptics",
        about: "Short taps that a finger feels",
        files: &["core.haptics"],
        main: "core.haptics",
    },
    Public {
        name: "hash",
        about: "Numbers and fingerprints that stand for values and bytes",
        files: &["core.hash", "core.keys"],
        main: "core.hash",
    },
    Public {
        name: "http",
        about: "Requests and their answers",
        files: &[],
        main: "core.services",
    },
    Public {
        name: "icons",
        about: "The list of all icons",
        files: &["icons.all"],
        main: "icons.all",
    },
    Public {
        name: "input",
        about: "Keys, pointers, dragging, editing text",
        files: &["core.input", "core.commands", "core.editing"],
        main: "core.input",
    },
    Public {
        name: "json",
        about: "JSON",
        files: &["core.json"],
        main: "core.json",
    },
    Public {
        name: "locale",
        about: "Languages and their ways to write",
        files: &["core.locale"],
        main: "core.locale",
    },
    Public {
        name: "location",
        about: "Where the device is",
        files: &["core.location"],
        main: "core.location",
    },
    Public {
        name: "markdown",
        about: "Texts in Markdown",
        files: &[MARKDOWN],
        main: MARKDOWN,
    },
    Public {
        name: "media",
        about: "Sound, video, the microphone and the camera",
        files: &[
            "core.media",
            "core.camera",
            "core.captions",
            "ui.player",
            "ui.video",
        ],
        main: "core.media",
    },
    Public {
        name: "num",
        about: "More kinds of numbers",
        files: &[
            "core.num",
            "core.numbers",
            "core.math",
            "core.random",
            "core.simd",
            "core.vectors",
            "core.collections",
        ],
        main: "core.num",
    },
    Public {
        name: "paths",
        about: "Paths of files as texts",
        files: &["core.paths"],
        main: "core.paths",
    },
    Public {
        name: EVERYTHING,
        about: "What needs no import, for a file that has a name of its own in its place",
        files: &[],
        main: "core.types",
    },
    Public {
        name: "regex",
        about: "Patterns in texts",
        files: &["core.regex"],
        main: "core.regex",
    },
    Public {
        name: "scene3d",
        about: "Things in space",
        files: &["ui.scene3d"],
        main: "ui.scene3d",
    },
    Public {
        name: "secrets",
        about: "Small texts that the system keeps safe, such as a token",
        files: &["core.secrets"],
        main: "core.secrets",
    },
    Public {
        name: "sockets",
        about: "Connections to a server that stay open",
        files: &["core.sockets"],
        main: "core.sockets",
    },
    Public {
        name: "speech",
        about: "Texts that are read aloud",
        files: &["core.speech"],
        main: "core.speech",
    },
    Public {
        name: "style",
        about: "Values for arguments and themes",
        files: &["core.style"],
        main: "core.style",
    },
    Public {
        name: "tasks",
        about: "Waiting for several things, or not for too long",
        files: &["core.tasks"],
        main: "core.tasks",
    },
    Public {
        name: "test",
        about: "Stand-ins and checks for tests",
        files: &["core.test", "ui.specs"],
        main: "core.test",
    },
    Public {
        name: "text",
        about: "Searching in texts",
        files: &[],
        main: "ui.pickers",
    },
    Public {
        name: "threads",
        about: "Work beside the interface",
        files: &[],
        main: "core.types",
    },
    Public {
        name: "time",
        about: "Days, times and moments",
        files: &["core.dates"],
        main: "core.dates",
    },
    Public {
        name: "ui",
        about: "Components with a design, and the theme that they share",
        files: &[
            "ui.basics",
            "ui.buttons",
            "ui.charts",
            "ui.dates",
            "ui.fields",
            "ui.lists",
            "ui.navigation",
            "ui.overlays",
            "ui.panes",
            "ui.pickers",
            "ui.theme",
            "ui.zoom",
        ],
        main: "ui.basics",
    },
    Public {
        name: "url",
        about: "Addresses",
        files: &["core.url"],
        main: "core.url",
    },
];

/// The module of each name that isn't in the one of its file: the file, the name and the module. No file has what the checker makes.
const ELSEWHERE: [(&str, &str, &str); 48] = [
    ("core.types", "Point", "drawing"),
    ("core.types", "Size", "drawing"),
    ("core.types", "Rect", "drawing"),
    ("core.types", "Direction", "input"),
    ("core.types", "TextDirection", "style"),
    ("core.types", "Bytes", "binary"),
    ("core.types", "clamp", "num"),
    ("core.types", "Fidelity", "app"),
    ("core.types", "Optimize", "app"),
    ("core.types", "in_background", "threads"),
    ("core.style", "FillRule", "drawing"),
    ("core.services", "Instant", "time"),
    ("core.services", "Body", "http"),
    ("core.services", "HttpError", "http"),
    ("core.services", "Method", "http"),
    ("core.services", "Request", "http"),
    ("core.services", "Response", "http"),
    ("core.services", "ServerEvent", "http"),
    ("core.services", "Transfer", "http"),
    ("core.services", "TestHttp", "test"),
    ("core.services", "File", "files"),
    ("core.services", "FileError", "files"),
    ("core.services", "StorageProblem", "files"),
    ("core.services", "ShareResult", "app"),
    ("core.services", "NotAwake", "app"),
    ("core.services", "Scheduled", "app"),
    ("core.services", "MessageAnswer", "app"),
    ("core.services", "Leaving", "app"),
    ("core.services", "AppWindow", "app"),
    ("core.services", "arrivals", "app"),
    ("core.services", "FileType", "app"),
    ("core.services", "Problem", "app"),
    ("core.secrets", "TestSecrets", "test"),
    ("core.sockets", "TestSocket", "test"),
    ("core.media", "TestSounds", "test"),
    ("core.media", "TestPlayer", "test"),
    ("core.media", "TestMicrophone", "test"),
    ("core.camera", "TestCamera", "test"),
    ("core.location", "TestLocation", "test"),
    ("core.haptics", "TestHaptics", "test"),
    ("core.speech", "TestSpeech", "test"),
    ("core.gamepad", "TestGamepad", "test"),
    ("core.gamepad", "Rumble", "test"),
    ("ui.pickers", "search", "text"),
    ("ui.pickers", "match_score", "text"),
    ("", "Component", "test"),
    ("", "ViewFacts", "test"),
    ("", "Words", "locale"),
];

/// Items that the file of a module has under one name, and the module under another: the module, the name in the file, and that in the module.
/// The file gets the new name once nobody can use the old one.
const RENAMED: [(&str, &str, &str); 1] = [("markdown", "File", "Document")];

/// What only the library itself needs, although its file exports it.
const INSIDE: [&str; 11] = [
    "CoveringWindow",
    "RegexPlace",
    "RegexPlain",
    "RegexPlan",
    "RegexScan",
    "RegexStep",
    "WindowCover",
    "has_number",
    "still_picture",
    "tap_for",
    "window_covers",
];

/// Other words for the modules, as other languages have them. A word whose module comes to exist leaves the table.
const OTHER_WORDS: [(&str, &str); 69] = [
    ("math", "num"),
    ("numbers", "num"),
    ("int", "num"),
    ("float", "num"),
    ("sync", "threads"),
    ("thread", "threads"),
    ("concurrency", "threads"),
    ("atomic", "threads"),
    ("task", "tasks"),
    ("async", "tasks"),
    ("fs", "files"),
    ("file", "files"),
    ("io", "files"),
    ("path", "paths"),
    ("date", "time"),
    ("datetime", "time"),
    ("bytes", "binary"),
    ("buffer", "binary"),
    ("gzip", "compression"),
    ("zlib", "compression"),
    ("crypto", "hash"),
    ("haptic", "haptics"),
    ("vibration", "haptics"),
    ("tts", "speech"),
    ("voice", "speech"),
    ("args", "cli"),
    ("string", "text"),
    ("strings", "text"),
    ("regexp", "regex"),
    ("re", "regex"),
    ("net.http", "http"),
    ("fetch", "http"),
    ("secret", "secrets"),
    ("keychain", "secrets"),
    ("keyring", "secrets"),
    ("keystore", "secrets"),
    ("credentials", "secrets"),
    ("socket", "sockets"),
    ("websocket", "sockets"),
    ("ws", "sockets"),
    ("sound", "media"),
    ("sounds", "media"),
    ("audio", "media"),
    ("music", "media"),
    ("gamepads", "gamepad"),
    ("controller", "gamepad"),
    ("joystick", "gamepad"),
    ("canvas", "drawing"),
    ("graphics", "drawing"),
    ("geometry", "drawing"),
    ("components", "ui"),
    ("widgets", "ui"),
    ("controls", "ui"),
    ("theme", "style"),
    ("css", "style"),
    ("color", "style"),
    ("events", "input"),
    ("keyboard", "input"),
    ("testing", "test"),
    ("intl", "locale"),
    ("i18n", "locale"),
    ("icon", "icons"),
    ("uri", "url"),
    ("rss", "feed"),
    ("atom", "feed"),
    ("schema", "facts"),
    ("geolocation", "location"),
    ("gps", "location"),
    ("position", "location"),
];

/// How a program got at what a module of the library exports, before there were public modules. [`homes`] says how it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach<'a> {
    /// The names are known everywhere.
    Everywhere,
    /// After an import of this name, such as `markdown`.
    Import(&'a str),
    /// Not at all: the module is a part of something else, as `ui.markdown_blocks` is of `ui.markdown`.
    Inside,
}

/// Says that for the path of a module in the library, such as `ui.markdown`.
///
/// ```
/// use mosaic_check::{Reach, reach};
///
/// assert_eq!(reach("ui.buttons"), Reach::Everywhere);
/// assert_eq!(reach("ui.markdown"), Reach::Import("markdown"));
/// assert_eq!(reach("ui.markdown_blocks"), Reach::Inside);
/// ```
pub fn reach(path: &str) -> Reach<'static> {
    if path == ASSET_MEMBERS {
        return Reach::Inside;
    }
    for (before, name) in FORMER {
        // `JsonError` was known everywhere, and `json.encode` behind the name of the module.
        if ["json", "url"].contains(&before) {
            continue;
        }
        let main = MODULES
            .iter()
            .find(|module| module.name == name)
            .map(Public::main);
        if let Some(rest) = main.and_then(|main| path.strip_prefix(main)) {
            if rest.is_empty() {
                return Reach::Import(before);
            }
            if rest.starts_with('_') {
                return Reach::Inside;
            }
        }
    }
    Reach::Everywhere
}

/// Every module of the library that had to be imported before there were public ones, or could be: its name in an import, and the public
/// module that it is now.
const FORMER: [(&str, &str); 16] = [
    ("code", "code"),
    ("json", "json"),
    ("markdown", "markdown"),
    ("scene3d", "scene3d"),
    ("std.binary", "binary"),
    ("std.cli", "cli"),
    ("std.compression", "compression"),
    ("std.csv", "csv"),
    ("std.facts", "facts"),
    ("std.feed", "feed"),
    ("std.hash", "hash"),
    ("std.icons.all", "icons"),
    ("std.num", "num"),
    ("std.paths", "paths"),
    ("std.tasks", "tasks"),
    ("url", "url"),
];

/// The module with the members of the function `asset`, which are found through it.
pub(crate) const ASSET_MEMBERS: &str = "core.asset";

/// The module with `markdown.files`, which the checker does a part of.
pub(crate) const MARKDOWN: &str = "ui.markdown";

/// The public module with things in space.
pub(crate) const SCENE: &str = "scene3d";

/// The module that programs for the command line are run with.
pub(crate) const CLI: &str = "core.cli";

/// Where a program finds a name of the library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    /// Everywhere, without an import.
    Prelude,
    /// Behind `consume` and other words that a service or context follows.
    Behind,
    /// In this one of the [`MODULES`].
    Module(&'static str),
}

/// Whether files know only the [`PRELUDE`] without an import. Otherwise they know the whole library, as before. `MOSAIC_PRELUDE=small` says it
/// for the time in which both can be checked.
pub(crate) fn is_small() -> bool {
    static IS_SMALL: LazyLock<bool> =
        LazyLock::new(|| std::env::var_os("MOSAIC_PRELUDE").is_some_and(|value| value == "small"));
    *IS_SMALL
}

/// Everywhere that a program finds a name of the library. Two modules can have functions with one name, such as `encode`.
///
/// ```
/// use mosaic_check::library::{Home, homes};
///
/// assert_eq!(homes("Row"), [Home::Prelude]);
/// assert_eq!(homes("clock"), [Home::Behind]);
/// assert_eq!(homes("Button"), [Home::Module("ui")]);
/// assert_eq!(homes("parts"), [Home::Module("code"), Home::Module("markdown")]);
/// assert!(homes("Knob").is_empty());
/// ```
pub fn homes(name: &str) -> Vec<Home> {
    HOMES.get(name).cloned().unwrap_or_default()
}

/// The public module with this name, by its place in [`MODULES`].
pub(crate) fn module_called(name: &str) -> Option<usize> {
    MODULES.iter().position(|module| module.name == name)
}

/// The public module that a path meant before there were all of them: `markdown`, `std.icons.all`.
pub(crate) fn formerly(path: &str) -> Option<&'static str> {
    let mut former = FORMER.iter();
    former
        .find(|(before, _)| *before == path)
        .map(|(_, now)| *now)
}

/// The public module that a file stands for: `num` for `core.num`.
pub(crate) fn main_of(file: &str) -> Option<&'static str> {
    let mut modules = MODULES.iter();
    modules
        .find(|module| module.main == file)
        .map(|module| module.name)
}

/// The names in imports of all modules that needed one.
pub(crate) fn imported_formerly() -> impl Iterator<Item = &'static str> {
    let former = FORMER.iter().map(|(before, _)| *before);
    former.filter(|before| !["json", "url"].contains(before))
}

/// The module that a word means which isn't the name of one, such as `math`.
pub(crate) fn meant_module(word: &str) -> Option<&'static str> {
    let mut words = OTHER_WORDS.iter();
    words
        .find(|(other, _)| *other == word)
        .map(|(_, name)| *name)
}

/// The name of an item in its public module, by the one in its file.
pub fn name_in<'a>(module: &str, name: &'a str) -> &'a str {
    let mut renamed = RENAMED.iter();
    let found = renamed.find(|(of, before, _)| (*of, *before) == (module, name));
    found.map_or(name, |(.., now)| now)
}

/// The name that something in a public module has now, if it had this one before.
pub(crate) fn renamed(module: &str, before: &str) -> Option<&'static str> {
    let mut renamed = RENAMED.iter();
    let found = renamed.find(|(of, name, _)| (*of, *name) == (module, before));
    found.map(|(.., now)| *now)
}

/// Whether only the library itself needs something that its files export.
pub fn is_inside(name: &str) -> bool {
    INSIDE.contains(&name)
}

/// Where programs find something that a file of the library exports. `None` for what only the library itself uses.
pub(crate) fn home_of(file: &str, name: &str) -> Option<Home> {
    if is_inside(name) || reach(file) == Reach::Inside {
        return None;
    }
    if PRELUDE.contains(&name) {
        return Some(Home::Prelude);
    }
    // `files` of `std.markdown` is another one.
    if BEHIND_WORDS.contains(&name) && WORDS_IN.contains(&file) {
        return Some(Home::Behind);
    }
    let mut elsewhere = ELSEWHERE.iter();
    if let Some((.., module)) = elsewhere.find(|(of, other, _)| (*of, *other) == (file, name)) {
        return Some(Home::Module(module));
    }
    let mut modules = MODULES.iter();
    let module = modules.find(|module| module.files.contains(&file))?;
    Some(Home::Module(module.name))
}

/// The homes of all names, sorted.
static HOMES: LazyLock<BTreeMap<String, Vec<Home>>> = LazyLock::new(|| {
    let mut homes: BTreeMap<String, Vec<Home>> = BTreeMap::new();
    let mut add = |name: &str, home: Home| {
        let all = homes.entry(name.to_owned()).or_default();
        if !all.contains(&home) {
            all.push(home);
        }
    };
    PRELUDE.iter().for_each(|name| add(name, Home::Prelude));
    BEHIND_WORDS.iter().for_each(|name| add(name, Home::Behind));
    for (_, name, module) in ELSEWHERE {
        add(name, Home::Module(module));
    }
    let project = Project::new();
    // The icons are many, and none of them has a name of its own.
    for file in project.files().filter(|file| !project.has_icons(*file)) {
        let path = project.module_path(file);
        let items = project.parsed(file).module.items.iter();
        for name in items.filter(|item| item.exported).filter_map(name_of) {
            match home_of(&path, name) {
                Some(Home::Module(module)) => add(name_in(module, name), Home::Module(module)),
                Some(home) => add(name, home),
                None => {}
            }
        }
    }
    homes
});

/// The name that an item declares.
fn name_of(item: &Item) -> Option<&'static str> {
    let name = match &item.kind {
        ItemKind::Const(of) => of.name,
        ItemKind::Func(of) => of.name,
        ItemKind::Struct(of) => of.name,
        ItemKind::Enum(of) => of.name,
        ItemKind::Alias(of) => of.name,
        ItemKind::Trait(of) => of.name,
        ItemKind::IntrinsicType(name, _) => *name,
        ItemKind::Component(of) => of.name,
        ItemKind::Template(of) => of.name,
        ItemKind::Theme(of) => of.name,
        ItemKind::Context(of) => of.name,
        ItemKind::Service(of) => of.name,
        ItemKind::Layout(of) | ItemKind::Draw(of) => of.name,
        ItemKind::Gesture(of) => of.name,
        ItemKind::Platform(of) => of.name,
        ItemKind::Kernel(of) => of.name,
        ItemKind::App(of) => of.name,
        ItemKind::Import(_)
        | ItemKind::Extend(_)
        | ItemKind::Extern(_)
        | ItemKind::Test(_)
        | ItemKind::Explore(_) => return None,
    };
    Some(name.name.as_str())
}

#[cfg(test)]
mod tests;
