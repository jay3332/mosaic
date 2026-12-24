# mosaic_bundle

Makes packages from finished programs: `.app` and `.dmg`, `.exe` and `.msi`, `.deb` and AppImage, `.apk` and `.aab`, and a project with which Xcode
makes an `.ipa`. It gets a description, programs for one or more systems and processors, and a folder for the result.

```rust
use mosaic_bundle::{App, Kind, Options, Program, bundle};

let app = App {
    icon: Some(std::fs::read("icon.svg")?),
    publisher: "Example".into(),
    ..App::new("To-do", "com.example.todo", "1.2.0")
};
let programs = [Program::read("target/release/todo".as_ref())?];
for made in bundle(&app, &programs, Kind::Dmg, &Options::default(), "dist".as_ref())? {
    println!("{}: {} bytes", made.path.display(), made.size);
}
```

Nearly everything is written here instead of by tools of the systems, so every kind but the `.ipa` can be made on macOS, Linux and Windows, whatever it
is for. Which system and processor a program is for is read from its header. The same input gives the same package, byte for byte, unless a Java
keystore signs it.

To try it: `cargo run -p mosaic_bundle --example pack -- out branding/logo.svg program…`

## What each kind holds and needs

| Kind | One for | Licenses are in | Needs from outside |
| --- | --- | --- | --- |
| `.app` | all processors, as a universal program | `Contents/Resources/Licenses.txt` | |
| `.dmg` | all processors | the `.app` | |
| `.exe` | each processor | the resource `LICENSES` of the kind `RCDATA` | |
| `.msi` | each processor | `Licenses.txt` next to the program | |
| `.deb` | each processor | `/usr/share/doc/…/copyright` | |
| AppImage | each processor | `usr/share/doc/…/copyright` | `runtime-x86_64` or `runtime-aarch64` of the AppImage project |
| `.apk`, `.aab` | all processors | `assets/Licenses.txt` | `classes.dex`, or a JDK and Android's SDK to make it |
| project for iOS | device and simulator | `Licenses.txt` in the app | Xcode, for the step to the `.ipa` |

When something is missing, `Error::Missing` has its name and the command that installs it.

- **Files** that go with the program are next to it on Windows and Linux, in `Resources` on macOS, in the app on iOS, and in the assets on Android,
  which aren't files there: they have to be read through Android's `AssetManager`.
- **The icon** is an SVG or PNG. All sizes are drawn from it. iOS and Android get one without transparent places.
- **`.deb`** finds out by itself from which glibc on the program runs, and which packages its libraries are in.
- **`.msi`** installs for all users, replaces older versions, and refuses to replace a newer one. It has no pages with questions.
- **AppImage** holds only the program and its files, no libraries of the system.

## Signatures

| | |
| --- | --- |
| macOS | Ad hoc. That is enough to start on the computer that made it. Elsewhere macOS warns about it, until it is signed with a Developer ID and notarized, with Apple's `codesign` and `notarytool` |
| Windows | None. SmartScreen warns about the program until it is signed with `signtool` |
| Android | By the variables below, otherwise with a test key, which stores don't accept |
| iOS | By Xcode, with the team that it is given |

| Variable | |
| --- | --- |
| `MOSAIC_ANDROID_KEY` | A PEM file with an RSA key and its certificate |
| `MOSAIC_ANDROID_KEYSTORE` | A store of Java's `keytool`, instead of the PEM file |
| `MOSAIC_ANDROID_KEY_ALIAS` | The name of the key in the store |
| `MOSAIC_ANDROID_KEYSTORE_PASSWORD` | Its password |
| `MOSAIC_ANDROID_KEY_PASSWORD` | The password of the key, if it has another one |

Passwords are never read here. `apksigner` and `jarsigner` get the name of the variable and look for themselves, so passwords are in no command, no
file and no message. The test key is made once and kept in the user's folder for caches. An app can only be updated by one with the same key.

## Sizes

The example `hello` of `mosaic_shell`, optimized for size, with an icon and a small text file, in bytes. The time for all eleven packages was 3.5 s on an
M1 Max while other things were compiling, two of them compiling Java.

| | Package | Programs in it |
| --- | ---: | ---: |
| `.app`, arm64 and x86-64 | 1,201,364 | 1,101,504 |
| `.dmg`, the same | 615,888 | 1,101,504 |
| `.exe`, x86-64 | 536,576 | 496,640 |
| `.msi`, x86-64 | 321,536 | 536,576 |
| `.deb`, arm64 / x86-64 | 412,482 / 434,818 | 728,048 / 809,976 |
| AppImage, arm64 / x86-64 | 1,362,440 / 1,391,096 | 728,048 / 809,976 |
| `.apk`, arm64 and x86-64 | 1,325,987 | 1,227,504 |
| `.aab`, the same | 660,318 | 1,227,504 |

About 940,000 bytes of an AppImage are the part that starts it. Libraries in an `.apk` aren't compressed, because Android then uses them where they
are instead of copying them. What a store sends to a phone has one processor and is compressed on the way.

## Dependencies

`mosaic_image` draws the icon, `miniz_oxide` compresses, and `getrandom` makes the test key. The tables in `src/decompose.txt` are from the Unicode
Character Database, see [`LICENSE-UNICODE`](src/LICENSE-UNICODE). The Java part of Android's activity is taken from `mosaic_shell`.
