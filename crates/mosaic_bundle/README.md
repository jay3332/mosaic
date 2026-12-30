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
is for. Which system and processor a program is for is read from its header. The same input gives the same package, byte for byte, unless a tool of
another system signs it.

To try it: `cargo run -p mosaic_bundle --example pack -- out branding/logo.svg program…`

## What each kind holds and needs

| Kind | One for | Licenses are in | Needs from outside |
| --- | --- | --- | --- |
| `.app` | all processors, as a universal program | `Contents/Resources/Licenses.txt` | |
| `.dmg` | all processors | the `.app` | |
| `.exe`, for an app without files of its own | each processor | the resource `LICENSES` of the kind `RCDATA` | |
| `.msi` | each processor | `Licenses.txt` next to the program | |
| `.deb` | each processor | `/usr/share/doc/…/copyright` | |
| AppImage | each processor | `usr/share/doc/…/copyright`, for its beginning `copyright-appimage` | its beginning, which is downloaded once |
| `.apk`, `.aab` | all processors | `assets/Licenses.txt` | `classes.dex` from a release of Mosaic, or a JDK and Android's SDK to make it |
| project for iOS | device and simulator | `Licenses.txt` in the app | Xcode, for the step to the `.ipa` |

`android_library` makes something that isn't an app: the `.aar` of `mosaic build --lib --target android`, with the library for each processor, the view
in `android/java/mosaic/library`, and the classes that the compiler has written. It needs a JDK and Android's SDK. `ios_library` makes the `.xcframework` for iOS, with `ios/MosaicView.swift` beside it, and needs nothing. In it are static frameworks, each with a
`PrivacyInfo.xcprivacy` like that of a project (see below), so an app doesn't have to say it for the library.

When something is missing, `Error::Missing` has its name and the command that installs it.

`App::check` names all mistakes in the description at once, so call it before a long build. A package replaces an older one only when it is complete:
until then it has a name like `.mosaic-….part`. An `.app` with another identifier isn't replaced. `Package::warnings` has what may look wrong, such
as an icon with few pixels.

- **Files** that go with the program are next to it on Windows and Linux, in `Resources` on macOS, in the app on iOS, and in the assets on Android,
  which aren't files there: they have to be read through Android's `AssetManager`. On macOS and Linux, scripts and programs among them can be run,
  whatever rights they have on the disk. The names have to fit on every system: two that only differ in upper and lower case are an error, and so are
  names that packages need themselves, such as `Licenses.txt`. Apple wants a signature of its own in each program among them before it notarizes the
  app. iOS and Android don't let an app run its files.
- **The icon** is an SVG or PNG. All sizes are drawn from it. iOS and Android get one without transparent places.
- **`.deb`** finds out by itself from which glibc on the program runs, and which packages its libraries are in. The package has the name of the
  identifier, because names such as `time` belong to others. Only a program for the terminal gets a command in `/usr/bin`.
  A library that isn't known here needs an entry in `App::debian_depends`: `libpng16.so.16=libpng16-16t64 | libpng16-16`.
- **Libraries among the files** are found on Linux when what needs them is linked with `-Wl,-rpath,'$ORIGIN/…'`. Without that, it is an error.
- **`.exe`**, also the one in an `.msi`, gets the version of the app, a manifest, and `LICENSES`, instead of its own. From its own manifest, only
  what it asks for stays (`requestedExecutionLevel`). The app's icon becomes number 1. Everything else that the program has stays in it, other
  icons too. An icon with a name instead of a number would be shown before the app's, so that is an error.
- **`.msi`** installs for all users into `Program Files\{id}`, replaces older versions, and refuses to replace a newer one. It has no pages with
  questions. The entry in the start menu has the name of the app: when two apps with the same name are installed, the second one's replaces the
  first one's, and is gone when one of them is removed. Addresses that many programs open, such as `mailto`, stay with the program that has them.
  Windows then offers the app in its settings.
- **AppImage** holds only the program and its files, no libraries of the system. It starts where glibc is at least as new as on the system on which
  the program was linked, so build releases on the oldest one that they are for. `Package::glibc` and `Package::libraries` say what it needs. It
  begins with a program of the AppImage project, 940 kB, which `curl` gets from a fixed address when it is missing. Only the four files whose SHA-256
  is in `src/linux/runtime.rs` get into a package, no matter who has put them there. What they contain and where its source is stands in
  `src/linux/runtime-notices.txt`, which goes into every AppImage, because a part of it, libfuse, is under the LGPL.
- **`classes.dex`** is what `mosaic_shell`, `mosaic_rt` and `mosaic_media` have in Java, 57 kB, or 28 kB in a package that is compressed. [`tools/dex.sh`](tools/dex.sh) makes it for a release, with fixed versions of the tools and
  so always the same. It isn't in the repository. With it, `Options::android_dex`, no `.apk` needs Java or Android's SDK.
  Stores ask what a class for the place of the device or for messages is there for. So `App::java` says which parts an app uses, and without a finished
  `classes.dex` only their files are compiled. `mosaic build` finds them, and `mosaic run` keeps all, so that nothing changes when a service is added.
- **Kinds of files** that others have invented are known to iOS by identifiers instead of endings. Those of common ones are in `src/macos/ios.rs`,
  and `FileType::identifier` names any other one. Android can't learn a new kind. The app is offered for its own kinds when the address of the file
  ends with the name in lower case, which some apps, such as the list of downloads, don't give.
