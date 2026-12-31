# Files in Swift and Kotlin

Status: working
Updated: 2026-12-31 01:13 UTC
Paths: .github/workflows/shell.yml, packages/unlock, crates/mosaic_cli/tests, crates/mosaic_base/src/progress.rs, crates/mosaic_c, crates/mosaic_check/src/apps, crates/mosaic_check/src/lib.rs, crates/mosaic_tools/src/build, docs/guide/18-other-languages.md, spec/src/chapters/18-interop.typ, skills/mosaic/references/targets.md, editors/agents, docs/work/local/swift-files.md

Step 0 is finished in 084e42e05 and can be taken alone. Step 1 is written: a program for macOS or iOS can call functions in Swift. The first half of step 2 is written, too: `packages/unlock`, and programs that use it on a Mac and in the simulator. Steps 3 to 5 aren't begun.

## Done

### Step 0: a call that a target doesn't have

`mosaic build --target web` says `extern.target` for C, Swift and Kotlin also when the app names no `targets`, and builds nothing. Not covered: `mosaic run` for the web, and `--lib --target web`, which has no app to begin at. Rust on the web isn't reported either, because the specification has it there; such a page still stops at the call.

### Step 1: functions in Swift

- `extern swift "./power.swift"` for a file, `extern swift "UIKit"` for a module of the system. Each becomes a module of its own, so files of two packages can have the same names. All types of the plan cross the border.
- An error that is thrown keeps its text: as `.error(…)` with a `Result`, as the stop `extern.failed` without one.
- A mistake that ends a program in Swift, such as an index out of range, is a stop with the name of the function and the place of the call. In an `async` one the message can't say which function it was. Swift itself writes the line in the file to the standard error.
- A mistake in the file is a note of `extern.library`, with its path, line and column. One in the declaration has the line in the module.
- `async` functions wait on a thread of their own. With one, or with a task in an ordinary function, the program is linked for iOS 15 or macOS 12, and the build says why.
- Not possible, each with an error: handles, functions, enums, packages of Swift with a `version`, and Swift in `--lib`.

### Step 2: a package with a file in Swift

`packages/unlock` asks for a face or a finger: `unlock.state()` and `unlock.asks(reason)`, with `FakeUnlock` for tests. Outside of iOS and macOS it answers `.not_here`. Devices with Face ID need a sentence in the app, which is step 5.

Three places start it: `calls_swift_in_a_package` on a Mac, `phone.py ios phones unlock` in the simulator, where it has to answer "not set up", and `phone.py` in `build.yml`, which starts it on Android as well.

### What was there before

The checker knows both languages completely: the block, the options, the types, and `version`. After that nobody does anything with them. No part of Mosaic starts `swiftc` or `kotlinc` for a program, and there is no way from a program to a class of its own in Java. The file is never opened, so a wrong name isn't noticed either.

| Where | `extern swift "CoreHaptics"`, `extern swift "./unlock.swift"` | The same with `kotlin` | How I know it |
| --- | --- | --- | --- |
| `mosaic check` | no problems, also without `./` | the same | tried |
| `mosaic test` | `test.outside`: "`supports` is a Swift function of "./unlock.swift", which can't run here" | the same | tried |
| Web | **builds without a word**, and the page stops with `extern.failed` at the call | the same | tried with Swift |
| Linux, Windows, terminal | `program.unsupported`: "`supports` is a swift function of …. Programs in C can call C, Rust and JavaScript" | the same | read in `code/externs/mod.rs` |
| macOS, iOS | the same error, although the specification has these targets for Swift | the same | read |
| Android | the same error | the same error, although the specification has this target for Kotlin | read |

An app that names its `targets` gets `extern.target` from the checker, as the specification says. One that names none should get it from the build for a target, and doesn't: `Reach` only looks at the names in the `app`.

`platform … impl ios` and `impl android` have the same gap (read): the back end for C skips such a view, so only the web makes one.

### What can be used

- `extern rust` packs arguments and results into bytes (`foreign.h`), and nothing in this form belongs to Rust. The C side can stay as it is for Swift: a function with a C name that takes the bytes and gives an answer.
- An `async` function in Rust runs on a thread of its own and may wait there. So a `suspend` or `async` function can be waited for on that thread, and the program goes on.
- `mosaic_bundle` compiles our Java with `javac` and `d8`, and the runtime finds classes of the package by their names.
- Messages of `swiftc` and `kotlinc` begin with `file:line:column`, as those of `rustc` have them. `extern.library` shows such lines as notes.
- **Swift 6.4 and Kotlin 2.5 are on GitHub's machines with Linux.** So the border can be tested in an ordinary Try, without a Mac and without an emulator. Only what belongs to the phone needs `shell.yml`.

### What is missing

