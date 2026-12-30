//! Functions, globals and methods of TypeScript, Swift, Kotlin, Dart, Python and Rust.

use super::testing::{RENDER, TIME};
use super::types::ADDRESS;
use super::{Foreign, gone, like, near, same};

const STATE: &str = "Declare what a component remembers with `state count = 0`, and change it by assigning: `count += 1`.";
const DERIVED: &str = "Declare it with `computed total = …`. It is always up to date, and only computed when something in it changed.";
const OKLCH: &str = "`oklch(lightness, chroma, hue)` makes colors by how light they look, how strong they are, and an angle for the hue. `rgb(204, 40, 39)` takes the usual channels.";
pub(super) const CHANNELS: &str = "A shader gives a `Color`, which comes from `rgb(204, 40, 39)`, `oklch(0.6, 0.15, 30.0)`, a token such as `color.accent`, or `a.mix(b, 50%)`.";
const GRADIENT: &str = "`gradient([color.accent, color.danger], angle: 90deg)` spreads colors along a line, and `.linear`, `.radial` and `.conic` take the place of each one: `Stop(color.accent, at: 0%)`.";
const VECTORS: &str = "`float2`, `float3` and `float4` hold several numbers, `a + b`, `a * b` and `a * 0.5` work on all of them, and `v.length`, `v.normalized` and `a.dot(b)` are members.";
const MIX: &str = "`a.mix(b, 50%)` is for colors, `a.mix(b, 0.5)` for `float2`, `float3` and `float4`, and `a.lerp(b, 0.5)` for a `float`.";
const PIXEL: &str = "`func pixel(at: Point, size: Size) -> Color` knows where it is by its parameters: `at.x / size.width` goes from 0 to 1.";
const SHADER_TIME: &str = "A `draw` gets what changes as a parameter: `draw Waves(time: Duration) { … }`, and an `animate` or `clock.frame()` changes the state that is given.";
const SMOOTH: &str =
    "It is `t * t * (3.0 - 2.0 * t)` for `let t = ((x - low) / (high - low)).clamp(0.0, 1.0)`.";
const PATH: &str = "a `Path` holds lines: `var path = Path()`, then `path.move_to(p)`, `path.line_to(q)` and `path.close()`, and `canvas.fill_path(path, paint)` or `canvas.stroke_path(path, stroke)` draws it.";
/// Where the values of a theme are.
pub(crate) const OWN_THEME: &str = "a view reads the tokens of the theme that it stands in: `color.accent`, `space.md`. An argument `theme: Mine` gives it and everything inside another one.";
const PAINT: &str = "what draws is given its color, and nothing is remembered for the next call: `canvas.fill_rect(rect, color.accent)` and `canvas.line(a, b, Stroke(2px, color.line))`.";
const EFFECT: &str = "`watch query { … }` runs when `query` changes, and `mount { … }` when the view appears. What is loaded belongs in an `async computed`.";
const LEAVES: &str =
    "`mount { … }` runs when the view appears, and a `defer close()` in it when the view leaves.";
const TASK: &str = "Calling an async function in a handler starts a task, and `spawn load()` does so in async code. It ends together with the component.";
const FUNCTIONS: &str = "Functions need no wrapper: declare a `func` in the component, or write `x => …` where it is used.";
const REFERENCE: &str = "For a value, use `state`. A view gets a name by `id: \"search\"`, and `focus.to(\"search\")` gives it the focus.";
const CONTEXT: &str = "Declare a `context` with a default, give it a value with `provide`, and read it with `consume`.";
const PLATFORM: &str = "`system.platform()` is a text such as `\"web\"`, `\"ios\"` or `\"macos\"`.";
const MATH: &str = "Functions of one number are its members, as in `x.abs()`, `x.sqrt()` and `x.round()`. `min(a, b)`, `max(a, b)` and `clamp(x, low, high)` stand by themselves.";
const WAIT: &str = "`await clock.sleep(300ms)` waits, in an `async func`, a `watch`, a `mount` or a handler. To repeat something, wait in a loop: `while true { tick(); await clock.sleep(1s) }`.";
const LIMIT: &str = "`import std.tasks.{within}` has it: `await within(5s, () => load())` gives `none` when it takes longer, and ends the work.";
const FIRST: &str = "`import std.tasks.{first}` has it: `await first(() => a(), () => b())` gives the result of the first one that ends, also an error, and ends the others.";
const UNTIL: &str = "`import std.tasks.{until}` has it: `await until(() => !is_saving)` goes on as soon as the condition holds.";
const HASH: &str = "`import std.hash.{sha256}` has it: `sha256(text.to_bytes()).hex()`. `hmac_sha256(key, data)` signs, and `crc32(bytes)` finds mistakes.";
const PACK: &str = "`import std.compression.{pack, unpack}` has it: `pack(bytes)` gives gzip, and `unpack(bytes)` a `Result`.";
const CSV: &str = "`import std.csv` has it: `csv.decode(text)` gives rows of texts, and `csv.records(text)` a map for each row, by the names in the first.";
const PATHS: &str = "`import std.paths` has it, as `paths.join(folder, name)`, `paths.stem(path)` and `paths.inside(folder, name)` for names from others.";
const CANCEL: &str = "Work ends with the component that started it, and with the `watch` that did when it starts again. So a state says what should run, and a `watch` of that state does it.";
const LATER: &str = "A `watch` does something a while after the last change, because it starts again with each one: `watch text { await clock.sleep(300ms); search(text) }`.";
const PARSE: &str =
    "`int.parse(text)` and `float.parse(text)` give `none` if the text is not a number.";
