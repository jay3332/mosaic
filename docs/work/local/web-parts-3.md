# Web components, step 3

Status: ready
Updated: 2026-12-31 01:37 UTC
Paths: `crates/mosaic_js/runtime/src/{part,layer,env,ruler}.js`, `crates/mosaic_js/runtime/{names.js,build.mjs}`, `crates/mosaic_js/runtime/tests/part.page.js`, `crates/mosaic_js/src/runtime.rs`, `crates/mosaic_js/src/code/view/{guest,start,special}.rs`, `crates/mosaic_js/tests/parts*`, `crates/mosaic_tools/src/build/web_library.rs`, `crates/mosaic_cli/tests/program/build.rs`, `docs/design/web-parts.md`, `docs/guide/18-other-languages.md`, `skills/mosaic/references/targets.md`

What leaves the element: layers, the focus, tooltips, what is said, sizes of texts and lazy lists. With it, `Dialog`, `Menu`, `Popover`, `IconButton` and a `TextField` with an `error` work in pages of others. It begins at [web-parts-2.md](web-parts-2.md).

## Done

Each is a commit of its own, in this order.

| What | In a page of somebody else |
|---|---|
| Layers and `focus.back` | A layer is in front of the whole page, whatever cuts off or scales the element. A modal one covers the window: nothing behind it gets a press or the focus, and the page doesn't scroll. Escape goes to the layer in front, wherever the focus is, and the page hears nothing of it, of the wall, or of what is done in a layer. The focus goes back to where it was, also to a button of the page |
| `Font.measure` | Texts are measured in a root of their own, `<m-ruler>` beside `<body>`. The design had them in any element that is there, but an element can be hidden, and then everything in it has no size |
| Tooltips | They lie over the page, so the pointer is heard there while there is one. Escape closes one alone. A page that calls `focus()` doesn't show one |
| `live`, `window.announce` | Said in the element that it is about, or that has the focus, or that is seen. What an element has when it opens isn't said |
| Lazy lists | They find what scrolls them out in the page. `overflow-x: auto` alone counts as something that scrolls in a browser, although it is as high as its content, so the list looks for what really does |
| Positions in a view | Right also where the page turns or scales the element. This was wrong since step 1 for a `Slider` or a drawing in such a page |

- **What is above a layer** isn't its business: a dialog of the page, or one of another package. It has the focus, Escape and its presses, and closes nothing below it.
- **A page can insist** on its own focus, as many dialogs do. Then it wins, and the two don't take it from each other forever.
- **When the program has stopped**, its layers go. Nobody could close them, and the page would be behind them.
- **An element that is moved** keeps its layers open, which the browser closes.
- Pages of Mosaic get nothing of it: words that are others in a part are in the table of `names.js`, and lines end in `//?GUEST`.

## How it was tested

- Run 52873614731 (58c65fcfd) passes with all of `mosaic_js`: the tests in `part.page.js` and `layer.page.js`, and `tests/parts` in a browser with a readable and a small build. That is a page that cuts off and scales, one with styles for everything, one without a `<!doctype>`, two open dialogs and two open menus of one package, a dialog of the page above one of the package, tooltips, and long lists in three kinds of pages.
- Run 52876792579 passes the same in the browser with the repair of the height, which came after that. It has also tried `parts.js` in WebKit, which passes, and in Firefox, where only `sound` fails: Firefox says `OnMediaSinkAudioError`, most likely because that machine has no sound. The run as a whole counts as failed because of it.
- In run 52874841141 (d95a1a2db), `makes_elements_for_pages` of `mosaic_cli` passes, with the colors for more contrast and a program that uses the package. All tests of that run pass. It counts as failed because of a remark of clippy about `build/device/mod.rs`, which isn't from here.

What the browser has shown, all of it repaired and with a test:
- The generator also put other words into `part.js` itself, so what a build has inside found nothing of the page. The focus didn't go back to the page, and a tooltip went away when the pointer went to it.
- A small build had classes such as `c` beside `C`, which a page without a `<!doctype>` takes for the same.
- On a page without a `<!doctype>`, an element without a height was as high as the window, or as `<body>`. Its layout was compared with the one before in 21 places of a page and three browsers. With a `<!doctype>`, only `min-height` and `max-height` of the page are different: the content gets that height now, and didn't before (`max-height` not in Firefox).

These were so on all pages:
- A tooltip that Tab had brought closed when something else came under a mouse that rests, such as a dialog that has just opened, or a page that Tab scrolls.
- Tab couldn't leave a view whose tooltip was open, because the tooltip gave the focus back when it closed. In a component on a page of others, anything that closes on `blur` did the same.

After the merge with `small-tooltips` and `forced-colors` in `local/batch-1`:
- Parts had no colors for more contrast, because the optimizer only made them for apps with windows. They have them now, with a check in a browser on light and dark pages.
- Escape no longer closed a layer with `on dismiss` that isn't modal, such as a `Popover`, if nothing else in the program heard keys. That was so on all pages. A test in `needed.rs` has a program with nothing else.
- A modal layer without `on dismiss` didn't note where a press began, so the page around a part could have heard one that went from the wall into the layer.

Reading everything that means the document or the focus once more has shown three other mistakes, each with a test in `part.page.js` now:
- `focus.back()` after the focus came from another element of the package went to the first view in there, and not to the one that had it.
- When the page opened a dialog from another one and closed the first one first, the focus was lost when the second one closed.
- The copy of a field that finds the caret, for a layer with `anchor: .caret`, was in the page, whose styles moved the layer.

## Questions

1. A press beside a `Popover`, which isn't modal, closes it and is a press on the page all the same. That is so in a page of Mosaic and with `popover` of browsers. Only what is modal, such as `Dialog` and `Menu`, keeps presses from the page.
2. Keys in a layer stay in the element, except with Control or Command: a page may have its own Control+K, and it works in a dialog too.
3. A lazy list looks for what scrolls it once. If a page moves the element into another box that scrolls, it doesn't look again.
4. `focus.back()` to an element of another package goes to the first view in it that takes the focus: browsers don't tell which one had it.

## Next

Step 4: pictures, sounds and fonts of the package, themes and languages.

## For others

- `WORDS` in `runtime.rs` and `words` in `names.js` have new pairs. Whoever changes one of these lines in the runtime is told by `words_exist`.
