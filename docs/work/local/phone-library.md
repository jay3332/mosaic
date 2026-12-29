# Libraries for phones

Status: ready
Updated: 2026-12-29 22:34 UTC
Paths: crates/mosaic_c/src/views/java.rs, crates/mosaic_c/runtime/include/mosaic/java.h, crates/mosaic_bundle/{android/java/mosaic/library,ios,src/android/library.rs,src/macos/library.rs}, crates/mosaic_tools/src/build/library.rs, crates/mosaic_rt/src/services/android.rs, docs/guide/{into-android,into-swiftui}.md, crates/mosaic_cli/tests/examples/embedded.py

On `local/phone-library`, from `local/joined`. Item 3 of the list in [embed.md](embed.md): `mosaic build --lib` for Android and iOS.

## Done

- **`mosaic build --lib --target android`** makes `dist/lib-android/<name>.aar`: `libname.so` for `arm64-v8a` and `x86_64`, and a `View` for each exported component with a method for each property and event. Exported functions are static methods of `Library`. With `--develop` it is for the emulator of this computer only. It needs what `--target android` needs for an app: the SDK, the NDK and a JDK. `d8` isn't used.
- **The view** (`MosaicView.java`) paints, and passes on fingers, pens, mice, the wheel, keys and Tab at both ends, input methods, the clipboard, light and dark, reduced motion, the direction, the language, the size that the content would like for `wrap_content`, and the tree with its actions for TalkBack.
- **The guide** for Android uses it, instead of a page in a `WebView`. `embedded.py` builds the program of the guide with it.
- **`mosaic build --lib --target ios`**, on a Mac, makes `dist/lib-ios/<name>.xcframework`: the static library for devices and for the simulator, the header, and a module map with the frameworks that it needs. `mosaic_bundle` writes the folder without `xcodebuild`. `MosaicView.swift` is beside it: a `UIView` for any component, with the same duties as the view for Android. It needs the C compiler and the SDK of Xcode, so elsewhere `ios` isn't among the targets, as for apps.
- **The guide for SwiftUI** has a section for it with a class for `Review`, for UIKit and SwiftUI. The page in a `WKWebView` stays, since it is also the way for macOS. `embedded.py ios` uses the page first and then the library.

## How it was tested

### Android

- `mosaic_c/tests/library.rs`: the classes and the C of a small library, word for word. `a_program_in_java` (ignored, needs `JAVA_HOME`) uses the library of `music.mos` on an ordinary JVM with `-Xcheck:jni`: every kind of value in both directions, wrong ones, events, an exception in an event, a text field, the tree. A stand-in takes the place of `MosaicView` there.
- `mosaic_bundle`: what is in an `.aar`.
- The whole command, with stand-ins for the SDK (the classes of Android 15) and the NDK (its headers, and empty libraries of the system). Both libraries are linked, need only what the system has, and are aligned to 16 kB.
- By hand, and not in the repository: the view with Robolectric, which is the code of Android 15 on an ordinary JVM, and the library for Linux. 5 tests: values, presses and actions; the height of `wrap_content`; an input method with words that change, emoji, deleting and selecting; keys and Tab; an exception in an event, and the night.

**Not tested: anything on a real Android, or with Gradle.** The job `embedded` (`gh workflow run build.yml --ref local/phone-library -f only=embedded`) builds the program of the guide with Gradle and R8, and uses it in an emulator.

### Everything

After `local/joined` came in: `cargo check --workspace --tests`, the tests of `mosaic_c/tests/library.rs`, those for libraries in `mosaic_bundle` and `libraries_need_something_to_give`, and the `.aar` of the guide built once more. Of the ignored tests, `a_program_in_java` and `makes_libraries` pass. `a_program_in_c` passed with the shared library. Its second half, with the static one, needs AddressSanitizer, which wants more address space than was allowed. `only_the_header_is_seen` passed up to its step in C++, for want of `clang++`, and that step worked by hand with `g++`.

### iOS

- `mosaic_bundle`: what is in an `.xcframework`, its list and its module map.
- `makes_libraries` (ignored, for Linux): the static and the shared library that the same code makes, in a program in C.

**On a Mac of GitHub** (run 52624251786, job "Guide into apple"), the first try passed: it built the library for devices and for the simulator, compiled `MosaicView.swift`, the class of the guide and `embedded/uikit/Shop.swift`, and used the program in the simulator through what VoiceOver finds. The title and the stars go in, the view is as high as its content, there is a picture, the event comes out, and what follows from it goes in. The jobs for Android, React and Qt passed in the same run.

Not tried: touches, the keyboard, input methods, a trackpad, VoiceOver itself, a real device, and the `.xcframework` in Xcode by hand.

## Decisions to look at

- Java and not Kotlin: `javac` is there for app builds already, and an app in Java needs no library of Kotlin.
- Methods without `set`: `view.title("Emma").stars(4)`. A property could have the name of one that every `View` has, such as `setAlpha` or `setTag`.
- A value that the type of a property doesn't allow throws `IllegalArgumentException`, since Java has nobody who looks at a `false`.
- The classes are in a package named after the library, also those that are the same in every one. Two libraries in one app then don't meet, at the price of about 35 kB.
- What an input method is still composing is written into the text at once, as fields of Android do it, instead of with `mosaic_compose`. So a word that was there can be taken up again.
- `Exports::java` asks for the classes, and `Header::java` has them. `mosaic.h` and `MOS_INTERFACE` are as they were.
- 32-bit ARM isn't built, as for apps.
- For iOS the view is source, and one class for all components. Swift calls C by itself, so there is nothing to generate, and compiled Swift would only fit some versions of the compiler. The price is a class of about 20 lines for each component, which the guide shows.
- For iOS, two such libraries in one app don't link, because both have `mosaic_update` and the like. The guide says to put all components into one package.
- The simulator gets the processor of the Mac that builds, as for apps.
- The tests get the Rust targets with `rustup` in `embedded.py`, so the workflow is as it was.

## Open

- The first run of `embedded` on a Mac and in an emulator, and what it finds.
- iOS: the marks for selected text and the menu of the system for it, more actions for VoiceOver, and a view for AppKit.
- The size of fonts in the settings of the system: `view.h` has nothing for it.
