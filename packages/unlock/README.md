# `unlock`

Asks for the face or the finger of the person who has the device: Face ID and Touch ID on iPhones, iPads and Macs. Everywhere else it answers `.not_here`.

```mosaic
import std.ui.{Button}
import unlock.{unlock}

component Diary {
  consume unlock
  state said = "Locked"

  Column {
    Button(on click => {
      said = if await unlock.asks("To open your diary.") == .yes { "Dear diary" } else { "Locked" }
    }) { "Open" }
    Text(said)
  }
}
```

The file in Swift is foreign code, which Mosaic can't check. So a program has to allow it in its `mosaic.toml`, and `mosaic check` warns until it does:

```toml
unlock = { path = "…/packages/unlock", foreign = true }
```

`unlock.state()` says before whether the device can ask, and shows nothing. Tests take `FakeUnlock(answer: .yes)` in the place of `unlock`.

- It needs iOS 15 or macOS 12, and Xcode to build it.
- **It isn't ready for devices with Face ID.** Apple requires a sentence in the app that says what it is for, `NSFaceIDUsageDescription`, and a package can't ask for that yet.
- It only says who holds the device. Whatever the program keeps isn't encrypted by this.

The file [`unlock.swift`](src/unlock.swift) shows how a package calls the system. [Chapter 18](../../docs/guide/18-other-languages.md#swift) explains it.
