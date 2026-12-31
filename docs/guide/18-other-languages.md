# 18 Other languages

There is much code in the world that you don't want to write again. Mosaic can call functions in C, Rust, Swift and JavaScript, and programs in these languages can show interfaces written in Mosaic. You can skip this chapter until you need it.

`mosaic check` reads the programs of this chapter, but doesn't look into the libraries. `mosaic build` does: packages from npm become a part of a page, and libraries in C and Rust a part of a program for the system that you are on. `mosaic bind` writes the declarations for you, from a header or a package. `mosaic build --lib` is for the other direction.

## Call something

`extern` says which functions there are, where they come from, and which types they have:

```mosaic
import std.ui.{Code, TextArea}

extern js "marked" version "18" {
  pure func parse(markdown: string) -> string
}

export component App {
  state text = "# Emma\n\nA *novel* by Jane Austen."

  Column(pad: space.xl, gap: space.lg) {
    TextArea(label: "Markdown", value: bind text, rows: 5)
    Code(parse(text), block: true, language: "html")
  }
}
```

![A field with some text in Markdown, and below it the HTML that was made of it](markdown.png)

`marked` is a package from npm, and its function is one like any other here. In a browser it is called directly. Programs for other systems can't call JavaScript yet, and `mosaic build` says so.

`pure` is a promise by you: the function only calculates, and always gives the same for the same input. Then it may be used anywhere, also in a `computed`. Leave the word out if the function does something, such as writing a file. Then it can only be called where things may happen, in handlers for instance.

What comes back is checked. If the function gives a number where you have promised a text, the program stops there and says so, and not somewhere later.

## C

For C there is a header, and Mosaic compares your declaration with it:

```mosaic src/main.mos
import std.binary.{Bytes}
import std.ui.{TextField}

extern c "zlib.h" link "z" {
  pure func crc32(start: uint64, data: Bytes, count: uint32) -> uint64
}

func checksum(text: string) -> uint64 {
  let data = text.to_bytes()
  return crc32(0, data, uint32.from(data.count) ?? 0)
}

export component App {
  state text = "Emma"

  Column(pad: space.xl, gap: space.lg, max_width: 420px) {
    TextField(label: "Text", value: bind text)
    Text("Checksum: ${checksum(text)}")
  }
}
```

![A field with "Emma" and a long number below it](checksum.png)

The folders with headers, and the C files that become part of your program, stand in `mosaic.toml`:

```toml mosaic.toml
name = "checksum"
version = "1.0.0"

[link.z]
include = ["vendor/zlib"]
sources = ["vendor/zlib/crc32.c"]
```

Without `sources`, the library of the system is used. C works everywhere except in a browser. If your program calls it there, `mosaic build` says so: name the `targets` of your app without `web`, or ask `system.platform()` before the call.

For Rust it is the same with `extern rust "image" version "0.25"`, and Mosaic builds the package for you.

What a package brings in C, Rust or Swift is code of a stranger that runs while you build or in your program, so only take packages from people whom you trust, and [allow them](17-packages.md) with `foreign = true`.

## Swift

On iPhones, iPads and Macs, much of the system can only be reached from Swift. Write a file with what you need, and put it next to the module:

```swift src/power.swift
import Foundation

func isSaving() -> Bool {
    ProcessInfo.processInfo.isLowPowerModeEnabled
}

func size(of path: String) throws -> Int64 {
    let about = try FileManager.default.attributesOfItem(atPath: path)
    return (about[.size] as? Int64) ?? 0
}
```

```mosaic src/main.mos
import std.ui.{Button}

extern swift "./power.swift" {
  func is_saving() -> bool = "isSaving"
  func size_of(path: string) -> Result<int64, string> = "size(of:)"
}

func saves_power() -> bool needs { system } = system.platform() == "ios" && is_saving()

app Power {
  targets { ios, web }
  window Main(title: "Power") { Question() }
}

component Question {
  consume system
  state answer = ""

  Column(pad: space.xl, gap: space.lg) {
    Button(on click => answer = if saves_power() { "Yes" } else { "No" }) { "Does it save power?" }
    Text(answer)
  }
}
```

`= "size(of:)"` is the name in Swift with its labels. On other systems the build doesn't accept the call, so ask `system.platform()` right before it, and not in a function of its own, which the build doesn't look into. A function of the system needs no file: `extern swift "UIKit"` takes the name of the module. Numbers have a size there: `int` is `Int32`, and `float` is `Double`. `Bytes` is `[UInt8]`, `T?` is `T?`, and a struct has the same name and the same fields on both sides. A function that throws can give a `Result<T, string>`, with the text of the error. Without one, the program stops with that text. Functions, handles and enums can't go to Swift yet.

An `async` function in Swift is one here, too, so a function of the system that calls back later becomes one with `withCheckedContinuation`. What it gives is the only thing that comes back: Swift can't call anything of your program. It runs on another thread, and with `@MainActor` on the one that shows windows. A function without `async` runs on the thread of your program, which waits for it. With an `async` one, your program needs iOS 15 or macOS 12 instead of iOS 14 or macOS 11, because older ones have nothing of it. `mosaic build` says so.

`swiftc` comes with Xcode, so you need a Mac. A mistake in the file is shown with its line there. If a function goes over the end of an array, your program stops and names the function, as it does for Rust.

## Show something that is already there

Some things exist as finished pieces of an interface, such as a map. `platform` puts them into your program:

