# The small prelude: where this branch stands

**Unfinished.** Steps 0 and 1 of the plan below and a part of step 2 are in the source, and nobody has run its tests in this state. What is done, what is missing and what differs from the plan is in [local/prelude.md](local/prelude.md).

- **There:** the modules of `std` can be imported beside the names of today. The environment variable `MOSAIC_PRELUDE=small` turns the old names off, and a missing one is offered with its import. Without the variable, everything stays as it was.
- **One table:** `crates/mosaic_check/src/library.rs` says which file belongs to which module. The modules that needed an import already (`std.binary`, `std.cli`, `std.compression`, `std.csv`, `std.hash`, `std.paths`, `std.tasks`) are in it like all others.

# The plan: a small prelude and a library in modules: the contract for builders

Planned against commit 58e5eddc5f. "Tried" means with the finished compiler of today, "read" means in the source only. Section 13 lists both.

## 0 The rules on one page

1. Without an import, a file knows the 59 names of the **prelude** (section 1) and nothing else of the library.
2. `std` itself exports nothing. Every other name has exactly one home, a **public module**: `import std.ui.{Button}`. `import std.json` as a whole works as for every module, then `json.encode(x)`. There is no `*`.
3. A path that begins with `std` always means the library. No file in a folder of modules, no folder and no dependency can be called `std`.
4. 13 services and the context `locale` are found only behind `consume`, `needs`, `provide`, `with` and `service X for`. This list is closed: a service that comes later is imported from its module, as `toasts` is.
5. What the program itself declares or imports wins over everything of the library, also over groups of tokens and over `dark`, `reduced_motion`, `can_hover`, `direction`, `window`.
6. A template comes with its component. Members, `extend`s and names behind a dot need no import.
7. A theme without a parent extends `Plain`, which has 9 tokens. The library's look is `Base` in `std.ui`. A file knows the tokens of the themes that it knows.
8. Nobody looks modules up: `mosaic fix`, the editor and every message write the import.
9. A module that is only planned isn't created, not even empty.

## 1 The prelude: 59 names

| Names | Why |
|---|---|
| `bool` `char` `string` `int` `int8` `int16` `int64` `uint8` `uint16` `uint32` `uint64` `float` `float32` `void` `never` | Types of the language. They stay reserved |
| `px` `fr` `deg` `Color` `Duration` `Ratio` `ByteSize` | Types of literals: `4px`, `1fr`, `90deg`, `#fff`, `2s`, `50%`, `5MB` |
| `List` `Map` `Set` | Types of `[…]`, `[a: b]` and of what `for` goes through |
| `View` `TextPart` | The type of what a component shows, and of slots; the same for what stands in a `Text`. The checker itself knows both |
| `Equatable` `Hashable` `Codable` | Structural traits that the compiler gives by itself, needed in bounds |
| `Comparable` `Order` `Describable` | Behind `<`, `sorted()` and `"$x"`. Who writes `compare` must name `Order` |
| `Result` `Load` | Behind `try` and `?`; what `async computed` gives |
| `image` `asset` | The only way to a picture or file of the program, and what it gives |
| `min` `max` | 110 and 160 of the 596 example files |
| `run` `panic` `print` | A value from several statements, stopping, looking inside. No module would fit, and nobody should import something to look for a mistake |
| `Row` `Column` `Box` `Grid` `Flow` `Scroll` `Spacer` `Text` `Span` `TextInput` `Image` `Icon` `Layer` `Router` | Views without a look. Each target implements them, and nothing can be shown without them |
| `Border` `Font` `Transition` | What has to be written by name to use these views. Everything else of that kind has a form with a dot, such as `.soft(4px)` for a shadow |

Doubtful ones, decided: `Describable`, `ByteSize`, `asset` and `Spacer` were attacked and stay. The first two are behind a form of the language. `asset` is the only way to a picture. `Spacer` in `std.ui` would bring the tokens of a design into a bare file. An own type of the same name wins over all of them.

**For later additions:** a name joins the prelude only if the language itself knows it, if nearly every program needs it, if it is a view without a look, or if a view without a look can't be used without writing it. When in doubt it is imported. A test lists the 59, so each new one is a decision.

## 2 Where every other name lives

### 2.1 Behind words: 14

`clock` `random` `http` `storage` `files` `notifications` `share` `clipboard` `router` `window` `focus` `system` `log`, and the context `locale`.

### 2.2 The 26 modules that are made now, and `std.prelude`

| Module | One sentence (for `mosaic docs`, hover, completion) | Names |
|---|---|---|
| `std.ui` (100) | Components with a design, and the theme that they share | Avatar Badge Bar BarEdge Base BaseDark Breadcrumbs Button Calendar Callout Card card_pad CardButton Chart ChartKind Checkbox Code Combobox CommandPalette Countdown Danger DateField Density DetailLayout Dialog Disclosure Divider Donut Dot DropZone EmptyState ErrorNote Field Heading Hue IconButton in_row_group Keys Large Link ListBox ListRow Menu MenuButton MenuItem MenuLine NavItem nice_step NumberField Outline Page Pagination Photo PhotoViewer Popover Primary Progress Quiet RadioGroup Rating Redirect RowGroup RowList SearchField Section Segments Select SelectionBar Series Sheet SidebarLayout Skeleton Slider Small Sparkline Spinner SplitKeep SplitPane Stat Steppable Steps Strength Switch Table TableColumn Tabs TerminalTheme TextArea TextField TileList TimeField Timeline TimelineItem Toast Toasts toasts Tone Tooltip Tree TreeItem |
| `std.style` (45) | Values for arguments and themes | Align Anchor Axis Blend ColumnSpan Corners Cursor curve ease ease_in_out ease_out Extent Fit gradient IconData InputKind Insets Justify Label linear LineStyle Live Motion Motions oklch Overflow Paint palette Plain Repeat rgb Role Shadow ShadowLayer spring steps Sticky Stop TextAlign TextDirection TextSize TextWrap Theme Tracks Tristate |
| `std.drawing` (15) | Drawing by hand, and layouts of your own | Canvas Child Children ClipShape FillRule Limits LineCap LineJoin Path PathCommand Point Rect Size Sprite Stroke |
| `std.input` (18) | Keys, pointers, dragging, editing text | claim Command Direction Drag DragPhase DropItem EditedText History Key Modifiers NamedKey Pointer PointerButton PointerKind ScrollPosition Shortcut TextRange Wheel |
| `std.time` (6) | Days, times and moments | ago Date DateStyle Instant Time Weekday |
| `std.text` (2) | Searching in texts | match_score search |
| `std.num` (13) | More kinds of numbers | Add clamp Divide float2 float3 float4 Lanes Multiply NumberBase Quantity Random Subtract Summable |
| `std.binary` (9) | Bytes | Binary BinaryError ByteOrder Bytes decode encode encode_items Reader size |
| `std.files` (2) | Answers of the service `files` and of `storage` | FileError StorageProblem |
| `std.paths` (10) | Paths of files as texts | between clean ending folder inside is_from_top join name stem with_ending |
| `std.http` (5) | Requests and their answers | Body HttpError Method Request Response |
| `std.app` (4) | What the program itself can say and hear | Fidelity Optimize Problem ShareResult |
| `std.threads` (1) | Work beside the interface | in_background |
| `std.tasks` (3) | Waiting for several things, or not for too long | first until within |
| `std.regex` (4) | Patterns in texts | Regex RegexError RegexGroup RegexMatch |
| `std.json` (5) | JSON | decode encode Json JsonError Names |
| `std.csv` (4) | Tables as text | CsvError decode encode records |
| `std.url` (6) | Addresses | decode encode full slug Url UrlQuery |
| `std.hash` (6) | Numbers and fingerprints that stand for values and bytes | crc32 Hashed hmac_sha256 is_same sha1 sha256 |
| `std.compression` (4) | Packing and unpacking gzip, zlib and deflate | pack PackError PackFormat unpack |
| `std.locale` (5) | Languages and their ways to write | Listing Locale Measure TextLength Words |
| `std.test` (14) | Stand-ins and checks for tests | accessible Component fits Found no_dead_ends Shown TestClipboard TestClock TestLog TestNotifications TestRandom TestStorage TestView ViewFacts |
| `std.cli` (4) | Programs for the command line | cli Ink parse TestCli |
| `std.code` (4) | Programs as text in colors | CodeKind CodePart language_name parts |
| `std.markdown` (13) | Texts in Markdown | Block Document files Item Markdown notes parse Part parts Pictures Piece summary with_links |
| `std.icons` (1) | The list of all icons | icons |
| `std.prelude` (72) | The prelude and the services, for a file that has a name of its own in their place | the 59 of section 1 and the 14 of 2.1, only useful with `as` |

