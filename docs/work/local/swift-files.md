# Files in Swift and Kotlin

Status: working
Updated: 2026-12-30 18:01 UTC
Paths: docs/work/local/swift-files.md

Point 1 is done: what is there, and what is missing. It is far larger than it looks, so nothing is built yet. The plan is below, with four questions.

## Done

### What is there today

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

By hand on Linux, with the command of Tool 52791285750 and small programs for `check`, `test` and `build --target web`. That command can't build native programs here, so those rows of the table are only read. GitHub's lists of what is on its machines say which Swift and Kotlin are there. No run yet.

## Questions

1. **May I build steps 0 to 2 first**, and show Swift finished before Kotlin begins? I would.
2. **How does a package say what it needs from the system?** I suggest `mosaic.toml` and nothing new in the language: the package has `[android] permissions = ["USE_BIOMETRIC"]` and `[ios] reasons = ["NSFaceIDUsageDescription"]`, and a build stops until the program's own `mosaic.toml` has the sentence for each reason.
3. **Programs with an `async` function in Swift would need iOS 15 or macOS 12**, and ours begin at iOS 14 and macOS 11. Older systems don't have Swift's library for this, and people report programs that crashed at the start because it was missing or the wrong one. All other programs stay as they are. The other way is a function that gets a closure for its answer, which is a different rule than the specification has.
4. **Is it right that whoever uses a package in Kotlin has to install `kotlinc`?** `mosaic doctor` would say so. The other way is that a package also brings the finished classes, and nobody can read those before using them.

## For others

- `extern.target` is missing for apps without `targets` (step 0). It is a rule of the specification, and concerns C on the web too.
