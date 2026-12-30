# Random programs on the common state

Status: ready to be taken over
Updated: 2026-12-30 23:30 UTC
Paths: crates/mosaic_fuzz, crates/mosaic_scene, crates/mosaic_js, crates/mosaic_c, and what a mistake that was found needs

## Done

- **The two failures of the last whole run.** `every_mistake_of_the_tables_is_found`: the checker broke off at a `layout` without `arrange` beside a test with a theme. `old_mistakes_stay_away`: `keys_in_a_table.mos` had two causes on pages, `focused` was only true for the view itself, and `focus.to` gave the keyboard to a box that isn't `focusable`. Others had repaired both at the same time, and their form is the one that stays. What was missing in it:
  - Chrome tells at once that a view without `tabindex` has lost the focus, in the middle of a turn. So `blur` ran although `focus.to` led on to what is inside. Now that waits for the end of the turn, and a view that isn't `focusable` any longer loses the focus there, as in the scene.
  - The stand-in for a browser didn't leave the room that long lists ask for, so Home in a table with 300 rows found no row.
- **Chromium.** The part `page-chromium` runs the page of a random program in a real browser.
- **New parts of random programs:** secrets, gamepads, speech, places, notifications, menu bars with settings and shortcuts, commands of windows, tables, row lists, trees, tooltips, and values that are put off.
- **Mistakes of random programs themselves:** an expression with a lambda in it counted as one that needs something around it, so a program could stop while it was checked. A program whose test shows another component than `App` was compared with a window that wasn't there.
- **Files on pages.** `files.remove` right after `files.append` to the same file could come first, and then the file was there again afterwards: the order was only kept once both had found the folder. Now it is that in which the program asks.
- **What a service moves in a test.** A test that changed a service itself, and then looked at a view, saw a page before its frame: `hover` for what had moved away from under the mouse came too late. Now the page comes to rest first, as in the interpreter.
- **Rows of lists in the pages of Node.** The stand-in for a browser didn't know the height that a `layout` gives itself, so all rows of a `RowList` lay on each other.
- **Items of a list that a handler still has.** A page changed a list of lists in place although a handler in a `for` still held the old item, so the click after it went on with a changed value. Now a block shares the item that its handlers read. Blocks whose handlers read none stay as they were.
- **A `layout` in a `layout`, in tests in a browser.** The inner one stayed as it was arranged for the narrow width at which it had been measured, so a button in a row of a `RowList` with `chosen` was gone. In Node, the stand-in didn't know either how wide a `layout` wants to be.
- **`focus.to`, arrows and gamepads on pages.** Chromium puts what gets the focus in the middle if it couldn't be seen. The specification says that each `Scroll` moves as little as needed, and now it does. Tab in a browser is still the browser's own.
- **Tab into a field.** In tests on pages, the text wasn't selected as in a browser and in the scene, so `selection_change` didn't come. With a real keyboard this was only missing where Tab starts again at the first view of a modal layer, and with a gamepad.
- **Something dropped on what is disabled.** A page gave files and texts to a view around it. By the specification nobody gets them.
- **Carrying something in a list that is scrolled.** Chromium moves what is scrolled when a room opens above it, and a list that was a row shorter for a moment came back scrolled less far. So a row went to another place than the one that was shown. Both are gone.
- **Around a `layout`.** While it was arranged again, what is around it was less high for a moment. Near its end, that scrolled a page back a little.
- **A view with an empty `href`** and something in it that can have the focus was a stop for Tab on a page, though it leads nowhere. So Tab in a `RowList` stopped at each `ListRow` once more.
- **A variable called like its service.** `let board = board()` gave C that no compiler takes, because the type of the service was called `board` there too. Now names of types begin with a capital letter in C, and no variable does.
- **What can't have the focus any more, in the pages of Node.** The stand-in for a browser sent no `blur` when the `tabindex` went away. The repair in `focus.js` waits for that, so such a view kept the focus in tests in Node.
- **The interpreter in comparisons** had only `print` and `storage`, so each program stopped there that asks for the full screen or anything else of the system. Now it has what `mosaic test` has.
- **Page tests of the runtime.** `event`, `layer`, `extern`, `order` and `platform` failed before any of this. All were mistakes of the tests: expected answers from before a change, a stage that kept what a stopped program had put off, and a second program that ended the task of the first. `scenarios` lacked two scenarios of the specification, `secrets` wanted a warning that only programs in development give, and `event` forgot that Safari's gestures are left alone where fingers touch the screen.
- **A view whose `href` leads nowhere, once more** (`ui` 84701). A page gave it the focus if another use of its component can be pressed.
- **Arrows in a focus group** (`ui` 85735). On a page, Up from a view with `tab_index: -1`, which is no item of its group, led to the item before the last. Now it leads to the last, as in the scene.
- **A layer whose `modal` can change, in the pages of Node** (`ui` 85880). The stand-in took it for a modal one, so the mouse counted as being on it wherever it was. In a `MenuBar`, `hover` for the title that the mouse was on already came once more.
- **A key that several views get, on pages** (`ui` 86703). If the handler of a view removed or disabled something or moved the focus, and didn't use the key, the views around it heard of `blur`, `focus` and `key_up` before they got the key. Now that comes when all have had it, as in the scene and in the interpreter. Only programs with such handlers get code for it.
- **A `computed` of a service that nobody needs, on pages** (`ui` 86857). `let other = service.part` left out the code of `part` in a release, also if that stops the program.
- **An `if` with several tests in a task, in native programs** (`ui` 86042). C keeps a variable that says whether all tests have held. When the task waited in the branch or in a later test, that variable was lost, so the `else` could run too. Now it is kept with the task.
- **A `watch` that is the first to need a service, on pages** (`ui` 87537). In a window of a test that provides something, the page looked at the component again in the same round, so the second run came before what else had to start.
- **`when hovered` and `when pressed` in tests in a real browser** (`ui` 88849). The events of a test move no mouse, so Chromium never took a view for one that the mouse is on, and the styles didn't come. Now the test marks the views, and the rules of the page look for that mark. Only pages of tests have the code.
- **Behind a modal layer, in the pages of Node** (`ui` 89287). A test could still click there. Now it stops with `test.gone`, as everywhere else. What else covers something isn't known in Node.
- **Something that can be carried, and that only other uses of its component let be pressed** (`ui` 90239). On pages it couldn't have the focus, so `focus.to` and the arrow keys in a table went to a field in the row.
- **The selection of a field** (`ui` 84426). A place in the middle of a character, what a range takes, the dots of a password and Shift with an arrow gave other places in the scene, in C and on pages. Now a place inside of a character stands in front of it, a range takes all of it, a password counts its dots, and Shift moves the end with the caret.
- **`provide` in native programs** (`ui` 84765). `consume` gave the new value in the middle of a handler, though the interpreter and pages set it when the views are updated, so a proof that holds there didn't hold in C. Now it is set with the views everywhere, and the C got shorter. This settles the question in `joined.md` about a `watch` on a context.
- **The check of the optimizer** told of mistakes that were none: after an input was folded away (`ui` 84157), for a computed value that a call writes, and for a call that got the code of a computed value before that turned out to be constant (`ui` 90126).
- **Random programs:** a trait's type got `int` where the trait asks for another trait (`nested` 978351), a constant became too large for those that are worked out from it (978760), and `float(match …)` got a branch with a division, which is an error (978063). What a value held that was tried when a native program stops isn't told of any more (`ui` 86379): the notes on the runtime say that it stays until the end. The subject of a `match` got the wrong type where it isn't an optional any more (`nested` 975305), and layouts and grids had become rare because of the new parts.

