# Libraries for phones

Status: working
Updated: 2026-12-29 21:27 UTC
Paths: crates/mosaic_c/src/views/java.rs, crates/mosaic_c/runtime/include/mosaic/java.h, crates/mosaic_bundle/{android/java/mosaic/library,src/android/library.rs}, crates/mosaic_tools/src/build/library.rs, crates/mosaic_rt/src/services/android.rs, docs/guide/into-android.md

On `local/phone-library`, from `local/joined`. Item 3 of the list in [embed.md](embed.md): `mosaic build --lib` for Android and iOS.

## Done

- **`mosaic build --lib --target android`** makes `dist/lib-android/<name>.aar`: `libname.so` for `arm64-v8a` and `x86_64`, and a `View` for each exported component with a method for each property and event. Exported functions are static methods of `Library`. With `--develop` it is for the emulator of this computer only. It needs what `--target android` needs for an app: the SDK, the NDK and a JDK. `d8` isn't used.
- **The view** (`MosaicView.java`) paints, and passes on fingers, pens, mice, the wheel, keys and Tab at both ends, input methods, the clipboard, light and dark, reduced motion, the direction, the language, the size that the content would like for `wrap_content`, and the tree with its actions for TalkBack.
- **The guide** for Android uses it, instead of a page in a `WebView`. `embedded.py` builds the program of the guide with it.

## How it was tested

- `mosaic_c/tests/library.rs`: the classes and the C of a small library, word for word. `a_program_in_java` (ignored, needs `JAVA_HOME`) uses the library of `music.mos` on an ordinary JVM with `-Xcheck:jni`: every kind of value in both directions, wrong ones, events, an exception in an event, a text field, the tree. A stand-in takes the place of `MosaicView` there.
- `mosaic_bundle`: what is in an `.aar`.
- The whole command, with stand-ins for the SDK (the classes of Android 15) and the NDK (its headers, and empty libraries of the system). Both libraries are linked, need only what the system has, and are aligned to 16 kB.

**Not tested: anything on Android.** The job `embedded` (`gh workflow run build.yml --ref local/phone-library -f only=embedded`) builds the program of the guide with Gradle and R8, and uses it in an emulator.

## Decisions to look at

- Java and not Kotlin: `javac` is there for app builds already, and an app in Java needs no library of Kotlin.
- Methods without `set`: `view.title("Emma").stars(4)`. A property could have the name of one that every `View` has, such as `setAlpha` or `setTag`.
- A value that the type of a property doesn't allow throws `IllegalArgumentException`, since Java has nobody who looks at a `false`.
- The classes are in a package named after the library, also those that are the same in every one. Two libraries in one app then don't meet, at the price of about 35 kB.
- What an input method is still composing is written into the text at once, as fields of Android do it, instead of with `mosaic_compose`. So a word that was there can be taken up again.
- `Exports::java` asks for the classes, and `Header::java` has them. `mosaic.h` and `MOS_INTERFACE` are as they were.
- 32-bit ARM isn't built, as for apps.

## Open

- iOS: a static library with its header in an `.xcframework`, and a `UIView`.
- The size of fonts in the settings of the system: `view.h` has nothing for it.
