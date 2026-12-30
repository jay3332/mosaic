# Into a program for Android

You have a program for Android in Kotlin, with Compose or with views, and want one part of it in Mosaic. This page puts a component in, gives it values, hears its events, and ships it.

> **What exists today.** `mosaic build --lib --target android` makes an `.aar`, which Gradle takes: a view for each component that you `export`, with a method for each property and event. It is an ordinary `View`, so it works in layouts, and in Compose in an `AndroidView`. The library paints the picture itself, without a `WebView`. TalkBack, keyboards and input methods work with it. Read [what a view can't do](#what-a-view-can-and-cant-do) before you decide.

The example is `Review`: the title of a book, and stars to give. Your program says which book it is and how many stars it has, and hears how many somebody gives.

## The component

Make a folder `mosaic` beside `app`, with a `mosaic.toml`:

```toml mosaic.toml
name = "books"
version = "1.0.0"
```

The component is in `mosaic/src/review.mos`. It knows nothing of Android:

```mosaic src/review.mos
//! What people think of a book.

import std.ui.{Rating}

/// The title of a book, and stars to give.
export component Review {
  property title: string
  property stars: int = 0
  event rate(stars: int)

  Column(pad: space.lg, gap: space.sm) {
    Text(title, font: font.label)
    Rating(label: "Your rating", value: stars, on change(value) => rate(value))
  }
}
```

![The title "Emma", and below it five stars, four of them filled](into-android.png)

To work on the component you don't need your program. In the folder `mosaic`, this shows it and follows each change that you save:

```sh
mosaic run Review --target native --props '{"title": "Emma", "stars": 4}'
```

Then build the library:

```sh
mosaic build mosaic --lib --target android --out app/build/mosaic
```

This needs what `mosaic build --target android` needs for a whole app: the SDK and the NDK of Android, and a JDK. The first time takes some minutes. The folder has `books.aar`, with the name from `mosaic.toml`, and `licenses.txt`, whose texts belong into your app.

## The view

`app/build.gradle.kts` lets Gradle build the library, and takes it:

```kotlin
val mosaic by tasks.registering(Exec::class) {
  workingDir = rootDir
  commandLine("mosaic", "build", "mosaic", "--lib", "--target", "android", "--out", "app/build/mosaic")
}

dependencies {
  implementation(files("build/mosaic/books.aar").builtBy(mosaic))
}
```

The classes are in the package `mosaic.books`. `Review` is a `ReviewView` there. Each property is a method with its name, each event one that begins with `on`, and all of them give the view back.

With **views**, it stands in a layout, and `findViewById<ReviewView>(R.id.review)` gives it values and hears it:

```xml
<mosaic.books.ReviewView
    android:id="@+id/review"
    android:layout_width="match_parent"
    android:layout_height="wrap_content" />
```

```kotlin
review.title(book.title).stars(book.stars).onRate { stars -> save(book, stars) }
```

With **Compose**, a function around it is enough:

```kotlin android/Review.kt
package com.example.shop

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import mosaic.books.ReviewView

@Composable
fun Review(title: String, stars: Int, onRate: (Int) -> Unit, modifier: Modifier = Modifier) {
  AndroidView(
    factory = { ReviewView(it) },
    modifier = modifier.fillMaxWidth(),
    update = { it.title(title).stars(stars).onRate(onRate) },
    onRelease = { it.close() },
  )
}
```

```kotlin
Review(title = book.title, stars = book.stars, onRate = { stars -> book = book.copy(stars = stars) })
```

- **Values go in** with their types: `int` is an `Int`, `float` a `Double`, and a `List`, an `enum` and a `struct` that you export are a `List` and classes of their own in the same package. `none` is `null`. A value that the type of the property doesn't allow throws an `IllegalArgumentException`.
- **A property without a default** has to have a value before anything is shown. Here that is `title`.
- **The stars belong to your program.** `Review` shows what it is given, so a press shows nothing until `onRate` has changed `stars`. If you want it otherwise, give the component a `state`.
- **The height** follows from the content with `wrap_content`, and so does the width.
- **Functions** that you export are static methods of `mosaic.books.Library`.
- **All of it is for the main thread**, as for every view.
- `close()` frees the component at once. Without it, that happens some time after nobody has the view any more.

What a component wants from the system happens as in every app: `open` shows an address in the browser, `copy` and `share` do what they say, and `tap` is felt. If you want to do it yourself, `MosaicView.onAsk { what, text -> … }` hears it first, and says with `true` that it is done. Messages for the user reach you only this way, as `"notify"`.

## Ship it

- The computer that builds your program needs the command `mosaic`: see [chapter 1](01-first-program.md).
- The library is for processors with 64 bits, `arm64-v8a` and `x86_64`, as apps of Mosaic are, and for Android 6 and later. If your app also has code for others, `ndk { abiFilters += listOf("arm64-v8a", "x86_64") }` in `defaultConfig` leaves them out.
- R8 needs no rules from you: they are in the `.aar`. So is the permission `INTERNET`, if the component sends requests, has sockets, or shows pictures whose address is on the web or only known when it runs.
- With `--develop`, the library is for an emulator on this computer only, and is built faster.

## What a view can and can't do

- TalkBack reads what is inside, and can press and change it. Keyboards on the screen and others work, and a password stays hidden from them.
- It looks the same on every version of Android, because nothing of the system's browser is used.
- The first library makes your app about as much larger as a small app of Mosaic is. All components of one package are in one library, so put them together.
- A `Dialog`, `Popover` or menu can't be larger than the view. Let the component send an event, and open the dialog in Kotlin.
- The picture is painted by the processor. That is fast for controls and texts, and not made for a game that fills a tablet.
- For a list, make the whole list one component instead of one view for each line.
- Text has the size that the component gives it: the size of fonts in the settings of the system doesn't change it yet.
- Your program can't put its own views into the one of Mosaic.

---

[Contents](README.md) · [Into React](into-react.md) · [Into SwiftUI](into-swiftui.md) · [Into Qt](into-qt.md) · [Other languages](18-other-languages.md)
