//! Words of the language, where they fit.

use mosaic_base::Symbol;
use mosaic_syntax::ast::ItemKind;
use mosaic_syntax::token::TokenKind;

use super::next::Next;
use super::place::{Fixed, Inside, Place, Probe};

/// A word that can stand in a place.
pub struct Word {
    /// The word, or a few that belong together.
    pub text: &'static str,
    /// What is written, with `$0` where the cursor comes. The word and a space if this is empty.
    pub insert: &'static str,
    /// What it does.
    pub about: &'static str,
}

const fn word(text: &'static str, insert: &'static str, about: &'static str) -> Word {
    Word {
        text,
        insert,
        about,
    }
}

const CONST_FUNC: Word = word(
    "const func",
    "const func $0",
    "A function that is called before the program runs if its arguments are known",
);

const ITEMS: &[Word] = &[
    word("component", "component $0", "A part of the interface"),
    word("import", "import $0", "Names from other modules"),
    word("export", "export $0", "Lets other modules use what follows"),
    word("func", "func $0", "A function"),
    word(
        "async func",
        "async func $0",
        "A function that waits for something",
    ),
    word("struct", "struct $0", "A type with fields"),
    word("enum", "enum $0", "A type that is one of several cases"),
    word(
        "const",
        "const $0",
        "A value that is known before the program runs",
    ),
    CONST_FUNC,
    word(
        "service",
        "service $0",
        "State and functions that components share",
    ),
    word("theme", "theme $0", "Values of tokens"),
    word(
        "template",
        "template $0",
        "Arguments with a name, for one component",
    ),
    word("extend", "extend $0", "More functions for a type"),
    word(
        "type",
        "type $0",
        "Another name for a type, or one with a condition",
    ),
    word("trait", "trait $0", "Functions that several types have"),
    word(
        "context",
        "context $0",
        "A value for everything inside of a view",
    ),
    word(
        "app",
        "app $0",
        "What is built: windows, routes and settings",
    ),
    word("test", "test \"$0\" {\n}", "Checks what the program does"),
    word(
        "explore",
        "explore $0",
        "Pictures of a component with different properties",
    ),
    word(
        "layout",
        "layout $0",
        "A container that places its children itself",
    ),
    word("draw", "draw $0", "A view that paints itself"),
    word(
        "gesture",
        "gesture $0",
        "Something people do with a pointer",
    ),
    word(
        "kernel",
        "kernel $0",
        "Fast code for many numbers, next to a simple version",
    ),
    word(
        "extern",
        "extern $0",
        "Functions from C, Rust or JavaScript",
    ),
    word("platform", "platform $0", "A view that the platform brings"),
];

const COMPONENT: &[Word] = &[
    word("property", "property $0", "What the parent gives"),
    word("event", "event $0", "What the parent hears"),
    word("state", "state $0", "What can change"),
    word(
        "computed",
        "computed $0",
        "What follows from properties and state",
    ),
    word(
        "async computed",
        "async computed $0",
        "What a function gives later",
    ),
    word("consume", "consume $0", "Uses a service or context"),
    word(
        "func",
        "func $0",
        "A function that can read and change state",
    ),
    word(
        "async func",
        "async func $0",
        "A function that waits for something",
    ),
    word("watch", "watch $0", "Runs after a value has changed"),
    word(
        "mount",
        "mount {\n  $0\n}",
        "Runs once after the component appears",
    ),
    word(
        "semantics",
        "semantics($0)",
        "What assistive technology hears",
    ),
    word(
        "page",
        "page(title: $0)",
        "What is true of the page it is shown on, such as its title",
    ),
    word("spec", "spec {\n  $0\n}", "What always has to be true"),
];

const SERVICE: &[Word] = &[
    word("property", "property $0", "What it is made with"),
    word("state", "state $0", "What can change"),
    word("computed", "computed $0", "What follows from the state"),
    word(
        "func",
        "func $0",
        "A function that can read and change state",
    ),
    word(
        "async func",
        "async func $0",
        "A function that waits for something",
    ),
    word("consume", "consume $0", "Uses another service"),
    word("watch", "watch $0", "Runs after a value has changed"),
    word("mount", "mount {\n  $0\n}", "Runs once after it was made"),
];

const GESTURE: &[Word] = &[
    word(
        "when",
        "when $0 {\n}",
        "A phase: what happens until the next one",
    ),
    word("event", "event $0", "What the view hears"),
    word("state", "state $0", "What can change"),
    word("computed", "computed $0", "What follows from the state"),
    word("consume", "consume $0", "Uses a service or context"),
    word(
        "func",
        "func $0",
        "A function that can read and change state",
    ),
    word(
        "async func",
        "async func $0",
        "A function that waits for something",
    ),
];