const TEXT: &str = "Values go into a text with `$`: `\"$count of ${items.count}\"`. Numbers and dates have functions for how people write them: `price.money(\"EUR\")`, `count.text()`, `date.text()`.";
const WRITTEN: &str = "Numbers and dates have functions for how people write them: `x.text(digits: 1)`, `price.money(\"EUR\")`, `date.text()`.";
const LIST: &str =
    "A list is written `[1, 2, 3]`, an empty one `[]`, and `List.filled(3, 0)` repeats a value.";
const MAP: &str = "A map is written `[\"a\": 1, \"b\": 2]`, and an empty one `[:]`.";
const STORE: &str =
    "`storage.get(\"key\")` and `storage.set(\"key\", text)` keep texts on the device.";
const RANGE: &str = "`0..<n` leaves out the end, and `1..n` includes it.";
const CHECK: &str = "`panic(\"…\")` stops the program with a message, and in a `test`, `expect` checks a condition.";
const SCREEN: &str = "A component knows its own size: `if self.width >= 600px { … }`. What the system prefers is in `system`.";
const PAGES: &str = "`router.path` is the current page, `router.push(\"/path\")` opens another, and `router.back()` goes back.";
const SETTLED: &str = "`await (a(), b())` waits for several at once, and `await items.map_async(load)` does something for each part of a list. `first` from `std.tasks` waits for the first of several.";
const THEME: &str = "Colors come from the theme: `color.text`, `color.accent`, `color.surface`. Others are written `#3366ff` or `oklch(0.6, 0.2, 260)`.";
const OK: &str = "`.ok(value)` and `.error(reason)` make a `Result`.";
const EXPECT: &str =
    "`expect` takes a condition: `expect view.text == \"3\"`, `expect items.contains(x)`.";
const NOTHING: &str = "A missing value is `none`.";

/// Functions of shaders whose names stand for other things without the parentheses.
pub(crate) const ONLY_CALLED: &[&str] = &["length", "distance", "dot", "mix", "step"];