**Gone:** RegexPlan RegexPlain RegexScan RegexStep RegexPlace. They lose `export`, the field `plan` of `Regex` becomes `private`, and so `Regex` is no longer `Codable`.
**Renamed:** `markdown.File` becomes `Document`, because a file or folder of `files` will be `std.files.File` (`docs/design/cores.md` part 9), and one name shouldn't mean two types.
**New:** `Plain` (section 6). **Check:** the tests in `mosaic_check/src/library/tests.rs` say that everything that the library exports has exactly one home.

Until step 3, the files keep what programs of today can use: the five names above are still exported, `ui.markdown` still calls its struct `File`, and only `std.markdown` calls it `Document`.

### 2.3 Decisions about modules, one line each

- **`std.num`, not `std.math`:** "math" promises `sin`, `sqrt` and `pi`, but those are members (`x.sin()`, `float.pi`) and need no import. The module holds kinds of numbers and what is about numbers in general.
- **One module for numbers, not `std.int` and `std.float`:** `clamp` and `Summable` are for both.
- **`std.binary` now for one name:** files, requests, sockets, hashes and archives all use `Bytes`. In `std.files` it would have to move.
- **`std.text` now for two names:** `search` and `match_score` are about texts and not about the design, and `diff` will stand beside them.
- **`std.threads`, not `std.sync`:** "sync" reads like keeping data the same in two places. One module for work, threads, locks, channels and atomics; `in_background` never moves.
- **`std.icons`, not `std.icons.all`:** every other module is one word.
- **`std.style`, `std.drawing`, `std.input` stay apart:** joining them would save 53 of 593 import lines in `examples/`, and one module would mix 75 names of three subjects.
- **`Point`, `Size`, `Rect` in `std.drawing`:** in the prelude they would save 36 import lines, but only 4 files would do without any import.
- **`TestClock` and the others are imported:** a second place where names appear by themselves costs more than 33 lines.
- **`std.prelude`:** the only way to write "the library's `Row`" in a file with an own `Row`, without giving a name two homes.

### 2.4 Modules that are only planned

They aren't created. The table is there so that nothing of today stands in their way.

| Later | What will be in it | What of today is near, and stays where it is |
|---|---|---|
| `std.collections` | Deque, Heap, SortedMap | `List`, `Map`, `Set` stay in the prelude. `Summable` is in `std.num` |
| `std.crypto` | Random bytes that nobody can guess, keys | `sha256`, `hmac_sha256` and `is_same` are in `std.hash`. `Random` (repeatable) stays in `std.num`; the service `random` stays behind words |
| `std.process` | Other programs | No type `Command`, which is `std.input`'s: call it `Process`. Arguments are in `std.cli` |
| `std.net` | Sockets: `Socket`, `Connection`, their service | `cores.md` part 11 says where it reads "in the prelude": it becomes an import |
| `std.os` | System calls. The one module with parts, one for each system: `std.os.linux` | – |
| `std.raw` | Memory by hand | `raw` as a word in front of a value stays (tried: it can be part of a path) |
| `std.audio` | Sound from samples | – |

**Later into modules of today:** `File` into `std.files`; `Transfer` into `std.http`; comparing texts into `std.text`; big and decimal numbers and matrices into `std.num`; threads, locks, channels, `Atomic`, `Ring` and `Latest` into `std.threads`.

**Rule, with a test:** the name of a type belongs to at most one public module. Functions in lower case may repeat (`encode`, `parts`). So a list for graphs can't be called `Table`, which is `std.ui`'s.

All module names above, made and planned, work today as part of a path and as the name of an imported module (tried with 35 files).

## 3 Imports

### 3.1 How a path is found

1. First part `std`: the public module `std.x`. Nothing of the program is asked.
2. Otherwise a module or folder of that name in the package, unless it is the file itself.
3. Otherwise a dependency.
4. Otherwise an error.

### 3.2 Messages

Titles in the first column, `code` in front. "Certain" fixes are written by `mosaic fix`; "likely" ones are shown. New texts are marked with *.

| Written | Message | Fix |
|---|---|---|
| `Button` without an import | `name.unknown`: there is no name `Button` here. Note: the module `std.ui` exports it | certain: import it from `std.ui` |
| `Date` in the place of a type | `name.unknown`: there is no type `Date` here. Note: the module `std.time` exports it | certain |
| `parts(…)`: two modules | Note: the modules `std.code` and `std.markdown` export something with this name | likely, one for each module |
| `Field` where the package and the library have one that fits | Note: the module `books` of this package exports it, and so does `std.ui` * | likely, the package's first, each as an edit of its own |
| `JsonError` in a file with `import std.json` | `name.unknown` as above | certain: write `json.JsonError` * |
| `json.encode(x)` without the import | `name.unknown`: there is no name `json` here | certain: `import std.json` |
| `import ui.{Button, Row}`, no own `ui` | `import.unknown_module`: there is no module `ui`. Note: `Button` is in `std.ui`, `Row` is known without an import * | certain: `import std.ui.{Button}` |
| `import markdown`, `import code.{parts}`, `import json`, `import url`, `import std.icons.all.{icons}` | `import.unknown_module`: there is no module `markdown`. Note: the one of the library is `std.markdown` * | certain |
| `import std.markdown.{File}` | `import.unknown_item`: the module `std.markdown` has no item `File`. Note: it is called `Document` now * | certain, also where the name is used: `{Document as File}` |
| `import std.{Button}` | `import.unknown_item`: `std` has no names of its own. Note: `Button` is in `std.ui` * | certain, one line for each module |
| `import std` | `import.unknown_module`: `std` is all of the standard library, and has no names of its own. Note: its modules are `std.app`, … * | none |
| `import std.math.{clamp}`, `import std.math` | `import.unknown_module`: the standard library has no module `math`. Note: `clamp` is in `std.num`; without names the modules are listed * | certain with known names; likely for a module with another word (table below) |
| `import std.ui.{Point}` | `import.unknown_item`: the module `std.ui` has no item `Point`. Note: it is in `std.drawing` * | certain |
| `import std.ui.{Row}` | `import.unknown_item`: the module `std.ui` has no item `Row`. Note: `Row` is known without an import * | certain: remove it. With `as`: `import std.prelude.{Row as …}` |
| `import std.prelude.{Row}` without `as` | `import.unused`: `Row` is known without an import * | certain: remove it |
| `import std.http.{http}` | `import.unknown_item`: the module `std.http` has no item `http`. Note: it is a service, found behind `consume` and `needs` * | certain: remove it |
| `import std.ui.*` | `syntax.import`: an import names what it takes * | certain: remove the line. The next round writes the names |
| `import std.http: get_json`, `use std::ui::Button`, `from std.ui import Button`, `import { Button } from "std/ui"` | `syntax.import` as today | certain, since the path begins with `std`: `import std.http.{get_json}` and so on. Today the first gives `import std.http. get_json` (tried) |
| `import { Button } from "react"` and the other frameworks | `syntax.import`: this is a library of JavaScript. Note: a component of the standard library needs `import std.ui.{…}`, and a plain view such as `Row` nothing * | certain: remove it. The next round writes the names |
| A folder `std`, or a file `std.mos` beside others | `module.name`: `std` is the name of the standard library * | rename it, such as `basics` |
| A dependency called `std` | `package.file`: a dependency can't be called `std`, which is the standard library * | give it another name |