Mistakes in the scene, found with random scenes (`anything_at_any_time`). The numbers are those of `MOSAIC_FROM`:

- A limit that is no length, such as a part of what is around, didn't count again once a stronger style with a length was gone (2881).
- Not painted again: a text when the picture behind a part of it came (9688); what the ring around a part of a text covers beyond the box of the text (5530, 6273, 9838, 10705); the ring of a link when its text goes away (37161), and when the color of the ring changes (54208); the selection in a field that goes away while the window doesn't have the keyboard (62378); what an endless shadow covers under a turned view (21529); in a terminal, what fills something thinner than a cell (3229).
- The ring of a view in front of a `Scroll` moved along with what was scrolled under it (56068).
- The drawing of a `Canvas` that goes away was moved to its corner when the fonts changed (37650).
- A list stayed pulled by up to 1 px beyond its end after a tap, and by more after a press on its scroll bar (69170).
- A field told twice that it lost the focus if its program moved it when it was asked for a command (25711). If the program moved the field into something else then, that heard twice that it has the focus (61970 in a terminal).
- A text that is too thin to have a pixel still showed a part of a letter, which stayed when it was removed (186942).
- A handler of `hover` that never comes to rest could leave the focus in a view that is disabled by now (106865 in a terminal).
- In a terminal (`MOSAIC_TERMINAL=1`): letters of a font whose size is no number weren't painted again (7610, 7922); a view that says it is lower than a cell, but has a larger least height, was painted as a thin one (555); a drawing in half a cell can be in the next one, which stayed as it was (28902); what shows the focus moved along with what was scrolled under it (68312); spaces at the end of a line were marked as selected far beyond their text (29113).

