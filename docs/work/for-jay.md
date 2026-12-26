# For Jay: what to decide, what to do next, and what I decided

Written on 25 December 2026, when the work stopped. "I" is the agent that led the work in the cloud.

Nearly all syntax in this file was tried with `mosaic check` on that day, the old forms too. What it says about today is what the compiler did, and not what a design says. Where something is only designed, it says **not built**: that can still be changed for the price of editing a text.

[1 Decide](#1-decisions-for-you) · [2 Do](#2-what-to-do-next) · [3 Tell me](#3-what-i-need-to-know) · [4 Against the old Mosaic](#4-what-is-different-from-the-old-mosaic) · [5 Against your handoff](#5-what-i-changed-or-settled-in-your-handoff) · [6 What I added](#6-what-i-added-myself) · [7 Decided, not built](#7-decided-but-not-built)

## 1 Decisions for you

The first six are hard to change once other people write Mosaic. If you say nothing, the recommendation holds.

| | Question | Today | I recommend |
| --- | --- | --- | --- |
| 1 | **The name.** Jake Wharton's terminal library for Compose is called Mosaic too, and your handoff left this open | Nothing decided. The command is `mosaic`, files end with `.mos` | Decide before the first release and before you reserve names for packages. I have no recommendation: it is a matter of taste and of how much confusion you accept |
| 2 | **A dot in front of cases inside of a pattern.** You had settled "no leading dot needed on enum cases in patterns". I kept that for the top of an arm only: `case failed(e)`, but `case failed(.timeout)` | Built. `case failed(timeout)` gives a warning, because `timeout` is a new name there | Keep mine. Without the dot nobody can see whether `timeout` is a case or a new name that takes everything, and a misspelled case would silently match all. **This is the one place where I went against something that you had settled** |
| 3 | **`int / int` where a `float` is expected** | `func f(a: int, b: int) -> float = a / b` is accepted and gives 0 for 1 and 2. There is only a warning in some cases | Make it an error that says what to write. Not built, although an earlier list says that it is decided |
| 4 | **What `storage` keeps** | Text only | Any value, with `get` and `set`, and `read` and `write` for text. Not built. It has to come before a release: later, people would lose what they have stored |
| 5 | **What `theme: X` on a view means** | X replaces the theme there | X lies on top of what is around it, and one theme has `when dark { … }` in place of a second theme for the dark. Not built. Before a release for the same reason |
| 6 | **Who gets a key first**: the focused field, or a handler around it | The handler around it. So a shortcut on the letter "n" takes the "n" out of every text field on the page | The field first. Not built |
| 7 | **A value that can't be worked out**, such as `items[3]` with two items left in the same turn as the view goes away | It stops the program in some of these cases | Put it off until the views are updated. Written for the interpreter and taken out of `main` again, because pages and native programs don't do it yet ([`put-off.patch`](unfinished)) |
| 8 | **Words that you would read every day**: `Words` (a text that is translated), `page(title: …)`, `carry`, `carried`, `targeted`, `grip` (dragging views) | The first two are built, the others aren't | Read them aloud once. A name is cheap to change now |
| 9 | **Sound while no window is visible** | No sound yet | It stops, unless the player says `background: true` |
| 10 | **Programs with `impl gpu`** open the graphics card at the start | Not built | Yes. It costs about 100 MB, only for those programs. Opened later, it holds up a picture for 0.1 to 0.2 s |
| 11 | **What the first release has to have** | There is none, only files that GitHub builds | Web, Linux, macOS and Windows. Phones, 3D and graphics cards after it. Then "being tested" in the README can shrink row by row |

About fifty more questions are at the ends of the designs, each with a recommendation: [additions](../design/additions.md#decisions-to-look-at), [themes](../design/themes.md#18-decisions-to-look-at), [motion](../design/motion.md#decisions-to-look-at), [web sites](../design/websites.md#22-decisions-to-look-at), [languages](../design/languages.md#11-decisions-to-look-at). They only matter when somebody builds these parts.

## 2 What to do next

**Now**

1. **Close the session on the Mac.** It has stopped, and says that no work lies on it alone.
2. **Switch off machines 3 to 7.** They have stopped too, and pushed everything.
3. **Look at the result**: the [site](https://jay3332.github.io/mosaic/) and its playground, once on your phone.

**Going on with another agent**: give it this.

> Read `docs/work/stopped.md` in `jay3332/mosaic`, then `docs/work/README.md`, and go on with "Next steps, in this order". Keep commits in my name, without a line about who helped. Decisions that I made are in section 1 of `docs/work/for-jay.md`.

**When you have an hour**

4. **Fifteen minutes at the Mac.** Nobody could test these without hands: a trackpad with its momentum, VoiceOver, accents by holding a key, a Japanese input method, sleep and wake, a second display, dragging files in, an iPhone and an iPad. [The list](local/real-windows.md#for-jay-fifteen-minutes-with-a-mac) says what should happen.
5. **The description of the repository** on GitHub is still that of the old project ("Modern cross-platform scripting language for creating native GUIs, written in Rust"). A new one: "A language for user interfaces. One program for the web, desktop, phones and terminals."

**Before the first release**

6. **Accounts**, all in your name: Open VSX and npm. The publisher `jay3332` in the Visual Studio Marketplace exists already. The packages can be built, and nothing has been published anywhere. The extension for VS Code is called *Mosaic UI* (`jay3332.mosaic-ui`), because the name *Mosaic* is taken there. The part behind the dot can't be changed after the first upload.
7. **Certificates**: an Apple Developer ID for macOS and iOS, and one for signing programs for Windows. Without them people see a warning when they open a program. They go into the secrets of the repository, never into a file.
8. **The release itself.** The workflow *Tool* already makes `mosaic` for all systems, with checksums and scripts that install it. Nobody has released it.

**Whenever you like**

9. **NVIDIA.** Random programs found two mistakes in its compiler for shaders. [This page](findings/nvidia-vulkan-branch.md) describes one so that NVIDIA could correct it. Sending it would be in your name.
10. **205 branches `local/…`** can be deleted once those in [`stopped.md`](stopped.md#branches-that-wait) are joined. I deleted none.
11. **A domain of its own** for the site, if you want one.

## 3 What I need to know

- **Which machines go on**, and how much they may use. My estimate: 2 to 3.5 billion tokens until a solid first release, and 4.5 to 8.5 billion for everything that is designed.
- **Whether machines 8 and 9 come back.** What needs an NVIDIA card waits for one.
- **Whom you want as first users**: people, or coding agents? It decides whether the guide or the skills come first.
- **An address for maintainers.** Packages for Debian must name one, so programs need `maintainer` in `mosaic.toml`, and Mosaic itself will too.
- **A real program that you want to write in Mosaic.** Every program so far was written to test something. One that somebody needs finds other gaps.

## 4 What is different from the old Mosaic

Compared with the specification, the README, the example and the highlighter on the branch [`legacy`](https://github.com/jay3332/mosaic/tree/legacy). **You** settled it, or it was a proposal in your **handoff**, or it was **mine**.

The counter of the old README, then and now:

```
Row(pad: 4px, gap: 2px) {                      Row(gap: space.sm) {
  ^dec = Button { "-" }                          Button(on click => count -= 1) { "-" }
    on click => count -= 1                       Text("Count: $count")
  Text { "Count: $count" }                       Button(on click => count += 1) { "+" }
  ^inc = Button { "+" }                        }
    on click => count += 1
}
```

### Kept

`component`, `property`, `state`, `computed`, `async computed`, `context`, `provide` and `consume`, `template` with `set` and `use`, `func`, `struct`, `enum`, `trait`, `T?`, `Result`, `match`, `if let`, `let … else`, `while let`, `"$name"` and `"${…}"`, `px`, `ms`, `%`, `//`, nested `/* */`, `///`, immutable by default, no null, `.mos` and `.mosaic`.

### Views and components

| Old | New | Whose | Why |
| --- | --- | --- | --- |
| Modifiers behind a view: `Button { "+" } on click => …`, `Checkbox() bind checked` | In the parentheses: `Button(on click => …) { "+" }`, `value: bind query` | You | A modifier on the next line looks like a statement of its own, and could belong to two views. In the parentheses it is clear, and models know the form from TSX |
| `^dec = Button { … }`, and `set ^dec.background` from elsewhere | None. A view gets its style where it stands | Handoff | Whoever changes a view should see all that decides how it looks |
| A template without `for` styles every `Button` below it, like CSS | `template Danger for Button { … }`, used with `use Danger`. For all buttons: `use X for Button` in a theme | Handoff | The same: no style from far away |
| A template beats what the call says | **The call beats the template** | Handoff | What stands at the view is the more precise wish. This is the opposite of the old rule |
| `template T(count: ref int)` | Parameters are values | Mine | Follows from having no references |
| `@entry` | `app Name { … }`, or a component called `App` | Handoff | An app also has a title, windows, routes and targets |
| `emit`, `attach`, `slot`, `shallow`, `deep`, `unmount`, `view` | An event is called like a function: `save()`. A slot is a property of type `View`. `defer` in `mount` runs at the end | You, handoff | Fewer words for the same |
| `children` works without a declaration | `property children: View` | Handoff | One sees which components take children |
| No themes: colors and sizes are written where they are used | `theme` with tokens such as `color.accent` and `space.md`. A color that is written out gets a warning, unless `raw` is in front | Handoff, the warning mine | A program can look different without touching its components |
| `async computed` gives the value or nothing, with `if let` | It gives `Load`: `loading`, `failed(e)`, `ready(v)`, and `match` asks for all | Handoff | With `if let`, a failure looks like loading that never ends |
| `native component` | `platform` | Handoff | |
| `set align = .center` for all below | `align` belongs to one container. Of the look, only `color`, `font` and `text_align` go on to what is inside | Mine | Inherited layout is the reason why nobody can say where a view will be |
| `1.2em`, `rem`, `.(size: 1.2em)` | `px`, and fonts from the theme: `font: font.title` | Mine | `em` depends on what is around it, and a proof about sizes would have to know that |
| `.red`, `.black` | Still there, but the checker prefers colors of the theme: `color.danger` | Handoff | Light and dark, and contrast that is checked |

### Types and memory

| Old | New | Whose | Why |
| --- | --- | --- | --- |
| References: `ref`, `weak`, `owned`, strong and weak counting, `Copy` | **None of it.** Everything is a value. Assigning copies, and copies share memory until one of them changes | Handoff | No cycles, no leaks, nothing changes behind your back. It is also what makes proofs and updates of single views possible |
| Closures capture by reference, with lists: `func[ref mut x](y) => …` | They capture values. Handlers aren't copies: they always see the newest state | Handoff | Old values in handlers are the most common mistake in React. If a kept lambda would have an old value, there is a warning (mine) |
| `let mut x` | `var x` | You | |
| `int` has the size of a pointer | `int` has 32 bits everywhere, `int64` when needed | Handoff | The same program gives the same result on a phone, in a browser and on a server. Overflow stops, and never wraps silently |
| `uint` | None. `uint8` to `uint64` for foreign libraries, `type Percent = int where …` for limits | Mine | `count - 1` with an empty list is the classic mistake with unsigned numbers |
| `float64`, `float` | `float` only, and `float32` | Mine | Two names for one type |
| One type `length`, and `duration`, `color` | `px`, `fr`, `deg`, `Ratio` and `Duration` are types of their own, and `Color`. `44px + 2` is an error | Handoff | 2 of what? |
| Arrays, slices and tuples (only headings in the old text) | `List`, `Map`, `Set` and tuples | Handoff, the last mine | One kind of list, whatever is behind it |
| A `char` that doesn't exist is undefined behavior in release | `char.from_code(n)` gives `char?` | Handoff | There is no undefined behavior |
| `.size` in bytes, `.len()` in characters | `count`, in Unicode characters, on every target | Mine | JavaScript counts differently from Rust. The same program must not give two answers |
| `struct Item(id: int)` | `struct Item { id: int }` | Handoff | |
| `@derive(Deserialize)` and other annotations, macros | Automatic where every part can do it. No annotations and no macros | Mine | Generated code can't be read, and slows down every tool. A mistake says which part is in the way |
| `impl A { … }` | `extend A { … }`, `extend A: Trait { … }` | Handoff | |
| `op func` and traits for operators | Only numbers, lengths, `Point` and `float2` to `float4` have operators | Mine | Whoever reads `a + b` knows what it does |
| Several functions with one name | One name, one function. Defaults and names of arguments instead | Mine | A message can say what is wrong with *the* function, not with one of five |
| `void` as a value | A type only | Mine | |

### Everything else

| Old | New | Whose | Why |
| --- | --- | --- | --- |
| `import std.http: get_json` | `import cards.track_row.{TrackRow}` | Handoff | |
| `pub`, `pkg` | `export`, and `private` for members | Handoff, `private` mine | Two levels are enough: a module and everybody |
| `const BASE_URL` | `const base_url`. An upper-case first letter means a type or a component, and the checker insists | Mine | `Card { … }` is a view and `card { … }` is not, without looking anything up |
| `if a then 1 else 2` | `if a { 1 } else { 2 }` | Mine | One form of `if` |
| `loop { … }`, loops that give a value | `while true { … }`, and loops give none | Mine | One way to write a loop without an end |
| `try`, `catch`, `throw` | `Result`, `?`, `??` | Handoff | |
| `r"…"`, `r#"…"#` and `#"…"#` | Only `#"…"#` | Mine | One form, and it can hold quotes |
| `0o17`, `#fff` | `15`, `#ffffff` | Mine | Rare, and `#fff8` is hard to read |
| `//!` in a function | Only at the top of a file | Mine | `///` says the same |
| 4 spaces are recommended | `mosaic fmt` writes 2 | Mine | Views are nested deeply |
| Any function can do anything | Pure unless it says `needs { http, clock }` | Handoff | Tests, previews and proofs can replace what a function needs |
| Many threads, your own allocator, your own event loop | One thread, in *turns*. Heavy work goes to `in_background` and to kernels | Handoff, turns mine | The same events give the same result on every target, so a run can be repeated exactly. **This drops a feature that the old README promised.** `in_background` runs in the interpreter, and builds can't have it yet |
| JIT and machine code from one form | An interpreter while developing, C for releases | You (C first) | The interpreter defines what is right, and everything else is compared with it |
| `extern("objc")`, `extern("jni")` | `extern c`, `rust`, `js`, `swift`, `kotlin`, `wasm` in blocks | Handoff | C and Rust work in native programs, JavaScript on pages. The checker takes the other three, and builds can't use them yet |
| Conditional compilation | `if system.platform() == "web" { … }`: code for other platforms isn't in the build | Mine | No second language |

## 5 What I changed or settled in your handoff

| In the handoff | Now | Why |
| --- | --- | --- |
| *Open: compute layout in Mosaic, or emit CSS?* | **Both.** I defined layout so that CSS can express it exactly, and pages use the browser. `.exact` paints with WebAssembly | Pages stay small, fast and accessible, and the proofs still hold. 60,000 random layouts gave the same as Chromium. The price: Mosaic can't have a layout rule that CSS can't say |
| *Open: controls like the platform or like the theme?* | The app says it: `fidelity = .native`, `.balanced` (default) or `.exact` | You asked for a spectrum |
| *Open: custom layouts with loops, loop invariants* | No words for it. What the prover can't decide is `unknown`, and that fails the build | I think that hardly anybody would write them. It can be added when a program needs it |
| *Open: an engine for JavaScript in native programs* | Not built. JavaScript works on pages | It is large, so I put it behind everything else |
| *Open: can `judge` be trusted?* | It measures six things (contrast, alignment, rhythm, hierarchy, balance, density) and says so. It is not trained | No taste is claimed. `mosaic explore` itself isn't built |
| *Open: 32-bit `int`* | Kept | The same result and speed everywhere. Who needs more writes `int64` |
| Native code with LLVM | Through C first. Cranelift and LLVM later | You agreed on 24 December. Every system has a C compiler, and it can be read and debugged |
| `theme { type { … } }` | `font { … }` | `type` is a keyword, and `font.title` says what it is |
| `raw` or an error for a color that is written out | A warning | A first sketch should run |
| `1..5` includes both ends | Kept, and `0..<n` leaves the end out | Otherwise every loop over positions needs `- 1` |
| `services` in `needs` | A **service** is something that you can write yourself: state for many components, with a stand-in for tests | The handoff had `needs { http }`, but no way to declare one, and no place for shared state |
| `impl avx2`, `impl neon` | Kept, and `impl simd`, one text for all processors | Nobody has to write the same thing three times |
| `explore`, `bench`, `approve` | In the grammar. **The three commands don't exist yet** | So "only a person can weaken a spec" isn't enforced today, and budgets aren't measured |

## 6 What I added myself

Not in the old Mosaic and not in the handoff.

**The rules of a turn.** An event is handled to its end, then computed values, then `watch`, then views, layout, `mount`, and at last the picture. At most 100 rounds. *Why:* without a fixed order, three targets give three results.

**Layout.** No margins, only `gap` and `pad`, so spacing belongs to one side. `.hug`, `.fill` and `.auto`. A `Row` centers and a `Column` stretches. Rows are never clipped silently: what sticks out is reported. *Why:* margins that collapse and content that vanishes are the two things that people search longest for in CSS.

**`self.width` in a component**, with an error if its own content decides its width (`layout.cyclic`). *Why:* parts that adapt to their place and not to the window.

**`self.hovered`, `self.pressed`, `self.focused`** ask whether something is anywhere in the component. *Why:* a card whose title changes color needed a state and two handlers.

**Colors in pairs.** `on_accent` is read on `accent`, `text` on `surface`. A theme with too little contrast doesn't compile, and the message names the nearest color that passes. *Why:* it can be decided, so nobody should have to look.

**Tokens made from tokens**: `theme Orchard { look { hue = 140.0 } }` changes the whole look. *Why:* a new theme in one line, not in sixty.

**Matching in `if`**: `if let a = x, a > 3`, `x is .failed`, `x in 1..5`.

**Changing through an optional**: `page?.count += 1` does nothing if there is no page. *Why:* it is shorter than an `if let` around each change.

**`private` members, `mutating func`, `static func`, `x.with(title: …)`**. *Why:* real programs needed things that others can't break, and a short way to a changed copy.

**No conversion in arithmetic**: with `n: int`, `n * 1.5` is an error, `float(n) * 1.5` is right. *Why:* the alternative is a list of silent rules. (But see question 3.)

**Files while building**: `asset("logo.png")`, `asset.text`, `asset.value<Menu>("menu.toml")` with the mistake at its line in the file, `markdown.files<Post>("posts")`. *Why:* a site made of texts needs no other generator, and a wrong price is found before anybody sees it.

**`page(title: …, description: …)`** in any component. *Why:* the innermost one knows best what the page is about.

**Languages**: `Words` marks a text for people, the text itself is the key, and translations are files beside the program. `n.text()`, `day.text(.long)`. *Why:* a program stays readable in its own language, and the checker finds what isn't translated.

**`router.push` counts after the turn.** *Why:* otherwise `router.path` is already new while the old page is still shown.

**`on stop(problem)`** in an app: one last moment to save something. It can't bring the program back. *Why:* somebody's text is worth more than a tidy end.

**Gestures that claim**: many may watch one press, and `claim()` gives it to one. *Why:* a swipe in a list that scrolls.

**Tests with nothing but the program**: `render X()`, `find(.button, "Save").click()`, a clock that stands still, `view.restart()`.

**Shaders and drawings in Mosaic**: `func pixel(at, size) -> Color` in a `draw`, compiled for each graphics card, and the same without one. You asked for graphics cards; the form is mine. *Why:* no second language, and a picture that tests can compare.

**`mosaic try`, `state`, `states`, `apps`, `prove`, `outline`, `icons`, and most commands also through `mosaic mcp`**: an agent can use a program that is running, and see what each action changes. `check`, `diff`, `why`, `render`, `tree`, `run` and `docs` were in your handoff, and you asked for the server. The rest is mine.

**Messages that know other languages**: `null`, `class`, `loop`, `pub`, `let mut`, `a ? b : c`, `useState` and the like get the right form in the message, and `mosaic fix` writes it where that is certain.

## 7 Decided, but not built

Each is written down with examples and reasons, and the compiler doesn't do it today. **Changing your mind costs nothing here.**

| What | Where |
| --- | --- |
| `on key(k) if k.types("n") => …`, and keys go to the focused field first | [additions 1](../design/additions.md#1-keys) |
| `Ratio.of(part, whole)`, and an error for `int / int` where a share is meant | [additions 3](../design/additions.md#3-the-share-of-two-numbers) |
| `offset_x: 50%`, `clock.today`, `on open` that passes an event on, `key x { … }` for one view | [additions 4 to 7](../design/additions.md#4-offsets-in-parts-of-the-parent) |
| `Scroll(position: …)`, and `on change` in place of `on scroll` | [additions 9](../design/additions.md#9-scrolling-to-a-place) |
| `storage` with values, contexts without a default | [additions 10 and 11](../design/additions.md#10-storage-keeps-values) |
| `carry`, `carried`, `targeted`, `grip` | [additions 12](../design/additions.md#12-carrying-views) |
| `window.visible`, `on key_up`, sound and video | [additions 14 to 16](../design/additions.md#14-is-anybody-looking-and-keys-that-are-let-go) |
| Themes that lie on each other, `when` in a theme, a token for a part | [themes](../design/themes.md) |
| `loop`, `stagger`, a motion for each part, shared views | [motion](../design/motion.md) |
| `for post in posts { route … }`, `site`, `feed` | [web sites](../design/websites.md) |
| `Scene3D`. Step 1 is written, and waits as [`space.patch`](unfinished) | [space](../design/space.md) |
| `impl gpu` for kernels. Partly written, [`cards.patch`](unfinished) | [gpu](../design/gpu.md) |
| Machine code without C. Partly written, [`machine.patch`](unfinished) | [native](../design/native.md#later-without-c) |

To overrule anything: say so to the next agent, or write it into section 1. [`language.md`](../design/language.md) is what counts, and [the specification](../../spec), the checker and the library follow it.