A single file `std.mos` that is a program by itself stays right, since nothing can import it.

**Other words for modules** (likely fix): math, numbers, int, float → num; sync, thread, concurrency, atomic → threads; task, async → tasks; fs, file, io → files; path → paths; date, datetime → time; bytes, buffer → binary; gzip, zlib → compression; crypto → hash; args → cli; string, strings → text; regexp, re → regex; net.http, fetch → http; canvas, graphics, geometry → drawing; components, widgets, controls → ui; theme, css, color → style; events, keyboard → input; testing → test; intl, i18n → locale; icon → icons; uri → url. A word whose module exists later leaves the table.

**Notes that become wrong and go:** "only … of the standard library are imported; everything else is known without an import", and "views and everything else in the prelude need no import".

### 3.3 Which names are offered

A name can have several homes: files of the package, dependencies, the library. Before anything is said, candidates that can't stand there are dropped (today the package's own is offered, and that is wrong in 11 of 11 real cases: `Stroke`, `Insets`, `Button`, `Sheet`, `Field` in the examples):

| Place | What fits |
|---|---|
| a type | struct, enum, `type`; a trait only as a bound |
| a view in a block or slot | component, `draw`, `layout` |
| a call in an expression | function, struct |
| a value | constant, function, imported service |
| in front of `.` | enum, struct, `type`, module |
| behind `use` | template, gesture |
| behind `theme:`, `theme =` and `theme A:` | theme |
| behind `consume`, `needs`, `provide`, `with`, `service X for` | service, context |

Then those go that don't have a label of the call: `Stroke(width: 2px, color: …)` isn't the own `Stroke(key: …)`. Missing arguments aren't asked. **One left: certain. Several: likely, in the order package, dependency, library, each as its own edit.** Nothing fits: all are named, without a fix.

### 3.4 Where the line goes

One function `import_place(text)` in `mosaic_check`, used by the checker and by the editor (today both have the same mistake twice):

1. An `import` of the same module with braces: join it. A whole import of the module: a line of its own is added only if the name can't be written as `module.name`.
2. Otherwise below the last import.
3. Otherwise below the head of the file: empty lines, `//`, `/* … */` and `//!` at the top, if an empty line or `//!` ends them. A comment that touches the first item belongs to the item, and `///` always does.

`mosaic fmt` sorts and breaks lines, as today (tried).

### 3.5 Unused

An import is unused if removing it changes nothing. So `import std.ui.{Primary}` is unused if only `Button(use Primary)` needs it: "`Primary` comes with `Button`". `Base`: see 6.3.

## 4 Looking a name up

For a name `a` that doesn't stand behind a dot, the first place that has it decides:

1. Local names: `let`, `var`, `for`, patterns, parameters
2. The reserved types: the first row of section 1, and `px`, `fr`, `deg`
3. Parameters of types, of templates and of the theme's functions
4. Members of the component or service, and what it consumes
5. Members of the type in an `extend`
6. Names of the module: its items and imports
7. Facts, in components: `dark`, `reduced_motion`, `can_hover`, `direction`, `window`
8. Groups of tokens that the file knows
9. The prelude
10. The services of 2.1: only in a `test`, an `explore` and the `app`

**For `a.b`:** the nearest `a` that has a member `b`. If none has it, the token `a.b`. If there is none either, the message is about the nearest `a`. This one rule replaces today's two. It mends `property color: Palette` with a field `text`, where `color.text` silently means the token today (tried), `const space = 3` beside `pad: space.md`, and `import std.http` beside `consume http`.

- `image`, `float2`, `float3`, `float4` stop being reserved. In the place of a type, a name that isn't a type is skipped, so `property image: image` and then `Image(image)` works (today the second is an error, tried).
- **Services.** Behind `consume`, `needs`, `provide`, `with` and `service X for`: what the module declares or imports, if it is a service or context; other things with this name don't count; then 2.1. Place 10 is an addition to what the owner decided: tests and `app` have nothing to declare a service with, and programs write `storage.set(…)` there today (tried).
- **`context.not_consumed`** only if `.` and a member of this service follow: `http.get(…)`. `log(2.0)` and `random()` are `name.unknown`, with similar own names first and the note: `log` is a service of the library, and is used as `log.info(…)` after `consume log`. Today both get the certain fix to consume (tried).
- **Files of the library itself** end in a map with everything instead of the prelude, so no file of `std/` writes an import.
- **Two types with one name in a message** both say where they are from: this is the `Order` of `shop`, and the `Order` of the library is expected.

## 5 Templates

`use N` on a component C, `template X for C { use N }`, `set` in a theme's `template N for C`, and completion behind `use` all ask the same. The first of these decides:

1. `N` for C, declared or imported in this module
2. `N` for C, exported by the module where C is declared; for the library that is its public module
3. `N` for `View`, declared or imported in this module
4. `N` for `View`, exported by the module of C
5. A gesture `N`, as today
6. `template.unknown`. If the library has `N` for another component: `Primary` is a template for `Button`, and this is a `Box`

Rule 2 and 4 hold for every package: after `import kit`, `kit.Button(use Primary)` finds `Primary` of `kit`. "For C" goes before "for `View`" over both places, so that an own `Small for View` doesn't hide the library's `Small for Button`. If a `Primary` is used and `Button` isn't imported, the message about `Button` is the only one.

`use Outline` on a plain `Box` needs `import std.ui.{Outline}`.

## 6 The look of a bare project

Both plans disagreed. **Decided: split now.** The owner's sentence says "components/designs", and after the release `theme X {` can't change what it extends without changing everybody's pictures. It costs 0 bytes in pages and programs (tried with a changed library: the same web build for 9 programs, byte for byte).

### 6.1 `Plain`, in `std/core/style.mos`, exported by `std.style`

```mosaic
/// What every program has: a ground, a text, a ring, light and dark. Every theme without a parent extends it.
export theme Plain {
  look { dark: bool = false }
  color {
    /// The background of a window.
    surface: Color = if look.dark { #0f1216 } else { #fdfdff }
    /// Text that says no color of its own.
    text: Color = if look.dark { #eceff3 } else { #151a20 }
    /// The ring around what has the keyboard.
    focus: Color = if look.dark { #6ca4ff } else { #2d74e8 }
  }
  font { body: Font = Font("system", size: 16px, line: 24px) }
  motion {
    settle: Motion = spring(stiffness: 420.0, damping: 38.0)
    enter: Motion = ease_out(220ms)
    exit: Motion = ease_out(140ms)
  }
}
```