```mosaic
import std.ui.{Base}

struct Coordinate { latitude: float, longitude: float }

platform MapView {
  property center: Coordinate
  property zoom: float = 12.0
  event move(center: Coordinate)
  impl ios "Places.MapAdapter"
  impl web "./map.js"
}

export component App {
  state center = Coordinate(latitude: 51.0632, longitude: -1.3080)

  Column(width: .fill, height: .fill) {
    MapView(center: center, fill: true, label: "Map of Winchester", on move(to) => center = to)
    Text("${center.latitude.fixed(4)}, ${center.longitude.fixed(4)}", pad: space.md)
  }
}
```

![A map, and below it two numbers](map.png)

There is an `impl` for each system on which it exists. It names a class of yours that stands between the map and Mosaic: for the web one in JavaScript, in a file beside this one, and for iOS one in Swift. A package brings such a file along for everybody who uses it. It makes the map, takes new values of the properties, and sends the events. For the web, the [specification](../../spec) says which functions it has to have.

On the other systems you see an empty box with its `label`. Show something else there, such as a picture or a list of addresses: with `consume system`, `match system.platform() { … }` chooses.

## The other way round

You don't have to write a whole program in Mosaic. `mosaic build --lib` turns the components and functions that you `export` into a **library for C**, and so for nearly every language: create the view, set properties, get events. The result in `dist/lib` has a library that the system loads, one that becomes a part of a program, and the header for both. From a package `mail` with a component `Inbox`, a program in C uses it like this:

```c
#include "mail.h"

static void opened(void *context, const char *id) { printf("%s\n", id); }

int main(void) {
  inbox *it = inbox_new();
  inbox_set_unread(it, 12);
  inbox_on_open(it, opened, NULL);
  mosaic_open_window(inbox_view(it), "Inbox", 0, 0);
  return mosaic_run();
}
```

Instead of opening a window, a program can send input itself and take the picture as pixels. `mosaic/view.h` says how, and what else such a program needs: the tree for screen readers, the form of the pointer, the caret for input methods, the size that the content would like, and Tab, which goes on in the program behind the last view. For Qt, [a class that does all of this](into-qt.md) is ready to copy. For **Android**, `mosaic build --lib --target android` makes an `.aar` with a finished `View` for each component: see [into Android](into-android.md). For **iOS**, `--target ios` makes a library for Xcode with a `UIView`: see [into SwiftUI](into-swiftui.md#without-a-page).

### Into a page of somebody else

`mosaic build --lib --target web` makes **web components**: each component that you `export` is an element that works in any page, with React, Vue, Svelte or nothing at all. With a package `books` that exports `Review`, the folder `dist/lib-web` has `index.js` for browsers, `index.d.ts` with the types, and a `package.json`, so npm can take it:

```html
<script type="module" src="/books/index.js"></script>
<books-review title="Emma" stars="4"></books-review>

<script type="module">
  const review = document.querySelector("books-review");
  review.addEventListener("rate", e => { review.stars = e.detail; });
</script>
```

- **Names.** `TrackRow` is `<track-row>`. A name with one word gets that of the package in front, because elements need a `-`. The property `is_new` is the field `isNew` and the attribute `is-new`, and the event `play_all` is `play-all`.
- **Values.** Attributes say texts, numbers, `bool` and names of cases. Lists, structs and everything else go into the fields: `review.books = [{ name: "Emma" }]`. A wrong value in a field is a `TypeError`, and the old value stays; one in an attribute is an error in the console. The element is empty until each property without a default has a value.
- **Events.** `e.detail` is the value of the event, `null` if it has none, and an object with the names if it has several. They don't bubble.
- **Look.** Styles of the page don't get in, and yours don't get out. The page says where the element is and how wide, as for a `<div>`. It is dark if the page is, by `color-scheme` of `<html>` or by `<meta name="color-scheme">`.
- **`title`** as an attribute also makes the small text of the browser under the pointer. Set the field if you don't want it: `review.title = "Emma"`.
- **Taken out** of the page, the component ends, and its tasks with it. Put in again, it begins anew with the same values. Moved to another place, it goes on.
- **Keys**, also those of a `command`, are heard while the focus is in the element, and what is pasted too. The page keeps its own shortcuts.
- **Layers** such as a `Menu` are in front of the whole page, whatever is around the element. While one is modal, the page can't be used and doesn't scroll. Escape closes the layer in front and is no key of the page, and the focus goes back to where it was, also to a button of the page.
- **Sound, texts that are read aloud, the microphone and the camera** end when no element is in the page any more that uses them. A `player` is paused, and goes on when somebody presses play again. The browser asks for the microphone and the camera in the name of the page.
- **If the program stops**, every element of the package gets an event `error` with `code` and `message` in its `detail`. The rest of the page goes on.

Elements can't have everything yet: pictures, sounds and fonts of the package, a `router`, `files`, full screen, `shared`, gamepads, `notifications.ask` and properties that are views. The build says so, with the place in your program and what to take instead. For the rest, a page in a frame is still the way: [into React](into-react.md) shows it.

### Into other programs

So one part of an existing program can be the first one in Mosaic. There is a page for each, with everything that you need to copy: [into React](into-react.md), [into SwiftUI](into-swiftui.md), [into Android](into-android.md) and [into Qt](into-qt.md).

---

[Files and packages](17-packages.md) · [Contents](README.md) · Next: [Ship it](19-shipping.md)
