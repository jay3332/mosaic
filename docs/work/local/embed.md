# Into an existing program: React, SwiftUI, Android, Qt

Status: working
Updated: 2026-12-28 21:32 UTC
Paths: docs/guide/into-*.md, crates/mosaic_cli/tests/examples/embedded*, .github/workflows/build.yml, `as_library` in crates/mosaic_tools/src/build/mod.rs

By the ninth machine: row 12 of [reach.md, section 7](../../design/reach.md#7-what-a-first-release-needs).

## Done

- Four guides, each with the same small component and all files to copy: [React](../../guide/into-react.md), [SwiftUI](../../guide/into-swiftui.md), [Android](../../guide/into-android.md), [Qt](../../guide/into-qt.md). The README of the guide has a section for them, and chapter 18 leads there.
- React, SwiftUI and Android show a page of `mosaic build --target web`: in a frame, a `WKWebView` and a `WebView`. Values and events go through a file `host.js` with `extern js "./host.js"`. This is the only way today, because nothing makes web components, and `--lib` makes nothing for phones.
- Qt uses the library of `--lib`: a `QWidget` that drives an instance by hand, for any component.
- `crates/mosaic_cli/tests/examples/embedded.py` takes the files out of the guides, builds a program around them and uses it. The job `embedded` in `build.yml` runs it, only when started by hand: `gh workflow run build.yml --ref <branch> -f only=embedded`.
- **`mosaic build --lib --target android`** (or any other system) made a library for this computer and said nothing. It is refused now, and the message names the guide.

## How it was tested

## Questions

## For others

Ordered by how much it hurts somebody who has a program.

1. **Web components and React components** (`mosaic_js`, `mosaic_tools`). The specification describes both ([exporting](../../../spec/src/chapters/18-interop.typ)), nothing makes them. What is in the way in `mosaic_js`: the reset and the styles are for `body` and `*` of the whole page (`runtime/reset.css`, `css/`), `run` takes one maker and `document.body` (`view/start.rs`), layers, live regions and rulers go into `document.body` (`layer.js`, `env.js`, `ruler.js`), and the focus is read from `document.activeElement`, which stops at the edge of a shadow root. It needs an `Entry` of its own with several components, each with a root, setters and events.
2. **A library has no accessibility tree** (`mosaic_rt/src/embed.rs`, `view.h`). `mosaic_scene` has it for windows. Without it, no program with duties can take a component through `--lib`.
3. **`--lib` for iOS and Android** (`build/library.rs` takes `Target::host()`): a static library with a header for Xcode, and an `.aar` with a view. Until then each component on a phone costs a browser.
4. **Tab never leaves an instance of a library.** `focus_by_tab` in `mosaic_scene/src/input/order.rs` begins again at the first stop, which is right for a window. `mosaic_key(view, "tab")` should give `false` at the end, and let go of the focus.
5. **A view for windows of others**: `native.md`, section on libraries, promises "a native child view", and `view.h` has none.
6. **The size that an instance would like** isn't told: something like `mosaic_natural(view, width, &height)`.
7. **`Ask::Cursor` and `Ask::TextInput` are dropped** in `embed.rs` (`after`). So the pointer keeps its form, a phone wouldn't show its keyboard, and an input method can't show unfinished text or its window in the right place.
8. **Lists of texts and of structs, enums, and optional numbers** can't cross to C as properties. JSON in a `string` works.
9. A stop ends the whole process with code 70, also that of the program around the library. A function that hears of it first would let that program save.
10. The files of a page have the same names in each version, so a server has to be told not to keep them.