These are the numbers of today, so the first `Button` never changes the page around it. A test keeps them equal to those of `Base`, light and dark. The engines ask for exactly these 8 by name.

### 6.2 `Base`, in `std/ui/theme.mos`, exported by `std.ui`

`export theme Base: Plain { … }`: everything as today, except that `look.dark`, `look.high_contrast` and the three motions move to `Plain`, and `surface`, `text`, `focus` and `font.body` lose their type, because `Plain` declares them. `BaseDark` and `TerminalTheme` extend `Base` as today. The comment at the top of the file gets `theme Orchard: Base`.

### 6.3 Which tokens a file knows

1. Those of `Plain`: always.
2. Those of its package's own themes, with all that these extend: in every file of the package, without an import, as today. So one `theme Mine: Base` gives them to the whole package.
3. Those that themes of its dependencies declare themselves. Not those of `Base`, even if a theme there extends it.
4. Those of `Base`: if the file imports anything from `std.ui`. They come along like templates. A file that only wants the tokens writes `import std.ui.{Base}`.

An import in one file never changes another. `Base` counts as used if a token of `Base` is used that the file knows only through this import. When the last used name of `std.ui` goes but its tokens are used, `import.unused` says: `Button` isn't used, but tokens of `std.ui` are. Its certain fix writes `Base` in place of the name.

### 6.4 Themes without `Base`

- `theme A { … }` extends `Plain`.
- `accent: Color = …`, **with** a type, declares an own token. It never meets one that the file can't see. Where a file sees both, the package's own comes first.
- `accent = …`, **without** a type, gives a value to a token that the theme's chain or the file knows. So `import std.ui.{Button}` and `accent = #a00000` makes the library's buttons red.
- Tokens of the group `look` of `Base`, and its functions (`neutral`, `tone`, `soft` …), work only in themes that extend `Base`. Outside they would only half work: buttons turn green and the ground doesn't (tried).
- A component of the library under such a theme finds a token that the theme doesn't give in `Base`, worked out with the theme's `look.dark`, `surface` and `text` (as chapter 10 of the specification says already; tried with five components, light and dark).

**Usual themes.** A program without a theme has `Plain`. In a terminal it has `TerminalTheme`, as today, found by its module and not by its name.

### 6.5 Lint and contrast

- `style.literal` speaks only where the file knows a token for this property beyond the 8 of `Plain`, and names only tokens that the file knows. In a package that has own themes, none of which extends `Base`, it never names tokens of `Base`: one `DateField` doesn't start lectures in a package with a design of its own.
- `theme.contrast` stays an error for pairs whose tokens both come from the theme and what it extends. For `Plain` that is `text` and `focus` on `surface`.
- New warning `theme.contrast_used`: a component of the library that the program shows asks for a color that the theme doesn't give, and it can't be read well on the theme's own ground. Example: `EmptyState` uses `color.text_muted`, which has 3.5 to 1 on `color.surface` of `Ink`, and needs 4.5. It names the two ways out: give `text_muted` a value, or extend `Base`. A warning, since the checker can't know that the two lie on each other.
- The message for light text without `look { dark = true }` gets the note: say `look { dark = true }`.

### 6.6 Messages

| Written | Message | Fix |
|---|---|---|
| `pad: space.lg` in a bare file | `token.unknown`: there is no token `space.lg` here. Note: it is a token of `Base`, and the module `std.ui` exports it | certain: import `Base` from `std.ui` |
| `theme A { look { hue = 140.0 } }` | `token.unknown`: `look.hue` is a token of `Base`, and `A` doesn't extend it | certain: `theme A: Base`, with the import |
| `theme A { color { accent = … } }`, and the file doesn't know it | `token.unknown`: `Plain` has no token `color.accent`. Note: it is one of `Base`. `accent: Color = …` would declare one of your own | certain: `theme A: Base`, with the import |
| `theme A { color { tost = … } }` | `token.unknown`: no theme that `A` extends has a token `color.tost` | a similar one, or write its type. Passes silently today (tried) |
| `neutral(…)`, `soft(…)` in such a theme | `name.unknown`: `neutral` is a function of the theme `Base`, and `A` doesn't extend it | certain: the same. Today only "there is no name `neutral` here" (tried) |

### 6.7 Built now, and what waits

| Now | Waits for `docs/design/themes.md` |
|---|---|
| `Plain`, `Base: Plain`, who extends what, which tokens a file knows, lint, contrast, messages | Sheets of themes (they end at `Plain` instead of `Base`) |
| The usual themes and the library's services marked in the program (7.2) | `Dark` and `Light` (they say only `look.dark`, extend `Plain`, `std.style`), `Painted` (`std.ui`), and `BaseDark` going away |
| Own tokens never meet unseen ones (7.6) | Tokens of all packages apart from each other (step 6 there) |
| | `when high_contrast` in themes; `Plain` needs a small one |

**What a bare project shows** (tried in Chromium): text at 17.2 to 1 in light and 16.3 to 1 in dark, 16 px on 24 px in the system's font, a blue ring of 2 px at 4.3 and 7.5 to 1. A `TextInput` has no border until it has the keyboard, and a `Box(role: .button)` is only its text. The guide says so.

## 7 How the compiler does it

### 7.1 The table: `mosaic_check/src/library.rs`

`IMPORTED`, `Reach`, `reach()`, `imported()` go at the end. New:

```rust
pub const PRELUDE: [&str; 58];
pub const BEHIND_WORDS: [&str; 14];
pub struct Public { pub name: &'static str, pub about: &'static str, files: &'static [&'static str], main: &'static str }
pub const MODULES: [Public; 21];
const ELSEWHERE: [(&str, &str); 25];            // name → module, where it isn't the one of its file
const MOVED: [(&str, &str, &str, &str); 2];      // old path, old name, new path, new name; stays for later moves
const OTHER_WORDS: [(&str, &str); _];            // section 3.2
pub enum Home { Prelude, Behind, Module(&'static str) }
pub fn homes(name: &str) -> Vec<Home>;
pub fn imports_for(code: &str) -> String;
```

| Module | Files | Main file, for go to definition |
|---|---|---|
| ui | ui.basics buttons charts dates fields lists navigation overlays panes pickers theme (ui.views has only prelude names) | ui.basics |
| style, drawing, time | core.style, core.drawing, core.dates | the same |
| input | core.input commands editing | core.input |
| num | core.numbers math random simd vectors collections | core.numbers |
| regex, json, url, locale | the file of that name in core | the same |
| test | core.test, ui.specs | core.test |
| code, icons | ui.code, icons.all | the same |
| markdown | ui.markdown; `ui.markdown_*` stays inside | ui.markdown |
| text, binary, files, http, app, threads | none, only `ELSEWHERE` | ui.pickers, core.bytes, core.services, core.services, core.types, core.types |

`ELSEWHERE`, by file:
- core.types: Point Size Rect → drawing; Direction → input; TextDirection → style; Bytes → binary; clamp → num; Fidelity Optimize → app; in_background → threads
- core.style: FillRule → drawing
- core.services: Instant → time; HttpError Method Request Response → http; FileError StorageProblem → files; ShareResult Problem → app
- ui.pickers: search match_score → text
- made by the checker: Component ViewFacts → test; Words → locale

No declaration moves between files of `std/` in this change: identifiers, the order of generated code and golden files depend on it.

`imports_for(code)` gives the import lines for a piece of code, found with the lexer: names with one home in a module, not behind `.`, not in front of `:`, not declared in the code. For wrappers of fragments in tests, documentation and random programs. It writes real lines; the checker has no hidden mode.

