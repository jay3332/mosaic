# Into an existing program: React, SwiftUI, Android, Qt

Status: ready
Updated: 2026-12-28 22:52 UTC
Paths: docs/guide/into-*.md, crates/mosaic_cli/tests/examples/embedded*, .github/workflows/build.yml, `as_library` in crates/mosaic_tools/src/build/mod.rs

By the ninth machine: row 12 of [reach.md, section 7](../../design/reach.md#7-what-a-first-release-needs).

## Done

- Four guides, each with the same small component and all files to copy: [React](../../guide/into-react.md), [SwiftUI](../../guide/into-swiftui.md), [Android](../../guide/into-android.md), [Qt](../../guide/into-qt.md). The README of the guide has a section for them, and chapter 18 leads there.
- React, SwiftUI and Android show a page of `mosaic build --target web`: in a frame, a `WKWebView` and a `WebView`. Values and events go through a file `host.js` with `extern js "./host.js"`. This is the only way today, because nothing makes web components, and `--lib` makes nothing for phones.
- Qt uses the library of `--lib`: a `QWidget` that drives an instance by hand, for any component.
- `crates/mosaic_cli/tests/examples/embedded.py` takes the files out of the guides, builds a program around them and uses it. The job `embedded` in `build.yml` runs it, only when started by hand: `gh workflow run build.yml --ref <branch> -f only=embedded`.
- **`mosaic build --lib --target android`** (or any other system) would have made a library for this computer without a word: `library.rs` never looked at the target. It is refused now, and the message names the guide.

## How it was tested

The programs in the guides with `docs/guide/check.py` on the ninth machine: no problems. With `mosaic check` also the variants that the texts only mention: `theme:` by a value from outside, and JSON as a property.

On GitHub, [run 52401079789](https://github.com/jay3332/mosaic/actions/runs/52401079789), with the files as they stand in the guides, before `local/profile` was taken in once more. In each, the title and two stars go in, a press on the fourth star comes out, and what follows from it goes in again:

| | |
|---|---|
| React 19, Vite 6, Chromium | From the server for development and built. Tab goes in and out, the arrow up gives one more, the frame is as high as the page, and a wrong value stops the page with a message |
| SwiftUI | On macOS as an app, and in an iPhone simulator. Compiled for macOS 12 and iOS 15 |
| Android 15, emulator | With Compose and with views, made smaller by R8, without a permission. WebView 124 |
| Qt 6, Linux, no display | Built with all warnings as errors. Mouse, Tab in and out, the arrow up, two widgets of which one goes |
| `mosaic_cli`, `program`, the two tests of libraries | Pass, with the refusal of other systems |

Not tested: real phones, Safari, Firefox and Next.js for the frame, a Mac app in a sandbox, the "Run Script" phase and the project in Xcode itself, Qt on macOS and Windows, Qt with a display that has a scale, an input method and the wheel, any screen reader, and the site, which gets four pages more. No `clippy`, and of `mosaic_js` only what the programs above use.

## Questions

None.

## For others

Ordered by how much it hurts somebody who has a program.

1. **Web components and React components** (`mosaic_js`, `mosaic_tools`). The specification describes both ([exporting](../../../spec/src/chapters/18-interop.typ)), nothing makes them. What is in the way in `mosaic_js`: the reset and the styles are for `body` and `*` of the whole page (`runtime/reset.css`, `css/`), `run` takes one maker and `document.body` (`view/start.rs`), layers, live regions and rulers go into `document.body` (`layer.js`, `env.js`, `ruler.js`), and the focus is read from `document.activeElement`, which stops at the edge of a shadow root. It needs an `Entry` of its own with several components, each with a root, setters and events.
2. *Done in [library-view](library-view.md), and [the widget for Qt](qt-guide.md) uses it.* **A library has no accessibility tree** (`mosaic_rt/src/embed.rs`, `view.h`). `mosaic_scene` has it for windows. Without it, no program with duties can take a component through `--lib`.
3. *Done in [phone-library](phone-library.md); not tried on a phone yet, and that for iOS not compiled yet.* **`--lib` for iOS and Android** (`build/library.rs` takes `Target::host()`): a static library with a header for Xcode, and an `.aar` with a view. Until then each component on a phone costs a browser.
4. *Done in the same two.* **Tab never leaves an instance of a library.** `focus_by_tab` in `mosaic_scene/src/input/order.rs` begins again at the first stop, which is right for a window. `mosaic_key(view, "tab")` should give `false` at the end, and let go of the focus.
5. **A view for windows of others**: `native.md`, section on libraries, promises "a native child view", and `view.h` has none.
6. *Done in the same two.* **The size that an instance would like** isn't told: something like `mosaic_natural(view, width, &height)`.
7. *Done in the same two; nobody has tried the keyboard of a phone.* **`Ask::Cursor` and `Ask::TextInput` are dropped** in `embed.rs` (`after`). So the pointer keeps its form, a phone wouldn't show its keyboard, and an input method can't show unfinished text or its window in the right place.
8. *Done in [library-values](library-values.md).* **Lists of texts and of structs, enums, and optional numbers** can't cross to C as properties. JSON in a `string` works.
9. *Done in the same one.* A stop ends the whole process with code 70, also that of the program around the library. A function that hears of it first would let that program save.
10. The files of a page have the same names in each version, so a server has to be told not to keep them.
