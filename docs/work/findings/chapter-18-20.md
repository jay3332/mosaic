# Chapters 18 to 20, interop, tests, apps and the appendices: where the program does something else

Two readers compared chapters 18, 19 and 20 of the specification, chapter 1 and the appendices A to E with the checker, the interpreter and the commands, one of them sentence by sentence, the other one with programs that try to break it. A third one tried to refute each finding, joined those that say the same, and refuted 16. **What stands here is what was left: 66 findings.** On 25 December 2026 all their programs ran once more with `dd972407`, and what stands below is what came out. Line numbers are those of `dd972407` too. Two are left out because they stand in other files: 18-20.29, a warning without its code `view.duplicate_key`, is 9-10.33, and 18-20.63, what a change of `hover_only` and `modal` alters, is 9-10.74.

*Serious* means that a program is accepted, and then shows something wrong or ends the command. It is *normal* if only rare programs get there, if a mistake isn't noticed, if a right program or test has no way out, or if a fix leads into the next error. *Small* are messages, rare cases, and sentences of the specification where the program is right and the sentence isn't. No correction was tried, so how many lines one takes is an estimate.

Under each heading stand the crate and the place in the code, the sentence of the specification, a program with its command, what happens, what should happen, and a correction. In what a test prints, `left` is what the program gives and `right` what the test wants. Some tests end with `expect false`: they fail on purpose, because `mosaic test` shows what a test has printed only if it fails. **Where the crate is `spec` or `docs`, the program is right,** and the text says something else or nothing. Only 18-20.38, 39, 51, 59 and 60 propose a change of the program as well.

Names such as `c/route-open.mos` are programs in [`chapter-18-20-programs.txt`](chapter-18-20-programs.txt), whose first lines say how to unpack it. Files such as `19-tests.typ` are in `spec/src/chapters`. Numbers such as 9-10.33 are findings in the files of those chapters.

| | Serious | Normal | Small |
| --- | --- | --- | --- |
| `spec` |  | **1**: 8 | **20**: 25, 33 to 35, 37 to 40, 42, 46, 48, 49, 51, 53 to 56, 58 to 60 |
| `mosaic_interp` | **2**: 1, 2 | **8**: 4, 5, 13 to 18 | **8**: 24, 26 to 28, 45, 50, 52, 57 |
| `mosaic_check` |  | **7**: 3, 6, 7, 10, 12, 19, 20 | **6**: 31, 32, 41, 43, 44, 47 |
| `mosaic_syntax` |  | **3**: 21 to 23 | **5**: 64 to 68 |
| `mosaic_tools` |  | **2**: 9, 11 | **1**: 30 |
| `docs` |  |  | **2**: 36, 62 |
| `mosaic_scene` |  |  | **1**: 61 |

In this table and the next one, 9 is 18-20.9. A finding stands once, where most of its correction belongs. For these, the specification needs a sentence as well, or a sentence is the other way to correct them: 1, 2, 4, 7, 12 to 14, 30 to 32, 41, 43 to 45, 50, 52, 57, 61.

Files in which two findings or more meet that need other code, so that whoever changes one of them can take the others along:

| File | Here | In other chapters |
| --- | --- | --- |
| `crates/mosaic_interp/src/runtime/tests.rs` | 4, 14, 28, 50, 57 | 9-10.25 |
| `crates/mosaic_check/src/apps/reach.rs` | 7, 19, 44 |  |
| `crates/mosaic_ir/src/mono/target.rs` | 7, 19, 44 |  |
| `crates/mosaic_syntax/src/parser/items.rs` | 64 to 66 | 2-3.12, 7-8.32, 7-8.80 |
| `crates/mosaic_tools/src/build/mod.rs` | 9, 30, 31 |  |
| `crates/mosaic_check/src/externs/block.rs` | 41, 43 |  |
| `crates/mosaic_interp/src/foreign.rs` | 26, 27 |  |
| `crates/mosaic_interp/src/platform/pictures.rs` | 13, 45 |  |
| `crates/mosaic_interp/src/runtime/windows.rs` | 24, 57 |  |
| `crates/mosaic_interp/src/testing/hands.rs` | 15, 17 | 11.53, 12-13.58 |
| `crates/mosaic_interp/src/testing/tree.rs` | 16, 52 | 9-10.22, 11.53, 12-13.58 |
| `crates/mosaic_syntax/src/parser/foreign/func.rs` | 23, 67 | 4.92 |
| `crates/mosaic_syntax/src/parser/postfix.rs` | 64, 68 | 2-3.9, 2-3.15, 2-3.20, 9-10.91 |
| `crates/mosaic_syntax/src/parser/system.rs` | 66, 67 |  |

## Serious

### 18-20.1 A place such as `/open/https://example.com/a` loses a `/`, and `/notes//17` and `/notes/%FF` match though they shouldn't

