# Into a program for Android

You have a program for Android in Kotlin, with Compose or with views, and want one part of it in Mosaic. This page puts a component in, gives it values, hears its events, and ships it.

> **What exists today.** `mosaic build --target android` makes a whole app: an `.apk` and an `.aab`. It makes no library that Gradle could take, and there is no view for Compose yet. So the component is a page here, which comes with your program and is shown in a `WebView`. It needs no network and no permission.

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

`mosaic/src/main.mos` makes a page of it. `Given` has the values that come from outside, and `extern js` names three functions of a file beside it:

```mosaic src/main.mos
import review.{Review}

/// What the program around the page gives.
struct Given {
  title: string
  stars: int
}

extern js "./host.js" {
  func hear(call: (Given) -> void)
  func rate(stars: int)
  func resize(height: px)
}

app Books {
  targets { web }
  window Main { Inside() }
}

/// `Review` with the values from outside.
component Inside {
  state given: Given? = none

  mount { hear(it => given = it) }

  if let it = given {
    Column(on resize(size) => resize(size.height)) {
      Review(title: it.title, stars: it.stars, on rate(stars) => rate(stars))
    }
  }
}
```

![The title "Emma", and below it five stars, four of them filled](into-android.png)

That file is `mosaic/src/host.js`. `host` is an object that the Kotlin code below gives to the page, and it calls `receive`:

```js src/host.js
const send = (kind, value) => host.send(JSON.stringify({ kind, value }));

export const hear = call => {
  globalThis.receive = call;
  send("ready");
};
export const rate = stars => send("rate", stars);
export const resize = height => send("resize", height);
```

To work on the component you don't need your program. In the folder `mosaic`, this shows it and follows each change that you save:

```sh
mosaic run Review --target native --props '{"title": "Emma", "stars": 4}'
```

Build it into the files of the app:

```sh
mosaic build mosaic --target web --out app/src/main/assets/review
```

## The view

A `WebView` shows the page. Scripts have to come from an address, and `WebViewAssetLoader` gives one to the files of the app. It is in a library of Google, so `app/build.gradle.kts` gets a line:

```kotlin
dependencies {
  implementation("androidx.webkit:webkit:1.12.1")
}
```

`ReviewView.kt` is a view like any other. It is as high as the page:

```kotlin android/ReviewView.kt
package com.example.shop

import android.annotation.SuppressLint
import android.content.Context
import android.util.AttributeSet
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.WebViewAssetLoader
import androidx.webkit.WebViewAssetLoader.AssetsPathHandler
import kotlin.math.roundToInt
import org.json.JSONObject

@SuppressLint("SetJavaScriptEnabled")
class ReviewView @JvmOverloads constructor(context: Context, attributes: AttributeSet? = null) :
  WebView(context, attributes) {
  var onRate: (Int) -> Unit = {}

  private var values = JSONObject()
  private var isReady = false
  private var pageHeight = 84.0

  init {
    val files = WebViewAssetLoader.Builder().addPathHandler("/assets/", AssetsPathHandler(context)).build()
    webViewClient = object : WebViewClient() {
      override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest) =
        files.shouldInterceptRequest(request.url)
    }
    settings.javaScriptEnabled = true
    settings.domStorageEnabled = true
    addJavascriptInterface(Host(), "host")
    loadUrl("https://appassets.androidplatform.net/assets/review/index.html")
  }

  /// Gives the page its values.
  fun show(title: String, stars: Int) {
    values = JSONObject().put("title", title).put("stars", stars)
    if (isReady) send()
  }

  private fun send() = evaluateJavascript("receive($values)", null)

  private fun hear(kind: String, said: JSONObject) {
    when (kind) {
      "ready" -> { isReady = true; send() }
      "rate" -> onRate(said.getInt("value"))
      "resize" -> { pageHeight = said.getDouble("value"); requestLayout() }
    }
  }

  override fun onMeasure(width: Int, height: Int) {
    val pixels = (pageHeight * resources.displayMetrics.density).roundToInt()
    super.onMeasure(width, MeasureSpec.makeMeasureSpec(pixels, MeasureSpec.EXACTLY))
  }

  private inner class Host {
    /// The page calls this on a thread of its own.
    @JavascriptInterface
    fun send(text: String) {
      val said = JSONObject(text)
      post { hear(said.getString("kind"), said) }
    }
  }
}
```

With **views**, it stands in a layout, and `findViewById<ReviewView>(R.id.review)` gives it values and hears it:

```xml
<com.example.shop.ReviewView
    android:id="@+id/review"
    android:layout_width="match_parent"
    android:layout_height="wrap_content" />
```

```kotlin
review.show(book.title, book.stars)
review.onRate = { stars -> save(book, stars) }
```

Before the activity ends, call `review.destroy()`, as for every `WebView`.

With **Compose**, a function around it is enough:

```kotlin android/Review.kt
package com.example.shop

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView

@Composable
fun Review(title: String, stars: Int, onRate: (Int) -> Unit, modifier: Modifier = Modifier) {
  AndroidView(
    factory = { ReviewView(it) },
    modifier = modifier.fillMaxWidth(),
    update = {
      it.onRate = onRate
      it.show(title, stars)
    },
    onRelease = { it.destroy() },
  )
}
```

```kotlin
Review(title = book.title, stars = book.stars, onRate = { stars -> book = book.copy(stars = stars) })
```

- **Values go in** as one object of JSON. Its names and types are those of `Given`. If something is missing or has another type, the page stops and says so: `adb logcat -s chromium` shows it.
- **Events come out** with a `kind` and a `value`. For another event, add a function to `host.js` and to `extern js`, and a line to `hear`.
- **The stars belong to your program.** `Review` shows what it is given, so a press shows nothing until `onRate` has changed `stars`. If you want it otherwise, give the component a `state`.
- **The height** follows from the content, because the page tells it. The width is that of the place where the view is.

## Ship it

Let Gradle build the page before the files of the app are collected, in `app/build.gradle.kts`:

```kotlin
val mosaic by tasks.registering(Exec::class) {
  workingDir = rootDir
  commandLine("mosaic", "build", "mosaic", "--target", "web", "--out", "app/src/main/assets/review")
}
tasks.named("preBuild") { dependsOn(mosaic) }
```

`app/src/main/assets/review` is made anew each time, so it belongs into `.gitignore`. The computer that builds your program needs the command `mosaic`: see [chapter 1](01-first-program.md).

The rules that Android gives to R8 keep functions with `@JavascriptInterface`, so there is nothing to add.

## What a page can and can't do

- TalkBack reads what is inside, and all keyboards work, because the system's browser does both.
- What the page looks like depends on the version of Android System WebView, which the Play Store keeps up to date. An emulator without the Play Store may have a very old one.
- A `Dialog`, `Popover` or menu can't be larger than the view. Let the component send an event, and open the dialog in Kotlin.
- Each view is a program of its own, with its own services and some memory for the browser. For a list, make the whole list one component instead of one view for each line.
- Your program can't put its own views into the one of Mosaic.

---

[Contents](README.md) · [Into React](into-react.md) · [Into SwiftUI](into-swiftui.md) · [Into Qt](into-qt.md) · [Other languages](18-other-languages.md)