const PLATFORM: &[Word] = &[
    word("property", "property $0", "What the parent gives"),
    word("event", "event $0", "What the parent hears"),
    word("impl", "impl $0", "The view that a platform has for it"),
];

/// The functions that a `layout` or `draw` is about, which come before others until they are there.
const PRIMITIVE: &[(Inside, Word)] = &[
    (
        Inside::Layout,
        word(
            "func arrange",
            "func arrange(children: Children, limits: Limits) -> Size {\n  $0\n}",
            "Places the children, and says how large it is",
        ),
    ),
    (
        Inside::Draw,
        word(
            "func paint",
            "func paint(canvas: Canvas, size: Size) {\n  $0\n}",
            "Paints on a canvas",
        ),
    ),
    (
        Inside::Draw,
        word(
            "func pixel",
            "func pixel(at: Point, size: Size) -> Color = $0",
            "The color at each point, which a graphics card finds out",
        ),
    ),
];

const PRIVATE: Word = word(
    "private",
    "private $0",
    "A member that only this file knows",
);

const TYPE: &[Word] = &[
    word("func", "func $0", "A function of the values"),
    word(
        "mutating func",
        "mutating func $0",
        "A function that changes the value",
    ),
    word(
        "static func",
        "static func $0",
        "A function of the type itself",
    ),
    word("computed", "computed $0", "What follows from the value"),
    word("const", "const $0", "A constant of the type"),
    CONST_FUNC,
    word(
        "static const func",
        "static const func $0",
        "The same as a function of the type itself",
    ),
];

const CODE: &[Word] = &[
    word("let", "let $0", "A name for a value"),
    word("var", "var $0", "A name for a value that can change"),
    word("if", "if $0 {\n}", ""),
    word("for", "for $0 {\n}", ""),
    word("match", "match $0 {\n}", ""),
    word("return", "return $0", ""),
    word("while", "while $0 {\n}", ""),
    word("defer", "defer $0", "Runs at the end"),
    word("break", "break", ""),
    word("continue", "continue", ""),
];

const VIEWS: &[Word] = &[
    word("if", "if $0 {\n}", "Views that are there under a condition"),
    word("for", "for $0 {\n}", "Views for each of several values"),
    word("match", "match $0 {\n}", "Views for each case"),
    word("let", "let $0", "A name for a value"),
    word(
        "provide",
        "provide $0 {\n}",
        "Another value of a context for everything inside",
    ),
    word(
        "key",
        "key $0 {\n}",
        "Views that are made anew when a value changes",
    ),
];

/// Settings of an app, with their type.
pub const SETTINGS: &[(&str, &str)] = &[
    ("id", "string"),
    ("title", "string"),
    ("version", "string"),
    ("icon", "string"),
    ("theme", "Theme"),
    ("dark_theme", "Theme"),
    ("terminal_theme", "Theme"),
    ("terminal_dark_theme", "Theme"),
    ("text_scale", "float"),
    ("fidelity", "Fidelity"),
    ("optimize", "Optimize"),
    ("schemes", "List<string>"),
    ("file_types", "List<FileType>"),
    ("once", "bool"),
    ("camera_reason", "string"),
    ("location_reason", "string"),
    ("microphone_reason", "string"),
];