Found with the other random tests of the scene, tried 20 to 40 times as long as usual (`MOSAIC_THOROUGH`), all about `carry`:

- What is carried, or the target, lost `when carried` or `when targeted` if the program put something around it into another place in the tree.
- A `Layer` that is carried was painted twice and stayed where it was. Now it follows the pointer, as on a page.
- When what is around a carried view was removed, the view stayed on the screen.
- The bar of a scroll in a scroll was painted a pixel too high for a frame, when it went on by as much as the scroll around it (stories, 54447).
- A `Scroll` moved along with a list whose items got their real heights, also when what is around the list has a height of its own, so that there was nothing to scroll to (276996).
- A field without room that cuts what is in it kept no height when it got several lines, where it shows one at least (256323).
- A layer that was on its way out when motion no longer takes time, as in some tests, stayed (227182 of `MOSAIC_FROM`).
- When a view that is carried without a button went away, nobody looked for what the pointer is on by then (story 26397).
- The picture of a view in its old place kept an old caret or scroll bar while the view itself was outside of the window.

False alarms of these tests are gone too (1e300 as a time, motions slower than anyone waits for, opacity -0, scrolls from right to left, states while pictures are asked for, a picture that stays until the next one is there, a hint that the pointer is on by now, the mouse in the frame in which something begins to move, 1 of 255 at an edge that is turned, corners that are rounder than their box, a line in a terminal that scrolls along itself, a mouse whose press nobody hears any more, what changes while a drawing asks for a picture, a mouse that stays where a press ended because something was disabled, and views that are enormous only by their scale or are gone before anybody looks).

## How it was tested

- Random programs since the first commit here, with the interpreter as the measure. All that differed is above or below, and is right now where it was ours:
  - `ui` on pages (`page`, `page-dev` in Node, `page-chromium`): 83500 to 92629.
  - `ui` in C (`native`, `native-dev`, and `native-gcc` up to 85299): 84580 to 88899.
  - `nested` with all parts: 975200 to 980949. `pure`: 975160 to 981109. **The next free numbers are 92630 for `ui` on pages, 88900 for `ui` in C, 980950 for `nested` and 981110 for `pure`.**
  - The numbers ran while mistakes were being repaired, each on the state of its time. On the last state, with the common state of 21:30 UTC in it: `ui` on pages from 92230 (400), `ui` in C from 88600 (300), `nested` from 980650 (300), `pure` from 980810 (300), and all 172 programs of the corpus with `interp`, `opt`, `window`, `page`, `page-dev`, `page-chromium` and `native-dev`. The 1300 numbers before those ran on the same state, but for two repairs of the scene.
  - With both `native` and `page`, `run` makes programs that pages stop with `program.unsupported`, so those have to run apart.