**Tests in the file:** every export of a public file has exactly one home; the 58 and the 14 are what sections 1 and 2.1 say; no type has two modules; no prelude name is a group of tokens, a fact or a service; every module name works as a path; every name that needs an import, used alone, gets its fix and is right after it.

### 7.2 Marks in the program: `mosaic_ir`

- `Program.usual: Usual { light, dark, terminal, terminal_dark }`, four `ThemeId`s written by the checker. Nothing searches themes by the names `Base`, `BaseDark`, `TerminalTheme`, `TerminalThemeDark` any more. The dark one is made from `Plain` as for an `app` that says only `theme` (its form with `look.dark`), and not from `BaseDark`. That the page of a bare program stays the same byte for byte has to be tested here first.
- `Service.is_library: bool`, and `Program::library_service("router")`. Today an own `service router` with `push` takes over all links (tried).

| Reads names today | Files |
|---|---|
| Themes | mosaic_ir `stacks.rs`; mosaic_js `css/theme.rs`, `code/view/facts.rs`; mosaic_c `views/app.rs`, `whole/mod.rs`; mosaic_prove `exec/cells.rs`; mosaic_tools `stage/script.rs`; mosaic_lsp `theme.rs`; mosaic_check `apps/{start,app}.rs`, `themes/{app,mod,contrast,literals}.rs`, `body/test.rs`, `tokens.rs` |
| Services | mosaic_js `code/view/special.rs`, `code/mod.rs`; mosaic_interp `runtime/{drive,tests}.rs`; mosaic_c `services.rs`, `testing.rs`; mosaic_prove `states/{world,plan}.rs`; mosaic_tools `stage/script.rs` |

### 7.3 Public modules: `collect.rs`, `checker.rs`, `imports.rs`, `project.rs`, `decl.rs`