1. The Swift side: a file that unpacks, calls and packs, made for each block, and the common half of it, as `rust.rs` and `border.rs` are for Rust.
2. `swiftc` in the build, for the SDK and the processor of the target, and Swift's libraries for the linker.
3. The Kotlin side, the same two files.
4. A way from C to Kotlin over JNI, also from threads that Java doesn't know.
5. `kotlinc` in the build, and Kotlin's own library in the package. It should go through R8, which takes out what isn't used.
6. **What a package needs from the system.** Apple's documentation calls `NSFaceIDUsageDescription` required for Face ID, and Android's `BiometricPrompt` requires the permission `USE_BIOMETRIC`. The list of such things is fixed in `mosaic_base` (camera, location, microphone), so today no package of somebody else can add one.
7. Packages from Maven, such as `androidx.biometric`. They bring resources and other packages, for which people use Gradle.

### Plan

Each step can be taken alone. The numbers of lines are estimates, with tests.

| | What | Lines | Proof |
| --- | --- | --- | --- |
| 0 | A build says `extern.target` for a target that the app doesn't name, also for C on the web. The messages say "Swift" and "Kotlin" | 60 | Try |
| 1 | Swift: numbers, `bool`, texts, bytes, lists, options, structs, `Result`, `async`. A file, or a module of the system. Mistakes in the file as notes with their place | 700 | Try on Linux with a file in Swift, and one with a mistake |
| 2 | The same on macOS and in the simulator, with the first half of `packages/unlock`: `ready()` and `ask(reason)`, a service with a fake | 250 | `shell.yml`, `part=apple`: the package answers "not set up" |
| 3 | Kotlin with the same types, without the phone: `kotlinc`, the two files, `suspend` | 500 | Try on Linux, with Java in place of Android |
| 4 | Kotlin in a package for Android: JNI, R8, a second `.dex` when the first one is ours. The second half of `packages/unlock` | 450 | `shell.yml`, `part=phones`: the same answer |
| 5 | What a package needs from the system (question 2), then a real question for a face or a finger | 250 | The entries in both packages. The question itself needs a phone in a hand |

Guide chapter 18, the specification and the skill change with steps 1, 3 and 5.

**Left out**, each with an error that says so: handles and function values for both languages, packages from Maven, `platform … impl`, and both languages in `--lib`. Handles and function values are the first to add then: a camera needs them.

## How it was tested

- **Tool 52851827507 passed**, so everything but the tests compiles. With that command, by hand on Linux: a program without `targets` that calls C and Swift gets `extern.target` for the web and for Linux, and nothing is built. The programs of chapter 18 have no problems. The three tests of `packages/unlock` pass, and its program for the simulator builds for the web.
- **Try 52874994909 failed before any test ran.** A test of the driver makes a `Library` by hand, and the new field was missing there. It is added, and not run again.
- So **no function in Swift has run yet**, neither on Linux nor on a Mac. `crates/mosaic_c/tests/swift.rs` is written: values in both directions, errors with their text, `async` with a callback, an index out of range, a mistake in the file and one in the declaration.
- The state per system above was found with the command of Tool 52791285750 and by reading.

## Questions

Open:

- **May I run a second Try on Linux?** The first one was used up by the missing field.
- **May I run `shell.yml` with `part=apple` after it has passed?** It builds and starts `packages/unlock` on a Mac and in the simulator.

Answered by the coordinator:

1. **May I build steps 0 to 2 first**, and show Swift finished before Kotlin begins? **Yes, and step 0 as a commit of its own.**
2. **How does a package say what it needs from the system?** I suggest `mosaic.toml` and nothing new in the language: the package has `[android] permissions = ["USE_BIOMETRIC"]` and `[ios] reasons = ["NSFaceIDUsageDescription"]`, and a build stops until the program's own `mosaic.toml` has the sentence for each reason. **Yes. The program's own file has the last word on every entry. `mosaic add` names them, the build lists them, and a package can't add a permission silently, nor by a package that it uses itself.**
3. **Programs with an `async` function in Swift would need iOS 15 or macOS 12**, and ours begin at iOS 14 and macOS 11. Older systems don't have Swift's library for this, and people report programs that crashed at the start because it was missing or the wrong one. All other programs stay as they are. The other way is a function that gets a closure for its answer, which is a different rule than the specification has. **Decided: only programs with an `async` Swift function need them, and the build says why.** Carrying Swift's library along was looked at: Apple's page about Xcode says that Xcode 16.4 and 26 only make programs for iOS 15 and later anyway, so it would help nobody on iOS 14.
4. **Is it right that whoever uses a package in Kotlin has to install `kotlinc`?** `mosaic doctor` would say so. The other way is that a package also brings the finished classes, and nobody can read those before using them. **Yes. The message says what is missing, how to get it and which package asks for it, and `mosaic doctor` knows it. No finished classes in packages.**

## For others

- Whoever adds a system to `mosaic_c` that isn't Apple's or Linux: `mos_swift_calls` in `foreign.c` only exists for these two.