pub(super) const VALUES: &[Foreign] = &[
    // Printing
    same("println", "print"),
    like("printf", "print"),
    same("puts", "print"),
    like("echo", "print"),
    like("dump", "print"),
    same("debugPrint", "print"),
    like("NSLog", "print"),
    near(
        "console",
        "print(\"…\")",
        "`print(\"…\")` writes a line, and the service `log` has `info` and `error`.",
    ),
    near("eprintln", "log.error(\"…\")", ""),
    near(
        "alert",
        "toasts.show(\"…\")",
        "`toasts.show(\"…\")` shows a message for a few seconds. For a question, show a `Dialog` with an `if`.",
    ),
    near(
        "confirm",
        "",
        "Show a `Dialog` while a `state` says so: `if asking { Dialog(title: \"Delete it?\", on close => asking = false) { … } }`.",
    ),
    // React, Vue, Svelte, Solid
    near("useState", "state", STATE),
    near("useSignal", "state", STATE),
    near("createSignal", "state", STATE),
    near("signal", "state", STATE),
    near("reactive", "state", STATE),
    near("setState", "", STATE),
    near(
        "useReducer",
        "state",
        "Keep the step in a `state` with an `enum` type, and change it in functions of the component.",
    ),
    near("useMemo", "computed", DERIVED),
    near("createMemo", "computed", DERIVED),
    near("derived", "computed", DERIVED),
    near("derivedStateOf", "computed", DERIVED),
    near("hsl", "oklch(0.6, 0.15, 250.0)", OKLCH),
    near(
        "linearGradient",
        "gradient([color.accent, color.danger])",
        GRADIENT,
    ),
    near(
        "radialGradient",
        "gradient([color.accent, color.danger])",
        GRADIENT,
    ),
    near(
        "conicGradient",
        "gradient([color.accent, color.danger])",
        GRADIENT,
    ),
    // Shaders
    near("vec2", "float2", VECTORS),
    near("vec3", "float3", VECTORS),
    near("vec4", "float4", VECTORS),
    near("gl_FragColor", "return", CHANNELS),
    near("fragColor", "return", CHANNELS),
    near("iTime", "", SHADER_TIME),
    near("iResolution", "size", PIXEL),
    near("uv", "at", PIXEL),
    near("fragCoord", "at", PIXEL),
    near("length", "v.length", VECTORS),
    near("distance", "(a - b).length", VECTORS),
    near("normalize", "v.normalized", VECTORS),
    near("dot", "a.dot(b)", VECTORS),
    near("mix", "a.mix(b, 0.5)", MIX),
    near("lerp", "a.lerp(b, 0.5)", MIX),
    near("fract", "x - x.floor()", ""),
    near("step", "if x < edge { 0.0 } else { 1.0 }", ""),
    near("smoothstep", "t * t * (3.0 - 2.0 * t)", SMOOTH),
    near("hsla", "oklch(0.6, 0.15, 250.0)", OKLCH),
    near("lab", "oklch(0.6, 0.15, 250.0)", OKLCH),
    near("useEffect", "watch", EFFECT),
    near("useLayoutEffect", "watch", EFFECT),
    near("createEffect", "watch", EFFECT),
    near("watchEffect", "watch", EFFECT),
    near("onMount", "mount", EFFECT),
    near("onMounted", "mount", EFFECT),
    near("LaunchedEffect", "watch", EFFECT),
    near("DisposableEffect", "mount", LEAVES),
    near("onUnmounted", "mount", LEAVES),
    near("onCleanup", "defer", LEAVES),
    gone("useCallback", FUNCTIONS),
    gone(
        "memo",
        "Views are only made again when something they read has changed, so nothing has to be remembered by hand.",
    ),
    gone("useRef", REFERENCE),
    gone("createRef", REFERENCE),
    gone("forwardRef", REFERENCE),
    near("useContext", "consume", CONTEXT),
    near("createContext", "context", CONTEXT),
    near("useTheme", "color.accent", OWN_THEME),
    near("theme", "color.accent", OWN_THEME),
    near(
        "lightDark",
        "if look.dark { … } else { … }",
        "`look.dark` tells whether the theme is dark: `if look.dark { #ffffff } else { #000000 }`.",
    ),
    near("useId", "random.id()", ""),
    near("useRouter", "router", PAGES),
    near("useNavigate", "router", PAGES),
    near("navigate", "router.push(\"…\")", PAGES),
    near(
        "useQuery",
        "async computed",
        "`async computed tracks = load()` gives a `Load`, which is `.loading`, `.failed(_)` or `.ready(_)`.",
    ),
    // SwiftUI, Compose, Flutter
    near("remember", "state", STATE),
    near("rememberSaveable", "state", STATE),
    near("mutableStateOf", "state", STATE),
    near(
        "withAnimation",
        "animate: motion.quick",
        "`animate: motion.quick` on a view lets its changes move, whoever makes them.",
    ),
    near("rememberCoroutineScope", "", TASK),
    near("launch", "spawn load()", TASK),
    near("MediaQuery", "self.width", SCREEN),
    near("matchMedia", "self.width", SCREEN),
    near("innerWidth", "self.width", SCREEN),
    near("Colors", "color.accent", THEME),
    near("MaterialTheme", "color.accent", THEME),
    near(
        "runApp",
        "",
        "A program starts with an `app` that holds its views: `app Notes { … }`.",
    ),
    near(
        "showDialog",
        "",
        "Show a `Dialog` while a `state` says so: `if open { Dialog(title: \"…\", on close => open = false) { … } }`.",
    ),
    gone(
        "cn",
        "Views have no classes. A `when hovered { set … }` in a template changes the look.",
    ),
    gone(
        "clsx",
        "Views have no classes. A `when hovered { set … }` in a template changes the look.",
    ),
    gone(
        "styled",
        "Declare a look with `template Quiet for Button { set … }`, and use it by `Button(use Quiet)`.",
    ),
    near(
        "wrapping_add",
        "",
        "Whole numbers have it as a member: `a.wrapping_add(b)`.",
    ),
    near(
        "wrapping_sub",
        "",
        "Whole numbers have it as a member: `a.wrapping_sub(b)`.",
    ),
    near(
        "wrapping_mul",
        "",
        "Whole numbers have it as a member: `a.wrapping_mul(b)`.",
    ),
    near(
        "saturating_add",
        "",
        "Whole numbers have it as a member: `a.saturating_add(b)`.",
    ),
    near(
        "saturating_sub",
        "",
        "Whole numbers have it as a member: `a.saturating_sub(b)`.",
    ),
    // Globals of browsers
    near("Math", "", MATH),
    near(
        "JSON",
        "json",
        "`json.encode(value)` gives a text, and `json.decode<T>(text)` a `Result`.",
    ),
    near(
        "fetch",
        "http.get(url)",
        "`await http.get(url)` gives a `Result` with the response, and the component says `consume http`, or the function `needs { http }`.",
    ),
    near(
        "axios",
        "http.get(url)",
        "`await http.get(url)` gives a `Result` with the response, and the component says `consume http`, or the function `needs { http }`.",
    ),
    near(
        "URLSession",
        "http.get(url)",
        "`await http.get(url)` gives a `Result` with the response, and the component says `consume http`, or the function `needs { http }`.",
    ),
    near("localStorage", "storage", STORE),
    near("sessionStorage", "storage", STORE),
    near("AsyncStorage", "storage", STORE),
    near("UserDefaults", "storage", STORE),
    near("setTimeout", "clock.sleep(300ms)", WAIT),
    near("setInterval", "clock.sleep(1s)", WAIT),
    near("clearTimeout", "", CANCEL),
    near("clearInterval", "", CANCEL),
    near("AbortController", "", CANCEL),
    near("AbortSignal", "", CANCEL),
    near("CancellationToken", "", CANCEL),
    near("debounce", "", LATER),
    near("throttle", "", LATER),
    near("withTimeout", "within(5s, () => load())", LIMIT),
    near("withTimeoutOrNull", "within(5s, () => load())", LIMIT),
    near("timeout", "within(5s, () => load())", LIMIT),
    near("asyncio", "", SETTLED),
    near("race", "first(() => a(), () => b())", FIRST),
    near("waitUntil", "until(() => !is_saving)", UNTIL),
    near("waitFor", "until(() => !is_saving)", UNTIL),
    near("sleep", "clock.sleep(300ms)", WAIT),
    near("delay", "clock.sleep(300ms)", WAIT),
    near(
        "requestAnimationFrame",
        "clock.frame()",
        "`await clock.frame()` waits for the next picture, and gives the time since the last.",
    ),
    near("performance", "clock.now()", ""),
    near("DateTime", "clock.now()", ""),
    near("navigator", "router", PAGES),
    near("location", "router", PAGES),
    near(
        "document",
        "",
        "Views are made from the state, so nothing has to be looked up or changed by hand.",
    ),
    near("crypto", "random.id()", ""),
    near("uuid", "random.id()", ""),
    near("hashlib", "sha256(bytes)", HASH),
    near("createHash", "sha256(bytes)", HASH),
    near("md5", "sha256(bytes)", HASH),
    near("sha1", "sha256(bytes)", HASH),
    near("sha512", "sha256(bytes)", HASH),
    near("gzip", "pack(bytes)", PACK),
    near("zlib", "pack(bytes, format: .zlib)", PACK),
    near("CompressionStream", "pack(bytes)", PACK),
    near("DecompressionStream", "unpack(bytes)", PACK),
    near("Papa", "csv.records(text)", CSV),
    near("DictReader", "csv.records(text)", CSV),
    near("basename", "paths.name(path)", PATHS),
    near("dirname", "paths.folder(path)", PATHS),
    near("extname", "paths.ending(path)", PATHS),
    near("bisect_left", "sorted.partition_point(x => x < item)", ""),
    near("encodeURIComponent", "url.encode(text)", ""),
    near("decodeURIComponent", "url.decode(text)", ""),
    near("btoa", "text.to_bytes().base64()", ""),
    near("atob", "Bytes.from_base64(text)", ""),
    near("URL", "Url", ADDRESS),
    near("Promise", "", SETTLED),
    // Functions that are members or operators
    near("abs", "x.abs()", MATH),
    near("tan", "x.tan()", MATH),
    near("platform", "system.platform()", PLATFORM),
    near("isWeb", "system.platform() == \"web\"", ""),
    near("isIOS", "system.platform() == \"ios\"", ""),
    near("isAndroid", "system.platform() == \"android\"", ""),
    near("sqrt", "x.sqrt()", MATH),
    near("pow", "x.pow(2.0)", MATH),
    near("round", "x.round()", MATH),
    near("floor", "x.floor()", MATH),
    near("ceil", "x.ceil()", MATH),
    near("sin", "x.sin()", MATH),
    near("cos", "x.cos()", MATH),
    near("Infinity", "float.infinity", ""),
    near("PI", "float.pi", ""),
    near("len", "items.count", ""),
    near("parseInt", "int.parse(text)", PARSE),
    near("parseFloat", "float.parse(text)", PARSE),
    near("Number", "float.parse(text)", PARSE),
    near(
        "Int",
        "int(x)",
        "`int(x)` converts without loss, `x.round()` gives the nearest whole number, and `int.parse(text)` reads one.",
    ),
    near("Double", "float(x)", ""),
    near("Float", "float(x)", ""),
    near("String", "\"$x\"", TEXT),
    near("str", "\"$x\"", TEXT),
    near("format", "\"$x\"", TEXT),
    near("sprintf", "\"$x\"", TEXT),
    near("range", "0..<n", RANGE),
    near(
        "stride",
        "0..<n",
        "A range has every number. For each second one, count half as far: `for i in 0..<5 { print(\"${i * 2}\") }`.",
    ),
    near("enumerate", "items.enumerated()", ""),
    near("zip", "a.zip(b)", ""),
    near("sorted", "items.sorted()", ""),
    near("Array", "[…]", LIST),
    near("Vec", "[…]", LIST),
    near("listOf", "[…]", LIST),
    near("mutableListOf", "[…]", LIST),
    near("HashMap", "[:]", MAP),
    near("Dictionary", "[:]", MAP),
    near("mapOf", "[:]", MAP),
    near(
        "Object",
        "",
        "The fields of a `struct` are known when it is written. For keys that aren't, use a `Map`, which has `keys`, `values` and `entries`.",
    ),
    near(
        "structuredClone",
        "",
        "Values are copied when they are assigned, so there is nothing to clone.",
    ),
    // Failing
    same("fatalError", "panic"),
    like("unreachable", "panic"),
    like("abort", "panic"),
    near("todo", "panic(\"not written yet\")", ""),
    near("assert", "expect x == 1", CHECK),
    near("assertEq", "expect x == 1", EXPECT),
    near("assertEqual", "expect x == 1", EXPECT),
    near("assertEquals", "expect x == 1", EXPECT),
    near("assertTrue", "expect x == 1", EXPECT),
    near("XCTAssertEqual", "expect x == 1", EXPECT),
    near("render", "render Counter()", RENDER),
    near("mount", "render Counter()", RENDER),
    near("shallow", "render Counter()", RENDER),
    near("screen", "render Counter()", RENDER),
    near("FakeClock", "TestClock()", TIME),
    near("useFakeTimers", "TestClock()", TIME),
    near("precondition", "panic(\"…\")", CHECK),
    near("require", "panic(\"…\")", CHECK),
    near("Ok", ".ok(value)", OK),
    near("Err", ".error(reason)", OK),
    near("Error", ".error(reason)", OK),
    near(
        "NaN",
        "x.is_nan()",
        "Whether a number isn't one is asked by `x.is_nan()`.",
    ),
    near("isNaN", "x.is_nan()", ""),
    near("None", "none", NOTHING),
    near("nil", "none", NOTHING),
    near("null", "none", NOTHING),
    near("undefined", "none", NOTHING),
    same("this", "self"),
    same("rgba", "rgb"),
];