/// What a setting of an app does, or an argument of one of its windows.
pub fn about_setting(name: &str, is_window: bool) -> Option<&'static str> {
    let about = match (name, is_window) {
        ("title", true) => "What the window is called. Without it, this is the `title` of the app.",
        ("width", true) => "How wide the window is when it opens.",
        ("height", true) => "How high the window is when it opens.",
        ("min_width", true) => "People can't make the window narrower than this.",
        ("min_height", true) => "People can't make the window lower than this.",
        (_, true) => return None,
        ("id", _) => {
            "The name that no other app in the world has, such as `com.example.notes`. Systems know the app by it."
        }
        ("title", _) => "What people call the app.",
        ("version", _) => "The version that people see.",
        ("icon", _) => "The path of the picture for the app.",
        ("theme", _) => "How the app looks. It is also for the dark if there is no `dark_theme`.",
        ("dark_theme", _) => "How the app looks where people want it dark.",
        ("terminal_theme", _) => "How the app looks in a terminal.",
        ("terminal_dark_theme", _) => {
            "How the app looks in a terminal with a dark background. Without it, this is `terminal_theme`."
        }
        ("text_scale", _) => {
            "With `1`, texts and controls always have the size of the theme. Without this setting they are as large as the person wants them in all programs."
        }
        ("fidelity", _) => {
            "How alike the app has to be everywhere: `.native` follows each platform, `.balanced` has the same theme and \
             layout, and `.exact` has the same pixels."
        }
        ("optimize", _) => {
            "What a build for people is best at: `.balanced`, `.speed`, `.size` or `.memory`."
        }
        ("schemes", _) => {
            "How the app's own addresses begin: with `[\"todo\"]`, the system opens `todo:/lists/7` with the app, at the route `/lists/7`. In browsers this is `web+todo:/lists/7`."
        }
        ("file_types", _) => {
            "The kinds of files that the system opens with the app. `await arrivals.opened()` gives them."
        }
        ("once", _) => {
            "Whether starting the app again shows the one that runs. Without it, that is so if there are `schemes`."
        }
        ("camera_reason", _) => {
            "Why the app wants the camera: a sentence that people read when the system asks them."
        }
        ("location_reason", _) => {
            "Why the app wants to know where the device is: a sentence that people read when the system asks them."
        }
        ("microphone_reason", _) => {
            "Why the app wants the microphone: a sentence that people read when the system asks them."
        }
        _ => return None,
    };
    Some(about)
}

/// The type of a setting of an app, or of an argument of one of its windows.
pub fn type_of_setting(name: &str, is_window: bool) -> Option<&'static str> {
    let list = match is_window {
        true => fixed(Fixed::WindowArgument),
        false => SETTINGS,
    };
    list.iter().find(|(n, _)| *n == name).map(|(_, ty)| *ty)
}

/// Names that only mean something in one place, with their type or what they are.
pub fn fixed(of: Fixed) -> &'static [(&'static str, &'static str)] {
    match of {
        Fixed::Target => &[
            ("web", ""),
            ("macos", ""),
            ("windows", ""),
            ("linux", ""),
            ("ios", ""),
            ("android", ""),
            ("terminal", ""),
            (
                "device",
                "A small chip with a screen, only if the app names it",
            ),
        ],
        Fixed::WindowArgument => &[
            ("title", "string"),
            ("width", "px"),
            ("height", "px"),
            ("min_width", "px"),
            ("min_height", "px"),
        ],
        Fixed::Dimension => &[
            ("self", "A property of the component, or its size"),
            ("theme", "Theme"),
            ("dark", "bool"),
            ("direction", "TextDirection"),
            ("reduced_motion", "bool"),
            ("can_hover", "bool"),
        ],
        Fixed::Measure => &[
            ("contrast", ""),
            ("alignment", ""),
            ("rhythm", ""),
            ("hierarchy", ""),
            ("balance", ""),
            ("density", ""),
        ],
        Fixed::Version => &[
            ("simd", "Many values at once, on every processor"),
            ("portable", "Another formula for one value"),
            ("avx2", "Only for these processors"),
            ("sse4", "Only for these processors"),
            ("neon", "Only for these processors"),
            ("wasm_simd", "Only for WebAssembly"),
        ],
        Fixed::Platform => &[
            ("web", ""),
            ("macos", ""),
            ("windows", ""),
            ("linux", ""),
            ("ios", ""),
            ("android", ""),
        ],
        Fixed::Budget => &[
            ("self.update_time", "How long an update takes at most"),
            ("self.memory", "How much memory it takes"),
        ],
        Fixed::Profile => &[(".mid_android", "A phone that many people have")],
        Fixed::Speedup => &[("self.speedup", "How much faster it is than the reference")],
        Fixed::Proof => &[
            ("exhaustive", "Tries every input"),
            ("solver", "Proves it for every input"),
            ("sampled", "Tries some inputs, which proves nothing"),
        ],
    }
}

