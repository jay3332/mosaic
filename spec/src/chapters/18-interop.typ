#import "../lib/spec.typ": *

= Interop <interop>

A program can call functions that are written in C, JavaScript, Rust, Swift, Kotlin or WebAssembly, show views of the platform, and be used by programs in these languages.
This chapter says which values cross the border and how, who owns them, what is checked, and what the foreign side must do.

== Extern blocks <interop-extern>

An #term[extern block] declares things that a foreign _library_ has: `extern` with a language, the name of the library, options, and signatures (#nt("Extern")).
What it declares belongs to the module like other declarations, and is exported if the block is.

```mosaic
extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" close: sqlite3_close
  const SQLITE_OK: int
  func sqlite3_open(path: string, out db: Database?) -> int needs { files }
  func sqlite3_close(db: Database) -> int
}

extern js "marked" version "18" {
  pure func parse(markdown: string) -> string
}

func open(path: string) -> Database? needs { files } {
  let (code, db) = sqlite3_open(path)
  return if code == SQLITE_OK { db } else { none }
}
```

#table(
  columns: (auto, 1fr, 1.1fr, 1fr),
  table.header[Language][Library][What `= "…"` holds][Targets],
  [`c`], [a header, as after `#include`], [the name in C], [all but `web`],
  [`js`], [a package, or an address], [an expression that gives the function], [all],
  [`rust`], [a crate], [an expression that gives the function], [all],
  [`swift`], [a module], [the name with its labels, such as `open(_:mode:)`], [`macos`, `ios`],
  [`kotlin`], [a package], [the name], [`android`],
  [`wasm`], [a file with a module], [the name of the export], [all],
)

If the name of the library starts with `./`, it is a file, relative to the module. Without `= "…"`, the foreign name is the declared one. So functions and structs keep the names of the library, such as `addDays`, by which people look them up.
In an expression for `js`, each export of the package is known by its name, and the package as `module`: `= "module.default"`, `= "(map, zoom) => map.setZoom(zoom)"`. In one for `rust`, the names at the top of the crate are known. A file in `swift` is compiled as a module of its own, and all of its names that aren't `private` are known.

