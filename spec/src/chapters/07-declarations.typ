#import "../lib/spec.typ": *

= Declarations and modules <declarations>

This chapter says how a program is made of packages and modules, what they share with each other, and which declaration a name stands for.

== Packages and modules <declarations-modules>

A #term[package] is a folder with a file `mosaic.toml`, or a single file whose name ends in `.mos` or `.mosaic`.
Each file whose name ends like this is a module (#sec("lexical")). A package that is a single file has only this module, and no dependencies.

`mosaic.toml` is a TOML file:

#table(
  columns: (auto, auto, 1fr),
  table.header[Key][Default][Meaning],
  [`name`], [required], [the name of the package: lower-case letters, digits and `_`, starting with a letter],
  [`version`], [required], [the #t("package version")[version] of the package, as a string],
  [`source`], [`"src"`], [the _source root_: the folder with the modules, relative to the package],
  [`edition`], [`"2027"`], [the edition of this language that the package is written in, as a string. `"2027"` is the only one. A later one doesn't change the default],
  [`language`], [`"en"`], [the language that the texts of the package are written in (#sec("declarations-languages"))],
  [`dependencies.x`], [], [a package that imports find under the name `x` (#sec("declarations-dependencies"))],
  [`link.x`], [], [where the native library `x` is found (#sec("interop-extern"))],
  [`standards.wcag`], [], [the version of WCAG that the program is to meet, `"2.2 AA"` or `"2.1 AA"`. In the package that is built, it makes each warning whose code begins with `access.` an error, also in the packages that it uses],
)

An implementation can have more keys, and must reject the ones that it doesn't know.

#error-rule("package.file")[`mosaic.toml` can't be read, lacks a required key, has one that isn't known, or has a value of the wrong form, or a dependency is called `std`.]

The path of a module is its place below the source root, with `.` between the names and without the ending: `cards/track_row.mos` is `cards.track_row`. Each part must be a name that starts with a lower-case letter.
Files and folders whose name starts with a dot, and folders with a `mosaic.toml` of their own, don't belong to the package.

#error-rule("module.name")[The path of a file in the source root isn't the path of a module: it has a part that isn't a lower-case name or is a hard keyword, or its first part is `std`, or two paths differ only in upper and lower case, or only in their endings.]

The program is the package that is built, its dependencies, their dependencies, and the standard library. All modules in it are checked, whether something imports them or not.

*Order.* Declarations in a module may have any order, and use each other freely. Nothing runs when a module is imported.

*Pictures.* `asset("photos/cat.png")` is a picture in the package of the module where this is written. It comes with the program, on every target.
The path starts at the folder of the package, has `/` between its parts, and is written like the file, also in upper and lower case. Its ending says what the file is: `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif` or `.svg`, in upper or lower case.
With the ending `.glb` it is a model instead, a `ModelData` of `std.scene3d`, which has what the file says about itself (@space-models).
With `.mp3`, `.wav`, `.flac`, `.m4a`, `.ogg`, `.opus`, `.mp4` or `.webm` it is a sound or a video, a `Media` of `std.media` (#sec("async-sound")). Its `length` is what the file says, in whole milliseconds, and `none` if it doesn't say it. Its `size` is that of the picture of a video, turned as it is shown.

#error-rule("asset.missing")[The package has no file with the path in `asset(path)`. Or the path is empty, is an address, has a `\`, starts with `/` or `./`, or leads out of the package.]
#error-rule("asset.kind")[The file in `asset(path)` doesn't have one of these endings.]
#error-rule("asset.model")[A file with the ending `.glb` isn't a model in the format glTF 2.0 that is complete by itself, has more than 256 MB, or needs something that isn't supported.]
#error-rule("asset.media")[A file with the ending of a sound or a video isn't one, or is damaged where it says what is in it.]

=== Dependencies and versions <declarations-dependencies>

A dependency is a table with one of these two forms:

```toml
[dependencies]
charts = { git = "https://github.com/ana/charts", version = "2.1" }
shared = { path = "../shared" }
```

- `path` leads to the folder of another package, relative to this one.
- `git` is the address of a repository with a package at its root, and `version` the least version that will do. Two addresses are the same repository if they differ only in a `/` or `.git` at the end, or in upper and lower case in the name of the host.

With `foreign = true` in its table, a dependency may bring foreign code, itself or through its own dependencies. A package brings foreign code if one of its modules has an `extern` block (#sec("interop-extern")) or a `platform` view (#sec("interop-platform")). Only the package that is built decides this: the key does nothing in the `mosaic.toml` of a dependency. `false` is the same as no key.

#error-rule("package.foreign", severity: "warning")[A dependency of the package that is built brings foreign code, and doesn't have `foreign = true`.]

A #term("package version")[version] is three numbers with dots: `2.1.0`. In a dependency, missing numbers at the end are 0. The files of a version are those of the commit with one of the tags `2.1.0` and `v2.1.0`, or, where the last numbers are 0, the same without them.
Versions are compared number by number. Two are _compatible_ if their first numbers are equal.

#algorithm("Choose versions", takes: [the package that is built], gives: [one commit for each dependency])[
  + Collect every pair of a repository and a version that is asked for: by the package that is built, by the packages that its paths lead to, and by each version collected so far, until there are no new ones.
  + For each repository and each first number, choose the newest version collected.
  + A dependency means the version chosen for its repository and its first number.
]

In words: a build uses the newest version that somebody in it asks for, and never one that nobody asks for. So the same files always give the same build.
Versions that aren't compatible are different packages, which can be used side by side; their types are different types.

#error-rule("package.version")[A repository has no tag for a version that is asked for, or two tags for it that name different commits.]
#error-rule("package.cycle")[A package depends on itself, directly or through others.]

=== The files of a version <declarations-version-files>

The #term[files of a version] are the files in its commit, except for links, submodules, and everything whose path has a part that starts with a dot. Those are settings for tools, or lead somewhere else.

Anybody can publish a package. So that a version is the same everywhere and can't do harm, these rules hold for one that comes from a repository:

#limit("Files of a version", "20,000")[A version has at most 20,000 files.]
#limit("Size of the files of a version", "256 MiB")[The files of a version have at most 256 MiB together. An implementation may also refuse a repository that sends more than 512 MiB for them.]
#limit("Path of a file in a version", "160 bytes")[The path from the root of the repository, in UTF-8 with `/`, has at most 160 bytes.]

- Paths are Unicode. No part of one contains a control character or one of `\` `:` `*` `?` `"` `<` `>` `|`, or ends with a dot or a space.
- No part is the name of a device, in upper or lower case, with or without an ending: `con`, `prn`, `aux`, `nul`, `conin$`, `conout$`, and `com` or `lpt` with one digit, which may be one of `¹²³`.
- No two paths of files, or of folders with files, differ only in upper and lower case, or only in how Unicode writes a letter with an accent: as one character or as several. `ß` and `ss` count as the same, because both are `SS` in upper case, and so do all others of which that is true, except for the Turkish `ı` and `i`.
- A `path` in its `mosaic.toml` stays inside of the repository. The same holds for the packages that such paths lead to.
- If its own address doesn't start with `file://`, neither do those of its dependencies.

#error-rule("package.refused")[A version from a repository breaks one of these rules, or its tag names something that isn't a commit.]

=== The lock <declarations-lock>


`mosaic.lock` stands next to `mosaic.toml` of the package that is built, and is written by the tools. It holds the commit and the hash of the files for each version that is collected, what was measured for kernels (#sec("kernels-selection")), and the approvals of weaker specs (#sec("specs-weakening")). While it has an entry for a version, that commit is used, wherever the tag is by then.

```toml
[[package]]
git = "https://github.com/ana/charts"
version = "2.1.0"
commit = "6f1d5c7a0e0b4d0f9f7a3f8f0a4f3c2b1d0e9f8a"
hash = "sha256:2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae"
```

The hash is the SHA-256 of a list with one line for each of the files, sorted by the bytes of their paths: the SHA-256 of the content in 64 lower-case hexadecimal digits, two spaces, the path, and a line feed. So it doesn't depend on Git, and `sha256sum` can make the list.

#error-rule("package.changed")[The files of a version don't have the hash in `mosaic.lock`.]

== Imports <declarations-imports>

`import a.b.c` makes the module `a.b.c` known under its last name, `c`; its items are `c.item`.
`import a.b.{X, y as z}` makes the items `X` and `y` of the module `a.b` known, `y` under the name `z`. The module itself isn't known by this.

#algorithm("Find an imported module", takes: [a path $a_1 … a_n$], gives: [a module or an error])[
  + If $a_1$ is `std`, the module is the public module $a_2 … a_n$ of the standard library (#sec("declarations-library")), and if there is none, there is no such module.
  + Otherwise, if the package has a module or a folder named $a_1$ in its source root, the module is $a_1 … a_n$ in this package, unless that is the module with the import.
  + Otherwise, if $a_1$ is the name of a dependency, it is $a_2 … a_n$ in that package. For $n = 1$ it is the module there that has the name of the dependency.
  + Otherwise there is no such module.
]

No folder, no dependency, and no file of a package with other modules can be called `std`. So a new version of a dependency or of the library never changes which module an existing import means.

- Modules may import each other in a circle.
- A module can't import itself.
- An import isn't passed on: other modules don't see it.

#error-rule("import.unknown_module")[There is no module with the path of an import.]
#error-rule("import.unknown_item")[The module has no item with an imported name.]
#error-rule("import.not_exported")[An imported item isn't exported, or `module.item` names such an item.]
#error-rule("import.unused", severity: "warning")[Nothing in the module uses an imported name. Removing the import, or the name from it, changes nothing.]

=== The standard library <declarations-library>

The #term[prelude] is what every module knows without an import. It has these names:

#table(
  columns: (1fr, 1.6fr),
  table.header[Names][What they are],
  [`bool` `char` `string` `int` `int8` `int16` `int64` `uint8` `uint16` `uint32` `uint64` `float` `float32` `void` `never`], [types of the language],
  [`px` `fr` `deg` `Color` `Duration` `Ratio` `ByteSize`], [types of literals: `4px`, `1fr`, `90deg`, `#fff`, `2s`, `50%`, `5MB`],
  [`List` `Map` `Set`], [the types of `[…]` and `[a: b]`, and of what `for` goes through],
  [`View` `TextPart`], [the types of what a component shows, of slots, and of parts of a text],
  [`Equatable` `Hashable` `Codable` `Comparable` `Order` `Describable`], [traits that types have by themselves, or that `<` and `"$x"` stand for],
  [`Result` `Load`], [what `try` and `?` take, and what an `async computed` gives],
  [`image` `asset`], [files of the program],
  [`min` `max` `run` `panic` `print`], [functions],
  [`Row` `Column` `Box` `Grid` `Flow` `Scroll` `Spacer` `Text` `Span` `TextInput` `Image` `Icon` `Layer` `Router`], [views without a look],
  [`Border` `Font` `Transition`], [what these views take and has no short form],
)

Every other exported item of the standard library belongs to exactly one #term[public module], and is known after an import:

#table(
  columns: (auto, 1fr, 2.2fr),
  table.header[Module][What is in it][Names],
  [`std.app`], [What the program itself can say and hear], [`AppWindow` `arrivals` `Fidelity` `FileType` `Leaving` `MessageAnswer` `NotAwake` `Optimize` `Problem` `Scheduled` `ShareResult`],
  [`std.binary`], [Bytes, and values as bytes], [`Binary` `BinaryError` `ByteOrder` `Bytes` `decode` `encode` `encode_items` `Reader` `size`],
  [`std.cli`], [Programs for the command line], [`cli` `CliView` `Ink` `parse` `show` `TestCli`],
  [`std.code`], [Programs as text in colors], [`CodeKind` `CodePart` `language_name` `parts`],
  [`std.compression`], [Packing and unpacking gzip, zlib and deflate], [`pack` `PackError` `PackFormat` `unpack`],
  [`std.csv`], [Tables as text], [`CsvError` `decode` `encode` `records`],
  [`std.drawing`], [Drawing by hand, and layouts of your own], [`Canvas` `Child` `Children` `ClipShape` `FillRule` `Limits` `LineCap` `LineJoin` `Path` `PathCommand` `Point` `Rect` `Size` `Sprite` `Stroke`],
  [`std.facts`], [What a page is about, for search engines, and opening hours], [`article` `event` `Hours` `is_open` `product` `questions` `restaurant` `shop`],
  [`std.feed`], [Feeds in Atom, and texts in XML], [`Entry` `escape` `write`],
  [`std.files`], [What the services `files` and `storage` give], [`File` `FileError` `StorageProblem`],
  [`std.gamepad`], [Gamepads: sticks, buttons, and moving through a program with them], [`gamepad` `Pad` `PadButton` `PadKind` `PadPress` `PadProblem` `PadReading`],
  [`std.haptics`], [Short taps that a finger feels], [`haptics` `Tap`],
  [`std.hash`], [Numbers and fingerprints that stand for values and bytes], [`crc32` `Hashed` `hmac_sha256` `is_same` `sha1` `sha256`],
  [`std.http`], [Requests and their answers], [`Body` `HttpError` `Method` `Request` `Response` `ServerEvent` `Transfer`],
  [`std.icons`], [The list of all icons], [`icons`],
  [`std.input`], [Keys, pointers, dragging, editing text], [`claim` `Command` `Direction` `Drag` `DragPhase` `DropItem` `EditedText` `History` `Key` `Modifiers` `NamedKey` `Pointer` `PointerButton` `PointerKind` `Pull` `ScrollAlign` `ScrollGoal` `ScrollPosition` `Shortcut` `TextChange` `TextRange` `Wheel`],
  [`std.json`], [JSON], [`decode` `encode` `Json` `JsonError` `Names` `Rest`],
  [`std.locale`], [Languages and their ways to write], [`Listing` `Locale` `Measure` `TextLength` `Words`],
  [`std.location`], [Where the device is], [`location` `LocationError` `Place` `Precision`],
  [`std.markdown`], [Texts in Markdown], [`Block` `Document` `files` `Item` `Markdown` `notes` `parse` `Part` `parts` `Pictures` `Piece` `summary` `with_links`],
  [`std.media`], [Sound, video, the microphone and the camera], [`camera` `CameraError` `CameraSide` `CameraView` `Cue` `cues` `Media` `microphone` `MicrophoneError` `player` `Player` `PlayerBar` `PlayError` `Playing` `Replay` `Snapshot` `sounds` `Sounds` `Video`],
  [`std.num`], [More kinds of numbers], [`Add` `clamp` `Divide` `float2` `float3` `float4` `Lanes` `Multiply` `NumberBase` `Quantity` `Random` `Subtract` `Summable`],
  [`std.paths`], [Paths of files as texts], [`between` `clean` `ending` `folder` `inside` `is_from_top` `join` `name` `stem` `with_ending`],
  [`std.regex`], [Patterns in texts], [`Regex` `RegexError` `RegexGroup` `RegexMatch`],
  [`std.scene3d`], [Things in space], [`Camera` `Cover` `Drag3D` `Environment` `Group` `Hit` `Light` `LightKind` `Line` `Material` `Mesh` `Model` `ModelData` `ModelError` `ModelPart` `Pin` `Scene3D` `ScenePart` `Shape` `Surroundings`],
  [`std.secrets`], [Small texts that the system keeps safe, such as a token], [`SecretError` `secrets`],
  [`std.sockets`], [Connections to a server that stay open], [`Socket` `socket` `SocketError`],
  [`std.speech`], [Texts that are read aloud], [`speech` `SpeechError`],
  [`std.style`], [Values for arguments and themes], [`Align` `Anchor` `Axis` `Blend` `ColumnSpan` `Corners` `Cursor` `curve` `ease` `ease_in_out` `ease_out` `Extent` `Fit` `gradient` `IconData` `ImageError` `InputKind` `Insets` `Justify` `Label` `linear` `LineStyle` `Live` `Motion` `Motions` `Offset` `oklch` `Overflow` `Paint` `palette` `Pixels` `Plain` `Repeat` `rgb` `Role` `Shadow` `ShadowLayer` `spring` `steps` `Sticky` `Stop` `TextAlign` `TextDirection` `TextSize` `TextWrap` `Theme` `Tracks` `Tristate`],
  [`std.tasks`], [Waiting for several things, or not for too long], [`first` `until` `within`],
  [`std.test`], [Stand-ins and checks for tests], [`accessible` `Component` `fits` `Found` `no_dead_ends` `OpenMessage` `PlannedMessage` `Rumble` `Shown` `TestCamera` `TestClipboard` `TestClock` `TestFiles` `TestGamepad` `TestHaptics` `TestHttp` `TestLocation` `TestLog` `TestMicrophone` `TestNotifications` `TestPlayer` `TestRandom` `TestSecrets` `TestSocket` `TestSounds` `TestSpeech` `TestStorage` `TestView` `ViewFacts`],
  [`std.text`], [Searching in texts], [`match_score` `search`],
  [`std.threads`], [Work beside the interface], [`in_background`],
  [`std.time`], [Days, times and moments], [`ago` `Date` `DateRange` `DateStyle` `Instant` `Time` `Weekday`],
  [`std.ui`], [Components with a design, and the theme that they share], [`AmountField` `Avatar` `Badge` `Bar` `BarEdge` `BarMenu` `Base` `BaseDark` `Breadcrumbs` `Button` `Calendar` `Callout` `Card` `card_pad` `CardButton` `CardPad` `Carousel` `Chart` `ChartKind` `Checkbox` `ChipField` `Code` `CodeField` `ColorField` `Combobox` `CommandPalette` `control_taps` `Countdown` `Danger` `DateField` `DateRangeField` `Density` `DetailLayout` `Dialog` `Disclosure` `Divider` `Donut` `Dot` `DropZone` `EmptyState` `ErrorNote` `Field` `FocusInside` `Grip` `Heading` `Hue` `IconButton` `in_row_group` `Keys` `Large` `Link` `ListBox` `ListRow` `Menu` `MenuBar` `MenuButton` `MenuItem` `MenuLine` `NavItem` `nice_step` `NumberField` `Outline` `Page` `PageScroll` `Pagination` `Photo` `PhotoViewer` `Pinch` `Pinched` `Popover` `Primary` `Progress` `PullToRefresh` `Quiet` `RadioGroup` `Rating` `Redirect` `RowGroup` `RowList` `SearchField` `Section` `Segments` `Select` `SelectionBar` `Series` `Sheet` `SidebarLayout` `Skeleton` `Slider` `Small` `Sparkline` `Spinner` `SplitKeep` `SplitPane` `Stat` `Steppable` `Steps` `Strength` `Submenu` `SwipeAction` `SwipeRow` `Switch` `Table` `TableColumn` `Tabs` `TerminalTheme` `TextArea` `TextField` `TileList` `TimeField` `Timeline` `TimelineItem` `Toast` `Toasts` `toasts` `Tone` `Tooltip` `Tree` `TreeItem` `UnsavedChanges` `WholeWords` `Zoom` `Zoomable`],
  [`std.url`], [Addresses], [`decode` `encode` `full` `join` `slug` `Url` `UrlQuery`],
)

The files that the library is made of can't be named, and `std` has no items of its own.

The module `std.prelude` has the names of the prelude and the services below, so that a module with a `Row` of its own can write `import std.prelude.{Row as LibraryRow}`.

The services `clock`, `random`, `http`, `storage`, `files`, `notifications`, `share`, `clipboard`, `router`, `window`, `focus`, `system` and `log`, and the context `locale`, are found where a service or context is meant: after `consume`, `needs`, `provide` and `with`, and in `service S for`. There, a service or context that the module declares or imports with this name is found first, and its other items don't count. In tests, explorations and the `app`, where nothing declares what is used, their names are looked up after everything else.

The functions of `core/asset.mos` are found through `asset`, as `asset.text(path)`. The icons are constants of `IconData`, so `.star` works where one is expected. Whether a program has the drawings of all icons depends on whether it uses the list `icons` of `std.icons`.

== Exports <declarations-exports>

An item with `export` can be used by other modules; without it, only its own module knows it. All fields, cases and members of an exported type are visible with it, all members of an exported service, and all properties and events of an exported component. The exception are those with `private`.

Tests, explorations, imports and the `app` can't be exported.

#error-rule("export.private_type")[An exported declaration names a type, trait or service that isn't exported, in a place where its users see it: the type of a field, a payload, a property, an event, a parameter, a result, a constant or a member; a bound; or `needs`. Members with `private` can name anything.]

=== Private members <declarations-private>

`private` stands in front of a field, constant, computed value or function of a struct, an enum or an `extend` without a trait, or in front of a property, `state`, computed value or function of a service. Only code of the same module can use such a member: read or assign it, call it, or name it as an argument. This includes the module's tests, templates and components, for a value from anywhere.

```mosaic
export struct Token {
  id: int
  private secret: string
  private uses: int = 0

  static func new(id: int) -> Token = Token(id: id, secret: "s$id")
  mutating func use_it() { uses += 1 }
}
```

In other modules, for a struct $S$ with private fields:

- If one of them has no default, `S(…)` is an error. Otherwise `S(…)` and `with` take the other fields only, in their order, and the private ones get their defaults or keep their values.
- `==`, `!=` and the use as a key take all fields into account, and are allowed.
- $S$ isn't `Codable`, wherever it is used, because JSON shows and sets every field. The module of $S$ can give it the trait with `extend S: Codable {}`, or `extend<T> S<T>: Codable { }` for one with type parameters. Then it has it everywhere, if all its fields have it.

Two members with the same name don't clash if one is private and the other one can't be seen in its module (#sec("declarations-extend")).

An implementation of a service in another module has the private members of the service, as the service declares them. A name in its own code never means one of them, and it can't use them with `self.` or have its own instead, and it can't implement a service that leaves a private member open. A member of an implementation that belongs to the interface can't be private.

#error-rule("export.private_member")[A private member is used in another module, or something is made or implemented there that needs one. Or another module gives `Codable` to a struct with a private field.]

For a package that is built as a library, #sec("interop-exporting") says what its exports become.

=== Members from an extend <declarations-extend>

An `extend T { … }` adds members to a type (#sec("types-traits")). Where they can be seen:

- With `export`, wherever `T` is used, if `T` is declared in the same package. If it isn't, in every module of the package with the `extend`, and nowhere else.
- Without `export`, only in the module with the `extend`.
- What an `extend T: Trait` gives is known in its package and in every package that uses this one, with or without `export`.

That a type has a trait is known in the whole program. But no `extend` changes what a name or a call means in the packages below, such as the standard library.
A function of the type itself or of an `extend` can use some members only with `self.` (#sec("declarations-lookup")).

No import is needed. Two members with the same name for one type are an error if both can be seen in one place and the exception for functions in #sec("types-traits") doesn't apply; this includes the members that the type has itself.

#error-rule("extend.clash")[An `extend` adds a member that the type already has where the `extend` can be seen.]
#error-rule("extend.type")[`extend` is used on a type parameter, a function type, a tuple, `View`, `void`, `never` or an alias of one.]

=== Operators of a type <declarations-signs>

A function whose name is a sign says what an operator does with a type (#sec("expressions-arithmetic")). It is declared in a struct, an enum, a trait, or an `extend` of a struct or an enum:

- It has one parameter without a default, for what stands behind the sign. What stands before it is `self`. With `-` it can also have none, and with `!` it has none; then the sign stands in front of `self`.
- It has a result. It has no type parameters of its own, no `needs`, and nothing in front of `func`. So it has no effects.
- The parameter and the result are number types, dimensions, structs, enums or type parameters.
- The result of `+`, `%`, `&`, `|`, `^`, and of a sign in front, has the type of `self` or of the parameter. `-`, `*` and `/` can give another one.
- It is in the package that declares the type. It is known wherever the type is, also from an `extend` without `export`.

`a += b` is always `a = a + b`, with the place evaluated once, and so are the others (#sec("statements-assignment")). `==` and `<` can't be declared: see #sec("expressions-equality") and `Comparable` in #sec("types-traits").

A type can have several functions with one sign if no operand fits two of them. Two parameters that are both number types always fit one operand. A type parameter fits every type except those that it is a part of. The rule for other functions with the same name in #sec("types-traits") doesn't apply.

An `extend` with a trait that asks for a sign leaves it out if the type has it already, by the language or by another declaration, with the same parameter and result. The implementation then does what the operator does.

#example[
```mosaic
trait Scaled { func *(by: float) -> Self }
struct Meters {
  number: float
  func *(by: float) -> Meters = Meters(number * by)
}
extend Meters: Scaled {}
extend float: Scaled {}
func half<T: Scaled>(x: T) -> T = x * 0.5
```]

#error-rule("operator.shape")[A function with a sign is declared outside of a type, or has another form than the one above.]
#error-rule("operator.sign")[A function has a sign as its name that isn't one of `+`, `-`, `*`, `/`, `%`, `&`, `|`, `^` and `!`.]
#error-rule("operator.twice")[A type or a trait has two functions with the same sign that one operand fits.]
#error-rule("operator.foreign")[An `extend` gives a sign to a type that its package doesn't declare.]
#error-rule("operator.lost_part", severity: "warning")[A function with a sign takes a value of the same struct and gives one, and uses the other value only for some of its fields. A field that it doesn't read there and does read from `self`, or that is in the result because all of `self` is, silently has the value of the left side.]

== Name lookup <declarations-lookup>

A name that doesn't stand after a `.` is looked up in these places, in this order. The first place that has it decides.

+ *Local names*, from the innermost block outward: what `let`, `var`, `for`, patterns and lambdas bind, then parameters, then the names in `needs`.
+ *Built-in type names* that start with a lower-case letter: `bool` `char` `string` `int` `int8` `int16` `int64` `uint8` `uint16` `uint32` `uint64` `float` `float32` `px` `fr` `deg` `void` `never`.
+ *Parameters* of types and templates, and the functions of the theme in a theme.
+ *Members* of the declaration around it. In a component or service: its members (#sec("components-instances")). In a type or an `extend`: the members for values, except in `static` functions and constants. These are the members of the type itself, what the standard library adds to it, and what an `extend` adds that is in the same module, or has `export` and can be seen here. What an `extend T: Trait` without `export` in another module gives needs `self.`, so that no other file changes what a name means.
+ *Names of the module*: its items and what it imports, with equal rank.
+ *Facts*, in components, templates, layouts, drawings and gestures: `dark`, `reduced_motion`, `can_hover`, `direction` and `window` (#sec("async-builtin")).
+ *Groups of tokens* that the module knows, such as `color` (#sec("style-tokens")).
+ *The prelude* (#sec("declarations-library")).
+ *Services of the standard library*, in tests, explorations and the `app`.

For `a.b`, the first of these places whose `a` has a member `b` decides. If none has one, it is the token `b` of the group `a`. Where a type is expected, a name that isn't a type is passed over.

`self` is the value that a function of a type is called on, with the type that is declared or extended. In a component or service it stands for the instance, and is followed by a member.
`Self` is the type in a trait or an `extend`.

A member of a type that belongs to the type itself is written with its name or a dot: `Track.empty` or `.empty`, also inside of `Track`.
In an `extend`, members that need a bound are found only if the bounds of this `extend` give it.

#error-rule("name.unknown")[None of the places has the name. The message suggests a similar one, an import, or `self.`]
#error-rule("name.duplicate")[Two items of a module, two names in the same block or pattern, or an item and an import have the same name. Items without a name are left out, and so are templates for different components.]
#error-rule("name.reserved")[A built-in type name is given to a variable, a parameter, an item or an import. A member can have such a name; it is then written with a dot: `random.int(1, 6)`, `self.int(0, 35)`.]
#error-rule("name.self")[`self` is used where there is none: outside of types, components and services, or in a static function.]

An inner name may hide an outer one. This is never an error or a warning. So a program never has to avoid a name of the library, and a new name there changes no program.

#example[
```mosaic
const size = 1

struct Box2 {
  size: int
  func scaled(by: int) -> Box2 {
    let size = size * by        // the field, then a local name that hides it
    return Box2(size: size)
  }
  func same(size: int) -> bool = size == self.size
}

func f() -> int = size          // the constant
```]

== Constants <declarations-constants>

`const name: T = e` gives a name to a value that never changes, in a module or as a member of a type. Without `: T` its type is that of `e`. In a type with type parameters, the type must be written.
#Sec("expressions-constants") says what `e` can be and when it is evaluated.

Constants can use each other in any order and across modules, but not in a circle, as #code-ref("const.cycle") says.

#error-rule("const.type")[The type of a constant contains `View` or an action (#sec("types-functions")), or is `void` or `never`. Or the result of a `const` function (#sec("expressions-const-calls")) contains `View` or an action.]

== Annotations <declarations-annotations>

*`@allow(code, "why")`* leaves out a warning that is right in general and wrong in one place. `code` is the name of the warning, and the text says why it is wrong there.

```mosaic
func save(name: string, overwrite: bool) -> string = if overwrite { name } else { "new $name" }

@allow(call.unnamed, "every call in this file overwrites")
func again() -> string = save("notes", true)
```

It is about what follows it, up to the end of the declaration, member, statement or view. It is not about what stands there between `{` and `}`, so one line in front of a component doesn't hide everything in it. What stands in `${…}` isn't between braces in this sense.

An annotation changes nothing else: a program does the same without it.

#error-rule("annotation.argument")[`@allow` has something else than the name of one warning and a text that isn't empty, or names an error or a warning that doesn't exist.]
#error-rule("annotation.place")[An annotation stands in front of an `import`.]
#error-rule("annotation.unused", severity: "warning")[What an `@allow` is about doesn't give its warning. This isn't said as long as the program has an error, and not for `layout.overflow`, which `mosaic prove` can give too.]

== Languages <declarations-languages>
A package speaks the language that `language` in its `mosaic.toml` names, and each one for which there is a file `languages/<tag>.toml` next to `mosaic.toml`. `<tag>` is a language tag of BCP 47 without extensions.

#error-rule("language.unknown")[CLDR has no data for the language of a file, or for the one that `language` names.]

Such a file is a TOML file. Each key is a text for people as the program writes it, where spaces inside of `${…}` don't count and marks are written `<1>…</1>`. The key of a table at the top that is written with a header is the name of a component, function, type, service or constant, and what stands in the table counts only for texts inside of its declaration. The empty key in it stands for the text that has the name of the table, wherever that text is. A `<` of the text itself that would begin a mark is written `\<` in the key and in the translation, which is `"\\<"` in the file.

A #term[translation] is a string with holes and marks of its key, or a table of forms. An empty string, and a table without entries, is no translation.

*What is shown.* A text for people is evaluated in a language $l$: the one of `locale` where it is evaluated. Its holes are evaluated first, once and in their order, also those that the translation leaves out. The translation is the first one that is found
+ in the file of $l$, or without one in that of the nearest language above it, first in the table of the innermost declaration around the text and then at the top,
+ in the files of the languages above that one in the same way (`es-MX`, `es-419`, `es`).
Without one, the text is shown as the program has it. For a text of a dependency, the files of the program are asked first, then those of the dependency. The languages are those of the program.

*Forms.* The keys of a table of forms are whole numbers, categories of CLDR's plural rules (`zero`, `one`, `two`, `few`, `many`, `other`), and names of the cases of what `by` gives, or `true` and `false`. The number that chooses is the only hole with a number, or the one that the table names: `{ "$done" = { one = …, other = … } }`. A hole has a number if it is an `int`, an `int` with `text()`, a `float` with `text(digits: …)` or `fixed(…)` where the number of digits is written out, or either with `compact()`. Forms can stand in forms.

The entry for exactly this number is taken, if there is one. Otherwise it is the one for its category in $l$, by the digits that the text shows: "1.0" isn't "1". Otherwise it is `other`. Of the cases of an enum, `other` is taken for those that have no entry.

#error-rule("language.form")[A form that the language doesn't have; no form for a category that whole numbers up to 1000 have in the language, or, for a number with digits after the point or a short one, that such numbers have; forms for a hole without a number; or a translation without forms where the text has them in the language of the program and this language has more than one.]
#error-rule("language.hole")[A hole that the key doesn't have. It is a warning if a hole is left out, except in a form for only one number.]
#error-rule("language.mark")[A mark that the key doesn't have, that stands twice or in another one, or that isn't closed. It is a warning if one is left out.]

#error-rule("language.missing", severity: "warning")[A text for people without a translation, once for each language with a file.]
#error-rule("language.unused", severity: "warning")[A key that no text of the program has.]
#error-rule("language.plain", severity: "warning")[A literal that is given to a `Words` on a way through a `string`, so that it isn't translated.]
#error-rule("language.pieces", severity: "warning")[Several texts for people are put together: with `+`, with a literal in a hole, or as a `Text` whose parts depend on a condition.]
#error-rule("language.number", severity: "warning")[A hole of a text for people has a `float`, `Date`, `Time` or `Duration` without a function that writes it in the language.]

`language.missing` and `language.unused` are only given for a package with a file for a language. `language.plain` and `language.pieces` need a file for another language than that of the package, and so does `language.number` if this one is English.

== Naming <declarations-naming>

The first letter of a name tells types from values.

#table(
  columns: (1.4fr, auto, 1fr),
  table.header[Names of][Form][Examples],
  [types, traits, type parameters, components, themes, templates, layouts, drawings, gestures, platform views, apps, windows; services that are made with a call], [`UpperCamelCase`], [`TrackRow`, `T`, `StripePayments()`],
  [everything else: modules, constants, functions, fields, cases, parameters, properties, events, states, contexts, services that are consumed, groups of tokens and tokens, kernels], [`snake_case`], [`max_items`, `share`, `payments`],
)

A name counts as upper-case if its first character is, as for #nt("upper-name"), and as lower-case otherwise. `_` at its beginning doesn't count here, and a name from a script without upper-case letters fits both rows.

#error-rule("naming.case")[A name in the first row starts with a lower-case letter, or one in the second row with an upper-case one.]

Under the same code, but only as a warning, a diagnostic reports a name in the first row that contains `_`, a component whose name begins with `_`, because `{` can't follow it, and a name in the second row with an upper-case letter after the first character.
Both are about the place where a name is given. An `as` in an import gives a name; without it, the name keeps the form that it has. The names inside of `extern` blocks are given by others, so nothing is reported there.

A service with `for` is made with a call, so its name is upper-case. One without `for` may have either form, because it can be consumed and made with a call.
The built-in type names in #sec("declarations-lookup") are the only exception to the table.