/// The words that can begin what stands in a place, the usual ones first.
pub fn words(place: &Place, probe: &Probe) -> Vec<&'static Word> {
    const ELSE: &Word = &word("else", "else {\n  $0\n}", "");
    const ELSE_VALUE: &Word = &word("else", "else { $0 }", "The other value");
    const ELSE_ARM: &Word = &word("else", "else => $0", "What happens for all others");
    const EXPECT: &Word = &word("expect", "expect $0", "What has to be true now");
    const GIVEN: &Word = &word("given", "given $0", "Which inputs are meant");
    const ASSERT: &Word = &word("assert", "assert $0", "What has to be proved");
    const BUDGET: &Word = &word("budget", "budget $0", "What may be used of time or memory");
    const VARY: &Word = &word("vary", "vary $0", "Something that has several values");
    const ACROSS: &Word = &word("across", "across $0", "What all are shown with");
    const JUDGE: &Word = &word("judge", "judge $0", "What makes one better than another");
    const KEY: &Word = &word(
        "key",
        "key $0",
        "What tells the values apart when they move",
    );
    const NEEDS: &Word = &word("needs", "needs $0", "Services that the function uses");
    const FOR: &Word = &word("for", "for $0", "What it stands for");
    const VERIFY: &Word = &word("verify", "verify $0", "How the fast versions are proved");
    const KEEP: &Word = &word("keep", "keep if $0", "When a fast version is worth it");
    const KEEP_IF: &Word = &word("if", "if $0", "");
    const WHERE: &Word = &word("where", "where $0", "Which of them are meant");
    const IS: &Word = &word("is", "is $0", "Whether it is one of its cases");
    const WITH: &Word = &word(
        "with",
        "with { $0 }",
        "Services and contexts to use instead of the usual ones",
    );
    const AT: &Word = &word("at", "at ($0)", "The size of the window");
    const RENDER: &Word = &word("render", "render $0", "A component without a window");
    const FORALL: &Word = &word("forall", "forall $0 in ", "True for each of several values");
    const EXISTS: &Word = &word(
        "exists",
        "exists $0 in ",
        "True for at least one of several",
    );
    const COMPUTED: &Word = &word("computed", "computed $0", "What a function gives later");
    const CASE: &Word = &word("case", "case $0", "What happens for some of the values");
    const IN: &Word = &word("in", "in $0", "");
    const FUNC: &Word = &word("func", "func $0", "A function");
    const USE: &Word = &word("use", "use $0", "Takes over a template");
    const WHEN: &Word = &word("when", "when $0 {\n}", "Rules that apply under a condition");
    const SET: &Word = &word("set", "set $0", "Gives a property a value");
    const ON: &Word = &word("on", "on $0", "What happens at an event");
    const GO: &Word = &word("go", "go $0", "The next phase of the gesture");
    const SPEC: &Word = &word("spec", "spec {\n  $0\n}", "What always has to be true");
    const NONE: &Word = &word("none", "none", "No value");
    const TRUE: &Word = &word("true", "true", "");
    const FALSE: &Word = &word("false", "false", "");
    const IF: &Word = &word("if", "if $0 { } else { }", "One of two values");
    const MATCH: &Word = &word("match", "match $0 {\n}", "A value for each case");
    const AWAIT: &Word = &word("await", "await $0", "Waits for a function to end");
    const SPAWN: &Word = &word(
        "spawn",
        "spawn $0",
        "Starts a function without waiting for it",
    );
    const RAW: &Word = &word("raw", "raw $0", "A value on purpose instead of a token");
    const BIND: &Word = &word("bind", "bind $0", "Also takes changes back");
    const ROUTE: &Word = &word("route", "route \"/$0\" => ", "A page at an address");
    const WINDOW: &Word = &word("window", "window $0 {\n}", "A window with a view");
    const TARGETS: &Word = &word("targets", "targets { $0 }", "What is built");
    const ON_STOP: &Word = &word(
        "on stop",
        "on stop(problem) {\n  $0\n}",
        "What is still saved when the program has stopped",
    );
    const PROVIDE: &Word = &word("provide", "provide $0", "Which service is used");
    const REFERENCE: &Word = &word("reference", "reference $0", "The simple version");
    const IMPL: &Word = &word("impl", "impl $0", "A fast version");

    let before = probe.around.before.map(|token| token.kind);
    match place {
        Place::Next(Next::For) => vec![IN],
        Place::Next(Next::Key) => vec![KEY],
        Place::Next(Next::Async) => vec![FUNC, COMPUTED],
        Place::Next(Next::Const) => vec![FUNC],
        Place::Next(Next::Static) => vec![FUNC, &CONST_FUNC],
        Place::Next(Next::Signature) => vec![NEEDS],
        Place::Next(Next::Name) => vec![FOR],
        Place::Next(Next::Rendered { with, at }) => {
            let with = with.then_some(WITH);
            with.into_iter().chain(at.then_some(AT)).collect()
        }
        Place::Next(Next::Budget) => vec![ON],
        Place::Next(Next::Keep) => vec![KEEP_IF],
        Place::Next(Next::Where) => vec![WHERE],
        Place::Next(Next::Is) => vec![IS],
        Place::Next(Next::Arm { is_named }) => {
            let is = is_named.then_some(IS);
            [CASE, ELSE_ARM].into_iter().chain(is).collect()
        }
        // `if a { 1 }` in the middle of a line gives a value.
        Place::Next(Next::If { is_value: true }) => vec![ELSE_VALUE],
        Place::Next(Next::If { is_value: false }) => vec![ELSE],
        Place::Item { is_exported } => {
            let words = ITEMS.iter();
            let words = words.filter(|word| {
                !is_exported
                    || !matches!(word.text, "import" | "export" | "test" | "explore" | "app")
            });
            words.collect()
        }
        Place::Member(Inside::Component) => COMPONENT.iter().chain(VIEWS).collect(),
        Place::Member(Inside::Service) => SERVICE.iter().chain([&PRIVATE]).collect(),
        Place::Member(Inside::Struct | Inside::Extend) => TYPE.iter().chain([&PRIVATE]).collect(),
        Place::Member(Inside::Enum) => [CASE].into_iter().chain(TYPE).chain([&PRIVATE]).collect(),
        Place::Member(Inside::Trait) => vec![FUNC],
        Place::Member(inside @ (Inside::Layout | Inside::Draw)) => {
            let funcs = match probe.item_around() {
                Some(ItemKind::Layout(it) | ItemKind::Draw(it)) => it.funcs.as_slice(),
                _ => &[],
            };
            // A drawing has one of two functions.
            let has = |name: &str| funcs.iter().any(|func| func.name.name == name);
            let is_open = !["arrange", "paint", "pixel"].iter().any(|name| has(name));
            let own = PRIMITIVE.iter().filter(|(of, _)| of == inside && is_open);
            own.map(|(_, word)| word).chain([FUNC, SPEC]).collect()
        }
        Place::Member(Inside::Template) => vec![SET, WHEN, USE],
        Place::Member(Inside::Theme) => vec![USE, FUNC],
        Place::Member(Inside::App) => vec![ROUTE, WINDOW, TARGETS, PROVIDE, ON_STOP],
        Place::Member(Inside::Gesture) => GESTURE.iter().collect(),
        Place::Member(Inside::Phase) => vec![ON],
        Place::Member(Inside::Platform) => PLATFORM.iter().collect(),
        Place::Member(Inside::Kernel) => vec![REFERENCE, IMPL, VERIFY, KEEP],
        Place::Member(Inside::Explore) => vec![VARY, ACROSS, JUDGE],
        Place::Clause => vec![GIVEN, ASSERT, BUDGET],
        Place::Statement { in_view: true } => VIEWS.iter().collect(),
        Place::Statement { in_view: false } => {
            let expect = probe.is_in_test().then_some(EXPECT);
            let is_gesture = matches!(probe.item_around(), Some(ItemKind::Gesture(_)));
            let go = is_gesture.then_some(GO);
            let words = expect.into_iter().chain(go).chain(CODE);
            words.chain([AWAIT, SPAWN]).collect()
        }
        Place::Arm => vec![CASE, ELSE],
        Place::Argument => vec![ON, USE, WHEN, NONE, TRUE, FALSE, IF, MATCH, AWAIT],
        // Only components can be rendered.
        Place::Value if before == Some(TokenKind::Render) => Vec::new(),
        Place::Value => {
            let mut words = vec![NONE, TRUE, FALSE, IF, MATCH, AWAIT, SPAWN];
            if before == Some(TokenKind::Colon) {
                words.extend([RAW, BIND]);
            }
            if before == Some(TokenKind::Assert) {
                words.extend([FORALL, EXISTS]);
            }
            if probe.is_in_test() {
                words.push(RENDER);
            }
            words
        }
        _ => Vec::new(),
    }
}

/// The types of `std.drawing` that a word writes.
pub fn types_of(word: &Word) -> &'static [&'static str] {
    match word.text {
        "func arrange" => &["Children", "Limits", "Size"],
        "func paint" => &["Canvas", "Size"],
        "func pixel" => &["Point", "Size"],
        _ => &[],
    }
}

/// The values of a type that are words: whether this is one of them.
pub fn is_value_of(word: &Word, ty: &str) -> bool {
    match word.text {
        // `fill: true` is one part of the room.
        "true" | "false" => matches!(ty.trim_end_matches('?'), "bool" | "fr"),
        "none" => ty.ends_with('?'),
        _ => false,
    }
}

/// Whether a setting of an app is given already.
pub fn is_given(
    settings: &[(mosaic_syntax::ast::Ident, mosaic_syntax::ast::Expr)],
    name: &str,
) -> bool {
    let name = Symbol::new(name);
    settings.iter().any(|(given, _)| given.name == name)
}