- **No made-up modules or files.** `Def::Public(PublicId)` points into a table of public modules: name, sentence, main file, names → `Entry`. `Def::Module` is matched in only 17 places; each gets a second arm. About 45 files ask whether a module is of the library or go through all modules, and need nothing.
- `fill_prelude` makes three maps: `library` (everything, today's prelude, with its check for duplicates), `prelude` (the 58), `services` (the 14).
- `find_module` follows 3.1. `import_item`, `not_exported`, `bind_import`, `unused_imports` and `unknown_module` follow 3.2 and 3.5.
- `import_path(file, from)` becomes `import_path(name, file, from)` for names of the library. It is asked in mosaic_tools `stage/script.rs`, mosaic_lsp `preview.rs`, `completion/{imports,values}.rs`, and `tests/look.rs`. `written_path` in `decl.rs` gives `std.ui`, not `std.ui.buttons`.
- Paths in the finished program stay (`buttons.Button`), so generated code doesn't change.
- `is_reserved` and `RESERVED` lose `image`, `float2`, `float3`, `float4`.

### 7.4 Who reads the prelude: 19 places in 16 files

| Place | From now on |
|---|---|
| `types.rs:506 lookup` | own names, then `prelude`; for files of the library `library` |
| `themes/mod.rs:126,326`, `tokens.rs:161`, `body/view/render.rs:441`, `apps/router.rs:65` | new `library_item(name)` over `library`: never what the program declares |
| `tokens.rs:175` (a parent that is written) | `lookup` |
| `lang.rs:72 well_known`, `unknown_member.rs:275` | `library` |
| `body/hidden.rs:78`, `body/expr.rs:72`, `body/meant.rs:702`, `misfits.rs:172`, `language/mark.rs:227` | `lookup`; `misfits::can_be_written` also gives the edits for the imports |
| `body/test.rs:383` | own names, then `services` |
| `imports.rs:99` | goes with the words `json` and `url`. The same words stand by hand in `unknown_member.rs:148`, `suggest/values.rs:235`, `syms.rs:27` and the editor's `completion/imports.rs` |
| `names.rs:205` (similar names) | own names and prelude, then `library`; a hit there also writes the import |
| `names.rs:290 reach` | `prelude`, otherwise the edit with the import |
| `look.rs:331 module_choices` | prelude as known, everything else as `Importable(module)` |

`functions.rs:182 needs()` and the other users of `Wanted::Need` (`body/test.rs:289,345`, `body/view/provide.rs:21`, `comps/services.rs:121`, `apps/app.rs:336`, `exports.rs:158`) use one new function `need(module, name)`, as section 4 says.

### 7.5 Lookup and templates

- `body/names.rs find()` in the order of section 4. `body/members.rs module_or_group`: the one rule for `a.b`. Before joining it with the rule for members, run `golden` once with a counter that prints every place where old and new differ. `Color`, `Font`, `Shadow` and `Motion` have no member with the name of a token in the group of their kind (read), so nothing should differ except what is meant to.
- `body/unknown.rs not_consumed`: section 4.
- `templates.rs`: `templates.library` goes; `used`, `templates_called` and `unknown_template` follow section 5.
- `themes/check.rs`, `comps/rules/missing.rs`, `suggest/{views,values,types,testing,looks}.rs` (55 texts) and `STAND_INS` in `body/test.rs`: every fix that writes a name of the library also writes its import, through `reach`. A test goes over all tables: apply, check again, no `name.unknown`.

### 7.6 Tokens: `tokens.rs`, `themes/`

- `knows_group` and `origin_of_group(module, name)` become `known_token(file, group, name) -> Option<TokenId>` and `known_groups(file)`. About 20 callers.
- **Which token is meant, small form now:** a typed token in a theme that doesn't extend `Base` gets a `TokenId` of its own if `Base` has the name too. The library's keeps `space.md` in the program, and the package's is called `kit/space.md`. Names there must be unique (`validate/decls.rs`), the page's script turns other characters into `_`, and the style sheet and C count tokens (read). The prover's fixes skip such names. Between two packages it stays as today, until step 6 of `themes.md`.
- `themes/literals.rs` and `themes/contrast.rs`: 6.5.

### 7.7 Tools

| Where | What |
|---|---|
| mosaic_lsp `completion/{imports,values,words,place,entry}.rs` | Behind `import std.`: the modules with their sentences; in the braces the names that aren't taken. In code: known names first, then those of the package, then the library's with `std.ui` at the side and the import as a second edit. Behind `consume` and `needs` the services. A new file offers exactly the 58 |
| mosaic_lsp `actions.rs`, `hover.rs`, `definition.rs`, `theme.rs`, `facts.rs` | Action "Add all missing imports". Hover says where a name is from: "from `std.ui`", for a template "from `std.ui`, through `Button`", for a token "of `Base` in `std.ui`" |
| mosaic_tools `docs/`, `outline.rs` | A page begins with its import line, or "known without an import", or "a service: `consume clock`". `mosaic docs std` lists modules, `mosaic docs std.ui` one of them. `docs tokens` says which theme has each |
| mosaic_tools `fix.rs` | All imports of a file in one round. An edit that it has to drop is said: "1 fix was left out, because the file couldn't be read after it", with the place. Files of dependencies with a `path` are repaired too |
| mosaic_tools `diff/answer.rs` | If the old or new version has errors, it says "nothing was compared", with the errors, and never "nothing behaves differently" |
| mosaic_tools `new.rs`, `templates/` | Section 9.4 |
| mosaic_mcp, mosaic_play, mosaic_preview, mosaic_live | Texts and samples only |
| mosaic_bind | `write.rs` writes `import std.binary.{Bytes}` where it writes `Bytes`; the list of taken names in `names.rs` shrinks to the prelude and what is written |
| mosaic_fuzz | Makers end with `imports_for` |
| tree-sitter, TextMate, highlight.js, Prism | They have no lists of names of the library (read), so nothing changes |

## 8 The way there: both forms for a while

- An environment variable, `MOSAIC_PRELUDE=small`, read once in `library.rs`. It exists only on the branch. Without it the compiler takes both forms: everything is known as today, `import std.…` works beside it, and themes without a parent extend `Base`. With it, all rules above hold. One binary for both, so nobody builds twice on four cores.
- What holds in both from the start: own names win, the lookup of `a.b`, free `image` and `float2` to `float4`, the marks of 7.2, the right place of imports.
- `tools/imports.py`, only on the branch. It asks the strict compiler (`mosaic check --json` has the edits with their places, tried), applies only edits that write `import std.` or `: Base`, and repeats until none is left. A mistake on purpose stays. It reads `.mos`, programs in Rust strings, golden cases and Markdown. With `--last-line` it writes the import on the last line of a program: that is allowed (tried), no expected line number moves, and a diff shows only added lines.

## 9 Moving everything

### 9.1 Tests in Rust

**No hidden prelude for tests:** a program in a test writes its imports.

| Kind | How |
|---|---|
| Golden cases of the checker, `cases/*.txt`, `lowered.txt` | Script with `--last-line`, in the right part of cases with `// file:` |
| Whole programs in Rust strings | Script, on top; `--last-line` where the test names positions; `{{ }}` in strings for `format!` |
| About 308 fragments in strings | The wrapper of the test calls `imports_for` |
| `.mos` under `crates/` | `mosaic fix`, then `mosaic fmt` |
| Rules of `mosaic_fuzz` | The wrapper that makes a program of a rule |
| Golden results of js, c, prove | `UPDATE=1` in a commit of its own; a script shows that only digits changed |
| Messages that really change | By hand, in the commit that changes the message, each one read |

### 9.2 Examples, site, playground, bench, spec model

`mosaic fix`, then `mosaic fmt`, package by package. A trial for the design system alone let `mosaic fix` write 720 of 723 names. By hand: whatever 3.3 leaves as "likely" (expected: none of the 11 cases). Themes: every theme without a parent that says a token beyond the 8 or calls a function of `Base` gets `: Base`. In examples, site, playground and skills that is all but `Night` in `ports/orca`.

`examples/hello.mos` becomes `Text("Hello, world")` without a font, so that the smallest program needs nothing. Its picture on the site changes, on purpose.

### 9.3 Texts

- Script for `docs/guide`, `skills`, `site/tutorials`, `site/pages`, `docs/design`, `README.md`, `crates/mosaic_tools/src/docs/language.md`, `examples/ports/*/README.md`. `docs/work` holds notes about the past and stays.
- `skills/check.py`: a block that shows the inside of a component can't have an import. The script runs the fix on the wrapped block, demands that only `import std.` lines were added, and checks the result. Whole programs write theirs. The same helper for `docs/guide/check.py`, if a block needs it.
- Copies under `editors/agents` and `editors/vscode/agents`: `editors/agents/make.py`.
- `editors/vscode/snippets.json` can't add imports. The snippet with `Skeleton` and `ErrorNote` moves into the completion of the language server.
- Playground: a program from an old link that doesn't check, but does after its certain fixes, gets the line "This program was written for an older Mosaic" with a button that makes them.

### 9.4 What `mosaic new` writes

- `app`: `import std.ui.{Button, IconButton, Page}` on top. It stays the default: nobody should begin with an ugly program.
- `terminal`: the first line uses `Heading("…")` instead of `Text(…, font: font.heading)`, with `import std.ui.{Heading}` (tried: no problems, its test passes).
- `site`: what the fix writes.
- `library`: without a design, since whoever uses it has their own: `Row(gap: 8px)`, `font: font.body.numeric`, and `opacity: 60%` for the old price (tried).
- New `bare`: one file, no import (tried: no errors, its test passes):

```mosaic
//! A counter from plain views, with nothing imported.

app __Name__ {
  title = "__title__"
  window Main(width: 480px, height: 560px) { App() }
}

export component App {
  state count = 0

  Column(pad: 24px, gap: 12px, align: .start) {
    Text("Pressed $count times")
    Box(
      role: .button,
      pad: 8px,
      border: Border(color.text, 1px),
      radius: 6px,
      when hovered { set opacity = 70% },
      on click => count += 1,
    ) { "Press" }
  }
}

test "counts" {
  let view = render App()
  view.find(.button, "Press").click()
  expect view.text.contains("Pressed 1 times")
}
```

## 10 The work, in order

All on one branch, and main gets it as one change (decision J), before the first release. Only step 0 may land on main earlier, because each part of it mends something by itself. Commits are by Jay alone, without trailers.

### Step 0: three small repairs, at the same time

| Part | Files | Test |
|---|---|---|
| 0a The place of an import | new `mosaic_check/src/import_place.rs`; `names.rs` (`add_line`), mosaic_lsp `completion/imports.rs`, mosaic_tools `fix.rs` and `fix/` | A licence above `//!`, above an item, `/* */`, a script line, an empty file; `mosaic fix` on `ports/jetsnack` mends what `check` promises (today 22 promised, 0 made) |
| 0b Marks (7.2) | `mosaic_ir/src/{lib,stacks}.rs` and the files in the table of 7.2 | Own `service router` with `push`, own `service clock`, own `theme Base` in each target; all golden files unchanged |
| 0c `mosaic diff` | mosaic_tools `diff/`, `mosaic_cli/tests/program/diff.rs` | An old version with an error |

### Step 1: both forms work. One person, nobody else in `mosaic_check`

Files: `library.rs`, `collect.rs`, `checker.rs`, `imports.rs`, `names.rs`, `types.rs`, `project.rs`, `decl.rs`, `lib.rs`, the 17 arms for `Def::Public`, `codes/` (entry for `theme.contrast_used`), `tools/imports.py`; `std/core/regex.mos` (private plan), `std/ui/markdown.mos` (`Document`), `std/core/style.mos` and `std/ui/theme.mos` (`Plain`, `Base: Plain`).

Order inside: the table with its tests; `Def::Public` and `import std.x`; candidates by place and labels (3.3); the three maps behind the variable; the script.

*Done when:* without the variable all tests are green and generated code is the same byte for byte; with it, `mosaic check` on the 40 programs of `examples/` reports only names with a fix, and in the 11 cases of 3.3 the certain one is the library's.

### Step 2: at the same time, no two in one file

Everybody keeps the tests green without the variable, and uses `MOSAIC_PRELUDE=small` to see what is left.

| Part | Files that it may touch | How it is tested |
|---|---|---|
| A Names and services | `mosaic_check/src/`: `body/` without `body/{bare_tokens,css}.rs` and `body/view/{style,sheet,template,literal}.rs`; `functions.rs`, `look.rs`, `misfits.rs`, `unknown_member.rs`, `lang.rs`, `syms.rs`, `exports.rs`, `language/`, `comps/`, `apps/` | New cases `cases/own_names.txt` (one for each word of rule 5, for `image`, for `a.b`), `cases/services.txt`; the counter of 7.5 |
| B Look | `mosaic_check/src/`: `templates.rs`, `tokens.rs`, `themes/`, the six files that A leaves out | New cases `cases/bare.txt`, `cases/template_home.txt`; the list in section 11 |
| C Words of others | `mosaic_check/src/{suggest,codes}/`, `mosaic_syntax/` | Every fix of every table, applied, gives no unknown name; the table of 3.2 as cases in `certain.txt` |
| D Editor | `mosaic_lsp/`, `editors/vscode/snippets.json` | 59 names in an empty file; a completion with an import gives a right file; go to definition of `std.ui` and of a name in an import |
| E Command line | `mosaic_tools/` without `src/docs/language.md`, `mosaic_cli/`, `mosaic_mcp/`, `mosaic_play/`, `mosaic_preview/`, `mosaic_live/` | `mosaic new` with each template: check, test and build without a warning; `mosaic docs Button`, `docs std`, `docs std.num` |
| F Makers | `mosaic_bind/`, `mosaic_fuzz/` | Their own tests, one short run of random programs |
| G Tests of the checker | `mosaic_check/tests/` (existing files), tests in files of `mosaic_check/src` that A, B and C don't have | `golden`, `lowered`, `certain`, with and without the variable |
| H Tests of the targets | `mosaic_interp/`, `mosaic_js/`, `mosaic_c/`, `mosaic_gpu/`, `mosaic_shader/`, `mosaic_prove/`, `mosaic_ir/`, `mosaic_3d/`, `mosaic_compute/`, and all crates that no other part has | Their tests, with and without the variable |
| I Programs | `examples/`, `bench/`, `spec/model/`, blocks in comments of `std/` | `mosaic check`, `mosaic test`, pictures against the old ones (section 11) |
| J Site | `site/` without `site/{pages,tutorials}`, `playground/` | The site builds; playground tests; an old link |
| K Texts | `docs/`, `skills/`, `site/{pages,tutorials}`, `README.md`, `crates/mosaic_tools/src/docs/language.md`, then `make.py` | Both `check.py` |
| L Specification | `spec/src/` | It builds; its blocks check |

G to L need only step 1, so they can begin first. A and B meet in `body/names.rs find()` (A's): B offers `known_groups` and `known_token` with today's answers on the first day, so A doesn't wait. New case files belong to who writes them. With fewer people: A, C and F in one row, B, D and E in another, G to L in a third.

*Done when:* the own files are green both ways, or a list says what waits for whom.

### Step 3: the switch. One person

The strict way becomes the only one. Out go the old forms, `Reach`, `templates.library`, the variable and `tools/imports.py`. `UPDATE=1`, with moved line numbers in a commit of their own.
*Done when:* everything is green, and `git grep -nE '^import (markdown|code|json|url|ui)\b'` finds only tests of the messages about it, and notes.

### Step 4: proof, section 11, everything at once.

## 11 How the whole is proved

`mosaic diff` can't do it: the old sources have errors for the new compiler. Instead **the old binary with the old sources against the new binary with the new sources** (the binary of today is kept from commit 58e5eddc5f):

1. `mosaic tree` and `mosaic render`, light and dark, at two sizes, for the 40 programs of `examples/` and the screens of the skills: the same, except `hello.mos`.
2. `mosaic build --target web` for ten programs of all sizes, and **a bare program byte for byte the same**. No page grows.
3. The C of a bare program has no token beyond those of `Plain`.
4. `ci/whole.py`; both `check.py`; the site; one long run of `mosaic_fuzz`, which also compares fixes.

Tests that must exist, each a mistake that somebody would make:
- A bare counter: 0 warnings. The program of 9.4 `bare` too.
- `Ink`, an own yellow theme without `Base`: 0 errors. With `EmptyState`: one `theme.contrast_used`.
- `space { md: Ratio = 50% }` in a bare package, with a `Button` in another file: right.
- `import std.ui.{Button}` in one file changes no message in another.
- Removing the last `Button` from a file with `space.md`: the fix leaves a file without errors.
- Each of the 59 names and 14 services can be declared by a program and used, and the library's is reached with `as`.
- Own `space`, `dark`, `window`, `image`, `log`, `Order`, `Text`.
- Own `Small for View` beside `Button(use Small)`: the library's.
- A package with 60 files without imports: `mosaic fix` in one round.

## 12 Texts

### Specification, chapter 7, "Imports"

> *Find an imported module.*
> 1. If a₁ is `std`, the module is the public module a₂ … aₙ of the standard library (#sec "The standard library"), and if there is none, there is no such module.
> 2. Otherwise, if the package has a module or a folder named a₁ in its source root, the module is a₁ … aₙ in this package, unless that is the module with the import.
> 3. Otherwise, if a₁ is the name of a dependency, it is a₂ … aₙ in that package. For n = 1 it is the module there that has the name of the dependency.
> 4. Otherwise there is no such module.
>
> No folder, no dependency, and no file of a package with other modules can be called `std`. So a new version of a dependency or of the library never changes which module an existing import means.

The sentence about `markdown.mos` goes. `import.unused`: Removing an import, or a name from it, changes nothing.

### Specification, chapter 7, "The standard library" (in place of "The prelude")

> The #term[prelude] is what every module knows without an import. It has these names: *(table of section 1, without the numbers)*.
>
> Every other exported item of the standard library belongs to exactly one #term[public module], and is known after an import: *(table of 2.2: module, sentence, names)*. The files that the library is made of can't be named, and `std` has no items of its own.
>
> The module `std.prelude` has the names of the prelude and the services below, so that a module with a `Row` of its own can write `import std.prelude.{Row as LibraryRow}`.
>
> The services `clock` … `log` and the context `locale` are found where a service or context is meant: after `consume`, `needs`, `provide` and `with`, and in `service S for`. There, a service or context that the module declares or imports with this name is found first, and its other items don't count. In tests, explorations and the `app`, where nothing declares what is used, their names are looked up after everything else.
>
> The functions of `core/asset.mos` are found through `asset`, as `asset.text(path)`. The icons are constants of `IconData`, so `.star` works where one is expected.

### Specification, chapter 7, "Name lookup"

`image` leaves the list of built-in type names. The places:

> 1. *Local names*, from the innermost block outward. 2. *Built-in type names.* 3. *Parameters* of types and templates, and functions of the theme. 4. *Members* of the declaration around it. 5. *Names of the module*: its items and what it imports, with equal rank. 6. *Facts*, in components: `dark`, `reduced_motion`, `can_hover`, `direction`, `window`. 7. *Groups of tokens* that the module knows (#sec "Tokens"). 8. *The prelude.* 9. *Services of the standard library*, in tests, explorations and the `app`.
>
> For `a.b`, the first of these places whose `a` has a member `b` decides. If none has one, it is the token `b` of the group `a`. Where a type is expected, a name that isn't a type is passed over.
>
> An inner name may hide an outer one. This is never an error or a warning. So a program never has to avoid a name of the library, and a new name there changes no program.

Today the text puts built-in types first and calls them words that "always mean the type"; `let int = 3` stays the error `name.reserved`, so the order of 1 and 2 can't be noticed.

### Specification, chapter 8

> *context.not_consumed*: a member of a context or service is used in a component without `consume`, or in a function without `needs`.

### Specification, chapter 10

> **Tokens.** A module knows the tokens of `Plain`; those that the themes of its own package declare or extend; those that the themes of its dependencies declare; and those of `Base`, if it imports anything from `std.ui`. A name is a group of tokens where the module knows a token in it. What a module imports never changes which tokens another module knows.
>
> **Themes.** `theme A: B` extends `B`. Without `: B` a theme extends `Plain`, which has the tokens that every program needs: `look.dark`, `look.high_contrast`, `color.surface`, `color.text`, `color.focus`, `font.body`, `motion.settle`, `motion.enter` and `motion.exit`. `Base`, in `std.ui`, extends `Plain` and is the theme of the components there.
>
> `t: T = e` declares the token t, unless a theme that is extended has it already. `t = e` gives a value to a token that a theme that is extended has, or that the module knows. The tokens of the group `look` of `Base`, and its functions, need a theme that extends `Base`.
>
> **token.unknown**: The module knows no token with the name, or a theme gives a value to one that it can't.
>
> **theme.contrast_used** (warning): A component of the standard library that the program shows uses a color that the theme doesn't give, and it has too little contrast on `surface` of the theme.
>
> **Templates.** `use N` on a call of C means the first of these: the template N for C that the module declares or imports; the exported one of the module that declares C; the template N for `View` of the module; the exported one for `View` of the module that declares C. For a component of the standard library, that module is its public module. So `Button(use Primary)` needs only the import of `Button`.
>
> **style.literal**: A literal value is given to a property for which the module knows a token that `Plain` doesn't have, and has no `raw` in front. Tokens of `Base` don't count in a package with themes of its own, if none of them extends `Base`.

Also in chapter 10: "up to `Base`" becomes "up to `Plain`" in the algorithm; `theme` in `app` "is `Plain` without it, in a terminal `TerminalTheme`"; the pairs of the table hold for tokens that the theme or one that it extends declares; `theme Orchard: Base` in the example. Chapters 6 and 15 have `in_background` in programs: they get their import. Appendix C gets the new code.

### Guide

**Chapter 1**, below the first program:

> `Text` is a component too. It comes with Mosaic, in the *standard library*, and is one of about a dozen plain ones that every file knows.

**The second program** (tried: the same picture as today, byte for byte, so `hello-center.png` stays):

```mosaic
import std.ui.{Heading}

export component App {
  Box(width: .fill, height: .fill, align: .center) {
    Heading("Hello, world", level: 1, color: color.accent)
  }
}
```

> There are four new things here, and you will see them in every program:
> - **`import` fetches what a file needs.** `Heading` is a text that looks like a title. It lives in `std.ui`, the part of the library that has a design: buttons, fields, dialogs, tables. You don't have to know where something lives. Write its name, and the editor or `mosaic fix` writes this line.
> - **Braces hold what is inside.** … *(as today)*
> - **A dot begins a choice.** … *(as today)*
> - **`color.accent` comes from the theme.** You ask for "the color that stands out" and not for a blue of your own. Then everything fits together, and can change together. [Chapter 8](08-look.md) is about that.

**Chapter 2.** The first program keeps its two `Badge`s and gets `import std.ui.{Badge}`. Below it: "`space.md` and `color.text_muted` are names of the theme. They come with whatever a file imports from `std.ui`." The card uses only colors and distances: `import std.ui.{Base}`, and "This card uses no component of `std.ui`, only its colors and distances. They belong to its theme `Base`." At the end a new part:

> **Plain views.** Without an import there are `Row`, `Column`, `Box`, `Grid`, `Flow`, `Scroll`, `Spacer`, `Text`, `Span`, `TextInput`, `Image`, `Icon`, `Layer` and `Router`, and distances and colors that you write out: `pad: 16px`, `background: #fff7e0`. They have no design. A `TextInput` is a place to type without a border, and a `Box(role: .button)` is only its text. That is where a design of your own begins. `mosaic new shop --template bare` starts there.

**Chapter 8**: `theme Library: Base`, with `import std.ui.{Base, Button, Card, Heading, Page, Progress}`, and "`: Base` says from which theme yours is made. Without it, a theme begins with nearly nothing: a ground, a text, a ring around what has the keyboard, and one font. Then every name in it is your own." **Chapter 17** instead of "The library of Mosaic needs no `import`": "What you use from the library is imported in the same way: `import std.time.{Date}`. Its modules all begin with `std`, and `mosaic docs std` lists them." `import markdown.{File, Markdown}` becomes `import std.markdown.{Document, Markdown}`. The pages `from-*.md` get one line each: "Components with a design are imported from `std.ui`; `mosaic fix` writes the line."

### Skill, `references/language.md`, and `crates/mosaic_tools/src/docs/language.md`

> **Imports.** A file is a module: `import cards.track_row.{TrackRow}` reads `src/cards/track_row.mos`. Known without an import are the basic types, `List Map Set Result Load`, `min max run print panic asset`, `Border Font Transition`, and the plain views `Row Column Box Grid Flow Scroll Spacer Text Span TextInput Image Icon Layer Router`. Everything else of the library is in a module that begins with `std.`: `std.ui` (every component with a design, themes, `toasts`), `std.style`, `std.drawing` (`Canvas`, `Point`, `Size`), `std.input` (`Key`, `Pointer`), `std.time` (`Date`, `Instant`), `std.http`, `std.files`, `std.binary` (`Bytes`), `std.num` (`clamp`), `std.text`, `std.threads`, `std.json`, `std.url`, `std.regex`, `std.locale`, `std.app`, `std.test` (`TestClock`), `std.markdown`, `std.code`, `std.icons`.
> **Don't look modules up and don't guess them: write the names, then run `mosaic fix`. It writes the import lines.**
> Without an import: services after `consume clock` or `needs { http }`, templates of an imported component (`Button(use Primary)`), members, and names behind a dot such as `.star`. `space.md`, `color.accent` and the other tokens come with any import from `std.ui`, or with `import std.ui.{Base}`. A theme made from the library's look says `theme Mine: Base`.

`SKILL.md`: the example begins with `import std.ui.{Button, Checkbox, EmptyState, Heading, TextField}`, and step 3 says "`mosaic fix` writes missing imports and makes the other fixes that are certain". `components.md`: "All components here are in `std.ui`, except the plain views", `import std.icons.{icons}`, and `import std.markdown` with `import std.markdown.{Block, Markdown}`. `style.md`: `: Base` in its themes. The texts of `mosaic_mcp` say the same as step 3.

### Design documents

| File | Change |
|---|---|
| `language.md` | Paragraphs "Imports" and "Names are looked up": sections 0, 3.1 and 4, and the rule for later additions of section 1 |
| `cores.md` | `in_background` is in `std.threads`; `File`, `Body`, `Transfer`, `Socket` with their modules; part 18, "Not added: Threads, locks, channels, atomics", contradicts the owner's newer words and points to the design for threads, which is another plan |
| `themes.md` | Sheets end at `Plain`; part 9: a module sees the tokens of 6.3; `: Base` in the examples; types with ranges are imported |
| `websites.md`, `choices.md`, `additions.md`, `gpu.md`, `space.md` | Import lines, `Document` |

## 13 What was tried, and what was only read

**Tried** with the finished compiler of today: the 35 module names; imports on the last line; the place of an import under a licence; foreign forms of imports; `Regex`, `log(2.0)`, `random()`; own `color`, `image`, `std.mos`; the programs of 9.4 (`bare`, `terminal`, the price tag) and of chapter 1, with pictures.
**Tried by the two plans and the attack**, with a changed copy of the library: the 40 examples without the moving names; pictures, web builds and C with the theme split; an own `service router` in the interpreter; own themes with components of the library.
**Only read:** everything in section 7 (also the dark form of `Plain` as the usual dark theme), the rules for tokens per file, the new warning, unique names of tokens in all targets, candidates by place and labels, `mosaic build --lib`, speed of `mosaic fix`. No Rust was built.

**From memory** (notes of this repository, nothing from there changes a decision here): the owner wants only fundamental names in the prelude, and components, designs or themes through an import; pages with as little script as possible, and small pages mustn't grow (section 11, point 2); commits are by Jay alone without trailers (section 10).