#table(
  columns: (auto, auto, 1fr),
  table.header[Option][For][Meaning],
  [`link "x"`], [`c`], [Link the native library `x`. It can be repeated. Without it, the program must get the functions from elsewhere, such as the C library],
  [`version "x"`], [`js` `rust` `swift` `kotlin`], [Use version `x`, or a later compatible one, as for packages (#sec("declarations-modules"))],
  [`features "x"`], [`rust`], [Turn on the feature `x`. It can be repeated],
)

*Where a native library is found.* The table `link.x` in `mosaic.toml` (#sec("declarations-modules")) says it for the library `x`. All of it can be left out; then the library is one of the system.

#table(
  columns: (auto, 1fr),
  table.header[Key][Meaning],
  [`include`], [folders with headers],
  [`folders`], [folders with the library],
  [`sources`], [C files that are compiled into the program. No library is looked for then],
  [`static`], [`true`: the library becomes a part of the program. `false`: it is loaded when the program starts],
)

The first three are lists of paths, relative to the package. A table with the name of a platform inside, such as `link.sqlite3.windows`, holds for this platform in addition to the others; its `static` wins.

#error-rule("extern.language")[The language isn't one of the six.]
#error-rule("extern.option")[The language doesn't have the option, or an option that can't be repeated is.]
#error-rule("extern.version")[A `js`, `rust` or `kotlin` library that comes from elsewhere has no `version`. A file, an address, `std`, `core` and `alloc` of Rust, and packages that begin with `kotlin.`, `java.`, `javax.` or `android.` need none. In `swift`, a module without a version is one of the system.]
#error-rule("extern.library")[The library, or something that is declared for it, can't be found. This is reported when the program is built for a target.]
#error-rule("extern.target")[The app names a target that the language doesn't have, or is built for one, and a call of the function can be reached there.]

"Can be reached" is decided by following all calls from the app. A call of a function of a trait counts as a call of all its implementations. Code is left out if it only runs when a comparison of `system.platform()` with a string has another result than it has on this target: blocks of an `if` or a `match`, and the right side of `&&` and `||`. So one function can use a different library on each target:

```mosaic-part
func beep() needs { system } {
  if system.platform() == "web" { web_beep() } else { native_beep() }
}
```

#choice[How a library runs on a target that it isn't made for: `js` outside of the web uses an engine that is part of the program, `rust` on the web is compiled to WebAssembly.]

=== Functions <interop-functions>

A foreign function is called like any other. Its arguments are evaluated from left to right. If one of them stops, the function isn't called.

- It has an effect, unless it is `pure` (#sec("statements-purity")).
- `needs` can name services, though the foreign code doesn't use them. It says what the function reaches, so that nobody calls it without declaring this.
- `pure` is a promise of the author: for identical arguments the results are identical, and nothing else can be observed. An implementation may call such a function again, or leave out a call. Proofs use nothing else about it.
- `out x: T` is a parameter of the foreign function that points to a place for a `T`. In Mosaic it isn't a parameter but a part of the result: with a result type $R$ and `out` parameters of the types $T_1 … T_n$, the call has the type `(R, T1, …, Tn)`, without $R$ if this is `void`. A single part isn't a tuple. The place holds zeros before the call.

#error-rule("extern.out")[`out` is used in a language other than `c`, or for a type that isn't a number, a dimension, `bool`, `char`, `Color`, a handle, an optional handle, a struct or an enum of the block, an optional enum of it, or one that is copied (#sec("interop-memory")).]

`const` declares a value of the library. It is read once, at its first use, and never changes for the program.

=== Threads and waiting <interop-threads>

A function without `async` runs on the thread of the program, in the turn of the caller. The program waits for it.

A function with `async` is an #t[operation] (#sec("async-await")). The turn goes on, and its result causes a later turn.

- In `js`, `swift` and `kotlin`, the foreign function is itself `async`, gives a promise, or is `suspend`. It is started at once in the turn.
- In `c`, `rust` and `wasm`, it is an ordinary function that runs on another thread, with copies of its arguments. Two calls that were given the same handle, or handles that need the same one, never run at the same time: the later one waits, also if it isn't `async`.
- If the task that waits is cancelled, the result is dropped, and handles in it are closed. The foreign code is only told if a handle of the call has a function for `cancel:` (#sec("interop-handles")).

A function can have parameters of function types, except in `wasm`. In `js`, such a parameter can also be optional. When the foreign code calls such a function value $f$:

- _During the call it was given to, on the same thread_, $f$ runs at once, as a part of the turn, and gives its result.
- _Later, or from another thread_, the call is the cause of a new turn, and the foreign code doesn't wait. This works only for a function without a result. If the instance around $f$ has been removed by then, #sec("execution-life") says what $f$ can still do. In `c`, only a function with `keep` (#sec("interop-memory")) can be called after the end of the call that it was given to.

In `c`, a parameter of a function type stands for two: a pointer to a function, and right behind it a `void *`. C gives this back in each call, as the first or as the last argument, and the C compiler says which of the two it is. The parameters of $f$ have the types that a result of a foreign function can have (#sec("interop-types")), without structs and functions, and also `Bytes` and lists of numbers, which are an address and then a count. If such a type isn't optional and C gives no value of it, that is #code-ref("extern.result"). Texts and lists are copied before C goes on. A handle that $f$ gets still belongs to the library: the program never closes it by itself, and if it has an open handle with the same address and the same `close:`, it is this one.
What $f$ gives is nothing, a number, a dimension, `bool`, `char` or an optional handle. C can use such a handle until the call that $f$ was given to ends.

#error-rule("extern.callback_result")[A function for `c` gives something else, or it gives something and has `keep` in front of it or is given to an `async` function.]
#error-rule("extern.context")[The function in the header has no `void *` behind the pointer to a function, or the function that it wants gets none as its first or last argument, or both. This is reported when the program is built for a target.]

In `js`, a function can also give a function, on its own, in `T?` or in `Result<T, string>`. This is a value like others, and nobody has to free it. Each call of it is a call of a foreign function. If its type isn't one of #t("action")[actions], calling it never counts as an effect (#sec("statements-function-values")), so the function that gives it must be `pure`, which promises the same for what it gives. A lambda that is given to a foreign function runs because of that call, which counts already. What comes back can run at any time, and nothing would show that it does something. It isn't `async`.

#stop-rule("extern.callback")[Foreign code calls a function value that gives a result, after the call that it was given to or from another thread. Or C calls one without `keep` after that call.]

== Values across the border <interop-types>

#table(
  columns: (1.1fr, 1.4fr, 1.1fr, 1.1fr),
  table.header[Mosaic][C][JavaScript][Rust],
  [`int` `int8` `int16`], [`int32_t` `int8_t` `int16_t`], [number], [`i32` `i8` `i16`],
  [`uint8` `uint16` `uint32`], [`uint8_t` `uint16_t` `uint32_t`], [number], [`u8` `u16` `u32`],
  [`int64` `uint64`], [`int64_t` `uint64_t`], [BigInt], [`i64` `u64`],
  [`float` `float32`], [`double` `float`], [number], [`f64` `f32`],
  [dimensions], [`double`], [number], [`f64`],
  [`bool`], [`bool`], [boolean], [`bool`],
  [`char`], [`uint32_t`], [string with one character], [`char`],
  [`Color`], [`uint32_t`, `0xRRGGBBAA`], [number, the same], [`u32`, the same],
  [`string`], [`const char *`, UTF-8 with a zero at the end], [string], [`&str`; as a result also `String`],
  [`Bytes`], [`const uint8_t *`, then a count], [`Uint8Array`], [`&[u8]`; `Vec<u8>`],
  [`List<T>`], [for numbers and dimensions: `const T *`, then a count], [array], [`&[T]`; `Vec<T>`],
  [`Map<K, V>` `Set<T>`], [no], [`Map` `Set`], [no],
  [tuple], [no], [array], [tuple],
  [struct], [a struct of the block], [object with the names of the fields], [a struct of the block],
  [enum without payloads], [an enum of the block], [string with the name of the case], [no],
  [other enums], [no], [no], [no],
  [`T?`], [for handles and `string`: null; for an enum as a result: a number that no case has], [`undefined` or `null`], [`Option`],
  [`Result<T, string>`], [no], [an exception, for the error], [`Result`, whose error can be shown],
  [function], [a pointer to a function, then a `void *`], [function; also as a result], [`impl Fn`],
  [handle], [the type in quotes], [any value but `undefined` and `null`], [the type in quotes],
  [`void`], [`void`], [nothing; any result is ignored], [`()`],
)

- In C, a result or an `out` value that is `Bytes` or a list needs a count, as #sec("interop-memory") says. `?` works for these too, and is null.
- A dimension is the number that is stored for it: milliseconds for `Duration`, 0.5 for `50%`.
- A refinement type crosses like its base.
- Swift and Kotlin have the types of these languages that correspond to the ones of Rust. In Swift, `int` is `Int32`, `char` is `Unicode.Scalar`, `Color` is `UInt32`, `Bytes` is `[UInt8]`, and a function that throws gives a `Result<T, string>`. `wasm` has numbers, dimensions and `bool`, but no handles; its `string` and `Bytes` are an address and a count, in memory that is given by the exported function `alloc(count)` and freed by the foreign code.
- A `struct` in an extern block has the name, the fields and the order of fields of the foreign one. Its fields have types from this table. In Mosaic it is like any other struct. It has no type parameters, and a struct with type arguments can't cross the border.
- An `enum` in a block for `c` gives names to numbers of the header. `enum Answer = "int" { case ok = "SQLITE_OK" }` crosses as an `int`, and `ok` is the value of the constant expression `SQLITE_OK` there, which can be a macro. Without a text in quotes, the name in Mosaic is the one in the header. If two cases have the same number, a result with this number is the first of them. In Mosaic it is like any other enum without payloads, but it has no `number` and no `from`. It has nothing but cases, and `extend` can add functions to it.
- A result, an `out` value or a field from C that has a number which no case has is `none` if its type is an optional, and otherwise not a value of the type (#sec("interop-checks")). An optional enum is only for results, `out` values and what C gives to a function.
- A function value is a parameter or a result, as #sec("interop-threads") says, and not a part of a list, a struct or another function type. A `Result` is only the result of a function.

#error-rule("extern.type")[A signature, constant or field in an extern block, or a property or event of a platform view, has a type that can't cross the border to the other language, or a function that isn't `pure` gives one that would have to be. Functions in an extern block have no type parameters.]
#error-rule("extern.mismatch")[The signature doesn't agree with the library. For `c`, the header is asked, with the C compiler of the target: the number of parameters is the same, each type is the one in the table or another name for the same type, a number may also have another type of the same kind, size and sign, any pointer to characters does for a text, fields have the same names, types and order, and the names of the cases of an enum are constants there, whose numbers the type of the enum has. `const` may differ. For `rust` and `swift`, the compiler of that language decides. For `js`, `kotlin` and `wasm`, the check may be left out.]

*Ownership.* No side ever changes a value of the other one, or keeps it after the call:

- What Mosaic gives as an argument is lent for the length of the call. The foreign code must copy what it wants to keep, unless `keep` stands in front of the parameter (#sec("interop-memory")). A JavaScript array or object is made for the call, so there it can be kept.
- What the foreign code gives as a result is copied before the caller goes on. Memory from C is only freed where `free:` says so.
- Handles are the exception, and have their own section.

#stop-rule("extern.argument")[A string with a character U+0000 is given to `c`, or a list has more items than the type of the count in the header can say.]

=== Memory from C <interop-memory>

A `string`, `Bytes` or a list of numbers that C gives, as its result or through an `out` parameter, is an address. What is there is copied right after the call. Behind the type stands what the address doesn't say (#nt("ExternGiven")):

```mosaic
import std.binary.{Bytes}

extern c "pack.h" {
  type Row = "row *"
  func pack(data: Bytes, out size: int) -> Bytes count: size free: "pack_free"
  func column_blob(row: Row, column: int) -> Bytes? count: column_bytes(row, column)
  func column_bytes(row: Row, column: int) -> int
  func check(path: string, out problem: string? free: "pack_free") -> int needs { files }
}
```

- `count: e` is the number of items, or of bytes in a `string`. It is required for `Bytes` and lists. A `string` without it ends with a zero byte.
- `free: "f"` names a function in C that takes the address and frees the memory. It is called once, after everything that the call gives has been copied, and not for null.

$e$ is made of whole numbers, parameters and constants with an integer type, `out` values, `xs.count` for a list $"xs"$ among the parameters, `+`, `-`, `*`, `/`, parentheses, and calls of functions in the same block that aren't `async` and give one integer. Such a function gets parameters, constants and whole numbers.
It is evaluated once, right after the call and on the same thread, before the memory is copied. For a type with `?`, it isn't evaluated if the address is null.

If the count is negative or doesn't fit into 64 bits, or the address is null, the type has no `?` and the count isn't 0, the program stops with #code-ref("extern.result"). A wrong count that is too large can't be noticed.

*What C keeps.* `keep` in front of a parameter of a function in `c` says that C goes on using the memory, or the function, after the call (#nt("ExternParam")):

```mosaic
import std.binary.{Bytes}

extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" close: sqlite3_close cancel: sqlite3_interrupt
  func sqlite3_close(db: Database) -> int
  func sqlite3_interrupt(db: Database)
  func deserialize(db: Database, schema: string, keep file: Bytes, room: int64, flags: uint32) -> int = "sqlite3_deserialize"
  func on_change(db: Database, keep changed: (int, string, string, int64) -> void) = "sqlite3_update_hook"
}
```

- The parameter is a `string`, a `string?`, `Bytes`, a list of numbers or a function.
- The program holds the value until the handles are closed that the call gives. If the call can't give any, it is the first handle that the call gets. If there is no handle when the call ends, because it is `none`, the value is let go.
- C can only read the memory, which never changes: if the program changes its value, it does so in a copy. Memory that C frees or changes has to be its own. A function in C that copies does that.
- A function that C calls when its handle is closed doesn't run.

#error-rule("extern.keep")[`keep` stands in another language, outside of an extern block or in front of a parameter of another type. Or no part of the signature is a handle, so nothing says how long the value is needed.]

#error-rule("extern.count")[`Bytes` or a list from C has no `count:`. Or `count:` or `free:` stands behind another type or in another language, or the count isn't one of the expressions above.]
#error-rule("extern.free")[What stands after `free:` isn't a name in C.]

== Handles <interop-handles>

`type Database = "sqlite3*" close: sqlite3_close` declares a type whose values are #t("handle")[handles]. They can be stored, passed on and given back to functions of the library. Nothing else can be done with them: they aren't `Equatable`, have no members, and can't be written as text.

`close:` names a function of the same block, with this handle as its only parameter.

- When no variable, value or running call has a handle any more, the program calls this function once for it.
- The program can also call it itself. From then on the handle is _closed_, and the function isn't called again.
- A handle that a call gives _needs_ every handle that the call was given, also those inside of structs and lists, but not the one that the call closes. A statement of a database needs the database, for example.
- As long as a handle is open, the program doesn't close what it needs. If the program closes that itself, all open handles that need it, directly or through others, are closed before it, the newest first.
- If a handle comes from an `async` call and something that it needs was closed in the meantime, it is closed at once.
- Two handles are never the same, also if the library gives the same pointer twice. So a library must not give a handle with `close:` twice, unless it counts them itself.
- When the program ends, all open handles are closed, the newest first. After a stop none is.

#choice[When the call without a request happens. It may be at any moment after the last use, in the middle of a turn or much later, but not after the end of the program. Who needs a definite moment calls the function, for example with `defer sqlite3_close(db)`.]

`cancel:` names another function of the block in `c` or `rust`, which has this handle as its only parameter and gives nothing. It makes a call end soon that runs on another thread.

- When a task is cancelled that waits for an `async` call, and the call runs, the program calls this function once for each handle that the call was given, and for each that one of these needs, directly or through others. So cancelling a step of a statement interrupts its database.
- If the call hasn't begun, because another one has the same handle, it never begins.
- It runs on the thread of the program, beside the call. So the library must allow that, and in `rust` the type is `Sync`. It is never called for a handle that is closed.
- The program can't use this function in any other way.

It can be called right before the foreign function begins or after it has ended. What it does to such a call is up to the library.

#error-rule("extern.cancel")[What stands after `cancel:` isn't a function of the block that has the handle as its only parameter, gives nothing and isn't `async`, or it is the one after `close:`. Or the block is for another language than `c` and `rust`. Or the program uses such a function itself.]
#error-rule("extern.close")[What stands after `close:` isn't a function of the block that has the handle as its only parameter and isn't `async`.]
#stop-rule("extern.closed")[A closed handle is given to a foreign function.]

#example[Two values of one struct share a handle, and it is closed when both are gone.
```mosaic-part
struct Store { db: Database, name: string }

func twice(db: Database) -> List<Store> = [Store(db, "a"), Store(db, "b")]
```]

== Checks <interop-checks>

What foreign code gives is checked before Mosaic code sees it: results, `out` parameters, constants, arguments of function values, events of platform views, and properties that are set from outside. A value is accepted if it is a value of the declared type:

- an integer is a number without a fraction in the range of its type; a JavaScript `-0` becomes `0`;
- any `float` is accepted, also NaN;
- a string from C ends before its first zero. Bytes in it that aren't UTF-8 become U+FFFD, one for each byte that can't begin a character, and one for the bytes that begin a character and don't end it. In a string from JavaScript, a surrogate on its own becomes U+FFFD;
- `char` is one Unicode scalar value;
- a handle isn't null, unless its type is optional;
- a list, struct or tuple has the right length and the right names, and all of its parts are accepted; other fields of a JavaScript object are ignored;
- the condition of a refinement type is true.

#stop-rule("extern.result")[Foreign code gives a value that isn't one of the declared type. The message has the function, the type and the value.]
#stop-rule("extern.failed")[A foreign function throws an exception, panics or makes a mistake that would end a program in its language, or its promise is rejected, and its result type isn't a `Result<T, string>`. With such a type, the call gives `.error(m)` with the message $m$ of the exception.]

Since everything is checked, proofs can rely on the types of foreign results. They can't rely on anything else: for a proof, each call can give any value of its type.

*What the foreign side must do.* This can't be checked:

+ It reads and writes no memory of the program, except what it was given, within its bounds and during the call.
+ It returns to its caller, and doesn't unwind the stack of the program in another way.
+ Functions that are declared `pure` keep the promise.
+ Pointers that it gives point to what the type says.

If foreign code breaks one of these, this text says nothing any more about the rest of the run.

== Platform views <interop-platform>

`platform` declares a view that the platform or a library provides. It has properties and events, and for each target a class that implements it.

```mosaic
struct Coordinate { latitude: float, longitude: float }

platform MapView {
  property center: Coordinate
  property zoom: float = 10.0
  event move(center: Coordinate)
  impl ios "TripMaps.MapAdapter"
  impl web "./map.js"
}
```

A call is like the call of a component, with the #t("universal argument")[universal arguments]. It gives one node without children.
Types of properties and events must be able to cross the border to the language of the class: Swift for `ios` and `macos`, Kotlin for `android`, JavaScript for `web`, and C for `linux` and `windows`.

An implementation makes the platform view when its node is first painted, and removes it when the node is removed. In between, it tells the view each changed property after the layout of a frame, all changes of a frame together, before the frame is shown.
An event of the view is the cause of a turn. A call from inside of such a change is too, so it comes after the turn that made the change.

For the web, `"package"` or `"./file.js"` has a class as its default export, and `"package.Name"` one with this name. It has this form:

```js
class {
  constructor(element, properties, send) {}  // send("move", center) sends an event
  update(properties) {}   // the ones that changed, by name
  measure(width) {}       // optional; gives {natural, least, height, baseline}
  remove() {}
}
```

Without `measure`, the content of the view is 0 by 0, and its size comes from its arguments and its parent.

#choice[The form of the classes for the other targets. An implementation generates an interface for them from the declaration.]

On a target without an `impl`, and always in a `terminal`, a platform view is an empty box with its label. A build for `device` fails if the program shows one.

#error-rule("platform.target", severity: "warning")[The app names a target for which a platform view has no `impl`, and a call of it can be reached. `terminal` and `device` aren't reported.]
#error-rule("platform.impl")[The name after `impl` isn't a target or is `terminal` or `device`, or there are two for one target.]
#error-rule("platform.name")[A property has the name of a universal argument, or a property and an event have the same name.]

In tests and in pictures made by tools, it is an empty box with its label too. For a spec, its content can have any size.

== Exporting <interop-exporting>

`mosaic build --lib` makes a library from a package. Each exported component without type parameters becomes something that programs in other languages can use:

#table(
  columns: (auto, 1fr, 1fr, 1fr),
  table.header[][Web component][React component][C library],
  [Name of `TrackRow`], [`<track-row>`], [`TrackRow`], [`track_row`],
  [Property `is_new`], [field `isNew`, attribute `is-new`], [`isNew`], [`track_row_set_is_new`],
  [Event `play_all`], [event `play-all`], [`onPlayAll`], [`track_row_on_play_all`],
  [Property `children: View`], [the default slot], [`children`], [no],
)

A component whose name has one word gets the name of the package in front in a web component, `mail-inbox`, because custom elements need a `-`.

- Values cross as #sec("interop-types") says, and are checked as #sec("interop-checks") says. If a property gets a wrong value from JavaScript, setting it throws an exception and the old value stays. In C the function returns `false`.
- In C, an enum without payloads is an enum with the same cases, `music_kind` with `MUSIC_KIND_SONG`. An optional number, `bool`, enum or struct is a pointer to the value, and null is `none`. A list of numbers, texts, enums or structs is a pointer to its items and a count. What an event gives is only there until the function returns.
- An attribute can set properties of the types `string`, `bool`, numbers and enums without payloads. A `bool` is `true` if the attribute is there and isn't `"false"`.
- An event with one parameter has its value as `detail`; one with none has `null`, one with several an object with their names. It doesn't bubble. In React and C, the parameters are arguments.
- An instance is made when the element is in the document, or `track_row_new` is called, and all properties without a default have been set. It is removed when `track_row_free` is called, or when the element has left the document and isn't back in it at the next microtask, so an element that is moved keeps its state. Put in again later, it is a new instance with the values that the element has.
- An element shows its component in a shadow root. Styles of the page don't reach inside, and those of the component don't reach out. `dark` is what `color-scheme` of the page says, and not the system.
- A property can't have the name of a field that every element has, such as `id`, except for `title`, which has to be a `string`. An event can't be called `error`: when the program has stopped, each of its elements gets one with `{ code, message }` as `detail`. What was shown stays, and the page goes on.
- Setting a property is a cause (#sec("execution-turns")). Several in a row count as one if nothing else happens in between.

All exported components of one library on a page, or in a process, are one program: they have the same services, one clock and one order of turns. Each instance is the root of its own scene, with the size that its surroundings give it, and `window` means the window around all of them.
A library can have an `app`, which gives the theme and services. Its routes and windows aren't used, and neither is what a component says about its page.

#error-rule("export.type")[When a library is built: a property or event of an exported component has a type that can't cross the border to a language of the library, such as `View` with parameters.]
#error-rule("export.name")[When a library is built: two exports get the same name, or a property or event of a web component gets one that every element has.]
#error-rule("export.service")[When web components are built: an exported component needs `router`, but a part of another page has no address of its own.]

The C header has the functions above, and others to give an instance a window or a view to live in, or to drive it by hand: send input, ask for a frame, and read pixels.

#choice[The names and signatures of these other functions, and how a build is asked for one kind of library.]