- **The project for iOS** can stay where it is: only files that were made here are replaced or removed, and none that somebody has changed.
  `.mosaic-bundle` in it is the list of them. It has a `PrivacyInfo.xcprivacy`, in which Apple's store wants reasons for some functions of the system.
  Of those, what Mosaic puts into a program only calls `stat`, `lstat`, `fstat` and `fstatat`, for files of the app (`C617.1`) and files that the user
  has chosen (`3B52.1`), and `mach_absolute_time` in a program that plays something (`35F9.1`), which is seen in the program itself. An app that collects data or has other libraries in it needs its own: a file with this name in `App::files` replaces it.
  Apple doesn't ask for it on macOS, so an `.app` has none.

## Signatures

| | Without a variable | With one |
| --- | --- | --- |
| macOS | Ad hoc. That is enough to start on the computer that made it, and elsewhere macOS warns | Apple's `codesign`, `notarytool` and `stapler`, on a Mac |
| Windows | None, and SmartScreen warns | Microsoft's `signtool`, on Windows |
| Android | A test key. Never publish with it | Your key, on every system |
| iOS | By Xcode, with the team that it is given | |

| Variable | |
| --- | --- |
| `MOSAIC_MACOS_IDENTITY` | A certificate in the keychain: `Developer ID Application: …`, or its hash. `-` is none, but with the hardened runtime that notarizing needs, to try the app with it |
| `MOSAIC_MACOS_NOTARY_PROFILE` | The name that you gave to `xcrun notarytool store-credentials`. With it, packages are notarized |
| `MOSAIC_WINDOWS_CERTIFICATE` | A certificate in your store of Windows, by its hash (SHA-1) or a part of its name |
| `MOSAIC_WINDOWS_DLIB` | For a certificate in a cloud: the library through which `signtool` signs, for Microsoft's Artifact Signing `Azure.CodeSigning.Dlib.dll`. It has to be for the same processor as `signtool` |
| `MOSAIC_WINDOWS_METADATA` | The JSON file with the account and the certificate for this library. One of these two needs the other. `MOSAIC_WINDOWS_CERTIFICATE` isn't needed with them |
| `MOSAIC_WINDOWS_TIMESTAMP` | The server that confirms the time, instead of `http://timestamp.digicert.com` |
| `MOSAIC_ANDROID_KEY` | A PEM file with an RSA key and its certificate |
| `MOSAIC_ANDROID_KEYSTORE` | A store of Java's `keytool`, instead of the PEM file |
| `MOSAIC_ANDROID_KEY_ALIAS` | The name of the key in the store |
| `MOSAIC_ANDROID_KEYSTORE_PASSWORD` | Its password |
| `MOSAIC_ANDROID_KEY_PASSWORD` | The password of the key, if it has another one |

With the hardened runtime, macOS only lets an app ask for the camera, the microphone, the place, photos, contacts and calendars when its signature
says so. That follows from `App::permissions`. A `.dmg` is notarized as a whole, with the `.app` in it, and carries the answer. In an `.exe` or `.msi`,
the program is signed before it is packed. When something fails there is no new package, and an older one stays.

A signature has to be in the program before the package is made around it. So a `.dmg` that was made without a certificate can't be notarized later,
and signing an `.msi` afterwards leaves the program in it without a signature. A program that comes with somebody's signature needs a new one,
because its package changes it. Without a certificate for that, it is an error. A signature without an identity, as Apple's linker makes it, is
replaced. The time in a signature makes every package another one.

Signing goes online for the time of the signature, and for a certificate in a cloud. Notarizing sends the package to Apple. All of them say so in one
line before, and so does getting the beginning of an AppImage. Nothing else goes online.

Passwords are never read here. `codesign`, `notarytool` and `signtool` have them in the keychain or the store. `apksigner` and `jarsigner` get the
name of the variable and look for themselves, so passwords are in no command, no file and no message. Android's test key is made once and kept in
the user's folder for data. It has the name that the test keys of Android's own tools have, and every use of it is said in one line. An app can only
be updated by one with the same key.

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

About 940,000 bytes of an AppImage are the part that starts it. Its notices, which came later than this table, are 14,000 more. Libraries in an `.apk`
aren't compressed, because Android then uses them where they are instead of copying them. What a store sends to a phone has one processor and is
compressed on the way.

## Tests

`cargo test -p mosaic_bundle` stays offline and signs with nothing of yours. `codesign`, `notarytool`, `stapler`, `signtool` and `curl` are small
scripts there that write down how they are called. On a Mac the real `codesign` also signs without an identity, and on Windows in CI the real
`signtool` with a certificate that is made for the test. There, packages are also really installed, updated and removed: the `.msi` on Windows, the
`.deb` on Linux, where the AppImage is started too, for which its beginning is downloaded.

`cargo test -p mosaic_bundle -- --ignored` downloads the beginning of an AppImage.

## Dependencies

`mosaic_image` draws the icon, `miniz_oxide` compresses, and `getrandom` makes the test key. `mosaic_base` knows what letters with accents consist of.
The Java files for Android are taken from `mosaic_shell`, `mosaic_rt` and `mosaic_media`.