const FOR: &str =
    "Write a loop: `for item in items { … }`, or `for (index, item) in items.enumerated() { … }`.";
const COPIES: &str = "Values are copied when they are assigned, so this isn't needed.";
const PLAIN: &str =
    "Lists are used as they are: nothing has to be turned into an iterator and back.";
const SORT: &str = "`sorted(by: x => x.title)` gives a sorted copy, and `sorted()` one of values that have an order themselves.";
const MODIFIER: &str = "Views have no modifiers. What they look like and do is written in their parentheses: `Text(\"Hi\", pad: 8px, on click => open())`.";
const UNWRAP: &str = "`x ?? other` gives another value when there is none, and `if let value = x { … }` runs only with one.";
const AWAIT: &str =
    "Write `await` in front of the call, in an `async func`, and go on in the next line.";
const FAILED: &str =
    "The result is a value: `match result { case ok(value) => …, case error(reason) => … }`.";
const UNITS: &str = "A unit stands directly after its number: `16px`, `1.5s`, `90deg`.";
const LETTERS: &str = "`text.chars()` gives the characters, and `text.slice(2, 3)` a part.";
const JOINS: &str = "The `map` of an optional gives one optional, also when the function gives one itself: `text.map(int.parse)`.";
const KEYED: &str =
    "A map gives the value of a key, or `none`, by `map[key]`, and `map[key] = value` sets it.";

