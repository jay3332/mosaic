# Web components, step 1

Status: ready
Updated: 2026-12-30 17:28 UTC
Paths: `crates/mosaic_js`, `crates/mosaic_tools/src/build`, `crates/mosaic_check/src/{apps/exports.rs,codes}`, `spec/src/chapters/18-interop.typ`, `docs/design/web-parts.md`, `docs/guide`, `skills/mosaic/references/targets.md`

Step 1 of [web-parts.md](../../design/web-parts.md): `mosaic build --lib --target web` makes elements for any page.

## Done

- `mosaic build --lib --target web` writes `index.js`, `index.d.ts` and `package.json` into `dist/lib-web`. Each exported component is an element with a shadow root: attributes, fields, events, several instances, moved and taken out as section 6 of the design says, checked values.
- `Entry::Parts` (`src/parts.rs`, `src/code/view/guest.rs`), the module `part.js` of the runtime with `GUEST`, and a table of words that are others in a part. Scripts of pages don't get any of it.
- The style sheet for a part (`Options::is_part` in `css/mod.rs`): `m-body` and `.root` in place of `body` and `:root`.
- Refused, with the place in the program: layers and tooltips, `focus.back`, `live`, the size of a text, `lazy`, `shared`, views that are carried, `window.announce`, full screen, `pixel`, platform views, `window.closing`, `files`, pictures, `router` (`export.service`), `gamepad`, `notifications.ask` and `to` of a message, properties that are views, more than one language. Fonts of the package are refused by their name.
- `mosaic_check::exports` also names what is exported and can't be used, so that the build can say so.

## How it was tested

- **The package in a page of somebody else** (`tests/parts/parts.js`), as `--develop` and small, in Chromium, Firefox and WebKit: all right in run 52773274995. It tries values, every type in and out, being moved and taken out, presses that end outside, keys and what is pasted, a hostile page, dark, and a stop. The tests in the repository run it in Chromium. `ENGINES='chromium firefox webkit' node parts.js` in the folder of a package tries all three.
- **The types**: `tsc --strict` accepts `books.d.ts` with `uses.ts`, in the same run.
- **The page of section 10** of the design, a part written by hand, told in all three browsers what the design builds on. It isn't in the repository.
- **Pages**: no expected text of a page in `mosaic_js` is another because of this branch.
- Everything of `mosaic_js`, `mosaic_check`, `mosaic_tools` and `mosaic_cli`, with Clippy and the format, passed in run 52792476338, on 40229b0b7. After the run in three browsers, the refusal of `notifications.ask` got its place in the program, and the joint branch was taken in again. Firefox and WebKit haven't seen the package since.
- The tenth machine has tested 40229b0b7 too ([tries.md](tries.md) on `local/tries`): the five tests of `parts`, 252 tests of `mosaic_js` in Chromium, 461 of `mosaic_tools`, 715 of `mosaic_scene` and the tests of the runtime passed.

## What was found

- `Review` is 11,887 bytes with its styles, 5,665 packed (run 52773274995). The design expected about 8 kB.
- **Hostile styles** change no pixel of the package in the three browsers. The part written by hand had 24 other pixels in Chromium, with 1 of 255 more or less red, at the round corners of its buttons. They come from its place: hostile styles had moved it, and an ordinary page with the part at that place has the same pixels.
- Some services are functions of the library around one of the runtime. What is refused in them had a place in the library, or none. Now the build names the line in the program that calls them.
- `gamepad` uses `router`, so every program with it is refused, and not only one with `as_keys`. The build names the component that has it.
- A view that appears under a mouse is hovered by `lookUnder`, of which the browser knows nothing. When the mouse went on to the page around, the part stayed hovered. It hears movements outside now, and sends the missing `pointerout` inside.
- `live` works on a view that is always there, because that is only an attribute. One that comes later needs a place in the page, and is refused. So a `TextField` works unless its `error` can appear, and `IconButton` is refused because of its `tooltip`. The message of the build names what to take instead.
- Tab gets to a view that scrolls sideways in Safari only because the runtime sees the key. In a part it saw it only once the focus was inside. Now it listens at the window while a part is shown.

## Found in the joint branch

- A page that went from `/lists/7` to `/lists/8` of one route kept showing 7. `Facts::of` counted the properties of routes as changing only after it had passed changes on to the components inside. `an_installed_page_opens_addresses_and_files` has shown it. The joint branch has repaired it too, and that version is the one here.
- Tests of the runtime that nobody had run with everything together: `extern.node.mjs` had an old sentence, a test of sideways scrolls in `layer.page.js` looked at the element around the scroll, and `order.page.js` dropped a service that has no nodes. After that, its program 4457 stops too early, for which the test says the place now.

## Questions

Decided by the design or as it is simplest for whoever uses an element, and agreed to:

1. A `bool` without a default is `false` until it is given: an attribute that isn't there says no. Every other property without a default keeps the element empty.
2. `undefined` for a property without a default keeps the old value while the component is shown.
3. A default that the component works out itself (`count: int = books.count + 1`) reads as `undefined` from outside until the page sets it.
4. The folder is `dist/lib-web`, so that the library for C in `dist/lib` stays.
5. Dark follows `color-scheme` of `<html>`, for all elements of the package together. An element around the part with another `color-scheme` counts only from step 4 on.
6. A property `title` has to be a `string`, because every element has one.
7. `storage` gets the name of the package in front of each key, and `window.close()` does nothing. `files` is refused, although section 7 of the design has it: it has no name in front yet.
8. Exported functions aren't in the package yet, which is step 2. The build says so.

## With the joint branch

It is taken in here. What it adds for pages, and what that does in a part:

| What | In a part |
|---|---|
| `command`, `commands` | Heard while the focus is inside. `heardNow` found the commands of all parts of the package, and those of the others came first: now it asks only the part with the focus |
| `on paste`, `on drop` | Work. A file comes with its name and size, and reading it needs `files`, which is refused |
| The clipboard, `window.keep_awake`, streams of `http` | As in a page: they know nothing of the document but whether it is hidden |
| `selection` of a field | Works. Older browsers tell of a selection only at the document, so that is heard too |
| The option that a field has chosen in a list (`sayChosen`) | Stays inside the root, because it looks for lists around the field |
| All of `files`, also choosing and saving in folders | Refused |
| `window.announce`, `window.set_full_screen`, `window.full_screen` | Refused, with their place |
| Views that scroll sideways: `stopSideways`, `inStep`, `wheel` in gestures | Work. Tab is heard at the window, see above |
| Reading aloud, `haptics`, `location` | As in a page |
| `gamepad` | Refused, also without `as_keys`: the service uses `router`, because `east` goes back |
| `to` of a message, and `notifications.ask` | Refused: the place would be one of the page. A message without them works |
| `schemes` and `file_types` of the app | Left out like its windows: they belong to a page that is installed |
| A `tooltip` only for a focus that somebody moves | Refused with every `tooltip`. The missing `pointerout` has no `relatedTarget`, which will end a tooltip as it should |
| Works in workers and on the graphics card | A part makes no second script, so they run in the page |

The test in `code/view/guest.rs` that asks about the page saw nothing that begins with `function*`, so `readText` and `stayOpen` weren't found, and `listFiles` was refused although it isn't there anymore. It reads them now, and knows full screen.

## For others

- `Parts` in `runtime.rs` is a `u128` already, so there is room for more bits. The design still spoke of 64.
- Whoever adds something to the runtime that uses `document.body`, `document.documentElement` and the like: a test in `code/view/guest.rs` asks whether it does harm in a part. If it does, its name goes into `LATER`.