`mosaic_interp`. crates/mosaic_interp/src/runtime/routes.rs:111-137 (`matches`; :113-118 leaves out empty parts), :139-159 (`decode` gives the text back if it isn't UTF-8); unit test :175-193

20-apps.typ:65-67, "Match a route": "Split both at each `/`. The numbers of parts must be equal.", "If one isn't valid UTF-8 afterwards, there is no match.", "A name after `:` takes the part, which can't be empty. A name after `*` takes all parts that are left, joined by `/`"

```mosaic
component Open { property url: string; Text("open $url") }
component Missing { Text("not found") }
component Note { property id: string; Text("note $id") }
app Reader {
  route "/open/*url" => Open(url: route.url)
  route "/notes/:id" => Note(id: route.id)
  route "/*rest" => Missing()
}
component Links {
  Column {
    Link("an address", href: "/open/https://example.com/a")
    Link("not UTF-8", href: "/notes/%FF")
    Link("an empty part", href: "/notes//17")
    Router()
  }
}
test "an address in a place" {
  let v = render Links()
  v.find(.link, "an address").click()
  expect v.has(.text, "open https://example.com/a")
}
test "a part that isn't UTF-8 has no match" {
  let v = render Links()
  v.find(.link, "not UTF-8").click()
  expect !v.has(.text, "note %FF")
}
test "an empty part is a part" {
  let v = render Links()
  v.find(.link, "an empty part").click()
  expect v.has(.text, "not found")
}
```

`mosaic test c/route-open.mos`.

**Happens.** All three tests fail. The views show `open https:/example.com/a` (one `/` is lost), `note %FF` and `note 17`. Nothing is said. Right are `/notes/a%2Fb`, which gives `note a/b`, and `/notes/17/`, which gives `note 17` (c/route-percent.mos).

**Should.** The code is wrong. An address or the path of a file in a place loses parts, and only `router.path` still has the whole text. The router of the web follows the chapter (crates/mosaic_js/runtime/src/router.js:71-82; its function `route` ran by itself in Node), so one link shows two different things.

**Correction.** Do what the chapter says: cut off one `/` at the end, split, compare the numbers of parts, and let `decode` give an option. 12 to 15 lines, and four cases in the unit test. One sentence is missing in the chapter: "A `%` without two hexadecimal digits after it stands for itself." The interpreter does that already (`/notes/100%` is `note 100%`, `/notes/%zz` is `note %zz`). The web finds no match there, because `decodeURIComponent` throws, so it needs a line too.

### 18-20.2 A text with 32,768 values in it passes `check`, and then the command dies

`mosaic_interp`. crates/mosaic_interp/src/compile.rs:301, :310 (`expect`)

d-limits.typ:6: "A program within these limits can't be rejected for its size."

```python
# A text with N values in it: python3 c/holes.py 32768 > c/holes.mos
import sys
print('func f(i: int) -> string = "' + '$i ' * int(sys.argv[1]) + '"')
print('component App { Text("${f(3).count}") }')
```

`python3 c/holes.py 32768 > c/holes.mos; mosaic check c/holes.mos; mosaic tree c/holes.mos`.

**Happens.** `check` says `no problems`. `tree` ends with `mosaic itself is broken: fewer than 65536 values in a function (crates/mosaic_interp/src/compile.rs:310)`. With 32,767 values in the text it works and shows `65534`, but takes 8 to 16 seconds; with 28,000 it takes 0.1 s. Two similar programs are fine: a list with 65,536 items that are written out works (c/long-lists.py), and 253 blocks of `if` inside each other get `syntax.too_deep`, while 252 work (c/deep-ifs.py).

**Should.** The code is wrong: the command dies with a program that it has accepted. This is rare: nobody writes such a text by hand, but a script that writes programs can.

**Correction.** A limit in appendix D for the values of one function, and an error at the function in place of the two `expect`. About 20 lines.

## Normal

### 18-20.3 A test that uses `router` or `toasts` by itself stops with "the checker has reported this as wrong", and the checker has reported nothing

`mosaic_check`. crates/mosaic_check/src/used.rs:188-199 (`uses_defaults` goes only through what components consume)

19-tests.typ:45: "The router starts at `"/"`", and :48: "The body of a test can call functions with `needs`, without a declaration."

```mosaic
test "the router starts at /" { expect router.path == "/" }
```

`mosaic check c/router-test.mos; mosaic test c/router-test.mos`.

**Happens.** `check`: `no problems`. The test stops with `error[program.unsupported]: the checker has reported this as wrong --> std/core/services.mos:233:33`, though the checker has reported nothing. The same for a function with `needs { router }` that a test calls (c/router-needs.mos), and for `test "says it" { toasts.show("Saved") }`, at std/ui/overlays.mos:685:30 (c/toasts-test.mos). Such a test passes as soon as a component of the program consumes the service (c/router-test-consumed.mos).

**Should.** The code is wrong. The test is right, and the message sends people to a mistake that isn't there.

**Correction.** Go through the services that functions and tests use as well. 5 to 10 lines, and a test that runs a program as the command does, in crates/mosaic_tools/src/stage: the interpreter's own tests check the whole library, so they can't notice this. 7-8.11 has the same message with another cause.

### 18-20.4 `render … with { dark: true }` gives the view services of its own, so the test reads another `notes` than the click has changed

`mosaic_interp`. crates/mosaic_interp/src/runtime/tests.rs:358-362 (an outermost level as soon as `with` has an entry), crates/mosaic_interp/src/instance.rs:558-567 (`outermost` has `defaults` of its own), :570-587

19-tests.typ:33: "What the block calls itself, and what it renders, gets the services after the `with` of the test. The `with` of a `render` is a level inside of that", with 15-async.typ:364, where the default implementations are the outermost level, and :381: "An implementation exists once for each level, not once for each use."

```mosaic
service notes {
  state count = 0
  func add() { count += 1 }
}
component Page {
  consume notes
  Button("Add", on click => notes.add())
}
test "dark" {
  let view = render Page() with { dark: true }
  view.find(.button).click()
  expect notes.count == 1
}
test "light" {
  let view = render Page()
  view.find(.button).click()
  expect notes.count == 1
}
```

`mosaic test c/with-level.mos`.

**Happens.** `light` passes. `dark` fails with `left: 0`, `right: 1`: the click has changed another `notes` than the one that the test reads. Nothing says so. The same with `with { theme: Base }` and `with { clock }`. Two views of one test don't share the service either if one of them has a `with` (c/with-level-2.mos: 4 of 6 tests fail).

**Should.** The code is wrong. `dark`, `reduced_motion`, `can_hover`, `direction`, `motion` and `theme` aren't services, so they need no level. For `clock` there is a reason to make the service again: a default implementation that reads the clock when it is made then reads the one of the view and not the one of the test (c/with-level-3.mos: 7 and 0), and 15-async.typ:383 says that it sees the entries of `with`. The specification doesn't say which of the two the test gets then.

**Correction.** The least: a level whose `with` gives no service has no default implementations of its own, so that those of the test count. About 3 lines; `with { clock }` stays as it is. Better, and a question for the language: a default implementation is made anew for a `render` only if it uses something that this `with` gives, directly or through others. About 25 lines, and the sentence: "A default implementation that uses something that the `with` of a `render` gives exists once more for what is rendered; the test itself calls the other one. Who wants one for both gives the entry to the test." A case for crates/mosaic_interp/tests/using.rs.

### 18-20.5 503 computed values that need each other are too many, and the chapter promises 1000 calls

`mosaic_interp`. crates/mosaic_interp/src/runtime.rs:229 (`stack_limit: 1 << 20`, in bytes), crates/mosaic_interp/src/exec.rs:832-841 (`go_deeper`)

06-statements.typ:270, the limit "Calls inside each other", "at least 1000": "A program can have 1000 calls of functions, lambdas and computed values active at the same time."

```python
# N computed values that use each other, and a test that reads the last one: python3 c/computed.py 503 > c/computed-503.mos
import sys
n = int(sys.argv[1])
print('component App {\n  state a = 1\n  computed c1 = a')
for k in range(2, n + 1):
    print(f'  computed c{k} = c{k - 1} + 1')
print(f'  Text("$c{n}")\n}}\ntest "t" {{ let v = render App(); expect v.text == "{n}" }}')
```

`python3 c/computed.py 503 > c/computed-503.mos; mosaic test c/computed-503.mos`.

**Happens.** `error[program.too_deep]: too many calls inside each other --> 5:17`. With 502 the test passes. `mosaic tree` shows the program with 503 and stops with 504.

**Should.** The code is wrong: it allows half of what the chapter promises.

**Correction.** 4 MiB in `Options::default`, 1 to 3 lines. The threads of tests have 16 MiB (crates/mosaic_interp/src/tools/test_run.rs:181) and the command has 128 MiB (crates/mosaic_cli/src/main.rs:26), so there is room. The test in crates/mosaic_interp/tests/rules/deep.rs should take exactly 1000 calls of each kind and accept no stop. crates/mosaic_play/src/show.rs:30 allows 512 KiB, so there it is probably fewer (not tried). 7-8.77 is about components inside each other and isn't corrected by this.

### 18-20.6 Without an `app`, nothing says that a `Router` has no route or that an event has no handler

`mosaic_check`. crates/mosaic_check/src/apps/start.rs:63-95 (asks only the properties, :81-93)

20-apps.typ:47: "Without an `app`, the program consists of one component C, with the defaults of all settings, and one window that shows `C()`"

```mosaic
component App { Column { "above"; Router() } }
```

`mosaic check c/noapp-router.mos; mosaic tree c/noapp-router.mos`.

**Happens.** `no problems`. The tree has only `Text "above"`, and `problems: none`. An event that whoever uses the component has to handle isn't noticed either: `component App { event e(); Button("send", on click => e()) }` (c/noapp-event.mos). `mosaic build --target web` makes a page of both. With a type parameter, `component App<T> { property xs: List<T> = []; "n ${xs.count}" }` (c/noapp-generic.mos), `check` finds nothing, `tree` says that it can't be shown by itself, and `build` gives `generic.missing` at std/core/collections.mos:1:1, a line of the library.

**Should.** The code is wrong. In an `app`, the same components give `route.none` and `event.unhandled` (c/app-router.mos, c/app-event.mos). Without an `app`, a property without a default already gives `app.missing` in `mosaic build` (c/noapp-property.mos).

**Correction.** `app.missing` at the component also for type parameters and for events that must be handled, and `route.none` for a `Router`. 15 to 25 lines, at the place where `app.missing` is given now: in `build` and not in `check`, because a package without an `app` gets no error (docs/design/additions.md:385).

### 18-20.7 `check` leaves out code behind a comparison of `system.platform()` although the program has a `system` of its own, and the build keeps it

`mosaic_check`. crates/mosaic_check/src/apps/reach.rs:266-278 (`is_platform` asks only the default implementation), crates/mosaic_ir/src/mono/target.rs:47-85 (`makes_another` does it for the build)

18-interop.typ:72: "Code is left out if it only runs when a comparison of `system.platform()` with a string has another result than it has on this target"; docs/design/language.md:829: "A program with its own implementation of `system` keeps everything."

```mosaic
extern swift "Sw" { func a1() }
service Phone for system {
  func platform() -> string = "ios"
  func language() -> string = "en"
}
component Home {
  consume system
  Button("x", on click { if system.platform() == "ios" { a1() } })
}
app A {
  targets { web }
  provide system = Phone()
  window Main { Home() }
}
```

`mosaic check c/own-system.mos; mosaic build c/own-system.mos --target web`.

**Happens.** `check`: `no problems`. The page for the web has the call, and by reading its app.js a click stops the program with `extern.failed`, "`a1` is a Swift function of "Sw", which can't run on the web".

**Should.** The code is wrong. It should give `extern.target`, as for the same call without the comparison: the build keeps the call, and the check leaves it out.

**Correction.** Ask in the check what the build asks. 5 to 10 lines. And a sentence in the chapter: "In a program with an implementation of `system` of its own, nothing is left out."

### 18-20.8 Five errors have no rule in the specification, and no chapter describes `asset(…)`

`spec`. crates/mosaic_check/src/body/json.rs:76, crates/mosaic_check/src/comps/rules/endless.rs:74, crates/mosaic_check/src/assets.rs:156, :169, :175, crates/mosaic_check/src/body/asset.rs:40

01-introduction.typ:37: "An added one can't be an error in a valid program.", and c-diagnostics.typ:15: "These codes are in use, but no rule of this text needs them."

```mosaic
struct A { a_b: int; aB: int }
component App { Text(json.encode(A(a_b: 1, aB: 2), names: .camel)) }
```

`mosaic check c/json-same.mos`.

**Happens.** ``error[json.same_name]: `a_b` and `aB` of `A` would both be `aB` in JSON``. Four more errors have no rule: `component.endless` (`component Loop { Column { Loop() } }`), `asset.missing` (`Image(asset("no.png"), label: "a")`), `asset.kind` (c/asset-kind.mos) and `asset.constant` (c/asset-constant.mos). `asset(…)` itself is described in no chapter, only in docs/design/language.md:94 and docs/guide/02-views.md:86.

**Should.** The specification is wrong. The errors are right and help people. But by the text all five programs are valid, so an implementation that follows the text accepts them.

**Correction.** Five rules (`#error-rule`) and a paragraph about `asset`. 10 to 20 lines.

### 18-20.9 `check`, `tree`, `test` and `build` don't say that they leave out the proofs, so a wrong `assert` gets "no problems"

`mosaic_tools`. crates/mosaic_tools/src/build/mod.rs:247 (`checked`), crates/mosaic_tools/src/prove/mod.rs:120 (only its own command asks it)

16-specs.typ:99: "A command that only runs a program or its tests may leave out the proofs, if it says so."; 17-kernels.typ:199: "While developing, an implementation may leave this out, if it says so and runs only references."; docs/design/language.md:713: "unknown, which fails the build"

```mosaic
// c/spec-wrong.mos
component App {
  Row(width: 100px) { Box(width: 60px, height: 10px); Box(width: 60px, height: 10px) }
  spec { assert forall v in self.children { v.right <= 50px } }
}

// c/kernel-half.mos
kernel half(a: int, b: int) -> int {
  reference { return (a + b) / 2 }
  impl portable { return a / 2 + b / 2 }
  verify exhaustive
}
component App { state a = 1; Button("${half(a, -2)}", on click => a += 2) }
test "the reference says 0" { let v = render App(); expect v.text == "0" }
```

`mosaic check c/spec-wrong.mos; mosaic tree c/spec-wrong.mos; mosaic build c/spec-wrong.mos --target web; mosaic prove c/spec-wrong.mos; mosaic check c/kernel-half.mos; mosaic tree c/kernel-half.mos; mosaic build c/kernel-half.mos --target web; mosaic prove c/kernel-half.mos`.

**Happens.** `check`: `no problems`. `tree`: `problems: none`. `build` makes a page and ends with 0. Only `mosaic prove` says `spec.refuted`, "`v.right <= 50px` is false for `Box`", and `kernel.refuted`, "`portable` gives -1 when `a` is 1 and `b` is -2, where the reference gives 0". No other command says that it has left out the proofs. Nothing is computed wrongly, because the interpreter, the page and the generator for C run only the reference (crates/mosaic_interp/src/compile.rs:439-440, crates/mosaic_c/src/context.rs:403).

**Should.** The code is wrong. People read `no problems` as "what I promised holds". Known is only that tests don't compare kernels (docs/work/local/look.md:246, docs/design/additions.md:938).

**Correction.** A line in `check`, `tree`, `test` and `build` if the program has an `assert` or an `impl` of a kernel: "1 promise isn't proved here: `mosaic prove`". 5 to 15 lines. A question: should `build` without `--develop` prove, and fail? Proposal: yes, because docs/design/language.md:713 says it.

### 18-20.10 A route whose view always shows a `Router` again never ends, and `check` doesn't say so

`mosaic_check`. crates/mosaic_check/src/comps/rules/endless.rs:36 (`always` doesn't follow `Router`), :74

20-apps.typ:72: "The built-in component `Router` shows the view of the current route.", and `component.endless` in appendix C

```mosaic
component Frame { Column { "frame"; Router() } }
component Home { consume router; Frame() }
app A { route "/" => Home(); window Main { Home() } }
```

`mosaic check c/router-loop.mos; mosaic tree c/router-loop.mos`.

**Happens.** `check` gives only the warning `needs.unused`, and `no problems` without `consume router`. `tree` stops with `error[program.too_deep]: too many calls inside each other --> 1:37`.

**Should.** The code is wrong. It should give `component.endless`, as for `component Loop { Column { Loop() } }`. The view of the route `/` always shows itself.

**Correction.** Follow a `Router` to the views of the routes. With several routes it is certain only if the view of each of them comes back to a `Router`; otherwise say nothing. About 10 lines. 7-8.49 is about a `let` and a function at the same place in the code.

### 18-20.11 `mosaic test` prints U+FFFD in place of line breaks, so the list of the views that there are is one long line

`mosaic_tools`. crates/mosaic_tools/src/report/snippet.rs:24, crates/mosaic_tools/src/style.rs:269-284

19-tests.typ:26, `test.not_found`: "The message lists the views that there are, with roles and labels."

```mosaic
component App { Column { Button("Send", on click => print("a\nb")); Button("Save", on click => print("x")) } }
test "a" { let v = render App(); v.find(.button, "Nothing").click() }
test "b" { panic("one\ntwo") }
```

`mosaic test c/not-found.mos`.

**Happens.** One line with replacement signs in place of the line breaks: `there is no button "Nothing". On the screen are:<U+FFFD>  button "Send"<U+FFFD>  button "Save"`, and `one<U+FFFD>two` for the `panic`. With `--json` the line breaks are there.

**Should.** The code is wrong. The message is made for several lines, and every list of views comes out like this.

**Correction.** Split at line breaks, make each line printable, and indent the lines after the first one. About 5 lines, and a golden file with a message of several lines.

### 18-20.12 `check` advises to remove the component `App`, which is what the program shows

`mosaic_check`. crates/mosaic_check/src/unused.rs:147-169 (`kept_for_nothing`)

20-apps.typ:49: "the component with the name `App`, if there is exactly one in the package", and 06-statements.typ:79, `name.unused`

```mosaic
component App { "app" }
export component Card { "card" }
```

`mosaic check c/unused-app.mos`.

**Happens.** ``warning[name.unused]: nothing in this module uses the component `App` ``, with the note "without `export`, others can't use it either" and `maybe: remove it`. But `App` is what the program shows: `mosaic tree` gives `app`.

**Should.** The code is wrong. The program is right, and who follows the advice changes what it shows. `mosaic fix` doesn't do it by itself.

**Correction.** Leave out the component that the program starts with. 3 lines, and half a sentence in 06-statements.typ:79.

### 18-20.13 Two tests that use one name for their pictures pass or fail by which of them is faster

`mosaic_interp`. crates/mosaic_interp/src/platform/pictures.rs:17-45

19-tests.typ:6: "A test has the same outcome on every machine.", :31: "Tests can't influence each other, so an implementation may run them in any order and at the same time.", :255: "If there is no such file, it is written, and the result is `true`."

```mosaic
component A { Box(width: 40px, height: 40px, background: color.accent) }
component B { Box(width: 40px, height: 20px, background: color.accent) }
test "one" { expect (render A() at (40px, 40px)).matches_picture("same") }
test "two" { expect (render B() at (40px, 40px)).matches_picture("same") }
```

`python3 c/pics.py`.

**Happens.** The script puts this program, c/picture-names/a.mos, into 40 new folders and runs `mosaic test` three times in each. In one run of the script `two` failed all three times in 21 folders; in 9 the first run passed and then `two` failed; in 7 the first run passed and then `one` failed; in 3 `one` failed all three times. Other runs of the script give other numbers. Which picture is kept depends on which test is faster. Nothing says that two tests use one file.

**Should.** The code is wrong, and the specification lets it happen. Two tests that share a file influence each other. This happens easily when a test is copied.

**Correction.** An error that names both tests if two tests of a folder use one name. About 30 lines, while the tests run, because the name can be computed. And the sentence: "Two tests can't use the same name."

### 18-20.14 A test that calls a service and reads it at once sees it before its `watch` has run

`mosaic_interp`. crates/mosaic_interp/src/runtime/tests.rs:152-163 (`leave_test` runs for what a view offers), crates/mosaic_interp/src/exec/slow.rs:59-60, :121-128 (`ReadService` and `CallService` don't call it)

19-tests.typ:17: "If it changes something itself, such as through a function of a service, that is the cause of a turn before the next thing that it does with the program, and before the end."

```mosaic
service store {
  state n = 0
  state double = 0
  watch n { double = n * 2 }
  func up() { n += 1 }
}
component App { consume store; "${store.double}" }
test "read at once" { store.up(); expect store.double == 2 }
test "read after a look at the view" {
  let v = render App()
  store.up()
  let _ = v.text
  expect store.double == 2
}
test "read with a view, but without a look at it" {
  let v = render App()
  store.up()
  expect store.double == 2
}
```

`mosaic test c/service-watch.mos`.

**Happens.** The first and the third test fail with `left: 0`, `right: 2`. The second one passes. So the `watch` runs before the test looks at a view, but not before it reads the service. A `mount` that waits is the same: with `service store { state n = 1; mount { n = 10 } }` a test reads 1 until there is a click or another `render` (c/service-mount-2.mos).

**Should.** The code is wrong. Reading a service is something that the test does with the program. As it is, a service with a `watch` can't be tested alone.

**Correction.** Before a test reads a service or calls one, let the turn run that is due, also for a `mount` that waits. 5 to 10 lines. The other way is a sentence that reading a service doesn't count. The first is better.

### 18-20.15 `type` adds to the old text if the program uses Ctrl+A or Cmd+A itself

`mosaic_interp`. crates/mosaic_interp/src/testing/hands.rs:325-332 (`fill`)

19-tests.typ:222, `f.type(s)`: "gives it the focus, selects all of its text, and types `s` over it"

```mosaic
component App {
  state s = "old"
  Column(on key(k) { return k.shortcut("a") }) { TextInput(label: "f", value: bind s) }
}
test "types over it" { let v = render App(); v.find(.text_field, "f").type("new"); expect v.find(.text_field, "f").value == "new" }
```

`mosaic test c/type-keys.mos`.

**Happens.** `left: "oldnew"`, `right: "new"`. `type` presses the shortcut with `a`. The handler around the field takes it, so nothing is selected.

**Should.** The code is wrong. The chapter says what `type` does to the text, and nothing about a shortcut. In a program that uses this shortcut, `type` adds to the old text.

**Correction.** Select the text directly. 5 lines.

### 18-20.16 `focus()` and `type()` do nothing in a view with `inert`, and don't say so

`mosaic_interp`. crates/mosaic_interp/src/testing/tree.rs:463-469 (`can_focus` asks for `disabled`, not for `inert`)

19-tests.typ:221: "The view gets the focus as from code. If it can't have it, that is `test.gone`", and 13-input.typ:71: "it is never hit, never has the focus"

```mosaic
component App {
  state s = "old"
  Column(inert: true) {
    TextInput(id: "f", label: "f", value: bind s)
    Button("b", id: "b", on click => print("clicked"))
  }
}
test "focus" { let v = render App(); v.by_id("b").focus(); print("focused: ${v.by_id("b").focused}"); expect false }
test "type" { let v = render App(); v.by_id("f").type("new"); expect v.by_id("f").value == "new" }
test "click" { let v = render App(); v.by_id("b").click() }
```

`mosaic test c/inert-focus.mos`.

**Happens.** `focus()` and `type("new")` do nothing and say nothing: `focused` is false, and the value stays `old`. `click()` gives `test.gone`.

**Should.** The code is wrong. All three should give `test.gone`.

**Correction.** Ask for `inert` there too. 3 lines and a case.

### 18-20.17 After a drag of 300ms, the clock of the test is at 299.99999999999994 ms

`mosaic_interp`. crates/mosaic_interp/src/testing/hands.rs:234-237 (`over / steps`, added 19 times)

19-tests.typ:223, `f.drag(by: p, over: d)`: "before each of them the clock goes on by an equal part of `d`"

```mosaic
component App {
  consume clock
  state done = false
  mount { await clock.sleep(300ms); done = true }
  Box(id: "b", width: 40px, height: 40px, on drag(p) { }) { "$done" }
}
test "a drag of 300ms" {
  let clock = TestClock()
  let v = render App() with { clock }
  v.by_id("b").drag(by: Point(10px, 0px), over: 300ms)
  print("${clock.now().since(Instant(0.0)) / 1ms}")
  expect v.text == "true"
}
```

`mosaic test c/drag-time.mos`.

**Happens.** The test fails with `left: "false"`. After the drag the clock is at 299.99999999999994 ms, so what waits for 300ms hasn't run.

**Should.** The code is wrong. After a drag of 300ms, 300ms have passed.

**Correction.** Step k ends at the start + `over` × k / steps. 4 lines.

### 18-20.18 `with { theme: Big, dark: true }` shows the light form of the theme

`mosaic_interp`. crates/mosaic_interp/src/runtime/theme.rs:101-108 (`window_pile`: a theme that is given covers what `dark` says), crates/mosaic_ir/src/stacks.rs:116-120

19-tests.typ:99: "`dark`, `reduced_motion`, `can_hover`, `direction` and `motion` can be given too.", and "`theme` sets the theme."

```mosaic
theme Big { space { md = 99px } }
component App { Text("${space.md / 1px} $dark") }
test "both" { let v = render App() with { theme: Big, dark: true }; expect v.text == "99 true" }
test "only dark" { let v = render App() with { dark: true }; expect v.text.ends_with("true") }
```

`mosaic test c/theme-dark.mos`.

**Happens.** The test `both` fails with `left: "99 false"`, `right: "99 true"`: `dark: true` has no effect, and nothing says so. `with { theme: Big.dark }` gives `99 true` (c/theme-dark-2.mos). `dark: true` alone gives it too if `Big` is the theme of the app (c/app-theme-dark.mos).

**Should.** The code is wrong. Both entries are allowed together. A picture that should show a theme in the dark shows its light form.

**Correction.** Take the form of the theme that `dark` says, unless the theme says `look.dark` itself. About 6 lines. Or `test.with` for both together.

### 18-20.19 A `match` whose guard asks `system.platform()` gets an error for code that never runs on that target

`mosaic_check`. crates/mosaic_check/src/apps/reach.rs:389-399, :434-445, crates/mosaic_ir/src/mono/target.rs:211-222

18-interop.typ:72: "blocks of an `if` or a `match`, and the right side of `&&` and `||`"

```mosaic
extern c "a.h" { pure func beep() -> int }
func f(n: int) -> int needs { system } {
  return match n {
    case 1 if system.platform() == "linux" => beep()
    case _ => 0
  }
}
component App { consume system; Button("a", on click { print("${f(1)}") }) }
app Small { id = "com.example.a"; targets { web }; window Main { App() } }
```

`mosaic check c/guard-reach-func.mos`.

**Happens.** `extern.target`: "the app calls `beep`, which is written in C and can't run on `web`". The same for a `match` in a view (c/guard-reach.mos). With `if n == 1 && system.platform() == "linux"` the program is accepted (c/guard-reach-if.mos).

**Should.** The code is wrong. This arm of the `match` only runs on Linux. The message advises to ask `system.platform()`, and the program does that.

**Correction.** Leave out an arm whose guard is known to be false, in the check and in the build. About 10 lines.

### 18-20.20 The time of `check` grows with the square of the number of names in a function

`mosaic_check`. crates/mosaic_check/src/checker.rs:434 (facts are followed as soon as any type with a condition exists; std/ui/theme.mos:12, :14 and :16 have three), crates/mosaic_check/src/body/proof.rs:165-173, crates/mosaic_check/src/refine/facts.rs:64-74, :143-150, crates/mosaic_check/src/refine/look.rs:81-111

No sentence of the specification: how long `mosaic check` takes for a function with many names. It was found while the limits of appendix D were tried.

```python
# N names in one function: python3 c/lets-sum.py 4000 > c/lets-sum.mos
import sys
n = int(sys.argv[1])
print('func f(i: int) -> int {')
for k in range(n):
    print(f'  let a{k} = i + {k}')
print(f'  return a{n - 1}\n}}\ncomponent App {{ "${{f(1)}}" }}')
```

`python3 c/lets-sum.py 4000 > c/lets-sum.mos; mosaic check c/lets-sum.mos; python3 c/lets-time.py`.

**Happens.** The time grows with the square of the number of names, also if every name is used. With 500, 1000, 2000 and 4000 names it takes 0.07, 0.15, 0.46 and 1.60 s of the processor. With `dde63942`, before the library had types with a condition, it took 0.06 to 0.07 s for all four, and 0.08, 0.17, 0.53 and 1.84 s with `type Positive = int where self > 0` in front. 40 functions with 100 names each take 0.09 s. Measured under limits, the best of three runs each; times vary.

**Should.** The code is wrong. An editor checks the program again after each change, so a long function makes it slow, also in a program that has no type with a condition.

**Correction.** A new name is in no older fact, so `has_value` only has to add it. And `mentions` can ask the mask first (crates/mosaic_check/src/refine/look.rs:76). 6 to 10 lines.

### 18-20.21 The certain fix for `try f()` in a test leads into the next error

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/expr.rs:305-343 (:334)

19-tests.typ:10: "Its block is the body of an `async` function without parameters and result"

```mosaic
func f() -> Result<int, string> = .ok(1)
test "a" { let x = try f(); expect x == 1 }
```

`mosaic check c/try-in-test.mos; mosaic fix c/try-in-test.mos`.

**Happens.** `syntax.try` with a certain fix that writes `let x = f()?`. After `mosaic fix` the program has ``error[try.type]: `?` returns the error, and this function has no result``.

**Should.** The code is wrong. A certain fix must not lead to another error.

**Correction.** In a test and in a function without a result, give no certain fix, and name `match` in a note. 3 to 6 lines.

### 18-20.22 The certain fix for `use shared/lib { Card }` writes an import that can't be read

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/import.rs:238-272

03-grammar.typ:134-135, `Import`: the path, and then the names in `.{…}`

```mosaic
use shared/lib { Card }
component App { Card() }
```

`mosaic check c/use-module.mos; mosaic fix c/use-module.mos`.

**Happens.** `syntax.import`, "imports are written `import folder.file.{Name}`", with a certain fix that writes `import shared.lib { Card }`, and `syntax.unexpected`, "expected a new line after this declaration, but found `{`". After `mosaic fix` the second error is left, and it says nothing about how to go on.

**Should.** The code is wrong. The fix should write `import shared.lib.{Card}`, as the message itself says.

**Correction.** Take the names in braces along. About 5 lines.

### 18-20.23 `n: int where self != 0` is turned into a second parameter, `self: where`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/func.rs:400-408, :412-457

03-grammar.typ:163, `Param`: `name TypeNote Default?`. A condition with `where` stands only behind the type of a `type`, 03-grammar.typ:197.

```mosaic
func half(n: int where self != 0) -> int { return 10 / n }
component App { "${half(2)}" }
```

`mosaic check c/half.mos; mosaic fix c/half.mos`.

**Happens.** Three errors: `syntax.missing_comma`, `syntax.parameter` ("the type follows the name: `self: where`", with a certain fix) and `syntax.unexpected`. `mosaic fix` writes `func half(n: int, self: where != 0) -> int { return 10 / n }`, which nobody meant.

**Should.** The code is wrong. One error should say how this is written: `type NonZero = int where self != 0`, and then `n: NonZero`.

**Correction.** Notice `where` after the type of a parameter, and go on behind the condition. About 8 lines.

## Small

### 18-20.24 What a component sees at the start depends on the number of windows

`mosaic_interp`. crates/mosaic_interp/src/runtime/windows.rs:112-116, :125-139

20-apps.typ:109: "all windows are opened when the program starts, in order. This is the first turn."

```mosaic
service shared {
  state n = 0
  state doubled = 0
  func add() { n += 1 }
  watch n { doubled = n * 2 }
}
async func load() -> int needs { shared } { shared.add(); return 1 }
component Loads { consume shared; async computed x = load(); "loads ${x.value ?? 0}" }
component Second {
  consume shared
  state at_start = shared.doubled
  "at the start $at_start, now ${shared.doubled}"
}
app A {
  window One { Loads() }
  window Two { Second() }
}
```

`mosaic tree c/two-windows-async.mos`.

**Happens.** The second window shows `at the start 2, now 2`. With both components in one window it is `at the start 0, now 2` (c/one-window-async.mos). Each window has a turn of its own, so a `watch` of the first one runs before the second one is made.

**Should.** The code is wrong. What a component sees at the start shouldn't depend on the number of windows.

**Correction.** Open all windows in one turn. About 10 lines.

### 18-20.25 The table of codes marks no warning as one, and lists names that aren't codes

`spec`. spec/diagnostics.py:65-69, :103-111 (`in_design`), :131 (`others`), :140-144

c-diagnostics.typ:15: "These codes are in use, but no rule of this text needs them.", and :7: "An error means that the program isn't valid; a warning doesn't."

```mosaic
component App { state a = true; if (a) { "x" } }
```

`mosaic check c/parens.mos; mosaic check c/never.mos; mosaic check c/overridden.mos`.

**Happens.** `warning[syntax.parens]`. The table of these codes, spec/src/generated/codes.typ, has 176 rows, and none of them is marked as a warning, though `syntax.parens`, `style.never` (c/never.mos) and `style.overridden` (c/overridden.mos) are warnings. Of the 120 rows "Only in the design", about 60 are no codes: 13 names of files such as `app.css` and `run.rs`, 15 tokens such as `color.accent`, and functions such as `json.encode` and `router.push`. A part of this is known: docs/work/local/site.md:770.

**Should.** The specification is wrong. Nobody can see in it what is an error, and it has names that no command ever shows.

**Correction.** `others = sorted(set(crates) - errors - stops)`, 1 line, and whether it is a warning as the crates say it, about 8 lines.

### 18-20.26 For an `async` function of another language, the error stands at the declaration and not at the call

`mosaic_interp`. crates/mosaic_interp/src/foreign.rs:121-135

01-introduction.typ:39: "It then ends with a code, a message and the place in the source that caused it.", and 19-tests.typ:29, `test.outside`

```mosaic
extern js "x" version "1" {
  async func later() -> int
  func now() -> int
}
test "async" { let a = await later(); expect a == 1 }
test "not async" { expect now() == 1 }
test "http" { let r = await http.get("https://example.com"); expect r is .ok(_) }
```

`mosaic test c/foreign-async-test.mos`.

**Happens.** For the `async` function the error stands at its declaration, 2:14. For the other one it stands at the call, 6:27. For `http.get` it stands in the library, std/core/services.mos:116:24, and at the name of the test.

**Should.** The code is wrong. The place that caused it is the call.

**Correction.** Give the place of the call along, as for a function that isn't `async`. 5 lines.

### 18-20.27 The message for a constant of a library calls it a function

`mosaic_interp`. crates/mosaic_interp/src/foreign.rs:86-103

18-interop.typ:93: "`const` declares a value of the library."

```mosaic
extern c "sqlite3.h" link "sqlite3" { const SQLITE_OK: int }
test "a constant" { expect SQLITE_OK == 0 }
```

`mosaic test c/foreign-const.mos`.

**Happens.** "`SQLITE_OK` is a C function of "sqlite3.h", which can't run here. Build the program to use it, or replace what calls it".

**Should.** The code is wrong. It is a constant, and nothing calls it.

**Correction.** "`SQLITE_OK` is a C constant of "sqlite3.h", which can't be read here", and "replace what uses it". 4 lines.

### 18-20.28 `test.waits` stands at the name of the test and not at the `await`, and doesn't say that the clock stands still

`mosaic_interp`. crates/mosaic_interp/src/runtime/tests.rs:141-146

19-tests.typ:28, `test.waits`: "The test waits for something that never happens, such as a clock that nobody advances."

```mosaic
component App { "a" }
test "a clock that nobody moves" {
  let clock = TestClock()
  let v = render App()
  await clock.sleep(1s)
  expect v.text == "a"
}
```

`mosaic test c/waits.mos`.

**Happens.** The error stands at the name of the test, 2:6, and says "the test waits for something that never happens".

**Should.** The code is wrong. The place is the `await` in line 5, and the message should give the reason that the chapter names: nobody advances the clock.

**Correction.** The place of the `await`, and "nobody advances the clock that this waits for" if it is a clock. About 10 lines.

### 18-20.30 `mosaic build --target linux`, for an app that isn't made for `linux`, gives no code and no place

`mosaic_tools`. crates/mosaic_tools/src/build/mod.rs:310-317

20-apps.typ:118, `app.target`: "or a build is asked for a target that the app doesn't list"

```mosaic
component Home { "a" }
app A { targets { web }; window Main { Home() } }
```

`mosaic build c/build-target.mos --target linux`.

**Happens.** "error: the app isn't made for `linux`", and below it "Its `targets` are `web`. Add `linux` if it should run there." There is no code and no place.

**Should.** The code is wrong. The rule has a code, and the place is the list of targets.

**Correction.** Give the message as a diagnostic at `targets`. 5 lines. Or take the half sentence out of the rule, because it is about a command and not about a program.

### 18-20.31 An empty list of `targets` means all targets

`mosaic_check`. crates/mosaic_check/src/apps/targets.rs:43-80, crates/mosaic_tools/src/build/mod.rs:303

20-apps.typ:116: "`targets { … }` lists the targets that the app is made for", "Without it, these are all."

```mosaic
component Home { "a" }
app A { targets { }; window Main { Home() } }
```

`mosaic check c/targets-none.mos`.

**Happens.** `no problems`. The empty list means all targets.

**Should.** The code is wrong. An empty list does the opposite of what it says.

**Correction.** `app.target` for an empty list, 4 lines, and the words "or the list is empty" in the rule, 20-apps.typ:118.

### 18-20.32 A window can have a negative size

`mosaic_check`. crates/mosaic_check/src/apps/windows.rs:113-145

20-apps.typ:101-102, `width`, `height`, `min_width` and `min_height`, and :107, `app.window`

```mosaic
component Home { "a" }
app A { window M(width: -10px, height: 100px) { Home() } }
```

`mosaic check c/min-window.mos; mosaic tree c/min-window.mos`.

**Happens.** `no problems`. The tree is `A 0x100` with a text that is 0px wide, and `problems: none`. With `width: 100px, height: 0px, min_width: -10px` it is `A 100x0` (c/min-window-2.mos).

**Should.** The code is wrong. A window with a negative size is always a mistake, and it can be seen while checking, because the arguments are constant. The rule lacks the case too.

**Correction.** `app.window` for a size that isn't above 0 and for a minimum below 0. 4 to 8 lines, and the words in the rule.

### 18-20.33 Four rules lack a case that the checker rightly refuses

`spec`. crates/mosaic_check/src/apps/app.rs:352-353, crates/mosaic_check/src/body/test.rs:285-293, crates/mosaic_check/src/apps/explore.rs:84-110, crates/mosaic_check/src/comps/platform.rs:83-92

Four rules that lack a case: 20-apps.typ:45 (`app.provide`), 19-tests.typ:107 (`test.with`), 19-tests.typ:272 (`explore.target`), 18-interop.typ:248 (`platform.impl`)

```mosaic
// c/provide-twice.mos
component Home { "a" }
app A { provide clock = TestClock(); provide clock = TestClock(); window M { Home() } }

// c/test-with-twice.mos
component App { "a" }
test "t" with { dark: true, dark: false } {
  let v = render App()
  expect v.text == "a"
}

// c/explore-box.mos
explore Box { vary dark in [true, false] }

// c/explore-generic.mos
component Card<T> { property n: int = 0; "a $n" }
explore Card { vary n in [1, 2] }

// c/impl-terminal.mos
platform Chart {
  property url: string = ""
  impl web "./chart.js"
  impl terminal "./chart.js"
}
component App { Chart(url: "a") }
```

`mosaic check c/provide-twice.mos; mosaic check c/test-with-twice.mos; mosaic check c/explore-box.mos; mosaic check c/explore-generic.mos; mosaic check c/impl-terminal.mos`.

**Happens.** `app.provide`: "`clock` is there twice". `test.with`: "`dark` is given twice". `explore.target`: "`Box` is built in, and `explore` makes variants of a component of the program", and "nothing says which types `Card` should have". `platform.impl`: "a terminal has no views of its own, so there is nothing to implement", though `terminal` is a target.

**Should.** The specification is wrong. All five errors are right, but the rules don't have these cases, so by the text the programs are valid.

**Correction.** Half a sentence in each rule: "or a service that was given before"; "or it appears twice"; "isn't a component of the program, or it has type parameters"; "isn't a target or is `terminal`". 4 lines.

### 18-20.34 The table of the services in a test says that `share` gives `false`, and it gives `.cancelled`

`spec`. std/core/services.mos:207, :219

19-tests.typ:41, the table of the services in a test: `notifications` and `share`: "nothing happens, and the result is `false`"

```mosaic
component App { "a" }
test "share" {
  let sent = await share.send("a text")
  expect sent == .cancelled
}
```

`mosaic test c/share-table.mos`.

**Happens.** The test passes. `share.send` gives a `ShareResult` and not a `bool`.

**Should.** The specification is wrong. The library was changed, and this row wasn't.

**Correction.** "nothing happens; `notifications` gives `false`, and `share.send` gives `.cancelled`". 1 line.

### 18-20.35 A `secure` field shows one `•` for each grapheme cluster, and the chapter says for each character

`spec`. crates/mosaic_interp/src/testing/tree.rs:223-226

19-tests.typ:236: "one `•` for each character of a `secure` one"

```mosaic
component App { state s = ""; TextInput(label: "p", value: bind s, secure: true) }
test "one for each" {
  let v = render App()
  v.find(.text_field, "p").type("a\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}e\u{301}")
  expect v.find(.text_field, "p").value == "•••"
}
```

`mosaic test c/secure-escaped.mos`.

**Happens.** The test passes: three signs for an `a`, a picture of a family that consists of five characters, and an `e` with an accent that consists of two. That is one for each grapheme cluster. One for each character would be eight.

**Should.** The specification is wrong. The code is better, because people see one sign for each thing that they have typed.

**Correction.** "one `•` for each grapheme cluster". One word.

### 18-20.36 language.md and chapter 20 differ in what a file without an `app` shows

`docs`. crates/mosaic_check/src/apps/start.rs:73-77, crates/mosaic_check/src/themes/app.rs:98

docs/design/language.md:810: "A file with no `app` runs its only exported component, or the one called `App`.", against 20-apps.typ:49-50, where the component `App` comes first; docs/design/language.md:811: "Without the second, the first is for both.", against 20-apps.typ:35: "made from `terminal_theme`"

```mosaic
component App { "first" }
export component Other { "second" }
```

`mosaic tree c/two-apps.mos`.

**Happens.** It shows `first`, as the chapter says. By the order in language.md it would be `second`.

**Should.** The design document is wrong, against the rule that it wins. With the order of the chapter, a new `export` doesn't change what the program shows. In the second sentence the chapter is clearer: without `terminal_dark_theme`, the dark form of `terminal_theme` is used.

**Correction.** First: "A file with no `app` runs the component called `App`, or else its only exported one." Second: "Without the second, the dark form of the first is used." 2 lines. docs/design/themes.md:312 and :986 propose to remove `terminal_dark_theme`. Then the second sentence goes away with it.

### 18-20.37 Tests leave out what is `inert`, and a layer isn't part of a label, and the chapter lacks both

`spec`. crates/mosaic_interp/src/testing/tree.rs:79-84, :201-208

19-tests.typ:182: "Left out are nodes with `hidden`, those that a `layout` hides, those on their way out, all nodes inside of these, and everything behind a modal layer.", :199, the label, and :201: "only controls are items"

```mosaic
// c/inert-text.mos
component App { Button("Save", inert: true, on click => print("x")) }
test "a" { let v = render App(); print("[${v.text}] [${v.spoken.join(" | ")}]"); expect v.has(.button, "Save") }

// c/label-layer.mos
component App { Button(on click => print("x")) { "a"; Layer(z: 1) { Text("tip") } } }
test "a" { let v = render App(); print("[${v.text}] [${v.spoken.join(" | ")}] [${v.find(.button).label}]"); expect false }
```

`mosaic test c/inert-text.mos; mosaic test c/label-layer.mos`.

**Happens.** First program: `[] []`, and the button isn't found, so a view with `inert` is left out too. Second program: `text` has the lines `a` and `tip`, `spoken` is `a, button | tip`, and the label is `a`. So what is in a layer isn't part of the label, and is an item of its own.

**Should.** The specification is wrong. The code does what 13-input.typ:71 says about `inert`, and what it does with a layer is good. These sentences lack both.

**Correction.** 19-tests.typ:182: "nodes with `hidden` or `inert`". 19-tests.typ:199: "What is in a `Layer` inside isn't part of the label, and is an item of its own." 2 lines.

### 18-20.38 `across theme in […]` works and the chapter lacks it, and an empty list after `vary` is accepted

`spec`. crates/mosaic_check/src/apps/explore.rs:27-33, :183-191, :335 (the note)

19-tests.typ:269: "`p` is a property of the component, a token as in `theme.color.accent`, an input of the theme's look as in `theme.look.hue`, `self.width` or `self.height`, or one of `dark`, `direction`, `reduced_motion` and `can_hover`.", and :264: "Make a variant for each value of the list `xs`."

```mosaic
component Card { property n: int = 0; "a $n" }
theme Red { color { accent = #ff0000 } }
explore Card { across theme in [Base, Red]; vary n in [] }
```

`mosaic check c/explore-forms.mos`.

**Happens.** `no problems`. `theme` works after `across`, and the sentence lacks it. An empty list is accepted, and nothing says what it means. The note of `explore.target` (c/explore-hue.mos) lists `theme`, but no input of the look, though `vary theme.look.hue in [20, 200]` works (c/explore-hue-right.mos).

**Should.** The specification is wrong about `theme`. The code is wrong about the empty list, which gives no variant at all, and about the note.

**Correction.** In the sentence "or `theme`", and "a constant list that isn't empty". An error for an empty list and the missing words in the note, 4 lines in `mosaic_check`.

### 18-20.39 `wasm` also takes handles and dimensions such as `px`, and the chapter names neither

`spec`. crates/mosaic_check/src/externs/border.rs:35 (`crosses`), asked by crates/mosaic_check/src/externs/block.rs:294-302 (`border`)

18-interop.typ:145: "`wasm` has numbers and `bool`; its `string` and `Bytes` are an address and a count"

```mosaic
extern wasm "./f.wasm" {
  type Handle = "Handle"
  struct P { x: int }
  func make() -> Handle
  func use(a: Handle)
  func size(a: px) -> px
  func list(a: List<int>) -> int
  func text(a: string) -> string
  func color(a: Color)
  func pair(a: (int, int))
  func maybe(a: int?)
  func point(a: P)
  func letter(a: char)
}
```

`mosaic check c/wasm-types.mos`.

**Happens.** `make`, `use`, `size` and `text` are accepted. The other six get `extern.type`: `List<int>`, `Color`, `(int, int)`, `int?`, a struct and `char` can't go to WebAssembly. The sentence has neither handles nor dimensions.

**Should.** The specification is wrong about `px`, which is a number for the other language. For a handle, nothing says what a function in WebAssembly gets.

**Correction.** "`wasm` has numbers, also dimensions, and `bool`". Handles are a question: either a sentence about how they cross, or `extern.type` until a generator can do it, 2 lines. Proposal: the second.

### 18-20.40 `out` also takes `px`, `Color`, `Duration` and `Ratio`, and the chapter names none of them

`spec`. crates/mosaic_check/src/externs/block.rs:412-419

18-interop.typ:91, `extern.out`: "for a type that isn't a number, `bool`, `char`, a handle, an optional handle, or a struct of the block", and :129, `List<T>` in C: "for numbers"

```mosaic
extern c "a.h" {
  struct P { x: int }
  func a(out x: px) -> int
  func b(out x: Color) -> int
  func c(out x: Duration) -> int
  func d(out x: Ratio) -> int
  func e(out x: string) -> int
  func f(out x: List<int>) -> int
  func g(out x: P) -> int
  func h(x: List<px>) -> int
  func i(x: List<Color>) -> int
  func j(x: List<P>) -> int
  func k(x: List<bool>) -> int
}
```

`mosaic check c/out-types.mos`.

**Happens.** `a` to `d`, `g` and `h` are accepted, so `out` also takes `px`, `Color`, `Duration` and `Ratio`, and a list can have a dimension. Refused are `out x: string`, `out x: List<int>`, `List<Color>`, `List<P>` and `List<bool>`.

**Should.** The specification is wrong. The code is right: all four are plain values in C.

**Correction.** "a number, a dimension, `Color`, …" in both places. Half a sentence. The branch `local/foreign` changes the same rule, but doesn't add these types.

### 18-20.41 A version "banana", an empty name of a library and a `pure` function for `close` are accepted

`mosaic_check`. crates/mosaic_check/src/externs/options.rs:114-116, :189, :201, crates/mosaic_check/src/externs/block.rs:469-472

18-interop.typ:42: "If the name of the library starts with `./`, it is a file", :49, `version`, :68, `extern.version`, and :172, `extern.close`

```mosaic
// c/version-banana.mos
extern js "x" version "banana" { func a() }

// c/version-empty.mos
extern js "x" version "" { func a() }

// c/empty-names.mos
extern js "" version "1" { func a() }
extern c "" link "" { func b() }
extern rust "" version "1" features "" { func c() }

// c/close-pure.mos
extern c "a.h" {
  type H = "h*" close: shut
  func open() -> H
  pure func shut(h: H)
}
```

`mosaic check c/version-banana.mos; mosaic check c/version-empty.mos; mosaic check c/empty-names.mos; mosaic check c/close-pure.mos`.

**Happens.** `no problems` for all of them, and for `extern js "../up.js" { func a() }` (c/up-file.mos).

**Should.** The code is wrong about the four files. A version that isn't one and an empty name are only noticed by the tools of the other language. A call of a `pure` function may be left out (18-interop.typ:88), so the handle might never be closed. For `../` the code is right, and the specification lacks it.

**Correction.** `extern.version` for a version that doesn't begin with a digit, and an error for empty names, about 8 lines. `extern.close` for a `pure` function, 3 lines. "`./` or `../`" in 18-interop.typ:42.

### 18-20.42 Four limits for types in an `extern` block stand in no sentence

`spec`. crates/mosaic_check/src/externs/block.rs:274-283, :294-317

18-interop.typ:146: "A `struct` in an extern block has the name, the fields and the order of fields of the foreign one. Its fields have types from this table.", :148, `extern.type`, and the rows of the table for a struct, a function and a `Result`

```mosaic
// c/generic-struct.mos
struct Box2<T> { value: T }
extern js "x" version "1" { func a(a: Box2<int>) }

// c/generic-struct-inside.mos
extern js "x" version "1" { struct Gen<T> { x: T } }

// c/func-in-struct.mos
struct WithFunc { f: () -> int }
extern js "x" version "1" {
  func a(a: WithFunc)
  func b(f: (() -> int) -> int)
  func c(a: Result<int, string>)
  func d(a: List<() -> int>)
  func e(a: Map<string, int>)
  func f(a: Set<int>)
}
```

`mosaic check c/generic-struct.mos; mosaic check c/generic-struct-inside.mos; mosaic check c/func-in-struct.mos`.

**Happens.** `extern.type` for all but `e` and `f`: "a struct with type arguments isn't one type for others", "a struct of a library has no type parameters", "a function can only be an argument or a result, not a part of something", "a `Result` is only for what a function gives back".

**Should.** The specification is wrong. It has no sentence for these four cases. The code is right.

**Correction.** Three sentences after 18-interop.typ:146: "It has no type parameters, and a struct with type arguments can't cross." "A function value is a parameter or a result, and not a part of another type." "A `Result` is only the result of a function."

### 18-20.43 A parameter that is an `async` function is accepted, and nothing says what the other language gets

`mosaic_check`. crates/mosaic_check/src/externs/block.rs:294-302

18-interop.typ:105-107: "When the foreign code calls such a function value f", "f runs at once, as a part of the turn, and gives its result"

```mosaic
extern js "x" version "1" { func each(f: async (int) -> int) }
extern rust "x" version "1" { func each2(f: async (int) -> int) }
```

`mosaic check c/async-callback.mos`.

**Happens.** `no problems`, for `js` and for `rust`. Nothing says what happens when foreign code calls a function value that is `async`. It can't give its result at once.

**Should.** The code is wrong, as long as the chapter doesn't say what the other language gets.

**Correction.** This is a question. Proposal: refuse it with `extern.type`, 3 lines. The other way is two sentences: in `js` the call gives a promise, and the other languages have no such parameter.

### 18-20.44 `system.platform() != web` with a constant isn't known while checking, and with `"web"` it is

`mosaic_check`. crates/mosaic_check/src/apps/reach.rs:295-300, crates/mosaic_ir/src/mono/target.rs:182-187

18-interop.typ:72: "a comparison of `system.platform()` with a string"

```mosaic
const web = "web"
extern swift "Sw" { func a1() }
component Home {
  consume system
  Button("x", on click { if system.platform() != web { a1() } })
}
app A { targets { web }; window Main { Home() } }
```

`mosaic check c/web-const.mos`.

**Happens.** `extern.target`: "the app calls `a1`, which is written in Swift and can't run on `web`". With `"web"` written out, the program is accepted.

**Should.** The code is wrong. The value of a constant is a string too, and it is known while checking.

**Correction.** Follow a constant to its value, 3 lines in each of the two places. Or write "with a string in quotes" in the chapter.

### 18-20.45 `matches_picture("golden/card")` fails until somebody makes the folder

`mosaic_interp`. crates/mosaic_interp/src/platform/pictures.rs:18-26, :48-53

19-tests.typ:254: "compares it with the file `name.png` in the folder of the module"

```mosaic
component App { Box(width: 10px, height: 10px, background: #ff0000) }
test "a folder" { let v = render App(); expect v.matches_picture("golden/card") }
```

`mosaic test c/picture-folder/a.mos`.

**Happens.** `test.outside`: "the picture "golden/card" can't be compared: No such file or directory (os error 2)". With the folder there, it passes. The names `"../one"` and `""` are refused with "can't be the name of a picture". A window of 0 by 0 writes a picture without pixels and passes (c/picture-zero/a.mos).

**Should.** The code is wrong. The name is allowed, and only the folder isn't there yet. The chapter doesn't say which names are allowed.

**Correction.** Make the folder before the picture is written, 2 lines, and a sentence: "The name can begin with folders, as in `golden/card`, and has no `..`."

### 18-20.46 `role: .generic` counts as if no role was given, and the chapter can be read in another way

`spec`. crates/mosaic_interp/src/testing/tree.rs:152-171 (`role`)

19-tests.typ:188, the table of roles: any with `role`: "that one, but `.generic` counts as none"

```mosaic
component App {
  Column {
    Row(role: .generic, on click => print("x")) { "one" }
    Row(role: .generic, label: "a label") { "two" }
    Text("three", role: .generic)
  }
}
test "roles" {
  let v = render App()
  expect v.has(.button)
  expect v.has(.group)
  expect v.has(.text, "three")
}
```

`mosaic test c/generic-role.mos`.

**Happens.** The test passes: the first row is a button, the second one a group, and the text a text. So with `.generic` the role is the one that the view has without `role`.

**Should.** The specification is wrong. "Counts as none" can be read as "has no role", and then these views couldn't be found by a role.

**Correction.** "that one; `.generic` counts as if no `role` was given, so the rows below decide". Half a sentence.

### 18-20.47 A handler of `render` that assigns to a `var` of the test gets a message that doesn't fit

`mosaic_check`. crates/mosaic_check/src/body/place.rs:650-654

19-tests.typ:97: "No handler is needed for events, also not for those that the component demands."

```mosaic
component Counter { event add(by: int); Button("more", on click => add(by: 2)) }
test "a handler with a var" {
  var n = 0
  let v = render Counter(on add(by) { n += by })
  v.find(.button).click()
  expect n == 2
}
```

`mosaic check c/render-event.mos`.

**Happens.** `assign.target`: "this is a fact, which the program can't change, so nothing can be assigned to it".

**Should.** The code is wrong. The handler can't change a `var` of the test, that is right. But the message doesn't fit a `var`, and doesn't say what works: `v.events` has what the component has sent (c/render-event-right.mos).

**Correction.** In a handler of a `render`: "a handler can't change a `var` of the test; what the component has sent is in `v.events`". About 4 lines.

### 18-20.48 The content of a window can't have `state` or `consume`, and the chapter compares it with the body of a component

`spec`. crates/mosaic_syntax/src/parser/system.rs:435-442

20-apps.typ:95: "The content is a view block, like the body of a component without properties."

```mosaic
component Home { property n: int = 0; "a" }
app A { window Main { state n = 1; Home(n: n) } }
```

`mosaic check c/window-state.mos`.

**Happens.** `syntax.misplaced`: "`state` belongs directly in a component or service". The same for `consume` (c/window-consume.mos). A `for` gives `component.root` (c/window-for.mos).

**Should.** The specification is wrong. The body of a component can have `state` and `consume`, and the content of a window can't. The code is right.

**Correction.** "The content is a block with one root view. `state` and `consume` belong in a component." 1 line.

### 18-20.49 A call of a function of a trait counts as a call of all its implementations, and the chapter doesn't say so

`spec`. crates/mosaic_check/src/apps/reach.rs:400-408

18-interop.typ:72: ""Can be reached" is decided by following all calls from the app."

```mosaic
extern c "a.h" { pure func beep() -> int }
trait T { func n() -> int }
struct A { x: int }
struct B { x: int }
extend A: T { func n() -> int = beep() }
extend B: T { func n() -> int = 1 }
func f<S: T>(s: S) -> int = s.n()
component Home { Text("${f(B(1))}") }
app Small { id = "com.example.a"; targets { web }; window Main { Home() } }
```

`mosaic check c/trait-reach.mos`.

**Happens.** `extern.target`: "the app calls `beep`, which is written in C and can't run on `web`". But the app only uses `B`, and its `n` is 1.

**Should.** The specification is wrong. The code counts all implementations of a function of a trait. That is simple and safe, but the sentence doesn't say it.

**Correction.** "A call of a function of a trait counts as a call of all its implementations." 1 sentence.

### 18-20.50 A handler that advances the clock of the test stops with `program.unsupported`, and no chapter says so

`mosaic_interp`. crates/mosaic_interp/src/runtime/tests.rs:152-158

19-tests.typ:17: "What it calls of the things that it has rendered are causes, each with its own turns. The body itself is outside of all turns."

```mosaic
test "a clock" {
  let clock = TestClock()
  let w = render Button("b", on click => clock.advance(1s))
  w.find(.button).click()
}
```

`mosaic test c/clock-in-a-handler.mos`.

**Happens.** `program.unsupported`: "this can only be called by the code of a test itself". The same for `v.resize(100px, 100px)` in a handler, while reading `v.text` there works (c/in-a-handler.mos).

**Should.** The code is right to stop, because a turn can't start another one. But the chapter has no sentence about it, and `program.unsupported` isn't in appendix E.

**Correction.** The sentence "Only the body of the test can advance a clock or do something with a view, not a handler that it has given", and a code of its own with a stop rule, such as `test.inside`. About 10 lines.

### 18-20.51 How long a test may take is written nowhere

`spec`. crates/mosaic_tools/src/test/mod.rs:30-33, crates/mosaic_interp/src/trap.rs:108, :119-120

19-tests.typ:6: "A test has the same outcome on every machine.", and e-stops.typ:5: "Everything that stops a running program, with its code."

```mosaic
func fib(n: int) -> int = if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
test "takes long" { expect fib(45) == 1134903170 }
```

`mosaic test c/forever.mos`.

**Happens.** `program.interrupted`: "this doesn't end, or needs far too long", after 15 to 32 s in three runs. A test may take 500 million steps and 60 s. No chapter has these limits, and what fits into 60 s depends on the machine. `program.interrupted`, `program.unsupported` and `service.cycle` have no `#stop-rule`.

**Should.** The specification is wrong. A test that ends on a fast machine can be stopped on a slow one.

**Correction.** A `#limit` for the steps of one test, "at least 500 million", and stop rules for the three codes. About 6 lines. A question: should the time count at all? Proposal: only the steps, which are the same everywhere.

### 18-20.52 `value_now` is kept with 32 bits, so 16777217 becomes 16777216

`mosaic_interp`. crates/mosaic_interp/src/testing/tree.rs:223-241, crates/mosaic_abi/src/lib.rs:288

19-tests.typ:200, the value: "or else `value_now` as text"

```mosaic
component App { Box(role: .slider, label: "a", value_now: 16777217.0) }
test "a" { let v = render App(); expect v.find(.slider, "a").value == "16777217" }
```

`mosaic test c/value-now.mos`.

**Happens.** `left: "16777216"`, `right: "16777217"`. The number is kept with 32 bits.

**Should.** The code is wrong: a `float` has 64 bits. It is rare, because most values of this kind are small.

**Correction.** Keep it with 64 bits, about 10 lines. Or say in the chapter that it is rounded to 32 bits.

### 18-20.53 `f.bounds` includes `scale`, `offset_x` and `rotate`, and the chapter doesn't say so

`spec`. crates/mosaic_interp/src/intrinsics/test.rs:200 (`bounds`), crates/mosaic_interp/src/testing/tree.rs:104-106

19-tests.typ:229, `f.bounds`: "Its box in the window, before rounding, where it is without motion"

```mosaic
component App { Column { Box(id: "b", width: 40px, height: 40px, scale: 0.5); Box(id: "c", width: 40px, height: 40px, offset_x: 7px); Box(id: "d", width: 40px, height: 40px, rotate: 45deg) } }
test "a" { let v = render App(); print("${v.by_id("b").bounds.width} ${v.by_id("c").bounds.x} ${v.by_id("d").bounds.width}"); expect false }
```

`mosaic test c/bounds-scale.mos`.

**Happens.** `20px 7px 56.56854248046875px`. So `scale`, `offset_x` and `rotate` are part of it.

**Should.** The specification is wrong. "Its box" can be read as the box that the layout has given, without these three. The code is better, because it says where people see the view. docs/design/additions.md:154 wants the offset in it.

**Correction.** "with its offsets, `scale` and `rotate`; if it is turned, the smallest box around it". Half a sentence.

### 18-20.54 A test can click a view with `hidden`, and the chapter says that it can't

`spec`. crates/mosaic_interp/src/testing/hands.rs:103-105

19-tests.typ:27, `test.gone`: "or that people can't reach: it is hidden, behind another view, or outside of the window"

```mosaic
component App { Button("b", id: "b", hidden: true, on click => print("clicked")) }
test "hidden" { let v = render App(); v.by_id("b").click(); v.by_id("b").focus(); print("${v.by_id("b").focused}"); expect false }
```

`mosaic test c/hidden-click.mos`.

**Happens.** It prints `clicked` and `true`. `hidden` is only for assistive technology, so people can click this button. A view that a `layout` hides gives `test.gone`, "the button isn't shown" (c/layout-hides.mos).

**Should.** The specification is wrong. "Hidden" is the name of a property that means something else.

**Correction.** "a `layout` hides it" in place of "it is hidden".

### 18-20.55 A test can read the text of a view behind a modal layer, and the chapter says that it is left out

`spec`. crates/mosaic_interp/src/testing/text.rs:9-33 (`text`)

19-tests.typ:236: "Nodes that are left out of the accessibility tree are left out here too."

```mosaic
component App { state open = true; Column { Text("behind", id: "t"); if open { Layer(modal: true) { "in front" } } } }
test "a" { let v = render App(); print("[${v.text}] [${v.by_id("t").text}]"); expect false }
```

`mosaic test c/behind-modal.mos`.

**Happens.** `[in front] [behind]`. The text of the window leaves out what is behind the modal layer. The text of a view that was found with `by_id` has it.

**Should.** The specification is wrong. The code does this on purpose (its comment says so), and it is useful: a test can ask what a view shows that is behind a dialog.

**Correction.** "A view that a test has found is looked at even if a modal layer is in front of it." 1 sentence.

### 18-20.56 "The lower box" in the rule for spaces is the one that is less high, and can be read as the one further down

`spec`. crates/mosaic_interp/src/testing/text.rs:55-59 (`are_beside`)

19-tests.typ:237: "if the heights at which their boxes are have more than half of the lower box in common"

```mosaic
component App { property off: px; Row(align: .top) { Text("a", height: 20px); Box(pad_top: off) { Text("b", height: 40px) } } }
test "a" { let v = render App(off: 9px); print(v.text); let w = render App(off: 10px); print(w.text); let x = render App(off: 11px); print(x.text); expect false }
```

`mosaic test c/lower-box.mos`.

**Happens.** `a b` with 9px, and two lines with 10px and 11px. So the box that counts is the one that is less high (20px), not the one that is further down.

**Should.** The specification is wrong. "The lower box" is read as "the one further down", and then 9px would give two lines.

**Correction.** "more than half of the height of the less high box". A few words, also in the comment of the code.

### 18-20.57 `at` keeps a negative size, `resize` makes 0 of it, and the chapter says nothing about it

`mosaic_interp`. crates/mosaic_interp/src/runtime/tests.rs:351-356, :397, crates/mosaic_interp/src/runtime/windows.rs:456

19-tests.typ:98: "The window has the size `w` by `h`", :144, `v.resize(w, h)`, and :58, advancing a test clock: "a time d >= 0"

```mosaic
component App { consume window; consume clock; state n = 0; mount { while true { await clock.sleep(1s); n += 1 } }; Text("${window.width} ${window.height} $n") }
test "a" {
  let clock = TestClock()
  let v = render App() with { clock } at (-5px, -7px)
  print(v.text)
  v.resize(-5px, -7px)
  print(v.text)
  clock.advance(-5s)
  clock.advance(2s)
  print(v.text)
  expect false
}
```

`mosaic test c/negative.mos`.

**Happens.** It prints `-5px -7px 0`, `0px 0px 0` and `0px 0px 2`. (`check` also warns that `consume window` isn't needed.) So `at` keeps a negative size, `resize` makes 0 of it, and a negative time counts as 0.

**Should.** The code is wrong about `at`: no device has a window with a negative size, and `resize` with the same numbers does something else. The chapter doesn't say what happens in the three cases.

**Correction.** 0 in all three places. About 5 lines, and half a sentence: "less than 0 counts as 0".

### 18-20.58 The clock of the `render` wins over that of the test, and the chapter says the opposite

`spec`. crates/mosaic_interp/src/runtime/tests.rs:373-376

19-tests.typ:51: "uses the clock that `with` gives at the outermost place, or else the one in the table"

```mosaic
component App { Button(on click => print("x"), id: "b") { "a"; Layer(hover_only: true) { Text("tip", id: "tip") } } }
test "two clocks" with { clock: TestClock() } {
  let clock = TestClock()
  let v = render App() with { clock }
  v.by_id("b").hover()
  clock.advance(400ms)
  expect v.text.contains("tip")
}
```

`mosaic test c/two-clocks.mos`.

**Happens.** The test passes. The clock in the `with` of the `render` counts, and not the one in the `with` of the test, which is further out.

**Should.** The specification is wrong. The code is better, because this is the clock that the components of the view use.

**Correction.** "uses the clock that the `with` of the `render` gives, or else that of the test, or else the one in the table". 1 sentence.

### 18-20.59 `expanded: .mixed` is spoken as "expanded", and no sentence says so

`spec`. crates/mosaic_interp/src/testing/text.rs:84-88

19-tests.typ:244, the order of what is spoken: "`selected`, `expanded` or `collapsed`, `disabled`, as far as they are set"

```mosaic
component App { Box(id: "b", role: .group, label: "g", expanded: .mixed) }
test "a" { let v = render App(); print(v.spoken.join(" | ")); expect false }
```

`mosaic test c/mixed.mos`.

**Happens.** `g, expanded`. `.mixed` counts as expanded, and nothing says so.

**Should.** The specification is wrong. It says what `.mixed` means for `checked`, and not for `expanded`.

**Correction.** Half a sentence: "`.mixed` counts as `expanded`". Or refuse `.mixed` for `expanded` while checking, about 5 lines. Proposal: the second, because a view is either open or closed.

### 18-20.60 What `router.push` does with a text that doesn't begin with `/` is written nowhere

`spec`. std/core/services.mos:239-241 (`push`)

20-apps.typ:58: "The place is a text like `/notes/17?sort=date#end`: `router.path`. `router.push`, `replace` and `back` change it."

```mosaic
app Small { window Main { Router() }; route "/" => Home() }
component Home { consume router; Text("home [${router.path}] ${router.history.count}") }
component Shell { Column { Router() } }
test "empty" { let v = render Shell(); router.push(""); print(v.text); expect false }
test "a question" { let v = render Shell(); router.push("?q=1"); print(v.text); expect false }
test "an address" { let v = render Shell(); router.push("https://example.com/x y"); print("[${v.text}] ${router.path}"); expect false }
```

`mosaic test c/router-odd.mos`.

**Happens.** `push("")` gives `home [] 2`. `push("?q=1")` gives `home [?q=1] 2`. `push("https://example.com/x y")` shows nothing, with the warning that no `route` matches.

**Should.** The specification is wrong. It doesn't say what a text means that doesn't begin with `/`.

**Correction.** This is a question. Proposal: relative to the current place, as in a browser, so `?q=1` keeps `/notes/17`. One sentence, and about 10 lines in the library.

### 18-20.61 A platform view without an implementation is empty in pictures and terminals, and the guide promises its label

`mosaic_scene`. No painter knows `NodeKind::Platform`; only crates/mosaic_layout/src/widths.rs:254 and crates/mosaic_layout/src/heights.rs:263 do

18-interop.typ:245: "On a target without an `impl`, and always in a `terminal`, a platform view is an empty box with its label.", :251: "In tests and in pictures made by tools, it is an empty box with its label too.", and docs/guide/18-other-languages.md:104: "you see an empty box with its `label`"

```mosaic
platform MapView {
  property zoom: float = 10.0
  impl web "./map.js"
}
component App {
  Column {
    MapView(label: "Map of the trip", width: 200px, height: 100px, background: #ddeeff)
    MapView(width: 200px, height: 40px)
    "below"
  }
}
```

`mosaic render c/platform-picture.mos; mosaic tree c/platform-picture.mos`.

**Happens.** The picture has only the background of the first view, without its label. The second view can't be seen at all. The tree has `Platform group "Map of the trip" 0,0 200x100`, and `problems: none`. In a terminal the label isn't shown either (`mosaic run c/platform-in-a-terminal.mos --target terminal`).

**Should.** The code is wrong. The guide promises that people see the label, and this helps: without it, the place looks like a mistake in the layout.

**Correction.** In tools and in terminals, paint a thin line around it and the label in the middle. 15 to 20 lines. Or say in the chapter and in the guide that only assistive technology gets the label.

### 18-20.62 No document says what was chosen where the specification leaves a choice

`docs`. crates/mosaic_interp/src/runtime.rs:228 (the example)

01-introduction.typ:30: "It documents what it chose where this text gives a choice.", and :14, the operations marked `intrinsic`

`python3 c/intrinsics.py <folder of the repository>`.

**Happens.** The chapters mark 44 choices with `#choice[…]`, and no document says what was chosen. 06-statements.typ:270 and 16-specs.typ:287 ask for it as well. The script goes through the library and the chapters. Of the 266 functions marked `intrinsic`, 54 have names that stand in no chapter: the 11 of `Canvas` from `fill_rect` to `clip_path` (std/core/drawing.mos:274-312), `files.read_bytes` and `files.write_bytes` (std/core/services.mos:176, :181), 31 private ones such as `zone_offset` (std/core/services.mos:40), and ten times `saturating_sub`, which the chapters only write as `_sub` behind `saturating_add`.

**Should.** The documents are wrong: a page is missing that chapter 1 promises. An example: 10,000 calls can be inside each other, and one can only read that in the code.

**Correction.** A page with about 44 rows, and rows in the chapters for the 13 names that programs can use.

### 18-20.64 `test("adds") { … }`, as in JavaScript, isn't recognized

`mosaic_syntax`. crates/mosaic_syntax/src/parser/postfix.rs:314-350, crates/mosaic_syntax/src/parser/items.rs:270-275

19-tests.typ:10: "`test "name" { … }` declares a test."

```mosaic
test("adds") { expect 1 == 1 }
```

`mosaic check c/test-call.mos`.

**Happens.** `syntax.children`: "only names in UpperCamelCase take children, so `{` can't follow `test`", with the note "A statement starts with `if`, `for`, `while` or `match` to have a body." `describe("a list") { it("adds") { … } }` gives the same twice (c/describe-it.mos). `test.skip "adds" { … }` gives `syntax.same_line` and `maybe: test.skip; "adds"; { expect 1 == 1 }` (c/test-skip.mos).

**Should.** The code is wrong. This is how tests are written in JavaScript, so many people try it. The message should say `test "adds" { … }`.

**Correction.** A message with a fix for `test(…)` and `it(…)`, and a note for `describe` and `test.skip`. About 15 lines.

### 18-20.65 `extern "sqlite3" { … }` without a language isn't recognized

`mosaic_syntax`. crates/mosaic_syntax/src/parser/items.rs:228, :268

18-interop.typ:10: "`extern` with a language, the name of the library, options, and signatures"

```mosaic
extern "sqlite3" { func a() }
```

`mosaic check c/extern-no-language.mos`.

**Happens.** `syntax.same_line` with `maybe: extern; "sqlite3"; { func a() }`, and `syntax.local_function`. The same for `extern "C" { func a() }` (c/extern-c-quoted.mos), which is right in Rust and C++.

**Should.** The code is wrong. The message should say that a language stands after `extern`, as in `extern c "sqlite3.h"`.

**Correction.** Take `extern` followed by a text as the beginning of such a block. For `"C"` propose `c`. About 10 lines.

### 18-20.66 `platform ios MapView`, `app "Notes"` and `window "Main"` get messages that don't help

`mosaic_syntax`. crates/mosaic_syntax/src/parser/items.rs:267, :277, crates/mosaic_syntax/src/parser/system.rs:363-366, :435-437

18-interop.typ:210: "`platform` declares a view that the platform or a library provides.", 20-apps.typ:10, `app Name`, and :95, `window Name(args) { … }`

```mosaic
// c/platform-target.mos
platform ios MapView { }

// c/app-quoted.mos
component Home { "a" }
app "Notes" { window Main { Home() } }

// c/window-quoted.mos
component Home { "a" }
app Notes { window "Main" { Home() } }
```

`mosaic check c/platform-target.mos; mosaic check c/app-quoted.mos; mosaic check c/window-quoted.mos`.

**Happens.** First file: "expected `{`, but found `MapView`", and `naming.case` with `maybe: rename it to Ios`. Second: `syntax.same_line` with `maybe: app; "Notes"; { window; Main { Home() } }`. Third: "expected a name after `window`, but found `"Main"`", without a proposal.

**Should.** The code is wrong. The messages should say that the target stands inside, as in `impl ios "…"`, and that a name has no quotes. The title in quotes is `title = "…"`.

**Correction.** About 12 lines for the three.

### 18-20.67 For `func b() -> int => 1` in an `extern` block, the certain fix leads into the next error

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/func.rs:216-237, crates/mosaic_syntax/src/parser/system.rs:184-205

18-interop.typ:42: "Without `= "…"`, the foreign name is the declared one."

```mosaic
extern c "a.h" { func b() -> int => 1 }
```

`mosaic check c/extern-body.mos; mosaic fix c/extern-body.mos`.

**Happens.** `syntax.operator` with a certain fix that writes `=`. After it the program still has `syntax.extern`, "a foreign function has no body here, only its foreign spelling in quotes".

**Should.** The code is wrong. Only `syntax.extern` is true here.

**Correction.** Don't report the operator in an extern block. 3 lines.

### 18-20.68 `Place(a: route)` gets the proposal `router`, and `render { … }` the proposal `Render`

`mosaic_syntax`. crates/mosaic_check/src/body/meant.rs:39 (`meant_in_route`), :111, :155, crates/mosaic_syntax/src/parser/postfix.rs:351-357

20-apps.typ:70: "In it, `route.x` is the value of the name `x`, a `string`.", and 19-tests.typ:95, `render C(args)`

```mosaic
// c/route-value.mos
app Small { window Main { Router() }; route "/e/:x" => Place(a: route) }
component Place { property a: string; "$a" }

// c/render-block.mos
test "a" { let v = render { Text("a") }; expect v.text == "a" }
```

`mosaic check c/route-value.mos; mosaic check c/render-block.mos`.

**Happens.** First file: "there is no name `route` here" with `maybe: use router`, which can't work there. Second: "only names in UpperCamelCase take children, so `{` can't follow `render`" with `maybe: write Render`.

**Should.** The code is wrong. The first should propose `route.x`. The second should say that a call of a component stands after `render`, as in `render App()`.

**Correction.** About 5 lines for each, one in `mosaic_check` and one in `mosaic_syntax`.

## Refuted

So that nobody looks for them again:

- 20-apps.typ:105: "An app without a `window` has one with `Router()` as its content." The smallest app with a route doesn't start: Known, 7-8.11.
- 15-async.typ:388, `service.cycle`, which is only found when the program starts: Known, 7-8.23.
- d-limits.typ:5 and 06-statements.typ:270-271: 350 components inside each other are too many: Known, 7-8.77.
- 03-grammar.typ:600-605, the depth of 256: Known, 2-3.47.
- 19-tests.typ:99 and docs/design/language.md: `with` and `at` in either order: Known, 2-3.54.
- 06-statements.typ:272, `program.out_of_memory`: Known, 5-6.9.
- 15-async.typ:352, `needs` at a handler: Known, 7-8.34.
- 19-tests.typ:26 and :28, messages that say "the generic": Known, 11.53.
- 20-apps.typ:47 and 15-async.typ:387, `service.missing` in a package without an `app`: Known, 7-8.48. The program is right: docs/design/additions.md:385 decides it.
- b-properties.typ:15, the defaults of `placeholder_color` and `selection_color`: Known, docs/work/local/guide-3.md:92.
- 20-apps.typ:76 and 09-views.typ:110: `tree`, `render` and `try` say `problems: none` when two items of a `for` have the same key (c/dup-key-tree.mos): Known, 9-10.33 and 11.31. For a place without a route, `mosaic tree x.mos:/nowhere` already says that no route fits.
- 01-introduction.typ:32 and e-stops.typ:5: `mosaic explain` doesn't know the codes of stops: Corrected meanwhile. Only `program.interrupted` and `program.unsupported` are missing now, and they have no stop rule either (18-20.51).
- 19-tests.typ:81-91, `random.int` over the whole range of `int` stops the program (c/random-range.mos): Corrected on `local/library-2-core`, which isn't joined yet. A test for it is in the list below.
- 20-apps.typ:61, parts such as `{id}`, `<id>` and `[id]` in the pattern of a route: The checker notices them: `route.value`, with a certain fix that writes `:id`.
- 20-apps.typ:43, a setting with a value of another type: `title = 3` gives `type.mismatch` (c/app-title.mos), as the rule says.
- 20-apps.typ:28, an `id` with `_` (c/id-underscore.mos), and 20-apps.typ:49, two components called `App`: The table names the signs that an `id` can have, and the error is `app.setting`. Two components `App` in one module are `name.duplicate`. With one `App` in each of two modules, the only exported component is shown, as the chapter says.

## Tests that are missing

Some of them would have found what stands above. The others are for sentences that hold today, where no test would notice if they broke.

- 19-tests.typ:19, the end of a test: three renders whose components print when they are removed, and a service that prints too. The order is c, b, a, and then the service. spec/model/scenarios/the_end_of_the_program.mos has only one render.
- 19-tests.typ:17: a test whose last line changes a service with a `watch` that prints. The line is printed, because a turn runs before the end.
- 19-tests.typ:91: the first six `random.int(1, 6)` of a test are 4, 5, 6, 3, 3, 5. crates/mosaic_interp/tests/library/services.mos only compares two seeds with each other. And `random.int(-2147483648, 2147483647)` twenty times, for the whole range.
- The edges of appendix D: 100 and 101 rounds in one turn, 100 and 101 frames in a row, 10,000 and 10,001 rounds of a test clock, and `settle` with 9.9s and 10.1s, with the name of the view in the message. Only the random programs reach `turn.endless` now.
- 19-tests.typ:74: one clock in three renders that sleep 2s, 1s and 2s again and again. The order of the lines is b1000 a2000 c2000 b2000 b3000 a4000 c4000 b4000.
- 19-tests.typ:51: a tooltip comes after exactly 400ms. After 399ms it isn't there, and 1ms later it is.
- 19-tests.typ:171: `find_all` and `by_id` don't find a view that is on its way out. The test "a view on its way out" in crates/mosaic_interp/tests/library/moments.mos looks only at `view.text`.
- 19-tests.typ:99: `render C() with { theme: Huge }` in the interpreter, with and without `dark`. Only a case of the checker has `theme` now.
- 18-interop.typ:84: the arguments of a foreign function are evaluated from left to right, and it isn't called if one of them stops.
- 18-interop.typ:68: a case for `core`, `alloc`, `kotlin.`, `java.` and `javax.`, which need no version, and for `coreutils` and `javafx.scene`, which need one.
- 20-apps.typ:76: no test has the warning that no `route` matches.
- 20-apps.typ:44: an `app` in a dependency doesn't count.
- 20-apps.typ:49-50: `App` beside an exported component, two components `App` in two modules beside one exported component, and two of them alone.
- 20-apps.typ:78: the patterns `/a#b`, `/a%20b` and `/a*b`. "patterns of routes" in crates/mosaic_check/tests/cases/apps.txt lacks them.
- 20-apps.typ:63-68: `matches` against a second implementation that follows the steps of the chapter, with random places made of `/`, `a`, `%2F`, `%ff`, `?` and `#`. The same places for the router of the web.
- For each service of the library that only the body of a test uses, a test that runs as `mosaic test` does it. The interpreter's own tests check the whole library, and can't notice what is missing there (18-20.3).
- Appendix B, the column "moves": for each row that moves, a picture before, in the middle and at the end of a motion.
- Appendix B, the column of defaults: a view with a property that is written with its default has the same tree and the same picture as without it.
- `syntax.type_args`, `kernel.counts` and `gpu.too_long` are in no file of `crates/*/tests`. A program for each, and a test that goes through the list of all codes and fails if one has no program.
- spec/diagnostics.py should fail if the checker gives an error that isn't about the grammar and has no `#error-rule`. It would have found `json.same_name`, `component.endless` and the three codes for assets (18-20.8).
- 19-tests.typ:31: two tests with the same name in two modules are reported in the order of the source, each with its module.
- No golden file of `mosaic test` has a message of several lines (18-20.11).
- The time of `mosaic check` grows with the number of names and not with its square (18-20.20): 1000, 2000 and 4000 `let` in one function, in a program with and without a type that has a condition.