pub(super) const MEMBERS: &[Foreign] = &[
    // Size and parts
    same("length", "count"),
    near("len", "count", "`count` is written without parentheses."),
    near("size", "count", "`count` is written without parentheses."),
    near(
        "isNotEmpty",
        "is_empty",
        "`!items.is_empty` asks the opposite.",
    ),
    near(
        "empty",
        "is_empty",
        "`is_empty` is written without parentheses.",
    ),
    near(
        "front",
        "first",
        "`first` is written without parentheses, and `none` if there is nothing.",
    ),
    near(
        "head",
        "first",
        "`first` is written without parentheses, and `none` if there is nothing.",
    ),
    near(
        "back",
        "last",
        "`last` is written without parentheses, and `none` if there is nothing.",
    ),
    near(
        "firstOrNull",
        "first",
        "`first` is written without parentheses, and `none` if there is nothing.",
    ),
    near(
        "lastOrNull",
        "last",
        "`last` is written without parentheses, and `none` if there is nothing.",
    ),
    like("at", "get"),
    like("elementAt", "get"),
    same("nth", "get"),
    same("getOrNull", "get"),
    near("get", "map[key]", KEYED),
    near("getOrDefault", "map[key] ?? other", KEYED),
    near("set", "map[key] = value", KEYED),
    near("put", "map[key] = value", KEYED),
    near("insert", "map[key] = value", KEYED),
    near("indices", "0..<items.count", ""),
    near(
        "items",
        "entries",
        "`entries` is written without parentheses, as are `keys` and `values`.",
    ),
    near("iter_keys", "keys", ""),
    near(
        "keyCode",
        "is",
        "`k.is(.enter)` says which key it is, and `k.text` is what it types.",
    ),
    // Changing
    same("push_back", "push"),
    near(
        "add",
        "push(item)",
        "`push` adds to the end of a list, and `insert` to a set.",
    ),
    same("extend", "append"),
    same("addAll", "append"),
    same("pushAll", "append"),
    same("pop_back", "pop"),
    same("popLast", "pop"),
    like("removeLast", "pop"),
    near("shift", "remove(at: 0)", ""),
    near("removeFirst", "remove(at: 0)", ""),
    near("removeAt", "remove(at: index)", ""),
    near("unshift", "insert(item, at: 0)", ""),
    near(
        "splice",
        "remove(at: index)",
        "`remove(at: 0)` and `insert(item, at: 0)` change one place, and `slice` gives a part.",
    ),
    near("delete", "remove(key)", ""),
    near(
        "clear",
        "items = []",
        "Assign an empty one: `items = []`, or `[:]` for a map.",
    ),
    near(
        "removeAll",
        "items = []",
        "Assign an empty one: `items = []`. `remove_where(x => …)` takes out some.",
    ),
    near(
        "retain",
        "remove_where(x => …)",
        "`filter(x => …)` gives a copy with what fits, and `remove_where(x => …)` takes out the rest.",
    ),
    same("removeIf", "remove_where"),
    // Looking for something
    same("includes", "contains"),
    same("has", "contains"),
    same("containsKey", "contains"),
    same("hasKey", "contains"),
    same("some", "any"),
    same("every", "all"),
    same("allSatisfy", "all"),
    like("firstIndex", "find_index"),
    same("indexWhere", "find_index"),
    same("firstWhere", "find"),
    same("detect", "find"),
    near("position", "find_index(x => …)", ""),
    near("search", "index_of(part)", ""),
    // From one list to another
    gone("forEach", FOR),
    gone("each", FOR),
    near(
        "reduce",
        "fold(0, (sum, x) => sum + x)",
        "`fold` takes the first value, and then the function: `items.fold(0, (sum, x) => sum + x)`.",
    ),
    near("inject", "fold(0, (sum, x) => sum + x)", ""),
    same("where", "filter"),
    like("select", "filter"),
    like("collect_map", "map"),
    same("mapNotNull", "compact_map"),
    same("filterMap", "compact_map"),
    same("concatMap", "flat_map"),
    like("expand", "flat_map"),
    same("flatMap", "flat_map"),
    near("flatMap", "map", JOINS),
    near("andThen", "map", JOINS),
    same("groupBy", "grouped"),
    same("chunks", "chunked"),
    same("chunk", "chunked"),
    same("distinct", "unique"),
    same("uniq", "unique"),
    near("dedup", "unique()", ""),
    near("toSet", "Set.from(items)", ""),
    like("fromEntries", "from"),
    like("subtract", "minus"),
    like("subtracting", "minus"),
    same("prefix", "take"),
    same("limit", "take"),
    same("skip", "drop"),
    near("dropFirst", "drop(1)", ""),
    near("dropLast", "take(items.count - 1)", ""),
    near("suffix", "drop(items.count - n)", ""),
    near("takeLast", "drop(items.count - n)", ""),
    near("tail", "drop(1)", ""),
    same("sublist", "slice"),
    same("subarray", "slice"),
    near("sort", "sorted()", SORT),
    near("sortBy", "sorted(by: x => …)", SORT),
    near("sorted_by", "sorted(by: x => …)", SORT),
    near("sort_by_key", "sorted(by: x => …)", SORT),
    near("toSorted", "sorted()", SORT),
    near(
        "reverse",
        "reversed()",
        "`reversed()` gives a copy in the other order: `items = items.reversed()`.",
    ),
    same("toReversed", "reversed"),
    same("rev", "reversed"),
    near("enumerate", "enumerated()", ""),
    same("withIndex", "enumerated"),
    same("indexed", "enumerated"),
    same("eachWithIndex", "enumerated"),
    same("joined", "join"),
    same("joinToString", "join"),
    same("minBy", "min_by"),
    same("maxBy", "max_by"),
    gone("iter", PLAIN),
    gone("into_iter", PLAIN),
    gone("collect", PLAIN),
    gone("to_vec", PLAIN),
    gone("toArray", PLAIN),
    gone("clone", COPIES),
    gone("cloned", COPIES),
    gone("freeze", COPIES),
    same("copyWith", "with"),
    near(
        "copy",
        "with(title: \"…\")",
        "`with` gives a copy with some fields changed, and a plain copy needs nothing.",
    ),
    // Text
    near(
        "toString",
        "\"$x\"",
        "Values go into a text with `$`: `\"$x\"`.",
    ),
    near(
        "description",
        "\"$x\"",
        "Values go into a text with `$`: `\"$x\"`.",
    ),
    same("toUpperCase", "upper"),
    same("uppercase", "upper"),
    same("uppercased", "upper"),
    same("toUpper", "upper"),
    same("toLowerCase", "lower"),
    same("lowercase", "lower"),
    same("lowercased", "lower"),
    same("toLower", "lower"),
    same("capitalize", "capitalized"),
    same("hasPrefix", "starts_with"),
    same("hasSuffix", "ends_with"),
    same("strip", "trim"),
    same("trimmed", "trim"),
    like("trimmingCharacters", "trim"),
    same("removePrefix", "trim_prefix"),
    like("strip_prefix", "trim_prefix"),
    same("removeSuffix", "trim_suffix"),
    like("strip_suffix", "trim_suffix"),
    same("replaceAll", "replace"),
    like("replacingOccurrences", "replace"),
    same("substring", "slice"),
    near(
        "substr",
        "slice(start, end)",
        "`slice` takes where the part starts and where it ends, not how long it is.",
    ),
    near("charAt", "chars()[index]", LETTERS),
    near("characters", "chars()", LETTERS),
    near("charCodeAt", "chars()[index].code", LETTERS),
    near("codePointAt", "chars()[index].code", LETTERS),
    same("splitlines", "lines"),
    same("repeat", "repeated"),
    same("ljust", "pad_end"),
    same("rjust", "pad_start"),
    same("padLeft", "pad_start"),
    same("padRight", "pad_end"),
    same("encodeToByteArray", "to_bytes"),
    same("as_bytes", "to_bytes"),
    same("toHex", "hex"),
    same("isAlphabetic", "is_letter"),
    same("isWhitespace", "is_space"),
    same("compareTo", "compare"),
    like("localeCompare", "compare"),
    same("cmp", "compare"),
    near("equals", "a == b", "Values are compared with `==`."),
    near("eq", "a == b", "Values are compared with `==`."),
    // Numbers
    near("format", "text()", WRITTEN),
    near("formatted", "text()", WRITTEN),
    near("toLocaleString", "text()", WRITTEN),
    same("toFixed", "fixed"),
    same("toStringAsFixed", "fixed"),
    like("rounded_to", "fixed"),
    same("ceiling", "ceil"),
    same("trunc", "truncate"),
    same("squareRoot", "sqrt"),
    like("log", "ln"),
    same("powi", "pow"),
    same("powf", "pow"),
    same("signum", "sign"),
    same("coerceIn", "clamp"),
    same("clamped", "clamp"),
    near("coerceAtLeast", "max(x, low)", ""),
    near("coerceAtMost", "min(x, high)", ""),
    same("rem_euclid", "modulo"),
    same("mod", "modulo"),
    near("isFinite", "x.abs() < float.infinity", ""),
    near(
        "toInt",
        "round()",
        "`round()`, `floor()`, `ceil()` and `truncate()` say what happens to the fraction.",
    ),
    near("toDouble", "float(x)", ""),
    near("toFloat", "float(x)", ""),
    near("doubleValue", "float(x)", ""),
    near("parse", "int.parse(text)", PARSE),
    near(
        "toRadians",
        "x * 1deg",
        "Angles are values with a unit: `90deg`. `angle.radians()` gives the number of radians, and `deg.radians(x)` makes an angle of it.",
    ),
    near("dp", "16px", UNITS),
    near("sp", "16px", UNITS),
    near("px", "16px", UNITS),
    near("seconds", "2s", UNITS),
    near("milliseconds", "300ms", UNITS),
    near(
        "inMilliseconds",
        "time / 1ms",
        "A length of time divided by another gives a number: `time / 1ms`.",
    ),
    near(
        "inSeconds",
        "time / 1s",
        "A length of time divided by another gives a number: `time / 1s`.",
    ),
    near("elapsed", "clock.now() - began", ""),
    like("difference", "minus"),
    near("getTime", "ms", ""),
    near("addDays", "plus_days(1)", ""),
    // Missing values and failures
    near("unwrap", "x ?? panic(\"…\")", UNWRAP),
    near("expect", "x ?? panic(\"…\")", UNWRAP),
    same("unwrapOr", "or"),
    like("getOrElse", "or"),
    near("unwrap_or_default", "x ?? 0", UNWRAP),
    near("isSome", "x != none", UNWRAP),
    near("isPresent", "x != none", UNWRAP),
    near("isNone", "x == none", UNWRAP),
    near("let", "if let value = x { … }", UNWRAP),
    near("isOk", "result is .ok(_)", FAILED),
    near("isErr", "result is .error(_)", FAILED),
    same("map_err", "map_error"),
    near(
        "ok",
        "value",
        "`value` gives the value of a `Result`, or `none`.",
    ),
    near("then", "await", AWAIT),
    near("catch", "", FAILED),
    near(
        "finally",
        "defer close()",
        "`defer close()` runs at the end of the block, however it ends.",
    ),
    // Addresses
    near("href", "text()", ""),
    near("protocol", "scheme", ""),
    near("hostname", "host", ""),
    near("pathname", "path", ""),
    near("searchParams", "query", ""),
    near("hash", "fragment", ""),
    near("username", "user", ""),
    // Tests
    gone("toBe", EXPECT),
    gone("toEqual", EXPECT),
    gone("toStrictEqual", EXPECT),
    gone("toContain", EXPECT),
    gone("toBeTrue", EXPECT),
    gone("toBeTruthy", EXPECT),
    gone("toBeVisible", EXPECT),
    gone("toHaveText", EXPECT),
    // Events and references
    near(
        "target",
        "",
        "`on change(value) => …` gives the new value itself, so there is no event object.",
    ),
    near(
        "preventDefault",
        "claim()",
        "`claim()` keeps an event from the views around this one.",
    ),
    near(
        "stopPropagation",
        "claim()",
        "`claim()` keeps an event from the views around this one.",
    ),
    near("current", "", REFERENCE),
    near(
        "rawValue",
        "name",
        "An enum without payloads has `name`. Other texts and numbers come from a `computed` that matches on `self`.",
    ),
    near("allCases", "cases", ""),
    near("entries", "cases", ""),
    like("with_alpha", "faded"),
    like("withOpacity", "faded"),
    like("opacity", "faded"),
    like("withValues", "faded"),
    like("lighten", "lighter"),
    like("darken", "darker"),
    // Drawing
    gone("beginPath", PATH),
    gone("moveTo", PATH),
    gone("lineTo", PATH),
    gone("bezierCurveTo", PATH),
    gone("quadraticCurveTo", PATH),
    gone("closePath", PATH),
    gone("fillStyle", PAINT),
    gone("strokeStyle", PAINT),
    gone("lineWidth", PAINT),
    near(
        "fillText",
        "text(\"…\", at: p, font: font.body, color: color.text)",
        "",
    ),
    near(
        "drawText",
        "text(\"…\", at: p, font: font.body, color: color.text)",
        "",
    ),
    near(
        "fillRect",
        "fill_rect(rect, paint)",
        "`canvas.fill_rect(Rect(0px, 0px, 10px, 10px), paint)` fills one.",
    ),
    near(
        "strokeRect",
        "stroke_rect(rect, stroke)",
        "`canvas.stroke_rect(Rect(0px, 0px, 10px, 10px), Stroke(2px, color.line))` draws the line around one.",
    ),
    near(
        "drawRect",
        "fill_rect(rect, paint)",
        "`canvas.fill_rect(rect, paint)` fills one, and `canvas.stroke_rect(rect, Stroke(2px, color.line))` draws the line around it.",
    ),
    near(
        "drawRoundRect",
        "fill_rect(rect, paint, radius: 8px)",
        "`canvas.fill_rect(rect, paint, radius: 8px)` has round corners, and so has `canvas.stroke_rect`.",
    ),
    near(
        "drawCircle",
        "fill_circle(center, radius, paint)",
        "`canvas.fill_circle(center, radius, paint)` fills one, and `canvas.stroke_circle(center, radius, Stroke(2px, color.line))` draws the line around it.",
    ),
    near(
        "drawPath",
        "fill_path(path, paint)",
        "`canvas.fill_path(path, paint)` fills it, and `canvas.stroke_path(path, Stroke(2px, color.line))` draws the line.",
    ),
    near("drawLine", "line(from, to, stroke)", ""),
    near("drawArc", "arc(center, radius, start, sweep, stroke)", ""),
    near("drawImage", "image(source, rect)", ""),
    near("drawSprite", "sprites(sheet, list)", ""),
    // Anchors
    same("window_bottom_left", "window_bottom_start"),
    same("window_bottom_right", "window_bottom_end"),
    same("window_top_left", "window_top_start"),
    same("window_top_right", "window_top_end"),
    // Modifiers
    gone("padding", MODIFIER),
    gone("frame", MODIFIER),
    gone("background", MODIFIER),
    gone("foregroundColor", MODIFIER),
    gone("foregroundStyle", MODIFIER),
    gone("font", MODIFIER),
    gone("cornerRadius", MODIFIER),
    gone("clipShape", MODIFIER),
    gone("shadow", MODIFIER),
    gone("onTapGesture", MODIFIER),
    gone("onAppear", MODIFIER),
    gone("clickable", MODIFIER),
    gone("fillMaxWidth", MODIFIER),
    gone("animation", MODIFIER),
];

pub(super) const CONSTANTS: &[Foreign] = &[
    same("max", "greatest"),
    same("max_value", "greatest"),
    like("largest", "greatest"),
    like("highest", "greatest"),
    same("min", "least"),
    same("min_value", "least"),
    like("smallest", "least"),
    like("lowest", "least"),
    like("inf", "infinity"),
    same("positive_infinity", "infinity"),
];