- Random scenes: 0 to 311,999 of `MOSAIC_FROM` in a window and 0 to 203,999 in a terminal, of each 3000 at least the first 2400. All that failed passes now. **The next free numbers are 312000 and 204000.** Random stories of input: 0 to 60,999. Random edits: 1000 to 28,499. The size of text that a person chooses is a setting of the program, so scenes don't cover it.
- Old open numbers. `ui` 300116, 80889 and 200163 and `pure` 951541 are right now. `ui` 200722 differs in Chromium only by the width of a text, which comes from the font, and in Node by what the mouse is on, because the stand-in breaks lines elsewhere. `ui` 200565 was a mistake of the random programs. `pure` 971362 is below. `torture` 1440, 1560, 4639 and 5481 pass, but what these numbers make has changed since they were noted, so this doesn't say whether the old mistakes are gone.
- Unfinished programs (`hunt unfinished`), with the checker of dfe7cefc2. All parts of 0 to 8000: 1.5 programs in a second with four processes on this busy computer, because `check` and `editor` take nearly a second for each. A million of them would take days. So 0 to 1,000,000 only ran with `together,format`, the checker with many files at once and the formatter, at about 350 in a second. **The editor's server and `mosaic check` have not been tried with more than the first 8000.** What was found is below: one kind of overflow, one panic, one wrong type. `1660`, `1888`, 13 groups of the long run (the first at `71664`, which takes 0.1 seconds alone) and a chunk that broke off from 4000 on only took too long because the computer was busy; I tried the first of each again, not all 13.
- Tests, all with the last merge and nearly all with the last repair of the scene: `lint`, `random` (74), `suite`, `prover` (111), `parts` (1695) and `interp` with the scene (1301) pass. Of `mosaic_c`, `golden`, `tasks`, `core`, `blocks`, `later` and `whole` pass. **`programs` and the other files of `mosaic_c` haven't run since the merge.** `web`: 255 pass. In the first run the tab of Chromium crashed once in `test_blocks`, at the timer of `seven_guis`, while the computer had far more to do than it can. `views` passed as a whole after that, and the example three more times alone. I haven't found out why the tab crashed.
- **Not tried by anybody:** the new parts of random programs on a real iPhone, Mac, Windows or Android; `page-chromium` in Firefox or Safari; the marks for `when hovered` with a page in development whose style sheet is changed while a test runs.
- **Runs on GitHub that are needed:** `whole.yml`, and the native tests on macOS and Windows, because of the repairs in `mosaic_c` and the scene.

## Questions

- The specification says that Tab selects the whole text of a `TextInput`. Chromium does this for a field of one line. In one of several lines it leaves the caret where it was, also on our pages. Tests on a page follow the specification, so they differ there from what a person sees. Should the page select it itself, or should the specification leave out fields of several lines, as browsers do?
- `pointer_down` goes to several views, too. If the handler of an inner one moves the focus, `blur` and `focus` come on a page before the outer one hears of the press, and after it elsewhere. Repairing this as for keys needs care, because a press ends in the middle if something is disabled, and it costs all programs with both some bytes. Is that worth it?

## For others

All of these are still there with 8143c457a.

- **Checker, crash: two components that show each other.** The stack overflows and the process ends, also in `mosaic check` and in the editor's server. It needs no unfinished program, only that each is the outermost view of the other. One that shows itself is told of (`component.endless`). `unfinished` 97998, 139237, 161231 with the files of 169ccd485, and 323490, 680820 and 696796 with those of later commits.

  ```mosaic
  component A { B() }
  component B { A() }
  ```
- **Checker, panic in `mosaic_ir/src/mono/rewrite.rs:282`** (the index is 4294967295, which stands for a `draw` whose code is missing). `unfinished` 298789 with the files of 169ccd485. `mosaic check` breaks off with it too. In both cases the brackets are never closed.

  ```mosaic
  draw A() {
    func pixel(at: Point, size: Size, behind: Layer) -> Color {
  draw B() {
  component App {
    B()
  ```
- **Checker, `refine.unproved` for a right program** (`ui` 87206, `nested` 978144, 979108, 979433, 980439 and `ui` 89502). The number of items is known, but isn't seen if one item reads what another one can change, as a call that gets a lambda and a call of a function with `needs { }` do. `value_term` in `body/proof.rs` forgets the whole list then. It could forget only the items, because a list that is written down has as many as it has.

  ```mosaic
  func run<T>(f: () -> T) -> T = f()
  func one() -> int needs { } = 1
  func a() { let a: int[3] = [run(() => 9), one(), 0] }
  ```
- **Checker, `type.whole_division` for a conversion that is written down** (`ui` 84783). `float(n / 3)` is right, but with an `if` or a `match` in between the division is refused, and the note recommends the `float(…)` that is there.

  ```mosaic
  func a(n: int) -> float = float(if n > 1 { n / 3 } else { n })
  ```
- **Checker, a wrong type in the inner form of a right program** (`unfinished` 1584, with the files of 36cef981c): `invalid IR: a place of type int[3] is recorded as List<int>`. Only the check that random programs do says it, and the program itself runs right. Without the `swap` it is right as well.

  ```mosaic
  func main() {
    var three: int[3] = [3, 1, 2]
    three.swap(0, 2)
    let texts: string[3] = three.map(n => "$n!")
    print(texts.join(" "))
  }
  ```
